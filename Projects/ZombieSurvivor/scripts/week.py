"""Drive the seven-day scenario through normal controls and the visible HUD.

From the workspace root:
  cargo build --release -p rengine-editor --example survival_week --example survival_trace
  python -B Projects/ZombieSurvivor/scripts/week.py
  target/release/examples/survival_trace Projects/ZombieSurvivor target/zs-week/replay.json

The driver never reads a save file or writes project data. It records a plain
REngine replay in target only after completing the scenario. A failed route
writes partial.json with the prefix for diagnosis. All waits, including sleep,
go through Simulation.step. --departure and --market change the schedule in
game minutes. The two start at 18:00 and 22:55 by default.
"""
import argparse
import json
from math import atan2, ceil, degrees, hypot, sqrt
import os
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT.parents[1] / "target"
EXE = TARGET / "release" / "examples" / ("survival_week.exe" if os.name == "nt" else "survival_week")
OUT = TARGET / "zs-week"
DAY = 1440


class Interrupted(RuntimeError):
    """A scheduled action failed in the live simulation."""


def require(ok, detail):
    if not ok:
        raise Interrupted(detail)


class Pilot:
    def __init__(self, child):
        self.child = child
        self.steps = []
        self.events = []
        self.view = {}
        self.first_fuel = 0
        self.send(button="seven")

    def label(self, name):
        return self.view["labels"].get("@survival." + name, "")

    @property
    def time(self):
        # The HUD calls the starting date day one. Use absolute game minutes.
        day, hour, minute = map(int, re.findall(r"\d+", self.label("clock"))[:3])
        return DAY * (day - 1) + 60 * hour + minute

    def summary(self):
        x, _, z = self.view["pos"]
        return (f"{self.view['tick']:6} {self.label('clock')} ({x:.2f},{z:.2f}) "
                f"{self.label('health')} | {self.label('status')}")

    def send(self, ticks=1, **buttons):
        if ticks == 0:
            return
        require(0 < ticks <= 10_800, "out of range command")
        cmd = dict(ticks=ticks, input=buttons)
        self.child.stdin.write(json.dumps(cmd) + "\n")
        self.child.stdin.flush()
        response = self.child.stdout.readline()
        if not response:
            raise Interrupted("The week driver exited before responding")
        self.view = json.loads(response)
        self.events.extend(self.view["events"])
        if self.steps and self.steps[-1]["input"] == buttons and self.steps[-1]["ticks"] + ticks <= 10_800:
            self.steps[-1]["ticks"] += ticks
        else:
            self.steps.append(cmd)
        require(self.view["phase"] in ("playing", "won"), self.summary())

    def face(self, yaw):
        angle = abs((self.view["yaw"] - yaw + 180) % 360 - 180)
        self.send(max(1, ceil(angle / 9)), aim_yaw=yaw)

    def go(self, x, z, face=None, dash=False):
        """Straight waypoints in world metres. Retry only small terrain delays."""
        for _ in range(3):
            ox, _, oz = self.view["pos"]
            dx, dz = x - ox, z - oz
            distance = hypot(dx, dz)
            if distance < .005:
                return
            speed = 4.5 if dash else 1.6 if "양손 운반" in self.label("hands") else 2.4
            ticks = ceil(distance * 60 / speed - 1e-3)
            scale = 60 / (speed * ticks * sqrt(2))
            yaw = degrees(atan2(dx, -dz)) if face is None else face
            self.send(ticks, x=round((dx + dz) * scale, 8),
                      y=round((dx - dz) * scale, 8), aim_yaw=yaw,
                      **({"dash":True} if dash else {}))
            xx, _, zz = self.view["pos"]
            if hypot(xx - x, zz - z) > max(.04, distance * .35):
                break
        raise Interrupted(f"blocked on the way to {x}, {z}: {self.summary()}")

    def path(self, *points):
        for point in points:
            self.go(*point)

    def menu(self, text, bag=False):
        if bag:
            self.send(button="inventory")
        else:
            self.send(21, hold=True)
        # All selection uses only the eight currently visible rows.
        visited = set()
        seen = []
        while self.label("panel"):
            rows = [self.label(f"line{i}") for i in range(8)]
            key = self.label("panel"), tuple(rows)
            if key in visited or len(visited) > 200:
                break
            visited.add(key)
            for i, row in enumerate(rows):
                if row.strip() and row not in seen:
                    seen.append(row)
                if text in row:
                    self.send(button=f"slot.{i}")
                    return
            self.send(button="next")
        raise Interrupted(f"missing {text!r}: {self.summary()}\n{seen[:14]}")

    def finish_action(self, ticks):
        if self.label("panel"):
            self.send(button="confirm")
        require("Esc 중단" in self.label("status"), f"No job started: {self.summary()}")
        self.send(ticks)
        for _ in range(120):
            if "Esc 중단" not in self.label("status"):
                return
            require("전력 대기" not in self.label("status"), self.summary())
            self.send(10)
        raise Interrupted("Action did not finish: " + self.summary())

    def act(self, name, yaw, text, ticks, bag=False):
        if yaw is not None:
            self.face(yaw)
        before = len(self.events)
        if not bag and text in self.label("prompt"):
            self.send(interact=True)
        else:
            self.menu(text, bag)
        self.finish_action(ticks)
        if name:
            require("interact:" + name in self.events[before:],
                    f"{name}: {text} failed: {self.summary()}")
        if text in ("먹기", "가동", "주변 채집", "수확", "교환품 수령", "급수 기록 송신"):
            print(self.summary(), flush=True)

    def sip(self):
        # One 250 mL serving lowers thirst by 25. Leave fractional thirst alone.
        while int(self.label("health").split()[-1]) >= 25:
            self.send(button="drink")
            if "지금 할 수 있는 행동이 없습니다" in self.label("status"):
                return  # Wait for the next sealed refill or market delivery.
            self.finish_action(15)
            require("마심" in self.label("status"), self.summary())

    def sleep_to(self, minute):
        """Cancel at intermediate watch times. The built-in dawn alarm still fires."""
        while self.time < minute and self.view["phase"] == "playing":
            if "수면 중" not in self.label("status"):
                if minute - self.time < 6:
                    self.send(60 * (minute - self.time))
                    return
                self.act("cot", -90, "새벽 6시까지 자기", 120)
            left = minute - self.time
            next_dawn = (360 - self.time) % DAY or DAY
            if left > 0:
                self.send(max(1, (min(left, next_dawn) * 60) // 32))
        if self.view["phase"] == "playing" and "수면 중" in self.label("status"):
            self.send(button="cancel")

    def replay(self, complete):
        expected = ["start"]
        if complete:
            expected.extend(e for e in self.events if e.startswith(("interact:", "signal:")))
            expected.append("won")
        return dict(steps=self.steps, expect=expected, phase=self.view["phase"])


def door(p):
    p.path((-26, 21), (-26, 18), (-25, 18))
    p.act("laundry_door", 90, "문 열기", 30)


def to_market(p):
    # Stay west of the deep-water strip. The shutter ends at x=-13.
    p.path((-20, 18), (-20, -22), (-12, -22), (-12, -26.6))


def from_market(p):
    p.path((-12, -26.6), (-12, -22), (-20, -22), (-20, 18), (-26, 18),
           (-26, 21), (-32.95, 21))


def transmitter(p):
    p.path((-14, -26.6), (-14, -31.6), (-16, -31.6))
    p.act("transmitter", 0, "급수 기록 송신", 360)
    p.path((-14, -31.6), (-14, -26.6))


def sunrise(p):
    # Use the last morning's sunlight and send after the tanks are full.
    p.path((-26, 21), (-26, 18))
    to_market(p)
    p.path((-14, -26.6), (-14, -31.6), (-17.5, -31.6), (-17.5, -36.5), (-15, -36.5))
    p.act("solar", 0, "태양광 설치", 300)
    p.path((-17.5, -36.5), (-17.5, -34.25), (-16, -34.25))
    p.send(max(0, (6 * DAY + 360 - p.time) * 60))
    p.act("transmitter", 180, "급수 기록 송신", 360)
    p.path((-17.5, -34.25), (-17.5, -30), (-14, -30), (-14, -26.6))
    # Get clear of the transmitter's audible area, then quiet down before
    # entering the laundry. Shut the front door behind us before going to bed.
    p.path((-12, -26.6), (-12, -22), (-20, -22))
    p.go(-20, 4, dash=True)
    p.path((-20, 18), (-25, 18))
    p.act("laundry_door", 90, "문 닫기", 30)
    p.path((-26, 18), (-26, 21), (-32.95, 21))


def water_run(p, market=False):
    # Fill bottles before picking up the heavy vessel. This uses 7 of the
    # dispenser's 8 litres and keeps both hands available while opening doors.
    if market:
        p.path((-12, -26.6), (-12, -22), (-18.96, -22))
    else:
        p.path((-26, 21), (-26, 18), (-18.96, 18))
    p.path((-18.96, -8), (24, -8))
    p.act("water_door", 90, "문 열기", 60)
    p.path((26.96, -8), (26.96, -6.92), (29.68, -6.92), (29.68, -8.96), (30, -8.96))
    p.act("bottle1", 0, "줍기", 30)
    p.go(31, -8.96)
    p.act("bottle2", 0, "줍기", 30)
    p.path((29.68, -8.96), (29.68, -6.92), (26.96, -6.92), (26.96, -8))
    p.act("dispenser", 90, "식수 채우기 3000", 180)
    p.go(26.96, -9.12)
    p.act("jug", 90, "운반통", 60)
    p.go(26.96, -8)
    p.act("dispenser", 90, "식수 채우기 4000", 240)
    p.go(-18.96, -8)
    require(p.time < 1170, f"missed the dry crossing at {p.label('clock')}")
    p.path((-18.96, 18), (-26, 18), (-26, 20), (-30, 20))
    p.act("tank", 0, "운반한 식수 붓기 4000", 240)
    p.go(-30, 21)
    p.face(180)
    p.send(button="drop")
    p.finish_action(30)
    require("빈손" in p.label("hands"), "could not set down empty jug")
    p.go(-32.95, 21)
    print(p.summary(), flush=True)


def settle(p, day, until):
    p.sip()
    p.sleep_to(day * DAY + until)


def rear_exit(p, first=False):
    if first:
        p.go(-33, 24)
        p.act("laundry_back", 180, "문 열기", 30)
    p.path((-33, 26.4), (-33, 34.35))


def harvest(p, day):
    # In spring this shore yields timber. Use the two actual farm plots,
    # with a full daylight cycle for two vegetables and replacement seed.
    rear_exit(p, first=day == 0)
    if day == 0:
        p.path((-38.455, 34.35), (-38.455, 32.06))
        p.act("nursery_0", 0, "씨앗", 30)
        p.path((-38.455, 34.35), (-41, 34.35))
        p.act("plot0", 180, "파종", 180)
    else:
        for plot, x in enumerate((-41, -36)):
            key = f"plot{plot}"
            p.go(x, 34.35)
            p.act(key, 180, "수확 · 성숙", 180)
            if day < 6:
                p.act(key, 180, "파종", 180)
                # Count rain shown by the field's moisture gauge. Sheltered
                # soil loses one unit hourly vs two units outdoors.
                gauge = re.search(r"수분 (\d+)%", p.label("prompt"))
                require(gauge, f"Missing soil gauge: {p.summary()}")
                need = (50, 26)[plot] - int(gauge.group(1))
                for _ in range(ceil(need/30)):
                    p.act(key, 180, "물 250mL 주기", 180)
    p.path((-33, 34.35), (-33, 21))
    if day:
        # Save one vegetable for C09, except after the final harvest.
        meals = 4 if day == 6 else 3 - int(day == 4)
        for _ in range(meals):
            p.act("", None, "먹기", 120, bag=True)


def refill_personal(p):
    p.path((-30, 21), (-30, 20))
    p.act("tank", 0, "개인 병 채우기 500", 30)
    p.path((-30, 21), (-32.95, 21))


def water_garden(p):
    # W05 is a finite 2L of non-potable water. Personal irrigation spends
    # grey water before safe water, independent of bottle ordering.
    p.path((-33, 18), (-34.25, 18))
    p.act("sink", -90, "생활용수 받기 2000", 120)
    p.path((-33, 18), (-33, 21))


def exchange(p, day, grid):
    # Store later fuel deliveries on the laundry shelves. The north service
    # aisle by the generator becomes crowded as distant districts repopulate.
    if day == 3:
        p.path((-26, 21), (-26, 19.8), (-24.85, 19.8))
        p.act("linen_shelf", 180, "선반 1번 칸 수색", 120)
        for _ in range(p.first_fuel):
            p.act("linen_shelf", 180, "연료 보관", 30)
        p.go(-26, 19.8)
    p.path((-26, 21), (-26, 18))
    to_market(p)
    supplemental = day == 4
    if day == 0:
        p.act("west_tank", 0, "운반한 식수 붓기 3000", 180)
    if day == 2 or (day == 0 and not grid):
        p.path((-14, -26.6), (-14, -31.6), (-10, -31.6))
        for _ in range(p.first_fuel):
            p.act("generator", 0, "연료 1개 보충", 120)
        if day == 0:
            p.act("generator", 0, "발전기 가동", 300)
        p.path((-14, -31.6), (-14, -26.6))
        if day == 0:
            transmitter(p)
    if day == 0:
        # Carry the first litre for personal use in two half-litre refills.
        # The farm produces the first tradeable vegetables tomorrow evening.
        from_market(p)
        refill_personal(p)
        return
    if supplemental:
        p.go(-7, -26.8)
        p.act("request", 0, "교환권 또는 채소", 180)
    p.go(-16, -26.6)
    p.act("swap", 0, "교환권 또는 채소", 180)
    midnight = (day + 1) * DAY
    require(p.time < midnight, f"missed trade cutoff: {p.summary()}")
    p.send((midnight - p.time) * 60)
    p.act("swap", 0, "교환품 수령", 180)
    if supplemental:
        p.go(-7, -26.8)
        p.act("request", 0, "교환품 수령", 180)
    p.first_fuel = 1 + int(supplemental)
    from_market(p)


def week(p, args):
    if args.briefing:
        p.send(args.briefing * 60)
    door(p)
    grid = args.grid
    if grid:
        to_market(p)
        transmitter(p)
        p.send(max(0, (args.departure - p.time) * 60))
    else:
        p.path((-26, 18), (-26, 21), (-32.95, 21))
        settle(p, 0, args.departure)
    water_run(p, market=grid)
    harvest(p, 0)
    for day in range(7):
        if day:
            if day == 6 and not (grid or args.generator):
                settle(p, day, 319)
                sunrise(p)
            settle(p, day, 360)
            if day == 1:
                water_garden(p)
            settle(p, day, 720)
            if day == 1:
                p.sip()
                refill_personal(p)
            settle(p, day, 1080)
            harvest(p, day)
        if day == 6:
            settle(p, day, 1380)
            settle(p, 7, 360)
            break
        settle(p, day, args.market - 20 * (day == 0 and args.generator))
        p.sip()
        exchange(p, day, grid=not args.generator)
    require(p.view["phase"] == "won", p.summary())
    require(p.view["score"] >= 3000, "insufficient laundry supply")
    require(p.view["tick"] <= 108000, "route exceeds the single replay limit")
    print(p.summary(), p.view["phase"], p.view["score"], flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=EXE)
    parser.add_argument("--briefing", type=int, default=0, help="minutes indoors before departure")
    parser.add_argument("--departure", type=int, default=1080)
    parser.add_argument("--market", type=int, default=1375)
    power = parser.add_mutually_exclusive_group()
    power.add_argument("--generator", action="store_true", help="send using the generator at night")
    power.add_argument("--grid", action="store_true", help="send before the power outage")
    args = parser.parse_args()
    OUT.mkdir(exist_ok=True, parents=True)
    with subprocess.Popen([args.exe, ROOT], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8", bufsize=1) as child:
        pilot = Pilot(child)
        try:
            week(pilot, args)
        except Interrupted:
            save = OUT / "partial.json"
            save.write_text(json.dumps(pilot.replay(False), indent=2), encoding="utf-8")
            print(pilot.summary(), "partial trace:", save, flush=True)
            raise
        save = OUT / "replay.json"
        save.write_text(json.dumps(pilot.replay(True), indent=2), encoding="utf-8")
        print(save)


if __name__ == "__main__":
    main()
