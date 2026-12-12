"""Offline Live Play regression. Uses a real GPU and native provider doubles, no accounts."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

ROOT = Path(__file__).resolve().parents[1]
EXE = ".exe" if os.name == "nt" else ""
GREEN = "#00ff00"
SECRET = "private-switch"


def rows(png):
    """Read the renderer's fixed RGB8 format with the Python standard library."""
    assert png.startswith(b"\x89PNG\r\n\x1a\n")
    assert struct.unpack_from(">IIBBBBB", png, 16) == (1280, 720, 8, 2, 0, 0, 0)
    pos, data = 8, bytearray()
    while pos < len(png):
        n, name = struct.unpack_from(">I4s", png, pos)
        if name == b"IDAT":
            data.extend(png[pos + 8:pos + 8 + n])
        pos += 12 + n
    raw, stride = zlib.decompress(data), 1280 * 3
    assert len(raw) == (stride + 1) * 720
    prev = bytes(stride)
    for offset in range(0, len(raw), stride + 1):
        kind = raw[offset]
        row = bytearray(raw[offset + 1:offset + stride + 1])
        assert kind <= 4
        if kind == 2:
            row = bytes((a + b) & 255 for a, b in zip(row, prev))
        elif kind:
            for i, value in enumerate(row):
                left = row[i - 3] if i >= 3 else 0
                up = prev[i]
                pred = left if kind == 1 else (left + up) // 2
                if kind == 4:  # PNG Paeth
                    corner = prev[i - 3] if i >= 3 else 0
                    p = left + up - corner
                    pred = min((left, up, corner), key=lambda v: abs(p - v))
                row[i] = (value + pred) & 255
        yield row
        prev = row


def green_button(png):
    # No game data, ids, prior coordinates or project files enter this decision.
    pixels = [(x, y) for y, row in enumerate(rows(png)) if y % 4 == 0
              for x in range(0, 1280, 4) if row[3*x:3*x+3] == b"\x00\xff\x00"]
    assert len(pixels) > 500, "could not locate green button in rendered frame"
    return [sum(axis) / (len(pixels) * size) for axis, size in zip(zip(*pixels), (1280, 720))]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def provider(args):
    raw = sys.stdin.buffer.read().decode()
    stream = "--input-format" in args
    if stream:
        assert args[0] == "-p" and "--strict-mcp-config" in args
        blocks = json.loads(raw)["message"]["content"]
        raw = blocks[0]["text"]
        images = [base64.b64decode(b["source"]["data"], validate=True) for b in blocks[1:]]
    else:
        images = [Path(args[i+1]).read_bytes() for i, a in enumerate(args) if a == "--image"]
    role = raw.splitlines()[0].removeprefix("REngine role: ")
    data = json.loads(raw.split("\nDATA\n", 1)[1])
    mode = os.environ["RENGINE_MOCK_MODE"]
    assert len(images) == (0 if mode == "state" else {"play": 1, "inspect": 2, "repair": 2, "verify": 4}[role])
    log = dict(role=role, cli="codex" if args[0] == "exec" else "claude", frames=list(map(digest, images)))
    if role == "play":
        assert data["mode"] == mode
        if mode == "vision":
            assert set(data) == {"mode", "recent"} and SECRET not in raw
        else:
            assert "hud" in data["state"] and "actors" in data["state"]
        if images:
            point = green_button(images[0])
        else:
            target = next(w for w in data["state"]["hud"] if w["text"] in ("START", "NEXT"))
            x, y, w, h = target["rect_px"]
            point = [(x + w / 2) / 1280, (y + h / 2) / 720]
        log["point"] = point
        response = dict(observation="Select the target.", issues=[], steps=[dict(ticks=1, click=point)])
    elif role == "inspect":
        if mode == "vision":
            assert set(data) == {"mode", "observations"} and SECRET not in raw
        response = dict(diagnosis="Check target text contrast.", probe=[])
    elif role == "repair":
        assert data["tests"]["live"]["ui"][0]["kind"] == "text_contrast"
        response = dict(choice="layout", reason="Increase target contrast only.", operations=[])
    else:
        assert role == "verify" and data["comparison"]["live"]["resolved_ui"] == 1
        if images:
            assert images[0] != images[2] and images[1] == images[3]
        response = dict(approve=True, reason="Same inputs still win after the contrast fix.")
    with Path(os.environ["RENGINE_MOCK_LOG"]).open("a", encoding="utf8") as f:
        print(json.dumps(log), file=f)
    if stream:
        response = dict(type="result", subtype="success", is_error=False, result=json.dumps(response))
    print(json.dumps(response))


def design(x):
    ui = [dict(id="begin", phase="title", text="START", action="start", rect=[.39, .58, .22, .15],
               color="#000000", background=GREEN),
          dict(id="signal", phase="playing", text="NEXT", action=SECRET, rect=[x, .30, .22, .15],
               color=GREEN, background=GREEN),
          dict(id="wrong", phase="playing", text="STOP", action="decoy", rect=[.39, .64, .22, .15],
               color="#ffffff", background="#b40000")]
    scene = dict(actors=[dict(id="eye", kind="player", color="#00000000")], ui=ui,
                 rules=[dict(on="button", source=key, actions=[dict(op=op)])
                        for key, op in [(SECRET, "win"), ("decoy", "lose")]],
                 replay=dict(steps=[dict(input=dict(start=True)), dict(input=dict(button=SECRET))],
                             phase="won", expect=["start", "button:" + SECRET, "won"]))
    operations = [dict(op="set", path="/" + k, value=v) for k, v in scene.items()]
    return dict(title="Green switch", template="empty", operations=operations)


