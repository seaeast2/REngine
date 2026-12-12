use super::*;

struct Local(std::path::PathBuf);
impl Local {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("re-autoplay-{}-{nanos}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Local {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn reproducible_across_edits_and_rejects_damaged_evidence() {
    let temp = Local::new();
    let root = &temp.0;
    crate::design::create_text(include_str!("../../../../examples/chimes.md"), root, true).unwrap();
    let original = fs::read(root.join("game.json")).unwrap();
    let args = json!({"runs":48,"seed":55,"capture":false});
    let first = call(root, "autoplay", &args).unwrap();
    let repeat = call(root, "autoplay", &args).unwrap();
    assert_eq!(first["search"]["source"], "search");
    assert_eq!(first["summary"]["variants"], 44);
    assert_eq!(first["summary"]["explorations"], 4);
    assert_eq!(first["confirmed"], first["summary"]["failed"]);
    assert_eq!(first["timings"], repeat["timings"]);
    assert_eq!(first["summary"], repeat["summary"]);
    assert!(first["fix"]["runs"] == 48);
    assert_eq!(fs::read(root.join("game.json")).unwrap(), original);
    let file = std::path::PathBuf::from(first["report"].as_str().unwrap());
    let output = file.parent().unwrap();
    let full: Value =
        serde_json::from_slice(&fs::read(output.join("report.json")).unwrap()).unwrap();
    let failure = &full["failures"][0];
    assert_eq!(failure["confirmed"], true);
    let replay = json!({"run_id":full["run_id"],"index":failure["index"],"capture":false});
    let reproduced = call(root, "reproduce_failure", &replay).unwrap();
    assert_eq!(reproduced["confirmed"], true);
    assert!(
        call(
            root,
            "reproduce_failure",
            &json!({"run_id":"../","index":1})
        )
        .is_err()
    );
    let mut source: project::Revision = serde_json::from_slice(&original).unwrap();
    source.game.title = "Changed".into();
    fs::write(root.join("game.json"), project::bytes(&source).unwrap()).unwrap();
    let after = call(root, "reproduce_failure", &replay).unwrap();
    assert_eq!(after["outcome"], reproduced["outcome"]);
    assert_ne!(after["revision"], after["active_revision"]);
    fs::write(output.join(failure["replay"].as_str().unwrap()), b"{}").unwrap();
    assert!(call(root, "reproduce_failure", &replay).is_err());
}

#[test]
fn skips_invalid_options_and_stale_inputs_without_writing() {
    let temp = Local::new();
    let g = crate::template::create("topdown", 1).unwrap();
    project::init(&temp.0, g).unwrap();
    assert!(call(&temp.0, "autoplay", &json!({"revision":"stale"})).is_err());
    assert!(call(&temp.0, "autoplay", &json!({"runs":0})).is_err());
    assert!(!temp.0.join(".rengine/autoplay").exists());
}

#[test]
fn full_seeded_trial_comparison_keeps_existing_checks() {
    let temp = Local::new();
    let root = &temp.0;
    let mut game = crate::template::create("topdown", 1).unwrap();
    game.replay.steps.clear();
    game.replay.expect.clear();
    project::init(root, game).unwrap();
    let result = call(root, "autoplay", &json!({"runs":32,"capture":false})).unwrap();
    assert_eq!(result["search"]["won"], true);
    assert_eq!(result["regression"], false);
    assert_ne!(result["fix"]["accepted"], true);
    assert!(result["fix"]["candidate"].is_null());
}

#[test]
fn check_arguments() {
    for args in [
        json!({"runs":0}),
        json!({"budget":4001}),
        json!({"seed":-1}),
        json!({"shots":25}),
        json!({"fix":"yes"}),
    ] {
        assert!(Options::read(&args).is_err());
    }
}
