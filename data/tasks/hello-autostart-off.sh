#!/usr/bin/env bash
# CachyOS Hello stops opening at every login (its "Launch at start" switch: the autostart entry
# copied from /etc/skel). CachyOS Hello itself stays installed and in the menu.
# The removed entry is kept in ~/Backups/andalus-hello-autostart-off-<time>/; --undo puts it back.
TASK_CAN_UNDO=1
source "$(dirname "$0")/lib/common.sh"
A="$CFG/autostart/cachyos-hello.desktop"
records "file|$A"
if [ "$UNDO" = 1 ]; then
  # no record (an older Andalus): the entry every new account gets
  if [ "$RECORDED" = legacy ] && [ ! -e "$A" ] && [ -f /etc/skel/.config/autostart/cachyos-hello.desktop ]; then
    mkdir -p "$(dirname "$A")"; cp /etc/skel/.config/autostart/cachyos-hello.desktop "$A"
  fi
  echo "CachyOS Hello starts at login again."; undone
fi
# (switched off on Performance > Starts with the PC: off already, and that switch turns it on again)
if [ -e "$A" ] && ! autostart_off "$A"; then
  if [ "$CHECK" = 1 ]; then differ "remove ~/.config/autostart/cachyos-hello.desktop"
  else backup "$A"; rm -f "$A"; echo "CachyOS Hello no longer starts at login."; backup_note; fi
fi
finish
