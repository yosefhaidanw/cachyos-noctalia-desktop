#!/bin/bash
# Wi-Fi: the card, its driver (and the modules that hold it), the radio switch, the connection;
# unblock the radio, or reload the driver and restart the network manager.
. "$(dirname "$0")/lib.sh"

ifaces() {
    local n
    for n in /sys/class/net/*; do
        [ -d "$n/wireless" ] || [ -e "$n/phy80211" ] || continue
        basename "$n"
    done
}

case "${1:-check}" in
    detect)
        [ -n "$(ifaces)" ] || rfkill_has wlan || exit 3
        ;;
    check)
        i=$(ifaces | head -1)
        read -r soft hard < <(rfkill_state wlan)
        if [ -z "$i" ]; then
            say fail wifi_no_card
            # a card that is only switched off by software shows up again once unblocked
            [ "$soft" = 1 ] && [ "$hard" != 1 ] && offer unblock
            exit 0
        fi
        mod=$(dev_module "/sys/class/net/$i/device")
        fact ts_interface "$i"
        if [ -n "$mod" ]; then
            fact ts_driver "$mod"
            chain=$(unload_order "$mod" | tr '\n' ' ')
            [ "$chain" != "$mod " ] && echo "modules holding $mod: $chain"
        fi
        if [ "$hard" = 1 ]; then say fail wifi_hard_blocked; exit 0; fi
        if [ "$soft" = 1 ]; then say warn wifi_blocked; offer unblock; fi
        m=$(net_manager)
        [ "$m" != none ] && fact ts_manager "$m"
        if [ "$m" = NetworkManager ] && have nmcli; then
            echo "\$ nmcli radio wifi"; nmcli radio wifi 2>&1
            [ "$(nmcli radio wifi 2>/dev/null)" = disabled ] && { say warn wifi_radio_off; offer unblock; }
            echo "\$ nmcli device status"; nmcli device status 2>&1
        elif [ "$m" = iwd ] || unit_active iwd.service; then
            have iwctl && { echo "\$ iwctl station $i show"; timeout 5 iwctl station "$i" show 2>&1; }
        fi
        state=$(cat "/sys/class/net/$i/operstate" 2>/dev/null)
        if [ "$state" = up ]; then
            ssid=
            have iw && ssid=$(iw dev "$i" link 2>/dev/null | sed -n 's/^\tSSID: //p')
            if [ -n "$ssid" ]; then say ok wifi_connected_to "$ssid"; else say ok wifi_connected; fi
        else
            say warn wifi_not_connected
        fi
        if [ -n "$mod" ]; then
            offer reload
        else
            say info wifi_builtin
        fi
        echo "\$ journalctl -k (Wi-Fi driver, this boot)"
        journalctl -k -b --no-pager -q -n 15 --grep "${mod:-wlan}|$i: |firmware" 2>/dev/null | grep -v "UFW "
        ;;
    unblock)
        need_root
        if have rfkill; then run rfkill unblock wlan || { say fail wifi_blocked; exit 1; }; fi
        if have nmcli && unit_active NetworkManager.service; then run nmcli radio wifi on || { say fail wifi_radio_off; exit 1; }; fi
        read -r soft hard < <(rfkill_state wlan)
        if [ "$soft" = 1 ]; then say fail wifi_blocked; exit 1; fi
        [ "$hard" = 1 ] && { say fail wifi_hard_blocked; exit 1; }
        say done wifi_unblocked
        ;;
    reload)
        need_root
        i=$(ifaces | head -1)
        mod=
        [ -n "$i" ] && mod=$(dev_module "/sys/class/net/$i/device")
        if [ -z "$mod" ]; then say fail wifi_no_module; exit 1; fi
        order=$(unload_order "$mod")
        echo "unload order: $(echo "$order" | tr '\n' ' ')"
        m=$(net_manager)
        for x in $order; do
            # put back what was already unloaded (driver first) before giving up
            run modprobe -r "$x" || { say fail wifi_unload_failed "$x"; for y in $(echo "$order" | tac); do modprobe "$y" 2>/dev/null; done; exit 1; }
        done
        sleep 1
        # load in reverse: the driver first, then what used it. Whatever fails, go on to the end:
        # the network must come back as far as it can
        bad=0
        for x in $(echo "$order" | tac); do
            run modprobe "$x" || bad=1
        done
        sleep 3
        if have rfkill; then run rfkill unblock wlan || bad=1; fi
        if [ "$m" != NetworkManager ] && unit_active iwd.service; then run systemctl restart iwd.service || bad=1; fi
        case $m in
            NetworkManager)
                run systemctl restart NetworkManager.service || bad=1
                sleep 3
                if have nmcli; then run nmcli radio wifi on || bad=1; fi
                ;;
            systemd-networkd) run systemctl restart systemd-networkd.service || bad=1 ;;
            dhcpcd) for u in $(dhcpcd_units); do run systemctl restart "$u" || bad=1; done ;;
        esac
        sleep 2
        [ $bad = 0 ] || { say fail wifi_reload_failed; exit 1; }
        if [ -n "$(ifaces)" ]; then say done wifi_reloaded "$mod"; else say fail wifi_no_card; exit 1; fi
        ;;
    *) exit 2 ;;
esac
