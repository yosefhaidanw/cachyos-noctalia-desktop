#!/usr/bin/env bash
# GTK apps match the desktop (docs/14 §4.7): the gtk.css import chain and Andalus' window controls
# for GTK 3 and 4 (46 px square buttons as tall as Klassy's title bar, red close: lib/window-buttons.sh), Thunar's look, and
# stand-ins for the colour files other programs write later (colors.css from kde-gtk-config /
# KDE Material You Colors, noctalia.css from Noctalia's GTK template), which give GTK apps the KDE
# colours when there is no Noctalia. The theme name, icons, fonts
# and cursor are typed look options (gsettings + settings.ini lines), not part of this task.
# Replaced files go to ~/Backups/andalus-gtk-theme-<time>/. --undo puts each file back as it was before
# the first apply, except the ones someone has changed since.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
source "$(dirname "$0")/lib/window-buttons.sh"
source "$(dirname "$0")/lib/gtk-colors.sh"
S="$F/dotfiles"

# What was there before: $STATE/before/<file> (a link stays a link) and one $STATE/files/<file> with
# the checksum of what this task wrote (names: gtk-3.0/gtk.css, …).
ASTATE="${XDG_STATE_HOME:-$HOME/.local/state}/andalus"
STATE="$ASTATE/gtk-theme"
NOTED="$ASTATE/gtk-theme.backups"
sum_of() { [ -f "$1" ] && sha256sum < "$1" | cut -d' ' -f1; }
ours() { [ -f "$STATE/files/$1" ] && [ "$(sum_of "$CFG/$1")" = "$(cat "$STATE/files/$1")" ]; }
took() {  # took <file>: before it is written; the copy from before the first apply stays the one
  ours "$1" && return 0
  mkdir -p "$STATE/before/${1%/*}" "$STATE/files/${1%/*}"
  rm -f "$STATE/before/$1"
  [ ! -e "$CFG/$1" ] && [ ! -L "$CFG/$1" ] || cp -a "$CFG/$1" "$STATE/before/$1"
}
gave() { sum_of "$CFG/$1" > "$STATE/files/$1"; }

if [ "$UNDO" = 1 ]; then
  echo "GTK apps: putting back the earlier files"
  [ -d "$STATE/files" ] || { echo "  nothing to undo (a run of an older version: the files it replaced are in ~/Backups)"; exit 0; }
  for v in gtk-3.0 gtk-4.0; do
    for n in "$STATE/files/$v"/*; do
      f="$v/${n##*/}"; t="$CFG/$f"
      if ! ours "$f"; then
        # colors.css and noctalia.css are KDE's and Noctalia's by now
        case "$f" in */colors.css|*/noctalia.css) ;; *) [ ! -e "$t" ] || echo "  ${t/#$HOME/\~} was changed since: it stays" ;; esac
        continue
      fi
      # the "Unified window buttons" tweak uses the same file
      [ "${n##*/}" = window-controls.css ] && [ -f "$ASTATE/window-buttons/manifest" ] && continue
      b="$STATE/before/$f"
      if [ -e "$b" ] || [ -L "$b" ]; then cp -a "$b" "$t.andalus-new" && mv -fT "$t.andalus-new" "$t"; else rm -f "$t"; fi
      echo "  ${t/#$HOME/\~}"
    done
    # what is still in use keeps its line (imports come first in a CSS file)
    for u in window-controls.css:window-buttons thunar-explorer.css:thunar-explorer; do
      css="${u%%:*}"; g="$CFG/$v/gtk.css"
      [ -f "$ASTATE/${u#*:}/manifest" ] && [ -f "$CFG/$v/$css" ] || continue
      ! grep -qsF "$css" "$g" || continue
      { echo "@import url(\"$css\");"; cat "$g" 2>/dev/null || true; } > "$g.andalus-new" && mv -f "$g.andalus-new" "$g"
    done
  done
  rm -rf "$STATE/files" "$STATE/before"
  # (the copies in ~/Backups of what is back in its place)
  backup_forget "$NOTED"
  exit 0
