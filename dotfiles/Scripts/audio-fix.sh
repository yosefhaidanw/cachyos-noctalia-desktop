#!/bin/bash
# Audio troubleshoot: restart the active sound server (PipeWire or PulseAudio).
# Auto-detects which one is running — works on any modern Linux distro.

echo "=================================================="
echo "   Audio Fix — sound server reset"
echo "=================================================="
echo

if systemctl --user list-units --type=service 2>/dev/null | grep -q "pipewire.service"; then
    echo "Detected: PipeWire"
    echo
    echo "[1/3] Restarting pipewire..."
    systemctl --user restart pipewire.socket pipewire.service 2>/dev/null
    sleep 1

    echo "[2/3] Restarting pipewire-pulse (PulseAudio compatibility)..."
    systemctl --user restart pipewire-pulse.socket pipewire-pulse.service 2>/dev/null
    sleep 1

    echo "[3/3] Restarting wireplumber (session manager)..."
    systemctl --user restart wireplumber.service 2>/dev/null
    sleep 1

    echo
    echo "Status:"
    systemctl --user is-active pipewire.service pipewire-pulse.service wireplumber.service

elif systemctl --user list-units --type=service 2>/dev/null | grep -q "pulseaudio.service"; then
    echo "Detected: PulseAudio"
    echo
    echo "[1/1] Restarting pulseaudio..."
    systemctl --user restart pulseaudio.service 2>/dev/null
    sleep 1
    echo
    echo "Status:"
    systemctl --user is-active pulseaudio.service

else
    echo "No PipeWire or PulseAudio user service found — falling back to killing/respawning pulseaudio binary..."
    pulseaudio -k 2>/dev/null
    sleep 1
    pulseaudio --start 2>/dev/null
    echo "Done (best-effort fallback)."
fi

echo
echo "=================================================="
echo "Done. Check Settings > Audio to confirm your devices show up again."
echo "=================================================="
echo
read -p "Press Enter to close this window..."
