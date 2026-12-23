#!/bin/bash
# Services that failed to start (system and your own), each with what it is and its last log
# lines; try them once more.
. "$(dirname "$0")/lib.sh"

failed() { systemctl "$@" --failed --plain --no-legend 2>/dev/null | awk '{print $1}' | grep -v '^●' | grep .; }
# units whose start does something to the whole PC (sleep, switch off, the boot loader, a disk, the
# session in use) or that cannot be started by hand: "try again" only clears their error
hands_off() {
    local s=() x
    [ "${2:-}" = user ] && s=(--user)
    case $1 in
        *suspend*|*hibernat*|*hybrid-sleep*|*-resume.service|*sleep.service) return 0 ;;
        *poweroff*|*reboot*|*halt.service|*kexec*|*shutdown*|systemd-exit.service|*factory-reset*|*storage-target-mode*) return 0 ;;
        emergency.*|rescue.*|initrd-*|*switch-root*|plymouth-*|systemd-firstboot*|*.target|*.scope|*.slice) return 0 ;;
        systemd-fsck*|systemd-cryptsetup@*|systemd-veritysetup@*|systemd-repart*|systemd-makefs@*|systemd-mkswap@*|systemd-growfs*|systemd-sysupdate*) return 0 ;;
        systemd-boot-update.service|systemd-bootctl*|systemd-bless-boot*) return 0 ;;
        dbus.service|dbus-broker.service|systemd-logind.service|user@*|user-runtime-dir@*) return 0 ;;
    esac
    # a login screen takes the display from whoever is using it
    [ ${#s[@]} = 0 ] && [ "$1" = "$(systemctl show -p Id --value display-manager.service 2>/dev/null)" ] && return 0
    # any other that switches the PC off or puts it to sleep, by its command or when it ends
    x=$(systemctl "${s[@]}" show -p ExecStart -p ExecStartPost -p SuccessAction -p FailureAction "$1" 2>/dev/null)
    grep -qE '^(SuccessAction|FailureAction)=(reboot|poweroff|exit|soft-reboot|kexec|halt)' <<< "$x" && return 0
    grep -E '^Exec' <<< "$x" | grep -qE '(^|[^[:alnum:]_-])(poweroff|reboot|shutdown|halt|kexec|suspend|hibernate|hybrid-sleep|suspend-then-hibernate|soft-reboot|rtcwake)([^[:alnum:]_-]|$)'
}
# try the failed units once more ($1: system or user)
again() {
    local s=() list u bad=0
    [ "$1" = user ] && s=(--user)
    list=$(failed "${s[@]}")
    [ -n "$list" ] || exit 3
    while read -r u; do
        if hands_off "$u" "$1"; then
            if run systemctl "${s[@]}" reset-failed "$u"; then say done units_cleared "$u"; else say fail units_still_failed "$u"; bad=1; fi
            continue
        fi
        run systemctl "${s[@]}" reset-failed "$u" || true
        if run systemctl "${s[@]}" restart "$u" && sleep 2 && ! systemctl "${s[@]}" is-failed --quiet "$u"; then say done units_recovered "$u"; else say fail units_still_failed "$u"; bad=1; fi
    done <<< "$list"
    exit $bad
}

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
                    say warn units_failed_user "${d:-$u}"
                    if hands_off "$u" user; then say info units_hands_off "$u"; else offer retry-user; fi
                    echo "\$ journalctl --user -u $u -n 8"; journalctl --user -u "$u" -b -n 8 --no-pager -q -o short 2>&1
                else
                    d=$(systemctl show -p Description --value "$u" 2>/dev/null)
                    say warn units_failed "${d:-$u}"
                    if hands_off "$u" system; then say info units_hands_off "$u"; else offer retry; fi
                    echo "\$ journalctl -u $u -n 8"; journalctl -u "$u" -b -n 8 --no-pager -q -o short 2>&1
                fi
            done <<< "$list"
        done
        if [ $n = 0 ]; then say ok units_none; fi
        ;;
    retry)
        need_root
        again system
        ;;
    retry-user)
        again user
        ;;
    *) exit 2 ;;
esac
