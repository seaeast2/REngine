use crate::{Result, api};
use base64::prelude::*;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::Path,
};

pub fn definitions() -> Vec<Value> {
    let mut tools = vec![];
    let specs = [
        (
            "create_project",
            "Bootstrap a NEW project at the server root. Provide Markdown containing one fenced rengine JSON plan. Runs offline and never replaces game.json.",
            "markdown!",
        ),
        (
            "start_job",
            "Queue autoplay, run_playtest, observe_view, verify_game, preview or build_game on disk. Same request_id and arguments return original job.",
            "tool! arguments request_id!",
        ),
        (
            "get_job",
            "Read job output, waiting up to wait_ms (30000 max).",
            "id! wait_ms",
        ),
        ("list_jobs", "List persisted jobs.", "offset limit"),
        (
            "find_route",
            "Search for a walkable route on a flat plane. Choose target ID or to position. Set replay=true for simulated input verification.",
            "target to from size cell max_nodes replay",
        ),
        ("cancel_job", "Request cancellation by job id.", "id!"),
        (
            "retry_job",
            "Retry a failed, cancelled or interrupted job.",
            "id!",
        ),
        (
            "get_project",
            "Get project revision, supported tools, design docs and counts.",
            "",
        ),
        (
            "list_design_docs",
            "List Markdown files under docs/ with content hashes.",
            "",
        ),
        (
            "read_design_doc",
            "Read a project Markdown document, optionally a heading.",
            "path! section",
        ),
        (
            "get_game",
            "Get full serialized game including UI, motion, rules and replay.",
            "",
        ),
        (
            "describe_operations",
            "Show edit operations, defaults, schemas and examples.",
            "",
        ),
        (
            "query_scene",
            "Find actors by id, tag, parent, kind or streaming zone.",
            "search tag kind parent zone offset limit",
        ),
        (
            "inspect_entity",
            "Read actor, hierarchy and rules by stable ID.",
            "id!",
        ),
        (
            "query_space",
            "AABB region, swept straight segment, or ground query in world units.",
            "min max from to size ground ignore",
        ),
        (
            "check_terrain",
            "Check terrain and road continuity for a region, tiles, or full world.",
            "zone tiles max_slope max_step",
        ),
        (
            "unity_packages",
            "Search .unitypackage and ZIP names in the configured RENGINE_UNITY_WAREHOUSE. Only local files are read.",
            "search kind offset limit",
        ),
        (
            "unity_list",
            "List Unity resources. Use supported:true to match the import ordering. Filters and offsets apply before import.",
            "package! search path kind supported offset limit inner texture",
        ),
        (
            "unity_import",
            "Import selected resources into this project and validate the revision. Defaults to 100 supported entries. Use path for a single selection. No scripts run.",
            "package! base_revision! search path kind offset limit inner license texture replace fingerprint pivot",
        ),
        (
            "query_assets",
            "Search imported resources by id, path, tag or kind.",
            "search tag kind offset limit",
        ),
        (
            "scan_assets",
            "Read the assets directory, available metadata and duplicate hashes.",
            "",
        ),
        (
            "inspect_asset",
            "Read resource metadata, usage and whether the content hash is current.",
            "id!",
        ),
        (
            "sample_motion",
            "Evaluate a rig, actor or effect at a tick.",
            "actor rig clip effect tick",
        ),
        (
            "observe_survivor",
            "Return the survival player's perceived targets, actions, memories and vitals at a replay tick. No hidden entities or world coordinates.",
            "replay tick",
        ),
        (
            "observe_view",
            "Get projected AABBs, blockers and HUD at a replay tick. Set capture for actual Bevy PNG.",
            "tick capture",
        ),
        (
            "check_scene",
            "Check all authored data for invalid references and ranges.",
            "",
        ),
        (
            "verify_game",
            "Run victory and regression scenarios. Save real frames and projection metadata at replay ticks.",
            "ticks capture",
        ),
        (
            "plan_changes",
            "Preview an operation batch, diff and hash. No update to the active game.",
            "base_revision! operations!",
        ),
        (
            "validate_candidate",
            "Check a stored candidate and return diagnostics.",
            "candidate!",
        ),
        (
            "autoplay",
            "Discover a route without reading recorded inputs, fuzz controls, replay failures and re-test an optional edit candidate. No automatic commit. Use start_job for longer runs.",
            "runs seed budget capture shots fix revision",
        ),
        (
            "reproduce_failure",
            "Re-run an AutoPlay failure against its pinned game data. Compare the final state and optionally render the frame at tick.",
            "run_id! index! capture tick",
        ),
        (
            "run_playtest",
            "Run the authored replay or a custom replay. Optional tick stops early for observation.",
            "replay tick include_actors",
        ),
        (
            "apply_changes",
            "Revalidate and publish the candidate only on a winning replay.",
            "candidate!",
        ),
        ("history", "Get the history of committed revisions.", ""),
        (
            "revert_changes",
            "Restore a historical hash as a new checked revision.",
            "base_revision! restore!",
        ),
        (
            "preview",
            "Build a local Markdown, map, hierarchy and diagnostic review file.",
            "",
        ),
        (
            "build_game",
            "Package this game with its assets, then execute and compare its winning replay.",
            "",
        ),
    ];
    for (name, desc, keys) in specs {
        let mut properties = json!({});
        let mut required = vec![];
        if !matches!(
            name,
            "history"
                | "autoplay"
                | "reproduce_failure"
                | "unity_packages"
                | "unity_list"
                | "unity_import"
                | "create_project"
                | "apply_changes"
                | "plan_changes"
                | "revert_changes"
                | "list_design_docs"
                | "read_design_doc"
                | "describe_operations"
                | "start_job"
                | "get_job"
                | "list_jobs"
                | "cancel_job"
                | "retry_job"
        ) {
            properties["candidate"] = json!({"type":"string","description":"Optional candidate hash instead of current revision"});
            properties["revision"] = json!({"type":"string","description":"Expected current revision when reading active game"});
        }
        for key in keys.split_whitespace() {
            let field = key.trim_end_matches('!');
            if field != key {
                required.push(field)
            }
            properties[field] = match field {
                "pivot" => {
                    json!({"type":"string","enum":["fit","center","ground","source"],"description":"FBX root placement. fit centers and normalizes the longest dimension to one."})
                }
                "tick" | "limit" | "offset" | "wait_ms" | "seed" | "shots" => {
                    json!({"type":"integer","minimum":0})
                }
                "index" | "runs" | "budget" => json!({"type":"integer","minimum":1}),
                "fix" => json!({"type":"boolean"}),
                "tiles" => json!({"type":"array","items":{"type":"string"}}),
                "replay" if name == "find_route" => json!({"type":"boolean"}),
                "cell" => json!({"type":"number","minimum":0.01,"maximum":1000}),
                "max_nodes" => json!({"type":"integer","minimum":1,"maximum":50000}),
                "ticks" => json!({"type":"array","items":{"type":"integer","minimum":0}}),
                "max_slope" | "max_step" => json!({"type":"number","minimum":0}),
                "include_actors" | "capture" | "supported" | "replace" => json!({"type":"boolean"}),
                "operations" => {
                    json!({"type":"array","items":{"type":"object","properties":{"op":{"type":"string"}},"required":["op"],"additionalProperties":true}})
                }
                "min" | "max" | "size" | "ground" | "from" | "to" => {
                    json!({"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3})
                }
                "replay" | "arguments" => json!({"type":"object","additionalProperties":true}),
                _ => json!({"type":"string"}),
            }
        }
        tools.push(
            json!({"name":name,"description":desc,"inputSchema":{"type":"object",
            "properties":properties,"additionalProperties":false,"required":required}}),
        )
    }
    tools
}

fn invoke(root: &Path, params: &Value) -> Result<Value> {
    let tool = crate::required(params, "name")?;
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    let result = api::call(root, tool, &args)?;
    let mut content = vec![json!({"type":"text","text":result.to_string()})];
    if tool == "observe_view"
        && let Some(frame) = result.pointer("/result/frame/path").and_then(Value::as_str)
    {
        content.push(json!({"type":"image","mimeType":"image/png","data":BASE64_STANDARD.encode(std::fs::read(frame)?)}))
    }
    Ok(json!({"content":content,"isError":false}))
}

pub fn handle(root: &Path, request: Value) -> Option<Value> {
    let id = request["id"].clone();
    let fail = |code: i32, message: &str| {
        Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
    };
    if request["jsonrpc"] != "2.0" || !request["method"].is_string() {
        return fail(-32600, "invalid request");
    }
    request.get("id")?;
    let result = match request["method"].as_str()? {
        "initialize" => {
            let supported = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
            let version = request["params"]["protocolVersion"]
                .as_str()
                .filter(|v| supported.contains(v))
                .unwrap_or("2025-11-25");
            json!({"protocolVersion":version,"serverInfo":{"name":"rengine","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":definitions()}),
        "tools/call" => match invoke(root, &request["params"]) {
            Ok(result) => result,
            Err(e) => json!({"isError":true,"content":[{"type":"text","text":e.to_string()}]}),
        },
        _ => return fail(-32601, "method not found"),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

pub fn serve(root: &Path) -> Result<()> {
    let mut stdout = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let response = match serde_json::from_str(&line?) {
            Ok(request) => handle(root, request),
            Err(_) => Some(
                json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}}),
            ),
        };
        if let Some(message) = response {
            writeln!(stdout, "{message}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}
