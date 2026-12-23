#!/bin/bash
# Shader caches (stutter or crashes after a driver or game update): Steam's per-game caches in
# every library (native and Flatpak) and the Mesa / NVIDIA caches. They are rebuilt by
# themselves; the first start of each game is slower afterwards.
. "$(dirname "$0")/lib.sh"

targets() {
    local h lib d
    h=$(uhome)
    while read -r lib; do
        [ -n "$lib" ] && [ -d "$lib/steamapps/shadercache" ] && echo "$lib/steamapps/shadercache"
    done < <(steam_libraries)
    for d in "$h/.cache/mesa_shader_cache" "$h/.cache/mesa_shader_cache_db" "$h/.cache/radv_builtin_shaders" "$h/.cache/nvidia/GLCache" "$h/.cache/nvidia/ComputeCache" "$h/.nv/GLCache" "$h/.nv/ComputeCache" \
        "$h/.var/app/com.valvesoftware.Steam/cache/mesa_shader_cache" "$h/.var/app/com.valvesoftware.Steam/cache/mesa_shader_cache_db" "$h/.var/app/com.valvesoftware.Steam/cache/nvidia/GLCache"; do
        [ -d "$d" ] && echo "$d"
    done
}

case "${1:-check}" in
    detect)
        [ -n "$(targets)" ] || exit 3
        ;;
    check)
        total=0
        while read -r t; do
            [ -n "$t" ] || continue
            s=$(dsize "$t")
            total=$((total + ${s:-0}))
            item clear "$t" "$(human "${s:-0}")"
        done < <(targets)
        if [ $total -gt 0 ]; then
            say info shader_size "$(human $total)"
            offer clear
        else
            say ok shader_empty
        fi
        ;;
    clear)
        if running steam || pgrep -f 'steam.sh' >/dev/null 2>&1; then say fail steam_close_first; exit 1; fi
        freed=0
        bad=0
        while read -r t; do
            [ -n "$t" ] && [ -d "$t" ] || continue
            # the folder stays; what is in it goes (hidden files too)
            echo "clearing $t"
            s=$(empty_dir "$t") || bad=1
            freed=$((freed + ${s:-0}))
        done < <(targets)
        [ $bad = 0 ] || { say fail disk_not_all "$(human $freed)"; exit 1; }
        say done shader_cleared "$(human $freed)"
        ;;
    *) exit 2 ;;
esac
