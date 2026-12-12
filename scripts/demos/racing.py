"""Two-lap desert circuit built from a closed spline and Warehouse models."""
from bisect import bisect_right
from math import atan2, cos, degrees, hypot, pi, sin, tau
from random import Random


def _course():
    # A start straight, two sweepers, a long reversal, and a tight chicane.
    knots = [(0, 0), (1, -40), (36, -74), (94, -76), (130, -40), (122, -4),
             (82, 29), (91, 62), (74, 86), (33, 83), (1, 45)]
    samples = []
    arc = [0.]
    for i in range(len(knots)):
        section = [knots[(i + j) % len(knots)] for j in (-1, 0, 1, 2)]
        for j in range(64):
            t = j / 64
            def cubic(a, b, c, e):
                return .5 * (2*b + t * ((c-a) + t * (2*a-5*b+4*c-e + t * (3*b-3*c-a+e))))
            samples.append(tuple(cubic(*axis) for axis in zip(*section)))
    samples.append(samples[0])
    for (x0, z0), (x1, z1) in zip(samples, samples[1:]):
        arc.append(arc[-1] + hypot(x1-x0, z1-z0))
    # Round to four equal sectors, then resample by arc length.
    count = round(arc[-1] / 20) * 4
    route = []
    for i in range(count):
        distance = i * arc[-1] / count
        j = bisect_right(arc, distance)
        ratio = (distance - arc[j-1]) / (arc[j] - arc[j-1])
        route.append(tuple(a + ratio * (b-a) for a, b in zip(samples[j-1], samples[j])))
    return route


