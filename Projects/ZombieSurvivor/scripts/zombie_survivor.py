"""Build Dorimpo from measured building footprints and reusable low-poly modules.

Run python Projects/ZombieSurvivor/scripts/zombie_survivor.py after editing this file.
Use --check to validate the checked-in data without writing. Positions in helpers are
(x, z) on the ground, y is the base of a prop, and exported positions are centers.
Build rengine first for --check, --refresh-design or --audio. The editor supplies
canonical BLAKE3 hashes, while the audio generator needs only Python's standard library.
"""
from collections import deque
from math import ceil, floor, hypot
from pathlib import Path
import argparse
import json
import re

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "game.json"
ACTORS = {}
# Slate waterfront, chalked plaster, sea glass, red oxide, rescue orange.
INK, SLATE, IRON = "293A49", "526273", "788E95"
IVORY, TILE, MILK = "F5E3BD", "C5BB98", "DFEBDB"
TEAL, AQUA, FOAM = "247D80", "43B0B9", "8ED7CC"
ORANGE, RUST, YELLOW = "F28448", "A94B36", "F4C15B"
WOOD, CEDAR, MOSS = "AE7454", "7B5041", "607959"


def put(name, code, x, z, w, d, h, color, *, y=0, kind="prop", tags="", shape="box"):
    """A single stable instance. Extra render details never inherit gameplay actions."""
    assert name not in ACTORS, name
    ACTORS[name] = dict(
        id=name, kind=kind, pos=[round(v, 4) for v in (x, y + h / 2, z)],
        size=[round(v, 4) for v in (w, h, d)], color="#" + color,
        tags=[code, *tags.split()], shape=shape,
    )


def trim(name, x, z, w, d, h, color, y=0, shape="box"):
    put(name, "F17", x, z, w, d, h, color, y=y, shape=shape)


def surface(name, x, z, w, d, color, top=0):
    put(name, "A01", x, z, w, d, .08, color, y=top-.08)


def fixture(name, code, x, z, w, d, h, color, *, y=0, tags="", shape="box", solid=True):
    put(name, code, x, z, w, d, h, color, y=y, kind="solid" if solid else "prop",
        tags="interactive " + tags, shape=shape)


def item(name, code, x, z, color, y=0, w=.38, d=.28, h=.26, shape="box"):
    fixture(name, code, x, z, w, d, h, color, y=y,
            tags="item dynamic", shape=shape, solid=False)


def span(name, code, axis, side, a, b, height, color, *, depth=.22, y=0,
         tags="opaque", kind="solid"):
    """Split straight walls so fog can resolve short stretches independently."""
    count = ceil((b-a)/4)
    for i in range(count):
        step = (b-a)/count
        middle = a + (i+.5)*step
        geometry = (middle, side, step, depth) if axis == "x" else (side, middle, depth, step)
        put(f"{name}_{i}", code, *geometry, height, color, y=y, tags=tags, kind=kind)


def room(name, x, z, w, d, plaster, accent, floor_color, openings):
    """Each opening gives a named, operable leaf plus separate fixed frame and sill."""
    surface(name+"_tiles", x, z, w, d, floor_color, .018)
    put(name+"_roof", "A03", x, z, w+.38, d+.38, .2, accent, y=2.95, tags="roof opaque")
    for edge, axis, mid, length, side, inward in [
        ("n", "x", x, w, z-d/2, 1), ("s", "x", x, w, z+d/2, -1),
        ("w", "z", z, d, x-w/2, 1), ("e", "z", z, d, x+w/2, -1),
    ]:
        def aperture(midpoint, width, thickness, offset=0):
            c = side + offset * inward
            return (midpoint,c,width,thickness) if axis == "x" else (c,midpoint,thickness,width)
        start, end = mid-length/2, mid+length/2
        for i, (p, code, label, width) in enumerate(sorted(openings.get(edge, [])) + [(end,None,"",0)]):
            if p-width/2 > start:
                span(f"{name}_{edge}{i}", "A02", axis, side, start, p-width/2, 2.95, plaster)
            start = p+width/2
            if code is None:
                break
            put(label+"_lintel", "A02", *aperture(p,width+.14,.29), .55, accent,
                y=2.4, tags="opaque")
            for direction, suffix in [(-1,"l"), (1,"r")]:
                trim(label+"_"+suffix, *aperture(p+direction*(width/2+.04),.085,.28),
                     2.4, accent)
            if code in ("A07","A09"):
                span(label+"_sill", "A02", axis, side, p-width/2, p+width/2, .76,
                     accent, depth=.32)
                fixture(label, code, *aperture(p,width,.08), 1.64, FOAM, y=.76, tags="glass")
                if name == "laundry":
                    fixture(label.replace("window","curtain"), "A08", *aperture(p,width,.06,.16),
                            1.69, RUST, y=.73, tags="opaque", solid=False)
                    trim(label+"_rail", *aperture(p,width+.27,.11,.16), .07, YELLOW, 2.42)
            else:
                glass = code == "A06"
                fixture(label, code, *aperture(p,width,.12), 2.4, AQUA if glass else ORANGE,
                        tags="glass" if glass else "opaque")
                trim(label+"_stripe", *aperture(p,width,.36,-.32), .025, YELLOW, .023)


