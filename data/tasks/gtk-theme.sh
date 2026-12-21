#!/usr/bin/env bash
# GTK apps match the desktop (docs/14 §4.7): the gtk.css import chain and Andalus' window controls
# for GTK 3 and 4 (square, full-height buttons with a red close, like Klassy's), Thunar's look, and
# empty stand-ins for the colour files other programs write later (colors.css from kde-gtk-config /
# KDE Material You Colors, noctalia.css from Noctalia's GTK template). The theme name, icons, fonts
# and cursor are typed look options (gsettings + settings.ini lines), not part of this task.
# Replaced files go to ~/Backups/andalus-gtk-theme-<time>/.
source "$(dirname "$0")/lib/common.sh"
S="$F/dotfiles"

[ "$CHECK" = 1 ] || echo "GTK apps:"
for rel in gtk-3.0/gtk.css gtk-3.0/window-controls.css gtk-3.0/thunar-caelestia.css gtk-4.0/gtk.css gtk-4.0/window-controls.css; do
  sync_file "$S/.config/$rel" "$CFG/$rel" 644 render
done

# gtk.css imports files that other programs write later: colors.css (kde-gtk-config, KDE Material
# You Colors) and noctalia.css (Noctalia's theme template). Until they exist, every GTK app prints
# "Theme parser error ... No such file". A neutral empty one stands in; an existing file is never
# replaced.
for v in gtk-3.0 gtk-4.0; do
  while IFS= read -r f; do
    case "$f" in ""|*/*|.*|*[!A-Za-z0-9._-]*) continue ;; esac
    [ -e "$S/.config/$v/$f" ] && continue   # shipped (synced above)
    t="$CFG/$v/$f"
    { [ -e "$t" ] || [ -L "$t" ]; } && continue
    if [ "$CHECK" = 1 ]; then differ "${t/#$HOME/\~} (empty until its program writes it)"; continue; fi
    mkdir -p "$CFG/$v"
    printf '/* Andalus: empty until the program that themes GTK writes this file */\n' > "$t"
  done < <(sed -n -E "s/^@import[[:space:]]+(url\()?['\"]([^'\"]+)['\"]\)?;.*/\2/p" "$S/.config/$v/gtk.css")
done

[ "$CHECK" = 1 ] || backup_note
finish
