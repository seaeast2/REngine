"""Build playable Warehouse examples through the same offline planner as the editor."""
import argparse
from collections import defaultdict
import hashlib
import importlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
import zipfile

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "target" / "demo-cache"
GAMES = ("fps", "rogue", "strategy", "souls", "platform", "racing", "puzzle")
CLEAR = "#00000000"


def write(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")


class Demo:
    def __init__(self, name, args):
        self.name = name
        self.warehouse = args.warehouse.resolve()
        self.engine = args.engine.resolve()
        self.assets = {}
        self.shot = 1

    def setup(self, title, genre, description, controls, mode="topdown", accent="#fcda98", **settings):
        self.game = dict(title=title, mode=mode, mechanic=self.name, actors=[], ui=[], rules=[],
                         scenarios=[], effects=[], rigs=[], **settings)
        self.meta = dict(name=self.name, title=title, genre=genre, description=description,
                         controls=controls, accent=accent)
        for phase, heading, label, action in [
            ("title", title, "ENTER       게임 시작", "start"),
            ("won", "목표 달성", "R       다시 플레이", "retry"),
            ("lost", "도전 실패", "R       다시 도전", "retry"),
        ]:
            def item(key, *args):
                self.ui(phase + "_" + key, *args, phase=phase)
            tone = "#ff956e" if phase == "lost" else accent
            item("shade", "", [0, 0, 1, 1], 15, CLEAR, "#07122460")
            item("panel", "", [.19, .212, .62, .576], 15, CLEAR, "#0a1324ee")
            item("line", "", [.19, .212, .62, .006], 15, CLEAR, tone)
            item("genre", f"RENGINE     /     0{GAMES.index(self.name) + 1}      +      {genre}",
                 [.22, .268, .56, .05], 17, tone, CLEAR)
            item("name", heading, [.20, .322, .6, .121], 48, "#ffffff", CLEAR)
            item("desc", description if phase == "title" else title + "     /     점수  {score}",
                 [.20, .456, .6, .075], 21, "#f3f6ff", CLEAR)
            item("keys", controls, [.195, .537, .61, .073], 18, "#b2c4db", CLEAR)
            item("go", label, [.375, .648, .25, .085], 21, "#07132a", tone, action)

    def asset(self, id, package, path, *, texture=None, pivot="fit", crop=None, flip=False):
        if not re.fullmatch(r"[-A-Za-z0-9_]+", id) or id in self.assets:
            raise ValueError(f"invalid or duplicate asset id {id}")
        self.assets[id] = dict(package=str(package), path=path, texture=texture,
                               pivot=pivot, crop=crop, flip=flip)
        return id

    def actor(self, id, pos, size=(1, 1, 1), asset="", *, kind="prop", color="#ffffff", **fields):
        actor = dict(id=id, pos=list(pos), size=list(size), asset=asset, kind=kind, color=color, **fields)
        self.game["actors"].append(actor)
        return actor

    def ui(self, id, text, rect, font=21, fg="#ffffff", bg="#101529ed", action="", phase="playing"):
        widget = dict(id=id, text=text, rect=rect, font_size=font, color=fg,
                      background=bg, action=action, phase=phase)
        self.game["ui"].append(widget)
        return widget

    def rule(self, on, actions, source="", **fields):
        self.game["rules"].append(dict(on=on, actions=actions, source=source, **fields))

    @staticmethod
    def step(ticks=1, **input):
        return dict(ticks=ticks, input=input)

    def win(self, steps, expect=None):
        self.game["replay"] = dict(steps=steps, phase="won",
                                   expect=expect if expect is not None else ["start", "won"])

    def case(self, id, steps, phase="playing", expect=None, **checks):
        replay = dict(steps=steps, phase=phase, expect=expect or [])
        self.game["scenarios"].append(dict(id=id, replay=replay, **checks))

    def cli(self, *args):
        result = subprocess.run([self.engine, *map(str, args)], capture_output=True, encoding="utf-8",
                                errors="replace", cwd=ROOT)
        if result.returncode:
            raise RuntimeError(f"{args[:3]} {result.stderr[-3500:]}")
        return json.loads(result.stdout)

    def resource(self, package, path, texture, pivot):
        source = (self.warehouse / package).resolve(strict=True)
        if not source.is_relative_to(self.warehouse):
            raise ValueError("asset source must be inside Warehouse")
        stat = source.stat()
        key = hashlib.sha256(repr((source, stat.st_size, stat.st_mtime_ns, path, texture, pivot))
                             .encode()).hexdigest()[:24]
        cache = CACHE / key
        cache.mkdir(parents=True, exist_ok=True)
        info = cache / "resource.json"
        if info.is_file():
            item = json.loads(info.read_text("utf-8"))
            if (cache / item["path"]).is_file():
                return cache / item["path"], item["source"]
        # Only individual media entries are read. ZIP filenames are never filesystem targets.
        if source.suffix.lower() == ".zip" and "!/" not in path:
            with zipfile.ZipFile(source) as z:
                selected = next((n for n in sorted(z.namelist())
                                 if (path[1:].casefold() in n.casefold() if path.startswith("*")
                                     else n == path)), None)
                ext = Path(selected).suffix.lower() if selected else ""
                if ext in {".png", ".jpg", ".jpeg", ".wav", ".ogg", ".glb", ".ttf", ".otf"}:
                    if z.getinfo(selected).file_size > 128 * 1024 * 1024:
                        raise ValueError("media entry too large")
                    media = cache / ("media" + ext)
                    media.write_bytes(z.read(selected))
                    write(info, dict(path=media.name, source=selected))
                    return media, selected
        opts = ["--search", path[1:]] if path.startswith("*") else ["--path", path]
        if texture:
            opts.extend(["--texture", texture])
        item = self.cli("unity", "import", source, cache, "--stage", "--limit", 1,
                        "--pivot", pivot, *opts)["items"][0]
        write(info, item)
        return cache / item["path"], item["source"]

    def stage(self, project):
        output = project / "assets" / "warehouse"
        output.mkdir(parents=True)
        sheets = defaultdict(list)
        ops = []
        for id, a in self.assets.items():
            media, entry = self.resource(a["package"], a["path"], a["texture"], a["pivot"])
            dest = output / (id + media.suffix.lower())
            if a["crop"] or a["flip"]:
                if media.suffix.lower() != ".png":
                    raise ValueError(f"{id} requires PNG")
                sheets[media].append(dict(id=id, crop=a["crop"], flip=a["flip"]))
            else:
                shutil.copyfile(media, dest)
            item = dict(id=id, path=dest.relative_to(project).as_posix(),
                        tags=["warehouse", a["package"], entry],
                        license="User library / local demonstration")
            ops.append(dict(op="import_asset", value=item))
        for i, (atlas, frames) in enumerate(sheets.items()):
            manifest = project / "docs" / f"atlas-{i}.json"
            write(manifest, frames)
            self.cli("unity", "slice", atlas, output, manifest)
        write(project / "docs" / "warehouse.json", self.assets)
        return ops

    def build(self, folder, quick):
        importlib.import_module(self.name).build(self)
        project = folder / self.name
        (project / "docs").mkdir(parents=True, exist_ok=False)
        print(f"{self.name}: {len(self.assets)} assets, {len(self.game['actors'])} actors", flush=True)
        ops = self.stage(project)
        ops += [dict(op="set", path="/" + key, value=value) for key, value in self.game.items()]
        plan = dict(template="empty", title=self.game["title"], operations=ops)
        design = project / "docs" / "game-design.md"
        design.write_text("# {title}\n\n{genre}  \n{description}\n\n{controls}\n\n".format(**self.meta)
                          + "```rengine\n" + json.dumps(plan, ensure_ascii=False,
                          indent=2) + "\n```\n", encoding="utf-8")
        args = ["--offline", "--no-capture"]
        if quick:
            args += ["--no-package"]
        result = self.cli("create", design, project, *args)
        self.meta.update(tick=self.shot, revision=result["revision"], assets=len(self.assets),
                         scenarios=len(self.game["scenarios"]))
        if not quick:
            exe = Path(result["package"]["executable"])
            self.meta["exe"] = exe.relative_to(folder).as_posix()
            frame = self.cli("capture", project, self.shot)
            shutil.copyfile(frame["file"], folder / (self.name + ".png"))
        write(project / "demo.json", self.meta)
        print(self.name, result["status"], self.meta.get("exe", ""), flush=True)
        return self.meta


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("games", nargs="*", help=", ".join(GAMES))
    parser.add_argument("--warehouse", type=Path, default=Path(r"D:\Works\Unity\Warehouse"))
    parser.add_argument("--engine", type=Path, default=ROOT / "target/release/rengine.exe")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--quick", action="store_true", help="run replay checks without rendering or packaging")
    args = parser.parse_args()
    names = args.games or GAMES
    if set(names) - set(GAMES):
        parser.error("unknown demo")
    base = ROOT / ("target/demo-qa" if args.quick else "Projects")
    folder = (args.out or base / time.strftime("Demos-%Y%m%d-%H%M%S")).resolve()
    folder.mkdir(parents=True, exist_ok=False)
    print(folder, flush=True)
    failures, games = [], []
    for name in names:
        try:
            games.append(Demo(name, args).build(folder, args.quick))
        except Exception as e:
            import traceback
            traceback.print_exc()
            failures.append(str(e))
    if games:
        write(folder / "games.json", games)
    if failures:
        sys.exit(1)
    if not args.quick:
        executable = folder / "Arcade.exe"
        shutil.copy2(args.engine, executable)
        subprocess.run([executable, "arcade", folder, "--capture", folder / "Arcade.png"],
                       check=True, cwd=ROOT)
        print("Play", executable, flush=True)


if __name__ == "__main__":
    main()