def smoke(exe, work):
    cli = work / ("live-provider" + EXE)
    env = dict(os.environ, RENGINE_TEST_PYTHON=sys.executable, RENGINE_TEST_SCRIPT=str(Path(__file__).resolve()),
               RENGINE_AI_CONFIG=str(work / "config.json"), RENGINE_CODEX=str(cli), RENGINE_CLAUDE=str(cli))
    rustc = shutil.which("rustc") or Path.home() / ".cargo/bin" / ("rustc" + EXE)
    subprocess.run([rustc, "--edition=2024", ROOT / "scripts/fixtures/live_provider.rs", "-o", cli],
                   cwd=work, env=env, check=True)

    def call(*args):
        cmd = subprocess.run([exe, *args], cwd=ROOT, env=env, capture_output=True, encoding="utf8", timeout=360)
        if cmd.returncode:
            raise RuntimeError(cmd.stderr[-1600:])
        return json.loads(cmd.stdout)

    for mode, x, player in [("state", .39, "codex"), ("hybrid", .13, "codex"), ("vision", .65, "claude")]:
        log = work / (mode + ".jsonl")
        env.update(RENGINE_MOCK_LOG=str(log), RENGINE_MOCK_MODE=mode)
        game, plan = work / mode, work / (mode + ".md")
        fence = "```"
        plan.write_text(f"# Live regression\n{fence}rengine\n{json.dumps(design(x))}\n{fence}\n", encoding="utf8")
        revision = call("create", plan, game, "--offline", "--no-package", "--no-capture")["revision"]
        initial = (game / "game.json").read_bytes()
        save = game / "save.json"
        save.write_bytes(b"preserve this player session")
        status = call("live", game, "--mode", mode, "--test", player, "--repair", "codex",
                      "--verify", "claude", "--apply", "--turns", "4", "--rounds", "1", "--runs", "12")
        assert status["accepted"] and status["applied"] == 1 and status["live_phase"] == "won", status
        assert save.read_bytes() == b"preserve this player session"
        assert (game / ".rengine/history" / (revision + ".json")).read_bytes() == initial
        expected = json.loads(initial)["game"]
        expected["ui"][1]["color"] = "#000000"
        current = json.loads((game / "game.json").read_text("utf8"))
        assert current["previous"] == revision and current["game"] == expected
        calls = list(map(json.loads, log.read_text("utf8").splitlines()))
        assert [c["role"] for c in calls] == ["play", "play", "inspect", "repair", "verify"]
        assert [c["cli"] for c in calls] == [player] * 3 + ["codex", "claude"]
        assert abs(calls[1]["point"][0] - x - .11) < .01
        replay = json.loads(Path(status["live_replay"]).read_text("utf8"))
        assert [s["input"]["button"] for s in replay["steps"]] == ["start", SECRET]
        report = Path(status["report"])
        events = [e["data"] for e in json.loads(report.read_text("utf8"))["events"]]
        inputs = [e for e in events if "executed" in e]
        assert [e["executed"][0] for e in inputs] == replay["steps"]
        live = next(e["comparison"]["live"] for e in events if "comparison" in e)
        assert live["changed_clicks"] == [] and live["ui_after"] == [] and live["safe"]
        assert live["before"]["phase"] == live["after"]["phase"] == "won"
        pairs = live["aligned_frames"]
        assert [(p["before"]["tick"], p["after"]["tick"]) for p in pairs] == [(1, 1), (2, 2)]
        if mode == "state":
            assert not (report.parent / "frames").exists() and all(not c["frames"] for c in calls)
        else:
            order = [p[k]["frame"] for k in ("before", "after") for p in pairs]
            images = [(report.parent / name).read_bytes() for name in order]
            assert list(map(digest, images)) == calls[-1]["frames"]
            assert calls[2]["frames"] == calls[3]["frames"] == calls[-1]["frames"][:2]
            assert calls[1]["frames"] == [digest(images[0])]
            assert calls[0]["frames"] == [digest((report.parent / inputs[0]["frame"]).read_bytes())]
        print(f"{mode}: won, contrast repaired, replay verified, save unchanged  {report}", flush=True)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--provider"]:
        try:
            provider(sys.argv[2:])
        except Exception:
            import traceback
            Path(os.environ["RENGINE_MOCK_LOG"] + ".error").write_text(traceback.format_exc(), "utf8")
            raise
    else:
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument("--exe", type=Path, default=ROOT / "target/release" / ("rengine" + EXE))
        base = ROOT / "target/live-smoke"
        base.mkdir(exist_ok=True, parents=True)
        smoke(parser.parse_args().exe.resolve(strict=True), Path(tempfile.mkdtemp(dir=base)))
