#!/usr/bin/env bash
# Andalus Studio for this user: launchers (Win+Alt+W wallpapers, Win+Alt+L layouts, Win+Alt+B
# taskbars), the resident user service, the 8 desktop layouts with their preview overlays, the
# taskbar previews, the layouts' display fonts, the Andalus lock screen (KDE Plasma 6.8 only), the
# reviewed Noctalia plugins the layouts use, the wallpaper index, and the Canvas layout the first time.
# The app itself is /usr/bin/andalus-desktop from the andalus-studio package (or ~/.local/bin from
# scripts/install-andalus-desktop.sh, which builds it from the repository and then runs this task).
# With the package, its system-wide launchers, unit, layouts and font are used (see step 2).
# Also retires the 0.3 build of this app (binary andalus-studio in ~/.local/bin). Replaced files: ~/Backups/andalus-andalus-desktop-<time>/.
# The wallpaper collection itself is the separate task wallpapers.sh (~1.4 GB).
# --undo: Andalus Studio no longer starts, its settings, the lock screen, the layout and the plugins
# go back; the package stays.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
S="$F/dotfiles"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}"; STATE="${XDG_STATE_HOME:-$HOME/.local/state}"

ITEMS=("dir|$CFG/andalus-desktop" "dir|$STATE/andalus-desktop" "dir|$STATE/desktop-layouts"
       "dir|$DATA_HOME/plasma/shells/org.kde.plasma.desktop.andalus"
       "file|$CFG/systemd/user/plasma-kwin_wayland.service.d/andalus-lock.conf" "live|$STATE/desktop-layouts/current"
       "file|$DATA_HOME/icons/hicolor/scalable/apps/andalus-desktop.svg" "file|$CFG/systemd/user/andalus-desktop.service"
       "file|$CFG/desktop-layouts/layouts.toml" "file|$CFG/fontconfig/conf.d/61-andalus-display-fonts.conf"
       "file|$HOME/.local/bin/andalus-desktop")
