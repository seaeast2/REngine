use super::*;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "rengine-pilot-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        project::init(&dir, crate::template::create("topdown", 1).unwrap()).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn config() -> Settings {
    Settings {
        rounds: 2,
        runs: 36,
        target: 100,
        apply: true,
        test: Provider::Claude,
        verify: Provider::Claude,
        ..Default::default()
    }
}
fn role(prompt: &str) -> &str {
    prompt
        .lines()
        .next()
        .unwrap()
        .strip_prefix("REngine role: ")
        .unwrap()
}

#[test]
fn state_play_observes_executed_inputs_and_reproduces_the_terminal_world_without_a_gpu() {
    let temp = Temp::new();
    let root = &temp.0;
    let (revision, original) = project::load(root).unwrap();
    let mut calls = vec![];
    let mut digest = Value::Null;
    let settings = Settings {
        live: true,
        mode: Mode::State,
        turns: 4,
        rounds: 1,
        target: 1,
        ..config()
    };
    let result = run_with(root, None, settings, &mut |provider, prompt, frames, _| {
        assert_eq!(provider, Provider::Claude);
        assert!(frames.is_empty());
        let data: Value = serde_json::from_str(prompt.rsplit_once("\nDATA\n").unwrap().1)?;
        let stage = role(prompt);
        calls.push(stage.to_string());
        let reply = match stage {
            "play" if calls.len() == 1 => {
                assert_eq!(data["state"]["phase"], "title");
                assert_eq!(data["state"]["tick"], 0);
                assert_eq!(data["recent"], json!([]));
                json!({"observation":"Start from title","steps":[{"ticks":1,"input":{"start":true}}]})
            }
            "play" => {
                assert_eq!(data["state"]["phase"], "playing");
                assert_eq!(data["state"]["tick"], 1);
                assert_eq!(data["recent"][0]["attempt"][0]["input"]["start"], true);
                json!({"observation":"Reach the exit","steps":[{"ticks":240,"input":{"x":1.0}}]})
            }
            "inspect" => {
                assert_eq!(data["summary"]["last_state"]["phase"], "won");
                digest = data["summary"]["outcome"]["digest"].clone();
                json!({"diagnosis":"Reached exit"})
            }
            "verify" => {
                assert_eq!(data["tests"]["live"]["outcome"]["digest"], digest);
                json!({"approve":true,"reason":"Outcome verified"})
            }
            _ => panic!("unexpected stage {stage}"),
        };
        Ok(reply.to_string())
    }).unwrap();
    assert_eq!(calls, ["play", "play", "inspect", "verify"]);
    assert_eq!(result["goal_met"], true);
    let path = Path::new(result["live_replay"].as_str().unwrap());
    assert!(!path.parent().unwrap().join("frames").exists());
    let replay: sim::Replay = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(replay.steps.len(), 2);
    assert!(replay.steps[1].ticks < 240);
    assert!(digest.is_string());
    assert_eq!(
        autoplay::live_outcome(&original.game, &replay.steps)["digest"],
        digest
    );
    assert_eq!(revision, project::load(root).unwrap().0);
}

#[test]
fn live_auto_apply_replays_then_starts_the_next_round_on_the_new_revision() {
    let temp = Temp::new();
    let root = &temp.0;
    let (initial, _) = project::load(root).unwrap();
    let settings = Settings {
        live: true,
        mode: Mode::State,
        turns: 1,
        ..config()
    };
    let mut attempts = 0;
    let result = run_with(root, None, settings, &mut |_, prompt, frames, _| {
        assert!(frames.is_empty());
        let data: Value = serde_json::from_str(prompt.rsplit_once("\nDATA\n").unwrap().1)?;
        let answer = match role(prompt) {
            "play" => {
                attempts += 1;
                assert_eq!(project::load(root)?.0 == initial, attempts == 1);
                assert_eq!(data["state"]["tick"], 0);
                assert_eq!(data["recent"], json!([]));
                json!({"observation":"Start then move to gate","steps":[{"ticks":1,"input":{"button":"start"}},{"ticks":239,"input":{"x":1}}]})
            }
            "inspect" => {
                assert_eq!(data["summary"]["outcome"]["phase"], "won");
                json!({"diagnosis":"Reached exit"})
            }
            "repair" if attempts == 2 => {
                assert_eq!(data["feedback"]["applied"], true);
                json!({"choice":"stop","reason":"No further useful changes"})
            }
            "verify" => {
                let pair = &data["comparison"]["live"];
                assert_eq!(pair["after"]["phase"], "won");
                assert_eq!(pair["before"]["phase"], "won");
                assert_eq!(pair["safe"], true);
                json!({"approve":true,"reason":"Safe improvement"})
            }
            "repair" => json!({"choice":"local","reason":"Increase tolerance"}),
            _ => panic!("unexpected stage"),
        };
        Ok(answer.to_string())
    }).unwrap();
    assert_eq!(attempts, 2, "{result}");
    assert_eq!(result["applied"], 1);
    assert_eq!(project::load(root).unwrap().1.previous, initial);
    let dir = Path::new(result["report"].as_str().unwrap())
        .parent()
        .unwrap();
    for file in ["live-1.json", "live-2.json"] {
        assert!(dir.join(file).is_file());
    }
}

