"""Hand-timed boss duel using two local sprite libraries."""


def build(d):
    cream, gold, clear = "#fff2d2", "#ffd58a", "#00000000"
    d.setup("저무는 섬의 서약", "소울라이크",
            "수호자의 파동을 피하고 잔광을 모아 반격하세요.",
            "A D 이동   /   J 공격   /   SPACE 회피   /   E 회복   /   R 재도전",
            accent=gold, view_height=18, health=6, background="#29142c", music="assault")

    art = "8bit pixel art/"
    d.asset("isles", art + "pixelartgamebackgrounds_windows.zip",
            "Fantasy/Fantasy 2/512 x 256/fantasy-512-x-256_full.png")
    d.asset("stone", art + "castledungeon_fantasypixelarttileset_windows.zip",
            "CastleDungeonPack/Tileset/Tileset.png", crop=(1, 0, 46, 48))
    for name, seq, frames in (
        ("ready", "idle", [0, 2, 4]), ("run", "run", [0, 2, 4, 6]),
        ("cut", "attack_A", [1, 4, 7, 8, 10, 12]), ("phase", "guard", [1]),
        ("hurt_pose", "get_hit", [2]), ("fallen", "die", [9]),
    ):
        for i, frame in enumerate(frames):
            d.asset(f"{name}{i}" if len(frames) > 1 else name, art + "valiantknightpixelartcharacter_windows.zip",
                    f"valiant_knight/style_A/PNG/{seq}/frame{frame:04}.png")
    # Mirror each frame after cropping so the guardian faces the player.
    for name, seq, row, frames in (
        ("wait", "Idle", 0, [0, 2, 4, 6]), ("stalk", "Walk", 0, [0, 2, 4, 6]),
        ("raise", "Attack", 0, [1, 2, 3, 6]), ("smash", "Attack", 1, [0, 1, 3, 6]),
        ("down", "Death", 0, [10]),
    ):
        for i, col in enumerate(frames):
            d.asset(f"{name}{i}" if len(frames) > 1 else name, art + "fantasyenemycreatures_windows.zip",
                    f"FantasyEnemyCreatures/Minotaur/FrameSheets/128x80Minotaur_{seq}.png",
                    crop=(col * 128, row * 80, 128, 80), flip=True)

    music = "SFX/battlerpgmusicpack_audio.zip"
    d.asset("assault", music, "battlerpgmusicpack/Music/BRPG_Assault_FULL_Loop.wav")
    for sound in ("Victory", "Defeat"):
        d.asset(sound.lower(), music, f"battlerpgmusicpack/Music Stingers/BRPG_{sound}_Stinger.wav")
    for key, path in (("impact", "Beasts and Animals/Beast Hit 1"), ("hurt", "Weapons and Impacts/Impact 5"),
                      ("heal", "Spells/Spell - Heal 2"), ("quake", "Spells/Spell - Thunder 1")):
        d.asset(key, "SFX/medievalfantasysfxpack_audio.zip", f"medievalfantasysfxpack/Assets/{path}.mp3")
    for key, path in (("wind", "Wind/Wind 1"), ("chime", "Shield/Shield 1")):
        d.asset(key, "SFX/magicspellssfxbundle_audio.zip", f"magicspellssfxbundle/Mono/{path}.mp3")
    for key, path in (("roar", "Orcs/Orc Growl 1"), ("omen", "Beasts/Dragon/Dragon Step 1")):
        d.asset(key, "SFX/orcsandbeastsfxpack_audio.zip", f"orcsandbeastsfxpack/Assets/Creatures/{path}.mp3")

    d.game["effects"] = [
        dict(id="ember", count=22, seed=103, lifetime=31, period=38,
             velocity=[-1, 2.5, 0], spread=[7, 6, .2], gravity=[0, -13, 0],
             size=.17, end_size=.025, color="#ffffae", end_color="#fe542300"),
        dict(id="glimmer", count=12, seed=204, lifetime=32, period=40,
             velocity=[0, 4, 0], spread=[3, 4, .2], gravity=[0, -2, 0],
             size=.135, end_size=.025, color="#befffa", end_color="#3affe600"),
    ]
    d.actor("vista", [0, 0, -16], [36, 18, 1], "isles")
    d.actor("twilight", [0, 0, -15], [36, 18, 1], color="#21132d39")
    for i in range(9):
        d.actor(f"bastion{i}", [(i - 4) * 4.4, -6.91, -4], [4.405, 4.62, 1], "stone")
    d.actor("rim", [0, -4.6, -2], [36, .06, 1], color="#ffd391")
    d.actor("dusk", [0, -7.94, -2], [36, 2.2, 1], color="#151023ef")
    d.actor("trail", [-5.65, -4.58, 0], [3.7, .58, 1], shape="sphere", color="#190d269e")
    d.actor("shade", [4.3, -4.51, 0], [6.6, .85, 1], shape="sphere", color="#190d269e")
    d.actor("guardian", [1.92, 1, 2], [17.92, 11.2, 1], "wait0")
    d.actor("hero", [-4.49, -2.08, 3], [6.32, 5.04, 1], "ready0",
            kind="player", tags=["fixed_camera"])
    d.actor("warning", [0, -3.6, 1], [32, 2, 1], color="#e1042360", tags=["hidden"])
    d.actor("edge", [0, -4.57, 4], [32, .28, 1], color="#c82d19", tags=["hidden"])
    d.actor("charge", [0, -4.57, 4.1], [1, .22, 1], color="#ffdb77", tags=["hidden"])

    # The gauges use world coordinates so their fill can be updated at the simulation tick.
    d.actor("hud", [0, 7.46, 5.7], [36, 3.08, 1], color="#180e24e7")
    for key, x, y, w, color in (("health", -14.55, 7.19, 7.4, "#f36d58"),
                                ("energy", -14.55, 6.59, 7.4, "#71d6b1"),
                                ("boss", -3.45, 6.96, 18, "#ffb655")):
        height = .39 if key == "boss" else .28
        d.actor(key + "_bed", [x + w / 2, y, 5.8], [w + .07, height + .08, 1], color="#493449")
        d.actor(key + "_bar", [x + w / 2, y, 5.9], [w, height, 1], color=color)
    for i in range(1, 6):
        d.actor(f"hp{i}", [-14.55 + i * (7.4 / 6), 7.19, 6], [.055, .3, 1], color="#301f32")
    d.actor("threshold", [5.55, 6.96, 6], [.075, .49, 1], color="#301f32")

    d.ui("gauges", "생명   {health} / 6      기력   {stamina}", [.032, .017, .261, .062], 19, cream, clear)
    d.ui("boss_hp", "잿빛 수호자     /     서약 {stage}단계                {boss}   /   200",
         [.385, .018, .57, .064], 22, cream, clear)
    d.ui("message", "{message}", [.207, .196, .586, .065], 20, gold, "#211327df")
    d.ui("axis", "A  D     이동", [.038, .898, .16, .082], 19, "#dac8db", clear)
    d.ui("attack", "J    공격    -20", [.208, .898, .164, .082], 19, "#ffe6d3", "#542d39", "strike")
    d.ui("dodge", "SPACE    회피    -26", [.386, .898, .208, .082], 19, cream, "#663531", "evade")
    d.ui("heal", "E    여명수    × {flask}", [.608, .898, .173, .082], 19, "#b6f9dc", "#23433f", "heal")
    d.ui("evades", "회피 성공   {dodges}", [.79, .898, .172, .082], 18, "#d4c3dd", clear)

    # Each entry is a press at a 60 Hz tick. Early attacks have 24 ticks of recovery.
    strikes = (60, 85, 138, 165, 192, 219, 264, 291, 318, 345, 394, 422, 484, 512, 574, 602)
    dodges = (118, 244, 370, 460, 550)

    def duel(until):
        steps = [d.step(start=True), d.step(35, x=1), d.step(23)]
        previous = 59
        for tick in sorted(strikes + dodges):
            if tick > until:
                break
            if tick > previous + 1:
                steps.append(d.step(tick - previous - 1))
            steps.append(d.step(fire=True) if tick in strikes else d.step(jump=True))
            previous = tick
        if until > previous:
            steps.append(d.step(until - previous))
        return steps

    d.win(duel(620))
    d.case("telegraph", duel(103), flags=["warning"], present=["edge", "charge"], health=6)
    d.case("counter", duel(160), flags=["evaded", "riposte"], score=38, health=6)
    d.case("second_oath", duel(355), flags=["enraged"], health=6, score=116)
    d.case("flask", [d.step(start=True), d.step(149), d.step(interact=True)], flags=["healed"], health=6)
    idle = [d.step(start=True), d.step(430)]
    d.case("unanswered", idle, phase="lost", health=0)
    d.case("renew", idle + [d.step(retry=True)], score=0, health=6)
    d.shot = 96
