#!/bin/bash
# The first answer to "a game stutters" (shader-cache.sh is the last). Power mode,
# screens below their best rate, a graphics driver newer than the one that runs, full memory. Only looks.
. "$(dirname "$0")/lib.sh"
case "${1:-check}" in
    detect)
        [ -n "$(gpus)" ] || [ -n "$ROOT" ] || exit 3
        ;;
    check)
        any=
        if have powerprofilesctl; then
            p=$(timeout 3 powerprofilesctl get 2>/dev/null)
            why=$(timeout 3 powerprofilesctl list 2>/dev/null | sed -n 's/^ *Degraded: *yes *(\(.*\)).*/\1/p' | head -n 1)
            case $p in
                power-saver) any=1; say warn stutter_saver; offer full-power ;;
                balanced) say info stutter_balanced; offer full-power ;;
            esac
            [ -n "$why" ] && { any=1; say warn stutter_held "$why"; }
        fi
        # "<screen> <now> <best at this size>" when the best is at least a fifth more
        if have kscreen-doctor; then
            while read -r s now best; do
                [ -n "$s" ] && { any=1; say warn stutter_rate "$s" "$now" "$best"; }
            done < <(timeout 10 kscreen-doctor -o 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g' | awk '
                /^Output: / { s = $3; on = 0 }
                /^\tenabled$/ { on = 1 }
                on && /^\tModes:/ {
                    split("", hz); cur = ""
                    for (i = 2; i <= NF; i++) { split($i, p, ":"); m = p[2]; c = (m ~ /\*/); gsub(/[*!]/, "", m); split(m, x, "@"); if (x[2] + 0 > hz[x[1]] + 0) hz[x[1]] = x[2]; if (c) { cur = x[1]; now = x[2] } }
                    if (cur != "" && hz[cur] > now * 1.2) printf "%s %.0f %.0f\n", s, now, hz[cur]
                }')
        fi
        if [ ! -d "$ROOT/usr/lib/modules/$(uname -r)" ]; then any=1; say warn stutter_restart; fi
        kv=$(cat "$ROOT/sys/module/nvidia/version" 2>/dev/null)
        uv=$(pacman -Q nvidia-utils 2>/dev/null | cut -d' ' -f2)
        [ -n "$kv" ] && [ -n "$uv" ] && [ "${uv%%-*}" != "$kv" ] && { any=1; say warn stutter_restart; }
        read -r total avail < <(awk '/^MemTotal/ {t=$2} /^MemAvailable/ {a=$2} END {print t, a}' "$ROOT/proc/meminfo")
        [ $((avail * 100 / total)) -lt 8 ] && { any=1; say warn slow_memory "$(human $((avail * 1024)))"; }
        [ -n "$any" ] || say ok stutter_none
        ;;
    *) exit 2 ;;
esac
