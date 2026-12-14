//! The CLI, stdio MCP server and automated workflow share the same project operations.
use crate::{
    Result, assets, edit, model::Game, motion, package, preview, project, required, sim, space,
    validate,
};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn page<T: serde::Serialize>(list: &[T], args: &Value) -> Value {
    let start = args["offset"].as_u64().unwrap_or(0).min(list.len() as u64) as usize;
    let end =
        (start + args["limit"].as_u64().unwrap_or(100).clamp(1, 500) as usize).min(list.len());
    json!({"total":list.len(),"items":&list[start..end],"next_offset":(end<list.len()).then_some(end)})
}

fn matches(text: &str, needle: &str) -> bool {
    text.to_lowercase().contains(&needle.to_lowercase())
}

fn query(game: &Game, args: &Value) -> Value {
    let term = args["search"].as_str().unwrap_or("");
    let mut list = vec![];
    for a in &game.actors {
        if args.get("kind").is_some_and(|k| k != &a.kind)
            || args.get("zone").is_some_and(|z| z != &a.zone)
            || args.get("parent").is_some_and(|p| p != &a.parent)
            || args
                .get("tag")
                .is_some_and(|t| !a.tags.iter().any(|s| t == s))
        {
            continue;
        }
        if !matches(&a.id, term)
            && !matches(&a.kind, term)
            && !a.tags.iter().any(|s| matches(s, term))
        {
            continue;
        }
        list.push(json!({"id":a.id,"kind":a.kind,"parent":a.parent,"pos":a.pos,"size":a.size,"zone":a.zone,"tags":a.tags,"prefab":a.prefab}))
    }
    page(&list, args)
}

pub fn describe() -> Value {
    json!({
        "format":1,"collections":edit::COLLECTIONS,"units":"centers + full size, XY (2D), XZ (3D), Y up, degrees, 60Hz",
        "operations":[
            {"op":"add","collection":"actors","value":{"id":"wall","kind":"solid","pos":[2,2,0]}},
            {"op":"set","collection":"actors","id":"wall","path":"/pos","value":[2,3,0]},
            {"op":"append","path":"/rules","value":{"on":"start","actions":[{"op":"message","text":"Hello"}]}},
            {"op":"translate","ids":["wall"],"by":[1,0,0],"snap":0.5},
            {"op":"instantiate","prefab":"relay","id":"goal4","pos":[3,2,0]},
            {"op":"sync_prefab","prefab":"relay","fields":["color","size"]},
            {"op":"paint_grid","prefab":"tile","id":"floor","pos":[0,0,0],"count":[5,2],"cell":[1,1],"plane":"xy"},
            {"op":"scatter_path","prefab":"tile","id":"lane","points":[[0,0,0],[0,0,-10]],"spacing":2},
            {"op":"terrain_grid","id":"west","zone":"harbor","pos":[0,0,0],"count":[4,3],"cell":2},
            {"op":"terrain_brush","grid":"west","pos":[2,0,2],"radius":2.5,"mode":"raise","amount":0.25},
            {"op":"road_spline","id":"main","points":[[0,0,0],[2,0,2],[6,0,2]],"width":1},
            {"op":"import_asset","value":{"id":"pilot","path":"assets/pilot.glb","license":"project","tags":["model"]}},
            {"op":"extract_rig","asset":"pilot","id":"robot","skin":0},
            {"op":"remove","collection":"actors","id":"wall"}
        ],
        "actor_defaults":crate::model::Actor::default(),"ui_defaults":crate::model::Widget::default(),
        "controls":sim::Controls::default(),"rule_defaults":sim::Rule::default(),"rig_example":motion::example_rig(),
        "effect_example":motion::example_effect(),"contract":include_str!("planner.txt")
            .lines().skip_while(|line|!line.starts_with("Templates ")).collect::<Vec<_>>().join("\n")
    })
}

