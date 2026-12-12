//! Turn-based dungeon. Geometry and occupants use the same cell indices as the renderer.
//! All state lives in the session so loading a game never rolls a new floor.
use super::*;
use std::collections::VecDeque;

const W: i32 = 11;
const H: i32 = 7;
const N: usize = (W * H) as usize;
const START: i32 = W * 3;
const CHEST: i32 = START + 2;
const EXIT: i32 = START + W - 1;
const MOBS: i32 = 6;

fn xy(cell: i32) -> (f32, f32) {
    let cell = cell.clamp(0, N as i32 - 1);
    (-13.8 + 2. * (cell % W) as f32, -6. + 2. * (cell / W) as f32)
}

fn walls(sim: &Simulation) -> [bool; N] {
    std::array::from_fn(|i| sim.var(&format!("row{}", i as i32 / W)) & (1 << (i as i32 % W)) != 0)
}

fn around(cell: i32) -> impl Iterator<Item = i32> {
    [cell + 1, cell - 1, cell + W, cell - W]
        .into_iter()
        .filter(move |&n| (0..N as i32).contains(&n) && (n % W - cell % W).abs() <= 1)
}

fn distances(from: i32, walls: &[bool; N]) -> [u8; N] {
    let mut cost = [u8::MAX; N];
    let mut queue = VecDeque::from([from]);
    cost[from as usize] = 0;
    while let Some(cell) = queue.pop_front() {
        for n in around(cell) {
            if !walls[n as usize] && cost[n as usize] == u8::MAX {
                cost[n as usize] = cost[cell as usize] + 1;
                queue.push_back(n);
            }
        }
    }
    cost
}

fn generate(seed: u32, floor: i32) -> ([bool; N], Vec<i32>, i32) {
    // Keep a bent path through the vault open. Place the remaining rooms and
    // encounters independently, checking all open tiles remain reachable.
    let key_y = if seed.wrapping_add(floor as u32) % 2 == 1 {
        5
    } else {
        1
    };
    let mut random = seed.wrapping_mul(65537).wrapping_add(floor as u32 * 97);
    let mut cells: Vec<i32> = (0..N as i32).collect();
    for i in (1..cells.len()).rev() {
        random = random.wrapping_mul(1664525).wrapping_add(1013904223);
        cells.swap(i, (random >> 8) as usize % (i + 1));
    }
    let mut map = [false; N];
    let mut count = 0;
    for &c in &cells {
        let (x, y) = (c % W, c / W);
        if y == 3 && !(5..8).contains(&x)
            || y == key_y && (4..=8).contains(&x)
            || (x == 4 || x == 8) && (3.min(key_y)..=3.max(key_y)).contains(&y)
        {
            continue;
        }
        map[c as usize] = true;
        let cost = distances(START, &map);
        if (0..N).any(|i| !map[i] && cost[i] == u8::MAX) {
            map[c as usize] = false;
        } else {
            count += 1;
            if count == 14 + 2 * floor {
                break;
            }
        }
    }
    let key = key_y * W + 6;
    let cost = distances(START, &map);
    cells.retain(|&c| !map[c as usize] && c != key && c != EXIT && cost[c as usize] >= 5);
    (map, cells, key)
}

fn descend(sim: &mut Simulation, floor: i32) {
    let (map, cells, key) = generate(sim.var("seed") as u32, floor);
    sim.set_var("floor", floor);
    sim.set_var("hero_cell", START);
    sim.set_var("key_cell", key);
    sim.set_var("keys", 0);
    sim.set_var("pulse", 2);
    sim.set_var("opened", 0);
    sim.set_var("choice", 0);
    sim.state.hidden.remove("key");
    sim.state.hidden.remove("chest");
    sim.state.flags.remove("choosing");
    sim.state.flags.insert(format!("floor{floor}"));
    for y in 0..H {
        let mut row = 0;
        for x in 0..W {
            let cell = x + y * W;
            let wall = map[cell as usize];
            if wall {
                row |= 1 << x;
            }
            sim.change(&format!("tile{cell}"), |a| {
                a.asset = if wall {
                    "wall"
                } else if (x + y) % 2 == 1 {
                    "slate"
                } else {
                    "brick"
                }
                .into();
                a.size = if wall { [2., 2., 1.] } else { [1.97, 1.97, 1.] };
                a.color = if wall {
                    "#ffffff"
                } else {
                    ["#ffffff", "#ccbdea", "#ffb8a8"][(floor - 1) as usize]
                }
                .into();
            });
        }
        sim.set_var(&format!("row{y}"), row);
    }
    for i in 0..MOBS {
        let pos = cells.get(i as usize).copied();
        let hp = if i < floor + 3 && pos.is_some() {
            if i % 2 == 0 { 1 } else { floor + 1 }
        } else {
            0
        };
        sim.set_var(&format!("mob{i}"), pos.unwrap_or(0));
        sim.set_var(&format!("hp{i}"), hp);
    }
    sim.state.message = format!("지하 {floor}층    ·    황금 열쇠를 찾아 오른쪽 계단으로");
}

