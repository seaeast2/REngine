use rengine_editor::{Result, api, design, mcp, package, project, sim, template};
use serde_json::{Value, json};
use std::{env, fs, path::Path};

const HELP: &str = r#"REngine Editor
  rengine studio [--project <folder>]   launch the drag-and-drop editor
  rengine ai [--create codex --test claude --repair codex --verify claude]
      [--rounds 1..10 --runs 12..10000 --target 1..100 --apply|--review]
  rengine autopilot <project> [--design <brief.md>] [same options as ai, for this run]
  rengine autopilot <project> --status | --cancel <run_id>
  rengine live <project> [--design <brief.md>] [--mode hybrid|state|vision] [--turns 1..60]
      [--test codex|claude --repair codex|claude --verify codex|claude --rounds N --runs N --target N --review|--apply]
  rengine ai --live|--batch [--mode hybrid|state|vision --turns N]
  rengine create <design.md> <project> [--offline] [--no-package] [--no-capture]
  rengine revise <note.md> <project> [--visual] [--dry-run]
  rengine <design.md>                   create adjacent project and tested package
  rengine example <template> <project>  topdown | platformer | first_person | third_person | delivery | survival
  rengine play <project>                launch the game
  rengine review <project> [--focus ID] launch viewport, hierarchy and inspector
  rengine preview <project> [--watch]   write local HTML with Markdown and scene map
  rengine capture <project> <tick>      render 1280 x 720 replay PNG
  rengine arcade <collection> [--capture file.png]    browse a local demo collection
  rengine test <project>                play the authored scenario without a window
  rengine autoplay <project> [--runs 1000] [--seed 42] [--budget 400] [--shots 3] [--no-capture] [--no-fix]
  rengine reproduce <project> <run_id> <index> [--no-capture] [--tick N] [--watch]
  rengine verify <project>              run regressions and capture replay evidence
  rengine build <project>               package and independently replay the game
  rengine verify-resume <package> <new-folder> [--tick N]   compare two Game processes
  Game --verify-resume <new-folder> [--tick N]             use only a fresh save slot
  rengine format-project                read a game.json from stdin, write canonical UTF-8 to stdout
  rengine call <project> <tool> [JSON | @file.json | -]
  rengine tools                         print MCP schemas
  rengine unity scan <warehouse> [--search term]    find local packages
  rengine unity list <package|Assets> [--supported] [--search term] [--kind kind]
  rengine unity import <package|Assets> <project> [--path name] [--stage] [--replace]
  rengine unity slice <atlas.png> <out-dir> <frames.json>    cut top-left pixel rectangles
      [--texture path|none] [--inner package] [--license text] [--offset N] [--limit 1..500]
      [--pivot fit|center|ground|source] [--fingerprint listing-hash]
  rengine mcp <project>                 run stdio MCP server
  rengine benchmark                     measure two and 66 district simulation
  rengine benchmark --frames [--expanded]   time offscreen rendering and zone transitions
  rengine benchmark --frames --project <folder> [--warmup 1800] [--samples 10800]
      profile the project replay at 1920 x 1080, one fixed tick per frame
Plain Markdown uses the selected creation CLI. Embedded rengine plans compile locally.
Autopilot sends game data to the assigned providers, including for embedded projects."#;

fn main() {
    match run() {
        Ok(Some(result)) => println!("{}", serde_json::to_string_pretty(&result).unwrap()),
        Ok(None) => {}
        Err(e) => {
            eprintln!("{}", json!({"error":e.to_string()}));
            std::process::exit(1)
        }
    }
}