def laundry():
    room("laundry", -30,20,12,10, IVORY,TEAL,TILE, {
        "n": [(-30,"A07","laundry_window",2),(-26.5,"A07","side_window",1.6)],
        "e": [(18,"A04","laundry_door",1.2)],
        "s": [(-33,"A04","laundry_back",1.2)]})
    # An inset teal band breaks up the sand-coloured tile around the wash stations.
    for i, side in enumerate([-34.5, -25.6]):
        trim(f"ceramic_{i}",side,20,.19,9.6,.01,TEAL,.019)
    trim("entrance_mat",-25,18,1.25,1.42,.018,SLATE,.019)
    for i in range(3):
        x = -34.8 + i * 1.08
        s = f"washer{i}"
        fixture(s,"K10",x,15.85,.98,1.04,1.22,MILK)
        trim(s+"_basin",x,16.39,.74,.15,.74,IRON,.18,"sphere")
        trim(s+"_glass",x,16.46,.57,.13,.57,INK,.265,"sphere")
        trim(s+"_switch",x,16.39,.83,.07,.15,TEAL,.99)
        trim(s+"_coin",x+.24,16.442,.17,.04,.07,ORANGE,1.025)
    # The water tank remains below standing eye height on the first sightline.
    fixture("tank","W02",-30,18.9,1.1,1.1,1.22,AQUA,shape="cylinder")
    trim("tank_ring",-30,18.9,1.16,1.16,.09,TEAL,1.22,"cylinder")
    trim("tank_cap",-30,18.9,.77,.77,.08,MILK,1.31,"cylinder")
    trim("tap",-30,19.48,.15,.24,.13,ORANGE,.7)
    trim("gauge",-29.73,19.4,.095,.08,.74,IVORY,.32)
    fixture("tank_stand","F08",-31.1,18.9,.93,.95,.48,WOOD)
    fixture("schedule_copy","F16",-28.32,15.18,1.05,.13,.72,YELLOW,y=1.13,solid=False)
    trim("notice_paper",-28.32,15.26,.81,.05,.47,IVORY,1.22)
    fixture("tank_notice","F16",-31,18.51,.56,.12,.55,IVORY,y=.48,solid=False)
    fixture("sink","W05",-35.35,17.9,.92,1.44,.87,TEAL)
    trim("sink_rim",-35.35,17.9,1.01,1.5,.1,MILK,.87)
    trim("sink_water",-35.27,17.9,.64,1.2,.045,SLATE,.97)
    trim("faucet",-35.7,17.9,.09,.08,.42,IRON,.94)
    fixture("lamp","E02",-27.5,19,.44,.44,1.04,YELLOW,shape="cylinder")
    put("laundry_ceiling","E04",-30,20,1.45,.36,.12,IVORY,y=2.64)
    trim("lamp_base",-27.5,19,.56,.56,.1,INK,.02,"cylinder")
    trim("lamp_shade",-27.5,19,.61,.61,.14,ORANGE,1.04,"cylinder")
    fixture("cot","F10",-34,21,1.13,2.18,.46,TEAL)
    trim("cot_mattress",-34,21,1.06,2.08,.14,MILK,.46)
    trim("pillow",-34,20.24,.79,.39,.15,IVORY,.6)
    trim("quilt",-34,21.42,1.09,1.25,.12,RUST,.6)
    trim("quilt_fold",-34,20.88,1.1,.18,.14,ORANGE,.62)
    fixture("clock","E07",-35.06,20.2,.33,.24,.27,YELLOW,y=.5,solid=False)
    trim("clock_stool",-35.06,20.2,.55,.46,.5,WOOD)
    fixture("linen_shelf","F03",-24.72,22,.9,3,2.11,TEAL,tags="opaque reverse")
    for i, y in enumerate((.28,.91,1.54)):
        trim(f"stack{i}",-25.21,22.45,.19,1.37,.39,[MILK,TILE,FOAM][i],y)
        trim(f"box{i}",-25.2,21.26,.2,.71,.4,[WOOD,IVORY,ORANGE][i],y)
    fixture("basket","V01",-28,22.6,.88,.76,.93,ORANGE,tags="dynamic")
    # Open-air drying line. Strip lengths and dyes vary so each house reads at a glance.
    for x in (-36,-29):
        trim(f"post{x}",x,12.2,.085,.085,2.36,IRON)
    trim("clothesline",-32.5,12.2,7,.04,.035,INK,2.22)
    for i, col in enumerate((RUST,MILK,AQUA,TILE,ORANGE)):
        trim(f"linen{i}",-35+i*1.25,12.2,.88,.056,.88+.17*(i%2),col,1.34-.17*(i%2))