for l in andalus-desktop andalus-desktop-wallpapers andalus-desktop-layouts andalus-desktop-bars; do ITEMS+=("file|$APPS/$l.desktop"); done
for p in "$S"/.local/share/andalus-desktop/{overlays,bar-overlays}/*.png "$S"/.local/share/fonts/andalus/*; do ITEMS+=("file|$DATA_HOME/${p#"$S"/.local/share/}"); done
# the unit's start with the session, whichever unit it is
for t in graphical-session.target plasma-workspace.target default.target; do ITEMS+=("file|$CFG/systemd/user/$t.wants/andalus-desktop.service"); done
# (Noctalia's config is noctalia.sh's where that task set it up)
[ -e "$STATE/andalus/undo/noctalia/record.json" ] || [ ! -e "$CFG/noctalia/config.toml" ] || ITEMS+=("live|$CFG/noctalia/config.toml")
if [ "$UNDO" = 1 ]; then
  echo "Andalus Studio: back to before"
  ! user_bus || systemctl --user stop andalus-desktop.service >/dev/null 2>&1 || true
  if [ -f "$RECORDS/plugins" ] && have noctalia; then
    while read -r p; do noctalia msg plugins disable "$p" >/dev/null 2>&1 || true; done < "$RECORDS/plugins"
  fi
  links=("$CFG"/systemd/user/*.wants/andalus-desktop.service)
  records "${ITEMS[@]}"
  if [ "$RECORDED" = legacy ]; then
    rm -f "${links[@]}"
    # KDE's own lock screen again (ours is known by its content; its files do nothing without this)
    lock=.config/systemd/user/plasma-kwin_wayland.service.d/andalus-lock.conf
    ! cmp -s "$S/$lock" "$CFG/${lock#.config/}" || rm -f "$CFG/${lock#.config/}"
    tell undo_no_record andalus-desktop
  fi
  ! user_bus || systemctl --user daemon-reload
  # it ran before Andalus Center set it up
  for l in "$CFG"/systemd/user/*.wants/andalus-desktop.service; do ! user_bus || systemctl --user start andalus-desktop.service >/dev/null 2>&1 || true; break; done
  refresh_menus; undone
fi
records "${ITEMS[@]}"

BIN="${ANDALUS_DESKTOP_BIN:-}"
# the andalus-studio package wins: a copy an earlier install left in ~/.local/bin would otherwise
# hide it (it comes first in PATH and its user unit overrides the package's), so the app would
# never update. That copy is retired below (backed up).
SYS_BIN="${ANDALUS_STUDIO_BIN:-/usr/bin/andalus-desktop}"
[ -n "$BIN" ] || { [ -x "$SYS_BIN" ] && BIN="$SYS_BIN"; } || true
[ -n "$BIN" ] || { [ -x "$HOME/.local/bin/andalus-desktop" ] && BIN="$HOME/.local/bin/andalus-desktop"; } || true
[ -n "$BIN" ] || BIN="$(command -v andalus-desktop || true)"
if [ -z "$BIN" ]; then
  [ "$CHECK" = 1 ] && { differ "the Andalus Studio app is not installed (package andalus-studio)"; finish; }
  echo "andalus-desktop is not installed (it comes with the andalus-studio package)" >&2; exit 1
fi
[ "$CHECK" = 1 ] || echo "Andalus Studio ($BIN):"

# 1. the 0.3 build (id andalus-studio, in ~/.local): binary, unit, launchers, data
old=andalus-studio
old_files=("$HOME/.local/bin/$old" "$CFG/systemd/user/$old.service" "$CFG/autostart/$old.desktop"
           "$APPS/$old.desktop" "$APPS/$old-wallpapers.desktop" "$APPS/$old-layouts.desktop"
           "$DATA_HOME/icons/hicolor/scalable/apps/$old.svg")
old_left=0; for f in "${old_files[@]}"; do [ -e "$f" ] && old_left=1; done
if [ $old_left = 1 ]; then
  if [ "$CHECK" = 1 ]; then differ "retire the 0.3 build (old ~/.local binary, unit, launchers)"
  else
    if user_bus; then systemctl --user disable --now "$old.service" >/dev/null 2>&1 || true; fi
    "$HOME/.local/bin/$old" --quit >/dev/null 2>&1 || true
    for f in "${old_files[@]}"; do [ -e "$f" ] && { backup "$f"; rm -f "$f"; }; done
    for d in "$CACHE" "$STATE" "$DATA_HOME" "$CFG"; do
      if [ -d "$d/$old" ] && [ ! -e "$d/andalus-desktop" ]; then mv "$d/$old" "$d/andalus-desktop"; fi
    done
    nc="$CFG/noctalia/config.toml"
    if [ -f "$nc" ] && grep -F "exec $old " "$nc" >/dev/null; then backup "$nc"; sed -i "s/exec $old /exec andalus-desktop /g" "$nc"; fi
    for n in wallpapers layouts; do   # their saved keys would claim Win+Alt+W/L again at the next login
      kwriteconfig6 --file kglobalshortcutsrc --group services --group "$old-$n.desktop" --key _launch --delete 2>/dev/null || true
    done
    echo "  retired the 0.3 build (apply the shortcuts task again for Win+Alt+W/L/B)"
  fi
fi

# With the andalus-studio package (/usr/bin), the package itself provides the launchers, the user
# unit, the layouts with their preview layers, the Smooch font and its fontconfig rule (system-wide,
# /usr/share/andalus-studio etc.). Copies an earlier run (or the repository installer) put in the
# home folder would hide the package's newer files: they are removed (backed up), and data files
# only when they are unchanged. Without the package (scripts/install-andalus-desktop.sh, binary in
# ~/.local/bin) everything goes to the home folder as before.
SYS="${ANDALUS_STUDIO_DATA:-/usr/share/andalus-studio}"   # (both overridable for tests)
SYS_UNIT="${ANDALUS_STUDIO_UNIT:-/usr/lib/systemd/user/andalus-desktop.service}"
PKG=0
if [ "$BIN" != "$HOME/.local/bin/andalus-desktop" ] && [ -f "$SYS/layouts.toml" ] && [ -f "$SYS_UNIT" ]; then PKG=1; fi
# drop <file> [reference...]: remove a copy in the home folder (only if equal to a reference, when given)
drop() {
  local f="$1" r same; shift
  [ -f "$f" ] || [ -L "$f" ] || return 0
  if [ $# -gt 0 ]; then same=0; for r in "$@"; do [ -f "$r" ] && cmp -s "$f" "$r" && same=1; done; [ $same = 1 ] || return 0; fi
  if [ "$CHECK" = 1 ]; then differ "remove ${f/#$HOME/\~} (the andalus-studio package provides it)"; return 0; fi
  backup "$f"; rm -f "$f"; CHANGED=1; echo "  removed ${f/#$HOME/\~} (the package provides it)"
}

# 2. icon (from the repository; the package installs it system-wide), launchers
icon_src="$F/apps/andalus-desktop/data/andalus-desktop.svg"
icon="$DATA_HOME/icons/hicolor/scalable/apps/andalus-desktop.svg"
launchers=(andalus-desktop andalus-desktop-wallpapers andalus-desktop-layouts andalus-desktop-bars)
if [ $PKG = 1 ]; then
  drop "$icon"
  for l in "${launchers[@]}"; do drop "$APPS/$l.desktop"; done
  # an old copy of the app itself (scripts/install-andalus-desktop.sh or an early test build)
  if [ -f "$HOME/.local/bin/andalus-desktop" ]; then
    if [ "$CHECK" = 1 ]; then differ "retire ~/.local/bin/andalus-desktop (an older copy that hides the package's app)"
    else
      "$HOME/.local/bin/andalus-desktop" --quit >/dev/null 2>&1 || true
      backup "$HOME/.local/bin/andalus-desktop"; rm -f "$HOME/.local/bin/andalus-desktop"; CHANGED=1
      echo "  removed ~/.local/bin/andalus-desktop (an older copy; the package provides the app)"
    fi
  fi
else
  if [ -f "$icon_src" ]; then sync_file "$icon_src" "$icon"
  elif [ -f "$icon" ] && [ -f /usr/share/icons/hicolor/scalable/apps/andalus-desktop.svg ]; then
    sync_file /usr/share/icons/hicolor/scalable/apps/andalus-desktop.svg "$icon"   # an old copy would hide the new icon
  fi
  for l in "${launchers[@]}"; do sync_file "$S/.local/share/applications/$l.desktop" "$APPS/$l.desktop"; done
fi

# 3. resident instance as a systemd user unit (pointing at the installed binary)
unit_changed=0
user_unit="$CFG/systemd/user/andalus-desktop.service"
if [ $PKG = 1 ]; then
  unit="$SYS_UNIT"
  # an earlier run's own copy (it would override the package's unit)
  if [ -f "$user_unit" ] && grep -q '^ExecStart=.*andalus-desktop --daemon' "$user_unit"; then
    if [ "$CHECK" = 1 ]; then differ "remove ~/.config/systemd/user/andalus-desktop.service (the package provides the unit)"
    else
      for t in $(unit_targets "$user_unit"); do
        w="$CFG/systemd/user/$t.wants/andalus-desktop.service"
        [ "$(readlink "$w" 2>/dev/null)" != "$user_unit" ] || rm -f "$w"
      done
      drop "$user_unit"; unit_changed=1
    fi
  fi
  if [ "$CHECK" = 1 ]; then unit_enabled "$unit" || differ "enable andalus-desktop.service (user)"; fi
else
  unit="$user_unit"
  unit_src="$S/.config/systemd/user/andalus-desktop.service"
  unit_text() {
    if [ "$BIN" = "$HOME/.local/bin/andalus-desktop" ]; then cat "$unit_src"
    else sed -e "s|^ExecStart=%h/.local/bin/andalus-desktop|ExecStart=$BIN|" \
             -e "s|^Documentation=.*|Documentation=https://github.com/yosefhaidanw/cachyos-noctalia-desktop/blob/main/docs/09-andalus-desktop.md|" "$unit_src"; fi
  }
  if ! cmp -s <(unit_text) "$unit"; then
    if [ "$CHECK" = 1 ]; then differ "~/.config/systemd/user/andalus-desktop.service"
    else backup "$unit"; mkdir -p "$(dirname "$unit")"; unit_text > "$unit"; unit_changed=1; CHANGED=1; echo "  ~/.config/systemd/user/andalus-desktop.service"; fi
  fi
  if [ "$CHECK" = 1 ]; then [ ! -f "$unit" ] || unit_enabled "$unit" || differ "enable andalus-desktop.service (user)"; fi
fi

# 4. layouts and their preview overlays, taskbar previews (the app reads the package's when the
#    home folder has none)
lay_src="$S/.config/desktop-layouts/layouts.toml"; lay="$CFG/desktop-layouts/layouts.toml"
if [ $PKG = 1 ]; then
  drop "$lay" "$lay_src" "$SYS/layouts.toml"
  for p in "$DATA_HOME"/andalus-desktop/overlays/*.png; do
    drop "$p" "$S/.local/share/andalus-desktop/overlays/$(basename "$p")" "$SYS/overlays/$(basename "$p")"
  done
  for p in "$DATA_HOME"/andalus-desktop/bar-overlays/*.png; do
    drop "$p" "$S/.local/share/andalus-desktop/bar-overlays/$(basename "$p")" "$SYS/bar-overlays/$(basename "$p")"
  done
else
  sync_file "$lay_src" "$lay"
  for p in "$S"/.local/share/andalus-desktop/overlays/*.png; do sync_file "$p" "$DATA_HOME/andalus-desktop/overlays/$(basename "$p")"; done
  for p in "$S"/.local/share/andalus-desktop/bar-overlays/*.png; do sync_file "$p" "$DATA_HOME/andalus-desktop/bar-overlays/$(basename "$p")"; done
fi

# 5. display fonts of the layouts (SIL OFL: Smooch, FN Octahedron, Poppins, Outfit, Kitab; their plugins
#    only register them inside Noctalia at run time) + no synthetic bold on thin/script faces
fonts_changed=$CHANGED; CHANGED=0
fc_conf=61-andalus-display-fonts.conf
if [ $PKG = 1 ]; then
  for f in "$S"/.local/share/fonts/andalus/*; do drop "$DATA_HOME/fonts/andalus/$(basename "$f")" "$f"; done
  drop "$CFG/fontconfig/conf.d/$fc_conf" "$S/.config/fontconfig/conf.d/$fc_conf" "/usr/share/fontconfig/conf.avail/$fc_conf"
else
  for f in "$S"/.local/share/fonts/andalus/*; do sync_file "$f" "$DATA_HOME/fonts/andalus/$(basename "$f")"; done
  sync_file "$S/.config/fontconfig/conf.d/$fc_conf" "$CFG/fontconfig/conf.d/$fc_conf"
fi
[ "$CHECK" = 1 ] || [ "$CHANGED" = 0 ] || fc-cache -f "$DATA_HOME/fonts" >/dev/null 2>&1 || true
CHANGED=$((fonts_changed | CHANGED))

# 6. Andalus lock screen: a copy of KDE's lock screen QML (Plasma 6.8), chosen through KWin's environment
shell_src="$S/.local/share/plasma/shells/org.kde.plasma.desktop.andalus"
shell="$DATA_HOME/plasma/shells/org.kde.plasma.desktop.andalus"
dropin_src="$S/.config/systemd/user/plasma-kwin_wayland.service.d/andalus-lock.conf"
kv=$(pacman -Q kscreenlocker 2>/dev/null | awk '{print $2}' | cut -d. -f1,2 || true)
if [ "$kv" = "6.8" ] && [ "${ANDALUS_LOCKSCREEN:-1}" = 1 ]; then
  if ! diff -rq "$shell_src" "$shell" >/dev/null 2>&1; then
    if [ "$CHECK" = 1 ]; then differ "Andalus lock screen (~/.local/share/plasma/shells/org.kde.plasma.desktop.andalus)"
    else
      [ ! -e "$shell" ] || backup "$shell"
      rm -rf "$shell"; mkdir -p "$(dirname "$shell")"; cp -r "$shell_src" "$shell"; chmod -R u+w "$shell"
      CHANGED=1; echo "  lock screen installed (active from the next login)"
    fi
  fi
  sync_file "$dropin_src" "$CFG/systemd/user/plasma-kwin_wayland.service.d/andalus-lock.conf"
elif [ "$CHECK" = 0 ]; then
  echo "  skipped the lock screen: kscreenlocker '${kv:-none}' (the QML is for KDE Plasma 6.8) or ANDALUS_LOCKSCREEN=0"
fi

# 7. wallpaper index and the first layout
index="$CACHE/andalus-desktop/index.json"; current="$STATE/desktop-layouts/current"
# 7b. the process-monitor plugin (Dashboard's "Top apps"): one sampler only. Upstream starts one
#     more after every sleep and never stops the old ones (lib/procmon-patch.py explains).
pm="$STATE/noctalia/plugins/materialized/community/process-monitor"
pmpatch="$(dirname "$0")/lib/procmon-patch.py"
pm_rc=0; [ -d "$pm" ] && have python3 && { python3 -I "$pmpatch" "$pm" check || pm_rc=$?; }

if [ "$CHECK" = 1 ]; then
  [ "$pm_rc" = 1 ] && differ "process-monitor plugin: one sampler after sleep"
  [ -s "$index" ] || differ "build the wallpaper index"
  ! have noctalia || [ -s "$current" ] || differ "apply the Canvas layout (first time)"
  finish
fi

# 8. (apply) the plugins the layouts use, reviewed at community-plugins 2aa247e (docs/09). Noctalia
#    downloads the newest revision: a plugin whose folder changed since then is not enabled.
noc=0
if have noctalia && noctalia msg plugins list >/dev/null 2>&1; then noc=1; fi
reviewed=2aa247e
repo="$STATE/noctalia/plugins/sources/community/repo"
unchanged() {  # 0 = same as reviewed, 1 = changed, 2 = cannot tell yet (source not downloaded)
  [ -d "$repo/.git" ] && have git || return 2
  git -C "$repo" cat-file -e "$reviewed^{commit}" 2>/dev/null || return 1
  git -C "$repo" diff --quiet "$reviewed" HEAD -- "$1"
}
if [ $noc = 1 ]; then
  for p in nirusaki/clearclock styrish/modernclock mezoahmedii/quranwidget yahya637/process-monitor; do
    d=${p#*/}
    # set up once already (downloaded and exported); layouts switch the on-demand ones on and off
    [ -d "$STATE/noctalia/plugins/materialized/community/$d" ] && continue
    st=0; unchanged "$d" || st=$?
    if [ $st = 1 ]; then echo "  SKIPPED $p: changed since review. Read: git -C $repo diff $reviewed HEAD -- $d"; continue; fi
    for try in 1 2 3; do noctalia msg plugins enable "$p" >/dev/null 2>&1 && { echo "  enabled $p"; echo "$p" >> "$RECORDS/plugins"; break; }; sleep 3; done
    if [ $st = 2 ] && ! unchanged "$d"; then
      noctalia msg plugins disable "$p" >/dev/null 2>&1 || true
      echo "  DISABLED $p: changed since review. Read: git -C $repo diff $reviewed HEAD -- $d"
    fi
    sleep 5
  done
