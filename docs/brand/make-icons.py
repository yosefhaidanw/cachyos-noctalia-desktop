"""Andalus Center + Andalus Studio app icons, final ("The Plates of Toledo", enhanced).

Both marks are astrolabe-like pendants: a round brass instrument with its throne (kursi) and
suspension ring. Center carries al-Zarqali's universal plate (al-safiha, Toledo c. 1070), Studio
the equatorium (the plate of the planets of Ibn al-Samh of Granada and al-Zarqali).
Every curve is computed here and written as plain SVG (no external artwork, no filters).

    OUT=/tmp/icons python3 docs/brand/make-icons.py     # then copy into apps/*/data (README.md)
"""
import math, os

OUT = os.environ.get("OUT", "build/icons")

INK = "#1b1b1d"
PAPER = "#f7f6f2"
BRASS = "#b39260"      # the brand brass
BRASS_HI = "#d2b583"   # lit side of the brass
BRASS_LO = "#8f6e3c"   # shaded side of the brass
BRASS_DK = "#5c4523"   # engraving in brass
SYM = "#2e3436"        # symbolic icons


def f(x):
    s = f"{x:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def pol(cx, cy, r, deg):
    a = math.radians(deg)
    return cx + r * math.sin(a), cy - r * math.cos(a)   # 0 deg = up, clockwise


def ang(cx, cy, x, y):
    return math.degrees(math.atan2(x - cx, -(y - cy)))


def doc(size, body, note, defs=""):
    d = f"<defs>{defs}</defs>" if defs else ""
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" width="{size}" height="{size}">\n'
            f'  <!-- {note} Original artwork (hand-written geometry), MIT like the rest of the project. -->\n'
            f'  {d}{body}\n</svg>\n')


def circ(cx, cy, r):
    return (f"M{f(cx - r)} {f(cy)}A{f(r)} {f(r)} 0 1 1 {f(cx + r)} {f(cy)}"
            f"A{f(r)} {f(r)} 0 1 1 {f(cx - r)} {f(cy)}Z")


def annulus(cx, cy, r0, r1):
    return circ(cx, cy, r1) + circ(cx, cy, r0)


def lin(id_, x0, y0, x1, y1, stops):
    s = "".join(f'<stop offset="{o}" stop-color="{c}"{"" if a is None else f" stop-opacity={chr(34)}{a}{chr(34)}"}/>'
                for o, c, a in stops)
    return (f'<linearGradient id="{id_}" x1="{f(x0)}" y1="{f(y0)}" x2="{f(x1)}" y2="{f(y1)}" '
            f'gradientUnits="userSpaceOnUse">{s}</linearGradient>')


def brass(id_, cx, cy, r):
    """Two-tone brass: lit at the top left, shaded at the bottom right."""
    x0, y0 = pol(cx, cy, r, 315)
    x1, y1 = pol(cx, cy, r, 135)
    return lin(id_, x0, y0, x1, y1, [(0, BRASS_HI, None), (".52", BRASS, None), (1, BRASS_LO, None)])


# ------------------------------------------------------------------ the pendant (shared by both apps)
# cx, cy, R1 (outer limb), limb width, throne scale, ring (centre lift above the limb, r out, r in)
PEND = {
    128: dict(cx=64, cy=74.5, R1=50, limb=6.0, u=.86, ring=(15.6, 4.0, 2.45), lobes=3, neck=11.2),
    32: dict(cx=16, cy=18.6, R1=12.5, limb=2.0, u=.25, ring=(4.0, 1.6, .8), lobes=1, neck=8),
    24: dict(cx=12, cy=14, R1=9.4, limb=1.6, u=.19, ring=(3.0, 1.35, .6), lobes=1, neck=8),
    16: dict(cx=8, cy=9.5, R1=6.25, limb=1.2, u=.13, ring=(2.0, 1.1, .45), lobes=1, neck=8),
}


