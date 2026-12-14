"""Build the two high-tide acceptance replays for the first day.

Run python -B Projects/ZombieSurvivor/scripts/tide_replays.py --trace
Adjust departure ticks independently with --pump-start or --bridge-start to
reproduce a different wandering crowd. The two files contain only ordinary
game inputs. --check verifies the existing files without rewriting anything.

Trace columns are simulation tick, world X, Z (metres), facing (degrees) and
action. At 60 ticks per game minute 14400 is 20:00, 25200 is 23:00. Traces
describe the intended unimpeded route. Use the engine to test moving crowds.
"""
import argparse
import json
from math import atan2, ceil, copysign, degrees, hypot, sqrt
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HZ = 60
FLOOD = 4 * 60 * HZ
EBB = 7 * 60 * HZ
MORNING = 14 * 60 * HZ


class Route:
    def __init__(self, actors, start, trace):
        self.actors = actors
        self.x, _, self.z = actors["player"]["pos"]
        self.steps = []
        self.expect = ["start"]
        self.tick = 0
        self.elevated = False
        self.carry = False
        self.opened = set()
        self.trace = trace
        self.input(1, start=True)
        self.input(start - 1)

    def input(self, ticks, **controls):
        assert ticks > 0
        self.tick += ticks
        self.steps.append(dict(ticks=ticks, input=controls))

    def note(self, yaw, label):
        if self.trace:
            print(f"{self.tick:5}  {self.x:6.2f} {self.z:6.2f}  {yaw:4.0f}  {label}")

    def walk(self, x, z, face=None, dash=False):
        """Transform world XZ to camera-local input at 45 degrees. Partial
        analogue speed lands exactly on waypoints off the fixed-tick grid."""
        dx, dz = x - self.x, z - self.z
        assert (dx == 0) != (dz == 0), "Use straight legs for reproducible corner clearance"
        length = hypot(dx, dz)
        assert not (self.carry and dash)
        speed = 4.5 if dash else 1.6 if self.carry else 2.4
        ticks = ceil(length * HZ / speed - 1e-7)
        scale = HZ / (speed * ticks * sqrt(2))
        yaw = degrees(atan2(dx, -dz)) if face is None else face
        if self.elevated:
            assert min(self.x, x) >= -20 and max(self.x, x) <= 20 and self.z == z == 8
        # Sweep player width against the measured layout. The simulation handles
        # actual door leaves, agents, path obstruction and travel interruptions.
        foot = 3.6 if self.elevated else 0
        for name, a in self.actors.items():
            if a["kind"] != "solid" or name in self.opened:
                continue
            cx, cy, cz = a["pos"]
            w, h, d = a["size"]
            if cy-h/2 >= foot+1.8 or cy+h/2 <= foot:
                continue
            horizontal = max(min(self.x, x)-cx, cx-max(self.x, x), 0)
            vertical = max(min(self.z, z)-cz, cz-max(self.z, z), 0)
            assert horizontal >= w/2+.325 or vertical >= d/2+.325, name
        self.input(ticks, x=round((dx+dz)*scale, 8), y=round((dx-dz)*scale, 8), aim_yaw=yaw,
                   **({"dash":True} if dash else {}))
        self.x, self.z = x, z
        self.note(yaw, "deck" if self.elevated else "walk")

    def act(self, name, yaw, duration, confirm=False):
        target = self.actors[name]
        assert "interactive" in target["tags"]
        x, _, z = target["pos"]
        assert hypot(self.x-x, self.z-z) <= 1.4, name
        # At 9 degrees per tick any new heading is reached within 20 ticks.
        self.input(20, aim_yaw=yaw)
        self.input(1, interact=True)
        self.note(yaw, name)
        if confirm:
            self.input(1, button="confirm")
        self.input(duration+1)
        if name.endswith("_door"):
            self.opened.add(name)
        # The pump signals inside commit. The transfer signals after its
        # final interaction. REngine matches events in order, even on one tick.
        if name == "pump":
            self.expect.append("signal:pump_started")
        self.expect.append("interact:"+name)
        if name == "jug":
            self.carry = True
        if name == "tank":
            self.expect.append("signal:water_stored")

    def ladder(self, bank, yaw):
        assert not self.carry and FLOOD <= self.tick < EBB
        name = "ladder_" + bank
        self.act(name, yaw, 240)
        self.elevated = not self.elevated
        x, _, self.z = self.actors[name]["pos"]
        self.x = x + copysign(1, x)*(-.72 if self.elevated else .85)
        self.note(yaw, "landing")
        assert self.tick < EBB

    def finish(self):
        assert self.tick < MORNING
        self.input(MORNING-self.tick)
        self.expect.append("won")
        return dict(steps=self.steps, expect=self.expect, phase="won")


