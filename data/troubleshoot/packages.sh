#!/bin/bash
# Package health: updates waiting, missing dependencies, packages with missing files, config
# files to merge (.pacnew), a kernel updated without a restart; update everything or reinstall
# the broken packages.
. "$(dirname "$0")/lib.sh"

# packages with files that are really gone (as the user, unreadable files are not "missing")
broken() { timeout 120 pacman -Qk 2>&1 | grep 'No such file or directory' | sed -n 's/^warning: \([^:]*\): .*/\1/p' | sort -u; }

case "${1:-check}" in
    detect)
        have pacman || exit 3
        ;;
    check)
        if [ ! -d "/usr/lib/modules/$(uname -r)" ]; then say warn pkg_restart_kernel; fi
        last=$(grep 'starting full system upgrade' /var/log/pacman.log 2>/dev/null | tail -1 | sed -E 's/^\[([^]]*)\].*/\1/' | cut -c1-10)
        [ -n "$last" ] && fact ts_last_update "$last"
        if have checkupdates; then
            u=$(timeout 60 checkupdates 2>/dev/null)
            n=$(echo -n "$u" | grep -c .)
            if [ "$n" -gt 0 ]; then say info pkg_updates "$n"; offer update; else say ok pkg_up_to_date; fi
        else
            offer update
        fi
        d=$(pacman -Dk 2>&1)
        echo "\$ pacman -Dk"; echo "$d"
        if echo "$d" | grep -q 'missing'; then say fail pkg_deps_missing; offer update; else say ok pkg_deps_ok; fi
        b=$(broken)
        if [ -n "$b" ]; then
            say warn pkg_broken "$(echo "$b" | wc -l)"
            for p in $b; do item reinstall "$p"; done
            offer reinstall
        else
            say ok pkg_files_ok
        fi
        pn=$(find /etc -name '*.pacnew' 2>/dev/null)
        if [ -n "$pn" ]; then
            say info pkg_pacnew "$(echo "$pn" | wc -l)"
            echo "\$ .pacnew files"; echo "$pn"
        fi
        f=$(pacman -Qmq 2>/dev/null | wc -l)
        [ "$f" -gt 0 ] && fact ts_foreign "$f"
        ;;
    update)
        need_root
        [ -e /var/lib/pacman/db.lck ] && { say fail lock_busy; exit 1; }
        run pacman -Syu --noconfirm || { say fail pkg_update_failed; exit 1; }
        say done pkg_updated
        ;;
    reinstall)
        need_root
        [ -e /var/lib/pacman/db.lck ] && { say fail lock_busy; exit 1; }
        # the whole update first: reinstalling from a newer database alone is a partial upgrade
        run pacman -Syu --noconfirm || { say fail pkg_update_failed; exit 1; }
        b=$(broken)
        [ -n "$b" ] || { say done pkg_updated; exit 0; }
        # only packages the repositories have (an AUR package is rebuilt by its helper)
        repo=$(for p in $b; do pacman -Si "$p" >/dev/null 2>&1 && echo "$p"; done)
        [ -n "$repo" ] || { say info pkg_broken_foreign; exit 3; }
        # shellcheck disable=SC2086
        run pacman -S --noconfirm $repo || { say fail pkg_update_failed; exit 1; }
        say done pkg_reinstalled "$(echo "$repo" | wc -l)"
        ;;
    *) exit 2 ;;
esac
