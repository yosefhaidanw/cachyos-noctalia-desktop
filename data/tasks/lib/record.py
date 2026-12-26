#!/usr/bin/env python3
"""What a desktop task found before it changed anything, so that Undo can put it back.

lib/common.sh calls it (`records`); a task only lists what it may change, one "<kind>|<path>" each:
  file   a file that is the task's: put back whole; changed by the person since: left as it is, said
  live   a file programs keep rewriting while the task's change is in effect (Noctalia's config):
         put back whole, the version of now goes to ~/Backups first
  ini    a file many programs share ([group], key=value): only the keys the task changed go back,
         and only where they still have the task's value
  thunar Thunar's settings (xfconf): as ini, one property at a time, through xfconf while it runs
  dir    a folder the task (or what it starts) makes: moved to ~/Backups when it was not there before
  copy   only remembered: the task puts it back itself (`keys` gives what changed)

The record is $STATE/record.json with the files as they were in $STATE/before/. It is made before
the run's first change ("begin") and holds from the first apply until the undo: applying again adds
to what is the task's, never to what was there before. An apply that was cut off is closed by the
next command ("start/" is still there). Nothing here deletes a file of the person's: what goes away
is what the task made, or it is moved to ~/Backups.
"""
import hashlib, json, os, shutil, subprocess, sys, time
import xml.etree.ElementTree as ET

HOME = os.environ["HOME"]
STATE = sys.argv[2]
REC = os.path.join(STATE, "record.json")
START = os.path.join(STATE, "start")
TASK = os.path.basename(STATE)


def tell(key, *args):
    """a line for the engine, which says it in the person's language (apply.rs, `task_said`)"""
    print("@andalus " + "\t".join((key,) + args), flush=True)


def short(p):
    return "~" + p[len(HOME):] if p.startswith(HOME + "/") else p


def real(kind, p):
    """a shared file that is a link (kept in a dotfiles folder) is changed where it really is"""
    return os.path.realpath(p) if kind in ("ini", "thunar", "copy") else p


def item(r, p):
    i = (r or {"items": {}})["items"]
    return i.get(p) or i.get(os.path.realpath(p)) or {}


def load():
    try:
        return json.load(open(REC, encoding="utf-8"))
    except (OSError, ValueError):
        return None


def save(r):
    os.makedirs(STATE, exist_ok=True)
    with open(REC + ".new", "w", encoding="utf-8") as f:
        json.dump(r, f, ensure_ascii=False, indent=1)
        f.flush()
        os.fsync(f.fileno())
    os.replace(REC + ".new", REC)


def read(p):
    """b"..." a file, "link:<to>" a symbolic link, None: not there"""
    if os.path.islink(p):
        return "link:" + os.readlink(p)
    try:
        with open(p, "rb") as f:
            return f.read()
    except OSError:
        return None


def mark(v):
    if v is None or isinstance(v, str):
        return v
    return "sha:" + hashlib.sha256(v).hexdigest()


def mode_of(p):
    try:
        return os.stat(p).st_mode & 0o777
    except OSError:
        return 0o644


def put(p, v, mode=0o644):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    new = p + ".andalus-new"
    if os.path.lexists(new):
        os.remove(new)
    if isinstance(v, str):
        os.symlink(v[5:], new)
    else:
        with open(new, "wb") as f:
            f.write(v)
        os.chmod(new, mode)
    os.replace(new, p)


_aside = None


def aside(p, move=False):
    """a copy (or the thing itself) into ~/Backups/andalus-<task>-undo-<time>/"""
    global _aside
    if _aside is None:
        base = os.path.join(HOME, "Backups", f"andalus-{TASK}-undo-{time.strftime('%Y%m%d-%H%M%S')}")
        _aside, n = base, 1
        while os.path.exists(_aside):
            n += 1
            _aside = f"{base}-{n}"
    to = os.path.join(_aside, os.path.relpath(p, HOME) if p.startswith(HOME + "/") else p.lstrip("/"))
    os.makedirs(os.path.dirname(to), exist_ok=True)
    if move:
        shutil.move(p, to)
    elif os.path.isdir(p) and not os.path.islink(p):
        shutil.copytree(p, to, symlinks=True)
    else:
        shutil.copy2(p, to, follow_symlinks=False)
    return to


# --- the shared files, key by key ---------------------------------------------------------------
def ini(v):
    """{(group line, key): value}, in order"""
    out, g = {}, ""
    if isinstance(v, bytes):
        for l in v.decode("utf-8", "surrogateescape").splitlines():
            t = l.strip()
            if t.startswith("[") and t.endswith("]"):
                g = t
            elif "=" in l and not t.startswith(("#", ";")):
                k, _, x = l.partition("=")
                out.setdefault((g, k.strip()), x.strip())
    return out


