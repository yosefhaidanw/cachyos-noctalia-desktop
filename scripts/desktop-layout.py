#!/usr/bin/env python3
"""desktop-layout — switch between ready-made Noctalia desktop-widget layouts.

Layouts live in ~/.config/desktop-layouts/layouts.toml (designed for 2560x1440, scaled to the
output size set there). Applying a layout rewrites only the [desktop_widgets] block (and the
[plugin_settings."…"] tables the layout names) of ~/.local/state/noctalia/settings.toml — the
file the Noctalia widget editor itself writes. Every write is staged, checked with
`noctalia config validate`, then atomically renamed; Noctalia reloads it live.

  desktop-layout next | prev        cycle (Win+Alt+L / Win+Alt+Shift+L)
  desktop-layout set <id>           apply one layout
  desktop-layout pick               choose from a menu (kdialog)
  desktop-layout list | current

A layout may list `plugins = ["author/name", ...]`: those run only while it is shown.
"""
import os
import re
import subprocess
import sys
import time
import tomllib
from pathlib import Path

HOME = Path.home()
LAYOUTS = Path(os.environ.get("DESKTOP_LAYOUTS", HOME / ".config/desktop-layouts/layouts.toml"))
SETTINGS = HOME / ".local/state/noctalia/settings.toml"
STATE = HOME / ".local/state/desktop-layouts/current"
DESIGN_W, DESIGN_H = 2560.0, 1440.0
INT_KEYS = {"background_radius", "background_padding"}  # Noctalia stores these as floats


def load():
    data = tomllib.loads(LAYOUTS.read_text())
    layouts = data.get("layout", [])
    if not layouts:
        sys.exit(f"no [[layout]] in {LAYOUTS}")
    return data, layouts


def tval(key, v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, int) and key in INT_KEYS:
        return f"{float(v)}"
    if isinstance(v, (int, float)):
        return repr(v)
    if isinstance(v, list):
        return "[ " + ", ".join(tval(key, x) for x in v) + " ]"
    s = str(v).replace("\\", "\\\\").replace('"', '\\"')
    return f'"{s}"'


def widgets_block(data, layout):
    out_name = data.get("output", "DP-3")
    ow, oh = float(data.get("width", DESIGN_W)), float(data.get("height", DESIGN_H))
    sx, sy = ow / DESIGN_W, oh / DESIGN_H
    ws = layout.get("widget", [])
    lines = ["[desktop_widgets]", "schema_version = 2", "widget_order = ["]
    lines.append(",\n".join(f'    "{w["id"]}@{out_name}"' for w in ws))
    lines += ["]", "", "    [desktop_widgets.grid]", "    cell_size = 16", "    major_interval = 4",
              "    visible = true", ""]
    for w in ws:
        key = f'desktop_widgets.widget."{w["id"]}@{out_name}"'
        lines += [f"    [{key}]",
                  f"    box_height = {float(w['h']) * sy}",
                  f"    box_width = {float(w['w']) * sx}",
                  f"    cx = {float(w['cx']) * sx}",
                  f"    cy = {float(w['cy']) * sy}",
                  f'    output = "{out_name}"',
                  f"    placement_height = {oh}",
                  f"    placement_width = {ow}",
                  f"    rotation = {float(w.get('rotation', 0.0))}",
                  f'    type = "{w["type"]}"', ""]
        st = w.get("settings", {})
        if st:
            lines.append(f"        [{key}.settings]")
            lines += [f"        {k} = {tval(k, st[k])}" for k in sorted(st)]
            lines.append("")
    return "\n".join(lines) + "\n"


def replace_table(text, header_re, new_block):
    """Replace the column-0 table matching header_re (up to the next column-0 header)."""
    m = re.search(header_re, text, re.M)
    if not m:
        return text.rstrip("\n") + "\n\n" + new_block if new_block else text
    nxt = re.compile(r"^\[", re.M).search(text, m.end())
    end = nxt.start() if nxt else len(text)
    return text[: m.start()] + new_block + ("\n" if new_block and nxt else "") + text[end:]