else
  echo "  (Noctalia not running: layout plugins and the first layout come at the next apply)"
fi
# 8b. the process-monitor fix (7b), also right after the loop above first exported the plugin
[ -d "$pm" ] && have python3 && { pm_rc=0; python3 -I "$pmpatch" "$pm" check || pm_rc=$?; }
if [ "$pm_rc" = 1 ]; then
  backup "$pm/service.luau"; backup "$pm/sampler.py"
  python3 -I "$pmpatch" "$pm" apply && { CHANGED=1; echo "  process-monitor plugin: one sampler after sleep (from its next start)"; }
elif [ "$pm_rc" = 2 ]; then
  echo "  process-monitor plugin: a newer version, left as it is"
fi
gtk-update-icon-cache -q -t "$DATA_HOME/icons/hicolor" 2>/dev/null || true
# (ANDALUS_REINDEX=1: rebuild it anyway; scripts/install-andalus-desktop.sh does after a new build)
[ -s "$index" ] && [ "${ANDALUS_REINDEX:-0}" != 1 ] || "$BIN" index || echo "  warning: could not build the wallpaper index"
if [ $noc = 1 ] && [ ! -s "$current" ]; then sleep 2; "$BIN" layout set clean || echo "  warning: could not apply the Canvas layout"; fi
unit_enabled "$unit" && [ $unit_changed = 0 ] || enable_unit "$unit"   # (the package's unit, or the home folder's)
if user_bus && { [ "$CHANGED" = 1 ] || ! systemctl --user is-active -q andalus-desktop.service; }; then
  systemctl --user restart andalus-desktop.service 2>/dev/null || true
fi
refresh_menus
backup_note
echo "Done. Shortcuts: apply the shortcuts task (Win+Alt+W wallpapers, Win+Alt+L layouts, Win+Alt+B taskbars)."
