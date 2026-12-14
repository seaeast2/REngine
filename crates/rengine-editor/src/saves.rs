//! Local play slots preserve the original Simulation JSON format. Neither
//! offline verification nor replay playback opens a player's saves.
use crate::{Result, model::Game, sim::Simulation};
use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restored {
    Primary,
    Backup,
}

fn backup(path: &Path) -> PathBuf {
    path.with_extension("bak.json")
}

fn regular(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(format!("not a regular save file: {}", path.display()).into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

// Only delete a temporary file owned by this save attempt. In particular,
// never remove the old slot in preparation for a rename.
struct Staged(Option<PathBuf>);
impl Drop for Staged {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = fs::remove_file(p);
        }
    }
}

impl Staged {
    fn write(path: &Path, bytes: &[u8], verifier: Option<&mut Simulation>) -> Result<Self> {
        let name = format!(
            ".save-{}-{}.tmp",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let temp = path.with_file_name(name);
        let mut staged = Self(None);
        let mut file = File::create_new(&temp)?;
        staged.0 = Some(temp.clone());
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        let disk = fs::read_to_string(&temp)?;
        if disk.as_bytes() != bytes {
            return Err("save verification failed after write".into());
        }
        // Only the previous slot was already parsed before staging its copy.
        if let Some(world) = verifier {
            world.load(&disk)?;
        }
        Ok(staged)
    }

    fn commit(mut self, path: &Path) -> Result<()> {
        regular(path)?;
        fs::rename(self.0.as_ref().expect("uncommitted save"), path)?;
        self.0 = None;
        Ok(())
    }
}

/// Replace save.json only after a read-back succeeds. A corrupt or incompatible
/// primary must never displace a working save.bak.json.
pub fn store(path: &Path, game: &Game, sim: &Simulation) -> Result<()> {
    let mut verifier = Simulation::new(game);
    let next = Staged::write(path, sim.save().as_bytes(), Some(&mut verifier))?;
    if regular(path)? {
        let previous = fs::read(path)?;
        if let Ok(text) = std::str::from_utf8(&previous)
            && verifier.load(text).is_ok()
        {
            let other = backup(path);
            Staged::write(&other, &previous, None)?.commit(&other)?;
        }
    }
    next.commit(path)
}

/// Simulation::load validates in a temporary World and only replaces the live
/// session on success. Loading never writes to disk, even during recovery.
pub fn restore(path: &Path, sim: &mut Simulation) -> Result<Restored> {
    fn attempt(p: &Path, sim: &mut Simulation) -> Result<()> {
        if !regular(p)? {
            return Err(format!("no save at {}", p.display()).into());
        }
        let data = fs::read_to_string(p)?;
        sim.load(&data)?;
        Ok(())
    }
    match attempt(path, sim) {
        Ok(()) => Ok(Restored::Primary),
        Err(primary) => match attempt(&backup(path), sim) {
            Ok(()) => Ok(Restored::Backup),
            Err(previous) => Err(format!("primary: {primary}, backup: {previous}").into()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Actor, sim::Controls};

    struct Slot(PathBuf);
    impl Slot {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "rengine-local-save-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir.join("save.json"))
        }
    }
    impl Drop for Slot {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
            let _ = fs::remove_file(backup(&self.0));
            let _ = fs::remove_dir(self.0.parent().unwrap());
        }
    }
    fn game() -> Game {
        Game {
            title: "Save test".into(),
            actors: vec![Actor {
                id: "p".into(),
                kind: "player".into(),
                ..Default::default()
            }],
            ..Game::default()
        }
    }

    #[test]
    fn legacy_slot_and_last_good_backup_survive_corruption() {
        let g = game();
        let mut sim = Simulation::new(&g);
        let p = Slot::new();
        let first = sim.save();
        fs::write(&p.0, &first).unwrap();
        sim.step(&Controls {
            start: true,
            x: 1.,
            ..Default::default()
        });
        let second = sim.save();
        store(&p.0, &g, &sim).unwrap();
        assert_eq!(fs::read_to_string(backup(&p.0)).unwrap(), first);
        sim.step(&Controls::default());
        assert_eq!(restore(&p.0, &mut sim).unwrap(), Restored::Primary);
        assert_eq!(sim.save(), second);
        fs::write(&p.0, [0xff, 0x00]).unwrap();
        assert_eq!(restore(&p.0, &mut sim).unwrap(), Restored::Backup);
        assert_eq!(sim.save(), first);
        sim.step(&Controls {
            start: true,
            y: 1.,
            ..Default::default()
        });
        store(&p.0, &g, &sim).unwrap();
        assert_eq!(fs::read_to_string(backup(&p.0)).unwrap(), first);
        assert_eq!(fs::read_to_string(&p.0).unwrap(), sim.save());
    }

    #[test]
    fn failed_candidate_and_failed_load_leave_slot_and_session_untouched() {
        let g = game();
        let mut sim = Simulation::new(&g);
        let p = Slot::new();
        store(&p.0, &g, &sim).unwrap();
        let mut different = g.clone();
        different.title = "other revision".into();
        assert!(store(&p.0, &different, &sim).is_err());
        assert_eq!(fs::read_to_string(&p.0).unwrap(), sim.save());
        assert_eq!(fs::read_dir(p.0.parent().unwrap()).unwrap().count(), 1);
        fs::write(&p.0, b"broken").unwrap();
        fs::write(backup(&p.0), Simulation::new(&different).save()).unwrap();
        let before = sim.save();
        assert!(restore(&p.0, &mut sim).is_err());
        assert_eq!(before, sim.save());
    }

    #[test]
    fn a_blocked_backup_cannot_displace_the_primary() {
        let g = game();
        let mut sim = Simulation::new(&g);
        let p = Slot::new();
        store(&p.0, &g, &sim).unwrap();
        let first = sim.save();
        fs::create_dir(backup(&p.0)).unwrap();
        sim.step(&Controls {
            start: true,
            ..Default::default()
        });
        assert!(store(&p.0, &g, &sim).is_err());
        fs::remove_dir(backup(&p.0)).unwrap();
        assert_eq!(fs::read_to_string(&p.0).unwrap(), first);
        assert_eq!(fs::read_dir(p.0.parent().unwrap()).unwrap().count(), 1);
    }
}