def throne(cx, top, u, lobes, R1, cy, neck):
    """The kursi: a modest Andalusi lobed profile (concave scallops meeting in small cusps)
    rising from the limb to a round knob that carries the ring."""
    def P(dx, dy):
        return cx + dx * u, top + dy * u
    a = 18.5 if lobes > 1 else 24
    bx, by = pol(cx, cy, R1 - .6 * u, -a)
    if lobes > 1:   # concave sweep, a convex lobe between two cusps, a concave neck
        side = [(-10.2, -3.9), (-6.4, -8.7), (-3.9, -11.2)]
        rad = [(.8, 0), (.6, 1), (.66, 0)]
        kr = 3.9
    else:
        side = [(-4.6, -neck)]
        rad = [(1.05, 0)]
        kr = 4.6
    pts = [(bx, by)] + [P(*q) for q in side]
    d = [f"M{f(pts[0][0])} {f(pts[0][1])}"]
    for (x0, y0), (x1, y1), (k, sw) in zip(pts, pts[1:], rad):
        r = math.hypot(x1 - x0, y1 - y0) * k
        d.append(f"A{f(r)} {f(r)} 0 0 {sw} {f(x1)} {f(y1)}")
    nx, ny = pts[-1]
    d.append(f"A{f(kr * u)} {f(kr * u)} 0 0 1 {f(2 * cx - nx)} {f(ny)}")
    for (x0, y0), (x1, y1), (k, sw) in zip(pts[::-1], pts[-2::-1], rad[::-1]):
        r = math.hypot(x1 - x0, y1 - y0) * k
        d.append(f"A{f(r)} {f(r)} 0 0 {sw} {f(2 * cx - x1)} {f(y1)}")
    d.append("Z")
    knob = (cx, top - neck * u)
    return "".join(d), knob, kr * u


def pendant(size, p, face_dark):
    """Shadow, ring, throne and the brass limb. Returns defs, body and the face (cx, cy, R0)."""
    g = PEND[size]
    cx, cy, R1, limb, u = g["cx"], g["cy"], g["R1"], g["limb"], g["u"]
    R0 = R1 - limb
    top = cy - R1
    lift, ro, ri = g["ring"]
    rcy = top - lift
    big = size == 128
    defs = brass(f"{p}b", cx, cy, R1)
    defs += lin(f"{p}t", cx - 6 * u, rcy - ro, cx + 6 * u, top + 2, [(0, BRASS_HI, None), (1, BRASS, None)])
    o = []
    if big:   # a very soft contact shadow, so the pendant sits on the panel like the square icons
        defs += ('<radialGradient id="%ss"><stop offset="0" stop-opacity=".2"/><stop offset=".55" stop-opacity=".07"/>'
                 '<stop offset="1" stop-opacity="0"/></radialGradient>' % p)
        o.append(f'<ellipse cx="{f(cx)}" cy="{f(cy + R1 + .4)}" rx="{f(R1 * .72)}" ry="2.9" fill="url(#{p}s)"/>')
    # the ring (`urwa), then the throne over its foot
    o.append(f'<path d="{annulus(cx, rcy, ri, ro)}" fill="url(#{p}t)" fill-rule="evenodd"/>')
    td, knob, kr = throne(cx, top, u, g["lobes"], R1, cy, g["neck"])
    o.append(f'<path d="{td}" fill="url(#{p}t)"/>')
    if big:
        o.append(f'<path d="{annulus(cx, rcy, ri, ro)}" fill="none" stroke="{BRASS_DK}" stroke-opacity=".35" stroke-width=".4"/>')
        o.append(f'<path d="{td}" fill="none" stroke="{BRASS_DK}" stroke-opacity=".4" stroke-width=".45"/>')
        # the pin through the knob
        o.append(f'<circle cx="{f(knob[0])}" cy="{f(knob[1])}" r="1.25" fill="{BRASS_LO}" stroke="{BRASS_DK}" stroke-opacity=".5" stroke-width=".35"/>')
    # the limb
    o.append(f'<path d="{annulus(cx, cy, R0, R1)}" fill="url(#{p}b)" fill-rule="evenodd"/>')
    if big:
        # the bezel step and the engraved scale: 72 ticks (5 deg), long every 30 deg
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(R1 - 1.25)}" fill="none" stroke="{BRASS_DK}" stroke-opacity=".38" stroke-width=".4"/>')
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(R1 - 1.65)}" fill="none" stroke="#fff" stroke-opacity=".22" stroke-width=".4"/>')
        t = []
        for i in range(72):
            d = i * 5
            long = d % 30 == 0
            x0, y0 = pol(cx, cy, R0 + (.75 if long else 2.1), d)
            x1, y1 = pol(cx, cy, R1 - 2.0, d)
            t.append(f'M{f(x0)} {f(y0)}L{f(x1)} {f(y1)}')
        o.append(f'<path d="{"".join(t)}" stroke="{BRASS_DK}" stroke-opacity=".6" stroke-width=".45"/>')
        # crisp edges: a dark lip outside, a lit hairline on the inner edge of the limb
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(R1 - .22)}" fill="none" stroke="{BRASS_DK}" stroke-opacity=".55" stroke-width=".45"/>')
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(R0 + .3)}" fill="none" stroke="{BRASS_HI}" stroke-width=".5"/>')
    elif size == 32:
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(R1 - .2)}" fill="none" stroke="{BRASS_DK}" stroke-opacity=".4" stroke-width=".4"/>')
    return defs, "".join(o), (cx, cy, R0)


