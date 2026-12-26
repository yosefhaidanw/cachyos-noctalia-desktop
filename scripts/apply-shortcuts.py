#!/usr/bin/env python3
"""Apply the Windows-style global shortcuts through KDE's kglobalaccel D-Bus API.

Run inside the user's Plasma (Wayland) session, NOT as root:
    python3 scripts/apply-shortcuts.py
Requires: python-dbus. The noctalia-*.desktop files from dotfiles/ must already be in
~/.local/share/applications (restore-dotfiles.sh does that) and `kbuildsycoca6` must have run.
Safe to re-run. A bare Win tap is handled by keyd (system/etc/keyd/default.conf), not here.
"""
import json
import os
import re
import sys

META, ALT, SHIFT, CTRL = 0x10000000, 0x08000000, 0x02000000, 0x04000000
K = {
    "Tab": 0x01000001, "Esc": 0x01000000, "Print": 0x01000009, "Space": 0x20,
    "Up": 0x01000013, "Down": 0x01000015, "Left": 0x01000012, "Right": 0x01000014,
    **{f"F{n}": 0x01000030 + n - 1 for n in range(1, 13)},
}

# The key itself when a shortcut is modifiers only ("Alt+Shift": hold Alt, tap Shift, or the other
# way round; KWin fires it on release, and only when no other key was pressed in between)
MODIFIER_KEY = {"Shift": 0x01000020, "Ctrl": 0x01000021, "Meta": 0x01000022, "Alt": 0x01000023}

def key(spec):
    """'Meta+Shift+S' -> Qt key code int."""
    code = 0
    parts = [p.strip() for p in spec.split("+")]
    if len(parts) > 1 and all(p in MODIFIER_KEY for p in parts):
        *held, last = parts
        return sum({"Meta": META, "Alt": ALT, "Shift": SHIFT, "Ctrl": CTRL}[p] for p in held) | MODIFIER_KEY[last]
    for part in parts:
        p = part.strip()
        if p == "Meta": code |= META
        elif p == "Alt": code |= ALT
        elif p == "Shift": code |= SHIFT
        elif p == "Ctrl": code |= CTRL
        elif p in K: code |= K[p]
        elif len(p) == 1: code |= ord(p.upper())
        else: raise ValueError(p)
    return code

