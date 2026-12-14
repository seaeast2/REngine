"""Prepare isolated 1080p REngine survival workloads. Python 3.10+, no packages.

From the workspace root:
    python -B Projects/ZombieSurvivor/scripts/stress.py
    python -B Projects/ZombieSurvivor/scripts/stress.py --check
    cargo build -p rengine-editor --release
    python -B Projects/ZombieSurvivor/scripts/stress.py --run

Only --run starts the GPU benchmark. It executes three pairs with the release
editor. Each pass has 1,800 warm-up and 10,800 measured fixed ticks (30 and
180 seconds at 60 Hz). A slower machine takes longer in wall time. For just
a few GPU frames, after preparation run:
    target/release/rengine benchmark --frames --project target/zombie-survivor-stress/stress --warmup 1 --samples 3

Both copies use the same authored opening and a moving, rotating observer on
the bridge. Ground agents remain active. This isolates crowd and perception
cost from differing grapples, deaths or detours. It does not cover every room.
"""
import argparse
import copy
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import random
import subprocess
import time

SOURCE = Path(__file__).resolve().parents[1]
WORKSPACE = SOURCE.parents[1]
OUT = WORKSPACE/"target"/"zombie-survivor-stress"
WARMUP, SAMPLES = 1800, 10800
MODES = ("baseline", "stress")
AXIS = round(math.sqrt(.5), 8)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def save(path, data):
    require(path.resolve().is_relative_to(OUT.resolve()), str(path))
    path.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(data, dict):
        data = json.dumps(data, ensure_ascii=False, indent=2).encode("utf-8")
    path.write_bytes(data)


def route():
    steps = []
    def step(n, **controls):
        require(n > 0, "invalid replay segment")
        steps.append({"ticks":n, "input":controls})

    step(1, start=True)
    step(100, x=AXIS, y=AXIS, aim_yaw=90)
    step(75, x=-AXIS, y=AXIS, aim_yaw=0)
    step(25, x=AXIS, y=AXIS, aim_yaw=90)
    step(1, interact=True)  # (-25, 18), facing the laundry's east door.
    step(31)
    step(103, x=AXIS, y=AXIS, aim_yaw=90)
    step(250, x=-AXIS, y=AXIS, aim_yaw=0)
    step(20, aim_yaw=90)
    step(1, interact=True)  # (-20.88, 8), facing the west ladder.
    step(241)
    step(182, x=AXIS, y=AXIS, aim_yaw=90)  # -19.28 -> -12
    step(WARMUP - sum(s["ticks"] for s in steps) - 600, turn=1.5)
    # First pass warms the moving bridge view. The next 18 are measured.
    for n in range(19):
        axis = AXIS if n % 2 == 0 else -AXIS
        step(600, x=axis, y=axis, turn=1.5)
    return {"steps":steps, "phase":"playing",
            "expect":["start","interact:laundry_door","interact:ladder_west"]}


def infected(a):
    return a["kind"] == "npc" and a["tags"][0] in ("L01","L02","L03")


def interactive(a):
    return "interactive" in a["tags"] or "item" in a["tags"]


def clear(x, z, actors):
    # Keep the original west approach clear and preserve the tidal channel.
    if abs(x)<2.1 or (-43<x<-8 and -4<z<34):
        return False
    for a in actors:
        if a["kind"] not in ("player","npc","solid") and not interactive(a) and "roof" not in a["tags"]:
            continue
        cx,_,cz = a["pos"]
        w,_,d = a["size"]
        if abs(cx-x)<w*.5+.55 and abs(cz-z)<d*.5+.55:
            return False
    return True


