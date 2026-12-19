#!/bin/bash
# WiFi troubleshoot: auto-detect the WiFi driver, reload it, restart NetworkManager.
# Portable across machines — detects the driver instead of hardcoding it.
# Does NOT connect to any network — only resets the hardware/service so you can reconnect manually.

echo "=================================================="
echo "   WiFi Fix — driver reset"
echo "=================================================="
echo

IFACE=$(nmcli -t -f DEVICE,TYPE device status | awk -F: '$2=="wifi"{print $1; exit}')

if [ -z "$IFACE" ]; then
    echo "Could not find a WiFi interface. Is the WiFi card present?"
    read -p "Press Enter to close..."
    exit 1
fi

DRIVER=$(grep -oP '(?<=^DRIVER=).*' "/sys/class/net/$IFACE/device/uevent" 2>/dev/null)

if [ -z "$DRIVER" ]; then
    echo "Could not detect the driver for interface $IFACE."
    read -p "Press Enter to close..."
    exit 1
fi

echo "Interface: $IFACE"
echo "Driver:    $DRIVER"
echo

echo "[1/5] Unloading $DRIVER..."
sudo modprobe -r "$DRIVER"
sleep 1

echo "[2/5] Reloading $DRIVER..."
sudo modprobe "$DRIVER"
sleep 2

echo "[3/5] Restarting NetworkManager..."
sudo systemctl restart NetworkManager
sleep 2

echo "[4/5] Making sure WiFi radio is unblocked..."
sudo rfkill unblock wifi
nmcli radio wifi on
sleep 2

echo "[5/5] Current status:"
echo
nmcli device status
echo
echo "=================================================="
echo "Done. Now connect manually from the network icon or:"
echo '  nmcli device wifi connect "SSID_NAME" password "PASSWORD"'
echo "=================================================="
echo
read -p "Press Enter to close this window..."
