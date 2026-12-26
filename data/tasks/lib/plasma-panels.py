#!/usr/bin/env python3
"""Plasma's panels back into its layout file, with their widgets and settings (desktop-menu.sh).

restore <file from before> <file of now> <plasmashellrc from before or ""> <plasmashellrc of now> <menu>
  Every panel of the file from before that is not there now is put back as it was, with the
  containments its widgets own (the system tray). An id something else uses by now gets a new one.
  <menu>: JSON [[group, key, before, ours], ...], the right-click menu's lines to give back.
  Prints "panels <n>" (put back), "own" (a panel is there now: nothing is added beside it),
  "changed <key>" for a menu line the person changed.
has <file>: exit 0 when the file has a panel.
Plasma must not run meanwhile: it writes the file from its memory when it ends.
"""
import json, os, re, sys


def groups(text):
    """[(header line, [lines after it])]; the part before the first header has the header """
    out = [("", [])]
    for l in text.splitlines():
        t = l.strip()
        if t.startswith("[") and t.endswith("]"):
            out.append((t, []))
        else:
            out[-1][1].append(l)
    return out


def text_of(gs):
    out = []
    for h, ls in gs:
        while ls and not ls[-1].strip():
            ls = ls[:-1]
        if h:
            out.append("\n".join([h] + ls))
        elif ls:
            out.append("\n".join(ls))
    return "\n\n".join(out) + "\n"


def values(gs):
    out = {}
    for h, ls in gs:
        for l in ls:
            if "=" in l:
                k, _, v = l.partition("=")
                out[(h, k.strip())] = v
    return out


TOP = re.compile(r"\[Containments\]\[(\d+)\]$")
APPLET = re.compile(r"\[Applets\]\[(\d+)\]")


def panels(gs):
    return [TOP.match(h).group(1) for h, ls in gs if TOP.match(h) and any(l.strip() == "plugin=org.kde.panel" for l in ls)]


def of(gs, ids):
    heads = tuple(f"[Containments][{i}]" for i in ids)
    return [(h, ls) for h, ls in gs if h.startswith(heads)]


def ids_in(gs):
    out = set()
    for h, _ in gs:
        m = re.match(r"\[Containments\]\[(\d+)\]", h)
        if m:
            out.add(int(m.group(1)))
        out.update(int(x) for x in APPLET.findall(h))
    return out


def write(path, text):
    path = os.path.realpath(path)
    mode = os.stat(path).st_mode & 0o777 if os.path.exists(path) else 0o600
    with open(path + ".andalus-new", "w", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        os.fsync(f.fileno())
    os.chmod(path + ".andalus-new", mode)
    os.replace(path + ".andalus-new", path)


def read(p):
    try:
        return open(p, encoding="utf-8").read()
    except OSError:
        return ""


def main():
    if sys.argv[1] == "has":
        sys.exit(0 if panels(groups(read(sys.argv[2]))) else 1)
    was_text, now_path, view_was, view_now, menu = read(sys.argv[2]), sys.argv[3], sys.argv[4], sys.argv[5], json.loads(sys.argv[6])
    was, now = groups(was_text), groups(read(now_path))
    # 1. the right-click menu
    cur, old = values(now), values(was)
    for g, k, before, ours in menu:
        if "[ActionPlugins]" not in g or cur.get((g, k)) == before:
            continue
        if cur.get((g, k)) != ours:
            print("changed", k)
            continue
        ls = next(ls for h, ls in now if h == g)
        at = next(i for i, l in enumerate(ls) if l.partition("=")[0].strip() == k)
        if before is None:
            del ls[at]
        else:
            ls[at] = f"{k}={before}"
    now = [(h, ls) for h, ls in now if not ("[ActionPlugins]" in h and not any(l.strip() for l in ls) and h not in {x for x, _ in was})]
    # 2. the panels
    lost = panels(was)
    if panels(now):
        if [p for p in lost if p not in panels(now)]:
            print("own")
        lost = []
    new_id = {}
    if lost:
        back = of(was, lost)
        # up to Plasma 6.5 the system tray is a containment of its own
        trays = [l.partition("=")[2].strip() for _, ls in back for l in ls if l.startswith("SystrayContainmentId=")]
        # one that was left behind without its panel is the same tray, not somebody else's
        now = [(h, ls) for h, ls in now if not h.startswith(tuple(f"[Containments][{t}]" for t in trays) or ("\0",))]
        back = of(was, lost + trays)
        used = ids_in(now)
        top = max(used | ids_in(was) | {0})
        for i in sorted(ids_in(back) & used):
            top += 1
            new_id[str(i)] = str(top)
        num = lambda i: new_id.get(i, i)
        for h, ls in back:
            h = re.sub(r"(\[(?:Containments|Applets)\]\[)(\d+)", lambda m: m.group(1) + num(m.group(2)), h)
            out = []
            for l in ls:
                k, eq, v = l.partition("=")
                if k == "AppletOrder":
                    v = ";".join(num(x) for x in v.split(";"))
                elif k == "SystrayContainmentId":
                    v = num(v.strip())
                out.append(k + eq + v)
            now.append((h, out))
        print("panels", len(lost))
        # their height, place and floating are in plasmashellrc
        if view_was:
            a, b = groups(read(view_was)), groups(read(view_now))
            have = {h for h, _ in b}
            for h, ls in a:
                m = re.match(r"(\[PlasmaViews\]\[Panel )(\d+)(\].*)", h)
                if m and m.group(2) in lost:
                    h = m.group(1) + num(m.group(2)) + m.group(3)
                    if h not in have:
                        b.append((h, ls))
            if values(b) != values(groups(read(view_now))):
                write(view_now, text_of(b))
    # the same settings as before: the very same file
    write(now_path, was_text if values(now) == values(was) and {h for h, _ in now} == {h for h, _ in was} else text_of(now))


main()