def expand(actors):
    """Place evenly spaced, non-overlapping, functional actors near the bridge,
    with additional population toward the edge of the player's viewing radius."""
    rng = random.Random(120612)
    candidates = [(x,z) for x in range(-43,44,2) for z in range(-42,43,2)]
    rng.shuffle(candidates)
    candidates.sort(key=lambda p: max(abs(p[0]) - 16, 0)**2 + (p[1]-8)**2 + rng.random()*340)
    npcs = 80 - sum(map(infected,actors))
    props = 500 - sum(map(interactive,actors))
    require(npcs > 0 and props > 0, "unexpected baseline population")
    placed = 0
    for x,z in candidates:
        if not clear(x,z,actors):
            continue
        if placed < npcs:
            actor = dict(kind="npc", size=[.65,1.8,.65], color=["#607959","#A94B36","#526273"][placed%3],
                         tags=[("L01","L02","L03")[placed%3],"dynamic"], yaw=rng.randrange(360))
        else:
            # Real pickup, seating, container and navigation targets. Each is a
            # different instance. No editor-only marker inflates the count.
            code, color = [("K01","#F4C15B"), ("F06","#C5BB98"),
                           ("K12","#DFEBDB"), ("F09","#AE7454")][placed%4]
            mobile = code.startswith("K")
            actor = dict(kind="prop" if mobile else "solid",
                         size=[.34,.22,.25] if mobile else [.75,.56,.65],
                         tags=[code,"interactive"]+(["item","dynamic"] if mobile else []),
                         color=color)
        actor.update(id=f"stress_{placed:04}", pos=[x,actor["size"][1]/2,z], shape="box")
        actors.append(actor)
        placed += 1
        if placed == npcs+props:
            return
    raise ValueError("Not enough clear ground for the requested workload")


def resources(project):
    for entry in project["game"]["assets"]:
        path = Path(entry["path"])
        require(not path.is_absolute() and path.parts[0]=="assets" and ".." not in path.parts, str(path))
        require((SOURCE/path).resolve().is_relative_to(SOURCE/"assets"), str(path))
        yield path
    for path in (SOURCE/"docs").rglob("*.md"):
        yield path.relative_to(SOURCE)


def prepare(source):
    for mode in MODES:
        project = copy.deepcopy(source)
        game = project["game"]
        project.update(number=1, previous="")
        game["replay"] = route()
        game.pop("scenarios",None)
        if mode=="stress":
            expand(game["actors"])
        dest = OUT/mode
        for file in resources(project):
            save(dest/file,(SOURCE/file).read_bytes())
        save(dest/"game.json",project)


def check(source):
    """Re-open persisted fixtures, independently inspect counts and geometry,
    and reject any changes to the first-day actors, settings, input or assets."""
    base = source["game"]
    require(base["mechanic"]=="survival" and base["speed"]==2.4,"need first-day movement")
    require(sum(map(infected,base["actors"]))==12,"baseline must start with twelve infected")
    require(base.get("survival",{}).get("camera_yaw",45)==45,"expected 45 degree camera")
    for mode in MODES:
        root = OUT/mode
        project = read(root/"game.json")
        game = project["game"]
        actors = game["actors"]
        defaults = len(base["actors"])
        require(actors[:defaults] == base["actors"], "original layout changed")
        require(len(set(a["id"] for a in actors)) == len(actors), "duplicate actor")
        require(project["design"] == source["design"],"stale design")
        require(game["replay"]==route(),"different controls")
        require(sum(s["ticks"] for s in game["replay"]["steps"])==WARMUP+SAMPLES,"bad length")
        for key, value in base.items():
            if key not in ("replay","scenarios","actors"):
                require(game[key] == value, f"unexpected change in {key}")
        for file in resources(project):
            require((root/file).read_bytes() == (SOURCE/file).read_bytes(), str(file))
        counts = sum(map(infected,actors)), sum(map(interactive,actors))
        expected = (12,sum(map(interactive,base["actors"]))) if mode=="baseline" else (80,500)
        require(counts==expected,f"unexpected population {counts}")
        require(sum("interactive" in a["tags"] for a in actors)==counts[1],"interaction tag mismatch")
        for i in range(defaults,len(actors)):
            actor = actors[i]
            x,y,z = actor["pos"]
            require(clear(x,z,actors[:i]) and y==actor["size"][1]/2, actor["id"])
        print(f"{mode}: {counts[0]} infected, {counts[1]} interactables, {len(actors)} actors")


