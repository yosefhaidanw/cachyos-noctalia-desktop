#!/usr/bin/env bash
# MangoHud overlay config (~/.config/MangoHud/MangoHud.conf: FPS, frame time, CPU/GPU load and
# temperatures, toggled with Right Shift+F12; logs in ~/MangoHud). Use it in Steam with the launch
# option `game-performance mangohud %command%` (or `mangohud %command%`).
source "$(dirname "$0")/lib/common.sh"
sync_file "$F/dotfiles/.config/MangoHud/MangoHud.conf" "$CFG/MangoHud/MangoHud.conf" 644 render
if [ "$CHECK" = 1 ]; then [ -d "$HOME/MangoHud" ] || differ "~/MangoHud (log folder)"
else mkdir -p "$HOME/MangoHud"; backup_note; fi
finish
