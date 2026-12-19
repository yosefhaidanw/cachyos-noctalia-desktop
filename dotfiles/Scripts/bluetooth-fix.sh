#!/bin/bash
# Bluetooth troubleshoot: reload the btusb driver, restart bluetooth.service.
# Does NOT pair with any device — only resets the hardware/service.

echo "=================================================="
echo "   Bluetooth Fix — driver reset"
echo "=================================================="
echo

echo "[1/5] Stopping bluetooth service..."
sudo systemctl stop bluetooth
sleep 1

echo "[2/5] Unloading btusb driver..."
sudo modprobe -r btusb
sleep 1

echo "[3/5] Reloading btusb driver..."
sudo modprobe btusb
sleep 2

echo "[4/5] Restarting bluetooth service..."
sudo systemctl start bluetooth
sleep 2

echo "[5/5] Making sure Bluetooth radio is unblocked..."
sudo rfkill unblock bluetooth
sleep 1

echo "Current status:"
echo
rfkill list bluetooth
systemctl is-active bluetooth
echo
echo "=================================================="
echo "Done. Open Bluetooth settings and try pairing/connecting again."
echo "=================================================="
echo
read -p "Press Enter to close this window..."