# (component, action id, friendly name, [shortcuts])  -- [] clears the action
SHORTCUTS = [
    # KWin
    ("kwin", "Show Desktop", "Peek at Desktop", []),            # hides Noctalia too -> replaced by MinimizeAll
    ("kwin", "MinimizeAll", "Minimize all windows", ["Meta+D", "Meta+M"]),
    ("kwin", "Window Maximize", "Maximize Window", ["Meta+Up"]),
    ("kwin", "Window Minimize", "Minimize Window", ["Meta+Down"]),
    ("kwin", "Window Quick Tile Top", "Quick Tile Window to the Top", []),
    ("kwin", "Window Quick Tile Bottom", "Quick Tile Window to the Bottom", []),
    ("kwin", "Window Quick Tile Left", "Quick Tile Window to the Left", ["Meta+Left"]),
    ("kwin", "Window Quick Tile Right", "Quick Tile Window to the Right", ["Meta+Right"]),
    ("kwin", "Overview", "Toggle Overview", ["Meta+Tab"]),
    ("kwin", "Walk Through Windows", "Walk Through Windows", ["Alt+Tab"]),
    ("kwin", "Walk Through Windows (Reverse)", "Walk Through Windows (Reverse)", ["Alt+Shift+Tab"]),
    ("kwin", "Window Close", "Close Window", ["Alt+F4"]),
    # Plasma: no Kickoff exists any more; free Meta and Alt+F1
    ("plasmashell", "activate application launcher", "Activate Application Launcher", []),
    ("plasmashell", "show-on-mouse-pos", "Show Clipboard Items at Mouse Position", []),
    # Keyboard layout
    ("KDE Keyboard Layout Switcher", "Switch to Next Keyboard Layout", "Switch to Next Keyboard Layout", ["Meta+Space", "Alt+Shift"]),
    # Meta+Alt+L opens Andalus Studio's layouts; with two layouts "last-used" == "next" (Meta+Space)
    ("KDE Keyboard Layout Switcher", "Switch to Last-Used Keyboard Layout", "Switch to Last-Used Keyboard Layout", []),
    # Apps (desktop-file components use action "_launch")
    ("thunar.desktop", "_launch", "File Explorer", ["Meta+E"]),
    ("io.missioncenter.MissionCenter.desktop", "_launch", "Mission Center", ["Ctrl+Shift+Esc"]),
    ("org.kde.spectacle.desktop", "_launch", "Spectacle", ["Print"]),
    ("org.kde.spectacle.desktop", "RectangularRegionScreenShot", "Capture Rectangular Region", ["Meta+Shift+S"]),
    ("org.kde.krunner.desktop", "_launch", "KRunner", ["Alt+Space", "Meta+R"]),
    # Noctalia (hidden .desktop launchers in ~/.local/share/applications)
    ("noctalia-launcher.desktop", "_launch", "Noctalia Launcher", ["Alt+F1"]),
    ("noctalia-search.desktop", "_launch", "Noctalia Search", ["Meta+S"]),
    ("noctalia-control-center.desktop", "_launch", "Noctalia Control Center", ["Meta+A"]),
    ("noctalia-notifications.desktop", "_launch", "Noctalia Notifications", ["Meta+N"]),
    ("noctalia-clipboard.desktop", "_launch", "Noctalia Clipboard", ["Meta+V"]),
    ("noctalia-session.desktop", "_launch", "Noctalia Power Menu", ["Meta+X"]),
    ("noctalia-wallpaper.desktop", "_launch", "Noctalia Wallpapers", []),   # replaced by Andalus Studio
    ("noctalia-widgets-edit.desktop", "_launch", "Edit Desktop Widgets", []),   # replaced by Andalus Studio
    # Andalus Studio (apps/andalus-desktop): wallpaper carousel, desktop layouts, taskbars.
    # Up to 0.3 it was "andalus-studio": free the old launchers' keys first.
    ("andalus-studio-wallpapers.desktop", "_launch", "Andalus Studio 0.3: Wallpapers", []),
    ("andalus-studio-layouts.desktop", "_launch", "Andalus Studio 0.3: Layouts", []),
    ("andalus-desktop-wallpapers.desktop", "_launch", "Andalus Studio: Wallpapers", ["Meta+Alt+W"]),
    ("andalus-desktop-layouts.desktop", "_launch", "Andalus Studio: Layouts", ["Meta+Alt+L"]),
    ("andalus-desktop-bars.desktop", "_launch", "Andalus Studio: Taskbars", ["Meta+Alt+B"]),
    ("andalus-desktop-widgets.desktop", "_launch", "Andalus Studio: Widgets", ["Meta+Alt+E"]),
]

# The "Alt+F4 like Windows" tweak (data/tasks/alt-f4.sh) moves Alt+F4 to its own KWin script.
ALT_F4 = "Andalus Close Window or Power Menu"

def effective(groups, kwinrc=None):
    """SHORTCUTS for this machine: with the Alt+F4 tweak on, its action keeps the key. With its
    KWin script switched off nothing would answer, so the key goes back to Window Close."""
    path = kwinrc or os.path.join(os.path.dirname(rc_path()), "kwinrc")
    if read_rc(path).get("Plugins", {}).get("andalus-altf4Enabled") != "true":
        return SHORTCUTS
    held = groups.get("kwin", {}).get(ALT_F4, "").split(",")[0].split("\\t")
    if "Alt+F4" not in held:
        return SHORTCUTS
    return [(c, a, f, [] if (c, a) == ("kwin", "Window Close") else k) for c, a, f, k in SHORTCUTS] + [
        ("kwin", ALT_F4, "Close Window or Open the Power Menu", ["Alt+F4"])]

# Launchers that no longer exist: their keys are only freed where an older version registered them.
# Registering them on a fresh system would create empty groups in kglobalshortcutsrc.
LEGACY = {"andalus-studio-wallpapers.desktop", "andalus-studio-layouts.desktop"}

