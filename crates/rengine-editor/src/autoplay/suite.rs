use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn passed(out: &Outcome) -> bool {
    out.phase == "won" && out.issues.is_empty()
}
pub(super) fn rate(n: usize, total: usize) -> f64 {
    if total == 0 {
        0.
    } else {
        (n as f64 * 1000. / total as f64).round() / 10.
    }
}

fn duration(steps: &[Step]) -> u64 {
    steps.iter().map(|s| u64::from(s.ticks)).sum()
}

pub(super) fn generate(game: &Game, base: &[Step], opts: &Options) -> Result<Vec<Trial>> {
    let n = opts.runs as usize;
    if base.len().saturating_mul(n) > 2_000_000
        || duration(base).saturating_mul(n as u64) > 50_000_000
    {
        return Err(
            "AutoPlay budget exceeds 2M input segments or 50M simulation ticks. Reduce --runs."
                .into(),
        );
    }
    // Alter exactly one sustained input (including a wait) at a time.
    // Single-tick edge actions are never duplicated in these paired comparisons.
    let mut sweep = vec![];
    for (site, step) in base.iter().enumerate() {
        let c = &step.input;
        if step.ticks < 7
            || c.start
            || c.retry
            || c.interact
            || c.jump
            || c.fire
            || c.dash
            || !c.button.is_empty()
        {
            continue;
        }
        if sweep.len() + 12 > n / 3 {
            break;
        }
        for offset in (-6..=6).filter(|i| *i != 0) {
            let mut steps = base.to_vec();
            steps[site].ticks = step.ticks.saturating_add_signed(offset);
            sweep.push(Trial {
                steps,
                mutation: "timing".into(),
                site,
                offset,
                exploration: false,
            });
        }
    }
    let mut tests = Vec::with_capacity(n);
    let mut sweep = sweep.into_iter();
    for index in 0..opts.runs {
        let trial = if index % 10 == 9 {
            probe::mutate(game, base, opts.seed, index)
        } else {
            sweep
                .next()
                .unwrap_or_else(|| probe::mutate(game, base, opts.seed, index))
        };
        if trial.steps.is_empty()
            || duration(&trial.steps) > 108000
            || trial.steps.iter().any(|s| s.ticks == 0)
        {
            return Err(format!("generated case {} outside replay bounds", index + 1).into());
        }
        tests.push(trial);
    }
    Ok(tests)
}

/// No world or RNG is shared between runs. Join chunks in index order, so scheduling
/// differences cannot change the chosen example, replay or reported comparison.
pub(super) fn evaluate(game: &Game, cases: &[Trial]) -> Result<Vec<Outcome>> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for batch in cases.chunks(cases.len().div_ceil(threads).max(1)) {
            workers.push(scope.spawn(move || {
                batch
                    .iter()
                    .map(|t| probe::run(game, &t.steps))
                    .collect::<Vec<_>>()
            }));
        }
        let mut result = Vec::with_capacity(cases.len());
        for worker in workers {
            result.extend(worker.join().map_err(|_| "AutoPlay simulation failed")?);
        }
        Ok(result)
    })
}
pub(super) fn timings(cases: &[Trial], outcomes: &[Outcome]) -> Vec<Value> {
    let mut windows: BTreeMap<usize, Vec<(i32, bool)>> = BTreeMap::new();
    for (t, o) in cases.iter().zip(outcomes) {
        if t.mutation == "timing" {
            windows
                .entry(t.site)
                .or_default()
                .push((t.offset, passed(o)));
        }
    }
    windows.into_iter().map(|(site,tests)|{
        let passed=tests.iter().filter(|(_,ok)|*ok).count();
        let tight=tests.len()==12 && passed<=8 && tests.iter().any(|(f,ok)|!ok && f.abs()<=2);
        json!({"site":site+1,"samples":tests.len(),"passed":passed,"rate":rate(passed,tests.len()),"tight":tight,"offsets":tests})
    }).collect()
}
pub(super) fn summary(cases: &[Trial], outcomes: &[Outcome]) -> Value {
    let mut counts: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut variants = 0;
    let mut hits = 0;
    let mut failed = 0;
    for (trial, out) in cases.iter().zip(outcomes) {
        if !trial.exploration {
            variants += 1;
            hits += usize::from(passed(out));
        }
        failed += usize::from(!passed(out));
        for issue in &out.issues {
            let key = if issue.actor.is_empty() {
                format!("cell:{:?}", issue.position.map(|p| (p / 2.).round() as i32))
            } else {
                issue.actor.clone()
            };
            counts.entry(&issue.kind).or_default().insert(key);
        }
    }
    let locations = |kind: &str| counts.get(kind).map_or(0, BTreeSet::len);
    let tight = timings(cases, outcomes)
        .iter()
        .filter(|v| v["tight"] == true)
        .count();
    json!({"variants":variants,"passed":hits,"rate":rate(hits,variants),"explorations":cases.len()-variants,
        "failed":failed,"tight":tight,"stuck":locations("stuck"),"blocked":locations("blocked"),
        "out_of_bounds":locations("out_of_bounds"),"collision":locations("collision"),"invalid":locations("invalid")})
}
