#!/bin/bash
# Game controllers: what is connected, the udev rules that let Steam and games use them, the
# drivers Xbox pads need; reload the rules (no reboot).
. "$(dirname "$0")/lib.sh"

usb_has() {
    local d
    for d in /sys/bus/usb/devices/*; do
        [ "$(cat "$d/idVendor" 2>/dev/null):$(cat "$d/idProduct" 2>/dev/null)" = "$1" ] && return 0
    done
    return 1
}

case "${1:-check}" in
    detect)
        [ -d /proc/bus/input ] || exit 3
        ;;
    check)
        pads=$(awk '/^N: Name=/{n=$0; sub(/^N: Name="/,"",n); sub(/"$/,"",n)} /^H: Handlers=.*js[0-9]/{print n}' /proc/bus/input/devices 2>/dev/null | grep -viE 'keyd|virtual|ydotool|uinput|tablet|touchpad|pen' | sort -u)
        if [ -n "$pads" ]; then
            while read -r p; do say ok pad_found "$p"; done <<< "$pads"
        else
            say info pad_none
        fi
        rules=$(ls /usr/lib/udev/rules.d/ /etc/udev/rules.d/ 2>/dev/null)
        # the rules matter once there is a pad or Steam; otherwise saying so is only noise
        if echo "$rules" | grep -q 'steam-input'; then say ok pad_rules_ok
        elif [ -n "$pads" ] || [ -n "$(steam_kinds)" ]; then say warn pad_rules_missing
        fi
        echo "\$ ls udev rules"; echo "$rules" | grep -iE 'steam|game|controller|sony|nintendo|8bitdo|xbox|hid' 
        # Xbox wireless adapter: the xone driver
        if usb_has 045e:02e6 || usb_has 045e:02fe || usb_has 045e:02f9 || usb_has 045e:091e; then
            if [ -e /sys/module/xone_dongle ] || [ -e /sys/module/xone-dongle ] || pacman -Qq 2>/dev/null | grep -q '^xone'; then say ok pad_xone_ok; else say warn pad_xone_missing; fi
        fi
        if [ -e /dev/uinput ]; then
            [ -w /dev/uinput ] || say info pad_uinput_ro
        else
            say warn pad_no_uinput
            offer reload
        fi
        [ -e /dev/uinput ] && offer reload
        ;;
    reload)
        need_root
        [ -e /dev/uinput ] || run modprobe uinput || { say fail pad_no_uinput; exit 1; }
        run udevadm control --reload-rules || { say fail pad_reload_failed; exit 1; }
        run udevadm trigger --action=change --subsystem-match=input --subsystem-match=hidraw --subsystem-match=misc --subsystem-match=usb || { say fail pad_reload_failed; exit 1; }
        run udevadm settle -t 10 || echo "some devices are still busy"
        say done pad_reloaded
        ;;
    *) exit 2 ;;
esac
