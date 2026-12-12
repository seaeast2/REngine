"""Tiny RPG Dungeon art and 8-bit loops. The seeded route is a real one-turn-at-a-time run."""


def build(d):
    gold, ink, rose = "#ffd88d", "#171129", "#ff928b"
    d.setup("등불 아래 세 계단", "턴제 로그라이크",
            "열쇠로 계단을 여세요. 세 층을 지나면 새벽입니다.",
            "WASD 이동·접촉 공격  /  E 대기  /  SPACE 파동  /  상자에서 선택",
            accent=gold, background="#100d1c", view_height=18, health=9, music="depths")

    pack = "8bit pixel art/tinyrpgdungeon_windows.zip"
    base = "tiny-RPG-dungeon-files/PNG/"
    for key, name in (("wall", "block"), ("chest", "chest-closed"), ("light", "lamp"),
                      ("closed", "big-stairs-closed"), ("stairs", "big-stairs-down")):
        d.asset(key, pack, f"{base}environment/objects-sliced/{name}.png")
    for key, y in (("slate", 96), ("brick", 80)):
        d.asset(key, pack, base + "environment/tileset.png", crop=(80, y, 16, 16))
    for key, frame in (("idle", 1), ("walk", 3)):
        d.asset(key, pack, f"{base}sprites/hero-female/walk/front-walk/hero-female-front-walk-{frame}.png")
    d.asset("swing", pack, base + "sprites/hero-female/attack/side-attack/hero-female-side-attack-2.png")
    for mob in ("slime", "skull"):
        for frame in range(1, 5):
            d.asset(f"{mob}{frame}", pack, f"{base}sprites/enemies/{mob}/{mob}-{frame}.png")
    for frame in (1, 2):
        d.asset(f"key{frame}", pack, f"{base}sprites/misc/key/key-{frame}.png")
    for key, name in (("spell", "PowerUp02"), ("loot", "PowerUp01"), ("hit", "Slash02"),
                      ("hurt", "Damage02"), ("next", "UI06"), ("ask", "UI01"), ("gone", "Death02")):
        d.asset(key, "SFX/8bitsfxpack_windows.zip", name + ".wav")
    d.asset("depths", "SFX/musicloopsfor8bitgames_windows.zip", "OGG/In The Depths Of The Cave 120 BPM.ogg")
    d.rule("lost", [{"op": "sound", "id": "gone"}])

    def tile(cell, z=0):
        return [-13.8 + 2 * (cell % 11), -6 + 2 * (cell // 11), z]

    d.actor("gilt", [-3.8, 0, -3], [22.4, 14.4, 1], color="#be805c")
    d.actor("grout", [-3.8, 0, -2], [22.3, 14.3, 1], color="#311d3e")
    d.actor("ledger", [11.6, 0, -3], [7.12, 16.76, 1], color=ink)
    d.actor("ledger_seam", [8.04, 0, -2], [.055, 16.76, 1], color="#67405a")
    for cell in range(77):
        asset = "slate" if cell % 2 else "brick"
        d.actor(f"tile{cell}", tile(cell), [1.97, 1.97, 1], asset)
    for i, (x, y) in enumerate(((-15, 7.05), (7.4, 7.05), (-15, -7.05), (7.4, -7.05))):
        d.actor(f"glow{i}", [x, y, .2], [2.05, 2.05, 1], color="#fd97682a", shape="sphere")
        d.actor(f"lamp{i}", [x, y, .3], [1, 1.625, 1], "light")

    d.actor("gate", tile(43, 1), [2, 2, 1], "closed")
    d.actor("chest", tile(35, 2), [1.75, 1.75, 1], "chest")
    d.actor("key", tile(61, 2), [1.5, 1.2, 1], "key1")
    d.actor("hero", tile(33, 4), [3.2, 3.2, 1], "idle", kind="player", tags=["fixed_camera"])
    d.actor("marker", tile(33, 1), [1.84, 1.12, 1], shape="sphere", color="#ffe483be")
    d.actor("aura", tile(33, 3.5), [1, 1, 1], shape="sphere", color="#7cfff600")
    for i, cell in enumerate((59, 52, 74, 65, 75, 4)):
        size = [1.3, 2.19, 1] if i % 2 else [1.56, 1.46, 1]
        d.actor(f"foe{i}", tile(cell, 3), size, "skull1" if i % 2 else "slime1")
        d.actor(f"bar{i}", tile(cell, 3.1), [.7, .095, 1], color="#ff7878")

    clear = "#00000000"
    d.ui("floor", "지하 {floor}층    /    3", [.06, .018, .17, .062], 26, gold, clear)
    d.ui("turn", "TURN    {turn}", [.277, .018, .18, .062], 19, "#d8c2d8", clear)
    d.ui("score", "{score}  점", [.526, .018, .17, .062], 21, gold, clear)
    d.ui("message", "{message}", [.055, .914, .65, .066], 20, "#fff3d5", clear)

    def row(key, text, top, color, bg=clear, font=20, height=.062, action=""):
        d.ui(key, text, [.768, top, .19, height], font, color, bg, action)

    row("book", "탐험 수첩", .054, gold, font=26)
    row("health", "생명     {health}  /  9", .15, rose, "#37213a", 22)
    row("power", "힘     {power}         파동     {pulse}", .225, "#a8f2db", "#262036")
    row("keys", "황금 열쇠     {keys}  /  1", .30, gold, "#31223d")
    row("take", "WASD   이동 · 접촉 공격", .408, "#e5dbee", font=18)
    row("auto", "내가 움직이면 적도 이동", .458, "#c2aacc", font=16)
    row("slow", "슬라임은 두 턴에 한 칸", .502, "#c2aacc", font=16)
    row("usage", "파동은 인접 피해 + 기절", .546, "#c2aacc", font=16)
    row("hint", "상자에서는 하나만 선택", .632, gold, font=18)
    row("wait", "E    대기  /  상자 회복", .714, "#ffdad3", "#68324d", 18, .081, "wait")
    row("pulse", "SPACE   파동  /  힘 +2", .81, "#b9ffed", "#18554c", 18, .081, "pulse")
    row("reroll", "R    새 던전", .902, "#bb9ec5", font=16)

    # Starting immediately gives seed zero. A retry derives a new seed from the global tick.
    def walk(n=1, **axis):
        return [op for _ in range(n) for op in (d.step(**axis), d.step(13))]

    start = [d.step(start=True)]
    choose = start + walk(2, x=1)
    d.case("open_chest", choose, flags=["choosing"], present=["chest", "key"])
    d.case("choose_health", choose + [d.step(button="wait")], health=9,
           flags=["restored"], absent=["chest"])
    d.case("cast", start + [d.step(10, interact=True), d.step(jump=True)], health=7, score=60,
           absent=["foe0", "foe1"], present=["foe2", "foe3"])
    steps = start.copy()
    for floor, direction in enumerate((1, -1, 1), start=1):
        steps += walk(2, x=1)
        steps += [d.step(18), d.step(interact=True) if floor == 3 else d.step(jump=True)]
        steps += walk(2, x=1) + walk(2, y=direction) + walk(4, x=1)
        steps += walk(2, y=-direction) + walk(2, x=1)
        if floor == 1:
            d.case("descend", steps.copy(), flags=["key1", "floor2", "empowered"],
                   present=["chest", "key"], score=360, health=7)
    d.win(steps)
    fail = start + [d.step(50, interact=True)]
    d.case("ambush", fail, phase="lost", health=0)
    d.case("new_dungeon", fail + [d.step(retry=True)], health=9, score=0,
           flags=["floor1"], present=["chest", "key"])
    d.shot = 59
