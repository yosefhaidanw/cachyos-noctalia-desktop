#!/bin/bash
# Slow or failing downloads ("failed retrieving file", 404 errors): how old the mirror lists are;
# rank the mirrors again by speed (CachyOS's own tool, else reflector).
. "$(dirname "$0")/lib.sh"

case "${1:-check}" in
    detect)
        [ -f /etc/pacman.d/mirrorlist ] || exit 3
        ;;
    check)
        for f in /etc/pacman.d/mirrorlist /etc/pacman.d/cachyos-mirrorlist; do
            [ -f "$f" ] || continue
            days=$(( ($(date +%s) - $(stat -c %Y "$f")) / 86400 ))
            n=$(grep -c '^[[:space:]]*Server' "$f")
            say info mirrors_list "$(basename "$f")" "$n" "$days"
            [ "$n" = 0 ] && say fail mirrors_empty "$(basename "$f")"
        done
        if tail -n 300 /var/log/pacman.log 2>/dev/null | grep -qiE 'failed retrieving file|404|could not resolve host|operation too slow'; then
            say warn mirrors_errors
        fi
        if have cachyos-rate-mirrors; then fact ts_tool cachyos-rate-mirrors; offer rank
        elif have reflector; then fact ts_tool reflector; offer rank
        else say info mirrors_no_tool
        fi
        ;;
    rank)
        need_root
        [ -e /var/lib/pacman/db.lck ] && { say fail lock_busy; exit 1; }
        if have cachyos-rate-mirrors; then
            run cachyos-rate-mirrors || { say fail mirrors_failed; exit 1; }
        elif have reflector; then
            run cp -a /etc/pacman.d/mirrorlist "/etc/pacman.d/mirrorlist.andalus-$(date +%Y%m%d-%H%M%S)"
            run reflector --protocol https --latest 30 --sort rate --number 15 --save /etc/pacman.d/mirrorlist || { say fail mirrors_failed; exit 1; }
        else
            say fail mirrors_no_tool
            exit 1
        fi
        say done mirrors_ranked
        ;;
    *) exit 2 ;;
esac