fn harm(sim: &mut Simulation, i: i32, damage: i32) -> bool {
    let hp = format!("hp{i}");
    let left = (sim.var(&hp).clamp(0, 4) - damage.clamp(1, 7)).max(0);
    sim.set_var(&hp, left);
    if left == 0 {
        sim.state.score = sim.state.score.saturating_add(30);
        sim.state.message = "불꽃을 잠재웠다    +30".into();
    } else {
        sim.state.message = format!("반격에 주의    ·    적 생명 {left}");
    }
    left == 0
}

fn enemies(sim: &mut Simulation, map: &[bool; N]) {
    let hero = sim.var("hero_cell").clamp(0, N as i32 - 1);
    let cost = distances(hero, map);
    let mut positions: Vec<_> = (0..MOBS)
        .map(|i| {
            if sim.var(&format!("hp{i}")) > 0 {
                sim.var(&format!("mob{i}"))
            } else {
                -1
            }
        })
        .collect();
    let mut hits = 0;
    for i in 0..positions.len() {
        let cell = positions[i];
        if !(0..N as i32).contains(&cell) {
            continue;
        }
        let here = cost[cell as usize];
        if here == 1 {
            hits += 1;
        } else if (i % 2 == 1 || sim.var("turn") % 2 == 0)
            && let Some(next) = around(cell)
                .filter(|p| !positions.contains(p) && cost[*p as usize] < here)
                .min_by_key(|p| cost[*p as usize])
        {
            positions[i] = next;
            sim.set_var(&format!("mob{i}"), next);
        }
    }
    if hits > 0 {
        sim.state.health = sim.state.health.saturating_sub(hits);
        sim.set_var("bruise", 10);
        sim.cue("hurt");
        sim.state.message = format!("포위 피해    -{hits}    ·    인접한 적을 먼저 처리하세요");
        if sim.state.health <= 0 {
            sim.state.health = 0;
            sim.finish("lost");
        }
    }
}

fn turn(sim: &mut Simulation, delta: i32, pulse: bool) {
    let map = walls(sim);
    let from = sim.var("hero_cell").clamp(0, N as i32 - 1);
    let to = from + delta;
    if delta != 0 && (!around(from).any(|c| c == to) || map[to as usize]) {
        sim.state.message = "막힌 통로    ·    다른 길을 찾아보세요".into();
        return;
    }
    if pulse && sim.var("pulse") <= 0 {
        sim.state.message = "파동을 모두 썼습니다    ·    다음 층에서 충전".into();
        return;
    }
    sim.set_var("turn", sim.var("turn").saturating_add(1));
    sim.state.message = if sim.var("keys") == 1 {
        "계단이 열렸습니다    ·    오른쪽으로 이동"
    } else {
        "열쇠를 모아 계단을 여세요    ·    보물 상자는 선택"
    }
    .into();
    if pulse {
        sim.set_var("pulse", sim.var("pulse") - 1);
        sim.set_var("aura", 18);
        sim.cue("spell");
        sim.state.message = "파동    ·    주변 적 피해 3, 적 턴을 건너뜁니다".into();
        for i in 0..MOBS {
            let c = sim.var(&format!("mob{i}"));
            if sim.var(&format!("hp{i}")) > 0 && around(from).any(|n| n == c) {
                harm(sim, i, 3);
            }
        }
        return;
    }
    let mut moved = delta != 0;
    for i in 0..MOBS {
        if sim.var(&format!("hp{i}")) > 0 && sim.var(&format!("mob{i}")) == to {
            sim.cue("hit");
            let power = sim.var("power");
            moved = harm(sim, i, power);
            sim.set_var("strike", 9);
            break;
        }
    }
    if moved {
        sim.set_var("hero_cell", to);
        if to == CHEST && sim.var("opened") == 0 {
            sim.set_var("choice", 1);
            sim.state.flags.insert("choosing".into());
            sim.cue("ask");
            sim.state.message = "상자  |  E  생명 전부 회복     또는     SPACE  힘 +2".into();
            return;
        }
        if to == sim.var("key_cell") && sim.var("keys") == 0 {
            sim.set_var("keys", 1);
            sim.state.score = sim.state.score.saturating_add(100);
            let floor = sim.var("floor");
            sim.state.flags.insert(format!("key{floor}"));
            sim.state.hidden.insert("key".into());
            sim.cue("loot");
            sim.state.message = "열쇠 획득    +100    ·    오른쪽 계단이 열렸습니다".into();
        } else if to == EXIT {
            if sim.var("keys") == 1 {
                sim.state.score = sim.state.score.saturating_add(200);
                sim.cue("next");
                if sim.var("floor") == 3 {
                    sim.finish("won");
                } else {
                    let next = sim.var("floor").clamp(1, 2) + 1;
                    descend(sim, next);
                }
                return;
            }
            sim.state.message = "잠긴 계단    ·    황금 열쇠가 필요합니다".into();
        }
    }
    enemies(sim, &map);
}

