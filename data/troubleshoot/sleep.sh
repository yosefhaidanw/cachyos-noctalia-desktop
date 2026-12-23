#!/bin/bash
# Sleep and wake: the sleep mode the PC uses, what may wake it, the NVIDIA sleep services,
# hibernation room, and what the last sleep logged.
. "$(dirname "$0")/lib.sh"

case "${1:-check}" in
    detect)
        [ -r /sys/power/state ] || exit 3
        ;;
    check)
        ms=$(cat /sys/power/mem_sleep 2>/dev/null)
        cur=$(echo "$ms" | sed -n 's/.*\[\([a-z0-9]*\)\].*/\1/p')
        [ -n "$cur" ] && fact ts_sleep_mode "$cur"
        if [ "$cur" = s2idle ] && echo "$ms" | grep -qw deep; then warned=1; say info sleep_s2idle_deep; fi
        if has_gpu nvidia && [ -e /sys/module/nvidia ]; then
            miss=
            for u in nvidia-suspend.service nvidia-resume.service nvidia-hibernate.service; do
                systemctl cat "$u" >/dev/null 2>&1 || continue
                systemctl is-enabled --quiet "$u" 2>/dev/null || miss="$miss $u"
            done
            if [ -n "$miss" ]; then warned=1; say warn sleep_nvidia_services "${miss# }"; offer nvidia-services; else say ok sleep_nvidia_ok; fi
            p=$(grep -h PreserveVideoMemoryAllocations /proc/driver/nvidia/params 2>/dev/null | awk '{print $2}')
            [ "$p" = 0 ] && { warned=1; say warn sleep_nvidia_preserve; }
        fi
        w=$(awk '$3 ~ /enabled/ {print $1}' /proc/acpi/wakeup 2>/dev/null | tr '\n' ' ')
        # the ACPI names (GPP0, XHC0…) mean little in a chip: Details only
        [ -n "$w" ] && { echo "may wake the PC: $w"; echo "\$ cat /proc/acpi/wakeup"; cat /proc/acpi/wakeup; }
        swap=$(swapon --show=NAME --noheadings 2>/dev/null | grep -v zram | grep -c .)
        if [ "$swap" = 0 ]; then warned=1; say info sleep_no_hibernate; fi
        echo "\$ journalctl -b (sleep, last 15)"
        j=$(journalctl -b --no-pager -q -n 15 -o short --grep 'PM: suspend|PM: resume|Freezing|suspend entry|suspend exit|ACPI: PM:|hibernat' 2>/dev/null)
        echo "$j"
        echo "$j" | grep -qiE 'failed|error' && { warned=1; say warn sleep_errors; }
        [ -z "$j" ] && say info sleep_none_yet
        # nothing to say above: say that it looks right
        [ -n "${warned:-}" ] || say ok sleep_ok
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
