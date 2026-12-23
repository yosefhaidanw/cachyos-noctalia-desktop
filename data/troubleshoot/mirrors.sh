#!/bin/bash
# Slow or failing downloads ("failed retrieving file", 404 errors): how old the mirror lists are;
# rank the mirrors again by speed (CachyOS's own tool, else reflector).
. "$(dirname "$0")/lib.sh"

LISTS=(/etc/pacman.d/mirrorlist /etc/pacman.d/cachyos-mirrorlist /etc/pacman.d/cachyos-v3-mirrorlist /etc/pacman.d/cachyos-v4-mirrorlist)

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
        need_no_lock || exit 1
        now=$(stamp)
        for f in "${LISTS[@]}"; do
            [ -f "$f" ] || continue
            run cp -a "$f" "$f.andalus-$now" || { say fail mirrors_failed; exit 1; }
        done
        # the old lists again when the tool fails or leaves a list without a mirror: with none,
        # nothing can be updated or installed
        put_back() {
            for f in "${LISTS[@]}"; do
                [ -f "$f.andalus-$now" ] || continue
                run cp -a "$f.andalus-$now" "$f" || { say fail mirrors_not_restored "$f.andalus-$now"; exit 1; }
            done
            say fail mirrors_failed
            exit 1
        }
        if have cachyos-rate-mirrors; then
            run cachyos-rate-mirrors || put_back
        elif have reflector; then
            run reflector --protocol https --latest 30 --sort rate --number 15 --save /etc/pacman.d/mirrorlist || put_back
        else
            say fail mirrors_no_tool
            exit 1
        fi
        for f in "${LISTS[@]}"; do
            [ -f "$f.andalus-$now" ] || continue
            grep -q '^[[:space:]]*Server' "$f.andalus-$now" || continue
            grep -q '^[[:space:]]*Server' "$f" 2>/dev/null || put_back
        done
        for f in "${LISTS[@]}"; do keep_newest "$f.andalus-" 3; done
        say done mirrors_ranked
        ;;
    *) exit 2 ;;
esac
