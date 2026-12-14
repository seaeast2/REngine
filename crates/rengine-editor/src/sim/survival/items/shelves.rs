//! Stable per-shelf item slots and table fit checks. Dimensions are millimetres
//! from the authored scene. The two horizontal dimensions may be interchanged.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Layout {
    footprints: BTreeMap<String, [u32; 3]>,
    tops: BTreeMap<String, [u32; 3]>,
}

fn dimensions(size: [f32; 3]) -> [u32; 3] {
    let mut mm = size.map(|v| (v * 1000.).round() as u32);
    if mm[0] > mm[2] {
        mm.swap(0, 2);
    }
    mm
}

impl Record {
    pub(super) fn shelves(&self) -> u8 {
        match self.kind.as_str() {
            "F02" => 2,
            "F03" => 3,
            _ => 0,
        }
    }
    pub(super) fn selected_shelf(&self) -> u8 {
        if self.shelves() == 0 {
            0
        } else {
            self.charge.saturating_sub(1) as u8
        }
    }
}

impl Inventory {
    /// Reattach geometry and authored key groups on legacy and current saves.
    /// Knowledge, contents and current equipment are never copied from the scene.
    pub fn restore_layout(&mut self, actors: &[Actor]) {
        self.reset_lock_definitions(actors);
        self.bind_foraging(actors);
        self.layout = Layout::default();
        for a in actors {
            if a.tags.first().map(String::as_str) == Some("F08") {
                let top = a.pos[1] + a.size[1] * 0.5;
                let mut space = a.size;
                space[1] = actors
                    .iter()
                    .filter(|b| {
                        b.id != a.id
                            && (b.kind == "solid" || b.tags.iter().any(|tag| tag == "roof"))
                            && !b.tags.iter().any(|tag| tag == "item" || tag == "dynamic")
                            && [0, 2].into_iter().all(|d| {
                                (a.pos[d] - b.pos[d]).abs() < (a.size[d] + b.size[d]) * 0.5
                            })
                    })
                    .map(|b| b.pos[1] - b.size[1] * 0.5 - top)
                    .filter(|v| *v >= 0.)
                    .fold(f32::INFINITY, f32::min);
                // A zero-size draft has no usable authoring dimensions yet.
                if space[0] > 0. && space[2] > 0. {
                    self.layout.tops.insert(a.id.clone(), dimensions(space));
                }
            } else if self.records.get(&a.id).is_some_and(|r| r.portable)
                && a.size.iter().all(|v| *v > 0.)
            {
                self.layout
                    .footprints
                    .insert(a.id.clone(), dimensions(a.size));
            }
        }
    }

    pub(super) fn table_fit(&self, id: &str, key: &str) -> bool {
        let Some(top) = self.layout.tops.get(id) else {
            return self.records[key].volume() <= 5000;
        };
        // Runtime-produced objects have no actor mesh. Only those use an
        // equivalent cube calculated from the item's outer volume.
        let object = self.layout.footprints.get(key).copied().unwrap_or_else(|| {
            let side = ((self.records[key].volume() as f32).cbrt() * 10.).ceil() as u32;
            [side; 3]
        });
        object
            .iter()
            .zip(top)
            .all(|(item, available)| item <= available)
    }

    pub(super) fn on_shelf(&self, id: &str, item: &Record) -> bool {
        !item.surface && self.records[id].selected_shelf() == item.shelf
    }

    pub(super) fn shelf_choices(&self, id: &str, out: &mut Vec<Choice>) {
        let r = &self.records[id];
        for n in 1..=r.shelves() {
            if n == r.selected_shelf() + 1 {
                continue;
            }
            let seen = r.progress & (1u32 << (n - 1)) != 0;
            out.push(action(
                format!("shelf:{n}"),
                format!("{n}번 칸 {}", if seen { "다시 보기" } else { "수색" }),
                if seen {
                    30
                } else if r.kind == "F03" {
                    120
                } else {
                    60
                },
                1,
            ));
        }
    }

    pub(super) fn select_shelf(&mut self, id: &str, n: u8, out: &mut Outcome) -> Effect {
        let shelf = self.record_mut(id);
        if n == 0 || n > shelf.shelves() || !shelf.open {
            return Err("열린 선반의 칸을 선택하세요".into());
        }
        shelf.charge = u32::from(n);
        shelf.progress |= 1u32 << (n - 1);
        let count = self
            .children(id)
            .filter(|(_, child)| self.on_shelf(id, child))
            .count();
        out.text = format!("{n}번 칸 · {count}개 확인");
        Ok(())
    }

    pub(super) fn validate_layout(&self, original: &Self) -> Effect {
        if self.layout != original.layout {
            return Err("상판 치수가 장면과 다릅니다".into());
        }
        for (key, r) in &self.records {
            if r.shelf > 0
                && !matches!(&r.owner,Owner::Inside(parent) if !r.surface && self.records.get(parent).is_some_and(|p|r.shelf < p.shelves()))
            {
                return Err(format!("잘못된 선반 칸 {key}"));
            }
            if r.shelves() > 0
                && (r.charge > u32::from(r.shelves()) || r.progress >= (1u32 << r.shelves()))
            {
                return Err(format!("선반 수색 정보 오류 {key}"));
            }
        }
        Ok(())
    }
}
