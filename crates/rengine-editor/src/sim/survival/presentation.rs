//! Compose the player-visible world from observations. No unobserved live
//! transform, source event or interaction handle is handed to the renderer.
use super::*;

fn shade(hex: &str, tone: u8) -> String {
    let c = u32::from_str_radix(hex.get(1..7).unwrap_or("507080"), 16).unwrap_or(0x507080);
    let (r, g, b) = (c >> 16, (c >> 8) & 255, c & 255);
    let l = (r * 3 + g * 6 + b) / 10;
    let (r, g, b) = match tone {
        0 => ((l + r) / 10 + 8, (l + g) / 9 + 16, (l + b) / 8 + 24),
        1 => (r * 2 / 5, g / 2, b * 3 / 5 + 12),
        2 => (r / 2, g * 3 / 5, b * 3 / 4 + 8),
        _ => (r, g, b),
    };
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn block(id: String, p: Vec3, size: [f32; 3], color: &str, yaw: f32) -> Actor {
    Actor {
        id,
        pos: p.to_array(),
        size,
        color: color.into(),
        yaw,
        ..Default::default()
    }
}

fn person(a: &Actor) -> bool {
    a.kind == "npc" && matches!(kind(a), "L01" | "L02" | "L03")
}

// Only the first emitted fragment represents an object. Other fragments are
// anonymous props to observation(), as are the normal body parts of an NPC.
fn emit(cone: &vision::Cone, scene: &Scene, a: &Actor, owner: &str, out: &mut Vec<Actor>) {
    let first = out.len();
    cone.fragments(scene, a, owner, |p, size, key| {
        let mut b = if out.len() == first {
            a.clone()
        } else {
            let mut part = block(
                format!("@part/{key}/{}", a.id),
                p,
                size.to_array(),
                &a.color,
                a.yaw,
            );
            part.shape.clone_from(&a.shape);
            part
        };
        b.pos = p.to_array();
        b.size = size.to_array();
        out.push(b);
        false
    });
}

impl State {
    pub(super) fn has_geometry(&self, a: &Actor, cone: &vision::Cone) -> bool {
        if person(a) {
            let mut parts = Vec::new();
            self.figure(a, a.yaw, Some(cone), &mut parts);
            !parts.is_empty()
        } else {
            cone.fragments(&self.scene, a, &a.id, |_, _, _| true)
        }
    }

    pub(in crate::sim) fn frame(&self, sim: &Simulation, s: &mut Snapshot) {
        s.vehicle = self.rider().unwrap_or("").into();
        s.vars.insert("camera_yaw".into(), self.camera);
        s.vars.insert("zoom".into(), self.zoom);
        s.vars.insert("panel".into(), self.panel);
        s.vars.insert("paused".into(), self.paused as i32);
        s.vars.insert("world_minute".into(), self.minute() as i32);
        s.vars.insert("stamina".into(), self.stamina.round() as i32);
        s.vars.insert("thirst".into(), self.thirst.round() as i32);
        s.vars.insert(
            "tank_known_ml".into(),
            self.last_tank.map_or(-1, |(_, n)| n as i32),
        );
        s.vars.insert(
            "personal_ml".into(),
            self.inventory.water("@personal") as i32,
        );
        s.message = if self.notice_until >= self.ticks {
            self.notice.clone()
        } else {
            String::new()
        };
        s.zones.clear();
        s.flags.clear();
        s.effects.clear();
        s.events.retain(|e| {
            matches!(e.name.as_str(), "start" | "interact" | "won" | "lost")
                || e.name == "signal"
                    && matches!(e.source.as_str(), "water_stored" | "pump_started")
        });
        self.labels(sim, s);
        let hero = sim.actor(&sim.player);
        if s.phase == "title"
            && let Some(cfg) = sim
                .game
                .survival
                .as_ref()
                .filter(|c| !c.title_models.is_empty())
        {
            // Menu meshes are never selectable, audible or collision participants.
            let mut anchor = hero.clone();
            anchor.pos = [0., 0.9, 0.];
            anchor.tags = vec!["anchor".into()];
            s.actors.push(anchor);
            for (i, m) in cfg.title_models.iter().enumerate() {
                let mut prop = block(format!("title.{i}"), pos(m), m.size, &m.color, m.yaw);
                prop.shape = m.shape.clone();
                if tag(m, "unlit") {
                    prop.tags.push("unlit".into());
                }
                s.actors.push(prop);
            }
            return;
        }
        let at = pos(hero);
        let ground = self.sight.surface_cache.get_or_init(|| {
            let mut result = vec![];
            self.floors(at, &mut result);
            result
        });
        s.actors.extend_from_slice(ground);
        let front = dir(self.camera as f32);
        let camera = at - flat(front) * 6. + Vec3::Y * 4.7;
        for (idx, a) in &self.scene.pieces {
            if (pos(a) - at).xz().length_squared() > 42. * 42. {
                continue;
            }
            let def = &sim.game.actors[*idx];
            let Some(open) = self.memory.known.get(&a.id) else {
                continue;
            };
            let current = self.sight.current.contains(&a.id);
            let mut b = if !current && !*open && matches!(kind(a), "A04" | "A05") {
                def.clone()
            } else {
                a.clone()
            };
            if !current {
                if let Some((at, size)) = self.memory.poses.get(&def.id) {
                    b.pos = *at;
                    b.size = *size;
                }
                if *open
                    && matches!(
                        kind(a),
                        "A06"
                            | "A07"
                            | "A08"
                            | "A10"
                            | "A15"
                            | "A16"
                            | "A17"
                            | "A18"
                            | "W09"
                            | "N11"
                    )
                {
                    continue;
                }
                b.tags = vec!["unlit".into(), "memory".into()];
                b.kind = "prop".into();
                b.asset.clear();
                b.color = shade(&b.color, 0);
            } else if self.dark() && !self.flash && !self.lamp {
                b.color = shade(&b.color, 1);
            }
            if kind(a) == "A09" && self.cleared.contains(&a.id) && current {
                b.color = "#82B4AE".into();
            }
            // Cutaway is visual only. Occlusion and collision still see the full wall.
            let ray = camera - at;
            let rel = pos(&b) - at;
            let t = rel.xz().dot(ray.xz()) / ray.xz().length_squared();
            if t > 0.
                && t < 1.
                && b.size[1] > 1.3
                && rel.xz().distance(ray.xz() * t) < 1.25 + b.size[0].min(b.size[2]) * 0.5
            {
                b.pos[1] -= b.size[1] * 0.425;
                b.size[1] *= 0.15;
            }
            if tag(a, "glass") && !tag(&b, "memory") {
                b.color = "#9FDDE44A".into();
            }
            if self.sight.targets.first() == Some(&a.id) && current {
                let v = Vec3::new(b.pos[0], b.pos[1] + b.size[1] / 2. + 0.19, b.pos[2]);
                let mut dot = block("cursor.tip".into(), v, [0.16, 0.16, 0.16], "#FFCB66", 45.);
                dot.tags.push("unlit".into());
                s.actors.push(dot);
            }
            s.actors.push(b);
        }
        // A retracted curtain or sliding door has no solid mesh, but its
        // original handle remains available and its old silhouette is remembered.
        for id in &self.open {
            let Some(a) = sim.game.actor(id) else {
                continue;
            };
            if !matches!(
                kind(a),
                "A06" | "A07" | "A08" | "A10" | "A15" | "A16" | "A17" | "A18" | "W09" | "N11"
            ) {
                continue;
            }
            if self.memory.known.get(id) == Some(&false) {
                let mut b = a.clone();
                b.color = shade(&a.color, 0);
                b.kind = "prop".into();
                b.tags = vec!["memory".into(), "unlit".into()];
                s.actors.push(b);
            } else if self.sight.cone.object(&self.scene, a, id) {
                let mut b = a.clone();
                let axis = if b.size[0] > b.size[2] { 0 } else { 2 };
                b.pos[axis] -= b.size[axis] * 0.44;
                b.size[axis] *= 0.12;
                s.actors.push(b);
            }
        }
        // Never reuse a previous frame's dynamic visibility. An action can
        // change stance, sleep, lighting or position after the last perception.
        let cone = self.cone(sim);
        let dynamic_start = s.actors.len();
        for idx in &self.scene.dynamic {
            let a = sim.actor(&sim.game.actors[*idx].id);
            if !self.inventory.available(&a.id) {
                continue;
            }
            if person(a) {
                self.figure(a, a.yaw, Some(&cone), &mut s.actors);
            } else {
                // The renderer can only guarantee the bounds of the primitive.
                // A model, rig or effect may extend beyond them.
                let first = s.actors.len();
                emit(&cone, &self.scene, a, &a.id, &mut s.actors);
                let Some(b) = s.actors.get_mut(first) else {
                    continue;
                };
                b.path.clear();
                b.rig.clear();
                b.effect.clear();
                if !b.asset.is_empty()
                    && sim
                        .game
                        .assets
                        .iter()
                        .any(|asset| asset.id == b.asset && asset.kind == "model")
                {
                    b.asset.clear();
                }
                b.tags.retain(|t| t != "dynamic" && t != "interactive");
                if b.tags.is_empty()
                    || !self.sight.targets.contains(&a.id)
                    || self.sight.cone != cone
                {
                    b.tags = vec!["visible".into()];
                }
            }
        }
        // A late movement must not leave a prompt or menu row for a target
        // that no longer has a visible representative. Onboard controls refer
        // to the player's own seat, even when the vehicle is fully in shadow.
        let stale = |id: &String| {
            self.rider() != Some(id.as_str())
                && moving(sim.actor(id))
                && (self.sight.cone != cone
                    || !s.actors[dynamic_start..].iter().any(|a| &a.id == id))
        };
        if self.panel == 2 && self.sight.targets.iter().any(&stale) {
            s.labels
                .retain(|key, _| !key.starts_with("@survival.line") && key != "@survival.panel");
        } else if self.sight.targets.first().is_some_and(stale) {
            s.labels.remove("@survival.prompt");
        }
        self.figure(hero, s.yaw, None, &mut s.actors);
    }
    fn floors(&self, at: Vec3, out: &mut Vec<Actor>) {
        // Combine adjacent visible cells. The mesh never crosses a fog boundary.
        let r = (self.zoom as f32 * 1.36 * 4.) as i32;
        let x0 = (at.x * 4.) as i32 - r;
        let z0 = (at.z * 4.) as i32 - r;
        let width = (2 * r + 1) as usize;
        let mut coverage = vec![0u8; width * width];
        let mut materials = vec![u32::MAX; width * width];
        for (layer, height) in [(0, 0.), (1, 3.6)] {
            if layer == 1 && !self.scene.ground.iter().any(|a| kind(a) == "A13") {
                continue;
            }
            // Expand only the memory words in the viewport, once. A zero
            // cell stays unknown even when it has an authored floor material.
            coverage.fill(0);
            materials.fill(u32::MAX);
            for bx in x0.div_euclid(8)..=(x0 + 2 * r).div_euclid(8) {
                for bz in z0.div_euclid(8)..=(z0 + 2 * r).div_euclid(8) {
                    let (key, _) = vision::cell(bx * 8, bz * 8, layer);
                    let Some(&word) = self.memory.floors.get(&key) else {
                        continue;
                    };
                    let mut mask = word;
                    let current = self.sight.floor.get(&key).copied().unwrap_or_default();
                    while mask != 0 {
                        let bit = mask.trailing_zeros() as i32;
                        let col = (bx * 8 + bit % 8 - x0) as usize;
                        let row = (bz * 8 + bit / 8 - z0) as usize;
                        if col < width && row < width {
                            coverage[row * width + col] = 1 + ((current >> bit) & 1) as u8;
                        }
                        mask &= mask - 1;
                    }
                }
            }
            if !coverage.contains(&1) && !coverage.contains(&2) {
                continue;
            }
            // Later authored floor coverings override earlier ones. This
            // rasterisation uses the same cell centres as the sight test.
            for (i, a) in self.scene.ground.iter().enumerate() {
                if (kind(a) == "A13") != (layer == 1) {
                    continue;
                }
                let span = |axis: usize, origin: i32| {
                    let center = a.pos[axis] * 4. - 0.5;
                    let radius = a.size[axis] * 2.;
                    let lo = ((center - radius).ceil() as i32 - origin).clamp(0, width as i32);
                    let hi = ((center + radius).floor() as i32 - origin + 1).clamp(0, width as i32);
                    lo as usize..hi as usize
                };
                let cols = span(0, x0);
                if cols.is_empty() {
                    continue;
                }
                for row in span(2, z0) {
                    materials[row * width + cols.start..row * width + cols.end].fill(i as u32);
                }
            }
            let mut previous = vec![None; width];
            for z in z0..=z0 + 2 * r {
                let row = (z - z0) as usize * width;
                let wz = (z as f32 + 0.5) * 0.25;
                let mut left = x0;
                let mut run = None;
                for x in x0..=x0 + 2 * r + 1 {
                    let index = row + (x - x0) as usize;
                    let state = if x <= x0 + 2 * r && coverage[index] != 0 {
                        Some((coverage[index] == 2, materials[index]))
                    } else {
                        None
                    };
                    if run == state {
                        continue;
                    }
                    if let Some((lit, src)) = run {
                        // Adjacent equal rows form one box. Never extend a
                        // rectangle across an unobserved cell or storey.
                        let slot = &mut previous[(left - x0) as usize];
                        if let Some((last, end, style, index)) = slot
                            && *last == z - 1
                            && *end == x
                            && *style == (lit, src)
                        {
                            let b: &mut Actor = &mut out[*index];
                            b.pos[2] += 0.125;
                            b.size[2] += 0.25;
                            *last = z;
                            left = x;
                            run = state;
                            continue;
                        }
                        *slot = Some((z, x, (lit, src), out.len()));
                        let base = self.scene.ground.get(src as usize);
                        let water =
                            lit && base.is_some_and(|a| kind(a) == "W07") && self.depth() >= 0.15;
                        let color = if water {
                            "#427F94"
                        } else {
                            base.map_or("#667878", |a| a.color.as_str())
                        };
                        let y = if water { self.depth() * 0.37 } else { height };
                        let mut b = block(
                            format!("ground/{layer}/{z}/{left}"),
                            Vec3::new((left + x) as f32 * 0.125, y - 0.05, wz),
                            [(x - left) as f32 * 0.25 + 0.001, 0.1, 0.251],
                            &shade(
                                color,
                                if !lit {
                                    0
                                } else if self.dark() {
                                    2
                                } else {
                                    3
                                },
                            ),
                            0.,
                        );
                        b.tags = vec!["ground".into()];
                        if !lit {
                            b.tags.push("unlit".into());
                            b.tags.push("memory".into());
                        }
                        out.push(b);
                    }
                    left = x;
                    run = state;
                }
            }
        }
    }
    fn figure(&self, a: &Actor, yaw: f32, cone: Option<&vision::Cone>, out: &mut Vec<Actor>) {
        if cone.is_some_and(|c| !c.may_see_figure(&self.scene, a)) {
            return;
        }
        let hero = cone.is_none();
        let base = pos(a) - Vec3::Y * a.size[1] * 0.5;
        let f = flat(dir(yaw));
        let right = Vec3::new(-f.z, 0., f.x);
        let bent = if (hero && self.low) || kind(a) == "L02" {
            0.68
        } else {
            1.
        };
        let walking = if hero {
            self.walking
        } else {
            self.agents.iter().any(|b| b.id == a.id && b.walking)
        };
        let stride = if walking {
            (self.ticks as f32 * if hero { 0.18 } else { 0.08 }).sin() * 0.17
        } else {
            0.
        };
        let mut anchor = a.clone();
        anchor.tags = vec!["anchor".into()];
        anchor.path.clear();
        anchor.yaw = yaw;
        let first = out.len();
        out.push(anchor);
        let skin = if hero { "#F3BF88" } else { "#95A488" };
        let top = if hero { "#ED803E" } else { a.color.as_str() };
        let mut part = |id: &str, x: f32, y: f32, z: f32, size: [f32; 3], color: &str| {
            let p = base + right * x + Vec3::Y * y * bent + f * z;
            let mut body = block(format!("{}/{}", a.id, id), p, size, color, yaw);
            if let Some(c) = cone {
                body.size[1] *= bent;
                emit(c, &self.scene, &body, &a.id, out);
            } else {
                out.push(body);
            }
        };
        part("hips", 0., 0.75, 0., [0.39, 0.2, 0.29], "#303F4C");
        part("coat", 0., 1.1, 0., [0.44, 0.58, 0.32], top);
        part("head", 0., 1.58, 0.035, [0.32, 0.33, 0.3], skin);
        part("hair", 0., 1.74, 0., [0.35, 0.13, 0.34], "#343036");
        for i in [-1., 1.] {
            let side = if i > 0. { "r" } else { "l" };
            part(
                &format!("shin{side}"),
                0.115 * i,
                0.42,
                i * stride * 0.5,
                [0.18, 0.55, 0.22],
                "#354A60",
            );
            part(
                &format!("foot{side}"),
                0.115 * i,
                0.13,
                i * stride + 0.065,
                [0.19, 0.2, 0.34],
                "#1A2D3B",
            );
            part(
                &format!("arm{side}"),
                0.28 * i,
                1.17,
                -i * stride * 0.5,
                [0.14, 0.4, 0.2],
                top,
            );
            part(
                &format!("hand{side}"),
                0.28 * i,
                0.94,
                if hero { -i * stride + 0.12 } else { 0.28 },
                [0.14, 0.17, 0.17],
                skin,
            );
        }
        if hero {
            part("cap", 0., 1.75, 0.14, [0.4, 0.07, 0.36], "#F4A93E");
            part("bag", 0., 1.1, -0.21, [0.4, 0.5, 0.22], "#1C525A");
            part("strap", 0., 1.23, -0.33, [0.34, 0.075, 0.05], "#EBCA80");
            if self.inventory.held().is_some() {
                part("carried", 0., 0.91, 0.4, [0.48, 0.55, 0.3], "#58C4C9");
            }
            for i in [-1., 1.] {
                let p = base + f * 0.72 + right * 0.065 * i + Vec3::Y * 0.055;
                let mut marker = block(
                    format!("heading{i}"),
                    p,
                    [0.043, 0.035, 0.24],
                    "#FFE085",
                    yaw - 35. * i,
                );
                marker.tags = vec!["unlit".into()];
                out.push(marker);
            }
        } else if out.len() == first + 1 {
            // An oversized broad-phase box is insufficient evidence of a
            // visible actor, particularly when the NPC is crouching.
            out.pop();
        } else {
            // The hidden anchor supplies one stable observation ID. Its
            // snapshot bounds must not disclose the unseen centre of the NPC.
            out[first].pos = out[first + 1].pos;
            out[first].size = out[first + 1].size;
        }
    }
}
