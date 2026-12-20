#!/usr/bin/env bash
# CachyOS Hello stops opening at every login (its "Launch at start" switch: the autostart entry
# copied from /etc/skel). CachyOS Hello itself stays installed and in the menu.
# The removed entry is kept in ~/Backups/andalus-hello-autostart-off-<time>/.
source "$(dirname "$0")/lib/common.sh"
A="$CFG/autostart/cachyos-hello.desktop"
if [ -e "$A" ]; then
  if [ "$CHECK" = 1 ]; then differ "remove ~/.config/autostart/cachyos-hello.desktop"
  else backup "$A"; rm -f "$A"; echo "CachyOS Hello no longer starts at login."; backup_note; fi
fi
finish