def apply(data, layout):
    text = SETTINGS.read_text() if SETTINGS.exists() else ""
    block = widgets_block(data, layout)
    if re.search(r"^\[desktop_widgets\]", text, re.M):
        m = re.search(r"^\[desktop_widgets\]", text, re.M)
        nxt = re.compile(r"^\[(?!desktop_widgets)", re.M).search(text, m.end())
        end = nxt.start() if nxt else len(text)
        text = text[: m.start()] + block + ("\n" if nxt else "") + text[end:]
    else:
        text = text.rstrip("\n") + "\n\n" + block
    for pid, ps in layout.get("plugin_settings", {}).items():
        hdr = f'[plugin_settings."{pid}"]'
        body = hdr + "\n" + "".join(f"{k} = {tval(k, v)}\n" for k, v in ps.items())
        text = replace_table(text, r"^" + re.escape(hdr) + r"\s*$", body)
    staged = SETTINGS.with_name(".settings.toml.desktop-layout")
    staged.write_text(text)
    chk = subprocess.run(["noctalia", "config", "validate", str(staged)], capture_output=True, text=True)
    if chk.returncode != 0:
        staged.unlink(missing_ok=True)
        sys.exit("validation failed, settings.toml untouched:\n" + chk.stdout + chk.stderr)
    os.replace(staged, SETTINGS)
    STATE.parent.mkdir(parents=True, exist_ok=True)
    STATE.write_text(layout["id"] + "\n")


def enabled_plugins():
    r = subprocess.run(["noctalia", "msg", "plugins", "list"], capture_output=True, text=True)
    return {ln.split()[0] for ln in r.stdout.splitlines() if ln.rstrip().endswith(" enabled")}


def plugin_msg(verb, pid):
    for _ in range(3):  # a burst of IPC calls can fail with EAGAIN
        if subprocess.run(["noctalia", "msg", "plugins", verb, pid], capture_output=True).returncode == 0:
            return True
        time.sleep(1)
    return False


def switch(data, layouts, layout):
    """On-demand plugins (a layout's `plugins = [...]`) run only while that layout is shown:
    enable the new layout's before its widgets appear, disable the others after theirs are gone."""
    on_demand = {p for l in layouts for p in l.get("plugins", [])}
    want = set(layout.get("plugins", []))
    have = enabled_plugins() if on_demand else set()
    started = [p for p in sorted(want - have) if plugin_msg("enable", p)]
    if started:
        for _ in range(20):  # wait until Noctalia lists them as enabled (first export takes a moment)
            if set(started) <= enabled_plugins():
                break
            time.sleep(0.5)
        time.sleep(1.0)  # let Noctalia finish writing its own [plugins] change to settings.toml
    apply(data, layout)
    stop = sorted((on_demand - want) & have)
    if stop:
        time.sleep(1.0)
        for p in stop:
            plugin_msg("disable", p)


def notify(layout, i, n):
    subprocess.run(["notify-send", "-a", "Desktop Layouts", "-i", layout.get("icon", "preferences-desktop-wallpaper"),
                    "-t", "1800", f"{layout['name']}  ({i + 1}/{n})", layout.get("description", "")],
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def main():
    data, layouts = load()
    ids = [l["id"] for l in layouts]
    cmd = sys.argv[1] if len(sys.argv) > 1 else "next"
    cur = STATE.read_text().strip() if STATE.exists() else ""
    i = ids.index(cur) if cur in ids else -1
    if cmd == "list":
        for l in layouts:
            print(("* " if l["id"] == cur else "  ") + f'{l["id"]:<12} {l["name"]} — {l.get("description", "")}')
        return
    if cmd == "current":
        print(cur or "(none)")
        return
    if cmd in ("next", "prev"):
        i = (i + (1 if cmd == "next" else -1)) % len(layouts)
    elif cmd == "set" and len(sys.argv) > 2 and sys.argv[2] in ids:
        i = ids.index(sys.argv[2])
    elif cmd == "pick":
        args = ["kdialog", "--title", "Desktop Layouts", "--default", layouts[max(i, 0)]["name"],
                "--menu", "Choose a desktop layout (Win+Alt+L cycles):"]
        for l in layouts:
            args += [l["id"], f'{l["name"]} — {l.get("description", "")}']
        r = subprocess.run(args, capture_output=True, text=True)
        if r.returncode != 0 or r.stdout.strip() not in ids:
            return
        i = ids.index(r.stdout.strip())
    else:
        sys.exit(__doc__)
    switch(data, layouts, layouts[i])
    notify(layouts[i], i, len(layouts))


if __name__ == "__main__":
    main()