def face(p, cx, cy, P, dark, size):
    if dark:
        stops = [(0, "#262628", None), (1, "#121214", None)]
    else:
        stops = [(0, "#fcfbf8", None), (1, "#efebe2", None)]
    defs = lin(f"{p}f", 0, cy - P, 0, cy + P, stops)
    o = f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(P)}" fill="url(#{p}f)"/>'
    # where the plate sits in the limb: a hairline of shadow
    sw = .5 if size == 128 else .4
    o += (f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(P - sw / 2)}" fill="none" stroke="#000" '
          f'stroke-opacity="{".45" if dark else ".22"}" stroke-width="{f(sw)}"/>')
    return defs, o


# ------------------------------------------------------------------ Center: the universal plate
def meridian(cx, cy, P, h, sgn):
    """Circle through both poles (cx +- P, cy) crossing the vertical diameter at angle h."""
    y = P * math.tan(math.radians(h) / 2)
    k = (P * P - y * y) / (2 * y)
    return math.hypot(P, k), (cx, cy + sgn * k)


def plate_lines(cx, cy, P, steps):
    o = []
    for h in steps:
        for sgn in (1, -1):
            r, _ = meridian(cx, cy, P, h, sgn)
            o.append(f'M{f(cx - P)} {f(cy)}A{f(r)} {f(r)} 0 0 {1 if sgn > 0 else 0} {f(cx + P)} {f(cy)}')
    return o


def plate_parallels(cx, cy, P, steps):
    o = []
    for dlt in steps:
        a = P * math.tan(math.radians(dlt) / 2)
        rho = (P * P - a * a) / (2 * a)
        xi = P * P / (a + rho)
        yi = math.sqrt(max(P * P - xi * xi, 0))
        for sgn in (1, -1):
            o.append(f'M{f(cx + sgn * xi)} {f(cy - yi)}A{f(rho)} {f(rho)} 0 0 {0 if sgn > 0 else 1} '
                     f'{f(cx + sgn * xi)} {f(cy + yi)}')
    return o