fn response(prompt: &str, approve: bool) -> String {
    match role(prompt) {
        "test" => json!({"diagnosis":"Test early movement","probe":[{"input":{"start":true}}]}),
        "repair" => json!({"choice":"local","reason":"Try the local edit"}),
        "verify" => json!({"approve":approve,"reason":if approve{"accept"}else{"verify again"}}),
        _ => panic!("unexpected AI request"),
    }
    .to_string()
}
#[test]
fn reviewer_veto_reaches_next_round_and_only_approved_change_is_committed() {
    let temp = Temp::new();
    let root = &temp.0;
    let initial = project::load(root).unwrap().0;
    let mut calls = vec![];
    let result = run_with(root, None, config(), &mut |provider, prompt, frames, _| {
        assert!(frames.is_empty());
        let stage = role(prompt);
        assert_eq!(
            provider,
            if stage == "repair" {
                Provider::Codex
            } else {
                Provider::Claude
            }
        );
        assert_eq!(project::load(root).unwrap().0, initial);
        if calls.len() == 3 {
            assert!(prompt.contains("verify again"));
        }
        if stage == "verify" {
            assert!(prompt.contains("input_hash"));
        }
        calls.push(stage.to_owned());
        Ok(response(prompt, calls.len() > 3))
    })
    .unwrap();
    assert_eq!(
        calls,
        ["test", "repair", "verify", "test", "repair", "verify"]
    );
    assert_eq!(result["applied"], 1, "{result}");
    assert_eq!(result["revision"], project::load(root).unwrap().0);
    assert_eq!(project::load(root).unwrap().1.previous, initial);
    assert_eq!(status(root).unwrap(), result);
    assert!(Path::new(result["summary_html"].as_str().unwrap()).is_file());
}

#[test]
fn approved_review_only_retains_active_game_and_records_replay() {
    let temp = Temp::new();
    let root = &temp.0;
    let old = project::load(root).unwrap().0;
    let result = run_with(
        root,
        None,
        Settings {
            apply: false,
            ..config()
        },
        &mut |_, prompt, _, _| Ok(response(prompt, true)),
    )
    .unwrap();
    assert_eq!(result["applied"], 0);
    assert_eq!(result["accepted"], true, "{result}");
    assert_eq!(project::load(root).unwrap().0, old);
    project::select(root, &json!({"candidate":result["candidate"]})).unwrap();
    let report = fs::read_to_string(result["report"].as_str().unwrap()).unwrap();
    assert!(report.contains("input_hash"));
}

#[test]
fn stale_cancel_malformed_and_concurrent_runs_cannot_replace_a_project() {
    let temp = Temp::new();
    let root = &temp.0;
    let old = project::load(root).unwrap().0;
    let mut s = config();
    s.runs = 12;
    let failure = run_with(root, None, s, &mut |_, _, _, _| Ok("not a response".into()));
    assert!(failure.is_err());
    let failed = status(root).unwrap();
    assert_eq!(failed["status"], "failed");
    let stopped = run_with(root, None, s, &mut |_, _, _, cancelled| {
        assert!(Journal::open(root, s).is_err());
        assert!(cancel(root, failed["run_id"].as_str().unwrap()).is_err());
        let state = status(root).unwrap();
        assert_eq!(state["status"], "running");
        cancel(root, state["run_id"].as_str().unwrap()).unwrap();
        assert!(cancelled());
        Ok("".into())
    })
    .unwrap();
    assert_eq!(stopped["status"], "stopped");
    let drift = run_with(root, None, s, &mut |_, prompt, _, _| {
        let docs = project::safe_dir(root, "docs")?;
        fs::write(docs.join("change.md"), "updated during test")?;
        Ok(response(prompt, true))
    });
    assert!(drift.unwrap_err().to_string().contains("기획서"));
    assert_eq!(project::load(root).unwrap().0, old);
}

#[test]
fn model_cannot_relax_victory_or_submit_arbitrary_commands() {
    let game = crate::template::create("topdown", 1).unwrap();
    let local = Value::Null;
    for op in [
        json!({"op":"set","path":"/replay/phase","value":"playing"}),
        json!({"op":"remove","collection":"actors","id":"gate"}),
        json!({"op":"set","collection":"actors","id":"gate","path":"/size","value":[999,999,999]}),
        json!({"op":"import_asset","value":{}}),
    ] {
        let p = Proposal {
            choice: Choice::Custom,
            reason: "bad".into(),
            operations: vec![op],
        };
        assert!(protocol::operations(&p, &game, &local).is_err());
    }
}
