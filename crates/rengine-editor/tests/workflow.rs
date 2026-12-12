use rengine_editor::{api::call, design, mcp, project, sim, template, validate};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

struct Fixture(PathBuf);

#[test]
fn mcp_bootstraps_only_local_declarative_plans() {
    let f = Fixture::new();
    assert!(
        call(
            &f.0,
            "create_project",
            &json!({"markdown":"ordinary text must not start Codex"})
        )
        .is_err()
    );
    let args = json!({"markdown":"# test\n```rengine\n{\"title\":\"test\",\"template\":\"topdown\"}\n```"});
    let data = f.tool("create_project", args.clone());
    assert_eq!(data["revision"], f.revision());
    assert_eq!(data["codex_attempts"], 0);
    assert!(call(&f.0, "create_project", &args).is_err());
}

#[test]
fn offline_repair_preserves_assertions_and_honors_dry_runs() {
    let f = Fixture::new();
    let note = f.0.join("docs/repair.md");
    fs::write(&note, "Clear the path without weakening any objective.").unwrap();
    let mut game = template::create("first_person", 3).unwrap();
    game.actors.push(rengine_editor::model::Actor {
        id: "obstruction".into(),
        kind: "solid".into(),
        pos: [0., 1., -1.8],
        size: [3., 2., 0.6],
        ..Default::default()
    });
    let base = project::init(&f.0, game).unwrap();
    let mut count = 0;
    let report = design::revise_with(&f.0, &note, false, true, |prompt, images| {
        count += 1;
        assert!(images.is_empty());
        assert!(prompt.contains("blocked") && prompt.contains("obstruction"));
        let operation = if count == 1 {
            json!({"op":"set","path":"/replay/expect","value":[]})
        } else {
            assert!(prompt.contains("preserve original scenarios"));
            json!({"op":"translate","ids":["obstruction"],"by":[4,0,0]})
        };
        Ok(json!({"operations":[operation],"assumptions":[],"unmet":[]}).to_string())
    })
    .unwrap();
    assert_eq!(report["attempts"], 2);
    assert_eq!(f.revision(), base);
    assert_eq!(f.tool("apply_changes", report)["phase"], "won");
    assert_ne!(f.revision(), base);
}

