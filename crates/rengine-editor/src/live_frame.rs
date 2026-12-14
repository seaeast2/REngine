//! Live Play never borrows the launcher's Bevy app, window or input devices.
//! Only the game's verified snapshot reaches the offscreen renderer. The child
//! returns PNG bytes over a pipe and cannot choose a destination on disk.
use crate::{
    Result,
    model::{Game, Widget},
    sim::{Snapshot, Step},
};
use serde_json::Value;
use std::path::Path;

pub(crate) fn visible(w: &Widget, snapshot: &Snapshot) -> bool {
    (w.phase == "all" || w.phase == snapshot.phase)
        && (!w.text.starts_with("@survival.")
            || snapshot
                .labels
                .get(&w.text)
                .is_some_and(|s| !s.trim().is_empty()))
        && (w.text != "{message}" || !snapshot.message.is_empty())
}

pub(crate) fn contains(w: &Widget, point: [f32; 2]) -> bool {
    let [x, y, width, height] = w.rect;
    (x..x + width).contains(&point[0]) && (y..y + height).contains(&point[1])
}

/// Same normalized top-left coordinates, phase filter, and last-button-wins
/// ordering as the window. Transparent buttons are valid interactive regions.
pub fn hit(game: &Game, snapshot: &Snapshot, point: [f32; 2]) -> Result<String> {
    if !point.iter().all(|v| (0.0..=1.0).contains(v)) {
        return Err("click coordinates must be finite and in [0,1]".into());
    }
    let fallback = crate::space::ui::defaults(game);
    fallback
        .iter()
        .chain(&game.ui)
        .rev()
        .find(|w| !w.action.is_empty() && visible(w, snapshot) && contains(w, point))
        .map(|w| w.action.clone())
        .ok_or_else(|| "no active button at that point".into())
}

#[cfg(feature = "render")]
pub use renderer::{capture, worker};

#[cfg(not(feature = "render"))]
pub fn capture(
    _: &Path,
    _: &str,
    _: bool,
    _: &[Step],
    _: &Snapshot,
    _: &Path,
    _: &dyn Fn() -> bool,
) -> Result<()> {
    Err("Live Play images require the render feature. Choose State mode.".into())
}

#[cfg(not(feature = "render"))]
pub fn worker(_: &Path) -> Result<Value> {
    Err("live-frame requires the render feature".into())
}

#[cfg(any(feature = "render", test))]
mod protocol {
    use super::*;
    use crate::{hash, project, sim::Simulation, validate};
    use serde::{Deserialize, Serialize};
    use serde_json::json;
    use std::path::PathBuf;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub(super) struct Request {
        pub revision: String,
        pub candidate: bool,
        pub steps: Vec<Step>,
        pub digest: String,
    }

    impl Request {
        pub fn select(&self, root: &Path) -> Result<Game> {
            if self.revision.len() != 64 || !self.revision.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("invalid live-frame revision".into());
            }
            let pin = if self.candidate {
                json!({"candidate":self.revision})
            } else {
                json!({"revision":self.revision})
            };
            let (_, selected) = project::select(root, &pin)?;
            Ok(selected.game)
        }

