// Alt+F4 like Windows: close the active window; with only the desktop in front, open the power menu
// (andalus-power-menu.service: Noctalia's, else Plasma's "Shut Down / Restart / Log Out" screen).
// Installed by data/tasks/alt-f4.sh, which moves Alt+F4 from KWin's own "Window Close" to this action.

// Noctalia's bars and panels are ordinary windows to KWin: they are not something to close
function isWindow(w) {
    return w && !w.deleted && !w.desktopWindow && !w.dock && !w.splash && !w.notification
        && !w.criticalNotification && !w.onScreenDisplay && w.resourceClass != "noctalia";
}

// KWin repeats a held key: without this, holding Alt+F4 flips the menu open and shut, or closes the
// last window and runs on into the menu
var last = 0;

registerShortcut("Andalus Close Window or Power Menu", "Close Window or Open the Power Menu", "Alt+F4", function () {
    var w = workspace.activeWindow, now = Date.now(), held = now - last < 800;  // (a held key starts repeating after 600 ms)
    last = now;
    if (!isWindow(w)) {
        if (held) return;
        callDBus("org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager",
                 "StartUnit", "andalus-power-menu.service", "replace");
    } else if (w.closeable) {
        w.closeWindow();
    }
});