def center(size):
    p = f"c{size}"
    defs, body, (cx, cy, R0) = pendant(size, p, True)
    fd, fo = face(p, cx, cy, R0, True, size)
    defs += fd
    o = [fo]
    if size == 128:
        P = R0 - 1.7                   # the plate's own edge, a brass hairline
        fine = plate_lines(cx, cy, P, (15, 45, 75))
        main = plate_lines(cx, cy, P, (30, 60))
        para = plate_parallels(cx, cy, P, (30, 60))
        # fine meridians stop short of the poles, so the convergence stays a clean point
        defs += (f'<mask id="{p}m" maskUnits="userSpaceOnUse" x="0" y="0" width="128" height="128">'
                 f'<rect width="128" height="128" fill="#fff"/>'
                 f'<circle cx="{f(cx - P)}" cy="{f(cy)}" r="6.5" fill="#000"/><circle cx="{f(cx + P)}" cy="{f(cy)}" r="6.5" fill="#000"/>'
                 f'<circle cx="{f(cx)}" cy="{f(cy)}" r="4.4" fill="#000"/></mask>'
                 f'<mask id="{p}h" maskUnits="userSpaceOnUse" x="0" y="0" width="128" height="128">'
                 f'<rect width="128" height="128" fill="#fff"/><circle cx="{f(cx)}" cy="{f(cy)}" r="4.4" fill="#000"/></mask>')
        o.append(f'<path d="{"".join(fine)}" fill="none" stroke="{PAPER}" stroke-opacity=".42" stroke-width=".46" mask="url(#{p}m)"/>')
        o.append(f'<path d="{"".join(para)}" fill="none" stroke="{PAPER}" stroke-opacity=".6" stroke-width=".56"/>')
        o.append(f'<path d="{"".join(main)}" fill="none" stroke="{PAPER}" stroke-opacity=".95" stroke-width=".95"/>')
        o.append(f'<path d="M{f(cx)} {f(cy - P)}V{f(cy + P)}" stroke="{PAPER}" stroke-width="1" mask="url(#{p}h)"/>')
        o.append(f'<path d="M{f(cx - P)} {f(cy)}H{f(cx + P)}" stroke="{PAPER}" stroke-width="1.6" mask="url(#{p}h)"/>')
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(P)}" fill="none" stroke="{BRASS}" stroke-width=".7"/>')
        # the poles: two brass points where every meridian meets
        for sx in (-1, 1):
            o.append(f'<circle cx="{f(cx + sx * P)}" cy="{f(cy)}" r="1.05" fill="{BRASS_HI}"/>')
        # the centre pin, in a hairline collar
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="3.2" fill="none" stroke="{BRASS}" stroke-opacity=".9" stroke-width=".45"/>')
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="2.05" fill="url(#{p}b)"/>')
        note = ("Andalus Center: al-Zarqali's universal plate (al-safiha, Toledo, c. 1070), paper on ink, "
                "in a brass pendant with its throne and ring.")
    else:
        # drawn for the size: the limb, the lens of meridians meeting at the poles, the equator, the pin
        h, sw, sw0, dot = {32: (64, .95, 1.0, 1.45), 24: (64, .85, .9, 1.15), 16: (68, .8, .8, .85)}[size]
        P = R0
        o.append(f'<path d="{"".join(plate_lines(cx, cy, P + .2, (h,)))}" fill="none" stroke="{PAPER}" '
                 f'stroke-opacity=".93" stroke-width="{f(sw)}"/>')
        gap = dot + (.85 if size > 16 else .6)
        defs += (f'<mask id="{p}h" maskUnits="userSpaceOnUse" x="0" y="0" width="{size}" height="{size}">'
                 f'<rect width="{size}" height="{size}" fill="#fff"/><circle cx="{f(cx)}" cy="{f(cy)}" r="{f(gap)}" fill="#000"/></mask>')
        o.append(f'<path d="M{f(cx - P)} {f(cy)}H{f(cx + P)}" stroke="{PAPER}" stroke-width="{f(sw0)}" mask="url(#{p}h)"/>')
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(dot)}" fill="{BRASS_HI}"/>')
        note = f"Andalus Center ({size} px, drawn for this size): the universal plate in its brass pendant."
    return doc(size, body + "".join(o), note, defs)


# ------------------------------------------------------------------ Studio: the equatorium
# 128: deferent offset (off, angle oa) and radius rd (of the inner face), epicycle at ea (radius re),
# planet at pa on the epicycle; the faint second orbit offset at oa2 with its planet at pa2
BIG_STUDIO = dict(off=.22, oa=150, rd=.64, ea=35, re=8.0, pa=20, oa2=280, pa2=215)
# small sizes: orbit offset (off, angle oa), radius rd (of the face), planet angle pa on the orbit
SMALL_STUDIO = {
    32: dict(off=.26, oa=150, rd=.56, pa=40, sw=1.1, pr=2.6, gap=.4, tw=.9, tend=.9, earth=.95),
    24: dict(off=.26, oa=150, rd=.56, pa=40, sw=.95, pr=2.0, gap=.35, tw=.8, tend=.9, earth=.8),
    16: dict(off=.26, oa=150, rd=.56, pa=40, sw=.85, pr=1.45, gap=.3, tw=.75, tend=.8, earth=.6),
}

