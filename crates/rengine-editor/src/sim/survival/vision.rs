//! Line tests in world space. Never use the camera or the set of rendered
//! actors for physics. The occluder index is rebuilt on structural edits only.
use super::*;
use bevy::math::IVec2;

#[cfg(test)]
#[path = "tests/visibility.rs"]
mod visibility;

#[derive(Clone, Copy, PartialEq)]
enum Coverage {
    Hidden,
    SplitHorizontal,
    Split,
    Visible,
}

#[derive(Clone)]
struct Box3 {
    min: Vec3,
    max: Vec3,
    id: String,
    solid: bool,
    opaque: bool,
    glass: bool,
    wall: bool,
}
impl Box3 {
    fn new(a: &Actor) -> Self {
        let half = Vec3::from_array(a.size) * 0.5;
        Self {
            min: pos(a) - half,
            max: pos(a) + half,
            id: a.id.clone(),
            solid: a.kind == "solid" && kind(a) != "A08",
            opaque: tag(a, "opaque")
                || matches!(
                    kind(a),
                    "A02" | "A04" | "A05" | "A08" | "A13" | "A17" | "F03" | "N01"
                ),
            wall: matches!(kind(a), "A02" | "A13"),
            glass: tag(a, "glass") || matches!(kind(a), "A06" | "A07"),
        }
    }
    fn contains(&self, p: Vec3) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.z >= self.min.z && p.z <= self.max.z
    }
    fn overlap(&self, p: Vec3, half: Vec3) -> bool {
        (p + half).cmpgt(self.min + Vec3::splat(0.001)).all()
            && (p - half).cmplt(self.max - Vec3::splat(0.001)).all()
    }
    fn crosses(&self, from: Vec3, inverse: Vec3) -> bool {
        let a = (self.min - from) * inverse;
        let b = (self.max - from) * inverse;
        a.min(b).max_element().max(0.) < a.max(b).min_element().min(0.9999)
    }
    // At t all rays from the eye to a target box occupy the interval
    // from + t * (delta +/- half). Intersect its three slab intervals.
    // Negative half sizes instead test whether the entire bundle is inside
    // this blocker at a common t. A thin post between corner rays counts.
    fn intersects_bundle(&self, from: Vec3, delta: Vec3, half: Vec3) -> bool {
        let mut enter = 0_f32;
        let mut exit = 1_f32;
        for axis in 0..3 {
            for (speed, distance) in [
                (delta[axis] + half[axis], self.min[axis] - from[axis]),
                (half[axis] - delta[axis], from[axis] - self.max[axis]),
            ] {
                // speed * t >= distance
                if speed > 0. {
                    enter = enter.max(distance / speed);
                } else if speed < 0. {
                    exit = exit.min(distance / speed);
                } else if distance > 0. {
                    return false;
                }
                if enter > exit {
                    return false;
                }
            }
        }
        true
    }
}
fn reciprocal(d: Vec3) -> Vec3 {
    Vec3::select(
        d.abs().cmplt(Vec3::splat(1e-7)),
        Vec3::splat(1e8),
        d.recip(),
    )
}

/// The editable world is bounded to 256 m in each direction. A compact
/// index makes empty 4 m cells a single lookup on each traversed ray.
#[derive(Default)]
struct Bins {
    offsets: Vec<u16>,
    cells: Vec<Vec<usize>>,
}
impl Bins {
    const WIDTH: usize = 133;
    fn index(x: i32, z: i32) -> usize {
        (x + 66) as usize * Self::WIDTH + (z + 66) as usize
    }
    fn add(&mut self, x: i32, z: i32, object: usize) {
        if self.offsets.is_empty() {
            self.offsets.resize(Self::WIDTH * Self::WIDTH, 0);
        }
        let slot = &mut self.offsets[Self::index(x, z)];
        if *slot == 0 {
            self.cells.push(Vec::new());
            *slot = self.cells.len() as u16;
        }
        self.cells[*slot as usize - 1].push(object);
    }
    #[inline]
    fn get(&self, p: &IVec2) -> Option<&[usize]> {
        if !(-66..=66).contains(&p.x) || !(-66..=66).contains(&p.y) {
            return None;
        }
        let slot = *self.offsets.get(Self::index(p.x, p.y))?;
        (slot != 0).then(|| self.cells[slot as usize - 1].as_slice())
    }
}