def water_shop():
    room("water",30,-8,10,8,MILK,TEAL,"91B6B3",{
        "w":[(-8,"A06","water_door",1.7)],"e":[(-8,"A07","water_window",2.4)]})
    fixture("dispenser","W01",28,-8,1.12,.94,1.55,TEAL)
    trim("cooler",28,-8,.85,.85,.77,AQUA,1.55,"cylinder")
    trim("cooler_band",28,-8,.91,.91,.1,IVORY,1.94,"cylinder")
    trim("spout",27.41,-8,.21,.22,.15,ORANGE,1.05)
    trim("fill_pad",27.15,-8,.7,.75,.065,INK,.019)
    fixture("jug_shelf","F02",28.19,-9.1,1,.89,.42,WOOD)
    item("jug","W04",28,-9.1,YELLOW,.42,.43,.35,.58)
    fixture("bottle_shelf","F02",30.5,-10,2.13,.83,.64,WOOD)
    for i,x in enumerate((30,31)):
        item(f"bottle{i+1}","W03",x,-10,AQUA,.64,.24,.24,.49,"cylinder")
    fixture("cash_desk","F01",32,-6.4,3.3,.92,1.03,IVORY)
    trim("till",31.2,-6.4,.64,.43,.37,SLATE,1.03)
    trim("till_led",31.2,-6.63,.54,.06,.1,FOAM,1.24)
    for i,x in enumerate((26.4,27.3,28.2)):
        trim(f"drum{i}",x,-11.25,.72,.72,1.11,AQUA,.02,"cylinder")
        trim(f"drum_lid{i}",x,-11.25,.77,.77,.08,TEAL,1.13,"cylinder")
    for i in range(7):
        trim(f"awning{i}",24.46,-9.8+.6*i,1.4,.59,.11,[TEAL,IVORY][i%2],2.54)


def control_room():
    room("pump",12,-20,8,8,"B7BDB8",RUST,"879391",{
        "e":[(-20,"A04","pump_door",1.25)], "s":[(11,"A07","pump_window",1.8)]})
    fixture("pump","W08",13,-20,.92,.88,1.25,SLATE)
    trim("panel",13,-20,.97,.91,.1,ORANGE,1.25)
    trim("panel_display",13,-20.21,.68,.27,.06,INK,1.35)
    for i, color in enumerate([FOAM,RUST,YELLOW]):
        trim(f"switch{i}",12.71+i*.28,-19.8,.16,.16,.09,color,1.35,"cylinder")
    fixture("pump_table","F08",13,-21.2,1.47,.73,.84,WOOD)
    item("battery","E01",13,-21.2,YELLOW,.84,.44,.32,.35)
    fixture("tides","W06",9.65,-23.72,1.68,.15,.95,IVORY,y=1.03,solid=False)
    fixture("radio","E05",9.5,-21.15,.54,.35,.38,ORANGE,y=.7,solid=False)
    fixture("radio_stand","F08",9.5,-20.52,.83,2.06,.7,IRON)
    item("key","I02",9.5,-19.97,YELLOW,.7,.32,.14,.1)
    for i, x in enumerate([9.4,10.6]):
        trim(f"valve{i}",x,-25,.84,.84,1.65,TEAL,0,"cylinder")
        trim(f"knob{i}",x,-25,.92,.92,.15,RUST,1.65,"cylinder")
    trim("pipe",10,-25,3.1,.31,.3,SLATE,.81)


def grocer():
    room("shop",30,21,12,8,"D6AE84",RUST,"B89B7F",{
        "n":[(27,"A04","shop_door",1.2),(30,"A07","shop_window",1.8)],
        "e":[(23.1,"A09","store_broken",1.32)]})
    span("store_wall","A02","z",32,21.55,25,2.95,"CFB79D")
    # Door in a cross wall opens the optional stock room, leaving all essentials accessible.
    span("store_partition","A02","x",21.55,32,33.4,2.95,IVORY)
    span("store_partition_r","A02","x",21.55,34.6,36,2.95,IVORY)
    fixture("store_lock","A05",34,21.55,1.2,.12,2.36,RUST,tags="opaque")
    fixture("locker","F04",24.72,22.3,.88,1.14,2,TEAL,tags="opaque")
    trim("locker_vent",25.18,22.3,.045,.64,.16,INK,1.69)
    fixture("stock","F02",29.65,19.6,3.82,.84,.85,WOOD)
    for i,(code,color) in enumerate([("K01",YELLOW),("K01",RUST),("K12",IVORY),("K15",FOAM),("I04",ORANGE)]):
        item("stock"+str(i),code,28.18+.73*i,19.6,color,.85)
    fixture("crate","F05",33.28,23.86,1.22,1.07,.84,WOOD,tags="dynamic")
    fixture("carton","F06",34.96,24.2,.74,.73,.63,TILE)
    fixture("bin","F07",25,18,.72,.76,.98,MOSS,shape="cylinder")
    item("oilskin","I05",30.9,23.2,YELLOW,.03,.74,.55,.21)
    for i in range(6):
        trim(f"produce{i}",25.4+.65*i,24.29,.59,.68,.54,[MOSS,RUST,ORANGE][i%3],.02)