def to_control_room(r):
    # Open the laundry door from the inside. Leave it open for the two-hand route.
    r.walk(-26, 21)
    r.walk(-26, 18)
    r.walk(-25, 18)
    r.act("laundry_door", 90, 30)
    r.walk(-20.88, 18)
    r.walk(-20.88, 8)
    r.ladder("west", 90)
    r.walk(19.28, 8)
    r.ladder("east", 90)
    # Keep outside the flooded X band on the east service lane.
    r.walk(19.24, 8)
    r.walk(19.24, -20)
    r.walk(17.16, -20)
    r.act("pump_door", -90, 30)
    r.walk(14.24, -20)
    r.walk(14.24, -21.2)
    r.act("battery", -90, 30)
    r.walk(14.24, -20)


def to_dispenser(r, dash=False):
    r.walk(19.24, -20, dash=dash)
    r.walk(19.24, -8, dash=dash)
    r.walk(24, -8, dash=dash)
    r.act("water_door", 90, 60)
    r.walk(26.96, -8)


def return_home(r):
    r.walk(r.x, 18)
    r.walk(-26.4, 18)
    if not r.carry:
        r.walk(-26.4, 19)
        r.act("lamp", -90, 30, confirm=True)
    r.walk(-26.4, 20)
    r.walk(-30, 20)
    r.act("tank", 0, 240 if r.carry else 180)
    return r.finish()


def pump(r):
    to_control_room(r)
    r.act("pump", -90, 300, confirm=True)
    expires = r.tick - 1 + 90*HZ
    # Clear the service alley before the crowd converges on the pump.
    to_dispenser(r, dash=True)
    r.walk(26.96, -9.12)
    r.act("jug", 90, 60)
    r.walk(26.96, -8)
    r.act("dispenser", 90, 240)
    # Explicitly bracket the entire 36 m road inside the active pump window.
    r.walk(18, -8)
    assert r.tick >= FLOOD
    enter = r.tick
    r.walk(-18, -8)
    assert r.tick - enter == 1350 and r.tick < min(expires, EBB)
    r.walk(-18.96, -8)
    return return_home(r)


def bridge(r):
    to_control_room(r)
    to_dispenser(r)
    # Pass south of the dispenser. Aim squarely at each bottle, away from the shelf.
    r.walk(26.96, -6.92)
    r.walk(29.68, -6.92)
    r.walk(29.68, -8.96)
    r.walk(30, -8.96)
    r.act("bottle1", 0, 30)
    r.walk(31, -8.96)
    r.act("bottle2", 0, 30)
    r.walk(29.68, -8.96)
    r.walk(29.68, -6.92)
    r.walk(26.96, -6.92)
    r.walk(26.96, -8)
    r.act("dispenser", 90, 180)
    r.walk(19.24, -8)
    r.walk(19.24, 8)
    r.walk(20.85, 8)
    r.ladder("east", -90)
    r.walk(-19.28, 8)
    r.ladder("west", -90)
    return return_home(r)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--trace", action="store_true")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--pump-start", type=int, default=FLOOD)
    parser.add_argument("--bridge-start", type=int, default=FLOOD)
    args = parser.parse_args()
    game = json.loads((ROOT/"game.json").read_text(encoding="utf-8"))["game"]
    actors = {a["id"]:a for a in game["actors"]}
    assert game["speed"] == 2.4 and game.get("survival",{}).get("camera_yaw",45) == 45
    for build, start in [(pump,args.pump_start),(bridge,args.bridge_start)]:
        path = ROOT/f"replay-{build.__name__}.json"
        print(path.name)
        replay = build(Route(actors,start,args.trace))
        assert sum(step["ticks"] for step in replay["steps"]) == MORNING
        if args.check:
            assert replay == json.loads(path.read_text(encoding="utf-8")), path
        else:
            path.write_text(json.dumps(replay,indent=2)+"\n",encoding="utf-8",newline="\n")


if __name__ == "__main__":
    main()
