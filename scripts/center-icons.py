#!/usr/bin/env python3
"""Draw Andalus Center's bundled symbolic icons in one style: a 16 px grid, 1.5 px lines with
round ends, outlines rather than solid shapes. The status set (studio-status-*, studio-update*,
studio-tip, studio-help-circle, studio-cpu, studio-exclamation) is the reference and stays as it
is; this script writes all the others (scripts/center-icons.py, then cargo build).

GTK recolours the *fill* of a symbolic icon, so every line is written as filled geometry: a
straight line is a capsule, an arc a ring segment with round ends, a circle or a rounded
rectangle an outline ring (even-odd). Each piece is a <path> of its own, so pieces overlap
without cutting holes into each other.

    scripts/center-icons.py [out-dir]    default: apps/andalus-center/data/icons/scalable/actions
"""
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "apps", "andalus-center", "data", "icons", "scalable", "actions")
W = 0.75  # half the line width


def f(x):
    return ("%.3f" % x).rstrip("0").rstrip(".")


def P(d, evenodd=False):
    return (d, evenodd)


def line(ax, ay, bx, by, r=W):
    """a straight line with round ends"""
    dx, dy = bx - ax, by - ay
    n = math.hypot(dx, dy)
    nx, ny = -dy / n * r, dx / n * r
    p = [(ax + nx, ay + ny), (bx + nx, by + ny), (bx - nx, by - ny), (ax - nx, ay - ny)]
    return P(f"M{f(p[0][0])} {f(p[0][1])}L{f(p[1][0])} {f(p[1][1])}"
             f"A{f(r)} {f(r)} 0 0 0 {f(p[2][0])} {f(p[2][1])}L{f(p[3][0])} {f(p[3][1])}"
             f"A{f(r)} {f(r)} 0 0 0 {f(p[0][0])} {f(p[0][1])}Z")


def poly(*pts, closed=False):
    """a polyline: one line per segment (the round ends make the joins)"""
    pts = list(pts) + ([pts[0]] if closed else [])
    return [line(*pts[i], *pts[i + 1]) for i in range(len(pts) - 1)]


def dot(cx, cy, r=1.0):
    return P(f"M{f(cx - r)} {f(cy)}A{f(r)} {f(r)} 0 0 1 {f(cx + r)} {f(cy)}A{f(r)} {f(r)} 0 0 1 {f(cx - r)} {f(cy)}Z")


def circle(cx, cy, r):
    """a round outline"""
    a, b = r + W, r - W
    return P(f"M{f(cx - a)} {f(cy)}A{f(a)} {f(a)} 0 1 0 {f(cx + a)} {f(cy)}A{f(a)} {f(a)} 0 1 0 {f(cx - a)} {f(cy)}Z"
             f"M{f(cx - b)} {f(cy)}A{f(b)} {f(b)} 0 1 0 {f(cx + b)} {f(cy)}A{f(b)} {f(b)} 0 1 0 {f(cx - b)} {f(cy)}Z", True)


def ellipse(cx, cy, rx, ry):
    """an oval outline"""
    def e(a, b):
        return f"M{f(cx - a)} {f(cy)}A{f(a)} {f(b)} 0 1 0 {f(cx + a)} {f(cy)}A{f(a)} {f(b)} 0 1 0 {f(cx - a)} {f(cy)}Z"
    return P(e(rx + W, ry + W) + e(rx - W, ry - W), True)


def arc(cx, cy, r, a0, a1):
    """part of a circle from angle a0 to a1 (degrees, clockwise on screen from +x), round ends"""
    span = (a1 - a0) % 360
    large = 1 if span > 180 else 0
    R, q = r + W, r - W

    def pt(rad, a):
        t = math.radians(a)
        return cx + rad * math.cos(t), cy + rad * math.sin(t)
    o1, o2, i2, i1 = pt(R, a0), pt(R, a1), pt(q, a1), pt(q, a0)
    return P(f"M{f(o1[0])} {f(o1[1])}A{f(R)} {f(R)} 0 {large} 1 {f(o2[0])} {f(o2[1])}"
             f"A{f(W)} {f(W)} 0 0 1 {f(i2[0])} {f(i2[1])}"
             f"A{f(q)} {f(q)} 0 {large} 0 {f(i1[0])} {f(i1[1])}"
             f"A{f(W)} {f(W)} 0 0 1 {f(o1[0])} {f(o1[1])}Z")