def tideway():
    # Concrete quays. Fine seams are drawn by the runtime from these few floor regions.
    surface("west_quay",-24.55,0,46.9,96,"7D8B8A")
    surface("east_quay",24.55,0,46.9,96,"89908A")
    surface("high_road",-20,0,5,96,"55646B",.006)
    surface("east_road",20,0,5,96,"55646B",.006)
    surface("crossing",0,-8,48,4,"687579",.009)
    for side in (-1,1):
        for i in range(-7,8):
            if i not in (-1,1):
                trim(f"dash_{side}_{i}",20*side,6*i,.13,2,.012,IVORY,.01)
    for i in range(-4,5):
        trim(f"lane{i}",4*i,-8,1.2,.1,.008,IVORY,.018)
    put("low_road","W07",0,-8,36,4,.01,"64757B",y=.01,tags="interactive")
    # A continuous, impassable channel, interrupted only at the low crossing.
    for name, start, end in (("upper",-48,-10),("lower",-6,48)):
        span(name+"_channel","W10","z",0,start,end,.19,"27667C",
             y=-.21,depth=2.3,tags="interactive",kind="prop")
        for side in (-1,1):
            key = f"{name}_bank_{side}"
            span(key,"A10","z",side*1.12,start,end,1,IRON,
                 depth=.12,tags="fixed")
            for i in range(start,end,4):
                trim(f"{key}_cap{i}",side*1.12,i,.18,.18,1.14,YELLOW)
    fixture("gate","W09",0,-5.5,2.41,.25,1.17,RUST)
    fixture("net","W11",0,24,1.6,1.65,.85,ORANGE,solid=False)
    surface("landing",-1.84,24,2.7,2.6,WOOD,.027)
    # The west edge is open at the retrieval landing. A low stop prevents crossing.
    bank = ACTORS["lower_bank_-1_7"]
    bank["pos"][0:2] = [-.48,.14]
    bank["size"][1] = .28
    # Bridge handrails stop short of the landing areas.
    put("bridge","A13",0,8,40,2.6,.26,SLATE,y=3.34,tags="opaque")
    for side in (-1,1):
        span(f"rail_{side}","A11","x",8+1.21*side,-18.5,18.5,.13,YELLOW,
             depth=.1,y=4.49,tags="fixed",kind="prop")
        for i in range(-18,19,4):
            trim(f"rail_support_{side}_{i}",i,8+1.21*side,.11,.11,.93,IRON,3.6)
    put("mid_screen","A02",0,6.79,3.86,.16,2.2,TEAL,y=3.6,tags="opaque")
    for x, side in [(-20,"west"),(20,"east")]:
        fixture("ladder_"+side,"A12",x,8,1.2,.22,3.6,ORANGE,solid=False)
        for sign in (-1,1):
            trim(f"{side}_grip_{sign}",x+sign*.54,8,.11,.27,4.3,SLATE)
        for i in range(9):
            trim(f"{side}_rung{i}",x,8.14,1.13,.085,.082,YELLOW,.34+i*.39)
    for x in (-13,-5,5,13):
        put(f"pier{x}","A02",x,8,.6,1.36,3.34,IRON,kind="solid",tags="opaque")
    # Perimeter walls, the shut market and a sun-bleached bus distinguish the approaches.
    for direction in (-1,1):
        for axis in ("x","z"):
            put(f"limit_{axis}_{direction}","A02",0 if axis=="x" else direction*48,
                0 if axis=="z" else direction*48,96 if axis=="x" else .24,
                .24 if axis=="x" else 96,1.06,SLATE,kind="solid",tags="fixed")
    span("closed_market","A02","x",-25,-27,-13,2.84,TEAL)
    fixture("closure","F16",-20,-24.79,1.7,.14,.94,IVORY,y=1.1,solid=False)
    trim("shutter",-20,-24.86,3.9,.05,2.5,SLATE)
    fixture("bus","V02",-8,-12.5,7.7,2.28,1.48,YELLOW,tags="opaque")
    put("bus_glazing","V02",-8,-12.5,7.7,2.28,.98,TEAL,y=1.48,kind="solid",tags="glass")
    trim("bus_top",-8,-12.5,7.79,2.36,.22,IVORY,2.46)
    for i in range(6):
        trim(f"bus_divider{i}",-11.6+i*1.44,-11.34,.13,.09,1.04,YELLOW,1.46)
    for x in (-10.25,-5.75):
        trim(f"wheel{x}",x,-11.32,.95,.26,.95,INK,0,"sphere")
    fixture("wicket","A10",-3,-13,.16,2.65,1.25,IRON,tags="glass")
    # Each windbreak leaves an open service lane to the north. Residents can
    # walk around the returns to investigate a sound from the exposed causeway.
    for label, left, right in (("bus", -16.5, -2.25), ("quay", 2.25, 16.5)):
        span(label+"_screen","A02","x",-9.03,left,right,1.89,TEAL,depth=.16)
        span(label+"_cap","F17","x",-9.03,left,right,.11,YELLOW,
             y=1.89,depth=.21,tags="",kind="prop")
        for end,x in enumerate((left,right)):
            put(f"{label}_return{end}","A02",x+(.085 if end==0 else -.085),-11.03,
                .19,4,1.9,SLATE,kind="solid",tags="opaque")
            trim(f"bollard{x}",x,-9.03,.21,.28,2.09,RUST)
    fixture("bench","F09",-23,1,.76,2.14,.51,WOOD)
    trim("bench_back",-23.3,1,.11,2.13,.64,CEDAR,.46)


