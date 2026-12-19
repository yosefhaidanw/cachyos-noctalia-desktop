#!/usr/bin/env bash
# Clean the desktop right-click menu (Plasma folder view): hide Plasma-widget items that are
# meaningless with Noctalia, and hide Plasma's wallpaper dialog (it bypasses Noctalia's color chain).
set -euo pipefail
F=plasma-org.kde.plasma.desktop-appletsrc
CFG="$HOME/.config/$F"
[ -f "$CFG" ] || { echo "No $CFG yet: log into Plasma once first."; exit 1; }
cp "$CFG" "$CFG.bak.$(date +%s)"
systemctl --user stop plasma-plasmashell
sleep 1
ids=$(awk '/^\[Containments\]\[[0-9]+\]$/{id=$0; gsub(/[^0-9]/,"",id)} /^plugin=org.kde.plasma.folder$/{print id}' "$CFG" | sort -u)
for id in $ids; do
  g=(--file "$F" --group Containments --group "$id" --group ActionPlugins --group 0 --group "RightButton;NoModifier")
  for kv in _context=true _open_terminal=true _display_settings=true configure=true \
            _wallpaper=false _run_command=false _lock_screen=false _logout=false "_add panel=false" \
            "add widgets=false" "edit mode=false" "manage activities=false" remove=false \
            "configure shortcuts=false" _sep1=true _sep2=true _sep3=true _sep4=true; do
    kwriteconfig6 "${g[@]}" --key "${kv%%=*}" "${kv#*=}"
  done
  echo "desktop containment $id: menu cleaned"
done
systemctl --user start plasma-plasmashell
