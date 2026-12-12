"""A two-way pixel-art traversal, authored in world units at 60 Hz."""


def build(d):
    speed = 6.4
    d.setup("별이 잠든 숲", "2D  플랫포머",
            "별 8개를 모아 숲의 문을 여세요. 긴 틈은 공중 돌진으로 건너세요.",
            "A D  이동     SPACE  점프     SHIFT  공중 돌진     R  다시 시작",
            mode="platformer", accent="#f7da7b", background="#5384bc",
            view_height=10, health=4, speed=speed, time_limit=95, stream_radius=14)
    forest = "8bit pixel art/fantasyforestpixelarttileset_windows.zip"
    extras = "8bit pixel art/pixelartgamekit_windows.zip"
    base = "Pixelantasy/1. Standard Size/"
    items = "8bit pixel art/gamecollectablepackpixelart_windows.zip"
    sfx = "SFX/prosoundcollection_audio.zip"
    retro = "SFX/8bitretrogamesfx_windows.zip"
    d.game["music"] = d.asset("hike", "SFX/musicloopsfor8bitgames_windows.zip",
                               "OGG/Catch the mystery 120 BPM.ogg")
    d.asset("leap", retro, "*Retro_8-Bit_Game-Jump_Lift_TakeOff_03.wav")
    d.asset("hurt", retro, "*Retro_8-Bit_Game-Hit_Hurt_Fall_Drop_02.wav")
    d.asset("chime", sfx, "*collect_item_sparkle_pop_03.wav")
    d.asset("clear", sfx, "*jingle_chime_09_positive.wav")
    d.asset("gust", sfx, "*fan_spin_whoosh_04.wav")

    def art(key, sprite, crop=None, flip=False):
        d.asset(key, forest, f"FantasyForestNA/{sprite}.png", crop=crop, flip=flip)

    # Sprite strips. Keep collision sizes independent of scarf and pose.
    for name, sheet, count in [("run", "Run", 8), ("idle", "Idle", 6),
                               ("rise", "Jump", 2), ("fall", "Fall", 2)]:
        for i in range(count):
            for flip in (False, True):
                art(f"{name}-{i}" + ("-left" if flip else ""),
                    f"CharacterSprites/CharacterNoSword/Character{sheet}NoSword",
                    (32 * i + 3, 4, 26, 28), flip)
    for i in range(6):
        art(f"blob-{i}", "Slime/Slime", (32 * i + 2, 16, 28, 16))
    for i in range(8):
        d.asset(f"shine-{i}", items, "Collectables/SpriteSheets/Items_Star.png",
                crop=(16 * i, 0, 16, 16))
    for i in range(6):
        art(f"tree-{i}", "Decorations/Trees", (80 * i, 0, 80, 112))
    for i in range(3):
        for j in range(3):
            art(f"bank-{i}-{j}", "Tiles/Tileset", (16 * i, 16 * j, 16, 16))
    for i in range(4):
        art(f"grass-{i}", "Tiles/Tileset", (64 + i * 16, 32, 16, 16))
    art("rocks", "Decorations/RocksAndSign", (0, 0, 58, 32))
    art("marker", "Decorations/RocksAndSign", (145, 0, 47, 32))
    d.asset("spikes", extras, base + "5. Extras/PNG/Spikes_004.png", crop=(3, 16, 26, 13))
    d.asset("dash-sign", extras, base + "5. Extras/PNG/road-sign-right.png", crop=(7, 4, 16, 24))
    d.asset("door", extras, base + "3. Tile Sets/003/tiles_003.png", crop=(32, 28, 72, 68))

    # The platform mechanic scrolls the two strips per layer continuously.
    art("sky", "ParallaxBG/bg")
    d.actor("sky", [0, 0.675, -20], [20, 12, 1], "sky")
    for i, (key, filename) in enumerate([("clouds", "clouds"), ("far", "parallaxFar"),
                                         ("pines", "parallaxNear")]):
        art(key, f"ParallaxBG/bg_{filename}")
        for strip in range(2):
            d.actor(f"{key}-{strip}", [20 * strip, 1.47, -18 + i], [20.01, 12, 1], key)

    clear = "#00000000"
    d.actor("hero", [0, 0.675, 2], [.64, 1.35, 1], kind="player", color=clear)
    d.actor("runner", [0, .755, 3], [1.4, 1.51, 1], "idle-0")
    d.actor("trail", [0, .755, 2], [1.4, 1.51, 1], "idle-0", color="#b6ffff7f", tags=["hidden"])

    # Each island specifies width, elevation, gap AFTER the island and hazard.
    # Wide gaps are marked with a bright arrow. Later ones require a dash.
    islands = [
        (7, 0, 1.9, ""), (5, .6, 2.0, "spike"), (6, 1.3, 2.2, "slime"),
        (5, .5, 3.1, ""), (6, .5, 4.3, "spike"), (6, 0, 1.8, "slime"),
        (5, .75, 2.5, ""), (6, 1.5, 3.7, "spike"), (6, 2.1, 2.7, "slime"),
        (5, 1.3, 4.6, ""), (6, 1.3, 2.9, "spike"), (6, .5, 3.6, "slime"),
        (6, 1.3, 2.2, "spike"), (5, 1.9, 4.8, ""), (6, 1.1, 2.8, "slime"),
        (7, .4, 0, ""),
    ]
    left = -3.
    steps = [d.step(start=True)]
    ticks = 1
    # Distance in ordinary movement ticks, including extra dash travel.
    travel = 0
    for i, (width, top, gap, danger) in enumerate(islands):
        right = left + width
        zone = f"ledge-{i}"

        def prop(key, x, y, z, w, h, image="", **fields):
            d.actor(f"{key}-{i}", [x, y, z], [w, h, 1], image, zone=zone, **fields)

        prop("land", left + width / 2, top - 2.5, -4, width, 5, kind="solid", color=clear)
        for col in range(width):
            side = 0 if col == 0 else 2 if col == width - 1 else 1
            for row in range(5):
                layer = 0 if row == 0 else 2 if row == 4 else 1
                prop(f"tile-{col}-{row}", left + col + .5, top - row - .5,
                     -1, 1.008, 1.008, f"bank-{side}-{layer}")
            if col not in (0, width - 1):
                prop(f"tuft-{col}", left + col + .5, top + .5, -2,
                     1, 1, f"grass-{(col + 3 * i) % 4}")
        height = 4.3 + (i % 3) * .6
        prop("tree", left + .8, top + height / 2, -6, height * 5 / 7, height, f"tree-{i % 6}")
        if i % 3 != 1:
            prop("small", left + 2, top + 1.58, -7, 2.26, 3.16, f"tree-{(i + 3) % 6}")
        if i % 3 == 0:
            prop("rock", left + 1.25, top + .58, -3, 2.1, 1.16, "rocks")
        if gap > 3.5:
            prop("launch", right - 1.7, top + .825, -2.5, 1.1, 1.65, "dash-sign")
        elif i in (0, 3, 8):
            prop("sign", right - 1.45, top + .55, -2.5, 1.62, 1.1, "marker")

        prop("rest", left + width / 2, top + .675, 0, 1.25, 1.35, color=clear)
        if i in (1, 3, 4, 6, 8, 10, 12, 14):
            prop("star", left + width / 2, top + 1.22, 1, 1.05, 1.05, "shine-0", kind="goal")
        if danger == "spike":
            prop("thorns", right - .4, top + .18, .6, .76, .38, "spikes", kind="hazard")
        elif danger == "slime":
            prop("slime", right - .32, top + .22, .6, .80, .46, "blob-0", kind="hazard",
                 speed=.54, path=[[right - .73, top + .22, .6]])
        if not gap:
            d.actor("portal", [right - 2., top + 1.39, -.5], [2.94, 2.78, 1], "door", kind="exit")
            steps.append(d.step(93, x=1))
            break

        launch = right - {"spike": 1.55, "slime": 1.85, "": .78}[danger]
        run = round(launch * 60 / speed) - travel
        assert run > 0
        steps += [d.step(run, x=1), d.step(jump=True, x=1)]
        ticks += run + 1
        travel += run + 1
        if gap > 3.5:
            steps += [d.step(12, x=1), d.step(x=1, dash=True)]
            ticks += 13
            travel += 13 + 14  # Ten ticks at 2.4 times normal movement speed.
        if i == 7:
            d.shot = ticks + 6
        if i == 5:
            d.case("forest-bridge", steps.copy(), expect=["signal:dash"], goals=3, health=4)
        left = right + gap

    d.win(steps, ["start", "signal:jump", "goal", "signal:dash", "exit:portal", "won"])
    d.case("ravine", [d.step(start=True), d.step(440, x=-1)], "lost",
           ["signal:fall", "lost"], health=0)
    d.case("first-jump", steps[:3], expect=["signal:jump"], goals=0, health=4)
    d.ui("stars", "별    {goals}  /  {total}", [.025, .038, .135, .070], 22, "#fff58c", "#221b3ce8")
    d.ui("life", "생명   {health}", [.164, .038, .104, .070], 21, "#ffb2b5", "#221b3ce8")
    d.ui("clock", "{time} 초", [.858, .038, .113, .070], 21, "#f8fbff", "#221b3ce8")
    d.ui("hint", "{message}", [.302, .897, .396, .065], 19, "#fff7dc", "#1a183bd9")
