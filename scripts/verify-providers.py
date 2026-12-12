"""Run native, deterministic provider doubles. No model service or user settings are touched."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
EXE = ".exe" if os.name == "nt" else ""


def smoke(exe, work):
    env = dict(os.environ)
    log = work / "calls.log"
    cli = work / ("fake-provider" + EXE)
    env.update(RENGINE_AI_CONFIG=str(work / "ai.json"), RENGINE_CODEX=str(cli),
               RENGINE_CLAUDE=str(cli), RENGINE_MOCK_LOG=str(log), RENGINE_MOCK_MODE="retry")
    rustc = shutil.which("rustc") or Path.home() / ".cargo/bin" / ("rustc" + EXE)
    subprocess.run([rustc, "--edition=2024", ROOT / "scripts/fixtures/provider.rs", "-o", cli], check=True)

    def call(*args):
        p = subprocess.run([exe, *args], env=env, cwd=ROOT, encoding="utf8", capture_output=True, timeout=180)
        if p.returncode:
            raise RuntimeError(p.stderr[-1000:])
        return json.loads(p.stdout)

    plan = work / "plan.md"
    plan.write_text("# Mock project for provider verification\nCollect one light and reach the gate.", "utf8")
    game = work / "game"
    call("ai", "--create", "codex", "--test", "claude", "--repair", "codex", "--verify", "claude",
         "--rounds", "2", "--target", "100", "--runs", "36", "--apply")
    config = call("ai")
    assert all(config["available"].values())
    main = call("autopilot", game, "--design", plan)
    print("mixed providers:", main["reason"], main["report"], flush=True)
    assert main["applied"] == 1 and main["round"] == 2 and main["accepted"]
    assert call("autopilot", game, "--status") == main
    assert log.read_text().splitlines() == ["codex create"] + ["claude test", "codex repair", "claude verify"] * 2
    assert json.loads((game / "game.json").read_text("utf8"))["number"] == 2
    record = json.loads(Path(main["report"]).read_text("utf8"))
    pairs = [e["data"]["comparison"] for e in record["events"] if "comparison" in e["data"]]
    assert len(pairs) == 2 and all(p["accepted"] and p["probe"]["input_hash"] for p in pairs)
    assert all(p["regressions"] == 0 and p["new_issues"] == 0 for p in pairs)
    assert Path(main["summary_html"]).is_file()
    print("same inputs:", pairs[1]["before"]["rate"], "->", pairs[1]["after"]["rate"], flush=True)
    env["RENGINE_MOCK_MODE"] = "local"
    other = work / "review"
    result = call("autopilot", other, "--design", plan, "--review", "--create", "claude",
                  "--test", "codex", "--repair", "claude", "--verify", "codex")
    print("reversed providers:", result["reason"], result["report"], flush=True)
    assert result["accepted"] and result["applied"] == 0 and result["candidate"] != result["revision"]
    assert log.read_text().splitlines()[-4:] == ["claude create", "codex test", "claude repair", "codex verify"]
    assert config == call("ai")
    call("ai", "--repair", "claude")
    before = (other / "game.json").read_bytes()
    assert call("revise", plan, other, "--dry-run")["provider"] == "claude"
    assert (other / "game.json").read_bytes() == before
    env["RENGINE_MOCK_MODE"] = "wait"
    child = subprocess.Popen([exe, "autopilot", other, "--runs", "12"], cwd=ROOT, env=env,
                             encoding="utf8", stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        end = time.monotonic() + 90
        while time.monotonic() < end and child.poll() is None:
            if log.read_text().splitlines()[-1] == "claude test":
                active = call("autopilot", other, "--status")
                call("autopilot", other, "--cancel", active["run_id"])
                break
            time.sleep(0.1)
        stdout, err = child.communicate(timeout=15)
        assert child.returncode == 0 and json.loads(stdout)["status"] == "stopped", err
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()
    assert before == (other / "game.json").read_bytes()
    print("OK: settings, creation, veto, retry, apply, review, revise, cancellation", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=ROOT / "target/release" / ("rengine" + EXE))
    options = parser.parse_args()
    base = ROOT / "target/provider-smoke"
    base.mkdir(exist_ok=True, parents=True)
    smoke(options.exe.resolve(strict=True), Path(tempfile.mkdtemp(dir=base)))
