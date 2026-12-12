//! Local-only integration test. The commercial source media stays outside Git.
use rengine_editor::{
    project,
    sim::{Controls, Simulation},
    validate,
};
use std::{env, path::PathBuf};

#[test]
#[ignore = "set RENGINE_DEMOS to the collection built by scripts/demos/build.py"]
fn all_seven_games_resume_and_retry() {
    let folder = PathBuf::from(env::var_os("RENGINE_DEMOS").expect("set RENGINE_DEMOS"));
    for id in [
        "fps", "rogue", "strategy", "souls", "platform", "racing", "puzzle",
    ] {
        let root = folder.join(id);
        let (_, revision) = project::load(&root).unwrap();
        let g = &revision.game;
        assert_eq!(g.mechanic, id);
        assert!(
            g.assets
                .iter()
                .any(|a| a.tags.iter().any(|t| t == "warehouse"))
        );
        let verified = validate::complete(&root, g).unwrap();
        #[cfg(feature = "render")]
        for asset in g.assets.iter().filter(|a| a.kind == "audio") {
            use bevy::audio::{AudioSource, Decodable};
            let source = AudioSource {
                bytes: std::fs::read(root.join(&asset.path)).unwrap().into(),
            };
            let mut samples = source.decoder();
            assert!(samples.any(|s| s.abs() > 0.00001), "silent {}", asset.path);
        }
        let mut play = Simulation::new(g);
        let inputs = g
            .replay
            .steps
            .iter()
            .flat_map(|step| std::iter::repeat_n(&step.input, step.ticks as usize));
        let mut restored = None;
        for (i, input) in inputs.enumerate() {
            play.step(input);
            if i as u32 == verified.tick / 2 {
                let mut fresh = Simulation::new(g);
                fresh.load(&play.save()).unwrap();
                assert_eq!(play.save(), fresh.save(), "{id} checkpoint");
                restored = Some(fresh);
            } else if let Some(sim) = restored.as_mut() {
                sim.step(input);
            }
        }
        let mut restored = restored.unwrap();
        assert_eq!(play.save(), restored.save(), "{id} replay after load");
        assert_eq!(restored.snapshot().phase, "won", "{id}");
        restored.step(&Controls {
            retry: true,
            ..Default::default()
        });
        let start = restored.snapshot();
        assert_eq!(start.phase, "playing", "{id} retry");
        assert_eq!(start.health, g.health);
        assert_eq!(start.elapsed, 1);
        assert_eq!(start.score, 0, "{id}");
        eprintln!(
            "{id}: {} assets, {} cases, {} ticks",
            g.assets.len(),
            1 + g.scenarios.len(),
            verified.tick
        );
    }
}