#[test]
fn evidence_checks_all_assertions_including_extra_scenarios() {
    let f = Fixture::new();
    let plan = design::embedded(include_str!("../../../examples/signal.md"))
        .unwrap()
        .unwrap();
    project::init(&f.0, design::compile(&f.0, &plan).unwrap()).unwrap();
    let report = f.tool("verify_game", json!({"capture":false,"ticks":[1,66,211]}));
    assert_eq!(report["result"]["scenarios"][1]["id"], "timeout-and-retry");
    assert_eq!(report["result"]["capture_status"], "skipped");
    let wrong=f.plan(json!([{"op":"set","collection":"scenarios","id":"first-signal","path":"/goals","value":2}]));
    let err = call(&f.0, "apply_changes", &wrong).unwrap_err().to_string();
    assert!(err.contains("first-signal"), "{err}");
}
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let base = std::env::temp_dir().canonicalize().unwrap();
        let path = base.join(format!(
            "rengine-test-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        fs::create_dir(path.join("docs")).unwrap();
        fs::create_dir(path.join("assets")).unwrap();
        Self(path)
    }
    fn game() -> Self {
        let fixture = Self::new();
        project::init(&fixture.0, template::create("first_person", 3).unwrap()).unwrap();
        fixture
    }
    fn tool(&self, tool: &str, args: Value) -> Value {
        call(&self.0, tool, &args).unwrap_or_else(|e| panic!("{tool}: {e}"))
    }
    fn revision(&self) -> String {
        project::load(&self.0).unwrap().0
    }
    fn plan(&self, ops: Value) -> Value {
        self.tool(
            "plan_changes",
            json!({"base_revision":self.revision(),"operations":ops}),
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        if self.0.parent() == std::env::temp_dir().canonicalize().ok().as_deref()
            && self
                .0
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("rengine-test-")
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn all_templates_win_through_input_and_save_games_round_trip() {
    let f = Fixture::new();
    for mode in [
        "topdown",
        "platformer",
        "first_person",
        "third_person",
        "delivery",
    ] {
        let game = template::create(mode, 3).unwrap();
        let end = validate::complete(&f.0, &game).unwrap_or_else(|e| panic!("{mode} {e}"));
        assert!(end.events.iter().any(|e| e.name == "won"));
        let sim = sim::Simulation::new(&game);
        let mut loaded = sim::Simulation::new(&game);
        loaded.load(&sim.save()).unwrap();
        assert_eq!(json!(sim.snapshot()), json!(loaded.snapshot()));
    }
}
#[test]
fn occlusion_blocked_replay_repair_revision_conflict_undo() {
    let f = Fixture::game();
    let base = f.revision();
    let wall = json!({"op":"add","collection":"actors","value":{"id":"obstruction","kind":"solid","pos":[0,1,-2],"size":[3,3,1]}});
    let bad = f.plan(json!([wall]));
    assert_eq!(bad["valid"], true);
    let obs = f.tool(
        "observe_view",
        json!({"candidate":bad["candidate"],"tick":1}),
    );
    let relay = obs["result"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == "relay-1")
        .unwrap();
    assert_eq!(relay["occlusion"]["fully_blocked"], true);
    assert!(
        relay["occlusion"]["blockers"]["obstruction"]
            .as_u64()
            .unwrap()
            > 0
    );
    let error = call(&f.0, "apply_changes", &bad).unwrap_err().to_string();
    assert!(error.contains("obstruction"), "{error}");
    assert_eq!(base, f.revision());
    let ok =
        f.plan(json!([wall,{"op":"translate","ids":["obstruction"],"by":[4.1,0,0],"snap":0.5}]));
    let result = f.tool("apply_changes", ok.clone());
    assert_eq!(result["phase"], "won");
    assert_eq!(f.tool("apply_changes", ok)["already_applied"], true);
    assert!(call(&f.0, "apply_changes", &bad).is_err());
    assert_eq!(
        f.tool("inspect_entity", json!({"id":"obstruction"}))["result"]["actor"]["pos"][0],
        4.0
    );
    let reverted = f.tool(
        "revert_changes",
        json!({"base_revision":result["revision"],"restore":base}),
    );
    assert_ne!(reverted["revision"], base);
    assert!(call(&f.0, "inspect_entity", &json!({"id":"obstruction"})).is_err());
    assert_eq!(f.tool("history", json!({})).as_array().unwrap().len(), 3);
}

#[test]
fn design_drift_candidate_tampering_and_invalid_assets_are_blocked() {
    let f = Fixture::game();
    let ops = json!([{"op":"set","path":"/title","value":"updated"}]);
    let p = f.plan(ops.clone());
    fs::write(f.0.join("docs/review.md"), "# changes").unwrap();
    assert!(call(&f.0, "apply_changes", &p).is_err());
    let p = f.plan(ops);
    fs::write(
        f.0.join(format!(
            ".rengine/candidates/{}.json",
            p["candidate"].as_str().unwrap()
        )),
        b"{}",
    )
    .unwrap();
    assert!(call(&f.0, "apply_changes", &p).is_err());
    assert!(
        call(
            &f.0,
            "read_design_doc",
            &json!({"path":"docs/../game.json"})
        )
        .is_err()
    );
    let p = f.plan(
        json!([{"op":"set","collection":"actors","id":"hero","path":"/asset","value":"missing"}]),
    );
    assert_eq!(p["valid"], false);
    assert!(call(&f.0, "apply_changes", &p).is_err());
}

#[test]
fn resources_prefabs_hierarchy_and_ui_are_verified_at_publish_time() {
    let f = Fixture::game();
    let path = f.0.join("assets/tile.png");
    image::RgbaImage::new(4, 7).save(&path).unwrap();
    let ops = json!([
        {"op":"import_asset","value":{"id":"tile","path":"assets/tile.png","tags":["moss"]}},
        {"op":"add","collection":"prefabs","value":{"id":"leaf","asset":"tile","kind":"prop"}},
        {"op":"paint_grid","prefab":"leaf","id":"garden","count":[2,3],"plane":"xz","cell":[0.5,0.25],"pos":[9,0,0]},
        {"op":"set","collection":"prefabs","id":"leaf","path":"/color","value":"#004411"},
        {"op":"sync_prefab","prefab":"leaf","fields":["color"]},
        {"op":"set","collection":"actors","id":"garden-5","path":"/parent","value":"garden-1"},
        {"op":"add","collection":"ui","value":{"id":"status","text":"{score}"}}
    ]);
    let preview = f.plan(ops.clone());
    assert_eq!(preview["valid"], true);
    image::RgbaImage::new(8, 12).save(&path).unwrap();
    assert!(call(&f.0, "apply_changes", &preview).is_err());
    f.tool("apply_changes", f.plan(ops));
    let details = f.tool("inspect_asset", json!({"id":"tile"}));
    assert_eq!(
        details["result"]["references"]["actors"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    assert_eq!(
        details["result"]["asset"]["metadata"]["details"]["height"],
        12
    );
    let child = f.tool("inspect_entity", json!({"id":"garden-5"}));
    assert_eq!(child["result"]["actor"]["color"], "#004411");
    let invalid = f.plan(json!([
        {"op":"set","collection":"actors","id":"garden-1","path":"/parent","value":"garden-5"},
        {"op":"set","collection":"ui","id":"status","path":"/rect","value":[0.8,0,0.5,0.2]}]));
    assert!(invalid["diagnostics"].to_string().contains("cycle"));
    assert!(invalid["diagnostics"].to_string().contains("clipped"));
}

#[test]
fn real_plans_and_planner_repair_use_same_validation() {
    for doc in [
        include_str!("../../../examples/signal.md"),
        include_str!("../../../examples/courier.md"),
        include_str!("../../../examples/chimes.md"),
    ] {
        let f = Fixture::new();
        let plan = design::embedded(doc).unwrap().unwrap();
        design::compile(&f.0, &plan).unwrap();
    }
    let f = Fixture::new();
    let mut calls = 0;
    let (plan, _, attempt) = design::generate(&f.0, "# test", |prompt| {
        calls += 1;
        let operations = if calls == 1 {
            json!([{"op":"remove","collection":"actors","id":"hero"}])
        } else {
            assert!(prompt.contains("expected exactly one player"));
            json!([])
        };
        Ok(json!({"template":"platformer","title":"Test","operations":operations}).to_string())
    })
    .unwrap();
    assert_eq!(attempt, 2);
    assert_eq!(plan.title, "Test");
    assert!(!f.0.join("game.json").exists());
}

#[test]
fn puzzle_emits_three_notes_for_the_demo_sequence() {
    let f = Fixture::new();
    let plan = design::embedded(include_str!("../../../examples/chimes.md"))
        .unwrap()
        .unwrap();
    let game = design::compile(&f.0, &plan).unwrap();
    let mut sim = sim::Simulation::new(&game);
    let mut notes = vec![];
    for step in &game.replay.steps {
        for _ in 0..step.ticks {
            sim.step(&step.input);
            for cue in sim.take_audio() {
                if let sim::Action::Tone { hz, duration } = cue {
                    notes.push((hz, duration))
                }
            }
        }
    }
    assert_eq!(sim.snapshot().phase, "won");
    let sequence = [(659.25, 27), (783.99, 27), (523.25, 27)];
    assert!(
        notes.starts_with(&sequence) && notes.ends_with(&sequence),
        "{notes:?}"
    );
    assert!(notes.len() >= 6);
}

#[test]
fn mcp_and_cli_return_same_scene_and_process_survives_bad_request() {
    let f = Fixture::game();
    let request = json!({"jsonrpc":"2.0","id":42,"method":"tools/call","params":{"name":"query_scene","arguments":{"kind":"goal"}}});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rengine"))
        .arg("mcp")
        .arg(&f.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.take().unwrap(),
        "bad\n{}\n{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        request
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let lines = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["error"]["code"], -32700);
    assert_eq!(lines[1], mcp::handle(&f.0, request).unwrap());
    let cli = f.tool("query_scene", json!({"kind":"goal"}));
    assert_eq!(
        cli,
        serde_json::from_str::<Value>(lines[1]["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    );
}