        pub fn reproduce(&self, root: &Path) -> Result<(Game, Snapshot)> {
            if self
                .steps
                .iter()
                .map(|step| u64::from(step.ticks))
                .sum::<u64>()
                > 108_000
            {
                return Err("live-frame replay exceeds 30 minutes".into());
            }
            let game = self.select(root)?;
            validate::ensure(root, &game)?;
            let mut sim = Simulation::new(&game);
            for step in &self.steps {
                let c = &step.input;
                if step.ticks == 0
                    || !(-1.0..=1.0).contains(&c.x)
                    || !(-1.0..=1.0).contains(&c.y)
                    || !c.turn.is_finite()
                    || !c.look.is_finite()
                    || c.aim_yaw.is_some_and(|v| !v.is_finite())
                    || !(-1..=1).contains(&c.rotate)
                    || !(-1..=1).contains(&c.zoom)
                    || (!matches!(c.button.as_str(), "" | "start" | "retry")
                        && !(game.mechanic == "survival"
                            && crate::sim::survival::button(&c.button))
                        && !game.ui.iter().any(|w| w.action == c.button))
                {
                    return Err("invalid live-frame input".into());
                }
                for _ in 0..step.ticks {
                    sim.step(c);
                    sim.take_audio();
                }
            }
            // The empty trace is the untouched title at tick zero. Neither
            // the authored replay nor any saved player session is consulted.
            let state = sim.snapshot();
            if hash(&serde_json::to_vec(&state)?) != self.digest {
                return Err("Live Play snapshot differs from replayed inputs".into());
            }
            Ok((game, state))
        }
    }

    /// Accept a fresh PNG in an existing run only. No shell paths, nested
    /// filenames, Windows device names, symlink parents, or overwriting files.
    pub(super) fn destination(root: &Path, output: &Path) -> Result<PathBuf> {
        let base = std::path::absolute(root)?.join(".rengine/autopilot");
        let full = std::path::absolute(output)?;
        let relative = full
            .strip_prefix(&base)
            .map_err(|_| "frame outside Live Play run")?;
        let mut parts = relative.iter();
        let run = parts
            .next()
            .and_then(|p| p.to_str())
            .ok_or("missing Live Play run id")?;
        if run.len() != 32
            || !run.bytes().all(|b| b.is_ascii_hexdigit())
            || parts.next().and_then(|p| p.to_str()) != Some("frames")
        {
            return Err("invalid Live Play frame directory".into());
        }
        let name = parts
            .next()
            .and_then(|p| p.to_str())
            .ok_or("missing frame name")?;
        let stem = name.strip_suffix(".png").ok_or("expected a PNG frame")?;
        let upper = stem.to_ascii_uppercase();
        if parts.next().is_some()
            || stem.is_empty()
            || stem.len() > 128
            || !stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (upper.len() == 4
                && (upper.starts_with("COM") || upper.starts_with("LPT"))
                && upper.as_bytes()[3].is_ascii_digit())
            || !base.join(run).is_dir()
        {
            return Err("invalid Live Play run or frame name".into());
        }
        let dir = project::safe_dir(root, &format!(".rengine/autopilot/{run}/frames"))?;
        let path = dir.join(name);
        if path.is_symlink() || path.try_exists()? {
            return Err("refusing to replace an existing frame".into());
        }
        Ok(path)
    }
}

