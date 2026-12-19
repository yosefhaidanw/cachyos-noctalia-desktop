#!/bin/bash
# Full network reset: NetworkManager restart, rfkill unblock all, DNS cache flush, toggle networking.
# Generic — works on any NetworkManager-based Linux distro. Does NOT touch WiFi driver modules
# (use WiFi Fix for that) — this one targets DNS/IP/connection-state issues, wired or wireless.

echo "=================================================="
echo "   Network Full Reset"
echo "=================================================="
echo

echo "[1/5] Unblocking all radios (WiFi/Bluetooth/etc.)..."
sudo rfkill unblock all
sleep 1

echo "[2/5] Restarting NetworkManager..."
sudo systemctl restart NetworkManager
sleep 2

if command -v resolvectl >/dev/null 2>&1; then
    echo "[3/5] Flushing DNS cache (systemd-resolved)..."
    sudo resolvectl flush-caches
else
    echo "[3/5] systemd-resolved not found, skipping DNS cache flush."
fi
sleep 1

echo "[4/5] Toggling networking off/on to force fresh DHCP/IP..."
nmcli networking off
sleep 2
nmcli networking on
sleep 2

echo "[5/5] Current status:"
echo
nmcli device status
echo
nmcli general status
echo
echo "=================================================="
echo "Done. If a connection isn't active, connect manually now."
echo "=================================================="
echo
read -p "Press Enter to close this window..."