def ram_bytes():
    if os.name == "nt":
        import ctypes
        # MEMORYSTATUSEX contains two DWORDs followed by seven DWORD64s.
        fields = (ctypes.c_uint64 * 8)()
        fields[0] = ctypes.sizeof(fields)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(fields)):
            return fields[1]
    elif hasattr(os, "sysconf"):
        return os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES")
    return None


def benchmark():
    exe = WORKSPACE/"target"/"release"/("rengine.exe" if os.name=="nt" else "rengine")
    report = {"editor_sha256":hashlib.sha256(exe.read_bytes()).hexdigest(),
              "cpu":platform.processor(), "system":platform.platform(), "ram_bytes":ram_bytes(),
              "started_utc":time.strftime("%Y-%m-%dT%H:%M:%SZ",time.gmtime()),"runs":[]}
    for n in range(3):
        for mode in MODES:
            print(f"Measuring {mode} {n+1}/3",flush=True)
            command = [exe,"benchmark","--frames","--project",OUT/mode,
                       "--warmup",str(WARMUP),"--samples",str(SAMPLES)]
            data = json.loads(subprocess.check_output(command,timeout=1800))
            # Keep the three measurements independent. A second process may
            # replace an editor build between samples, invalidating the pair.
            require(hashlib.sha256(exe.read_bytes()).hexdigest() == report["editor_sha256"],
                    "editor changed while benchmarking")
            require(data["size"]==[1920,1080] and data["profile"]=="release","wrong GPU mode")
            require(data["phase"]=="playing" and data["tick"]==WARMUP+SAMPLES,"interrupted run")
            require(data["frames"]==SAMPLES and data["warmup_frames"]==WARMUP,"bad window")
            require(data["infected"]==(80 if mode=="stress" else 12),"unexpected project")
            if mode=="stress":
                require(data["interactive"]==500,"unexpected interactable count")
            for key in ("fps","p95_frame_us","p95_perception_us"):
                require(math.isfinite(data[key]) and data[key]>0, f"missing {key}")
            report["runs"].append({"mode":mode,"pass":n+1,"result":data})
            save(OUT/"report.json",report)
    rows = report["runs"]
    report["comparable"] = all(len({json.dumps(r["result"][k],sort_keys=True) for r in rows})==1
                               for k in ("path_hash","controls_hash","adapter","size")) and all(
        len({r["result"]["revision"] for r in rows if r["mode"] == mode}) == 1 for mode in MODES)
    report["summary"] = {}
    for mode in MODES:
        summary = {}
        for key in ("fps","p95_frame_us","p95_perception_us","p95_simulation_snapshot_us",
                    "p95_bevy_update_us","p95_draw_sync_us","p95_gpu_wait_us"):
            values = sorted(r["result"][key] for r in rows if r["mode"] == mode and key in r["result"])
            if len(values) == 3:
                summary[key] = {"min": values[0], "median": values[1], "max": values[2]}
        report["summary"][mode] = summary
    report["baseline_targets_met"] = report["comparable"] and all(
        r["result"]["fps"]>=60 and r["result"]["p95_frame_us"]<=16700
        and r["result"]["p95_perception_us"]<=2000 for r in rows if r["mode"]=="baseline"
    )
    save(OUT/"report.json",report)
    print(OUT/"report.json")
    require(report["comparable"],"input, movement, adapter, resolution or revision differed between runs")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check",action="store_true",help="verify existing projects only")
    mode.add_argument("--run",action="store_true",help="verify and measure three pairs")
    args = parser.parse_args()
    require(OUT.resolve() == OUT,"output must be a local directory under target")
    source = read(SOURCE/"game.json")
    if not args.check and not args.run:
        prepare(source)
    check(source)
    if args.run:
        benchmark()


if __name__ == "__main__":
    main()
