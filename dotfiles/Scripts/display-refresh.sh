#!/bin/bash
# Display/Monitor troubleshoot: forces KDE Plasma to re-negotiate with connected monitors
# (fixes stuck refresh rate / resolution / HDR after sleep or cable reconnect).
# Generic — auto-detects whichever outputs are connected, no hardcoded monitor/resolution/Hz.
# Requires: KDE Plasma (kscreen-doctor) + jq.

echo "=================================================="
echo "   Display Refresh — monitor re-negotiation"
echo "=================================================="
echo

if ! command -v kscreen-doctor >/dev/null 2>&1; then
    echo "kscreen-doctor not found. This script only works on KDE Plasma."
    read -p "Press Enter to close..."
    exit 1
fi

if ! command -v jq >/dev/null 2>&1; then
    echo "jq is required but not installed. Install it with: sudo pacman -S jq"
    read -p "Press Enter to close..."
    exit 1
fi

IDS=$(kscreen-doctor -j | jq -r '.outputs[] | select(.connected==true and .enabled==true) | .id')

if [ -z "$IDS" ]; then
    echo "No connected/enabled outputs detected."
    read -p "Press Enter to close..."
    exit 1
fi

echo "Detected connected output(s): $IDS"
echo

for ID in $IDS; do
    echo "[Output $ID] Disabling..."
    kscreen-doctor output."$ID".disable
    sleep 2
    echo "[Output $ID] Re-enabling..."
    kscreen-doctor output."$ID".enable
    sleep 2
done

echo
echo "Current output state:"
echo
kscreen-doctor -j | jq -r '.outputs[] | select(.connected==true) | "\(.name // "output \(.id)"): enabled=\(.enabled) hdr=\(.hdr) currentModeId=\(.currentModeId)"'
echo
echo "=================================================="
echo "Done. Check Settings > Display and Monitor to confirm resolution/refresh rate/HDR are correct."
echo "=================================================="
echo
read -p "Press Enter to close this window..."
