def build(d):
    """Eight tides, three independent breakwaters, one construction order per day."""
    d.setup("풍등 군도", "전략 시뮬레이션",
            "여덟 밤 동안 세 섬을 지키며 귀항할 선단을 위해 등대 세 곳을 켜세요.",
            "섬을 눌러 보수하거나 오른쪽 명령을 선택하세요. 한 번에 하루가 갑니다.",
            accent="#ffda80", view_height=14.4, background="#3b437d")
    for item in d.game["ui"]:
        if item["id"] in ("won_keys", "lost_keys"):
            item["text"] = "{message}"

    art = "8bit pixel art/worldmappixelarttileset_windows.zip"
    icons = "Icon TCG/fantasyiconsmegapack_windows.zip"
    resource = "fantasyiconsmegapack/ResourcesAndCraftIcons/ResourcesAndCraftIcons_png/transparent/"
    for name, path in {
        "sea": "ocean", "land": "terrain_center",
        "nw": "terrain/terrain_corner_northwest_f1", "ne": "terrain/terrain_corner_northeast_f1",
        "sw": "terrain/terrain_corner_southwest_f1", "se": "terrain/terrain_corner_southeast_f1",
        "n": "terrain/terrain_edge_north_A_f1", "s": "terrain/terrain_edge_south_A_f1",
        "e": "terrain/terrain_edge_east_A_f1", "w": "terrain/terrain_edge_west_A_f1",
        "oak": "objects/tree_D", "pine": "objects/tree_A", "fir": "objects/tree_B",
        "castle": "objects/castle", "town": "objects/town_D", "hut": "objects/town_B",
        "peak": "mountains/mountain_medium", "ridge": "mountains/mountain_small",
        "wharf": "objects/bridge_horizontal", "grove": "terrain/grass_center_A_f1",
    }.items():
        d.asset(name, art, "world_map/pieces/" + path + ".png")
    d.asset("timber", icons, resource + "wood/wd_t_01.PNG")
    d.asset("rock", icons, resource + "stone/ore_01_n_t.PNG")
    d.asset("flame", icons, resource + "gems/Amber_stone_t.png")
    d.asset("lantern", "Icon TCG/magicbadges_windows.zip", "magicbadges/MagicBadges_png/09.png")
    d.asset("build", "SFX/8bitsfxpack_windows.zip", "UI02.wav")
    d.asset("chime", "SFX/8bitsfxpack_windows.zip", "PowerUp01.wav")

    def art_at(name, x, y, w, h, z, asset="", color="#ffffff", hide=False, **fields):
        return d.actor(name, [(x - 640) / 50, (360 - y) / 50, z], [w / 50, h / 50, 1],
                       asset, color=color, tags=["hidden"] if hide else [], **fields)

    clear, ink, cream, gold, mint = "#00000000", "#10283c", "#f9efd5", "#ffdb86", "#8af0c7"

    def hud(name, text, x, y, w, h, font=18, fg=cream, bg=clear, action=""):
        d.ui(name, text, [x / 1280, y / 720, w / 1280, h / 720], font, fg, bg, action)

    art_at("camera", 640, 360, 1, 1, 0, color=clear, kind="player")
    art_at("ocean", 640, 360, 1280, 720, -25, "sea")
    # Dotted shipping lanes and wavelets run below the coast tiles.
    islands = [(222, 224), (658, 224), (440, 482)]
    for edge, (x, y) in enumerate(islands):
        x1, y1 = islands[(edge + 1) % 3]
        for i in range(1, 20):
            art_at(f"lane-{edge}-{i}", x + (x1 - x) * i / 20, y + (y1 - y) * i / 20,
                   5, 5, -23, color="#b7d6f1a9", shape="sphere")
    for i in range(54):
        x, y = (i * 137) % 859 + 8, (i * 233) % 554 + 93
        art_at(f"foam-{i}", x, y, 8 + (i % 4) * 4, 2, -24, color="#92dcfb48")

    # Assemble the tiles using the original asymmetrical shoreline insets.
    for i, (x, y) in enumerate(islands):
        prefix = f"isle-{i}"
        for r, (dy, h) in enumerate([(-64, 64), (0, 64), (80, 96)]):
            for c, (dx, w) in enumerate([(-128, 96), (0, 160), (128, 96)]):
                key = (("nw", "n", "ne"), ("w", "land", "e"), ("sw", "s", "se"))[r][c]
                nx, ny = (5 if key in ("n", "s") else 1), (2 if key in ("w", "e") else 1)
                for a in range(nx):
                    for b in range(ny):
                        art_at(f"{prefix}-{r}-{c}-{a}-{b}", x + dx + (a + 0.5 - nx / 2) * w / nx,
                               y + dy + (b + 0.5 - ny / 2) * h / ny,
                               w / nx + 0.4, h / ny + 0.4, -18, key)
        for n, dx in enumerate([-85, -58, 67, 92]):
            art_at(f"{prefix}-grass-{n}", x + dx, y + (n % 2) * 28 - 13, 30, 30, -12, "grove")
        art_at(f"wall-{i}", x + 115, y + 14, 60, 64, -4, "wharf", hide=True)
        art_at(f"beacon-{i}", x + 100, y - 64, 58, 58, 1, "lantern", hide=True)
        art_at(f"danger-{i}", x, y - 95, 35, 35, 2, color="#ff624f", hide=i != 0, yaw=45)
        for j in range(1, 5):
            px = x - 51 + (j - 1) * 34
            art_at(f"base-{i}-{j}", px, y + 71, 34, 14, 2, color="#192739")
            art_at(f"life-{i}-{j}", px, y + 71, 29, 9, 3, color=mint, hide=j > 3)
        label = ["솔바람섬", "은돌섬", "초승섬"][i]
        life = ["pine", "rock", "port"][i]
        hud(f"repair-{i}", "", x - 165, y - 81, 330, 206, bg=clear, action=f"brace-{i}")
        hud(f"district-{i}", f"{label}   {{{life}}} / 4     + 보수", x - 112, y + 84, 224, 40,
            18, cream, "#11233b", f"brace-{i}")

    for row, count in enumerate([5, 6, 5]):
        for c in range(count):
            x = 222 + 35 * (c - (count - 1) / 2)
            art_at(f"tree-{row}-{c}", x, 184 + 26 * row, 44, 44, -11 + row,
                   ("pine", "fir", "oak")[(row + c) % 3])
    art_at("timber-town", 208, 246, 100, 34, -5, "town")
    art_at("mill", 287, 229, 78, 39, -3, "hut", hide=True)
    art_at("massif", 650, 192, 226, 129, -9, "peak")
    art_at("foothills", 703, 223, 145, 58, -8, "ridge")
    art_at("miners", 610, 245, 90, 30, -6, "town")
    art_at("pit", 706, 245, 72, 36, -5, "hut", hide=True)
    art_at("haven", 435, 462, 252, 126, -6, "castle")
    art_at("harbor", 492, 508, 92, 31, -4, "town")
    art_at("port-trees", 353, 493, 48, 48, -4, "fir")

    # Forecast ribbon. The active day is shown before applying the order.
    art_at("header", 440, 39, 880, 78, 4, color="#12253e")
    art_at("header-line", 440, 78, 880, 2, 5, color="#7793ab")
    art_at("crest", 46, 40, 59, 59, 6, "lantern")
    hud("name", "풍등 군도", 77, 6, 140, 42, 27, gold)
    hud("date", "제 {day} 일  /  8일", 75, 44, 145, 26, 16, mint)
    hud("warnings", "파도 예보", 226, 10, 104, 28, 16, cream)
    hud("damage", "오늘  -{wave}", 226, 38, 104, 29, 18, "#ff9c85")
    for n, tide in enumerate(["솔 -1", "은돌 -1", "초승 -1", "솔 -2", "은돌 -2", "초승 -2", "초승 -1", "솔 -1"], 1):
        x = 373 + (n - 1) * 66
        art_at(f"forecast-{n}", x, 39, 60, 50, 5, color="#213952")
        art_at(f"night-{n}", x, 39, 60, 50, 6, color="#a54341", hide=n != 1)
        hud(f"forecast-text-{n}", tide, x - 30, 14, 60, 50, 15)
    hud("news", "{message}", 26, 644, 828, 52, 18, cream, "#10243de8")

    # Supply ledger and orders. Each button is one full turn, including production.
    art_at("ledger", 1080, 360, 400, 720, 4, color="#101f35")
    art_at("trim", 880, 360, 3, 720, 5, color="#b99968")
    hud("ledger-title", "군도 관리소", 904, 15, 352, 43, 28, gold)
    hud("goal", "8일간 섬을 지키고 등대 3곳 점등", 898, 61, 364, 29, 19)
    for i, (row, icon, value, gain) in enumerate([
        ("목재", "timber", "wood", "logs"), ("석재", "rock", "stone", "ore"),
        ("등대", "flame", "lights", None),
    ]):
        y = 113 + i * 51
        art_at(f"resource-{i}", 935, y + 16, 43, 43, 6, icon)
        hud(f"unit-{i}", row, 963, y, 65, 34, 19)
        hud(f"stock-{i}", "{" + value + "}", 1034, y, 66, 34, 26, gold)
        hud(f"gain-{i}", f"매일 +{{{gain}}}" if gain else "목표  3", 1118, y, 116, 34, 17, mint, "#203d4d")
    art_at("divider", 1080, 267, 348, 1, 5, color="#3e5367")
    hud("build-label", "오늘의 명령   /   한 가지 선택", 899, 276, 362, 40, 18, "#bed6de")
    for i, (action, label, info, color) in enumerate([
        ("light", "등대 점등", "목재 4  ·  석재 4", "#835536"),
        ("sawmill", "제재소", "석재 2   →   목재 +2 / 일", "#225049"),
        ("quarry", "채석장", "목재 2   →   석재 +2 / 일", "#225049"),
        ("trade", "보급선", "목재 +2  ·  석재 +2", "#274467"),
    ]):
        y = 324 + 61 * i
        hud(f"order-{action}", "", 905, y, 350, 52, bg=color, action=action)
        hud(f"action-{action}", label, 912, y, 116, 52, 19, gold if not i else cream)
        hud(f"cost-{action}", info, 1023, y, 225, 52, 16, cream)
    art_at("divider2", 1080, 577, 348, 1, 5, color="#3e5367")
    hud("breakwater", "섬 클릭   /   방파제 보수", 904, 592, 352, 31, 19, mint)
    hud("brace-cost", "목재 1  ·  석재 1   →   내구도 +2", 900, 631, 360, 30, 17)
    hud("loss", "한 섬이라도 내구도 0이 되면 실패", 900, 667, 360, 30, 16, "#ffab94")

    def plan(orders):
        steps = [d.step(start=True), d.step(20)]
        for action in orders:
            steps.extend([d.step(button=action), d.step(33)])
        return steps

    protect = ["brace-0", "brace-1", "brace-2"]
    win = ["sawmill", "quarry", "light", *protect, "light", "light"]
    d.win(plan(win), ["start", "button:sawmill", "button:quarry", "button:light", "won"])
    d.shot = 238
    d.case("shipyards", plan(win[:3]), score=130, health=2,
           present=["mill", "pit", "beacon-0", "danger-0"], absent=["beacon-1"])
    d.case("storm", plan(["trade"] * 4), phase="lost", health=0, score=40)
    d.case("too-dark", plan(["trade"] * 3 + protect + ["trade"] * 2), phase="lost", health=1)
    d.case("supply-route", plan(["trade", "light", "trade", *protect, "light", "light"]),
           phase="won", score=400, health=1)
    d.case("short-on-supplies", plan(["light", "light"]), score=110, health=2,
           present=["danger-1", "beacon-0"], absent=["beacon-1"])