def registered(comp):
    """Has kglobalaccel a group for this component (~/.config/kglobalshortcutsrc)?"""
    rc = os.path.join(os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config"), "kglobalshortcutsrc")
    try:
        lines = open(rc, encoding="utf-8").read().splitlines()
    except OSError:
        return False
    return any(l.strip() in (f"[{comp}]", f"[services][{comp}]") for l in lines)

# Component display names (4th field of the action id is the action's own name).
COMPONENT_NAMES = {
    "kwin": "KWin",
    "plasmashell": "plasmashell",
    "KDE Keyboard Layout Switcher": "Keyboard Layout Switcher",
    "thunar.desktop": "File Explorer",
    "io.missioncenter.MissionCenter.desktop": "Mission Center",
    "org.kde.spectacle.desktop": "Spectacle",
    "org.kde.krunner.desktop": "KRunner",
}

def rc_path():
    return os.path.join(os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config"), "kglobalshortcutsrc")

def read_rc(path=None):
    """kglobalshortcutsrc as {group: {action: value}} (missing file -> {})."""
    groups, cur = {}, None
    try:
        lines = open(path or rc_path(), encoding="utf-8").read().splitlines()
    except OSError:
        return groups
    for l in lines:
        t = l.strip()
        if t.startswith("[") and t.endswith("]"):
            cur = groups.setdefault(t[1:-1], {})
        elif cur is not None and "=" in l:
            k, v = l.split("=", 1)
            cur[k] = v
    return groups

def conflicts(groups, table=SHORTCUTS):
    """Other actions that hold one of the keys this table gives out (KDE then fires only one of
    them, e.g. Plasma's own Alt+F1 launcher widget or Meta+A "next activity").
    Returns [(component, action, component name, friendly name, keys to keep, keys taken)]."""
    ours = {(c, a) for c, a, _, _ in table}
    taken = {k.lower() for _, _, _, keys in table for k in keys}
    out = []
    for g, entries in groups.items():
        services = g.startswith("services][")
        comp = g[len("services]["):] if services else g
        cname = entries.get("_k_friendly_name", comp)
        for action, v in entries.items():
            if action == "_k_friendly_name" or (comp, action) in ours:
                continue
            parts = re.split(r"(?<!\\),", v)   # KConfig writes a comma inside a name as \\,
            have = [k for k in parts[0].split("\\t") if k and k != "none"]
            clash = [k for k in have if k.lower() in taken]
            if clash:
                friendly = parts[2].replace("\\\\,", ",") if len(parts) > 2 else action
                out.append((comp, action, cname, friendly, [k for k in have if k.lower() not in taken], clash))
    return out

def accel():
    import dbus
    bus = dbus.SessionBus()
    return dbus, bus, dbus.Interface(bus.get_object("org.kde.kglobalaccel", "/kglobalaccel"), "org.kde.KGlobalAccel")

def infos():
    """{component: {action: [component's name, action's name, keys, default keys]}} as KDE has them now"""
    dbus, bus, ka = accel()
    out = {}
    for path in ka.allComponents():
        c = dbus.Interface(bus.get_object("org.kde.kglobalaccel", path), "org.kde.kglobalaccel.Component")
        for a, name, comp, cname, _ctx, _cname, keys, default in c.allShortcutInfos():
            out.setdefault(str(comp), {})[str(a)] = [str(cname), str(name), [int(k) for k in keys if int(k)], [int(k) for k in default if int(k)]]
    return out

def give(ka, dbus, comp, action, cname, name, keys):
    aid = dbus.Array([comp, action, cname, name], signature="s")
    ka.doRegister(aid)
    ka.setForeignShortcutKeys(aid, dbus.Array([dbus.Struct((dbus.Array([k, 0, 0, 0], signature="i"),)) for k in keys], signature="(ai)"))

def active(comp, value):
    """the keys in a line of kglobalshortcutsrc"""
    v = value or ""
    v = v if comp.endswith(".desktop") else re.split(r"(?<!\\),", v)[0]
    return [k for k in v.split("\\t") if k and k != "none"]

def undo(codes_file):
    """stdin: [[group line, action, line from before, our line], ...]. Prints what stays, a line each."""
    dbus, _bus, ka = accel()
    try:
        was = json.load(open(codes_file, encoding="utf-8"))
    except (OSError, ValueError):
        was = {}
    here = infos()
    now, back = read_rc(), []
    for group, action, before, ours in json.load(sys.stdin):
        g = group[1:-1]
        comp = g[len("services]["):] if g.startswith("services][") else g
        if action == "_k_friendly_name":
            continue
        cur = active(comp, now.get(g, {}).get(action))
        old = active(comp, before)
        if cur == old and before is not None:
            continue
        if cur != active(comp, ours):
            print(f"{here.get(comp, {}).get(action, ['', action])[1]}: {', '.join(cur) or '-'}")
            continue
        back.append((comp, action, before))
    # first the keys are free, then they are given out: two actions never want the same one
    for comp, action, _ in back:
        if action in here.get(comp, {}):
            give(ka, dbus, comp, action, *here[comp][action][:2], [])
    for comp, action, before in back:
        e = was.get(comp, {}).get(action)
        if e:
            give(ka, dbus, comp, action, *e[:3])
        elif before is None:
            ka.unregister(comp, action)   # KDE did not know it before
        else:
            cname, name = here.get(comp, {}).get(action, [comp, action])[:2]
            try:
                give(ka, dbus, comp, action, cname, name, [key(k) for k in active(comp, before)])
            except ValueError:
                print(f"{name}: -")

def standard():
    """What still has the keys of the table gets KDE's own standard keys (an older Andalus set them)."""
    dbus, _bus, ka = accel()
    here, now, back = infos(), read_rc(), []
    for comp, action, _f, keys in effective(now):
        e = here.get(comp, {}).get(action)
        if e and sorted(e[2]) == sorted(key(k) for k in keys) and not comp.startswith("andalus-") and action != ALT_F4:
            back.append((comp, action, e))
    for comp, action, e in back:
        give(ka, dbus, comp, action, e[0], e[1], [])
    for comp, action, e in back:
        if comp.startswith("noctalia-"):
            ka.unregister(comp, action)
        else:
            give(ka, dbus, comp, action, e[0], e[1], e[3])

def main():
    import dbus
    bus = dbus.SessionBus()
    ka = dbus.Interface(bus.get_object("org.kde.kglobalaccel", "/kglobalaccel"), "org.kde.KGlobalAccel")
    comps = {str(c) for c in ka.allComponents()}
    table = effective(read_rc())
    for comp, action, friendly, keys in table:
        if comp in LEGACY and not registered(comp):
            continue
        # A launcher's shortcut lives in a component KDE builds from the launcher itself. Registering
        # it here first would make a plain component that only signals and never starts the launcher:
        # leave a missing one to KDE (andalus-desktop repairs and checks its own: `shortcuts repair`).
        path = "/component/" + "".join(c if c.isalnum() else "_" for c in comp)
        if comp.startswith("andalus-desktop-") and path not in comps:
            print(f"{comp:42} {action:34} -> left to KDE (from the launcher)")
            continue
        cname = COMPONENT_NAMES.get(comp, friendly)
        aid = dbus.Array([comp, action, cname, friendly], signature="s")
        ka.doRegister(aid)
        arr = dbus.Array(
            [dbus.Struct((dbus.Array([key(k), 0, 0, 0], signature="i"),), signature=None) for k in keys],
            signature="(ai)",
        )
        ka.setForeignShortcutKeys(aid, arr)
        got = [hex(int(x)) for x in ka.shortcut(aid)]
        print(f"{comp:42} {action:34} -> {', '.join(keys) or 'none'}   {got}")
    # Free the keys above where something else still holds them (only those keys; its other keys stay)
    for comp, action, cname, friendly, keep, clash in conflicts(read_rc(), table):
        try:
            codes = [key(k) for k in keep]
        except ValueError:
            print(f"{comp:42} {action:34} holds {', '.join(clash)}: left alone (other keys not understood)")
            continue
        aid = dbus.Array([comp, action, cname, friendly], signature="s")
        ka.doRegister(aid)
        arr = dbus.Array([dbus.Struct((dbus.Array([c, 0, 0, 0], signature="i"),), signature=None) for c in codes], signature="(ai)")
        ka.setForeignShortcutKeys(aid, arr)
        print(f"{comp:42} {action:34} freed {', '.join(clash)} -> {', '.join(keep) or 'none'}")

if __name__ == "__main__":
    what = sys.argv[1] if len(sys.argv) > 1 else ""
    if what == "codes":
        print(json.dumps(infos()))
    elif what == "undo":
        undo(sys.argv[2])
    elif what == "standard":
        standard()
    else:
        main()