#[cfg(feature = "render")]
mod renderer {
    use super::{
        protocol::{Request, destination},
        *,
    };
    use crate::{
        hash,
        space::{HEIGHT, WIDTH},
    };
    use base64::prelude::*;
    use serde_json::json;
    use std::{
        fs,
        io::{self, Cursor, Read, Write},
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    const MAX_INPUT: u64 = 16 * 1024 * 1024;
    const MAX_REPLY: u64 = 6 * 1024 * 1024;
    const TIME_LIMIT: Duration = Duration::from_secs(90);

    fn bounded(reader: impl Read, limit: u64) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        reader.take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Live Play message too large",
            ));
        }
        Ok(bytes)
    }

    /// Called in a fresh process on its main thread. No user-supplied path
    /// or output filename is accepted in the request.
    pub fn worker(root: &Path) -> Result<Value> {
        let req: Request = serde_json::from_slice(&bounded(io::stdin().lock(), MAX_INPUT)?)?;
        let (game, state) = req.reproduce(root)?;
        let tick = state.tick;
        let bytes = crate::view::live_png(root, game, state)?;
        req.select(root)?;
        Ok(
            json!({"revision":req.revision,"digest":req.digest,"tick":tick,
            "image_hash":hash(&bytes),"png":BASE64_STANDARD.encode(&bytes)}),
        )
    }

    fn invoke(root: &Path, input: &[u8], cancel: &dyn Fn() -> bool) -> Result<Value> {
        let mut cmd = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .arg("live-frame")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        // Feed inputs and drain both pipes concurrently. In particular, PNG
        // payloads exceed the Windows anonymous pipe buffer by several orders.
        thread::scope(|scope| -> Result<Value> {
            let writer = scope.spawn(move || stdin.write_all(input));
            let reader = scope.spawn(move || bounded(stdout, MAX_REPLY));
            let errors = scope.spawn(move || bounded(stderr, 1024 * 1024));
            let started = Instant::now();
            let status = loop {
                if cancel() || started.elapsed() >= TIME_LIMIT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(if started.elapsed() >= TIME_LIMIT {
                        "Live Play GPU capture timed out"
                    } else {
                        "Live Play capture cancelled"
                    }
                    .into());
                }
                match child.try_wait() {
                    Ok(Some(status)) => break status,
                    Ok(None) => thread::sleep(Duration::from_millis(25)),
                    Err(e) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(e.into());
                    }
                }
            };
            let err = errors
                .join()
                .map_err(|_| "live-frame stderr reader failed")??;
            if !status.success() {
                let tail = &err[err.len().saturating_sub(2048)..];
                return Err(format!(
                    "live-frame exited with {status}: {}",
                    String::from_utf8_lossy(tail).trim()
                )
                .into());
            }
            writer
                .join()
                .map_err(|_| "live-frame input writer failed")??;
            let reply = reader
                .join()
                .map_err(|_| "live-frame output reader failed")??;
            Ok(serde_json::from_slice(&reply)?)
        })
    }

    pub fn capture(
        root: &Path,
        revision: &str,
        candidate: bool,
        steps: &[Step],
        snapshot: &Snapshot,
        output: &Path,
        cancel: &dyn Fn() -> bool,
    ) -> Result<()> {
        if cancel() {
            return Err("Live Play capture cancelled".into());
        }
        destination(root, output)?;
        let req = Request {
            revision: revision.into(),
            candidate,
            steps: steps.to_vec(),
            digest: hash(&serde_json::to_vec(snapshot)?),
        };
        let bytes = serde_json::to_vec(&req)?;
        if bytes.len() as u64 > MAX_INPUT {
            return Err("Live Play input trace too large".into());
        }
        let response = invoke(root, &bytes, cancel)?;
        if response["digest"] != req.digest
            || response["revision"] != revision
            || response["tick"] != snapshot.tick
        {
            return Err("unexpected live-frame response".into());
        }
        let png = BASE64_STANDARD.decode(response["png"].as_str().ok_or("missing frame data")?)?;
        if response["image_hash"] != hash(&png)
            || image::guess_format(&png)? != image::ImageFormat::Png
            || image::ImageReader::with_format(Cursor::new(&png), image::ImageFormat::Png)
                .into_dimensions()?
                != (WIDTH, HEIGHT)
        {
            return Err("invalid Live Play PNG".into());
        }
        req.select(root)?;
        let path = destination(root, output)?;
        if cancel() {
            return Err("Live Play capture cancelled".into());
        }
        let mut file = fs::File::create_new(&path)?;
        let write = file.write_all(&png);
        drop(file);
        if write.is_err() || cancel() {
            let _ = fs::remove_file(path);
            write?;
            return Err("Live Play capture cancelled".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        protocol::{Request, destination},
        *,
    };
    use crate::{
        hash, project,
        sim::{Controls, Simulation},
    };
    use serde_json::json;
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct Project(PathBuf);
    impl Project {
        fn create() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root =
                std::env::temp_dir().join(format!("live-frame-{}-{nonce}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Project {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn defaults_and_active_overlays_follow_the_window_hit_order() {
        let mut game = crate::template::create("topdown", 1).unwrap();
        let mut snapshot = Simulation::new(&game).snapshot();
        assert_eq!(hit(&game, &snapshot, [0.50, 0.64]).unwrap(), "start");
        assert!(hit(&game, &snapshot, [0., 0.]).is_err());
        assert!(hit(&game, &snapshot, [f32::NAN, 0.5]).is_err());
        assert!(hit(&game, &snapshot, [1.01, 0.64]).is_err());
        for (phase, text, action, rect) in [
            ("all", "", "global", [0., 0., 1., 1.]),
            ("playing", "", "west", [0., 0., 0.5, 1.]),
            ("playing", "", "east", [0.5, 0., 0.5, 1.]),
            ("playing", "{message}", "popup", [0.25, 0.25, 0.5, 0.5]),
        ] {
            game.ui.push(Widget {
                phase: phase.into(),
                text: text.into(),
                action: action.into(),
                background: "#00000000".into(),
                rect,
                ..Default::default()
            });
        }
        assert_eq!(hit(&game, &snapshot, [0.50, 0.64]).unwrap(), "global");
        snapshot.phase = "playing".into();
        assert_eq!(hit(&game, &snapshot, [0.49, 0.5]).unwrap(), "west");
        assert_eq!(hit(&game, &snapshot, [0.50, 0.5]).unwrap(), "east");
        snapshot.message = "Ready".into();
        assert_eq!(hit(&game, &snapshot, [0.5, 0.5]).unwrap(), "popup");
    }

    #[test]
    fn reproduces_title_and_live_trace_and_rejects_drift_without_gpu() {
        let temp = Project::create();
        let root = &temp.0;
        let game = crate::template::create("topdown", 1).unwrap();
        let mut sim = Simulation::new(&game);
        let revision = project::init(root, game).unwrap();
        let digest = |sim: &Simulation| hash(&serde_json::to_vec(&sim.snapshot()).unwrap());
        let mut req = Request {
            revision: revision.clone(),
            candidate: false,
            steps: vec![],
            digest: digest(&sim),
        };
        let initial = req.reproduce(root).unwrap().1;
        assert_eq!((initial.tick, initial.phase.as_str()), (0, "title"));
        req.steps = vec![
            Step {
                ticks: 1,
                input: Controls {
                    start: true,
                    ..Default::default()
                },
            },
            Step {
                ticks: 24,
                input: Controls {
                    x: 1.,
                    ..Default::default()
                },
            },
        ];
        assert!(req.reproduce(root).is_err());
        for step in &req.steps {
            for _ in 0..step.ticks {
                sim.step(&step.input);
            }
        }
        req.digest = digest(&sim);
        assert_eq!(req.reproduce(root).unwrap().1.tick, 25);
        let plan = project::plan(
            root,
            &json!({"base_revision":revision,"operations":[
                {"op":"set","path":"/title","value":"Candidate"}
            ]}),
        )
        .unwrap();
        req.revision = plan["candidate"].as_str().unwrap().to_owned();
        assert!(req.reproduce(root).is_err());
        req.candidate = true;
        assert_eq!(req.reproduce(root).unwrap().0.title, "Candidate");
        req.steps[1].ticks = u32::MAX;
        assert!(req.reproduce(root).is_err());
        assert!(!root.join("save.json").exists());
    }

    #[test]
    fn only_new_live_frame_files_are_eligible() {
        let temp = Project::create();
        let root = &temp.0;
        let run =
            project::safe_dir(root, ".rengine/autopilot/0123456789abcdef0123456789abcdef").unwrap();
        let frames = run.join("frames");
        let output = frames.join("r1-after-0.png");
        assert!(destination(root, &output).is_ok());
        assert!(destination(root, &root.join("save.json")).is_err());
        assert!(destination(root, &run.join("r1-t0.png")).is_err());
        assert!(destination(root, &frames.join("deeper/image.png")).is_err());
        assert!(destination(root, &frames.join("NUL.png")).is_err());
        fs::write(&output, b"keep").unwrap();
        assert!(destination(root, &output).is_err());
        assert_eq!(fs::read(output).unwrap(), b"keep");
    }

    #[cfg(feature = "render")]
    #[test]
    fn cancellation_precedes_file_creation_or_gpu_startup() {
        let temp = Project::create();
        let root = &temp.0;
        let state = Simulation::new(&crate::template::create("topdown", 1).unwrap()).snapshot();
        let path = root.join("ignored.png");
        let error = capture(root, "", false, &[], &state, &path, &|| true).unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        assert!(!path.exists());
    }

    #[cfg(not(feature = "render"))]
    #[test]
    fn no_renderer_is_an_explicit_error() {
        assert!(
            worker(Path::new("."))
                .unwrap_err()
                .to_string()
                .contains("render")
        );
    }
}