def _rr(x, y, w, h, r):
    r = max(0.0, min(r, w / 2, h / 2))
    if r == 0:
        return f"M{f(x)} {f(y)}H{f(x + w)}V{f(y + h)}H{f(x)}Z"
    return (f"M{f(x + r)} {f(y)}H{f(x + w - r)}A{f(r)} {f(r)} 0 0 1 {f(x + w)} {f(y + r)}V{f(y + h - r)}"
            f"A{f(r)} {f(r)} 0 0 1 {f(x + w - r)} {f(y + h)}H{f(x + r)}A{f(r)} {f(r)} 0 0 1 {f(x)} {f(y + h - r)}"
            f"V{f(y + r)}A{f(r)} {f(r)} 0 0 1 {f(x + r)} {f(y)}Z")


def rect(x, y, w, h, r=1.5):
    """a rounded rectangle outline; x, y, w, h are the line's centre"""
    return P(_rr(x - W, y - W, w + 2 * W, h + 2 * W, r + W) + _rr(x + W, y + W, w - 2 * W, h - 2 * W, max(r - W, 0)), True)


def solid(d):
    return P(d)


def svg(*parts):
    flat = []
    for p in parts:
        flat.extend(p if isinstance(p, list) else [p])
    body = "".join(f'<path d="{d}"{" fill-rule=\"evenodd\"" if ev else ""}/>' for d, ev in flat)
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><g fill="#2e3436">{body}</g></svg>\n'


def gear(cx=8, cy=8, teeth=8, ro=6.5, ri=4.9, hole=2.0):
    pts = []
    step = 360 / teeth
    for k in range(teeth):
        a = k * step - 90
        for da, r in ((-step / 2 + 6, ri), (-step / 4 + 1, ro), (step / 4 - 1, ro), (step / 2 - 6, ri)):
            t = math.radians(a + da)
            pts.append((cx + r * math.cos(t), cy + r * math.sin(t)))
    return [poly(*pts, closed=True), circle(cx, cy, hole)]


def star(cx, cy, ro, ri):
    pts = []
    for k in range(10):
        r = ro if k % 2 == 0 else ri
        t = math.radians(-90 + k * 36)
        pts.append((cx + r * math.cos(t), cy + r * math.sin(t)))
    return poly(*pts, closed=True)


def monitor():
    return [rect(1.75, 2.25, 12.5, 8.75, 1.75), line(8, 11, 8, 13.5), line(5, 13.75, 11, 13.75)]


def page(lines):
    return [poly((3.25, 1.75), (9.25, 1.75), (12.75, 5.25), (12.75, 14.25), (3.25, 14.25), closed=True),
            poly((9.25, 1.75), (9.25, 5.25), (12.75, 5.25))] + [line(5.75, y, 10.25, y) for y in lines]


def gamepad():
    return [rect(1.75, 4.5, 12.5, 7.25, 3.6), line(4, 8.1, 6.75, 8.1), line(5.4, 6.75, 5.4, 9.5), dot(10.25, 7.4, 0.95), dot(11.9, 9.1, 0.95)]


def clock_hands():
    return poly((8, 4.75), (8, 8), (10.25, 9.5))


def circ_arrow():
    # a ring open at the top right, an arrowhead at its end (refresh, clockwise)
    return [arc(8, 8, 5.75, 0, 318), poly((14.25, 1.75), (14.25, 5.5), (10.75, 5.5))]