def studio(size):
    p = f"s{size}"
    defs, body, (cx, cy, R0) = pendant(size, p, False)
    fd, fo = face(p, cx, cy, R0, False, size)
    defs += fd
    o = [fo]
    if size == 128:
        S1, S0 = R0 - 1.7, R0 - 6.2           # the zodiac scale on the inner face
        Q = S0 - 1.4
        o.append(f'<path d="{circ(cx, cy, S1)}{circ(cx, cy, S0)}" fill="none" stroke="{INK}" stroke-opacity=".42" stroke-width=".42"/>')
        t5, t30 = [], []
        for i in range(72):
            d = i * 5
            if d % 30 == 0:
                x0, y0 = pol(cx, cy, S0, d)
                t30.append(f'M{f(x0)} {f(y0)}L{f(pol(cx, cy, S1, d)[0])} {f(pol(cx, cy, S1, d)[1])}')
            else:
                x0, y0 = pol(cx, cy, S1 - 1.6, d)
                t5.append(f'M{f(x0)} {f(y0)}L{f(pol(cx, cy, S1, d)[0])} {f(pol(cx, cy, S1, d)[1])}')
        o.append(f'<path d="{"".join(t5)}" stroke="{INK}" stroke-opacity=".32" stroke-width=".38"/>')
        o.append(f'<path d="{"".join(t30)}" stroke="{INK}" stroke-opacity=".5" stroke-width=".45"/>')
        # the eccentric deferent, its centre off the Earth along the line of apsides
        B = BIG_STUDIO
        D = pol(cx, cy, B["off"] * Q, B["oa"])
        Rd = B["rd"] * Q
        a0 = pol(cx, cy, S0, B["oa"])
        a1 = pol(cx, cy, S0, B["oa"] + 180)
        o.append(f'<path d="M{f(a0[0])} {f(a0[1])}L{f(a1[0])} {f(a1[1])}" stroke="{INK}" stroke-opacity=".22" '
                 f'stroke-width=".4" stroke-dasharray="1.2 1.6"/>')
        # another planet on its own circle (faint)
        D2 = pol(cx, cy, .1 * Q, B["oa2"])
        r2 = .37 * Q
        o.append(f'<circle cx="{f(D2[0])}" cy="{f(D2[1])}" r="{f(r2)}" fill="none" stroke="{INK}" stroke-opacity=".45" stroke-width=".55"/>')
        q2 = pol(*D2, r2, B["pa2"])
        o.append(f'<circle cx="{f(q2[0])}" cy="{f(q2[1])}" r="2.6" fill="url(#{p}f)"/>')
        o.append(f'<circle cx="{f(q2[0])}" cy="{f(q2[1])}" r="1.55" fill="{INK}"/>')
        o.append(f'<circle cx="{f(D[0])}" cy="{f(D[1])}" r="{f(Rd)}" fill="none" stroke="{INK}" stroke-width="1.9"/>')
        # the epicycle riding on the deferent, and the planet on the epicycle
        E = pol(*D, Rd, B["ea"])
        re = B["re"]
        Pl = pol(*E, re, B["pa"])
        th = ang(cx, cy, *Pl)
        T = pol(cx, cy, S0, th)
        o.append(f'<circle cx="{f(E[0])}" cy="{f(E[1])}" r="{f(re)}" fill="url(#{p}f)" stroke="{INK}" stroke-width="1.5"/>')
        o.append(f'<circle cx="{f(E[0])}" cy="{f(E[1])}" r="1.05" fill="{INK}"/>')
        # the thread: from the Earth through the planet to the scale, where it is read
        o.append(f'<path d="M{f(cx)} {f(cy)}L{f(T[0])} {f(T[1])}" stroke="{BRASS_LO}" stroke-width=".8" stroke-linecap="round"/>')
        m0, m1 = pol(cx, cy, S0, th), pol(cx, cy, S1, th)
        o.append(f'<path d="M{f(m0[0])} {f(m0[1])}L{f(m1[0])} {f(m1[1])}" stroke="{BRASS}" stroke-width="1.5"/>')
        # the Earth
        o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="1.7" fill="{INK}"/>')
        # the planet: brass, set off from the engraving by a ring of paper
        defs += brass(f"{p}p", *Pl, 4.6)
        o.append(f'<circle cx="{f(Pl[0])}" cy="{f(Pl[1])}" r="6" fill="url(#{p}f)"/>')
        o.append(f'<circle cx="{f(Pl[0])}" cy="{f(Pl[1])}" r="4.6" fill="url(#{p}p)" stroke="{BRASS_DK}" stroke-opacity=".55" stroke-width=".4"/>')
        note = ("Andalus Studio: the equatorium (Ibn al-Samh of Granada; al-Zarqali): an eccentric deferent, "
                "an epicycle with its brass planet and the thread read on the scale, in a brass pendant.")
    else:
        # drawn for the size: an orbit clearly off the Earth, the brass planet on it, the thread
        g = SMALL_STUDIO[size]
        P = R0
        D = pol(cx, cy, g["off"] * P, g["oa"])
        Rd = g["rd"] * P
        Pl = pol(*D, Rd, g["pa"])
        th = ang(cx, cy, *Pl)
        T = pol(cx, cy, P - g["tend"], th)
        pr = g["pr"]
        o.append(f'<circle cx="{f(D[0])}" cy="{f(D[1])}" r="{f(Rd)}" fill="none" stroke="{INK}" stroke-width="{f(g["sw"])}"/>')
        o.append(f'<path d="M{f(cx)} {f(cy)}L{f(T[0])} {f(T[1])}" stroke="#7d5e30" stroke-width="{f(g["tw"])}" stroke-linecap="round"/>')
        if g["earth"]:
            o.append(f'<circle cx="{f(cx)}" cy="{f(cy)}" r="{f(g["earth"])}" fill="{INK}"/>')
        o.append(f'<circle cx="{f(Pl[0])}" cy="{f(Pl[1])}" r="{f(pr + g["gap"])}" fill="url(#{p}f)"/>')
        x0, y0 = pol(*Pl, pr, 315)
        x1, y1 = pol(*Pl, pr, 135)   # a deeper brass, so the planet holds on the paper at this size
        defs += lin(f"{p}p", x0, y0, x1, y1, [(0, BRASS, None), (1, "#7d5e30", None)])
        o.append(f'<circle cx="{f(Pl[0])}" cy="{f(Pl[1])}" r="{f(pr - .15)}" fill="url(#{p}p)" stroke="{BRASS_DK}" '
                 f'stroke-opacity=".7" stroke-width=".3"/>')
        note = f"Andalus Studio ({size} px, drawn for this size): the eccentric orbit, its brass planet and the thread."
    return doc(size, body + "".join(o), note, defs)


