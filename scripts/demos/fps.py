"""Helios Relay. Original three-wave pulse defence at a remote solar mine."""
import math

PACK = "ANIMPIC STUDIO/Poly - Mega Sci-fi Sandbox V4.zip"
ATLAS = "Polygon_Sci-FiSundboxKit.unitypackage!/Assets/Polygon - Sci-Fi Sundbox Kit/Textures/Polygon_Texture2.png"
CYAN = "#50fff3"
CORAL = "#ff6749"


def build(d):
    d.setup("헬리오스 중계소", "FPS   /   HELIOS RELAY",
            "세 편대의 드론이 중계소에 닿기 전에 펄스로 차단하세요",
            "WASD 이동    우클릭 드래그 조준    좌클릭 또는 J 펄스",
            mode="first_person", accent=CYAN, health=4, fov=56,
            background="#536493", speed=5, time_limit=60)
    for id, name in [("rig", "Drilling_rig"), ("mill", "Oil_refining_station"),
                     ("mast", "Cable_pole"), ("vault", "Container"),
                     ("pod", "Box_for_energy_cells"), ("cell", "Uranium_cell")]:
        d.asset(id, PACK, "*/SM_" + name + ".fbx", texture=ATLAS)
    for id, sfx in [("pulse", "Beam02"), ("chime", "PowerUp01"), ("next", "SciFi03"), ("alarm", "Damage01")]:
        d.asset(id, "SFX/8bitsfxpack_windows.zip", sfx + ".wav")
    d.actor("pilot", [0, 1, 8], [.55, 2, .55], kind="player")
    # A narrow observation deck. The walls are collision bounds, not part of the skyline.
    for n, (x, z, w, l) in enumerate([(0, 6, 14, .2), (0, 10, 14, .2), (-7, 8, .2, 5), (7, 8, .2, 5)]):
        d.actor(f"bound{n}", [x, 2, z], [w, 4, l], kind="solid", color="#00000000")
    d.actor("base", [0, -.39, -15], [140, .62, 132], color="#352f48")
    d.actor("moon", [19, 18, -91], [25]*3, shape="sphere", color="#ffb576", tags=["unlit"])
    for k in range(40):
        d.actor(f"star{k}", [(k * 61 % 159) - 80, 14 + (k * 31 % 45), -116],
                [.16 + .08 * (k % 3)]*3, shape="sphere", color="#adccee", tags=["unlit"])
    for k in range(13):
        d.actor(f"spark{k}", [0, 0, 0], [.1]*3, shape="sphere",
                color=CYAN if k % 2 else "#fffcc9", tags=["unlit", "hidden"])
    for k in range(38):
        x = k*3 - 56
        h = 6.5 + 4*math.sin(k*.88) + 1.65*math.cos(k*3)
        d.actor(f"skyline{k}", [x, h/2-1, -50 - k%4], [3.4, h, 7],
                color=("#524666", "#62597a", "#73607d")[k%3], tags=["unlit"])
        if k % 3 == 0:
            d.actor(f"beacon{k}", [x, h-.97, -50-k%4], [.12, .34, .12], color=CORAL, tags=["unlit"])
    for k in range(19):
        for lane in (-1, 0, 1):
            d.actor(f"deck{k}_{lane}", [lane*4.8, -.05, 10-k*2.4], [4.74, .1, 2.34],
                    color="#334158" if (k+lane)%2 == 0 else "#303d51")
        for s in (-1, 1):
            d.actor(f"mark{k}_{s}", [s*2.23, .01, 10-k*2.4], [.1, .019, 1.25],
                    color="#ec9f4b", tags=["unlit"])
    for s in (-1, 1):
        d.actor(f"strip{s}", [s*7, .02, -10], [.11, .08, 42], color=CYAN, tags=["unlit"])
        for k, (asset, x, y, z, scale) in enumerate([
            ("rig", 13, 7, -13, 14), ("mill", 16, 9, -28, 18), ("vault", 10, 1.75, -1, 5.2),
            ("mast", 7.5, 4, -6, 8), ("mast", 7.5, 4, -18, 8), ("mast", 7.5, 4, -30, 8),
            ("pod", 8.3, 1.3, 1, 2.6), ("cell", 7.6, .85, 2, 1.7),
        ]):
            d.actor(f"plant{s}_{k}", [x*s, y, z], [scale]*3, asset, yaw=90 if s > 0 else -90)
        for k in range(5):
            d.actor(f"guide{s}_{k}", [s*7.4, .65, 4-k*5], [.17, 1.3, .17], color=CYAN, tags=["unlit"])
    for lane in range(3):
        for key, dims, color, shape in [
            ("core", [1.23, 1.24, 1.05], "#3d2437", "sphere"),
            ("rim", [.91, .91, .25], "#ff274c", "sphere"),
            ("eye", [.52, .52, .28], "#fff2a9", "sphere"),
            ("left", [.63, .64, .39], "#c6492c", "box"),
            ("right", [.63, .64, .39], "#c6492c", "box"),
            ("port", [.21, .48, .13], "#ff3859", "box"),
            ("starboard", [.21, .48, .13], "#ff3859", "box"),
        ]:
            d.actor(f"bot{lane}_{key}", [(lane-1)*5, 2.6, -6], dims, color=color, shape=shape,
                    tags=["unlit"] if key in ("rim", "eye", "port", "starboard") else [])
    d.ui("hud", "HELIOS    /    편대   0{wave}  ·  03", [.027, .04, .225, .066], 19, CYAN)
    d.ui("hp", "중계소   {health} / 4", [.027, .117, .136, .054], 18, "#ffbe8c")
    d.ui("targets", "차단   {hits}  /  9         {time} 초", [.772, .04, .201, .066], 19)
    d.ui("reload", "PULSE    {charge} %", [.796, .889, .177, .064], 18, CYAN)
    d.ui("prompt", "{message}", [.29, .882, .42, .067], 20, "#ffffff", "#101529ba")
    for i, r in enumerate([(.48,.498,.012,.004), (.508,.498,.012,.004),
                           (.499,.467,.002,.02), (.499,.513,.002,.02), (.498,.497,.004,.006)]):
        d.ui(f"sight{i}", "", r, 1, CYAN, CYAN)
    d.shot = 98
    steps = [d.step(start=True)]
    turn = look = 0
    # Record a legal mouse movement and pulse at each intercept, without touching game state.
    for wave in range(1, 4):
        previous = int(wave == 1)
        for lane, age in zip([1, 0, 2], [116, 164, 207]):
            t = age/60
            angle = lane*1.3 + t*(1.4+.36*wave)
            x = (lane-1)*4.9 + math.sin(angle)*(.52+.28*wave)
            dy = .88 + math.cos(1.5*angle)*.78 + (.95 if lane == 1 else 0)
            dz = 14 - (2+.32*wave)*t + (2 if lane == 1 else 0)
            yaw = math.degrees(math.atan2(x, dz))
            pitch = math.degrees(math.atan2(dy, math.hypot(x, dz)))
            steps += [d.step(age-previous-19), d.step(18, turn=(yaw-turn)/18, look=(pitch-look)/18),
                      d.step(fire=True)]
            previous, turn, look = age, yaw, pitch
    d.win(steps, ["start", "signal:pulse", "signal:hit", "signal:wave", "signal:wave", "won"])
    d.case("leak", [d.step(start=True), d.step(800)], "lost", ["signal:leak", "lost"], health=0)
    d.case("miss", [d.step(start=True), d.step(22, x=1), d.step(fire=True, look=35)],
           expect=["signal:pulse"], score=0, health=4)