def coastline():
    for i,(x,z) in enumerate([(-24,10),(-18,-5),(18,-12),(23,12),(-22,-21)]):
        key = f"street{i}"
        fixture(key,"E04",x,z,.19,.19,3.82,INK,shape="cylinder")
        trim(key+"_arm",x+.4,z,1,.16,.14,SLATE,3.75)
        trim(key+"_bulb",x+.89,z,.64,.43,.18,YELLOW,3.56)
    fixture("speaker","E06",-23,10,.38,.38,2.71,TEAL,shape="cylinder")
    trim("horn",-23,10,.85,.61,.52,ORANGE,2.66)
    for i,(x,z) in enumerate([(-37,9),(-32,6),(-17,17),(-14,-15),(18,29),(23,-17),(36,-3),(34,12)]):
        key = f"plane{i}"
        fixture(key,"N02",x,z,.56,.56,2.8,CEDAR,tags="opaque",shape="cylinder")
        trim(key+"_crown",x,z,2.57,2.9,2.8,[MOSS,"617C65","A5A159"][i%3],2.23,"sphere")
        trim(key+"_tuft",x+.7,z-.3,1.94,1.97,1.79,"8C9E62",3.57,"sphere")
    for i,(x,z) in enumerate([(-3,12),(3,16),(-12,-6),(-6,21),(10,5),(8,-5)]):
        fixture(f"reeds{i}","N01",x,z,1.74,1.1,1.8,MOSS,tags="opaque",solid=False)
        for j in range(3):
            trim(f"reed{i}_{j}",x-.6+j*.58,z,.16,.22,2.08+.17*(j%2),"93A05D")
    for i,(x,z) in enumerate([(-22,4),(-26,-8),(19,19),(23,-10)]):
        fixture(f"mud{i}","N03",x,z,2.3,1.7,.022,"536B76",y=.02,solid=False)


