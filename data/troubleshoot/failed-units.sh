#!/bin/bash
# Services that failed to start (system and your own), each with what it is and its last log
# lines; try them once more.
. "$(dirname "$0")/lib.sh"

failed() { systemctl "$@" --failed --plain --no-legend 2>/dev/null | awk '{print $1}' | grep -v '^●' | grep .; }

case "${1:-check}" in
    detect)
        have systemctl || exit 3
        ;;
    check)
        n=0
        for scope in system user; do
            if [ $scope = user ]; then list=$(failed --user); else list=$(failed); fi
            [ -n "$list" ] || continue
            while read -r u; do
                n=$((n + 1))
                if [ $scope = user ]; then
                    d=$(systemctl --user show -p Description --value "$u" 2>/dev/null)
                    say warn units_failed_user "$u" "${d:-$u}"
                    offer retry-user
                    echo "\$ journalctl --user -u $u -n 8"; journalctl --user -u "$u" -b -n 8 --no-pager -q -o short 2>&1
                else
                    d=$(systemctl show -p Description --value "$u" 2>/dev/null)
                    say warn units_failed "$u" "${d:-$u}"
                    offer retry
                    echo "\$ journalctl -u $u -n 8"; journalctl -u "$u" -b -n 8 --no-pager -q -o short 2>&1
                fi
            done <<< "$list"
        done
        [ $n = 0 ] && say ok units_none
        ;;
    retry)
        need_root
        list=$(failed)
        [ -n "$list" ] || exit 3
        bad=0
        while read -r u; do
            run systemctl reset-failed "$u"
            run systemctl restart "$u"
            sleep 2
            if systemctl is-failed --quiet "$u"; then say fail units_still_failed "$u"; bad=1; else say done units_recovered "$u"; fi
        done <<< "$list"
        exit $bad
        ;;
    retry-user)
        list=$(failed --user)
        [ -n "$list" ] || exit 3
        bad=0
        while read -r u; do
            run systemctl --user reset-failed "$u"
            run systemctl --user restart "$u"
            sleep 2
            if systemctl --user is-failed --quiet "$u"; then say fail units_still_failed "$u"; bad=1; else say done units_recovered "$u"; fi
        done <<< "$list"
        exit $bad
        ;;
    *) exit 2 ;;
esac