#[derive(Default)]
pub(super) struct Scene {
    boxes: Vec<Box3>,
    bins: Bins,
    roofs: Vec<Box3>,
    // A rotated opaque mesh may project beyond its axis-aligned collider.
    // Preserve the original physics bounds and additionally test its local box.
    turned: Vec<(Box3, Vec3, Vec3)>,
    bridges: Vec<Box3>,
    low: Vec<Box3>,
    mud: Vec<Box3>,
    brush: Vec<Box3>,
    smoke: Vec<Box3>,
    pub(super) ground: Vec<Actor>,
    pub(super) pieces: Vec<(usize, Actor)>,
    pub(super) dynamic: Vec<usize>,
    pub(super) interact: Vec<usize>,
    lamps: Vec<(Vec3, bool)>,
}
fn bin(p: Vec3) -> IVec2 {
    (p.xz() / 4.).floor().as_ivec2()
}
impl Scene {
    fn track_rotation(&mut self, a: &Actor, bounds: &Box3) {
        if a.yaw != 0. {
            self.turned
                .push((bounds.clone(), pos(a), -flat(dir(a.yaw))));
        }
    }

    pub(super) fn build(sim: &Simulation, s: &State) -> Self {
        let mut scene = Self::default();
        for (idx, def) in sim.game.actors.iter().enumerate() {
            let mut a = sim.actor(&def.id).clone();
            if a.kind == "player" || sim.state.hidden.contains(&a.id) {
                continue;
            }
            if tag(&a, "roof") || kind(&a) == "A03" {
                let roof = Box3::new(&a);
                scene.track_rotation(&a, &roof);
                scene.roofs.push(roof);
                continue;
            }
            if kind(&a) == "F14" && !s.inventory.discoverable(&a.id) {
                continue;
            }
            if kind(&a) != "F17" && (tag(&a, "interactive") || tag(&a, "item")) {
                scene.interact.push(idx);
            }
            if matches!(kind(&a), "E02" | "E04") {
                scene.lamps.push((pos(&a), kind(&a) == "E02"));
            }
            if s.open.contains(&a.id) {
                match kind(&a) {
                    "A04" | "A05" => {
                        let k = if a.size[0] > a.size[2] { 0 } else { 2 };
                        let half = a.size[k] / 2.;
                        a.pos[k] -= half;
                        a.pos[2 - k] += if s.reversed.contains(&a.id) {
                            -half
                        } else {
                            half
                        };
                        a.size.swap(0, 2);
                    }
                    "A06" | "A07" | "A08" | "A10" | "A16" | "A17" | "A15" | "A18" | "W09"
                    | "N11" => continue,
                    _ => {}
                }
            }
            let b = Box3::new(&a);
            if b.opaque
                && !b.glass
                && (!moving(&a)
                    || (b.solid
                        && s.rider() != Some(a.id.as_str())
                        && s.inventory.available(&a.id)))
            {
                scene.track_rotation(&a, &b);
            }
            match kind(&a) {
                "N03" => scene.mud.push(b.clone()),
                "N01" => scene.brush.push(b.clone()),
                "K17" if !s.cleared.contains(&a.id) => scene.smoke.push(b.clone()),
                _ => {}
            }
            if kind(&a) == "W07" {
                scene.low.push(b.clone());
            }
            if kind(&a) == "A13" {
                scene.bridges.push(b.clone());
            }
            if matches!(kind(&a), "A01" | "W07" | "A13") {
                scene.ground.push(a);
                if !b.opaque {
                    continue;
                }
            } else if moving(&a) {
                scene.dynamic.push(idx);
                if s.rider() == Some(a.id.as_str()) {
                    continue;
                }
                if !b.solid || !s.inventory.available(&a.id) {
                    continue;
                }
            } else {
                // Long walls are revealed panel by panel, never by the building's bounding box.
                let nx = (a.size[0] / 1.25).ceil().clamp(1., 128.) as i32;
                let nz = (a.size[2] / 1.25).ceil().clamp(1., 128.) as i32;
                if nx * nz > 1 && !tag(&a, "interactive") && a.asset.is_empty() && a.shape == "box"
                {
                    for z in 0..nz {
                        for x in 0..nx {
                            let mut q = a.clone();
                            q.size[0] /= nx as f32;
                            q.size[2] /= nz as f32;
                            q.pos[0] = b.min.x + (x as f32 + 0.5) * q.size[0];
                            q.pos[2] = b.min.z + (z as f32 + 0.5) * q.size[2];
                            q.id = format!("{}.{x}.{z}", a.id);
                            scene.pieces.push((idx, q));
                        }
                    }
                } else {
                    scene.pieces.push((idx, a));
                }
            }
            if !b.solid && !b.opaque && !b.glass {
                continue;
            }
            let lo = bin(b.min).max(IVec2::splat(-66));
            let hi = bin(b.max).min(IVec2::splat(66));
            for x in lo.x..=hi.x {
                for y in lo.y..=hi.y {
                    scene.bins.add(x, y, scene.boxes.len());
                }
            }
            scene.boxes.push(b);
        }
        scene
    }
    pub(super) fn inside(&self, p: Vec3) -> bool {
        self.roofs.iter().any(|b| b.contains(p) && b.max.y > p.y)
    }
    pub(super) fn mud(&self, p: Vec3) -> bool {
        p.y < 2. && self.mud.iter().any(|b| b.contains(p))
    }
    pub(super) fn rough(&self, p: Vec3) -> bool {
        self.mud(p) || p.y < 2. && self.brush.iter().any(|b| b.contains(p))
    }
    pub(super) fn smoky(&self, p: Vec3) -> bool {
        p.y < 2. && self.smoke.iter().any(|b| b.contains(p))
    }
    pub(super) fn space_taken(&self, p: Vec3, size: Vec3, ignore: &str) -> bool {
        self.boxes
            .iter()
            .any(|b| b.solid && b.id != ignore && b.overlap(p, size * 0.5))
    }
    pub(super) fn low(&self, p: Vec3) -> bool {
        p.y < 2. && self.low.iter().any(|b| b.contains(p))
    }
    pub(super) fn bridge(&self, p: Vec3) -> bool {
        self.bridges.iter().any(|b| b.contains(p))
    }
    pub(super) fn blocked(&self, p: Vec3, r: f32, h: f32, ignore: &str) -> bool {
        let half = Vec3::new(r, h * 0.5, r);
        let lo = bin(p - half);
        let hi = bin(p + half);
        for x in lo.x..=hi.x {
            for z in lo.y..=hi.y {
                if self.bins.get(&IVec2::new(x, z)).is_some_and(|ids| {
                    ids.iter().any(|i| {
                        let b = &self.boxes[*i];
                        b.solid && b.id != ignore && b.overlap(p, half)
                    })
                }) {
                    return true;
                }
            }
        }
        false
    }
    pub(super) fn clear(&self, from: Vec3, to: Vec3, ignore: &str, hand: bool) -> bool {
        // 2D traversal through occupied bins. Each hit is tested in all three axes.
        let d = to - from;
        let inv = reciprocal(d);
        // Roof cutaways change the camera only. Skip this extra slab test
        // for floor rays and hand paths wholly below the lowest ceiling.
        if self.roofs.iter().any(|roof| {
            roof.id != ignore
                && from.y.max(to.y) >= roof.min.y
                && from.y.min(to.y) <= roof.max.y
                && roof.crosses(from, inv)
        }) {
            return false;
        }
        let mut cell = bin(from);
        let last = bin(to);
        let step = IVec2::new(if d.x < 0. { -1 } else { 1 }, if d.z < 0. { -1 } else { 1 });
        let corner = (cell + step.max(IVec2::ZERO)).as_vec2() * 4.;
        let mut edge = (corner - from.xz()) * inv.xz();
        let stride = inv.xz().abs() * 4.;
        for _ in 0..300 {
            if let Some(ids) = self.bins.get(&cell) {
                for i in ids {
                    let b = &self.boxes[*i];
                    if (if hand {
                        b.solid || b.glass
                    } else {
                        b.opaque && !b.glass
                    }) && b.id != ignore
                        && b.crosses(from, inv)
                    {
                        return false;
                    }
                }
            }
            if cell == last {
                return true;
            }
            if cell.y == last.y || (cell.x != last.x && edge.x < edge.y) {
                cell.x += step.x;
                edge.x += stride.x;
            } else {
                cell.y += step.y;
                edge.y += stride.y;
            }
        }
        false
    }
    fn bundle(&self, from: Vec3, to: Vec3, half: Vec3, ignore: &str) -> Coverage {
        let lo = from.min(to - half);
        let hi = from.max(to + half);
        let delta = to - from;
        let mut coverage = Coverage::Visible;
        for (b, centre, back) in &self.turned {
            if b.id == ignore {
                continue;
            }
            let right = Vec3::new(back.z, 0., -back.x);
            let local = |v: Vec3| Vec3::new(v.dot(right), v.y, v.dot(*back));
            let p = *centre + local(from - *centre);
            let h = Vec3::new(right.abs().dot(half), half.y, back.abs().dot(half));
            if b.intersects_bundle(p, local(delta), h) {
                if b.intersects_bundle(p, local(delta), -h) {
                    return Coverage::Hidden;
                }
                coverage = Coverage::Split;
            }
        }
        let mut blocked = |b: &Box3| {
            if b.id != ignore
                && b.max.cmpge(lo).all()
                && b.min.cmple(hi).all()
                && b.intersects_bundle(from, delta, half)
            {
                coverage = Coverage::Split;
                return b.intersects_bundle(from, delta, -half);
            }
            false
        };
        if self.roofs.iter().any(&mut blocked) {
            return Coverage::Hidden;
        }
        let start = bin(lo).max(IVec2::splat(-66));
        let end = bin(hi).min(IVec2::splat(66));
        for x in start.x..=end.x {
            for z in start.y..=end.y {
                if let Some(ids) = self.bins.get(&IVec2::new(x, z)) {
                    for &index in ids {
                        let b = &self.boxes[index];
                        if b.opaque && !b.glass && blocked(b) {
                            return Coverage::Hidden;
                        }
                    }
                }
            }
        }
        coverage
    }
    pub(super) fn sound_cost(&self, from: Vec3, to: Vec3) -> f32 {
        let inv = reciprocal(to - from);
        let mut cost = from.distance(to);
        for b in &self.boxes {
            if (b.glass || b.opaque) && b.crosses(from, inv) {
                if b.wall {
                    return f32::INFINITY;
                }
                cost += if b.glass {
                    3.
                } else if b.max.y - b.min.y > 2.3 {
                    10.
                } else {
                    5.
                };
            }
        }
        cost
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Memory {
    // 8 x 8 cells in a chunk, stored separately for the road and bridge.
    pub(super) floors: BTreeMap<i32, u64>,
    pub(super) known: BTreeMap<String, bool>,
    #[serde(default)]
    pub(super) poses: BTreeMap<String, ([f32; 3], [f32; 3])>,
    pub(super) depths: BTreeMap<i32, u8>,
}
impl Memory {
    pub(super) fn invalid(&self, sim: &Simulation) -> bool {
        self.known.keys().any(|id| {
            !sim.has_actor(id)
                && !sim
                    .game
                    .actors
                    .iter()
                    .any(|a| id.starts_with(&format!("{}.", a.id)))
        }) || self.poses.iter().any(|(id, (at, size))| {
            !sim.has_actor(id)
                || at.iter().any(|v| v.abs() > 600.)
                || size.iter().any(|v| *v <= 0. || *v > 600.)
        }) || self.floors.len() > 140000
    }
}
pub(super) fn cell(x: i32, z: i32, layer: i32) -> (i32, u64) {
    let key = layer * 1_000_000 + (x.div_euclid(8) + 256) * 512 + z.div_euclid(8) + 256;
    (key, 1u64 << ((x & 7) + 8 * (z & 7)))
}
#[cfg(test)]
pub(super) fn seen(map: &BTreeMap<i32, u64>, x: i32, z: i32, layer: i32) -> bool {
    let (k, bit) = cell(x, z, layer);
    map.get(&k).is_some_and(|v| v & bit != 0)
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Cone {
    pub(super) eye: Vec3,
    forward: Vec2,
    cos: f32,
    max: f32,
    factor: f32,
    dark: bool,
    flash: bool,
    active: bool,
    grid: bool,
    lamp: bool,
}
impl Cone {
    pub(super) fn accepts(&self, p: Vec3) -> bool {
        let d = p - self.eye;
        let h = d.xz();
        let len = h.length_squared();
        self.active
            && len > 1e-6
            && d.length_squared() <= self.max * self.max
            && h.dot(self.forward) + 1e-6 >= len.sqrt() * self.cos
    }
    pub(super) fn sees(&self, scene: &Scene, p: Vec3, ignore: &str) -> bool {
        if !self.accepts(p) {
            return false;
        }
        let d = p - self.eye;
        let inside = scene.inside(p);
        let mut radius: f32 = if inside {
            3.
        } else if self.dark {
            7.
        } else {
            26.
        };
        if radius < 14.
            && ((self.flash && d.xz().dot(self.forward) >= 0.9510565 * d.xz().length())
                || scene.lamps.iter().any(|(at, local)| {
                    (if *local { self.lamp } else { self.grid })
                        && at.distance_squared(p) <= 64.
                        && scene.clear(*at, p, "", false)
                }))
        {
            radius = 14.;
        }
        d.length_squared() <= (radius * self.factor).powi(2)
            && scene.clear(self.eye, p, ignore, false)
    }
    pub(super) fn closest(&self, a: &Actor) -> Vec3 {
        let at = pos(a);
        let half = Vec3::from_array(a.size) * 0.5;
        self.eye.clamp(at - half, at + half)
    }
    pub(super) fn object(&self, scene: &Scene, a: &Actor, id: &str) -> bool {
        if moving(a) && !matches!(kind(a), "L01" | "L02" | "L03") {
            return self.fragments(scene, a, id, |_, _, _| true);
        }
        let p = pos(a);
        let half = Vec3::from_array(a.size) * 0.47;
        if p.distance_squared(self.eye) > (self.max + half.length() + 0.2).powi(2) {
            return false;
        }
        let side = if half.x >= half.z {
            Vec3::X * half.x
        } else {
            Vec3::Z * half.z
        };
        let up = Vec3::Y * half.y;
        [p, p + up, p - up, p + side, p - side, self.closest(a)]
            .iter()
            .any(|v| self.sees(scene, *v, id))
    }

    // The survival sensor is narrower than 180 degrees. Its horizontal
    // footprint is the intersection of two half-spaces, so support intervals
    // prove the whole fragment is inside, independently of camera yaw.
    fn coverage(&self, scene: &Scene, p: Vec3, half: Vec3, id: &str) -> Coverage {
        let d = p - self.eye;
        let near = (d.abs() - half).max(Vec3::ZERO);
        if !self.active || near.length_squared() > self.max * self.max {
            return Coverage::Hidden;
        }
        let far2 = (d.abs() + half).length_squared();
        let mut split = far2 > self.max * self.max;
        let mut angular = near.xz().length_squared() <= 1e-6;
        let front = self.forward * (1. - self.cos * self.cos).sqrt();
        let side = Vec2::new(-self.forward.y, self.forward.x) * self.cos;
        for normal in [front + side, front - side] {
            let projection = normal.dot(d.xz());
            let width = normal.abs().dot(half.xz());
            if projection < -width {
                return Coverage::Hidden;
            }
            angular |= projection < width;
        }

        // If a box straddles a roof edge, use the darker side until split.
        let inside = scene.roofs.iter().any(|roof| {
            roof.max.y > p.y - half.y
                && roof.max.xz().cmpge((p - half).xz()).all()
                && roof.min.xz().cmple((p + half).xz()).all()
        });
        let radius = if inside {
            3.
        } else if self.dark {
            7.
        } else {
            26.
        };
        if far2 > (radius * self.factor).powi(2) {
            let lit = far2 <= (14. * self.factor).powi(2)
                && ((self.flash
                    && [d.x - half.x, d.x + half.x].into_iter().all(|x| {
                        [d.z - half.z, d.z + half.z].into_iter().all(|z| {
                            let q = Vec2::new(x, z);
                            q.dot(self.forward) >= 0.9510565 * q.length()
                        })
                    }))
                    || scene.lamps.iter().any(|(at, local)| {
                        (if *local { self.lamp } else { self.grid })
                            && ((*at - p).abs() + half).length_squared() <= 64.
                            && scene.bundle(*at, p, half, "") == Coverage::Visible
                    }));
            if !lit {
                if near.length_squared() > (radius * self.factor).powi(2) {
                    let enclosed = inside
                        && scene.roofs.iter().any(|roof| {
                            roof.max.y > p.y + half.y
                                && roof.max.xz().cmpge((p + half).xz()).all()
                                && roof.min.xz().cmple((p - half).xz()).all()
                        });
                    let can_light = near.length_squared() <= (14. * self.factor).powi(2)
                        && ((self.flash
                            && d.xz().dot(self.forward) + half.xz().length()
                                >= 0.9510565 * near.xz().length())
                            || scene.lamps.iter().any(|(at, local)| {
                                (if *local { self.lamp } else { self.grid })
                                    && ((*at - p).abs() - half).max(Vec3::ZERO).length_squared()
                                        <= 64.
                            }));
                    if (!inside || enclosed) && !can_light {
                        return Coverage::Hidden;
                    }
                }
                split = true;
            }
        }
        match scene.bundle(self.eye, p, half, id) {
            Coverage::Visible if split => Coverage::Split,
            Coverage::Visible if angular => Coverage::SplitHorizontal,
            other => other,
        }
    }

    pub(super) fn may_see_figure(&self, scene: &Scene, a: &Actor) -> bool {
        // Includes the full stride, raised hands, hair and the crouching pose.
        let centre = pos(a) + Vec3::Y * (0.9 - a.size[1] * 0.5);
        self.coverage(scene, centre, Vec3::new(0.7, 0.92, 0.7), &a.id) != Coverage::Hidden
    }

    /// Emit only certified pieces of a rotated primitive. A visitor returning
    /// true stops at the first piece, used by interaction hit testing.
    pub(super) fn fragments(
        &self,
        scene: &Scene,
        a: &Actor,
        ignore: &str,
        mut visit: impl FnMut(Vec3, Vec3, u32) -> bool,
    ) -> bool {
        let back = -flat(dir(a.yaw));
        let right = Vec3::new(back.z, 0., -back.x);
        let size = Vec3::from_array(a.size);
        // Depth-first subdivision bounds both memory and work. Fully visible
        // actors take exactly one test, with their original pose and shape.
        const LEVELS: usize = 8;
        let mut stack = [(Vec3::ZERO, Vec3::ZERO, 0_u32); LEVELS + 1];
        stack[0] = (Vec3::ZERO, size, 1);
        let mut len = 1;
        while len != 0 {
            len -= 1;
            let (offset, extent, key) = stack[len];
            let p = pos(a) + right * offset.x + Vec3::Y * offset.y + back * offset.z;
            // Include a rounding margin for the renderer's quaternion transform.
            let half = (right.abs() * extent.x + Vec3::Y * extent.y + back.abs() * extent.z) * 0.5
                + Vec3::splat(0.0001);
            match self.coverage(scene, p, half, ignore) {
                Coverage::Hidden => continue,
                Coverage::Visible => {
                    let mut clipped = extent;
                    if key != 1 && matches!(a.shape.as_str(), "sphere" | "cylinder") {
                        // Keep each smaller curved primitive inside the original.
                        let mut centre = offset * 2. / size;
                        let mut radii = extent / size;
                        if a.shape == "cylinder" {
                            centre.y = 0.;
                            radii.y = 0.;
                        }
                        let scale = ((1. - centre.length()) / radii.max_element()).min(1.);
                        if scale <= 0. {
                            continue;
                        }
                        clipped *= scale;
                        if a.shape == "cylinder" {
                            clipped.y = extent.y;
                        }
                    }
                    if visit(p, clipped, key) {
                        return true;
                    }
                }
                mode @ (Coverage::Split | Coverage::SplitHorizontal) => {
                    // Unresolved slivers stay hidden, never promoted by centre samples.
                    let y = if mode == Coverage::SplitHorizontal {
                        0.
                    } else {
                        extent.y
                    };
                    let largest = extent.x.max(extent.z).max(y);
                    if key >= (1 << LEVELS) || largest <= 0.035_f32.min(size.max_element() * 0.1) {
                        continue;
                    }
                    let axis = if extent.x >= y && extent.x >= extent.z {
                        0
                    } else if extent.z >= y {
                        2
                    } else {
                        1
                    };
                    let mut child = extent;
                    child[axis] *= 0.5;
                    let mut step = Vec3::ZERO;
                    step[axis] = child[axis] * 0.5;
                    stack[len] = (offset + step, child, key * 2 + 1);
                    stack[len + 1] = (offset - step, child, key * 2);
                    len += 2;
                }
            }
        }
        false
    }
}

#[derive(Default)]
pub(super) struct Sight {
    pub(super) cone: Cone,
    pub(super) current: BTreeSet<String>,
    pub(super) floor: BTreeMap<i32, u64>,
    pub(super) targets: Vec<String>,
    pub(super) surface_cache: std::sync::OnceLock<Vec<Actor>>,
    surface_style: (i32, u32),
}
impl State {
    pub(super) fn cone(&self, sim: &Simulation) -> Cone {
        let a = sim.actor(&sim.player);
        let eye = pos(a) + Vec3::Y * ((if self.low { 1.05 } else { 1.6 }) - a.size[1] * 0.5);
        let angle = if self.focus {
            70.
        } else if self.sprint {
            84.
        } else {
            self.settings.angle
        };
        let factor = match self.weather() {
            "rain" => 0.85,
            "fog" => 0.55,
            _ => 1.,
        } * if (self.ticks < 30 * HZ && self.scene.smoky(eye))
            || self.inventory.smoky_at(eye.to_array())
        {
            0.5
        } else {
            1.
        };
        let max = if self.focus {
            26.
        } else if self.sprint {
            16.
        } else {
            self.settings.range
        };
        Cone {
            eye,
            forward: dir(sim.state.yaw),
            cos: (angle * 0.5).to_radians().cos(),
            max: max * factor,
            factor,
            dark: self.dark(),
            flash: self.flash || self.headlights(sim),
            active: self.asleep == 0,
            grid: self.powered(),
            lamp: self.lamp,
        }
    }
    pub(super) fn enough_light(&self, sim: &Simulation) -> bool {
        let eye = self.sight.cone.eye;
        let p = pos(sim.actor(&sim.player));
        self.flash
            || (!self.dark() && !self.scene.inside(p))
            || self.scene.lamps.iter().any(|(at, local)| {
                (if *local { self.lamp } else { self.powered() })
                    && at.distance_squared(eye) <= 64.
                    && self.scene.clear(*at, eye, "", false)
            })
    }
    pub(super) fn reachable(&self, a: &Actor) -> bool {
        let c = self.sight.cone;
        let mut at = c.closest(a);
        let hand = c.eye - Vec3::Y * 0.45;
        let half = Vec3::from_array(a.size) * 0.5;
        at.y = hand.y.clamp(a.pos[1] - half.y, a.pos[1] + half.y);
        if matches!(kind(a), "A12" | "A14" | "E13") && c.eye.y > 4. {
            at.y = hand.y;
        }
        if (at - c.eye).xz().length_squared() < 0.00001 {
            at += flat(c.forward) * 0.01;
        }
        hand.distance_squared(at) <= 1.4 * 1.4
            && c.sees(&self.scene, at, &a.id)
            && self.scene.clear(hand, at, &a.id, true)
    }
    pub(super) fn perceive(&mut self, sim: &Simulation) {
        #[cfg(feature = "render")]
        let _perception = crate::sim::frame_metrics::perception();
        let c = self.cone(sim);
        let style = (self.zoom, self.depth().to_bits());
        if style != self.sight.surface_style || c != self.sight.cone {
            self.sight.surface_cache.take();
            self.sight.surface_style = style;
        }
        if c != self.sight.cone {
            self.sight.cone = c;
            self.sight.current.clear();
            self.sight.floor.clear();
            if c.active {
                // The floor is rasterised only when an observer or an occluder changes.
                for (idx, a) in &self.scene.pieces {
                    let id = &sim.game.actors[*idx].id;
                    if c.object(&self.scene, a, id) {
                        self.sight.current.insert(a.id.clone());
                        self.memory
                            .known
                            .insert(a.id.clone(), self.open.contains(id));
                        if matches!(kind(a), "A04" | "A05" | "C07") {
                            self.memory.poses.insert(id.clone(), (a.pos, a.size));
                        }
                    }
                }
                for idx in &self.scene.interact {
                    let a = sim.actor(&sim.game.actors[*idx].id);
                    if !moving(a) && c.object(&self.scene, a, &a.id) {
                        self.memory
                            .known
                            .insert(a.id.clone(), self.open.contains(&a.id));
                    }
                }
                let center = (c.eye.xz() * 4.).floor().as_ivec2();
                let r = (c.max * 4.).ceil() as i32;
                let lit_floor = if c.dark && !c.flash && !c.lamp && !c.grid {
                    28.min(r)
                } else {
                    r
                };
                let bridge_near = self
                    .scene
                    .bridges
                    .iter()
                    .any(|b| b.overlap(c.eye, Vec3::splat(c.max)));
                // Reject chunks conservatively, then evaluate exactly the
                // original quarter-metre samples. Commit one word per layer.
                for bx in
                    (center.x - lit_floor).div_euclid(8)..=(center.x + lit_floor).div_euclid(8)
                {
                    for bz in
                        (center.y - lit_floor).div_euclid(8)..=(center.y + lit_floor).div_euclid(8)
                    {
                        let middle = Vec2::new((bx * 2 + 1) as f32, (bz * 2 + 1) as f32);
                        let v = middle - c.eye.xz();
                        let radius = std::f32::consts::SQRT_2;
                        if v.length_squared() > (c.max + radius).powi(2)
                            || v.dot(c.forward) + radius < (v.length() - radius) * c.cos
                        {
                            continue;
                        }
                        let mut bits = [0u64; 2];
                        for i in 0..64 {
                            let x = bx * 8 + i % 8;
                            let z = bz * 8 + i / 8;
                            let p =
                                Vec3::new((x as f32 + 0.5) * 0.25, 0.02, (z as f32 + 0.5) * 0.25);
                            if p.x.abs().max(p.z.abs()) > self.settings.half_extent {
                                continue;
                            }
                            if c.sees(&self.scene, p, "") {
                                bits[0] |= 1u64 << i;
                            }
                            if bridge_near
                                && self.scene.bridge(p)
                                && c.sees(&self.scene, p + Vec3::Y * 3.6, "")
                            {
                                bits[1] |= 1u64 << i;
                            }
                        }
                        for (layer, mask) in bits.into_iter().enumerate() {
                            if mask == 0 {
                                continue;
                            }
                            let (key, _) = cell(bx * 8, bz * 8, layer as i32);
                            self.sight.floor.insert(key, mask);
                            *self.memory.floors.entry(key).or_default() |= mask;
                        }
                    }
                }
            }
        }
        self.sight.targets.clear();
        if let Some(id) = self.rider().map(str::to_owned) {
            self.sight.targets.push(id);
            return;
        }
        if !c.active {
            return;
        }
        let mut targets = vec![];
        for idx in &self.scene.interact {
            let a = sim.actor(&sim.game.actors[*idx].id);
            if self.inventory.available(&a.id)
                && self.reachable(a)
                && self.inventory.discoverable(&a.id)
                && (!moving(a) || self.has_geometry(a, &c))
            {
                let h = (pos(a) - c.eye).xz();
                let score = h.length() * 0.24 + 1. - h.normalize_or_zero().dot(c.forward);
                targets.push((score, &a.id));
                if kind(a) == "W02" {
                    self.last_tank = Some((self.minute(), self.inventory.water(&a.id)));
                } else if kind(a) == "W15" {
                    self.last_district_tank = Some((self.minute(), self.inventory.water(&a.id)));
                }
            }
        }
        targets.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(b.1)));
        self.sight
            .targets
            .extend(targets.into_iter().map(|(_, id)| id.clone()));
    }
}