def outposts():
    # The outer quays are on either side of the same channel. Each group has a
    # service apron, walk-in aisles and small thematic landmarks, no shortcut east.
    def terrace(name, x, z, w, d, color, border):
        surface(name+"_apron",x,z,w,d,color,.02)
        trim(name+"_edge",x,z-d*.5,w,.24,.07,border,.03)
        for off in (-1,1):
            trim(f"{name}_flag{off}",x+off*(w*.5-.2),z-d*.5,.13,.13,2.3,border)
            trim(f"{name}_pennant{off}",x+off*(w*.5-.66),z-d*.5,.97,.09,.55,border,1.75)

    def rack(name, x, z, contents):
        fixture(name,"F08",x,z,len(contents)*.91,.76,.76,WOOD)
        for k, (code, color) in enumerate(contents):
            item(f"{name}_{k}",code,x+(k-(len(contents)-1)*.5)*.91,z,color,.76)

    terrace("workshop",-35,-34,20,17,"9B9180",RUST)
    fixture("bench_build","C01",-40,-30,3.1,1.22,1,WOOD)
    fixture("bench_sew","C05",-34,-30,2.32,1.12,.96,TEAL)
    trim("sew_machine",-34,-30,.86,.62,.41,MILK,.96)
    fixture("parts_rack","C07",-29,-30,2.13,.78,1.54,IRON)
    rack("hardware",-39,-34,[("C02",RUST),("C03",TILE),("C04",IVORY),("C06",IRON),("C11",YELLOW)])
    rack("supplies",-32,-34,[("I01",RUST),("I03",MILK),("E03",YELLOW),("I10",RUST)])
    fixture("pottery","C12",-29,-38,2.52,1.75,1.42,RUST,shape="cylinder")
    trim("kiln_stack",-29,-38,.72,.72,1.25,INK,1.42,"cylinder")
    fixture("lockup","A16",-36,-42,3.76,.26,2.65,SLATE,tags="opaque")
    fixture("shutter_panel","A17",-42,-41,2.47,.27,1.95,WOOD,tags="opaque")
    fixture("gangplank","A18",-38,-38,2.41,1.34,.19,TILE,solid=False)
    fixture("cleat","C10",-33,-38,.41,.41,.67,IRON,shape="cylinder")

    terrace("exchange",-11,-35,16,18,"B1A284",TEAL)
    fixture("west_tank","W15",-12,-28,1.63,1.63,1.52,AQUA,shape="cylinder")
    fixture("signpost","C08",-10.5,-28,.73,.24,1.61,YELLOW)
    fixture("swap","C09",-16,-28,1.41,1.15,1.27,ORANGE)
    fixture("request","L07",-7,-28,1.43,.28,1.32,IVORY)
    fixture("transmitter","E11",-16,-33,1.1,1,1.73,TEAL)
    trim("antenna",-16,-33,.14,.14,2.2,INK,1.73)
    fixture("fusebox","E08",-13,-33,1.53,.77,1.5,SLATE)
    fixture("generator","E09",-10,-33,1.81,1.27,1.13,YELLOW)
    fixture("charger","E10",-7,-33,1.25,.9,.83,AQUA)
    fixture("solar","E14",-15,-38,3.2,2,.46,INK)
    trim("panels",-15,-38,2.97,1.76,.04,"597EA0",.46)
    fixture("barrel","W12",-10,-38,1.17,1.17,1.31,IRON,shape="cylinder")
    fixture("filter","W13",-7,-38,1.06,.78,1.41,MILK)
    fixture("valve","W14",-5,-38,.73,.67,.84,RUST)
    fixture("weather","L05",-11,-42,.82,.8,1.67,IVORY)
    trim("weather_vane",-11,-42,1.45,.14,.28,ORANGE,1.67)

    terrace("canteen",12,-35,16,18,"B4AC91",MOSS)
    fixture("east_tank","W15",8,-28,1.63,1.63,1.52,AQUA,shape="cylinder")
    fixture("fridge","K03",12,-28,1.06,1,1.88,MILK,tags="opaque")
    fixture("freezer","K04",16,-28,2.07,.99,.93,FOAM)
    fixture("prep","K05",8,-32,2.41,1,.97,WOOD)
    fixture("hob","K07",12,-32,1.11,.92,1.03,SLATE)
    for x in (11.74,12.26):
        trim(f"hob{x}",x,-32,.39,.39,.07,INK,1.03,"cylinder")
    fixture("rack","K08",16,-32,2.37,.75,1.41,CEDAR)
    rack("pantry",10,-36,[("K02",MOSS),("K06",SLATE),("K09",AQUA),("I15",YELLOW)])
    fixture("compost","K16",16,-36,1.17,1.12,.81,CEDAR)
    fixture("burnt","K17",7,-41,1.67,1.61,.23,INK,solid=False)
    fixture("remains","L04",11,-41,.71,1.63,.35,SLATE,tags="dynamic",solid=False)
    fixture("archive","L11",16,-41,1.1,.81,1.36,WOOD)

    terrace("hostel",33,-35,21,18,"C2B899",TEAL)
    put("hostel_deck","A13",30.5,-30,11,4,.26,IRON,y=3.34,tags="opaque")
    fixture("stairs","A14",26,-29,1.5,3,.19,IRON,solid=False)
    for i in range(6):
        trim(f"step{i}",26,-28+i*(-.46),1.51,.45,.22+.22*i,SLATE)
    fixture("cellar","A15",30,-29,1.5,1.5,.12,WOOD,solid=False)
    fixture("lift","E13",34,-29,1.7,.27,2.43,IRON)
    fixture("sofa","F11",39,-29,2.61,1.28,.53,RUST)
    trim("sofa_back",39,-29.53,2.61,.24,.63,ORANGE,.53)
    fixture("wardrobe","F12",26,-34,1.78,.78,2.13,WOOD,tags="opaque")
    fixture("books","F13",30,-34,2.01,.61,1.79,CEDAR)
    fixture("stash","F14",34,-34,1.06,.68,.06,TILE,solid=False)
    fixture("buffet","F15",39,-34,2.78,.89,1.28,WOOD)
    rack("gear",28,-38,[("I06",IVORY),("I07",MOSS),("I08",RUST),("I09",YELLOW)])
    rack("luggage",37,-38,[("I11",TEAL),("I12",IVORY),("I13",WOOD),("I14",MOSS)])
    fixture("tv","E12",25,-42,1.65,.51,1.14,INK)
    trim("tv_screen",25,-41.73,1.43,.05,.85,IRON,.14)
    fixture("dryer","K11",30,-42,.99,1.02,1.21,MILK)
    fixture("shower","K13",34,-42,1.01,1.01,1.87,AQUA)
    fixture("waste","K14",39,-42,.78,.98,.86,MILK)

    terrace("farm",-32,37,24,16,"928462",MOSS)
    rack("nursery",-38,31,[("N05",IVORY),("N10",YELLOW)])
    fixture("glasshouse","C13",-29,31,3.71,2.72,2.28,FOAM,tags="glass")
    for j,(code,col) in enumerate([("N06",CEDAR),("N07",MOSS),("N08","A5A055"),("N04","79894F")]):
        x = -41+5*j
        fixture(f"plot{j}",code,x,36,3.38,2.46,.31,col,solid=False)
        if j:
            for i in range(5):
                trim(f"leaf{j}_{i}",x+(i-2)*.62,36,.54,1.85,.46,"8CA766",.29,"sphere")
    fixture("pen","N11",-41,42,1.75,.28,1.13,WOOD)
    fixture("trough","N12",-37,42,1.82,.82,.59,TEAL)
    fixture("nest","N13",-34,42,1.01,1.02,.54,YELLOW,shape="cylinder")
    fixture("goat","L08",-31,42,1.17,.61,.99,MILK,tags="dynamic",solid=False)
    fixture("gull","L09",-24,42,.64,.36,.38,IVORY,tags="dynamic",solid=False)
    fixture("tracks","N14",-24,32,.43,.51,.09,CEDAR,solid=False)
    fixture("salt","N15",-24,39,1.21,1.67,.08,IVORY,solid=False)

    terrace("harbour",12,37,16,16,"808F95",ORANGE)
    fixture("mudflat","W16",6,32,2.21,1.9,.09,"7F7363",solid=False)
    fixture("fishery","N09",6,36,2.31,2,.11,TEAL,solid=False)
    fixture("catch","L10",6,41,.74,.39,.21,AQUA,tags="dynamic",solid=False)
    fixture("ferry","V13",12,42,3.7,1.9,1.26,IVORY)
    trim("cabin",12.69,42,1.57,1.52,1.04,TEAL,1.26)
    trim("mast",12.69,42,.12,.12,2.06,IRON,2.3)
    fixture("pushcart","V03",13,32,1.66,.92,.92,ORANGE,tags="dynamic")
    fixture("bicycle","V04",17,32,1.61,.58,1.01,TEAL,tags="dynamic")

    terrace("garage",34,37,19,16,"89918B",YELLOW)
    fixture("van","V05",33,36,2.08,4.22,1.53,TEAL,tags="dynamic opaque")
    fixture("vehicle_door","V06",31.91,35.42,.14,1.2,1.44,AQUA,tags="dynamic glass",solid=False)
    fixture("seat","V07",34.09,35.42,.14,1.2,1.42,SLATE,tags="dynamic",solid=False)
    fixture("trunk","V08",33,38.16,1.84,.18,1.17,IRON,tags="dynamic",solid=False)
    fixture("dash","V09",33,33.84,1.92,.16,.79,YELLOW,tags="dynamic",solid=False)
    fixture("vehicle_charge","V10",39,33,1.13,.91,1.42,AQUA)
    fixture("fuel","V11",39,37,1,1,1.73,RUST)
    fixture("maintenance","V12",39,41,2.74,1.42,.89,SLATE)


