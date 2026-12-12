//! The preview owns no project files. Only an explicit import action passes
//! a destination to the CLI. Offsets for imports always refer to supported items.
use super::{Action, Job, Project, Studio, ui::library};
use bevy::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

const PAGE: usize = 12;
const BATCH: usize = 100;

#[derive(Deserialize)]
pub(super) struct Entry {
    pub path: String,
    pub kind: String,
    pub supported: bool,
}
#[derive(Deserialize, Default)]
pub(super) struct Listing {
    pub fingerprint: String,
    pub total: usize,
    pub supported: usize,
    pub items: Vec<Entry>,
}

pub(super) struct Archive {
    pub path: PathBuf,
    stamp: (u64, Option<SystemTime>),
    pub listing: Listing,
    pub offset: usize,
    pub selected: Option<usize>,
    pub batch: usize,
    pub done: BTreeSet<usize>,
}

pub(super) fn accepts(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ext.eq_ignore_ascii_case("unitypackage") || ext.eq_ignore_ascii_case("zip")
    })
}

fn stamp(path: &Path) -> Result<(u64, Option<SystemTime>), String> {
    let metadata = fs::metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() || !accepts(path) {
        return Err("Expected a local .unitypackage or .zip file".into());
    }
    Ok((metadata.len(), metadata.modified().ok()))
}

impl Archive {
    pub fn len(&self) -> usize {
        if self.listing.supported == 0 {
            self.listing.total
        } else {
            self.listing.supported
        }
    }
    pub fn can_import(&self) -> bool {
        self.selected
            .is_some_and(|i| i < self.listing.supported && !self.done.contains(&i))
    }
    pub fn next(&self) -> usize {
        self.offset + self.listing.items.len()
    }
    pub fn can_next(&self) -> bool {
        self.next() > self.offset && self.next() < self.len()
    }
    pub fn batch_end(&self) -> usize {
        (self.batch + BATCH).min(self.listing.supported)
    }
    pub fn can_batch(&self) -> bool {
        self.batch < self.listing.supported
    }
}

impl Studio {
    pub(super) fn inspect_archive(&mut self, path: PathBuf) -> Result<(), String> {
        let archive = Archive {
            stamp: stamp(&path)?,
            path,
            listing: Listing::default(),
            offset: 0,
            selected: None,
            batch: 0,
            done: BTreeSet::new(),
        };
        self.archive = Some(archive);
        self.archive_command(Action::List {
            offset: 0,
            supported: true,
        })
    }

    fn archive_command(&mut self, action: Action) -> Result<(), String> {
        let a = self.archive.as_ref().ok_or("Missing archive")?;
        if stamp(&a.path)? != a.stamp {
            return Err(self
                .tr(
                    "파일이 변경됐습니다. 다시 놓아 목록을 갱신하세요.",
                    "The archive changed. Drop it again to refresh the list.",
                )
                .into());
        }
        self.job = Some(Job::archive(
            action,
            &a.path,
            self.project.as_ref(),
            &a.listing.fingerprint,
        )?);
        Ok(())
    }

    pub(super) fn archive_result(
        &mut self,
        action: Action,
        root: PathBuf,
        report: Result<Value, String>,
    ) -> Result<(), String> {
        let report = report.map_err(|e| format!("{e}\n{}", root.display()))?;
        match action {
            Action::List { offset, supported } => {
                let page: Listing = serde_json::from_value(report).map_err(|e| e.to_string())?;
                if page.fingerprint.is_empty()
                    || self.archive.as_ref().is_some_and(|a| {
                        !a.listing.fingerprint.is_empty()
                            && a.listing.fingerprint != page.fingerprint
                    })
                {
                    return Err(self
                        .tr(
                            "패키지 목록이 변경됐습니다. 파일을 다시 놓아 주세요.",
                            "The archive listing changed. Drop the file again.",
                        )
                        .into());
                }
                if supported && page.supported == 0 && page.total > 0 {
                    return self.archive_command(Action::List {
                        offset: 0,
                        supported: false,
                    });
                }
                if page.items.len() > PAGE
                    || supported && page.items.iter().any(|item| !item.supported)
                {
                    return Err("Unexpected Unity archive listing".into());
                }
                let a = self.archive.as_mut().ok_or("Missing archive")?;
                let unsupported = page.supported == 0;
                if !unsupported && page.items.is_empty() {
                    return Err("Empty supported page".into());
                }
                a.listing = page;
                a.selected = None;
                a.offset = offset;
                let path = a.path.display().to_string();
                let tip = if unsupported {
                    self.tr(
                        "지원 파일이 없습니다. 내부 패키지나 원본 파일을 확인하세요.",
                        "No supported files. Check for nested packages or source files.",
                    )
                } else {
                    self.tr("행을 선택한 뒤 가져오세요. 일괄 작업은 표시된 번호 범위 전체에 적용됩니다.",
                        "Select a row for one file. Batch import includes the entire numbered range.")
                };
                let folder = self
                    .project
                    .as_ref()
                    .map(|p| p.root.display().to_string())
                    .unwrap_or_else(|| {
                        self.tr(
                            "확인 후 원본 옆에 새 폴더 생성",
                            "Create a new sibling folder on confirmation",
                        )
                        .into()
                    });
                self.status(
                    format!(
                        "{tip}\n{}   {folder}\n{}   {path}",
                        self.tr("대상", "To"),
                        self.tr("원본", "From")
                    ),
                    unsupported,
                );
            }
            Action::Import { offset, limit } => {
                #[derive(Deserialize)]
                struct ResultCounts {
                    imported: usize,
                    skipped: usize,
                    failed: usize,
                    available: usize,
                }
                let counts: ResultCounts =
                    serde_json::from_value(report).map_err(|e| e.to_string())?;
                let ResultCounts {
                    imported,
                    skipped,
                    failed,
                    available,
                } = counts;
                self.project = Some(Project::open(root.clone())?);
                if let Some(a) = self.archive.as_mut() {
                    a.selected = None;
                    if limit == 1 && imported == 1 {
                        a.done.insert(offset);
                    }
                    if limit == BATCH {
                        // A broken item in one range must not block later ranges.
                        if failed == 0 && skipped == 0 {
                            a.done.extend(offset..offset + imported);
                        }
                        a.batch = (offset + BATCH).min(a.listing.supported);
                    }
                }
                let summary = if self.korean {
                    format!(
                        "가져옴 {imported}    건너뜀 {skipped}    실패 {failed}    전체 지원 {available}"
                    )
                } else {
                    format!(
                        "Imported {imported}    Skipped {skipped}    Failed {failed}    Available {available}"
                    )
                };
                if self
                    .archive
                    .as_ref()
                    .is_some_and(|a| !a.can_batch() && failed == 0)
                {
                    self.archive = None;
                }
                self.status(format!("{summary}\n{}", root.display()), failed != 0);
            }
            _ => return Err("Expected an archive command".into()),
        }
        Ok(())
    }

