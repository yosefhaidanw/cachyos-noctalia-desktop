#!/usr/bin/env bash
# After a title-bar height choice (Desktop look → Title bar height): GTK 3 / 4 window buttons follow
# Klassy's new height. Only rewrites window-controls.css where Andalus already wrote it
# ("GTK apps match" or "Unified window buttons"); a home without it is left alone.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
source "$(dirname "$0")/lib/window-buttons.sh"

records "file|$CFG/gtk-3.0/window-controls.css" "file|$CFG/gtk-4.0/window-controls.css"
if [ "$UNDO" = 1 ]; then echo "GTK window buttons: the earlier height"; undone; fi
H="$(wb_height)"
for v in gtk-3.0 gtk-4.0; do
  t="$CFG/$v/window-controls.css"
  [ -f "$t" ] || continue
  cmp -s <(wb_css "$v" "$H") "$t" && continue
  if [ "$CHECK" = 1 ]; then differ "${t/#$HOME/\~}"; continue; fi
  backup "$t"
  wb_css "$v" "$H" > "$t.andalus-new" && mv -f "$t.andalus-new" "$t"
  echo "  ${t/#$HOME/\~}"
done
[ "$CHECK" = 1 ] || backup_note
finish