def actors():
    put("player","I06",-30,21,.65,.65,1.8,YELLOW,kind="player",tags="dynamic")
    fixture("outage","L06",-28,24.76,.9,.12,.53,IRON,y=1.2,solid=False)
    fixture("lost_bundle","I16",-16,11,.52,.44,.39,WOOD,tags="dynamic",solid=False)
    for i,(x,z,code) in enumerate([
        (-7,-9.78,"L01"),(-9,-9.84,"L01"),(7,-9.74,"L02"),(8,-9.8,"L01"),
        (33,11,"L01"),(38,14,"L02"),(43,-16,"L01"),
        (27,18.46,"L03"),(30,17.86,"L02"),(4,-22,"L01"),(6,-26,"L03"),
        (-35,-21,"L01"),
    ],1):
        assert hypot(x+30,z-21)>10
        put(f"infected{i:02}",code,x,z,.65,.65,1.8,[MOSS,RUST,SLATE][i%3],kind="npc",tags="dynamic")


def validate():
    source = (ROOT/"docs"/"game-design.md").read_text(encoding="utf-8")
    stages = dict(re.findall(r"^\| ([A-Z]\d\d) ([ABCD]) \|",source,re.M))
    seen = set()
    for a in ACTORS.values():
        code = a["tags"][0]
        assert code in stages and re.fullmatch("#[0-9A-F]{6}",a["color"]), a
        assert min(a["size"]) > 0, a
        if a["kind"]!="player":
            seen.add(code)
    assert set(stages)==seen, set(stages)-seen
    assert sum(a["kind"]=="npc" for a in ACTORS.values())==12
    print(f"{len(ACTORS)} actors, {len(seen)} distinct prototypes, "
          f"{sum(stages[c] in 'AB' for c in seen)} A/B prototypes")


def walk_test():
    """Flood a 25 cm grid with a .65 m body. Open operable doors for this test.
    With the whole low road submerged neither bank may reach the opposite ladder
    via the ground, including around either end of the map or through the net.
    """
    blocked = set()
    for a in ACTORS.values():
        if a["kind"]!="solid" or a["tags"][0] in ("A04","A05","A06"):
            continue
        x,y,z = a["pos"]
        w,h,d = a["size"]
        if y-h*.5>=1.8:
            continue
        for u in range(ceil((x-w/2-.325)*4),floor((x+w/2+.325)*4)+1):
            for v in range(ceil((z-d/2-.325)*4),floor((z+d/2+.325)*4)+1):
                blocked.add((u,v))

    def reached(high):
        spawn = (-30*4,21*4)
        visited = {spawn}
        pending = deque([spawn])
        while pending:
            i,j = pending.popleft()
            for p in ((i-1,j),(i+1,j),(i,j-1),(i,j+1)):
                if p in visited or p in blocked or max(abs(p[0]),abs(p[1]))>=192:
                    continue
                if high and -72<=p[0]<=72 and -40<=p[1]<=-24:
                    continue
                visited.add(p)
                pending.append(p)
        return visited

    wet, dry = reached(True), reached(False)
    assert (-4,96) in wet and (-80,32) in wet and (80,32) not in wet
    assert all(x<0 for x,z in wet), "Ground shortcut across the tidal channel"
    for name, a in ACTORS.items():
        x,y,z = a["pos"]
        if a["kind"] in ("npc","player"):
            assert (round(x*4),round(z*4)) in dry, name
        if "interactive" not in a["tags"]:
            continue
        w,h,d = a["size"]
        # Count an object only when a reachable square is within arm's reach
        # of its physical perimeter, including interactive faces of display shelves.
        nearby = any((i,j) in dry and hypot(max(0,abs(i/4-x)-w/2),max(0,abs(j/4-z)-d/2))<=1.4
                     for i in range(ceil((x-w/2-1.4)*4),floor((x+w/2+1.4)*4)+1)
                     for j in range(ceil((z-d/2-1.4)*4),floor((z+d/2+1.4)*4)+1))
        assert nearby, f"No ground approach for {name}"
    return blocked


def canonical(data):
    """Round-trip through REngine's own field defaults, order and f32 writer."""
    import subprocess
    binaries = [ROOT.parents[1]/"target"/folder/name for folder in ("release","debug")
                for name in ("rengine.exe","rengine")]
    raw = json.dumps(data,ensure_ascii=False,allow_nan=False).encode("utf-8")
    for exe in sorted((p for p in binaries if p.is_file()),key=lambda p:p.stat().st_mtime,reverse=True):
        if b"format-project" not in subprocess.check_output([exe,"--help"]):
            continue
        result = subprocess.run([exe,"format-project"],input=raw,capture_output=True)
        if result.returncode==0:
            assert json.loads(result.stdout)["number"]==data["number"]
            return result.stdout
        raise RuntimeError(result.stderr.decode("utf-8","replace"))
    raise FileNotFoundError("Build the current rengine CLI with format-project first")