fn run() -> Result<Option<Value>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let arg =
        |i: usize| -> Result<&str> { args.get(i).map(String::as_str).ok_or_else(|| HELP.into()) };
    let flag = |key: &str| args.iter().any(|s| s == key);
    let exe = env::current_exe()?;
    let dir = exe.parent().ok_or("missing executable directory")?;
    #[cfg(feature = "render")]
    if args.first().is_some_and(|op| op == "arcade")
        || (args.is_empty() && exe.file_stem().is_some_and(|s| s == "Arcade"))
    {
        let folder = if args.is_empty() {
            dir
        } else {
            Path::new(arg(1)?)
        };
        let frame = args
            .iter()
            .position(|s| s == "--capture")
            .map(|i| arg(i + 1).map(Path::new))
            .transpose()?;
        rengine_editor::launcher::arcade::run(folder, frame)?;
        return Ok(None);
    }
    if exe.file_stem().is_some_and(|s| s == "Game") && dir.join("release.id").is_file() {
        if args.first().is_some_and(|v| v == "--verify-resume") {
            return Ok(Some(package::resume::cli(dir, &args[1..])?));
        }
        if args.first().is_some_and(|v| v == "--verify-resume-pass") {
            return Ok(Some(package::resume::worker(dir, &args[1..])?));
        }
        if flag("--verify") {
            return Ok(Some(package::verify(dir)?));
        }
        let (id, revision) = project::load(dir)?;
        if fs::read_to_string(dir.join("release.id"))? != id {
            return Err("game.json changed".into());
        }
        package::launch(dir, revision.game, false, None, None)?;
        return Ok(None);
    }
    #[cfg(feature = "render")]
    if args.is_empty() || args[0] == "studio" {
        rengine_editor::launcher::run()?;
        return Ok(None);
    }
    let Some(op) = args.first().map(String::as_str) else {
        println!("{HELP}");
        return Ok(None);
    };
    let result = match op {
        "help" | "-h" | "--help" => {
            println!("{HELP}");
            return Ok(None);
        }
        "verify-resume" => package::resume::cli(Path::new(arg(1)?), &args[2..])?,
        "tools" => json!(mcp::definitions()),
        "format-project" => {
            use std::io::Write;
            if args.len() != 1 {
                return Err("format-project expects a game.json on standard input".into());
            }
            // Formatting cannot mutate a project or bypass the revision guard
            // in the package builder. Validation happens on the saved project.
            let data: project::Revision = serde_json::from_reader(std::io::stdin().lock())?;
            std::io::stdout()
                .lock()
                .write_all(&project::bytes(&data)?)?;
            return Ok(None);
        }
        "ai" | "autopilot" | "live" => rengine_editor::autopilot::cli(op, &args[1..])?,
        "live-frame" => rengine_editor::live_frame::worker(Path::new(arg(1)?))?,
        "autoplay" | "reproduce" | "autoplay-frame" => {
            rengine_editor::autoplay::cli(op, Path::new(arg(1)?), &args[2..])?
        }
        "unity" => rengine_editor::unity::cli(&args[1..])?,
        "benchmark" if flag("--frames") => {
            #[cfg(feature = "render")]
            {
                if let Some(i) = args.iter().position(|s| s == "--project") {
                    if flag("--expanded") {
                        return Err("--expanded applies only to the bundled demo".into());
                    }
                    let count = |key: &str, default: u32| -> Result<u32> {
                        match args.iter().position(|s| s == key) {
                            Some(idx) => Ok(arg(idx + 1)?.parse()?),
                            None => Ok(default),
                        }
                    };
                    rengine_editor::view::profile_project(
                        Path::new(arg(i + 1)?),
                        count("--warmup", 30 * sim::HZ)?,
                        count("--samples", 180 * sim::HZ)?,
                    )?
                } else if flag("--samples") || flag("--warmup") {
                    return Err("--warmup and --samples require --project".into());
                } else {
                    rengine_editor::view::profile_frames(flag("--expanded"))?
                }
            }
            #[cfg(not(feature = "render"))]
            {
                return Err("frame profiling requires the render feature".into());
            }
        }
        "benchmark" if flag("--project") || flag("--samples") || flag("--warmup") => {
            return Err("project profiling requires --frames".into());
        }
        "benchmark" => sim::benchmark(),
        "example" => {
            let root = Path::new(arg(2)?);
            fs::create_dir_all(root)?;
            project::safe_dir(root, "assets")?;
            project::safe_dir(root, "docs")?;
            let game = template::create(arg(1)?, 3)?;
            rengine_editor::validate::complete(root, &game)?;
            json!({"revision":project::init(root,game)?,"project":std::path::absolute(root)?})
        }
        _ if matches!(op, "create" | "revise") || op.to_ascii_lowercase().ends_with(".md") => {
            let named = matches!(op, "create" | "revise");
            let source = Path::new(if named { arg(1)? } else { op });
            let root = if named {
                Path::new(arg(2)?).to_path_buf()
            } else {
                source.with_extension("rengine")
            };
            let mut report = if op == "revise" {
                if flag("--offline") {
                    return Err(
                        "revise uses the selected external AI. use plan_changes for local edits"
                            .into(),
                    );
                }
                let revision = design::revise(&root, source, flag("--visual"), flag("--dry-run"))?;
                if flag("--dry-run") {
                    return Ok(Some(revision));
                }
                revision
            } else {
                design::create(source, &root, flag("--offline"))?
            };
            let pinned = json!({"revision":report["revision"]});
            report["project"] = json!(std::path::absolute(&root)?);
            report["preview"] = api::call(&root, "preview", &pinned)?["result"]["file"].clone();
            if !flag("--no-capture") && cfg!(feature = "render") {
                report["evidence"] = api::call(&root, "verify_game", &pinned)?["result"].clone();
                if report["evidence"]["capture_status"] == "failed" {
                    report["status"] = json!("partial")
                }
            }
            if !flag("--no-package") {
                report["package"] = api::call(&root, "build_game", &pinned)?["result"].clone()
            }
            report
        }
        _ => {
            let root = Path::new(arg(1)?);
            let focus = args
                .iter()
                .position(|s| s == "--focus")
                .map(|i| arg(i + 1).map(str::to_owned))
                .transpose()?;
            match op {
                "worker" => {
                    rengine_editor::jobs::worker(root, arg(2)?)?;
                    return Ok(None);
                }
                "mcp" => {
                    mcp::serve(root)?;
                    return Ok(None);
                }
                "play" | "review" => {
                    let (_, rev) = project::load(root)?;
                    package::launch(root, rev.game, op == "review", None, focus)?;
                    return Ok(None);
                }
                "test" => api::call(root, "run_playtest", &json!({}))?,
                "verify" => api::call(
                    root,
                    "verify_game",
                    &json!({"capture":cfg!(feature="render")&&!flag("--no-capture")}),
                )?,
                "build" => api::call(root, "build_game", &json!({}))?,
                "capture" => {
                    let tick = arg(2)?.parse::<u32>()?;
                    let req = match args.get(3).filter(|s| !s.starts_with("--")) {
                        None => json!({}),
                        Some(id) if flag("--candidate") => json!({"candidate":id}),
                        Some(id) => json!({"revision":id}),
                    };
                    let (id, revision) = project::select(root, &req)?;
                    let dir = project::safe_dir(root, ".rengine/frames")?;
                    let review = flag("--review") || focus.is_some();
                    let suffix = if review {
                        format!(
                            "-review-{}",
                            &rengine_editor::hash(focus.as_deref().unwrap_or("").as_bytes())[..12]
                        )
                    } else {
                        String::new()
                    };
                    let frame = dir.join(format!("{id}-{tick}{suffix}.png"));
                    if frame.is_symlink() {
                        return Err("invalid frame path".into());
                    }
                    package::launch(
                        root,
                        revision.game,
                        review,
                        Some((tick, frame.clone())),
                        focus,
                    )?;
                    json!({"revision":id,"tick":tick,"file":std::path::absolute(frame)?})
                }
                "preview" => {
                    let initial = api::call(root, "preview", &json!({}))?;
                    if flag("--watch") {
                        println!("{initial}");
                        let mut previous = Vec::new();
                        loop {
                            let input = (|| -> Result<_> {
                                project::bytes(&(project::load(root)?.0, project::docs(root)?))
                            })();
                            match input {
                                Ok(next) if previous != next => {
                                    match api::call(root, "preview", &json!({})) {
                                        Ok(update) => {
                                            println!("{update}");
                                            previous = next
                                        }
                                        Err(e) => eprintln!("{e}"),
                                    }
                                }
                                Err(e) => eprintln!("{e}"),
                                _ => {}
                            }
                            std::thread::sleep(std::time::Duration::from_secs(1));
                        }
                    }
                    initial
                }
                "call" => {
                    let json = match args.get(3).map(String::as_str).unwrap_or("{}") {
                        "-" => std::io::read_to_string(std::io::stdin())?,
                        s if s.starts_with('@') => fs::read_to_string(&s[1..])?,
                        s => s.to_owned(),
                    };
                    api::call(
                        root,
                        arg(2)?,
                        &serde_json::from_str(json.trim_start_matches('\u{feff}'))?,
                    )?
                }
                _ => return Err(HELP.into()),
            }
        }
    };
    Ok(Some(result))
}
