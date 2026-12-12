def build(d):
    """Four original star maps. Only scrambled port masks enter the live board."""
    from random import Random

    d.setup("별의 회로", "논리 퍼즐",
            "네 별자리의 모든 칸에 황금별의 빛이 닿도록 회로를 완성하세요.",
            "칸을 누르면 시계 방향으로 90도 회전합니다. 보석과 십자 회로는 고정입니다.",
            accent="#7af9ee", view_height=14.4, background="#0a1023")
    for item in d.game["ui"]:
        if item["id"] in ("won_keys", "lost_keys"):
            item["text"] = "{message}"
    art = "Icon TCG/fantasyiconsmegapack_windows.zip"
    gems = "fantasyiconsmegapack/ResourcesAndCraftIcons/ResourcesAndCraftIcons_png/transparent/gems/"
    d.asset("sun", art, gems + "Amber_stone_t.png")
    d.asset("azure", art, gems + "06_royal_gem_t.PNG")
    d.asset("sapphire", art, gems + "04_large_gem_t.PNG")
    d.asset("ruby", art, gems + "gem_f_t_01.PNG")
    d.asset("compass", art, "fantasyiconsmegapack/MagicItems/MagicItems_png/transparent/artifact_08_t.PNG")
    d.asset("star", "Icon TCG/guimegapack_windows.zip", "guimegapack/SpaceDepotUI/SpaceDepotUI_png/star.png")
    sfx = "SFX/gamemusicstingersanduisfxpackpack2_audio.zip"
    d.asset("turn", sfx, "gamemusicstingersanduisfxpackpack2/UI_SFX/Misc/FA_Scale_8.wav")
    d.asset("resonate", sfx, "gamemusicstingersanduisfxpackpack2/UI_SFX/Misc/FA_Scale_9.wav")

    # Author each constellation as undirected paths plus the number of clockwise
    # taps needed to undo each scramble. Keep the replay separate from simulation.
    layouts = [
        ([[0, 1, 2, 3, 7, 11, 15, 14, 13, 12], [1, 5, 4, 8], [5, 6, 10, 9]],
         {3: 1, 4: 2, 6: 1, 11: 1, 13: 1}),
        ([[0, 4, 5, 6, 2, 1], [6, 7, 3], [6, 10, 11, 15], [10, 14, 13, 9, 8, 12]],
         {4: 1, 2: 2, 7: 1, 9: 2, 10: 1, 11: 2, 14: 1}),
        ([[0, 1, 5, 9, 10, 6, 7, 3, 2], [5, 4, 8, 12, 13], [10, 14, 15, 11]],
         {1: 2, 3: 1, 4: 2, 5: 1, 6: 2, 7: 2, 8: 1, 10: 1, 14: 2}),
        ([[0, 4, 8, 9, 5, 1, 2, 6, 7, 3], [9, 13, 12], [13, 14, 10, 11, 15]],
         {1: 3, 2: 2, 4: 1, 5: 1, 6: 2, 7: 1, 8: 1, 9: 2, 10: 2, 11: 2, 13: 1, 14: 1}),
    ]
    masks = []
    for paths, taps in layouts:
        ports = [0] * 16
        for path in paths:
            for u, v in zip(path, path[1:]):
                bit = [-4, 1, 4, -1].index(v - u)
                assert abs(u % 4 - v % 4) + abs(u // 4 - v // 4) == 1
                ports[u] |= 1 << bit
                ports[v] |= 1 << ((bit + 2) % 4)
        assert all(ports) and sum(mask.bit_count() for mask in ports) == 30
        for i, n in taps.items():
            assert ports[i].bit_count() in (2, 3)
            ports[i] = ((ports[i] >> n) | (ports[i] << (4 - n))) & 15
        masks.append(ports)

    clear, cyan, dull, pink = "#00000000", "#67f7eb", "#637598", "#f5ce94"

    def shape(name, x, y, w, h, z, color="#ffffff", asset="", hide=False, tags=(), **extra):
        d.actor(name, [(x - 640) / 50, (360 - y) / 50, z], [w / 50, h / 50, 1], asset,
                color=color, tags=list(tags) + (["hidden"] if hide else []), **extra)

    def hud(name, text, x, y, w, h, font=18, fg="#f5f5ff", bg=clear, action=""):
        d.ui(name, text, [x / 1280, y / 720, w / 1280, h / 720], font, fg, bg, action)

    shape("camera", 640, 360, 1, 1, -15, clear, kind="player")
    # A field of tiny stars surrounds a brass astrolabe.
    rng = Random(117)
    for i in range(116):
        x, y = rng.randrange(1280), rng.randrange(720)
        if 505 < x < 1155 or (63 < x < 452 and (y < 54 or y > 267)):
            continue
        s = rng.choice([1.5, 2, 2, 3, 4])
        shape(f"dust-{i}", x, y, s, s, -16, rng.choice(["#a1adfaac", "#54a6b28a", "#ffe9c8c9"]),
              yaw=45)
    for n, (x, y) in enumerate([(75, 68), (463, 215), (1171, 578), (1214, 92), (342, 617)]):
        shape(f"spark-{n}", x, y, 15, 15, -13, asset="star")
    for i, r in enumerate([198, 194, 172, 168]):
        shape(f"orbit-{i}", 257, 168, r, r, -12 + i, ["#345271", "#0c1530", "#584858", "#101631"][i],
              shape="sphere")
    shape("orbital", 257, 168, 169, 169, -6, asset="compass")
    shape("heart", 257, 168, 65, 65, -4, asset="sun")
    hud("eyebrow", "A S T R A L      /      C I R C U I T", 33, 20, 448, 34, 16, pink)
    hud("name", "별의 회로", 38, 273, 438, 62, 44)
    hud("stage", "별자리    0{stage}    /    04", 59, 336, 396, 40, 20, cyan)
    for i in range(1, 5):
        x = 257 + (i - 2.5) * 45
        shape(f"slot-{i}", x, 391, 14, 14, -5, "#445671", yaw=45)
        shape(f"dial-{i}", x, 391, 14, 14, -3, pink, hide=i != 1, yaw=45)
    shape("separator", 257, 463, 1.5, 79, -6, "#40486a")
    hud("remaining", "남은 회전", 55, 419, 196, 33, 17, "#a3b3d6")
    hud("rotations", "{moves}", 55, 450, 196, 60, 38, pink)
    hud("lights", "빛이 닿은 칸", 263, 419, 196, 33, 17, "#a3b3d6")
    hud("power", "{powered} / 16", 263, 450, 196, 60, 36, cyan)
    hud("reset", "이 별자리 초기화", 77, 530, 360, 49, 19, "#c9d9fb", "#223150", "reset")
    shape("next-light", 257, 620, 354, 49, -4, "#177871", hide=True)
    hud("next", "다음 별자리      E", 77, 593, 360, 54, 20, cyan, "#17345474", "next")
    hud("score", "기록    {score}", 77, 662, 360, 32, 17, "#a6b7d6")

    # Each tile has four independently addressable half-edges. A reciprocal pair
    # joins continuously across the gap, while a broken link ends on the border.
    ox, oy, pitch = 835, 360, 144
    for n, (size, color) in enumerate([(612, "#344064"), (608, "#0c1225"), (588, "#2e4673"), (585, "#090e21")]):
        shape(f"frame-{n}", ox, oy, size, size, -12 + n, color)
    for i, (dx, dy) in enumerate([(-1, -1), (-1, 1), (1, 1), (1, -1)]):
        shape(f"corner-{i}", ox + dx * 301, oy + dy * 301, 14, 14, -7, pink, yaw=45)
    for i, initial in enumerate(masks[0]):
        x, y = ox + (i % 4 - 1.5) * pitch, oy + (i // 4 - 1.5) * pitch
        shape(f"tile-{i}", x, y, pitch - 7, pitch - 7, -6, "#182339")
        shape(f"socket-{i}", x, y, 68, 68, -4, "#273859", yaw=45)
        shape(f"well-{i}", x, y, 65, 65, -3, "#102135", yaw=45)
        for side, (dx, dy) in enumerate([(0, -1), (1, 0), (0, 1), (-1, 0)]):
            shape(f"arm-{i}-{side}", x + 36 * dx, y + 36 * dy, 72 if dx else 11, 72 if dy else 11,
                  -2, dull, hide=not initial & (1 << side))
        shape(f"aura-{i}", x, y, 81, 81, -1, "#5dfade33", hide=i != 0, shape="sphere")
        shape(f"node-{i}", x, y, 34, 34, 0, dull, shape="sphere",
              tags=[f"circuit-{n}-{mask[i]}" for n, mask in enumerate(masks, 1)])
        shape(f"core-{i}", x, y, 17, 17, 1, "#071324", shape="sphere")
        shape(f"gem-{i}", x, y, 79, 79, 2,
              asset="sun" if not i else ("azure", "sapphire", "ruby")[i % 3],
              hide=initial.bit_count() != 1)
        hud(f"tap-{i}", "", x - 70, y - 70, 140, 140, action=f"turn-{i}")
    hud("instructions", "칸 클릭    /    시계 방향 90° 회전        ·        보석과 십자는 고정", 525, 9, 620, 36,
        17, "#c9d9fb")
    hud("hint", "{message}", 512, 672, 646, 40, 20, cyan)

    steps = [d.step(start=True), d.step(21)]
    for stage, (_, turns) in enumerate(layouts, 1):
        if stage > 1:
            steps.extend([d.step(button="next"), d.step(18)])
        for tile, times in turns.items():
            for _ in range(times):
                steps.extend([d.step(button=f"turn-{tile}"), d.step(10)])
        steps.append(d.step(35))
        if stage == 1:
            d.shot = sum(s["ticks"] for s in steps) - 9
            d.case("first-light", steps.copy(), score=135, flags=["aligned-1"],
                   present=["aura-15", "next-light", "dial-1"])
            d.case("new-map", steps + [d.step(button="next")], score=135, flags=["aligned-1"],
                   present=["dial-2"], absent=["next-light"])
    d.win(steps, ["start", "button:turn-3", "button:next", "button:next", "button:next", "won"])
    d.case("out-of-turns", [d.step(start=True), d.step(13, button="turn-3")],
           phase="lost", score=0, absent=["next-light"])
    d.case("reset-board", [d.step(start=True), d.step(button="turn-3"), d.step(button="reset")],
           score=0, present=["arm-3-1"], absent=["arm-3-3"])
    d.case("locked-source", [d.step(start=True), d.step(13, button="turn-0")],
           score=0, present=["gem-0", "arm-0-1"], absent=["arm-0-2"])
