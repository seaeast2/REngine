//! Explicit provider selection. Neither project data nor model output may override it.
use super::*;

pub fn cli(command: &str, args: &[String]) -> Result<Value> {
    if command == "ai" {
        let mut settings = Settings::load()?;
        if !args.is_empty() {
            configure(&mut settings, args, false)?;
            settings.save()?;
        }
        return Ok(json!({"settings":settings,"available":{
            "codex":Provider::Codex.available(),"claude":Provider::Claude.available()
        }}));
    }
    let (folder, rest) = args
        .split_first()
        .ok_or("autopilot requires a project folder")?;
    if folder.starts_with("--") {
        return Err("expected a project folder before options".into());
    }
    let root = Path::new(folder);
    match rest {
        [option] if option == "--status" => return status(root),
        [option, id] if option == "--cancel" => {
            cancel(root, id)?;
            return Ok(json!({"run_id":id,"cancel_requested":true}));
        }
        _ => {}
    }
    let mut settings = Settings::load()?;
    let design = configure(&mut settings, rest, true)?;
    if command == "live" {
        if rest.iter().any(|a| a == "--batch") {
            return Err("use autopilot --batch for non-interactive tests".into());
        }
        settings.live = true;
    }
    run(root, design, settings)
}

fn configure<'a>(
    settings: &mut Settings,
    args: &'a [String],
    allow_design: bool,
) -> Result<Option<&'a Path>> {
    let mut design = None;
    let mut policy = None;
    let mut live = None;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut next = || it.next().ok_or_else(|| format!("missing value for {flag}"));
        let provider = |name: &str| -> Result<Provider> {
            match name {
                "codex" => Ok(Provider::Codex),
                "claude" => Ok(Provider::Claude),
                _ => Err("expected codex or claude".into()),
            }
        };
        match flag.as_str() {
            "--design" if allow_design && design.is_none() => design = Some(Path::new(next()?)),
            "--create" => settings.create = provider(next()?)?,
            "--test" => settings.test = provider(next()?)?,
            "--repair" => settings.repair = provider(next()?)?,
            "--verify" => settings.verify = provider(next()?)?,
            "--live" | "--batch" if live.is_none() => live = Some(flag == "--live"),
            "--turns" => settings.turns = next()?.parse()?,
            "--mode" => {
                settings.mode = match next()?.as_str() {
                    "hybrid" => Mode::Hybrid,
                    "vision" => Mode::Vision,
                    "state" => Mode::State,
                    _ => return Err("expected hybrid, state or vision".into()),
                }
            }
            "--runs" => settings.runs = next()?.parse()?,
            "--rounds" => settings.rounds = next()?.parse()?,
            "--target" => settings.target = next()?.parse()?,
            "--apply" | "--review" if policy.is_none() => policy = Some(flag == "--apply"),
            _ => return Err(format!("unknown or conflicting option {flag}").into()),
        }
    }
    if let Some(apply) = policy {
        settings.apply = apply;
    }
    if let Some(enabled) = live {
        settings.live = enabled;
    }
    settings.validate()?;
    Ok(design)
}

#[cfg(test)]
#[test]
fn arguments_do_not_override_executables() {
    let mut settings = Settings::default();
    let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    for s in [
        "--create fake.exe",
        "--verify",
        "--apply --review",
        "--rounds 0",
        "--runs 1",
        "--target 120",
        "--design input.md",
    ] {
        assert!(configure(&mut Settings::default(), &args(s), false).is_err());
    }
    configure(
        &mut settings,
        &args("--create claude --test codex --repair claude --verify codex --apply"),
        true,
    )
    .unwrap();
    assert_eq!(settings.create, Provider::Claude);
    assert_eq!(settings.test, Provider::Codex);
    assert_eq!(settings.repair, Provider::Claude);
    assert_eq!(settings.verify, Provider::Codex);
    assert!(settings.apply);
}
