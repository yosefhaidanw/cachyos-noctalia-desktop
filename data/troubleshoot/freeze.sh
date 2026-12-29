#!/bin/bash
# The PC froze or restarted: how the last three starts ended, and what the kernel said
# (graphics card reset, memory full, a fault the hardware itself reports). Only looks.
. "$(dirname "$0")/lib.sh"
at() { date -d "@$1" '+%Y-%m-%d %H:%M'; }
kernel() { journalctl -k -b "$1" -q --no-pager -o cat --grep "$2" 2>/dev/null; }
# (never "Reached target Shutdown": every session that ends says that too, also in a start that
# crashed later. logind says it once, for the whole PC)
ended_well() { journalctl -b "$1" -q --no-pager -o cat -t systemd-logind --grep 'System is (powering down|rebooting|halting)' 2>/dev/null | grep -q .; }
asleep() {
    journalctl -b "$1" -q --no-pager -o cat --grep 'PM: suspend (entry|exit)|Performing sleep operation|Entering sleep state|System returned from sleep' 2>/dev/null | tail -n 1 | grep -qE 'entry|Performing|Entering'
}

case "${1:-check}" in
    detect)
        have journalctl || exit 3
        ;;
    check)
        seen=0; hard=0; when=; gpu=0; soft=0; oom=0; mce=0; bus=0; killed=
        for b in 0 -1 -2 -3; do
            last=$(journalctl -b $b -q --no-pager -o short-unix -n 1 2>/dev/null | cut -d. -f1)
            [ -n "$last" ] || continue
            if [ $b != 0 ]; then
                seen=$((seen + 1))
                if ! ended_well $b && ! asleep $b; then hard=$((hard + 1)); [ -z "$when" ] && when=$last; fi
            fi
            k=$(kernel $b 'ring .* timeout|GPU reset begin|reset succeeded|soft recovered|NVRM: Xid|GPU HANG|Out of memory: Killed process|\[Hardware Error\]')
            [ -n "$k" ] || continue
            echo "\$ kernel, start $b"; echo "$k" | tail -n 12
            echo "$k" | grep -qE 'GPU reset begin|GPU HANG|NVRM: Xid' && gpu=$((gpu + 1))
            echo "$k" | grep -qE 'soft recovered|Ring .* reset succeeded' && soft=$((soft + 1))
            echo "$k" | grep -qE 'NVRM: Xid [^,]*: 79,' && bus=1
            echo "$k" | grep -q '\[Hardware Error\]' && mce=$((mce + 1))
            p=$(echo "$k" | sed -n 's/.*Out of memory: Killed process [0-9]* (\([^)]*\)).*/\1/p' | tail -n 1)
            [ -n "$p" ] && { oom=$((oom + 1)); [ -z "$killed" ] && killed=$p; }
        done
        any=
        # the cause before the count
        if [ $bus = 1 ]; then any=1; say fail freeze_gpu_lost; offer loose-card
        elif [ $gpu -gt 0 ]; then any=1; say warn freeze_gpu "$gpu"
        fi
        [ $mce -gt 0 ] && { any=1; say warn freeze_hardware "$mce"; }
        [ $oom -gt 0 ] && { any=1; say warn freeze_memory "$killed"; }
        # (once is mostly a power cut or the button: told, not warned of)
        [ $hard = 1 ] && { any=1; say info freeze_once "$(at "$when")"; }
        [ $hard -gt 1 ] && { any=1; say warn freeze_hard "$hard" "$seen" "$(at "$when")"; }
        [ ! -d "$ROOT/usr/lib/modules/$(uname -r)" ] && { any=1; say warn freeze_restart_due; }
        [ $soft -gt 0 ] && say info freeze_gpu_soft
        if [ $seen = 0 ]; then say info freeze_no_log; elif [ -z "$any" ]; then say ok freeze_none "$seen"; fi
        ;;
    *) exit 2 ;;
esac
