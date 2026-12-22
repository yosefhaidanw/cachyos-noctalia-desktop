# 03 — Gotchas (lessons that cost time on the reference machine)

## Noctalia on KWin
- Config keys are validated; read `journalctl --user -b | grep noctalia | grep WRN` after every edit.
- `[notification]` is singular. `[notifications]` → "unknown section".
- Bar gap fix is `reserve_space = false`. `auto_hide` / `smart_auto_hide` are **booleans** (not "smart").
- `noctalia msg bar-auto-hide-set …` is runtime-only; persist in config.toml.
- `~/.local/state/noctalia/settings.toml` = GUI state; it overrides config.toml for anything the user
  changed in the GUI. To remove desktop widgets, delete them from **both** files, then `config-reload`.
- On KWin there is no gamma (night light), no Noctalia session lock, no screencopy. Clipboard works.
- Noctalia can crash on a popup protocol error (`xdg_popup parent surface`) → it must run as the
  systemd user unit (auto-restart), not from `~/.config/autostart`.
- Change wallpapers only through Noctalia; Plasma's own wallpaper dialog breaks the color chain.
- Source of truth for keys: `/usr/share/noctalia` + upstream `example.toml` (github.com/noctalia-dev/noctalia).

## KDE / KWin
- KWin "Show Desktop"/"Peek at Desktop" hides layer-shell surfaces (the Noctalia bar). Use the
  `minimizeall` script (`[Plugins] minimizeallEnabled=true`) on Win+D / Win+M.
- After removing the Plasma panel, `plasmashell / activate application launcher` still grabs **Meta**.
  Clear it (apply-shortcuts.py does).
- A bare Win tap may never reach kglobalaccel (verified on the UGREEN combo). Don't chase it in KDE —
  use keyd. keyd `M-s` as tap action emits a bare `s`; use `macro(leftmeta+s)`.
- plasmashell rewrites `plasma-org.kde.plasma.desktop-appletsrc` on exit → stop
  `plasma-plasmashell` before editing it, start it after.
- Darkly: `CornerRadius`/`MenuItemHeight` are in `[Common]`; in `[Style]` they are ignored.
- Klassy icons inherit a theme: `[SystemIconGeneration] KlassyDarkIconThemeInherits=Win11-dark`,
  then `klassy-settings -g`.
- Breeze Plasma style ships its own tray icons → use Plasma style "darkly".
- Global shortcuts: set through kglobalaccel D-Bus (`setForeignShortcutKeys`), not by editing
  kglobalshortcutsrc while KWin runs. Desktop-file shortcuts = component `<file>.desktop`, action `_launch`.

## Apps / MIME
- Removing an app can leave a dead MIME default (e.g. `inode/directory=com.system76.CosmicFiles.desktop`)
  and KDE silently falls back to *another* app (folders opened in Filelight). Re-run
  `set-default-apps.sh` after any removal and check with `xdg-mime query default inode/directory`.
- Launchers that call `konsole -e` break after Konsole is removed → use `ghostty -e`.
- Ghostty opens a "Configuration errors" window (Reload does not help) when its config names a theme
  file that does not exist yet: `theme = noctalia` is written by Noctalia only on its first colour
  change. `dotfiles.sh` puts a neutral copy there first, and the Center's AUR window runs Ghostty with
  `--config-default-files=false` (Konsole first, when it is still installed).
- The AUR window: the script writes its shell's pid, then paru's exit code. A pid that is gone with no
  exit code is a closed window (some terminals hand the window to a running instance and exit at
  once, so the terminal's own process says nothing): the Center asks "Try again / Skip" instead of
  waiting forever.
- `xdg-mime` prints `qtpaths: command not found` on Plasma 6 — harmless.

## Process / safety
- AUR: review PKGBUILDs; `paru --skipreview` is not acceptable.
- Root for an AI session: only through a temporary `/etc/sudoers.d/99-claude-temp` that the user
  creates in a **real terminal tab** (a password prompt started from a chat "!" box hangs). Remove it
  at the end and prove `sudo -n true` fails.
- Never type or log the user's password. Never touch Windows partitions/ESP from Linux.
- Snapshot before every package or /etc change. Snapshots are not backups (same disk).
