#!/usr/bin/env python3
"""Apply the Windows-style global shortcuts through KDE's kglobalaccel D-Bus API.

Run inside the user's Plasma (Wayland) session, NOT as root:
    python3 scripts/apply-shortcuts.py
Requires: python-dbus. The noctalia-*.desktop files from dotfiles/ must already be in
~/.local/share/applications (restore-dotfiles.sh does that) and `kbuildsycoca6` must have run.
Safe to re-run. A bare Win tap is handled by keyd (system/etc/keyd/default.conf), not here.
"""
import os

import dbus

META, ALT, SHIFT, CTRL = 0x10000000, 0x08000000, 0x02000000, 0x04000000
K = {
    "Tab": 0x01000001, "Esc": 0x01000000, "Print": 0x01000009, "Space": 0x20,
    "Up": 0x01000013, "Down": 0x01000015, "Left": 0x01000012, "Right": 0x01000014,
    "F1": 0x01000030, "F4": 0x01000033,
}

def key(spec):
    """'Meta+Shift+S' -> Qt key code int."""
    code = 0
    for part in spec.split("+"):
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
    ("KDE Keyboard Layout Switcher", "Switch to Next Keyboard Layout", "Switch to Next Keyboard Layout", ["Meta+Space"]),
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
    ("noctalia-widgets-edit.desktop", "_launch", "Edit Desktop Widgets", ["Meta+Alt+E"]),
    # Andalus Studio (apps/andalus-desktop): wallpaper carousel, desktop layouts, taskbars.
    # Up to 0.3 it was "andalus-studio": free the old launchers' keys first.
    ("andalus-studio-wallpapers.desktop", "_launch", "Andalus Studio 0.3: Wallpapers", []),
    ("andalus-studio-layouts.desktop", "_launch", "Andalus Studio 0.3: Layouts", []),
    ("andalus-desktop-wallpapers.desktop", "_launch", "Andalus Studio: Wallpapers", ["Meta+Alt+W"]),
    ("andalus-desktop-layouts.desktop", "_launch", "Andalus Studio: Layouts", ["Meta+Alt+L"]),
    ("andalus-desktop-bars.desktop", "_launch", "Andalus Studio: Taskbars", ["Meta+Alt+B"]),
]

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

def main():
    bus = dbus.SessionBus()
    ka = dbus.Interface(bus.get_object("org.kde.kglobalaccel", "/kglobalaccel"), "org.kde.KGlobalAccel")
    comps = {str(c) for c in ka.allComponents()}
    for comp, action, friendly, keys in SHORTCUTS:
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

if __name__ == "__main__":
    main()