# ------------------------------------------------------------------ symbolic (fills only: GTK recolours fills)
def arc_band(C, r, a1, a2, hw, sweep):
    def pt(rr, a):
        return C[0] + rr * math.cos(a), C[1] + rr * math.sin(a)
    o1, o2 = pt(r + hw, a1), pt(r + hw, a2)
    i1, i2 = pt(r - hw, a1), pt(r - hw, a2)
    return (f"M{f(o1[0])} {f(o1[1])}A{f(r + hw)} {f(r + hw)} 0 0 {sweep} {f(o2[0])} {f(o2[1])}"
            f"L{f(i2[0])} {f(i2[1])}A{f(r - hw)} {f(r - hw)} 0 0 {1 - sweep} {f(i1[0])} {f(i1[1])}Z")


def bar(x0, y0, x1, y1, hw):
    dx, dy = x1 - x0, y1 - y0
    L = math.hypot(dx, dy)
    nx, ny = -dy / L * hw, dx / L * hw
    return (f"M{f(x0 + nx)} {f(y0 + ny)}L{f(x1 + nx)} {f(y1 + ny)}L{f(x1 - nx)} {f(y1 - ny)}"
            f"L{f(x0 - nx)} {f(y0 - ny)}Z")


SYMP = dict(cx=8, cy=9.4, R1=6.4, R0=5.0)


