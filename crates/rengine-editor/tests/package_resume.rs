//! Exercise the actual packaged entry point with no project tree or renderer.
use rengine_editor::{Result, hash, model::Game, project, sim, template};
use serde_json::Value;
use std::{
    env, fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn verify_package(game: Game, tick: Option<u32>) -> Result<()> {
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let root = env::temp_dir()
        .canonicalize()?
        .join(format!("rengine-resume-{}-{nonce}", std::process::id()));
    fs::create_dir(&root)?;
    let package = root.join("game");
    let scratch = root.join("재시작 검사");
    fs::create_dir(&package)?;
    let exe = package.join(format!("Game{}", env::consts::EXE_SUFFIX));
    let binary = env!("CARGO_BIN_EXE_rengine");
    if fs::hard_link(binary, &exe).is_err() {
        fs::copy(binary, &exe)?;
    }
    let data = project::bytes(&project::Revision {
        number: 1,
        previous: String::new(),
        design: String::new(),
        game,
    })?;
    fs::write(package.join("game.json"), &data)?;
    fs::write(package.join("release.id"), hash(&data))?;
    // Neither this primary nor the fallback may be read as the test slot.
    for name in ["save.json", "save.bak.json"] {
        fs::write(package.join(name), b"unrelated-player-session")?;
    }
    let mut cmd = if tick.is_some() {
        let mut tool = Command::new(binary);
        tool.arg("verify-resume").arg(&package);
        tool
    } else {
        let mut tool = Command::new(&exe);
        tool.arg("--verify-resume");
        tool
    };
    cmd.current_dir(&root).arg(&scratch);
    if let Some(n) = tick {
        cmd.arg("--tick").arg(n.to_string());
    }
    let result = cmd.output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value = serde_json::from_slice(&result.stdout)?;
    let on_disk: Value =
        serde_json::from_slice(&fs::read(scratch.join("resume-verification.json"))?)?;
    assert_eq!(report, on_disk);
    assert_eq!(report["passed"], true);
    assert_eq!(report["editor"]["phase"], "won");
    if let Some(n) = tick {
        assert_eq!(report["checkpoint_tick"], n);
    }
    let continuous = &report["uninterrupted"];
    let resumed = &report["resumed"];
    assert_ne!(continuous["pid"], resumed["pid"]);
    assert_eq!(continuous["stage"], "save");
    assert_eq!(resumed["stage"], "restore");
    for key in ["checkpoint_hash", "checkpoint_view_hash", "final_hash"] {
        assert_eq!(continuous[key].as_str().unwrap().len(), 64);
        assert_eq!(continuous[key], resumed[key]);
    }
    assert_eq!(continuous["result"], report["editor"]);
    assert_eq!(resumed["result"], report["editor"]);
    let slot = fs::read(scratch.join("save.json"))?;
    assert_eq!(hash(&slot), resumed["checkpoint_hash"].as_str().unwrap());
    assert!(!scratch.join("save.bak.json").exists());
    // A repeated command cannot reuse the folder, even with the same release.
    assert!(!cmd.output()?.status.success());
    assert_eq!(fs::read(scratch.join("save.json"))?, slot);
    assert!(
        !Command::new(&exe)
            .arg("--verify-resume")
            .arg(&package)
            .output()?
            .status
            .success()
    );
    for name in ["save.json", "save.bak.json"] {
        assert_eq!(
            fs::read(package.join(name))?.as_slice(),
            b"unrelated-player-session"
        );
    }
    for name in [
        "resume-request.json",
        "save.json",
        "resume-verification.json",
    ] {
        fs::remove_file(scratch.join(name))?;
    }
    fs::remove_dir(scratch)?;
    for name in ["game.json", "release.id", "save.json", "save.bak.json"] {
        fs::remove_file(package.join(name))?;
    }
    fs::remove_file(exe)?;
    fs::remove_dir(package)?;
    fs::remove_dir(root)?;
    Ok(())
}

#[test]
fn packaged_survival_uses_an_isolated_slot_across_processes() -> Result<()> {
    verify_package(template::create("survival", 3)?, None)
}

#[test]
fn editor_can_resume_a_packaged_delivery_in_the_middle_of_a_segment() -> Result<()> {
    verify_package(sim::delivery_game(), Some(125))
}
