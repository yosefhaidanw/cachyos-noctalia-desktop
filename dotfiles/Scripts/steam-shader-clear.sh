#!/bin/bash
# Steam shader cache clear: clears per-game "shadercache" folders in every detected Steam
# library, plus the Mesa shader cache. Fixes stutter/crashes after a GPU driver update.
# Safe: caches regenerate automatically on next launch (slower first load only).
# Generic — auto-detects Steam library folders instead of hardcoding paths.

echo "=================================================="
echo "   Steam Shader Cache Clear"
echo "=================================================="
echo

DEFAULT_STEAM="$HOME/.local/share/Steam"
VDF="$DEFAULT_STEAM/steamapps/libraryfolders.vdf"

LIBRARIES=()
if [ -f "$VDF" ]; then
    while IFS= read -r line; do
        LIBRARIES+=("$line")
    done < <(grep -oP '"path"\s*"\K[^"]+' "$VDF")
fi

if [ ${#LIBRARIES[@]} -eq 0 ]; then
    if [ -d "$DEFAULT_STEAM" ]; then
        LIBRARIES=("$DEFAULT_STEAM")
    else
        echo "No Steam installation found."
        read -p "Press Enter to close..."
        exit 1
    fi
fi

echo "Detected Steam librar$([ ${#LIBRARIES[@]} -eq 1 ] && echo y || echo ies):"
TOTAL=0
TARGETS=()
for LIB in "${LIBRARIES[@]}"; do
    SC="$LIB/steamapps/shadercache"
    if [ -d "$SC" ]; then
        SIZE=$(du -sh "$SC" 2>/dev/null | cut -f1)
        echo "  - $SC ($SIZE)"
        TARGETS+=("$SC")
    fi
done

MESA_CACHE="$HOME/.cache/mesa_shader_cache"
if [ -d "$MESA_CACHE" ]; then
    SIZE=$(du -sh "$MESA_CACHE" 2>/dev/null | cut -f1)
    echo "  - $MESA_CACHE ($SIZE)"
    TARGETS+=("$MESA_CACHE")
fi

if [ ${#TARGETS[@]} -eq 0 ]; then
    echo "Nothing to clear."
    read -p "Press Enter to close..."
    exit 0
fi

echo
read -p "Delete all of the above? This is safe — caches rebuild automatically. [y/N] " CONFIRM
if [[ ! "$CONFIRM" =~ ^[Yy]$ ]]; then
    echo "Cancelled."
    read -p "Press Enter to close..."
    exit 0
fi

for T in "${TARGETS[@]}"; do
    echo "Clearing $T ..."
    rm -rf "${T:?}"/*
done

echo
echo "=================================================="
echo "Done. The next launch of each game will be slower (shader recompilation) — this is normal."
echo "=================================================="
echo
read -p "Press Enter to close this window..."
