#!/bin/bash
# Why the PC is slow NOW: what it waits for (the kernel's own pressure numbers), free
# memory, the power mode. Only looks; which program it is, Parts of the PC shows.
. "$(dirname "$0")/lib.sh"
# percent of the last minute in which something had to wait for $1 ("some", avg60)
waits() { sed -n 's/^some .*avg60=\([0-9]*\)\..*/\1/p' "$ROOT/proc/pressure/$1" 2>/dev/null; }
case "${1:-check}" in
    detect)
        [ -r "$ROOT/proc/meminfo" ] || exit 3
        ;;
    check)
        any=
        read -r total avail < <(awk '/^MemTotal/ {t=$2} /^MemAvailable/ {a=$2} END {print t, a}' "$ROOT/proc/meminfo")
        m=$(waits memory); i=$(waits io); c=$(waits cpu)
        echo "waiting in the last minute: memory ${m:-?} %, disk ${i:-?} %, processor ${c:-?} %"
        if [ $((avail * 100 / total)) -lt 8 ] || [ "${m:-0}" -ge 10 ]; then any=1; say warn slow_memory "$(human $((avail * 1024)))"
        elif [ "${i:-0}" -ge 30 ]; then any=1; say warn slow_disk "$i%"
        elif [ "${c:-0}" -ge 40 ]; then any=1; say warn slow_cpu "$c%"
        fi
        if have powerprofilesctl; then
            p=$(timeout 3 powerprofilesctl get 2>/dev/null)
            [ "$p" = power-saver ] && { any=1; say info slow_saver; }
        fi
        [ -n "$any" ] || say ok slow_none
        ;;
    *) exit 2 ;;
esac
