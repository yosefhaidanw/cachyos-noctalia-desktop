#!/usr/bin/env bash
# MangoHud overlay config (~/.config/MangoHud/MangoHud.conf: FPS, frame time, CPU/GPU load and
# temperatures, toggled with Ctrl+Shift+F10; logs in ~/MangoHud). Use it in Steam with the launch
# option `game-performance mangohud %command%` (or `mangohud %command%`).
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
records "file|$CFG/MangoHud/MangoHud.conf"
if [ "$UNDO" = 1 ]; then
  echo "MangoHud: back to before"
  if [ "$RECORDED" = legacy ]; then tell undo_no_record mangohud-config; fi
  rmdir "$HOME/MangoHud" 2>/dev/null || true   # (with logs in it, it stays)
  undone
fi
sync_file "$F/dotfiles/.config/MangoHud/MangoHud.conf" "$CFG/MangoHud/MangoHud.conf" 644 render
if [ "$CHECK" = 1 ]; then [ -d "$HOME/MangoHud" ] || differ "~/MangoHud (log folder)"
else mkdir -p "$HOME/MangoHud"; backup_note; fi
finish