ICONS = {
    "applications-engineering": [poly((2.5, 13.5), (13.5, 13.5), (2.5, 2.5), closed=True), poly((5.25, 10.75), (8.5, 10.75), (5.25, 7.5), closed=True)],
    "applications-games": gamepad(),
    "applications-graphics": [circle(8, 8, 6.25), dot(5.4, 6.6, 1.05), dot(8, 4.9, 1.05), dot(10.6, 6.6, 1.05), circle(9.6, 10.6, 1.1)],
    "applications-science": [poly((6.25, 2), (6.25, 6.25), (2.6, 12.4), (3.6, 14.25), (12.4, 14.25), (13.4, 12.4), (9.75, 6.25), (9.75, 2)),
                             line(5, 1.75, 11, 1.75), line(4.75, 10.25, 11.25, 10.25)],
    "applications-system": gear(),
    "applications-utilities": [rect(1.75, 5.75, 12.5, 7.75, 1.5), poly((5.75, 5.75), (5.75, 3.25), (10.25, 3.25), (10.25, 5.75)), line(1.75, 9.25, 14.25, 9.25)],
    "application-x-executable": [rect(1.75, 2.75, 12.5, 10.5, 2), line(1.75, 5.75, 14.25, 5.75), poly((5.25, 8), (7.25, 9.5), (5.25, 11))],
    "archive": [rect(1.75, 2.5, 12.5, 3.5, 1), rect(2.75, 6, 10.5, 7.75, 1.25), line(6.5, 8.75, 9.5, 8.75)],
    "audio-input-microphone": [rect(5.75, 1.75, 4.5, 7.75, 2.25), arc(8, 7.25, 4.5, 0, 180), line(8, 11.75, 8, 14.25)],
    "audio-volume-high": [poly((1.75, 6), (4.5, 6), (8, 2.75), (8, 13.25), (4.5, 10), (1.75, 10), closed=True), arc(8.25, 8, 2.9, -50, 50), arc(8.25, 8, 5.75, -52, 52)],
    "audio-wave": [poly((1.75, 8), (3.5, 8), (5, 4.5), (7, 11.5), (9, 3), (11, 13), (12.5, 8), (14.25, 8))],
    "bluetooth": [poly((4.25, 4.75), (11.25, 10.9), (8, 14), (8, 2), (11.25, 5.1), (4.25, 11.25))],
    "camera-video": [rect(1.75, 4.25, 8.5, 7.5, 1.75), poly((10.25, 7), (14.25, 4.75), (14.25, 11.25), (10.25, 9), closed=True)],
    "chat-message-new": [rect(1.75, 2.25, 12.5, 9, 2.25), poly((4.5, 11.25), (3.75, 14), (7.5, 11.25)), line(8, 4.5, 8, 9), line(5.75, 6.75, 10.25, 6.75)],
    "code": [poly((5, 4.5), (1.75, 8), (5, 11.5)), poly((11, 4.5), (14.25, 8), (11, 11.5)), line(9.25, 3.25, 6.75, 12.75)],
    "computer": [rect(3, 3, 10, 7.25, 1.25), line(1.25, 12.75, 14.75, 12.75)],
    "dialog-password": [circle(5.25, 10.75, 2.75), line(7.2, 8.8, 13.5, 2.5), line(10.5, 5.5, 12.25, 7.25)],
    "document-edit": [poly((10.5, 2.5), (13.5, 5.5), (5.5, 13.5), (2.25, 13.75), (2.5, 10.5), closed=True), line(9, 4, 12, 7)],
    "document-open": [poly((1.75, 12.75), (1.75, 3.25), (6, 3.25), (7.5, 4.75), (12.25, 4.75), (12.25, 7)),
                      poly((1.75, 12.75), (4, 7), (14.5, 7), (12.25, 12.75), closed=True)],
    "document-open-recent": [arc(8, 8, 6, 200, 160), poly((2.35, 3.6), (2.35, 6.0), (4.75, 6.0)), clock_hands()],
    "document-save": [line(8, 1.75, 8, 10), poly((4.75, 6.75), (8, 10), (11.25, 6.75)), poly((2, 10.5), (2, 13.75), (14, 13.75), (14, 10.5))],
    "drive-harddisk": [rect(1.75, 4.25, 12.5, 7.5, 2), dot(11.25, 8, 1), line(4.25, 8, 7.75, 8)],
    "edit-clear-all": [line(1.75, 4, 9.5, 4), line(1.75, 8, 7.25, 8), line(1.75, 12, 9.5, 12), line(10.75, 7, 14.25, 10.5), line(14.25, 7, 10.75, 10.5)],
    "edit-clear": [poly((5.25, 3.25), (14.25, 3.25), (14.25, 12.75), (5.25, 12.75), (1.5, 8), closed=True), line(7.75, 5.75, 11.75, 10.25), line(11.75, 5.75, 7.75, 10.25)],
    "edit-copy": [rect(5.25, 5.25, 9, 9, 1.75), poly((1.75, 10.25), (1.75, 3.25), (3.25, 1.75), (10.25, 1.75))],
    "edit-undo": [poly((5, 2.75), (1.75, 6), (5, 9.25)), line(1.75, 6, 10, 6), arc(10, 9.75, 3.75, -90, 90), line(10, 13.5, 6, 13.5)],
    "education": [poly((8, 2.75), (15, 6), (8, 9.25), (1, 6), closed=True), poly((4, 7.5), (4, 11), (8, 13), (12, 11), (12, 7.5)), line(15, 6, 15, 10)],
    "emblem-system": gear(),
    "folder-download": [poly((1.75, 3), (6, 3), (7.5, 4.5), (14.25, 4.5), (14.25, 13), (1.75, 13), closed=True), line(8, 6.75, 8, 11), poly((6, 9.25), (8, 11), (10, 9.25))],
    "folder-music": [circle(4.5, 12, 1.9), circle(11.6, 10.6, 1.9), line(6.4, 12, 6.4, 3.75), line(13.5, 10.6, 13.5, 2.3), line(6.4, 3.75, 13.5, 2.3)],
    "font-x-generic": [poly((1.75, 13.5), (5.5, 2.75), (9.25, 13.5)), line(3.2, 9.75, 7.8, 9.75), circle(12, 11.1, 2.1), line(14.1, 8.75, 14.1, 13.5)],
    "gpu": [rect(1.75, 3.25, 12.5, 8.5, 1.5), circle(6.5, 7.5, 2.25), dot(11, 7.5, 0.95), line(4, 13.75, 9.5, 13.75)],
    "input-gaming": gamepad(),
    "input-keyboard": [rect(1.25, 3.75, 13.5, 8.5, 1.75)] + [dot(x, 6.6, 0.85) for x in (4, 6.67, 9.33, 12)] + [line(4.5, 9.4, 11.5, 9.4)],
    "input-mouse": [rect(4.25, 1.75, 7.5, 12.5, 3.75), line(8, 4.25, 8, 6.5)],
    "input-touchpad": [rect(1.75, 2.75, 12.5, 10.5, 1.75), line(1.75, 9.75, 14.25, 9.75), line(8, 9.75, 8, 13.25)],
    "layers": [poly((8, 2), (14.25, 5.25), (8, 8.5), (1.75, 5.25), closed=True), poly((1.75, 8.25), (8, 11.5), (14.25, 8.25)), poly((1.75, 11.25), (8, 14.5), (14.25, 11.25))],
    "go-next": [poly((5.5, 2.5), (11, 8), (5.5, 13.5))],
    "go-previous": [poly((10.5, 2.5), (5, 8), (10.5, 13.5))],
    "list-remove": [line(3, 8, 13, 8)],
    "media-optical": [circle(8, 8, 6.25), circle(8, 8, 1.75)],
    "network-server": [rect(1.75, 1.75, 12.5, 5, 1.25), rect(1.75, 9.25, 12.5, 5, 1.25), dot(4.5, 4.25, 0.9), dot(4.5, 11.75, 0.9), line(8, 4.25, 11.5, 4.25), line(8, 11.75, 11.5, 11.75)],
    "network-wired": [rect(5.75, 1.75, 4.5, 3.5, 1), line(8, 5.25, 8, 8), line(3.5, 8, 12.5, 8), line(3.5, 8, 3.5, 10.75), line(12.5, 8, 12.5, 10.75),
                      rect(1.75, 10.75, 3.5, 3.5, 1), rect(10.75, 10.75, 3.5, 3.5, 1)],
    "network-wireless": [dot(8, 12.9, 1.15), arc(8, 12.9, 3.6, 225, 315), arc(8, 12.9, 6.6, 228, 312), arc(8, 12.9, 9.6, 232, 308)],
    "object-select": [poly((3, 8.5), (6.5, 12), (13, 4.5))],
    "open-menu": [line(2.25, 4, 13.75, 4), line(2.25, 8, 13.75, 8), line(2.25, 12, 13.75, 12)],
    "package-x-generic": [poly((8, 1.75), (14, 4.75), (14, 11.25), (8, 14.25), (2, 11.25), (2, 4.75), closed=True), poly((2, 4.75), (8, 7.75), (14, 4.75)), line(8, 7.75, 8, 14.25)],
    "power-profile-performance": [arc(8, 9.5, 6.25, 150, 30), line(8, 9.5, 11, 6.5), dot(8, 9.5, 1.2)],
    "preferences-desktop-appearance": [circle(8, 8, 6.25), solid("M8 2.75A5.25 5.25 0 0 1 8 13.25Z")],
    "preferences-desktop-display": monitor()[:1] + [dot(x, y, 0.9) for y in (5.25, 8) for x in (5, 8, 11)] + monitor()[1:],
    "preferences-system": [line(1.75, 4.5, 8.25, 4.5), circle(10, 4.5, 1.75), line(11.75, 4.5, 14.25, 4.5),
                           line(1.75, 11.5, 4.25, 11.5), circle(6, 11.5, 1.75), line(7.75, 11.5, 14.25, 11.5)],
    "preferences-system-time": [circle(8, 8, 6.25), clock_hands()],
    "printer": [rect(1.75, 5.75, 12.5, 5.5, 1.5), poly((4.25, 5.75), (4.25, 1.75), (11.75, 1.75), (11.75, 5.75)), poly((4.25, 9.5), (4.25, 14.25), (11.75, 14.25), (11.75, 9.5))],
    "profile": [circle(8, 5.25, 2.75), arc(8, 14.25, 5.75, 180, 360), line(2.25, 14.25, 13.75, 14.25)],
    "security-high": [poly((8, 1.5), (13.5, 3.5), (13.5, 8), (8, 14.5), (2.5, 8), (2.5, 3.5), closed=True), poly((5.5, 8), (7.25, 9.75), (10.5, 6.25))],
    "starred": [star(8, 8.6, 6.6, 2.9)],
    "system-lock-screen": [rect(2.75, 7.25, 10.5, 7, 1.75), arc(8, 5.25, 3.25, 180, 360), line(4.75, 5.25, 4.75, 7.25), line(11.25, 5.25, 11.25, 7.25), dot(8, 10.75, 1.05)],
    "system-reboot": [arc(8, 8.75, 5.75, 300, 240), line(8, 1.75, 8, 7.25)],
    "system-run": [circle(8, 8, 6.25), poly((6.5, 5.25), (10.75, 8), (6.5, 10.75), closed=True)],
    "system-search": [circle(6.75, 6.75, 4.75), line(10.25, 10.25, 14, 14)],
    "text-x-generic": page([8.5, 11.25]),
    "tools": [arc(10.25, 5.75, 3.6, 25, 245), line(2.75, 13.25, 7.7, 8.3)],
    "troubleshoot": [rect(1.75, 4.25, 12.5, 9.5, 1.75), poly((5.75, 4.25), (5.75, 2.25), (10.25, 2.25), (10.25, 4.25)), line(8, 6.75, 8, 11.25), line(5.75, 9, 10.25, 9)],
    "user-home": [poly((1.75, 7.75), (8, 2.25), (14.25, 7.75)), poly((3.25, 6.5), (3.25, 14), (12.75, 14), (12.75, 6.5)), poly((6.5, 14), (6.5, 10), (9.5, 10), (9.5, 14))],
    "user-trash": [line(1.75, 4, 14.25, 4), poly((5.75, 4), (5.75, 2), (10.25, 2), (10.25, 4)), poly((3.25, 4), (4.25, 14.25), (11.75, 14.25), (12.75, 4)), line(6.75, 7, 6.75, 11.5), line(9.25, 7, 9.25, 11.5)],
    "utilities-terminal": [rect(1.75, 2.25, 12.5, 11.5, 2), poly((4.5, 6), (6.75, 8), (4.5, 10)), line(8.25, 10.25, 11.25, 10.25)],
    "video-display": monitor(),
    "view-grid": [rect(1.75, 1.75, 5, 5, 1.25), rect(9.25, 1.75, 5, 5, 1.25), rect(1.75, 9.25, 5, 5, 1.25), rect(9.25, 9.25, 5, 5, 1.25)],
    "view-list-bullet": [dot(2.75, y, 1.05) for y in (4, 8, 12)] + [line(5.75, y, 14, y) for y in (4, 8, 12)],
    "view-refresh": circ_arrow(),
    "vm": [rect(1.75, 2.25, 12.5, 8.5, 1.75), rect(4.5, 4.75, 7, 3.5, 0.75), line(8, 10.75, 8, 13.5), line(5, 13.75, 11, 13.75)],
    "web-browser": [circle(8, 8, 6.25), line(1.75, 8, 14.25, 8), ellipse(8, 8, 2.6, 6.25)],
    "x-office-address-book": [rect(2.75, 1.75, 10.5, 12.5, 1.5), line(5.25, 1.75, 5.25, 14.25), circle(9.5, 6.5, 1.6), arc(9.5, 11.75, 2.75, 180, 360)],
    "x-office-document": page([7.25, 9.75, 12.25]),
}

if __name__ == "__main__":
    for name, parts in ICONS.items():
        with open(os.path.join(OUT, f"studio-{name}-symbolic.svg"), "w") as fh:
            fh.write(svg(*parts))
    # the arrows' right-to-left variants (GTK picks them in Arabic): each the other's picture
    for name, other in (("go-next", "go-previous"), ("go-previous", "go-next")):
        with open(os.path.join(OUT, f"studio-{name}-symbolic-rtl.svg"), "w") as fh:
            fh.write(svg(*ICONS[other]))
    print("wrote", len(ICONS), "icons to", os.path.normpath(OUT))
