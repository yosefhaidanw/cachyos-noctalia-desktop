# HANDOFF — AndalusPC desktop (2026-12-19)

Short map of how this desktop is built, so any future session (or you) can maintain it.
Full change log: `Plasma-Rice-Plan-v2.md` (sections 6–12).

## Stack
| Layer | What | Config |
|---|---|---|
| Compositor / session | KDE Plasma 6.8 + KWin (Wayland) | `~/.config/kwinrc`, `kdeglobals` |
| Shell (bar, launcher, control center, OSD, notifications, desktop widgets) | Noctalia 5.8 | `~/.config/noctalia/config.toml` (yours) + `~/.local/state/noctalia/settings.toml` (GUI state) |
| Noctalia startup | systemd user unit, auto-restart on crash | `~/.config/systemd/user/noctalia.service` |
| Desktop icons + right-click menu | Plasma folder view (plasmashell) | `plasma-org.kde.plasma.desktop-appletsrc` (stop plasmashell before editing) |
| Qt widget style / menus | Darkly | `~/.config/darklyrc` (`[Common]` CornerRadius, MenuItemHeight; `[Style]` opacities) |
| Window decoration | Klassy | `~/.config/klassy/klassyrc` |
| Icons | Win11-dark via klassy-dark | `klassyrc [SystemIconGeneration]`, `klassy-settings -g` |
| Colors | Wallpaper → Noctalia (shell, GTK, Ghostty, Starship) + kde-material-you-colors (KDE apps) | change wallpaper only via Noctalia (`Win+Alt+W`) |
| GTK | adw-gtk3-dark + Noctalia css + Caelestia Thunar css | `~/.config/gtk-3.0/gtk.css` |

## Default apps (one per role)
Files: Thunar (shown as "File Explorer") · Images: Loupe · PDF: Papers · Video: Showtime · Audio: Audacious · Terminal: Ghostty · Editor: Kate · Office: ONLYOFFICE · Monitor: Mission Center · Packages: Shelly · Updates: Cachy-Update · Screenshots: Spectacle.

## Shortcuts
Set through kglobalaccel (D-Bus), stored in `~/.config/kglobalshortcutsrc`.
`Win` launcher · `Win+E` files · `Win+D/M` minimize all · `Win+Tab` overview · `Alt+Tab` switcher · `Win+A` control center · `Win+N` notifications · `Win+S` search · `Win+R` KRunner · `Win+V` clipboard · `Win+X` power · `Win+Shift+S` region shot · `Ctrl+Shift+Esc` Mission Center · `Ctrl+Alt+T` Ghostty · `` Ctrl+` `` quick terminal · `Win+Alt+W` wallpapers.
Noctalia shortcuts = hidden `.desktop` files `~/.local/share/applications/noctalia-*.desktop`.

## Gotchas
- Noctalia section names: `[notification]` (singular). Bar auto-hide = booleans `auto_hide`, `smart_auto_hide`, `auto_hide_reserve_space`.
- Do not use KWin "Show Desktop" (hides Noctalia); Win+D uses the minimizeall script.
- Plasma's own wallpaper dialog bypasses Noctalia → removed from the desktop menu on purpose.
- Hidden launcher entries = local `NoDisplay` copies in `~/.local/share/applications` (list: `~/Backups/before-keys-fix2/hidden-apps.txt`). Delete the copy to unhide.
- Noctalia on KWin: no night light (gamma), no Noctalia lock screen (Plasma's is used).

## Safety
- Root: only via temporary `/etc/sudoers.d/99-claude-temp`, removed after each phase (currently removed).
- Snapper root snapshots before every package change; last: 193/195 (keyd), golden seed 196.
- Config backups: `~/Backups/*` (one folder per phase). Snapshots are not backups.

## Golden seed
- Snapper root snapshot **#196** (2026-12-19, type single, no cleanup algorithm → never auto-deleted): "GOLDEN SEED 2026-12-19: Plasma 6.8.4 + Noctalia + keyd, polished".
- Matching home config backup: `~/Backups/preseed-config` + `~/Backups/polish-done-config` (snapper root does not cover /home).
- keyd: `/etc/keyd/default.conf` (copy in `~/Backups/keyd/`) — Win tap → Win+S.
