#!/bin/bash
# "unable to lock database": a lock file left behind by an update that was cut off. Removed only
# when no package manager is running, no program holds the file, and it is not fresh.
. "$(dirname "$0")/lib.sh"

LOCK=$ROOT/var/lib/pacman/db.lck
busy() {
    local p
    for p in pacman paru yay pamac pamac-daemon octopi-helper packagekitd pikaur aura trizen makepkg; do
        running "$p" && { echo "$p"; return 0; }
    done
    return 1
}
# a program that has the lock open (pacman keeps it open while it works; as the user only your own
# programs can be seen, as root all)
holder() {
    local d
    d=$(find /proc/[0-9]*/fd -lname "$LOCK" -print -quit 2>/dev/null)
    [ -n "$d" ] || return 1
    d=${d#/proc/}
    cat "/proc/${d%%/*}/comm" 2>/dev/null || echo "${d%%/*}"
}
age() { echo $(($(date +%s) - $(stat -c %Y "$LOCK" 2>/dev/null || date +%s))); }
# less than ten minutes old: something may be working that is not known here
fresh() { [ "$(age)" -lt 600 ]; }

case "${1:-check}" in
    detect)
        have pacman || exit 3
        ;;
    check)
        if [ ! -e "$LOCK" ]; then say ok lock_none; exit 0; fi
        fact ts_lock_age "$(($(age) / 60)) min"
        if p=$(busy || holder); then
            say info lock_in_use "$p"
        elif fresh; then
            say info lock_fresh
        else
            say warn lock_stale
            item remove-lock "$LOCK"
            offer remove-lock
        fi
        ;;
    remove-lock)
        need_root
        [ -e "$LOCK" ] || { say ok lock_none; exit 3; }
        if p=$(busy || holder); then say fail lock_in_use "$p"; exit 1; fi
        if fresh; then say fail lock_fresh; exit 1; fi
        run rm -f "$LOCK" || { say fail lock_not_removed; exit 1; }
        say done lock_removed
        ;;
    *) exit 2 ;;
esac
