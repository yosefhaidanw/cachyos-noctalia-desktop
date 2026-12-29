#!/bin/bash
# Why an update fails. pacman writes failures to the
# screen and NOT to /var/log/pacman.log, so today's checks of that file never find one. This plays
# the update through on a copy of the package lists, in the person's own cache: nothing is
# installed, no password. Uses the internet.
. "$(dirname "$0")/lib.sh"
DB=${ANDALUS_TRY_DB:-${XDG_CACHE_HOME:-$HOME/.cache}/andalus/update-try}
case "${1:-check}" in
    detect)
        have pacman && have fakeroot || exit 3
        ;;
    check)
        mkdir -p "$DB" || exit 1
        ln -sfn "$ROOT/var/lib/pacman/local" "$DB/local"
        rm -f "$DB/db.lck"
        echo "\$ pacman -Sy (on a copy)"
        e=$(timeout 90 fakeroot -- pacman -Sy --disable-sandbox-filesystem --dbpath "$DB" --logfile /dev/null 2>&1 >/dev/null); r=$?
        echo "$e"
        if [ $r != 0 ]; then
            case $e in
                *'PGP signature'*|*'unknown trust'*|*'invalid or corrupted database'*) say fail try_keys; offer refresh-keys ;;
                *404*) say fail try_mirror; offer rank-mirrors ;;
                *'Could not resolve host'*|*'Failed to connect'*|*'Connection timed out'*|*'Resolving timed out'*) say fail try_offline ;;
                *) if [ $r = 124 ]; then say fail try_mirror; offer rank-mirrors; else say fail try_unknown; fi ;;
            esac
            exit 0
        fi
        echo "\$ pacman -Su --print (on a copy)"
        e=$(timeout 30 pacman -Sup --dbpath "$DB" --logfile /dev/null --print-format '%s' 2>&1); r=$?
        if [ $r != 0 ]; then
            echo "$e"
            # ":: installing glibfoo (2.0-1) breaks dependency 'glibfoo<2' required by oldapp"
            who=$(echo "$e" | sed -n "s/.* breaks dependency .* required by \([^ ]*\)\$/\1/p" | sort -u | tr '\n' ' ')
            two=$(echo "$e" | sed -n 's/^:: \([^ ]*\) and \([^ ]*\) are in conflict.*/\1 \2/p' | head -n 1)
            if [ -n "$who" ]; then say fail try_holds "${who% }"
            elif [ -n "$two" ]; then say fail try_conflict $two
            else say fail try_unknown
            fi
            exit 0
        fi
        bytes=$(echo "$e" | awk '/^[0-9]+$/ {s += $1; n++} END {printf "%.0f %d", s, n}')
        read -r size n <<< "$bytes"
        free=$(free_bytes "$ROOT/var/cache/pacman/pkg")
        # downloads, and what they unpack to: about three times as much [our estimate]
        if [ "${size:-0}" -gt 0 ] && [ "${free:-0}" -lt $((size * 4)) ]; then say fail try_space "$(human "$free")" "$(human $((size * 4)))"; offer free-space
        # (with pacman's lock there nothing goes ahead: pacman-lock says which kind it is)
        elif [ -e "$ROOT/var/lib/pacman/db.lck" ]; then :
        elif [ "${n:-0}" = 0 ]; then say ok try_nothing
        else say ok try_ready "$n" "$(human "$size")"
        fi
        ;;
    *) exit 2 ;;
esac
