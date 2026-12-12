//! A square of four-way conduits. Direction bits run clockwise from north.
//! The authored board is stored in node actor tags, not in a baked solution.
use super::{Controls, Simulation};

const LIMITS: [i32; 4] = [13, 16, 18, 21];
type Board = [u8; 16];

fn rotate(mask: u8) -> u8 {
    ((mask << 1) | (mask >> 3)) & 15
}

fn links(board: &Board) -> ([bool; 16], bool) {
    let mut lit = [false; 16];
    let mut closed = true;
    let mut open = vec![0usize];
    lit[0] = true;
    while let Some(i) = open.pop() {
        for direction in 0..4 {
            if board[i] & (1 << direction) == 0 {
                continue;
            }
            let next = match direction {
                0 if i >= 4 => i - 4,
                1 if i % 4 < 3 => i + 1,
                2 if i < 12 => i + 4,
                3 if i % 4 > 0 => i - 1,
                _ => {
                    closed = false;
                    continue;
                }
            };
            if board[next] & (1 << ((direction + 2) % 4)) == 0 {
                closed = false;
            } else if !lit[next] {
                lit[next] = true;
                open.push(next);
            }
        }
    }
    (lit, closed && lit.iter().all(|on| *on))
}

fn show(sim: &mut Simulation, id: String, visible: bool) {
    if visible {
        sim.state.hidden.remove(&id);
    } else if sim.has_actor(&id) {
        sim.state.hidden.insert(id);
    }
}

fn draw(sim: &mut Simulation, board: &Board) {
    let (lit, closed) = links(board);
    let powered = lit.iter().filter(|&&on| on).count() as i32;
    sim.set_var("powered", powered);
    sim.set_var("ready", i32::from(closed));
    show(sim, "next-light".into(), closed);
    for (i, &mask) in board.iter().enumerate() {
        let terminal = mask.count_ones() == 1;
        let color = if lit[i] { "#67f7eb" } else { "#637598" };
        show(sim, format!("gem-{i}"), terminal);
        show(sim, format!("aura-{i}"), lit[i]);
        sim.change(&format!("node-{i}"), |a| a.color = color.into());
        sim.change(&format!("tile-{i}"), |a| {
            a.color = if lit[i] { "#14394b" } else { "#182339" }.into()
        });
        sim.change(&format!("gem-{i}"), |a| {
            a.color = if lit[i] { "#ffffff" } else { "#847fa2" }.into()
        });
        for direction in 0..4 {
            let id = format!("arm-{i}-{direction}");
            sim.change(&id, |a| a.color = color.into());
            show(sim, id, mask & (1 << direction) != 0);
        }
    }
    for n in 1..=4 {
        let current = sim.var("stage") == n;
        show(sim, format!("dial-{n}"), current);
    }
}

fn begin(sim: &mut Simulation, stage: i32) {
    let mut board = [0; 16];
    let tag = format!("circuit-{stage}-");
    for (i, cell) in board.iter_mut().enumerate() {
        let Some(mask) = sim
            .game
            .actor(&format!("node-{i}"))
            .and_then(|actor| actor.tags.iter().find_map(|t| t.strip_prefix(&tag)))
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|m| (1..=15).contains(m))
        else {
            sim.state.message = format!("별자리 {stage}의 {i}번 회로 정보가 없습니다.");
            sim.finish("lost");
            return;
        };
        *cell = mask;
        sim.set_var(&format!("port{i}"), i32::from(mask));
    }
    sim.set_var("stage", stage);
    sim.set_var("moves", LIMITS[stage as usize - 1]);
    sim.state.message = "빛이 모든 칸에 닿도록 회로를 돌리세요.".into();
    draw(sim, &board);
}

pub(super) fn step(sim: &mut Simulation, input: &Controls) {
    if sim.state.elapsed == 1 {
        begin(sim, 1);
        return;
    }
    let stage = sim.var("stage").clamp(1, 4);
    let time = sim.state.elapsed as f32 / 60.;
    sim.change("orbital", |a| a.yaw = (time * 4.) % 360.);
    sim.change("aura-0", |a| {
        let diameter = 1.65 + 0.15 * (time * 3.).sin();
        a.size = [diameter, diameter, 1.];
    });
    if sim.var("ready") == 1 {
        if stage < 4 && (input.button == "next" || input.interact) {
            begin(sim, stage + 1);
        }
        return;
    }
    if input.button == "reset" {
        begin(sim, stage);
        return;
    }
    if input.button == "next" || input.interact {
        sim.state.message = "먼저 16칸을 모두 연결하세요.".into();
        return;
    }
    let Some(i) = input
        .button
        .strip_prefix("turn-")
        .and_then(|id| id.parse::<usize>().ok())
        .filter(|n| *n < 16)
    else {
        return;
    };
    let mut board: Board = std::array::from_fn(|i| sim.var(&format!("port{i}")).clamp(1, 15) as u8);
    if i == 0 || board[i].count_ones() == 1 || board[i] == 15 {
        sim.state.message = "보석과 십자 회로는 고정되어 있습니다.".into();
        return;
    }
    board[i] = rotate(board[i]);
    sim.set_var(&format!("port{i}"), i32::from(board[i]));
    sim.set_var("moves", (sim.var("moves").clamp(0, 21) - 1).max(0));
    sim.cue("turn");
    draw(sim, &board);
    sim.state.message = "빛이 모든 칸에 닿도록 회로를 돌리세요.".into();
    if sim.var("ready") == 1 {
        sim.cue("resonate");
        sim.state.score = sim.state.score.saturating_add(100 + 5 * sim.var("moves"));
        sim.state.flags.insert(format!("aligned-{stage}"));
        if stage == 4 {
            sim.state.message = "네 개의 별자리에 빛이 돌아왔습니다.".into();
            sim.finish("won");
        } else {
            sim.state.message = "별자리 완성! 다음 별자리를 누르세요.".into();
        }
    } else if sim.var("moves") == 0 {
        sim.state.message = "회전 기회를 모두 사용했습니다.".into();
        sim.finish("lost");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clockwise_rotation_includes_wraparound() {
        assert_eq!(rotate(9), 3);
        assert_eq!(rotate(10), 5);
        assert_eq!(rotate(14), 13);
    }

    #[test]
    fn power_must_follow_reciprocal_edges_without_wrapping_rows() {
        let mut board = [2, 10, 10, 12, 6, 10, 10, 9, 3, 10, 10, 12, 2, 10, 10, 9];
        assert!(links(&board).1);
        board[3] = 10;
        board[4] = 10;
        assert_eq!(links(&board).0.iter().filter(|&&on| on).count(), 4);
        assert!(!links(&board).1);
        board[1] = 5;
        assert!(!links(&board).0[1]);
    }
}