def inspect_bundle(sounds):
    """Use the engine's own Markdown and BLAKE3 code, even on older editor builds.
    A scratch project avoids parsing custom mechanic fields with the bootstrap CLI.
    """
    import shutil
    import subprocess
    import tempfile

    binaries = [ROOT.parents[1]/"target"/folder/name for folder in ("debug","release")
                for name in ("rengine.exe","rengine")]
    exe = next((path for path in binaries if path.is_file()),None)
    if not exe:
        raise FileNotFoundError("Build rengine before refreshing sound or design hashes")
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        shutil.copytree(ROOT/"docs",folder/"docs")
        subprocess.run([exe,"example","third_person",folder],check=True,stdout=subprocess.DEVNULL)
        for name, audio in sounds.items():
            (folder/"assets"/(name+".wav")).write_bytes(audio)
        design = json.loads((folder/"game.json").read_text(encoding="utf-8"))["design"]
        result = subprocess.check_output([exe,"call",folder,"scan_assets"])
        listed = {entry["path"]:entry for entry in json.loads(result)["result"]}
        assets = []
        for name in sounds:
            path = f"assets/{name}.wav"
            found = listed[path]
            assert found["kind"]=="audio" and found["metadata"]["details"]=={"codec":"wav"}
            assets.append(dict(id=name,path=path,kind="audio",hash=found["hash"],
                metadata=found["metadata"],license="Original procedural sound for ZombieSurvivor",
                tags=["sfx",name]))
        return design,assets


def game():
    laundry()
    water_shop()
    control_room()
    grocer()
    tideway()
    coastline()
    outposts()
    actors()
    validate()
    replay = ROOT/"replay.json"
    return dict(version=1,title="도림포 · Zombie Survivor",mode="third_person",
        mechanic="survival",speed=2.4,health=100,time_limit=0,stream_radius=0,
        survival=dict(district="D O R I M P O       /       도 림 포",subtitle="물때가 바뀌면",
            seed=120612,angle=110,range=20,camera_yaw=45,objective_ml=3000,weather="seasonal",
            landmarks=["북쪽    ↑","관리실    동쪽 언덕   (+12, −20)","판매소    동쪽 길       (+30, −8)",
                       "서쪽  ─────  저지대  ─────  동쪽","사다리  ═════ 육교 ═════  사다리","세탁소         그물망       잡화점"]),
        background="#102035",view_height=18,fov=65,music="",assets=[],
        actors=list(ACTORS.values()),prefabs=[],ui=[],rules=[],rigs=[],effects=[],
        replay=json.loads(replay.read_text(encoding="utf-8-sig")) if replay.exists()
               else dict(steps=[dict(ticks=1,input=dict(start=True))],phase="playing",expect=["start"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check",action="store_true")
    parser.add_argument("--refresh-design",action="store_true")
    parser.add_argument("--seasonal",action="store_true",help="enable seasonal weather in an existing project")
    parser.add_argument("--audio",action="store_true")
    args = parser.parse_args()
    generated = game()
    walk_test()
    previous = json.loads(OUTPUT.read_text(encoding="utf-8-sig")) if OUTPUT.exists() else {}
    if previous.get("number",1) != 1:
        raise RuntimeError("This project has editor revisions. Regenerate in a separate copy.")
    from dorimpo_audio import SOUNDS, render

    # Keep hand-edited runtime settings and additional assets when rebuilding the level.
    prior_game = previous.get("game",{})
    generated.update({k:v for k,v in prior_game.items() if k not in ("actors","assets","replay")})
    # Decorative geometry has no gameplay IDs and is not a second copy of
    # the world. Keep the main menu independent of fog-of-war observations.
    from postcard import models
    generated["survival"]["title_models"] = models()
    if args.seasonal:
        generated["survival"]["weather"] = "seasonal"
    if not (ROOT/"replay.json").exists() and "replay" in prior_game:
        generated["replay"] = prior_game["replay"]
    old_assets = prior_game.get("assets",[])
    design = previous.get("design","")
    audio = [a for a in old_assets if a["id"] in SOUNDS]
    folder = ROOT/"assets"
    if args.refresh_design or args.audio or args.check or not design or len(audio)!=len(SOUNDS):
        sounds = {name:render(name) for name in SOUNDS}
        design,audio = inspect_bundle(sounds)
        if args.check:
            for name, raw in sounds.items():
                assert (folder/f"{name}.wav").read_bytes()==raw, name
        else:
            folder.mkdir(exist_ok=True)
            for name,raw in sounds.items():
                (folder/f"{name}.wav").write_bytes(raw)
    generated["assets"] = [a for a in old_assets if a["id"] not in SOUNDS] + audio
    data = dict(number=1,previous="",design=design,game=generated)
    encoded = canonical(data)
    if args.check:
        assert design==previous["design"], "Refresh the design hash with --refresh-design"
        assert encoded==OUTPUT.read_bytes(), "game.json needs regeneration"
        return
    new = OUTPUT.with_suffix(".json.tmp")
    new.write_bytes(encoded)
    new.replace(OUTPUT)


if __name__=="__main__":
    main()
