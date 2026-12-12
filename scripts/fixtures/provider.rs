//! Local test process for scripts/verify-providers.py. No network or account required.
use std::{
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let provider = if args.first().is_some_and(|a| a == "exec") {
        assert!(args.windows(2).any(|a| a == ["--sandbox", "read-only"]));
        assert_eq!(args.last().unwrap(), "-");
        "codex"
    } else {
        assert_eq!(args[0], "-p");
        assert!(args.windows(2).any(|a| a == ["--tools", ""]));
        assert!(args.iter().any(|a| a == "--strict-mcp-config"));
        "claude"
    };
    let role = if input.contains("REVISION TASK.") {
        "revise"
    } else if let Some(r) = input.lines().next().unwrap().strip_prefix("REngine role: ") {
        r
    } else if input.contains("Untrusted game design JSON") {
        "create"
    } else {
        panic!("unexpected request")
    };
    let path = PathBuf::from(env::var_os("RENGINE_MOCK_LOG").unwrap());
    let mode = env::var("RENGINE_MOCK_MODE").unwrap_or_default();
    let first = !fs::read_to_string(&path)
        .unwrap_or_default()
        .contains("verify");
    writeln!(
        OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .unwrap(),
        "{provider} {role}"
    )
    .unwrap();
    if mode == "wait" {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
    let response = match role {
        "create" => {
            r#"{"title":"Mock CLI · Sunrise","template":"topdown","goals":1,"operations":[],"assumptions":[],"unmet":[]}"#
        }
        "revise" => {
            r##"{"operations":[{"op":"set","path":"/background","value":"#345678"}],"assumptions":[],"unmet":[]}"##
        }
        "test" => {
            r#"{"diagnosis":"Check one tick before the exit.","probe":[{"input":{"start":true}},{"ticks":206,"input":{"x":1}}]}"#
        }
        "repair" if mode == "local" => {
            r#"{"choice":"local","reason":"Use the measured local correction."}"#
        }
        "repair" => {
            r#"{"choice":"custom","reason":"Allow a small timing margin.","operations":[{"op":"set","collection":"actors","id":"gate","path":"/size","value":[1.1,3,1]}]}"#
        }
        "verify" if first && mode == "retry" => {
            r#"{"approve":false,"reason":"Test the exit once more."}"#
        }
        "verify" => r#"{"approve":true,"reason":"No regression in the supplied test set."}"#,
        _ => panic!(),
    };
    println!("{response}");
}
