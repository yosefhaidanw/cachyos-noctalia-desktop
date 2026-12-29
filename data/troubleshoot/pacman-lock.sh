#!/bin/bash
# "unable to lock database": a lock file left behind by an update that was cut off, or brought back
# by a snapshot. Removed only when nothing that changes packages is at work (lib.sh, lock_state).
. "$(dirname "$0")/lib.sh"

LOCK=$ROOT/var/lib/pacman/db.lck

case "${1:-check}" in
    detect)
        have pacman || exit 3
        ;;
    check)
        lock_state
        [ $LOCK_IS = none ] || fact ts_lock_age "$((LOCK_AGE / 60)) min"
        case $LOCK_IS in
            none) say ok lock_none ;;
            work) say info lock_in_use "$LOCK_BY" ;;
            fresh) say info lock_fresh ;;
            left)
                say fail lock_stale
                item remove-lock "$LOCK"
                offer remove-lock
                ;;
        esac
        ;;
    remove-lock)
        need_root
        lock_state
        case $LOCK_IS in
            none) say ok lock_none; exit 3 ;;
            work) say fail lock_in_use "$LOCK_BY"; exit 1 ;;
            fresh) say fail lock_fresh; exit 1 ;;
        esac
        run rm -f "$LOCK" || { say fail lock_not_removed; exit 1; }
        say done lock_removed
        ;;
    *) exit 2 ;;
esac
