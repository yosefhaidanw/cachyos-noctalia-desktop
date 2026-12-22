// Alt+F4 like Windows: close the active window; with only the desktop in front, open the power menu
// (andalus-power-menu.service: Noctalia's, else Plasma's "Shut Down / Restart / Log Out" screen).
// Installed by data/tasks/alt-f4.sh, which moves Alt+F4 from KWin's own "Window Close" to this action.

// Noctalia's bars and panels are ordinary windows to KWin: they are not something to close
function isWindow(w) {
    return w && !w.deleted && !w.desktopWindow && !w.dock && !w.splash && !w.notification
        && !w.criticalNotification && !w.onScreenDisplay && w.resourceClass != "noctalia";
}

registerShortcut("Andalus Close Window or Power Menu", "Close Window, or Power Menu on the Desktop", "Alt+F4", function () {
    var w = workspace.activeWindow;
    if (!isWindow(w)) {
        callDBus("org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager",
                 "StartUnit", "andalus-power-menu.service", "replace");
    } else if (w.closeable) {
        w.closeWindow();
    }
});