pub fn call(root: &Path, tool: &str, args: &Value) -> Result<Value> {
    if !args.is_object() {
        return Err("arguments must be an object".into());
    }
    match tool {
        "autoplay" | "reproduce_failure" => {
            let result = crate::autoplay::call(root, tool, args)?;
            return Ok(json!({"revision": result["revision"], "result":result}));
        }
        "unity_packages" | "unity_list" | "unity_import" => {
            return crate::unity::call(root, tool, args);
        }
        "start_job" | "get_job" | "list_jobs" | "cancel_job" | "retry_job" => {
            return crate::jobs::call(root, tool, args);
        }
        "create_project" => {
            return crate::design::create_text(required(args, "markdown")?, root, true);
        }
        "describe_operations" => return Ok(describe()),
        "list_design_docs" => return project::docs(root),
        "read_design_doc" => {
            let path = required(args, "path")?;
            if !path.to_ascii_lowercase().ends_with(".md") {
                return Err("expected Markdown path".into());
            }
            let doc = fs::read_to_string(assets::local_file(root, path, "docs")?)?;
            let section = if let Some(name) = args["section"].as_str() {
                let mut lines = doc.lines().skip_while(|line| {
                    !line.starts_with('#') || line.trim_start_matches('#').trim() != name
                });
                let first = lines.next().ok_or("unknown heading")?;
                let level = first.len() - first.trim_start_matches('#').len();
                std::iter::once(first)
                    .chain(lines.take_while(|line| {
                        let next = line.len() - line.trim_start_matches('#').len();
                        next == 0 || next > level
                    }))
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                doc.clone()
            };
            return Ok(json!({"hash":crate::hash(doc.as_bytes()),"path":path,"markdown":section}));
        }
        "plan_changes" => return project::plan(root, args),
        "apply_changes" => return project::commit(root, args),
        "revert_changes" => {
            let target = required(args, "restore")?;
            let planned = project::plan(
                root,
                &json!({"restore":target,"base_revision":required(args,"base_revision")?}),
            )?;
            return project::commit(root, &planned);
        }
        "history" => return project::history(root),
        _ => {}
    }
    let (id, revision) = project::select(root, args)?;
    let game = &revision.game;
    let result = match tool {
        "get_project" => json!({"title":game.title,"mode":game.mode,"number":revision.number,
            "actors":game.actors.len(),"assets":game.assets.len(),"rules":game.rules.len(),
            "zones":game.actors.iter().filter(|a|!a.zone.is_empty()).map(|a|&a.zone).collect::<std::collections::BTreeSet<_>>(),
            "docs":project::docs(root)?,"design_at_commit":revision.design,"render":cfg!(feature="render"),
            "tools":crate::mcp::definitions().iter().map(|d|&d["name"]).collect::<Vec<_>>()}),
        "get_game" => json!(game),
        "query_scene" => query(game, args),
        "inspect_entity" => {
            let actor = game.actor(required(args, "id")?).ok_or("unknown actor")?;
            json!({"actor":actor,"rules":game.rules.iter().filter(|r|r.source==actor.id).collect::<Vec<_>>(),
                "children":game.actors.iter().filter(|a|a.parent==actor.id).map(|a|&a.id).collect::<Vec<_>>()})
        }
        "query_assets" => {
            let search = args["search"].as_str().unwrap_or("");
            let list = game
                .assets
                .iter()
                .filter(|a| {
                    args.get("kind").is_none_or(|k| k == &a.kind)
                        && args
                            .get("tag")
                            .is_none_or(|t| a.tags.iter().any(|tag| t == tag))
                        && (matches(&a.id, search)
                            || matches(&a.path, search)
                            || a.tags.iter().any(|tag| matches(tag, search)))
                })
                .map(|a| {
                    json!({"id":a.id,"kind":a.kind,"path":a.path,"tags":a.tags,"license":a.license,
                "ready":assets::verify(root,a).is_ok()})
                })
                .collect::<Vec<_>>();
            page(&list, args)
        }
        "scan_assets" => assets::catalog(root, game)?,
        "inspect_asset" => {
            let asset = game
                .assets
                .iter()
                .find(|a| args["id"] == a.id)
                .ok_or("unknown asset")?;
            json!({"asset":asset,"references":assets::usage(game,&asset.id),"ready":assets::verify(root,asset).is_ok()})
        }
        "sample_motion" => motion::sample(game, args)?,
        "query_space" => space::query(game, args)?,
        "observe_survivor" => {
            let mut test = game.clone();
            if test.mechanic != "survival" {
                return Err("observe_survivor requires survival".into());
            }
            if let Some(value) = args.get("replay") {
                test.replay = serde_json::from_value(value.clone())?;
            }
            validate::ensure(root, &test)?;
            let shot = sim::replay_at(&test, tick(args)?)?;
            // No authored actor lookup here. Only the simulated observer is allowed.
            sim::survival::observation(&shot)
        }
        "find_route" => crate::navigation::find_route(game, args)?,
        "verify_game" => crate::evidence::verify(root, &id, game, args)?,
        "check_terrain" => crate::terrain::check(game, args)?,
        "validate_candidate" | "check_scene" => {
            let errors = validate::check(root, game);
            json!({"valid":errors.is_empty(),"diagnostics":errors})
        }
        "run_playtest" => {
            let mut game = game.clone();
            if let Some(value) = args.get("replay") {
                game.replay = serde_json::from_value(value.clone())?;
            }
            validate::ensure(root, &game)?;
            let mut end = if args.get("tick").is_some() {
                sim::replay_at(&game, tick(args)?)?
            } else {
                sim::replay(&game)?
            };
            if args["include_actors"] != true {
                end.actors.clear()
            }
            let mut out = json!(end);
            if args["include_actors"] != true {
                out.as_object_mut().unwrap().remove("actors");
            }
            out
        }
        "observe_view" => {
            let tick = tick(args)?;
            validate::ensure(root, game)?;
            let snapshot = sim::replay_at(game, tick)?;
            let mut view = space::observe(game, &snapshot);
            if args["capture"] == true {
                let mut frame = package::capture(root, &id, tick, args.get("candidate").is_some())?;
                crate::evidence::inspect_pixels(&mut frame, &view)?;
                view["frame"] = frame;
            }
            view
        }
        "preview" => {
            project::safe_dir(root, ".rengine")?;
            let path = preview::write(root, game, &validate::check(root, game))?;
            json!({"file":std::path::absolute(path)?})
        }
        "build_game" => package::build(root, &id, &revision)?,
        _ => return Err(format!("unknown tool {tool}").into()),
    };
    Ok(json!({"revision":id,"result":result}))
}
fn tick(args: &Value) -> Result<u32> {
    Ok(serde_json::from_value(
        args.get("tick").cloned().unwrap_or(json!(0)),
    )?)
}
