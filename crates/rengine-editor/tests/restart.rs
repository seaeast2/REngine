use rengine_editor::{Result, project, sim};
use std::{env, fs, path::PathBuf, process::Command, time::SystemTime};

const CHILD_ROOT: &str = "RENGINE_TEST_DELIVERY_RESTART_DIR";
const CHECKPOINT: usize = 125;

#[test]
fn delivery_survives_process_restart() -> Result<()> {
    if let Some(root) = env::var_os(CHILD_ROOT) {
        let root = PathBuf::from(root);
        let game = project::load(&root)?.1.game;
        let mut play = sim::Simulation::new(&game);
        let mut inputs = game
            .replay
            .steps
            .iter()
            .flat_map(|step| std::iter::repeat_n(&step.input, step.ticks as usize));
        let save = root.join("save.json");
        if !save.try_exists()? {
            for input in inputs.by_ref().take(CHECKPOINT) {
                play.step(input);
            }
            assert_eq!(play.snapshot().tick, CHECKPOINT as u32);
            return project::write(&save, play.save().as_bytes());
        }
        play.load(&fs::read_to_string(save)?)?;
        let mid = play.snapshot();
        assert_eq!(mid.tick, CHECKPOINT as u32);
        assert_eq!(mid.vehicle, "van");
        assert!(mid.flags.contains("parcel") && !mid.zones.contains("port"));
        for input in inputs.skip(CHECKPOINT) {
            play.step(input);
        }
        let end = play.snapshot();
        assert_eq!(end.phase, "won");
        assert!(end.zones.contains("market"));
        return project::write(&root.join("final.json"), &project::bytes(&end)?);
    }

    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)?
        .as_nanos();
    let root = env::temp_dir()
        .canonicalize()?
        .join(format!("rengine-restart-{}-{nonce}", std::process::id()));
    fs::create_dir(&root)?;
    let game = sim::delivery_game();
    let expected = project::bytes(&sim::replay(&game)?)?;
    project::init(&root, game)?;
    // Require an artifact from each child: an incorrect --exact filter can
    // otherwise run zero tests and still return a successful exit code.
    for artifact in ["save.json", "final.json"] {
        let status = Command::new(env::current_exe()?)
            .args([
                "--exact",
                stringify!(delivery_survives_process_restart),
                "--nocapture",
            ])
            .env(CHILD_ROOT, &root)
            .status()?;
        assert!(
            status.success() && root.join(artifact).is_file(),
            "child {artifact}: {status}"
        );
    }
    assert!(
        fs::read(root.join("final.json"))? == expected,
        "resumed snapshot differs from uninterrupted replay"
    );
    assert_eq!(root.canonicalize()?, root);
    fs::remove_dir_all(root)?;
    Ok(())
}