fi

[ "$CHECK" = 1 ] || echo "GTK apps:"
for rel in gtk-3.0/gtk.css gtk-3.0/thunar-caelestia.css gtk-4.0/gtk.css; do
  if [ "$CHECK" = 0 ] && ! cmp -s <(render "$S/.config/$rel") "$CFG/$rel"; then
    took "$rel"; sync_file "$S/.config/$rel" "$CFG/$rel" 644 render; gave "$rel"
  else sync_file "$S/.config/$rel" "$CFG/$rel" 644 render; fi
done
# window-controls.css is generated: the buttons' height follows Klassy's title bar (the same file
# the "Unified window buttons" tweak, window-buttons.sh, writes)
H="$(wb_height)"
for v in gtk-3.0 gtk-4.0; do
  t="$CFG/$v/window-controls.css"
  cmp -s <(wb_css "$v" "$H") "$t" && continue
  if [ "$CHECK" = 1 ]; then differ "${t/#$HOME/\~}"; continue; fi
  took "$v/window-controls.css"; backup "$t"; mkdir -p "$CFG/$v"
  wb_css "$v" "$H" > "$t.andalus-new" && mv -f "$t.andalus-new" "$t"
  gave "$v/window-controls.css"
  echo "  ${t/#$HOME/\~}"
done

# gtk.css imports files that other programs write later: colors.css (kde-gtk-config, from the KDE
# colour scheme, as *_breeze names) and noctalia.css (Noctalia's theme template, under the names
# adw-gtk3 and libadwaita use). Until they exist, every GTK app prints "Theme parser error ... No
# such file", and without Noctalia nothing gives those apps the desktop's colours: they stayed
# neutral grey beside a coloured desktop. So a stand-in is written (lib/gtk-colors.sh): on KDE it
# names the scheme's colours, elsewhere it is empty. A program's own file is never replaced, only
# one Noctalia left behind after it was removed (its colours belong to an old wallpaper).
for v in gtk-3.0 gtk-4.0; do
  while IFS= read -r f; do
    case "$f" in ""|*/*|.*|*[!A-Za-z0-9._-]*) continue ;; esac
    [ -e "$S/.config/$v/$f" ] && continue   # shipped (synced above)
    [ "$f" = window-controls.css ] && continue   # generated above
    t="$CFG/$v/$f"; want=""; old=0
    if [ -e "$t" ] || [ -L "$t" ]; then
      case "$f" in colors.css|noctalia.css) ;; *) continue ;; esac
      if grep -qF "$GC_MARK" "$t" 2>/dev/null; then
        # ours: colors.css only stands in until KDE writes it, so its values are not compared
        [ "$f" != colors.css ] || ! grep -q define-color "$t" || continue
      elif [ "$f" = noctalia.css ] && ! have noctalia; then old=1
      else continue; fi
      want="$(gc_standin "$f")"
      [ "$(cat "$t")" = "$want" ] && continue
    fi
    [ -n "$want" ] || want="$(gc_standin "$f")"
    if [ "$CHECK" = 1 ]; then differ "${t/#$HOME/\~} (stands in until its program writes it)"; continue; fi
    [ $old = 0 ] || backup "$t"
    took "$v/$f"; mkdir -p "$CFG/$v"; [ ! -L "$t" ] || rm -f "$t"
    printf '%s\n' "$want" > "$t.andalus-new" && mv -f "$t.andalus-new" "$t"
    gave "$v/$f"
  done < <(sed -n -E "s/^@import[[:space:]]+(url\()?['\"]([^'\"]+)['\"]\)?;.*/\2/p" "$S/.config/$v/gtk.css")
done

[ "$CHECK" = 1 ] || { backup_remember "$NOTED"; backup_note; }
finish