def ini_put(v, changes):
    """the text with these keys set (None: taken out; a group left empty by that goes too)"""
    lines = v.decode("utf-8", "surrogateescape").splitlines() if isinstance(v, bytes) else []
    for (g, k), x in changes.items():
        at = 0 if g == "" else next((i + 1 for i, l in enumerate(lines) if l.strip() == g), None)
        if at is None:
            if x is None:
                continue
            if lines and lines[-1].strip():
                lines.append("")
            lines.append(g)
            at = len(lines)
        end = next((i for i in range(at, len(lines)) if lines[i].strip().startswith("[") and lines[i].strip().endswith("]")), len(lines))
        hit = next((i for i in range(at, end) if "=" in lines[i] and lines[i].partition("=")[0].strip() == k), None)
        if x is not None:
            if hit is not None:
                lines[hit] = f"{k}={x}"
            else:
                while end > at and not lines[end - 1].strip():
                    end -= 1
                lines.insert(end, f"{k}={x}")
        elif hit is not None:
            del lines[hit]
            if g and not any(l.strip() for l in lines[at:end - 1]):
                del lines[at - 1:end - 1]
    while lines and not lines[-1].strip():
        lines.pop()
    return ("\n".join(lines) + "\n").encode("utf-8", "surrogateescape") if lines else b""


def thunar(v):
    """{("", property): "type|value"}"""
    out = {}
    if isinstance(v, bytes):
        try:
            root = ET.fromstring(v)
        except ET.ParseError:
            return out
        for p in root.findall("property"):
            if p.get("value") is not None:
                out[("", p.get("name"))] = f"{p.get('type')}|{p.get('value')}"
    return out


