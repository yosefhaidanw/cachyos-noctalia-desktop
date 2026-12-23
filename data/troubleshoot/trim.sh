#!/bin/bash
# SSD trim: whether the SSD is trimmed by itself (weekly fstrim.timer, or Btrfs discard=async,
# the CachyOS default); trim now, or switch the weekly timer on.
. "$(dirname "$0")/lib.sh"

ssd() {
    local d
    for d in /sys/block/*; do
        case $(basename "$d") in loop*|ram*|zram*|sr*) continue ;; esac
        [ "$(cat "$d/queue/rotational" 2>/dev/null)" = 0 ] && [ "$(cat "$d/queue/discard_max_bytes" 2>/dev/null)" != 0 ] && return 0
    done
    return 1
}

case "${1:-check}" in
    detect)
        ssd || exit 3
        ;;
    check)
        opts=$(findmnt -n -o OPTIONS / 2>/dev/null)
        auto=0
        if systemctl is-enabled --quiet fstrim.timer 2>/dev/null; then say ok trim_timer; auto=1; fi
        case ",$opts," in *,discard=async,*|*,discard,*) say ok trim_discard; auto=1 ;; esac
        if [ $auto = 0 ]; then say warn trim_off; offer enable-timer; fi
        echo "\$ findmnt -n -o OPTIONS /"; echo "$opts"
        systemctl list-timers fstrim.timer --no-pager 2>&1 | head -3
        offer trim-now
        ;;
    trim-now)
        need_root
        # 64: some file systems were trimmed, others not
        run fstrim -av || { [ $? = 64 ] && say fail trim_partly || say fail trim_failed; exit 1; }
        say done trim_done
        ;;
    enable-timer)
        need_root
        run systemctl enable --now fstrim.timer || { say fail trim_timer_failed; exit 1; }
        say done trim_timer_on
        ;;
    *) exit 2 ;;
esac
