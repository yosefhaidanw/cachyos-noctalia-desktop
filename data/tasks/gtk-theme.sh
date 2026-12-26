#!/usr/bin/env bash
# GTK apps match the desktop (docs/14 §4.7): the gtk.css import chain and Andalus' window controls
# for GTK 3 and 4 (46 px square buttons as tall as Klassy's title bar, red close: lib/window-buttons.sh), Thunar's look, and
# stand-ins for the colour files other programs write later (colors.css from kde-gtk-config /
# KDE Material You Colors, noctalia.css from Noctalia's GTK template), which give GTK apps the KDE
# colours when there is no Noctalia. The theme name, icons, fonts
# and cursor are typed look options (gsettings + settings.ini lines), not part of this task.
# Replaced files go to ~/Backups/andalus-gtk-theme-<time>/.
source "$(dirname "$0")/lib/common.sh"
source "$(dirname "$0")/lib/window-buttons.sh"
source "$(dirname "$0")/lib/gtk-colors.sh"
S="$F/dotfiles"

[ "$CHECK" = 1 ] || echo "GTK apps:"
for rel in gtk-3.0/gtk.css gtk-3.0/thunar-caelestia.css gtk-4.0/gtk.css; do
  sync_file "$S/.config/$rel" "$CFG/$rel" 644 render
done
# window-controls.css is generated: the buttons' height follows Klassy's title bar (the same file
# the "Unified window buttons" tweak, window-buttons.sh, writes)
H="$(wb_height)"
for v in gtk-3.0 gtk-4.0; do
  t="$CFG/$v/window-controls.css"
  cmp -s <(wb_css "$v" "$H") "$t" && continue
  if [ "$CHECK" = 1 ]; then differ "${t/#$HOME/\~}"; continue; fi
  backup "$t"; mkdir -p "$CFG/$v"
  wb_css "$v" "$H" > "$t.andalus-new" && mv -f "$t.andalus-new" "$t"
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
    t="$CFG/$v/$f"; want="$(gc_standin "$f")"; old=0
    if [ -e "$t" ] || [ -L "$t" ]; then
      case "$f" in colors.css|noctalia.css) ;; *) continue ;; esac
      if grep -qF "$GC_MARK" "$t" 2>/dev/null; then
        # ours: colors.css only stands in until KDE writes it, so its values are not compared
        [ "$f" != colors.css ] || ! grep -q define-color "$t" || continue
      elif [ "$f" = noctalia.css ] && ! have noctalia; then old=1
      else continue; fi
      [ "$(cat "$t")" = "$want" ] && continue
    fi
    if [ "$CHECK" = 1 ]; then differ "${t/#$HOME/\~} (stands in until its program writes it)"; continue; fi
    [ $old = 0 ] || backup "$t"
    mkdir -p "$CFG/$v"; [ ! -L "$t" ] || rm -f "$t"
    printf '%s\n' "$want" > "$t.andalus-new" && mv -f "$t.andalus-new" "$t"
  done < <(sed -n -E "s/^@import[[:space:]]+(url\()?['\"]([^'\"]+)['\"]\)?;.*/\2/p" "$S/.config/$v/gtk.css")
done

[ "$CHECK" = 1 ] || backup_note
finish
