#!/bin/bash
# System maintenance cleanup: trims old package cache, old logs, thumbnail cache,
# runs an SSD trim, and offers to remove orphaned packages (asks first).
# Generic — works on any Arch-based distro (pacman + systemd).

echo "=================================================="
echo "   System Cleanup"
echo "=================================================="
echo

if command -v paccache >/dev/null 2>&1; then
    echo "[1/5] Trimming pacman package cache (keeping last 3 versions of each package)..."
    sudo paccache -rk3
else
    echo "[1/5] paccache not found (install pacman-contrib for this step). Skipping."
fi
echo

echo "[2/5] Vacuuming systemd journal older than 2 weeks..."
sudo journalctl --vacuum-time=2weeks
echo

echo "[3/5] Clearing thumbnail cache..."
THUMB_DIR="$HOME/.cache/thumbnails"
if [ -d "$THUMB_DIR" ]; then
    SIZE=$(du -sh "$THUMB_DIR" 2>/dev/null | cut -f1)
    rm -rf "${THUMB_DIR:?}"/*
    echo "Cleared ($SIZE freed)."
else
    echo "No thumbnail cache found."
fi
echo

echo "[4/5] Running SSD trim (fstrim)..."
sudo fstrim -av
echo

echo "[5/5] Checking for orphaned packages..."
ORPHANS=$(pacman -Qtdq 2>/dev/null)
if [ -z "$ORPHANS" ]; then
    echo "No orphaned packages found."
else
    echo "Orphaned packages found:"
    echo "$ORPHANS"
    echo
    read -p "Remove these orphaned packages? [y/N] " CONFIRM
    if [[ "$CONFIRM" =~ ^[Yy]$ ]]; then
        sudo pacman -Rns $ORPHANS
    else
        echo "Skipped."
    fi
fi

echo
echo "=================================================="
echo "Done."
echo "=================================================="
echo
read -p "Press Enter to close this window..."