def thunar_put(path, changes, was):
    def q(*a):
        return subprocess.run(["xfconf-query", "-c", "thunar", *a], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0

    if shutil.which("xfconf-query") and q("-l"):
        for (_, n), x in changes.items():
            t, _, val = (x or "").partition("|")
            q("-p", "/" + n, "-n", "-t", t, "-s", val) if x else q("-p", "/" + n, "-r")
        return
    v = read(path)
    root = ET.fromstring(v) if isinstance(v, bytes) else ET.Element("channel", {"name": "thunar", "version": "1.0"})
    for (_, n), x in changes.items():
        p = next((p for p in root.findall("property") if p.get("name") == n), None)
        if x is None:
            if p is not None:
                root.remove(p)
            continue
        if p is None:
            p = ET.SubElement(root, "property", {"name": n})
        t, _, val = x.partition("|")
        p.set("type", t)
        p.set("value", val)
    ET.indent(root, "  ")
    whole = lambda t: ET.canonicalize(t, strip_text=True)
    if isinstance(was, bytes) and whole(ET.tostring(root, encoding="unicode")) == whole(was.decode()):
        put(path, was, mode_of(path))   # the same settings: the very same file
        return
    put(path, ('<?xml version="1.0" encoding="UTF-8"?>\n\n' + ET.tostring(root, encoding="unicode") + "\n").encode(), mode_of(path))


def keyed(kind, path):
    return thunar if kind == "thunar" or path.endswith("/thunar.xml") else ini


# --- the record -----------------------------------------------------------------------------------
def fresh(items, legacy):
    shutil.rmtree(STATE, ignore_errors=True)
    r = {"version": 1, "applied": False, "legacy": legacy, "time": int(time.time()), "items": {}}
    add(r, items)
    return r


def add(r, items):
    for kind, path in items:
        path = real(kind, path)
        if path in r["items"]:
            continue
        if kind == "dir":
            r["items"][path] = {"kind": kind, "was": os.path.lexists(path)}
            continue
        v = read(path)
        e = {"kind": kind, "was": mark(v), "mode": mode_of(path), "made": missing(path)}
        if isinstance(v, bytes):
            e["file"] = str(len(r["items"]))
            os.makedirs(os.path.join(STATE, "before"), exist_ok=True)
            with open(os.path.join(STATE, "before", e["file"]), "wb") as f:
                f.write(v)
        r["items"][path] = e


def missing(path):
    """the folders above it that are not there yet"""
    out, d = [], os.path.dirname(path)
    while d.startswith(HOME + "/") and not os.path.isdir(d):
        out.append(d)
        d = os.path.dirname(d)
    return out


def before(e):
    if e["was"] is None or e["was"].startswith("link:"):
        return e["was"]
    with open(os.path.join(STATE, "before", e["file"]), "rb") as f:
        return f.read()


def begin(items, first):
    """before the run's first change; also the start of a task run by hand"""
    r = load()
    if r is None or (not r["applied"] and first):
        r = fresh(items, not first)
    close(r)
    add(r, items)
    save(r)
    return r


def start(items, first):
    r = load()
    # (made at the start of this run, or the one in effect; an older, unused one never is)
    if r is None:
        r = begin(items, first)
    close(r)
    add(r, items)
    r["applied"] = True
    save(r)
    os.makedirs(START, exist_ok=True)
    for i, (path, e) in enumerate(r["items"].items()):
        if e["kind"] != "dir":
            v = read(path)
            if isinstance(v, bytes):
                with open(os.path.join(START, str(i)), "wb") as f:
                    f.write(v)
            elif v is not None:
                with open(os.path.join(START, f"{i}.link"), "w") as f:
                    f.write(v)
    open(os.path.join(START, "ready"), "w").close()


def close(r):
    """what the task changed since `start` is the task's"""
    if not os.path.isdir(START):
        return
    if os.path.exists(os.path.join(START, "ready")):
        for i, (path, e) in enumerate(r["items"].items()):
            if e["kind"] == "dir":
                continue
            old = read(os.path.join(START, str(i)))
            if old is None and os.path.exists(os.path.join(START, f"{i}.link")):
                old = open(os.path.join(START, f"{i}.link")).read()
            now = read(path)
            if e["kind"] in ("ini", "thunar", "copy"):
                a, b = keyed(e["kind"], path)(old), keyed(e["kind"], path)(now)
                ours = {tuple(k): v for k, v in e.get("ours", [])}
                ours.update({k: b.get(k) for k in {**a, **b} if a.get(k) != b.get(k)})
                e["ours"] = [[list(k), v] for k, v in ours.items()]
                e["left"] = mark(now)
            elif mark(old) != mark(now) or "left" not in e and mark(now) != e["was"]:
                e["left"] = mark(now)
        save(r)
    shutil.rmtree(START, ignore_errors=True)


def tidy(e):
    for d in e.get("made", []):
        try:
            os.rmdir(d)
        except OSError:
            break


def undo(r):
    for path, e in reversed(list(r["items"].items())):
        kind = e["kind"]
        if kind == "copy":
            continue
        if kind == "dir":
            if not e["was"] and os.path.lexists(path):
                tell("undo_kept_copy", short(path), short(aside(path, move=True)))
            continue
        if "left" not in e:
            continue
        now, was = read(path), before(e)
        if mark(now) == e["was"]:
            tidy(e)
            continue
        if kind in ("ini", "thunar"):
            parse = keyed(kind, path)
            old, cur, back, kept = parse(was), parse(now), {}, []
            for k, x in ((tuple(k), x) for k, x in e.get("ours", [])):
                if cur.get(k) == old.get(k):
                    continue
                if cur.get(k) != x:
                    kept.append(k[1])
                else:
                    back[k] = old.get(k)
            if kind == "thunar":
                if back:
                    thunar_put(path, back, was)
            elif back:
                new = ini_put(now, back)
                if was is not None and ini(new) == old:
                    new = was   # the same settings: the very same file
                if was is None and not new.strip():
                    os.remove(path)
                    tidy(e)
                else:
                    put(path, new, mode_of(path))
            if kept:
                tell("undo_changed", f"{', '.join(kept[:4])}{' …' if len(kept) > 4 else ''} ({short(path)})")
            continue
        if mark(now) != e["left"]:
            if kind == "file":
                if now is None:
                    # the person removed it
                    continue
                tell("undo_changed", short(path))
                continue
            if now is not None:
                tell("undo_kept_copy", short(path), short(aside(path)))
        if was is None:
            if now is not None:
                os.remove(path)
            tidy(e)
        else:
            put(path, was, e["mode"])


def main():
    cmd = sys.argv[1]
    if cmd == "keys":      # keys <state> <path>: [[group, key, before, ours], ...] of a "copy" item
        r = load()
        close(r)
        e = item(r, sys.argv[3])
        old = keyed("copy", sys.argv[3])(before(e))
        print(json.dumps([[k[0], k[1], old.get(tuple(k)), v] for k, v in e.get("ours", [])]))
    elif cmd == "file":    # file <state> <path>: where the copy from before is ("" none)
        e = item(load(), sys.argv[3])
        print(os.path.join(STATE, "before", e["file"]) if "file" in e else "")
    elif cmd == "was":     # was <state> <path>: exit 0 when it was there before
        e = item(load(), sys.argv[3])
        sys.exit(0 if e.get("was") else 1)
    elif cmd == "state":   # state <state>: none | legacy | waiting | applied
        r = load()
        print("none" if r is None else "legacy" if r["legacy"] else "applied" if r["applied"] else "waiting")
    elif cmd == "end":
        r = load()
        if r:
            close(r)
    elif cmd == "undo":
        r = load()
        close(r)
        undo(r)
    elif cmd == "forget":
        shutil.rmtree(STATE, ignore_errors=True)
    else:
        items = [tuple(a.split("|", 1)) for a in sys.argv[4:]]
        {"begin": begin, "start": start}[cmd](items, sys.argv[3] == "1")


main()
