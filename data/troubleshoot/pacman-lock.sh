#!/bin/bash
# "unable to lock database": a lock file left behind by an update that was cut off. Removed only
# when no package manager is running.
. "$(dirname "$0")/lib.sh"

LOCK=/var/lib/pacman/db.lck
busy() {
    local p
    for p in pacman paru yay pamac pamac-daemon octopi-helper packagekitd pikaur aura trizen makepkg; do
        running "$p" && { echo "$p"; return 0; }
    done
    return 1
}

case "${1:-check}" in
    detect)
        have pacman || exit 3
        ;;
    check)
        if [ ! -e "$LOCK" ]; then say ok lock_none; exit 0; fi
        age=$(( $(date +%s) - $(stat -c %Y "$LOCK" 2>/dev/null || date +%s) ))
        fact ts_lock_age "$((age / 60)) min"
        if p=$(busy); then
            say info lock_in_use "$p"
        else
            say warn lock_stale
            item remove-lock "$LOCK"
            offer remove-lock
        fi
        ;;
    remove-lock)
        need_root
        [ -e "$LOCK" ] || { say ok lock_none; exit 3; }
        if p=$(busy); then say fail lock_in_use "$p"; exit 1; fi
        run rm -f "$LOCK"
        say done lock_removed
        ;;
    *) exit 2 ;;
esac
