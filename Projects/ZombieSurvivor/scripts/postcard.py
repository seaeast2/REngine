"""Author the static stage that appears only on the title screen."""
from math import cos, pi, sin


def models():
    props = []
    fog, blue, sea, foam = "354F6A", "1D5066", "32979C", "A5E8D7"
    moss, pine, mint = "7FB085", "23545A", "58A58B"
    chalk, gold, beam, rust, dark = "FFF2CB", "FFBC4C", "FFF39C", "E35E42", "18364B"
    wood, clad, rock = "BB7955", "F2AA63", "70767A"

    def put(x, y, z, w, h, d, color, shape="box", angle=0, glow=False):
        props.append(dict(pos=[round(v, 3) for v in (x+5, y, z+5)],
                          size=[round(v, 3) for v in (w, h, d)], color="#"+color,
                          shape=shape, yaw=angle, tags=["unlit"] if glow else []))

    def disc(x,y,z,w,h,color):
        put(x,y,z,w,h,w,color,"cylinder")

    # The cut edge of the harbour, tidal bands, granite breakwater.
    put(0,-1.13,0,11.8,.35,10.4,dark)
    put(0,-.77,0,11.8,.41,10.4,blue)
    put(0,-.44,0,11.8,.31,10.4,"287C8A")
    put(0,-.20,0,11.8,.2,10.4,sea)
    put(1.35,.16,-1.65,9.1,.62,7.1,rock)
    put(1.35,.54,-1.65,9.1,.14,7.1,"DCC29B")
    put(2.72,.83,-2.52,6.23,.6,5.28,pine)
    put(2.72,1.18,-2.52,6.23,.12,5.28,moss)
    for i in range(6):
        put(-3.25,.10,-4.6+i*.93,.56,.43,.78,"ADB9AE",angle=i*9-15)
        put(-2.55+i*1.42,.44,1.94,1.32,.25,.25,"B2AA90")
    for i in range(54):
        x = ((i*1237)%113)/10-5.6
        z = ((i*1093)%97)/10-4.86
        if x>-3.92 and z<2.3:
            continue
        put(x,-.079,z,.19+i%4*.13,.018,.07,foam if i%5 else "60D2C6",glow=i%4==0)
    # Weather-beaten lighthouse, two catwalks and a copper light.
    x, z = 1.26,-1.98
    for y,w,h,c in [(1.48,2.1,.52,rock),(2.19,1.88,.96,chalk),
                     (3.05,1.72,.76,rust),(3.94,1.56,1.05,chalk),
                     (4.95,1.43,1.0,rust),(5.78,1.34,.66,chalk),
                     (6.2,1.81,.20,dark),(6.34,1.57,.1,clad),
                     (6.72,1.06,.74,gold),(7.15,1.56,.17,dark),
                     (7.31,1.32,.17,rust),(7.46,.92,.16,rust),
                     (7.6,.54,.14,rust),(7.85,.07,.5,dark)]:
        disc(x,y,z,w,h,c)
    disc(x,8.12,z,.16,.12,beam)
    for i in range(8):
        u, v = cos(i*pi/4),sin(i*pi/4)
        put(x+u*.84,6.54,z+v*.84,.045,.53,.045,dark)
        if i%2==1:
            put(x+u*.54,6.76,z+v*.54,.075,.78,.075,dark)
        elif i:
            put(x+u*.53,6.75,z+v*.53,.21,.51,.21,beam,glow=True)
    disc(x,6.82,z,1.86,.045,dark)
    for y in (2.23,3.94,5.78):
        put(x-.44,y,z+(1.1-y*.092),.22,.31,.18,dark)
    # Ferry office, stepped terracotta roof, porch, striped awning.
    x, z = -1.62,-1.86
    put(x,1.49,z,2.24,1.8,3.47,chalk)
    for i in range(7):
        put(x,2.43+i*.11,z,2.72-i*.38,.16,3.94,"96464A" if i==0 else rust)
    put(x,3.21,z,.21,.18,3.98,clad)
    put(x+.55,3.1,z-1.04,.28,1,.37,dark)
    put(x+.55,3.62,z-1.04,.39,.12,.48,clad)
    put(x,1.29,-.1,.65,1.4,.12,dark)
    put(x,1.55,-.02,.42,.61,.05,gold,glow=True)
    for j in range(3):
        put(-2.76,1.65,z-1.12+j*1.12,.11,.97,.71,blue)
        put(-2.83,1.68,z-1.12+j*1.12,.06,.68,.54,beam if j==0 else gold,glow=True)
    for j in range(7):
        put(-2.68+j*.35,2.16,.20,.35,.13,.65,sea if j%2 else chalk)
    # Storehouse, cypresses and a zigzag lane to the lookout.
    for i in range(5):
        put(1.22,.68+i*.11,1.37-i*.29,1.43,.17,.3,"C6CFB9")
    for x,z,h in [(4.9,-4.11,2.68),(3.8,-3.73,1.87),(.14,-4.42,2.04),
                  (5.15,-.57,1.83),(4.21,-.46,1.42),(3.6,-1.95,2.69)]:
        disc(x,1.55,z,.17,.71,wood)
        for i,c in enumerate([pine,mint,moss]):
            disc(x,1.71+h*(i+.5)/3,z,1.09-i*.28,h/3+.03,c)
    for i in range(13):
        put(-.95-i*.35,.31,3.13,.33,.1,1.14,wood if i%3 else clad)
    for i in range(5):
        put(-1.05,.31,1.94+i*.28,.94,.1,.27,clad)
    for i in range(4):
        for z in (2.63,3.63):
            disc(-1.04-i*1.35,.25,z,.16,.94,dark)
            disc(-1.04-i*1.35,.74,z,.19,.06,chalk)
    # Moored rescue launch.
    x, z = 2.7,3.33
    put(x,.11,z,3.46,.41,1.17,dark)
    put(x,.38,z,3.52,.19,1.25,rust)
    put(x,.53,z,3.33,.14,1.1,chalk)
    put(x+.32,.86,z,1.4,.59,.93,blue)
    put(x+.32,1.19,z,1.54,.13,1.12,gold)
    for i in (0,1):
        put(x+i*.55,.89,z+.478,.4,.34,.04,foam)
    disc(x+.46,1.61,z,.06,.85,dark)
    put(x+.24,1.89,z,.42,.19,.07,rust)
    for x,z in [(-4.77,-3.39),(5.14,4.45)]:
        disc(x,.04,z,.54,.23,rust)
        disc(x,.46,z,.13,.73,dark)
        disc(x,.92,z,.21,.23,gold)
    assert len(props)<=600 and all(min(p["size"])>=.001 for p in props)
    return props
