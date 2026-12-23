#!/bin/bash
# Steam: native or Flatpak, the 32-bit pieces it needs (multilib, the 32-bit Vulkan driver of
# this GPU), controller rules, free space; clear Steam's download/web cache when it hangs.
. "$(dirname "$0")/lib.sh"

steam_dir() {
    local h d
    h=$(uhome)
    for d in "$h/.local/share/Steam" "$h/.var/app/com.valvesoftware.Steam/.local/share/Steam" "$h/.var/app/com.valvesoftware.Steam/data/Steam"; do
        [ -d "$d" ] && { echo "$d"; return; }
    done
}

lib32_missing() {
    repo_on multilib || return 0
    local v
    for v in $(gpu_vendors); do
        case $v in
            amd) pkg lib32-vulkan-radeon || echo lib32-vulkan-radeon ;;
            intel) pkg lib32-vulkan-intel || echo lib32-vulkan-intel ;;
            nvidia)
                if [ -e /sys/module/nvidia ] || pacman -Qq 2>/dev/null | grep -q '^nvidia-utils'; then
                    pacman -Qq 2>/dev/null | grep -q '^lib32-nvidia-utils' || echo lib32-nvidia-utils
                else
                    pkg lib32-vulkan-nouveau || echo lib32-vulkan-nouveau
                fi
                ;;
        esac
    done
    pkg lib32-mesa || echo lib32-mesa
}

case "${1:-check}" in
    detect)
        [ -n "$(steam_kinds)" ] || [ -n "$(steam_dir)" ] || exit 3
        ;;
    check)
        kinds=$(steam_kinds | tr '\n' ' ' | sed 's/ $//')
        [ -n "$kinds" ] && fact ts_steam "$kinds"
        case " $kinds " in
            *" native "*)
                if repo_on multilib; then say ok steam_multilib_ok; else say fail steam_no_multilib; fi
                m=$(lib32_missing | sort -u)
                if [ -n "$m" ]; then
                    say fail steam_lib32_missing "$(echo "$m" | tr '\n' ' ' | sed 's/ $//')"
                    for p in $m; do item install-32bit "$p"; done
                    offer install-32bit
                else
                    say ok steam_lib32_ok
                fi
                ;;
        esac
        case " $kinds " in *" flatpak "*) say info steam_flatpak ;; esac
        if ls /usr/lib/udev/rules.d/ /etc/udev/rules.d/ 2>/dev/null | grep -q 'steam-input'; then
            say ok steam_udev_ok
        else
            say warn steam_udev_missing
            if pacman -Si steam-devices >/dev/null 2>&1; then item install-32bit steam-devices; offer install-32bit; fi
        fi
        d=$(steam_dir)
        if [ -n "$d" ]; then
            avail=$(df -B1 --output=avail "$d" 2>/dev/null | tail -1 | tr -d ' ')
            [ -n "$avail" ] && [ "$avail" -lt 10737418240 ] && say warn steam_low_space "$(human "$avail")"
            for c in appcache/httpcache depotcache; do
                [ -d "$d/$c" ] && item clear-cache "$d/$c" "$(human "$(dsize "$d/$c")")"
            done
            [ -d "$d/appcache/httpcache" ] || [ -d "$d/depotcache" ] && offer clear-cache
            [ -f "$d/logs/stderr.txt" ] && { echo "\$ tail $d/logs/stderr.txt"; tail -n 15 "$d/logs/stderr.txt" 2>&1; }
        else
            say info steam_never_started
        fi
        if running steam || running steamwebhelper; then say info steam_running; fi
        ;;
    clear-cache)
        if running steam || pgrep -f 'steam.sh' >/dev/null 2>&1; then say fail steam_close_first; exit 1; fi
        d=$(steam_dir)
        [ -n "$d" ] || exit 3
        for c in appcache/httpcache depotcache; do
            [ -d "$d/$c" ] || continue
            run rm -rf "${d:?}/$c" || { say fail steam_cache_failed; exit 1; }
        done
        say done steam_cache_cleared
        ;;
    *) exit 2 ;;
esac
