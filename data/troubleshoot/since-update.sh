#!/bin/bash
# The last full update: when, how many packages, which of the parts that matter changed
# (kernel, graphics, firmware, desktop, sound), whether a restart is due, and whether the PC runs
# from a snapshot right now. Only looks.
. "$(dirname "$0")/lib.sh"
LOG=$ROOT/var/log/pacman.log
case "${1:-check}" in
    detect)
        [ -r "$LOG" ] || exit 3
        ;;
    check)
        root=$(findmnt -no FSROOT / 2>/dev/null)
        case $root in *snapshot*) say warn since_snapshot ;; esac
        # from the last "starting full system upgrade" that upgraded something to its end
        t=$(awk '
            /\[PACMAN\] starting full system upgrade/ { on = 1; n = 0; k = ""; at = $1; next }
            /\[PACMAN\] Running/ { on = 0 }
            on && /\[ALPM\] upgraded / { n++; v = $0; sub(/.*\[ALPM\] upgraded /, "", v); k = k v "\n" }
            on && /\[ALPM\] transaction completed/ && n { an = n; ak = k; aat = at; on = 0 }
            END { if (an) { sub(/^\[/, "", aat); sub(/\]$/, "", aat); print aat, an; printf "%s", ak } }' "$LOG")
        if [ -z "$t" ]; then say info since_none; exit 0; fi
        read -r at n <<< "$(head -n 1 <<< "$t")"
        say info since_update "$(date -d "$at" '+%Y-%m-%d %H:%M')" "$n"
        echo "\$ upgraded on $at"; tail -n +2 <<< "$t"
        part() { tail -n +2 <<< "$t" | grep -qE "^($1) \("; }
        part 'linux(-cachyos[a-z-]*|-lts|-zen|-hardened)?' && say info since_part_kernel
        part 'mesa|vulkan-(radeon|intel|nouveau)|nvidia-utils[a-z-]*|nvidia[a-z-]*' && say info since_part_graphics
        part 'linux-firmware[a-z-]*|amd-ucode|intel-ucode|sof-firmware' && say info since_part_firmware
        part 'kwin|plasma-workspace|plasma-desktop|noctalia[a-z-]*|qt6-base' && say info since_part_desktop
        part 'pipewire[a-z-]*|wireplumber|bluez' && say info since_part_sound
        if [ ! -d "$ROOT/usr/lib/modules/$(uname -r)" ]; then say warn since_restart; fi
        ;;
    *) exit 2 ;;
esac