def sym_frame():
    cx, cy, R1, R0 = SYMP["cx"], SYMP["cy"], SYMP["R1"], SYMP["R0"]
    top = cy - R1
    o = [f'<path fill="{SYM}" fill-rule="evenodd" d="{annulus(cx, top - 1.75, .55, 1.3)}"/>',
         f'<path fill="{SYM}" d="M{f(cx - 2.6)} {f(top + .6)}A2.6 2.6 0 0 0 {f(cx - 1.15)} {f(top - .55)}'
         f'A1.15 1.15 0 0 1 {f(cx + 1.15)} {f(top - .55)}A2.6 2.6 0 0 0 {f(cx + 2.6)} {f(top + .6)}Z"/>',
         f'<path fill="{SYM}" fill-rule="evenodd" d="{annulus(cx, cy, R0, R1)}"/>']
    return o, (cx, cy, R0)


def center_symbolic():
    o, (cx, cy, R0) = sym_frame()
    P, hw = R0 + .3, .55
    for sgn in (1, -1):
        r, C = meridian(cx, cy, P, 66, sgn)
        a1 = math.atan2(cy - C[1], (cx - P) - C[0])
        a2 = math.atan2(cy - C[1], (cx + P) - C[0])
        o.append(f'<path fill="{SYM}" d="{arc_band(C, r, a1, a2, hw, 1 if sgn > 0 else 0)}"/>')
    o.append(f'<path fill="{SYM}" d="M{f(cx - P)} {f(cy - hw)}H{f(cx + P)}V{f(cy + hw)}H{f(cx - P)}Z"/>')
    return doc(16, "".join(o), "Andalus Center, symbolic: the pendant and the meridians that meet at the poles, as fills.")


def studio_symbolic():
    o, (cx, cy, R0) = sym_frame()
    g = SMALL_STUDIO[16]
    P = R0
    D = pol(cx, cy, g["off"] * P, g["oa"])
    Rd = g["rd"] * P
    hw, pr = .45, 1.4
    # the orbit, open where the planet sits on it
    gap = math.degrees(2 * math.asin(min((pr + .55) / (2 * Rd), 1)))
    a1, a2 = g["pa"] + gap, g["pa"] - gap + 360
    def pt(r, a):
        return pol(*D, r, a)
    o1, o2, i1, i2 = pt(Rd + hw, a1), pt(Rd + hw, a2), pt(Rd - hw, a1), pt(Rd - hw, a2)
    o.append(f'<path fill="{SYM}" d="M{f(o1[0])} {f(o1[1])}A{f(Rd + hw)} {f(Rd + hw)} 0 1 1 {f(o2[0])} {f(o2[1])}'
             f'L{f(i2[0])} {f(i2[1])}A{f(Rd - hw)} {f(Rd - hw)} 0 1 0 {f(i1[0])} {f(i1[1])}Z"/>')
    Pl = pt(Rd, g["pa"])
    o.append(f'<circle fill="{SYM}" cx="{f(Pl[0])}" cy="{f(Pl[1])}" r="{f(pr)}"/>')
    o.append(f'<circle fill="{SYM}" cx="{f(cx)}" cy="{f(cy)}" r=".75"/>')
    return doc(16, "".join(o), "Andalus Studio, symbolic: the pendant, the eccentric orbit and its planet, as fills.")


def write_all():
    os.makedirs(OUT, exist_ok=True)
    for s in (128, 32, 24, 16):
        open(f"{OUT}/center-{s}.svg", "w").write(center(s))
        open(f"{OUT}/studio-{s}.svg", "w").write(studio(s))
    open(f"{OUT}/center-symbolic.svg", "w").write(center_symbolic())
    open(f"{OUT}/studio-symbolic.svg", "w").write(studio_symbolic())


if __name__ == "__main__":
    write_all()
