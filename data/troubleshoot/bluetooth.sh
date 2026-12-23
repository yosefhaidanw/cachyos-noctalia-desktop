#!/bin/bash
# Bluetooth: the adapter and its real driver, the radio switch, the service, power; switch it
# on, restart the service, or reload the driver.
. "$(dirname "$0")/lib.sh"

hci() { for h in /sys/class/bluetooth/hci*; do [ -e "$h" ] && basename "$h"; done | head -1; }

case "${1:-check}" in
    detect)
        [ -n "$(hci)" ] || rfkill_has bluetooth || exit 3
        ;;
    check)
        h=$(hci)
        read -r soft hard < <(rfkill_state bluetooth)
        if [ -z "$h" ]; then
            say fail bt_no_adapter
            unit_active bluetooth.service || offer restart
            exit 0
        fi
        mod=$(dev_module "/sys/class/bluetooth/$h/device")
        [ -z "$mod" ] && mod=$(dev_module "/sys/class/bluetooth/$h/device/..")
        fact ts_adapter "$h"
        [ -n "$mod" ] && fact ts_driver "$mod"
        if [ "$hard" = 1 ]; then say fail bt_hard_blocked; exit 0; fi
        if [ "$soft" = 1 ]; then say warn bt_blocked; offer restart; fi
        if ! systemctl cat bluetooth.service >/dev/null 2>&1; then
            say fail bt_no_bluez
            exit 0
        fi
        if unit_active bluetooth.service; then
            say ok bt_service_ok
        else
            say warn bt_service_down
            offer restart
        fi
        if have bluetoothctl && unit_active bluetooth.service; then
            echo "\$ bluetoothctl show"
            s=$(timeout 6 bluetoothctl show 2>&1)
            echo "$s"
            if echo "$s" | grep -q "Powered: yes"; then say ok bt_powered
            elif echo "$s" | grep -q "Powered: no"; then say warn bt_off; [ "$soft" = 1 ] || offer power-on
            fi
        fi
        [ -n "$mod" ] && offer reload
        echo "\$ journalctl -k (Bluetooth, this boot)"
        journalctl -k -b --no-pager -q -n 15 --grep "Bluetooth|${mod:-btusb}" 2>/dev/null
        ;;
    power-on)
        have bluetoothctl || { say fail bt_no_bluez; exit 1; }
        run timeout 8 bluetoothctl power on || { say fail bt_off; exit 1; }
        sleep 1
        if timeout 6 bluetoothctl show 2>/dev/null | grep -q "Powered: yes"; then say done bt_now_on; else say fail bt_off; exit 1; fi
        ;;
    restart)
        need_root
        if have rfkill; then run rfkill unblock bluetooth || { say fail bt_blocked; exit 1; }; fi
        if [ "$(systemctl is-enabled bluetooth.service 2>/dev/null)" = disabled ]; then
            run systemctl enable --now bluetooth.service || { say fail bt_service_down; exit 1; }
        else
            run systemctl restart bluetooth.service || { say fail bt_service_down; exit 1; }
        fi
        sleep 2
        if unit_active bluetooth.service; then say done bt_restarted; else say fail bt_service_down; exit 1; fi
        ;;
    reload)
        need_root
        h=$(hci)
        mod=
        [ -n "$h" ] && mod=$(dev_module "/sys/class/bluetooth/$h/device")
        [ -z "$mod" ] && [ -n "$h" ] && mod=$(dev_module "/sys/class/bluetooth/$h/device/..")
        if [ -z "$mod" ]; then say fail bt_no_module; exit 1; fi
        order=$(unload_order "$mod")
        run systemctl stop bluetooth.service || { say fail bt_reload_failed; exit 1; }
        for x in $order; do
            run modprobe -r "$x" || { say fail wifi_unload_failed "$x"; for y in $(echo "$order" | tac); do modprobe "$y" 2>/dev/null; done; run systemctl start bluetooth.service || say fail bt_service_down; exit 1; }
        done
        sleep 1
        bad=0
        for x in $(echo "$order" | tac); do run modprobe "$x" || bad=1; done
        sleep 2
        if have rfkill; then run rfkill unblock bluetooth || bad=1; fi
        run systemctl start bluetooth.service || { say fail bt_service_down; exit 1; }
        sleep 2
        [ $bad = 0 ] || { say fail bt_reload_failed; exit 1; }
        if [ -n "$(hci)" ]; then say done bt_reloaded "$mod"; else say fail bt_no_adapter; exit 1; fi
        ;;
    *) exit 2 ;;
esac