def build(d):
    d.setup("선셋 그랑프리", "3D  레이싱",
            "파란 차보다 먼저 두 바퀴를 완주하세요. 다섯 번 충돌하면 탈락!",
            "W 가속    S 감속    A D 조향    SHIFT 부스트    R 재시작",
            mode="third_person", accent="#ffbd66", background="#83c8e9", fov=61,
            speed=26.4, health=5, time_limit=52)
    racing = "Synty/Simple_Racer_Unity_2020_3_v1_3.unitypackage"
    desert = "Low Poly Arid Desert Environment v1.1.unitypackage"
    sfx = "SFX/prosoundcollection_audio.zip"
    d.game["music"] = d.asset("asphalt", "SFX/musicloopsfor8bitgames_windows.zip",
                               "OGG/Around the Bend 100 BPM.ogg")
    d.asset("skid", sfx, "*tyre_skid_05.wav")
    d.asset("gate", sfx, "*happy_collect_item_03.wav")
    d.asset("turbo", sfx, "*retro_boost_power_02.wav")
    # Full height as a fraction of the 'fit' scale for each source mesh.
    height = {}
    for key, mesh, ratio in [
        ("crimson", "Veh_StockCar_Red", .2703), ("azure", "Veh_StockCar_Blue", .2703),
        ("gate-red", "Prop_Arch_Red", .5600), ("gate-blue", "Prop_Arch_Blue", .5600),
        ("gate-black", "Prop_Arch_Black", .5600), ("pennant", "Prop_Flag_01", 1.),
        ("lights", "Prop_StadiumLights", 1.), ("stands", "Bld_Stands", .5495),
        ("tyres", "Prop_Barrier_Tires_01", .7208), ("rail", "Prop_Barrier_Metal_01", .3312)
    ]:
        d.asset(key, racing, f"Assets/SimpleRacer/Models/SR_{mesh}.fbx")
        height[key] = ratio
    for key, ratio in [("cactus_01", 1.), ("desert_tree_02", .877), ("bush_01", .518),
                       ("mountain_02", .461), ("cliff_01", 1.), ("dune_02", .241),
                       ("boulder_01", .833), ("rock_05", .820)]:
        d.asset(key, desert, f"Assets/Low Poly Arid Desert Environment/Meshes/SM_{key}.fbx")
        height[key] = ratio

    def mesh(key, model, x, z, length, yaw=0, lift=0, **fields):
        d.actor(key, [x, height[model] * length / 2 + lift, z],
                [length] * 3, model, yaw=yaw, **fields)

    route = _course()
    n = len(route)
    d.actor("route", [0, -2, 0], [.1] * 3, color="#00000000",
            speed=1, path=[[x, 0, z] for x, z in route], tags=["hidden"])
    d.actor("sand", [66, -.55, 0], [560, 1, 560], color="#eba55d")
    for key, model, lane in [("pilot", "crimson", 0), ("rival", "azure", 2.75)]:
        mesh(key, model, lane, 0, 4.65, 180, .10, kind="player" if key == "pilot" else "prop")
        d.actor(key + "-shadow", [lane, .071, 0], [2.05, .02, 4.75],
                color="#191827ae", shape="cylinder", tags=["unlit"])

    def heading(index):
        x0, z0 = route[(index - 1) % n]
        x1, z1 = route[(index + 1) % n]
        return atan2(x1 - x0, z0 - z1)

    rng = Random(518)
    for i, (x, z) in enumerate(route):
        nx, nz = route[(i + 1) % n]
        length, direction = hypot(nx - x, nz - z), atan2(nx - x, z - nz)
        yaw = degrees(direction)
        sx, sz = (nx + x) / 2, (nz + z) / 2
        cx, cz = cos(direction), sin(direction)
        # Slightly stagger adjoining surfaces to avoid coplanar seams.
        d.actor(f"lane-{i}", [sx, -.029 + (i % 2) * .003, sz],
                [12.65, .15, length + 2.1], yaw=yaw, color="#3d4351")
        d.actor(f"dash-{i}", [sx, .056, sz], [.14, .009, 2.45], yaw=yaw, color="#fff1ce")
        for side in [-1, 1]:
            def point(offset):
                return sx + cx * side * offset, sz + cz * side * offset

            tx, tz = point(5.5)
            d.actor(f"edge-{i}-{side}", [tx, .056 + .003 * (i % 2), tz],
                    [.15, .008, length + 1.68], yaw=yaw, color="#fff6d8")
            tx, tz = point(6.06)
            d.actor(f"kerb-{i}-{side}", [tx, .023 + .005 * (i % 2), tz],
                    [.72, .17, length + 1.86], yaw=yaw,
                    color="#f14437" if i % 2 else "#fff4da")
            if min(i, n-i) < 8:
                mesh(f"rail-{i}-{side}", "rail", *point(6.7), length + .25, yaw + 90, -.35)
            elif i % 3 == 0:
                mesh(f"tyres-{i}-{side}", "tyres", *point(6.85), 1.62, yaw + 90, -.04)
            if i % (n // 4) in (1, n // 4 - 2):
                mesh(f"flag-{i}-{side}", "pennant", *point(7.6), 5.5, yaw)
            if i % (n // 4) == 2:
                mesh(f"lamp-{i}-{side}", "lights", *point(10), 10, yaw + side * 90)
            if i in [1, 5, n-3, n//2, n//2 + 5] and (side < 0 or i < 7):
                mesh(f"seats-{i}-{side}", "stands", *point(14.9), 17.2, yaw + side * 90)
            elif min(i, n-i) > 7:
                obj, scale = rng.choice([("cactus_01", 3.5), ("bush_01", 2.1),
                                         ("rock_05", 2.2), ("desert_tree_02", 4.1)])
                mesh(f"detail-{i}-{side}", obj, *point(rng.uniform(9, 14)),
                     scale * rng.uniform(.76, 1.4), rng.uniform(0, 360), -.16)
            if i % 3 == 1:
                offset = rng.uniform(22, 34)
                tx, tz = point(offset)
                # Keep scenery clear of the return lane through the chicane.
                if min(hypot(tx - px, tz - pz) for px, pz in route) > 18:
                    obj, scale = rng.choice([("cliff_01", 19), ("boulder_01", 9), ("dune_02", 27)])
                    mesh(f"mesa-{i}-{side}", obj, tx, tz, scale * rng.uniform(.70, 1.34),
                         rng.uniform(0, 360), -1.4)
        if i % (n // 4) == 0:
            sector = i // (n // 4)
            arch = ("gate-black", "gate-red", "gate-blue", "gate-red")[sector]
            angle = heading(i)
            mesh(f"arch-{sector}", arch, x, z, 15.2, degrees(angle))
            if i == 0:
                for row in range(2):
                    for col in range(20):
                        across, along = (col - 9.5) * .54, (row - .5) * .54
                        d.actor(f"chequer-{row}-{col}", [x + across * cos(angle) + along * sin(angle),
                                .067, z + across * sin(angle) - along * cos(angle)],
                                [.54, .01, .54], yaw=degrees(angle),
                                color="#f5f3ec" if (row + col) % 2 else "#171924")
    for i in range(22):
        theta = tau * i / 22
        mesh(f"peak-{i}", "mountain_02", 63 + 152 * cos(theta), 159 * sin(theta),
             rng.uniform(65, 100), rng.uniform(0, 360), -2)

    d.ui("race", "LAP   {lap}  /  2", [.026, .04, .143, .073], 25, "#ffe0a0", "#18202ef4")
    d.ui("passed", "게이트   {score}  /  8", [.171, .04, .147, .073], 20, "#e2edff", "#18202ee0")
    d.ui("pace", "{rank} 위     |     격차   {lead} m", [.724, .04, .246, .073], 21, "#ffffff", "#18202ef4")
    d.ui("turn", "{message}", [.369, .04, .262, .073], 20, "#24253a", "#ffcb6cf4")
    d.ui("speed", "{kmh}   km/h", [.776, .824, .194, .088], 30, "#ffffff", "#12182ef1")
    d.ui("boost", "SHIFT     부스트   {boost_sec} 초", [.776, .914, .194, .052], 17, "#142336", "#68eced")
    d.ui("body", "내구도    {health} / 5", [.026, .893, .158, .073], 19, "#ffdac2", "#18202eeb")

    # Pure control trace. Accumulate distance at full throttle and apply an
    # analogue steering sample every 8 ticks based on upcoming signed curvature.
    steps = [d.step(start=True)]
    distance = speed = 0
    entered = False
    while distance < n * 10_000:
        i = (distance + speed * 4) // 5000
        change = (heading(i + 1) - heading(i) + pi) % tau - pi
        steer = max(-1., min(1., change / .18)) * .71 * min(1., (speed + 12) / 440)
        steps.append(d.step(8, y=1., x=round(steer, 2)))
        for _ in range(8):
            speed = min(440, speed + 3)
            distance += speed
        if not entered and distance >= n * 5000:
            d.case("second-lap", steps.copy(), expect=["signal:lap"], score=4, health=5)
            entered = True
    d.win(steps, ["start", "signal:gate", "signal:lap", "won"])
    d.case("turbo-start", [d.step(start=True), d.step(1, y=1, dash=True), d.step(90, y=1)],
           expect=["signal:boost"], health=5)
    d.case("rail-collision", [d.step(start=True), d.step(660, x=-1, y=1)], "lost",
           ["signal:rail", "lost"], health=0)
    d.case("rival-finishes", [d.step(start=True), d.step(3030)], "lost",
           ["signal:overtaken", "lost"], score=0, health=5)
    d.shot = round((n * 1250 - 22_000) / 440 + 74)