    pub(super) fn archive_input(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        clicked: bool,
    ) -> Result<(), String> {
        let Some(a) = &self.archive else {
            return Ok(());
        };
        let pressed = |button| clicked && library::over(self, button);
        let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        if keys.just_pressed(KeyCode::Escape) || pressed(0) {
            self.archive = None;
            if let Some(p) = &self.project {
                self.status(p.root.display().to_string(), false);
                self.include_unmet();
            } else {
                self.status(String::new(), false);
            }
            return Ok(());
        }
        if (keys.just_pressed(KeyCode::ArrowLeft) || pressed(1)) && a.offset > 0 {
            return self.archive_command(Action::List {
                offset: a.offset.saturating_sub(PAGE),
                supported: a.listing.supported != 0,
            });
        }
        if (keys.just_pressed(KeyCode::ArrowRight) || pressed(2)) && a.can_next() {
            return self.archive_command(Action::List {
                offset: a.next(),
                supported: a.listing.supported != 0,
            });
        }
        if (keys.just_pressed(KeyCode::Enter) && ctrl || pressed(4)) && a.can_batch() {
            return self.archive_command(Action::Import {
                offset: a.batch,
                limit: BATCH,
            });
        }
        if (keys.just_pressed(KeyCode::Enter) && !ctrl || pressed(3)) && a.can_import() {
            return self.archive_command(Action::Import {
                offset: a.selected.unwrap(),
                limit: 1,
            });
        }
        let selected = a.selected.map(|n| n - a.offset);
        let row = if clicked {
            library::row_at(self)
        } else if keys.just_pressed(KeyCode::ArrowDown) {
            Some(
                selected
                    .map_or(0, |i| i + 1)
                    .min(a.listing.items.len().saturating_sub(1)),
            )
        } else if keys.just_pressed(KeyCode::ArrowUp) {
            Some(selected.unwrap_or(a.listing.items.len()).saturating_sub(1))
        } else {
            None
        };
        if let Some(index) = row
            && let Some(entry) = a.listing.items.get(index)
        {
            let target = a.offset + index;
            let path = entry.path.clone();
            let selectable = entry.supported && !a.done.contains(&target);
            self.archive.as_mut().unwrap().selected = selectable.then_some(target);
            let target = self
                .project
                .as_ref()
                .map(|p| p.root.display().to_string())
                .unwrap_or_else(|| {
                    self.tr("파일 옆 새 프로젝트", "New adjacent project")
                        .into()
                });
            self.status(
                format!("{path}\n{}   {target}", self.tr("대상", "To")),
                false,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listing_never_imports_without_confirmation() {
        let file =
            std::env::temp_dir().join(format!("local archive test {}.ZIP", std::process::id()));
        fs::File::create_new(&file).unwrap();
        let mut studio = Studio {
            archive: Some(Archive {
                stamp: stamp(&file).unwrap(),
                path: file.clone(),
                listing: Listing::default(),
                offset: 0,
                selected: None,
                batch: 0,
                done: BTreeSet::new(),
            }),
            ..Default::default()
        };
        studio.archive_result(Action::List{offset:12,supported:true},file.clone(),Ok(serde_json::json!({
            "fingerprint":"preview-id","total":160,"supported":103,"items":[{"path":"Assets/섬/Cloud.png","kind":"image","supported":true}]
        }))).unwrap();
        studio.cursor = Some(Vec2::new(230., 223.));
        studio.archive_input(&ButtonInput::default(), true).unwrap();
        let archive = studio.archive.as_ref().unwrap();
        assert_eq!(archive.listing.fingerprint, "preview-id");
        assert_eq!(archive.selected, Some(12));
        assert!(archive.can_import());
        assert_eq!(archive.batch_end(), 100);
        assert!(studio.job.is_none());
        fs::remove_file(file).unwrap();
    }
}
