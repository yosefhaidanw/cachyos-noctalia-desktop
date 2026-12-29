#!/bin/bash
# Sleep and wake: did the PC come back the last times? A PC that did not wake was restarted by
# hand, so the start BEFORE this one tells. Then the sleep mode and the NVIDIA sleep services.
. "$(dirname "$0")/lib.sh"
WENT="PM: suspend entry|Performing sleep operation|Entering sleep state"
CAME="PM: suspend exit|System returned from sleep"

# the last thing said about sleep in start $1: "slept <seconds since 1970>", "woke …" or nothing
last_sleep() {
    journalctl -b "$1" -q --no-pager -o short-unix --grep "$WENT|$CAME" 2>/dev/null | grep -E ' (kernel|systemd-sleep)(\[[0-9]+\])?: ' | tail -n 1 |
        awk -v c="$CAME" '{split($1, t, "."); print ($0 ~ c ? "woke" : "slept"), t[1]}'
}
at() { date -d "@$1" '+%Y-%m-%d %H:%M'; }

case "${1:-check}" in
    detect)
        [ -r "$ROOT/sys/power/state" ] || exit 3
        ;;
    check)
        said=
        n=0; when=
        for b in -1 -2 -3; do
            read -r what t < <(last_sleep $b)
            if [ "${what:-}" = slept ]; then n=$((n + 1)); [ -z "$when" ] && when=$t; fi
            what=
        done
        if [ $n = 1 ]; then said=1; say warn sleep_no_wake "$(at "$when")"
        elif [ $n -gt 1 ]; then said=1; say warn sleep_no_wake_often "$n" "$(at "$when")"
        fi
        # (an empty battery ends a sleep the same way)
        if [ $n -gt 0 ] && grep -qs Battery "$ROOT"/sys/class/power_supply/BAT*/type; then say info sleep_or_battery; fi
        # sleep that was refused: the PC stayed on
        if journalctl -k -b -q --no-pager -o cat --grep 'PM: Some devices failed to suspend|PM: failed to suspend|Freezing .* failed after|early wake event detected' 2>/dev/null | grep -q .; then said=1; say warn sleep_refused; fi
        ms=$(cat "$ROOT/sys/power/mem_sleep" 2>/dev/null)
        cur=$(echo "$ms" | sed -n 's/.*\[\([a-z0-9]*\)\].*/\1/p')
        [ -n "$cur" ] && fact ts_sleep_mode "$cur"
        if [ -e "$ROOT/sys/module/nvidia" ]; then
            miss=
            for u in nvidia-suspend.service nvidia-resume.service nvidia-hibernate.service; do
                systemctl cat "$u" >/dev/null 2>&1 || continue
                systemctl is-enabled --quiet "$u" 2>/dev/null || miss="$miss $u"
            done
            [ -n "$miss" ] && { said=1; say warn sleep_nvidia_services "${miss# }"; offer nvidia-services; }
            p=$(grep -h PreserveVideoMemoryAllocations "$ROOT/proc/driver/nvidia/params" 2>/dev/null | awk '{print $2}')
            [ "$p" = 0 ] && { said=1; say warn sleep_nvidia_preserve; }
        fi
        # (hibernation room and the ACPI list belong to Details, not to the answer)
        echo "\$ sleep in the last starts"
        for b in -3 -2 -1 0; do journalctl -b $b -q --no-pager -o short --grep "$WENT|$CAME" 2>/dev/null | tail -n 4; done
        [ -n "$said" ] && exit 0
        read -r what t < <(last_sleep 0)
        if [ "${what:-}" = woke ]; then say ok sleep_woke "$(at "$t")"; else say info sleep_none_yet; fi
        ;;
    nvidia-services)
        need_root
        for u in nvidia-suspend.service nvidia-resume.service nvidia-hibernate.service; do
            systemctl cat "$u" >/dev/null 2>&1 || continue
            run systemctl enable "$u" || { say fail sleep_nvidia_failed "$u"; exit 1; }
            any=1
        done
        # this driver brings no such services
        [ -n "${any:-}" ] || exit 3
        say done sleep_nvidia_enabled
        ;;
    *) exit 2 ;;
esac
