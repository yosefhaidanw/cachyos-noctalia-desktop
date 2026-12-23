#!/usr/bin/env python3
"""pack.py design_dir: makes data/*.txt from the design pages (design_dir holds evalpage.py and e/index.html).

The drawings are not written by hand: change the design, then run this again.
  data/<machine>.txt  one display list for all variants of a machine; how to read a line: list.rs
  data/colors.txt     every colour, for the six colour sets, dark and light, lamp on and off"""
import json, subprocess, sys, tempfile
from pathlib import Path

design = Path(sys.argv[1]).resolve()
tools = Path(__file__).resolve().parent
data = tools.parent / "data"
data.mkdir(exist_ok=True)
VARIANTS = {
    "tower": [f"gpufans={g}&fans={f}" for g in range(4) for f in range(4)],
    "laptop": [f"gpu={g}&fans={f}{a}" for g, a in ((0, ""), (1, ""), (1, "&awake=1")) for f in range(3)],
    "mini": [""],
    "handheld": [""],
    "aio": [""],
    "neutral": ["gpu=0", "gpu=1"],
}
PALETTES = ["glass", "sand", "mute", "rose", "olive", "copper"]


def run(script, jobs):
    """{name: what the script returns}"""
    with tempfile.TemporaryDirectory() as t:
        r = subprocess.run([sys.executable, str(design / "evalpage.py"), t, str(tools / script)] + [f"e/index.html?{q}={n}" for q, n in jobs], cwd=design)
        if r.returncode:
            raise SystemExit(r.returncode)
        return {n: json.loads((Path(t) / n).read_text()) for _, n in jobs}


def merge(lists):
    """Several nearly equal lists as one: [(set of lists it is in, line)], every list keeps its own order."""
    out = []
    for i, new in enumerate(lists):
        old = [l for _, l in out]
        n, m = len(old), len(new)
        lcs = [[0] * (m + 1) for _ in range(n + 1)]
        for a in range(n - 1, -1, -1):
            for b in range(m - 1, -1, -1):
                lcs[a][b] = lcs[a + 1][b + 1] + 1 if old[a] == new[b] else max(lcs[a + 1][b], lcs[a][b + 1])
        a = b = 0
        res = []
        while a < n or b < m:
            if a < n and b < m and old[a] == new[b]:
                res.append((out[a][0] | 1 << i, old[a]))
                a, b = a + 1, b + 1
            elif b >= m or (a < n and lcs[a + 1][b] >= lcs[a][b + 1]):
                res.append(out[a])
                a += 1
            else:
                res.append((1 << i, new[b]))
                b += 1
        out = res
    for i, l in enumerate(lists):
        assert [x for s, x in out if s >> i & 1] == l
    return out


def num(v):
    return f"{v:.4f}".rstrip("0").rstrip(".")


total = 0
for kind, variants in VARIANTS.items():
    got = list(run("shape.js", [(f"page=home&floor=1&machine={kind}&{v}", f"{i}.json") for i, v in enumerate(variants)]).values())
    full = (1 << len(got)) - 1
    lines = []
    for i, g in enumerate(got):
        m = g["meta"]
        lines.append(f"V {i} gpu={int(m['gpu'])} gpufans={m['gpufans']} fans={m['fans']} awake={int(m['awake'])}")
        lines.append("N " + " ".join(num(v) for v in (m["x"], m["y"], m["off"], m["k"], m["z0"], m["s"], m["f0"], m["reach"], int(m["up"]))))
        lines.append("G " + " ".join(str(v) for p in ("a", "c0", "e", "mid") for v in m[p]))
        lines += ["S " + " ".join(num(c) for p in s for c in p) for s in m["solids"]]
        lines.append("O " + m["foot"])
        if m["clip"]:
            lines.append("I " + m["clip"])
        for p, t in m["tags"].items():
            lines.append(f"T {p} {t['side']} {t['at'][0]} {t['at'][1]} {t['y']} {t['ex']}")
        for p, a in m["areas"].items():
            lines.append(f"A {p} {int(a['clip'])} {a['d']}")
            if a["in"]:
                lines.append(f"B {p} 1 {a['in']}")
        for p, t in m["mark"].items():
            lines.append(f"M {p} {t[0]} {t[1]}")
    for part in ("body", "mirror", "lights"):
        lines.append(f"= {part}")
        for s, l in merge([g[part] for g in got]):
            lines.append(("" if s == full else f"{s:x}") + "|" + l)
    text = "\n".join(lines) + "\n"
    (data / f"{kind}.txt").write_text(text)
    total += len(text)
    print(kind, len(got), "variants", len(text))

looks = [(p, t, l) for p in PALETTES for t in ("dark", "light") for l in ("on", "off")]
got = run("colors.js", [(f"page=home&floor=1&pal={p}&theme={t}&light={l}", f"{p}{t}{l}.json") for p, t, l in looks])
rows = ["# columns: glass sand mute rose olive copper, each: dark lit, dark unlit, light lit, light unlit"]
cells = [got[f"{p}{t}{l}.json"] for p, t, l in looks]
for n in cells[0][0]:
    rows.append(f"scene {n} " + " ".join(c[0][n] for c in cells))
for i, where in enumerate(("body", "flatbody", "mirror", "flatmirror")):
    for n in cells[0][1][i]:
        v = [c[1][i][n] for c in cells]
        if i and v == [c[1][i - 1][n] for c in cells]:
            continue  # the same as in the block before
        rows.append(f"{where} {n} " + " ".join(v))
text = "\n".join(rows) + "\n"
(data / "colors.txt").write_text(text)
print("colors", len(text), "together", total + len(text))