fn draw(sim: &mut Simulation) {
    let t = sim.state.elapsed;
    let (x, y) = xy(sim.var("hero_cell"));
    let hurt = sim.var("bruise") > 0;
    let strike = sim.var("strike") > 0;
    sim.change("hero", |a| {
        a.pos = [x, y + 0.18, 4.];
        a.asset = if strike {
            "swing"
        } else if (t / 28) % 2 == 1 {
            "walk"
        } else {
            "idle"
        }
        .into();
        a.color = if hurt { "#ff6158" } else { "#ffffff" }.into();
    });
    sim.change("marker", |a| a.pos = [x, y - 0.4, 1.]);
    let pulse = sim.var("aura").clamp(0, 18) as f32;
    sim.change("aura", |a| {
        a.pos = [x, y, 3.5];
        let size = 6. * (1. - pulse / 20.);
        a.size = [size, size, 1.];
        a.color = format!("#7cfff6{:02x}", (pulse * 6.) as i32);
    });
    let (kx, ky) = xy(sim.var("key_cell"));
    sim.change("key", |a| {
        a.pos = [kx, ky + 0.12 * (t as f32 / 12.).sin(), 2.];
        a.asset = if (t / 16) % 2 == 1 { "key2" } else { "key1" }.into();
    });
    let open = sim.var("keys") > 0;
    sim.change("gate", |a| {
        a.asset = if open { "stairs" } else { "closed" }.into()
    });
    for i in 0..MOBS {
        let id = format!("foe{i}");
        let bar = format!("bar{i}");
        let hp = sim.var(&format!("hp{i}")).clamp(0, 4);
        if hp == 0 {
            sim.state.hidden.insert(id);
            sim.state.hidden.insert(bar);
            continue;
        }
        sim.state.hidden.remove(&id);
        sim.state.hidden.remove(&bar);
        let (mx, my) = xy(sim.var(&format!("mob{i}")));
        let phase = (t / 10 + i as u32) % 4 + 1;
        sim.change(&id, |a| {
            a.pos = [mx, my + 0.12, 3.];
            a.asset = format!("{}{phase}", if i % 2 == 0 { "slime" } else { "skull" });
        });
        sim.change(&bar, |a| {
            a.pos = [mx, my - 0.83, 3.1];
            a.size[0] = 0.35 * hp as f32;
        });
    }
}

pub(super) fn step(sim: &mut Simulation, input: &Controls) {
    if sim.state.elapsed == 1 {
        sim.set_var("seed", (sim.state.tick.saturating_sub(1) % 1000000) as i32);
        sim.set_var("turn", 0);
        sim.set_var("power", 1);
        descend(sim, 1);
    }
    for key in ["bruise", "strike", "aura"] {
        if sim.var(key) > 0 {
            sim.set_var(key, sim.var(key) - 1);
        }
    }
    let e = input.interact || input.button == "wait";
    let space = input.jump || input.button == "pulse";
    if sim.var("choice") != 0 {
        if e || space {
            if e {
                sim.state.health = sim.game.health;
                sim.state.flags.insert("restored".into());
                sim.state.message = "붉은 영약    ·    생명 전부 회복".into();
            } else {
                sim.set_var("power", sim.var("power").clamp(1, 5) + 2);
                sim.state.flags.insert("empowered".into());
                sim.state.message = "불씨의 문장    ·    힘 +2".into();
            }
            sim.cue("loot");
            sim.set_var("choice", 0);
            sim.set_var("opened", 1);
            sim.state.flags.remove("choosing");
            sim.state.hidden.insert("chest".into());
            let map = walls(sim);
            enemies(sim, &map);
        }
        sim.set_var("repeat", 0);
    } else {
        let dir = if input.x > 0.35 {
            1
        } else if input.x < -0.35 {
            -1
        } else if input.y > 0.35 {
            W
        } else if input.y < -0.35 {
            -W
        } else {
            0
        };
        let repeat = sim.var("repeat").clamp(0, 12);
        if e || space {
            turn(sim, 0, space);
        } else if dir == 0 {
            sim.set_var("repeat", 0);
        } else if repeat == 0 || sim.var("dir") != dir {
            turn(sim, dir, false);
            sim.set_var("repeat", 12);
        } else {
            sim.set_var("repeat", repeat - 1);
        }
        sim.set_var("dir", dir);
    }
    draw(sim);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_tile_has_a_route_to_the_exit() {
        for seed in 0..100 {
            for floor in 1..=3 {
                let (map, mobs, key) = generate(seed, floor);
                let d = distances(START, &map);
                assert!([CHEST, EXIT, key].iter().all(|&c| d[c as usize] < u8::MAX));
                assert!((0..N).all(|i| map[i] || d[i] < u8::MAX));
                assert!(mobs.len() >= MOBS as usize);
            }
        }
    }
}
