#!/bin/bash
# Programs of this person that crashed in the last three days, the most frequent first,
# and whether each was updated since (then it is worth another try). Only looks.
. "$(dirname "$0")/lib.sh"
case "${1:-check}" in
    detect)
        have coredumpctl || exit 3
        ;;
    check)
        me=$(id -u)
        list=$(timeout 10 coredumpctl list --json=short --since=-3d 2>/dev/null | sed 's/},{/}\n{/g' | awk -v me="$me" '
            function f(k,  r) { if (match($0, "\"" k "\":(\"[^\"]*\"|[0-9]+|null)")) { r = substr($0, RSTART + length(k) + 3, RLENGTH - length(k) - 3); gsub(/^"|"$/, "", r); return r } return "" }
            f("uid") == me && f("exe") ~ /^\// { e = f("exe"); n[e]++; t[e] = substr(f("time"), 1, 10) }
            END { for (e in n) print n[e], t[e], e }' | sort -k1,1nr -k2,2nr)
        if [ -z "$list" ]; then say ok crashes_none; exit 0; fi
        echo "\$ coredumpctl list --since=-3d"; echo "$list"
        # only what a person opens: a background service that falls over is not "a program won't open"
        # (it stays in Details, and in failed-units)
        opened() { grep -lsE "^Exec=(env [^ ]*=[^ ]* )?(/[^ ]*/)?$(basename "$1" | sed 's/[.+*]/\\&/g')( |\$)" "$ROOT"/usr/share/applications/*.desktop 2>/dev/null | while IFS= read -r f; do grep -qi '^NoDisplay=true' "$f" || echo "$f"; done | grep -q .; }
        # what draws the desktop is not "a program that won't open": the taskbar is gone for a moment
        part() { case "$1" in noctalia) echo Noctalia ;; plasmashell) echo Plasma ;; esac; }
        shown=0
        while read -r n t e; do
            [ $shown -lt 3 ] || break
            p=$(part "$(basename "$e")")
            [ -n "$p" ] || [ ! -e "$ROOT$e" ] || opened "$e" || continue
            shown=$((shown + 1))
            new=$(stat -c %Z "$ROOT$e" 2>/dev/null)
            if [ -z "$new" ]; then say info crashes_gone "$(basename "$e")"
            elif [ "$new" -gt "$t" ]; then say info crashes_updated "$(basename "$e")" "$n"
            # (once: it was back before anybody could ask)
            elif [ -n "$p" ]; then if [ "$n" -gt 1 ]; then say warn crashes_desktop "$p" "$n"; else shown=$((shown - 1)); fi
            elif [ "$n" = 1 ]; then say warn crashes_once "$(basename "$e")"
            else say warn crashes_found "$(basename "$e")" "$n"
            fi
        done <<< "$list"
        [ $shown -gt 0 ] || say ok crashes_none
        ;;
    *) exit 2 ;;
esac
