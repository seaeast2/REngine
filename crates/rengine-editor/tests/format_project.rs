//! Generated projects must hash the very same byte sequence that packaging uses.
use rengine_editor::{project, template};
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn format(input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rengine"))
        .arg("format-project")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn generated_survival_project_is_canonical_and_idempotent() {
    let revision = project::Revision {
        number: 1,
        previous: String::new(),
        design: "한글 문서".into(),
        game: template::create("survival", 1).unwrap(),
    };
    let compact = serde_json::to_vec(&revision).unwrap();
    let output = format(&compact);
    assert!(output.status.success());
    assert_eq!(output.stdout, project::bytes(&revision).unwrap());
    assert_eq!(format(&output.stdout).stdout, output.stdout);
    let invalid = format(b"{}");
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
}
