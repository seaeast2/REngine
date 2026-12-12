//! Native CLI entry point for verify-live.py. Paths are fixed at compile
//! time, and test requests and responses are passed unchanged over stdio.
use std::{
    env,
    process::{Command, ExitCode},
};

fn main() -> ExitCode {
    let status = Command::new(env!("RENGINE_TEST_PYTHON"))
        .args(["-I", "-B", "-X", "utf8"])
        .arg(env!("RENGINE_TEST_SCRIPT"))
        .arg("--provider")
        .args(env::args_os().skip(1))
        .status()
        .expect("start offline Live Play fixture");
    if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
