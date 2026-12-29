#!/bin/bash
# Network (wired or Wi-Fi): which manager runs, the route, the internet and name lookups;
# restart the manager and flush the DNS cache.
. "$(dirname "$0")/lib.sh"

restart_manager() {
    local m
    m=$(net_manager)
    case $m in
        NetworkManager) run systemctl restart NetworkManager.service || return 1 ;;
        systemd-networkd)
            run systemctl restart systemd-networkd.service || return 1
            if unit_active iwd.service; then run systemctl restart iwd.service || return 1; fi
            ;;
        iwd) run systemctl restart iwd.service || return 1 ;;
        connman) run systemctl restart connman.service || return 1 ;;
        dhcpcd)
            if unit_active iwd.service; then run systemctl restart iwd.service || return 1; fi
            for u in $(dhcpcd_units); do run systemctl restart "$u" || return 1; done
            ;;
        *)
            # nothing running: start the one that is installed
            for u in NetworkManager.service systemd-networkd.service iwd.service; do
                if systemctl cat "$u" >/dev/null 2>&1 && [ "$(systemctl is-enabled "$u" 2>/dev/null)" != masked ]; then
                    run systemctl enable --now "$u" || return 1
                    return 0
                fi
            done
            ;;
    esac
}

flush_dns() {
    if unit_active systemd-resolved.service && have resolvectl; then
        run resolvectl flush-caches || return 1
        return 0
    fi
    if unit_active nscd.service; then
        run nscd -i hosts || return 1
        return 0
    fi
    return 3
}

case "${1:-check}" in
    detect)
        have ip || exit 3
        ;;
    check)
        m=$(net_manager)
        if [ "$m" = none ]; then
            say fail net_no_manager
            offer restart
        else
            fact ts_manager "$m"
        fi
        if unit_active systemd-resolved.service; then fact ts_dns systemd-resolved; offer flush-dns; fi
        echo "\$ ip -brief address"; ip -brief address 2>&1
        echo "\$ ip route"; ip route 2>&1
        [ "$m" = NetworkManager ] && have nmcli && { echo "\$ nmcli device status"; nmcli device status 2>&1; }
        read -r soft hard < <(rfkill_state wlan)
        [ "$hard" = 1 ] && say warn net_wifi_hard_blocked
        [ "$soft" = 1 ] && say warn net_wifi_blocked
        gw=$(ip -4 route show default 2>/dev/null | awk '{print $3; exit}')
        [ -z "$gw" ] && gw6=$(ip -6 route show default 2>/dev/null | awk '{print $3; exit}') || gw6=
        if [ -z "$gw" ] && [ -z "$gw6" ]; then
            say fail net_no_route
            offer restart
            exit 0
        fi
        fact ts_gateway "${gw:-$gw6}"
        if [ -n "$gw" ] && have ping; then
            if ping -c 1 -W 2 "$gw" >/dev/null 2>&1; then say ok net_gateway_ok; else say info net_gateway_quiet; fi
        fi
        net=0
        if have ping; then
            for ip in 1.1.1.1 9.9.9.9 8.8.8.8; do
                if ping -c 1 -W 3 "$ip" >/dev/null 2>&1; then net=1; break; fi
            done
        fi
        if [ $net = 0 ] && have curl; then
            curl -s -o /dev/null -m 6 http://1.1.1.1 && net=1
        fi
        # (a hotel, a café: the network is there and lets nobody out before the sign-in page)
        if [ "$m" = NetworkManager ] && have nmcli && [ "$(timeout 8 nmcli networking connectivity check 2>/dev/null)" = portal ]; then
            say fail net_portal
            exit 0
        fi
        if [ $net = 1 ]; then say ok net_internet_ok; else say fail net_no_internet; offer restart; fi
        if timeout 8 getent hosts archlinux.org >/dev/null 2>&1; then
            say ok net_dns_ok
        elif [ $net = 1 ]; then
            say fail net_dns_fail
            offer restart
        fi
        ;;
    restart)
        need_root
        if have rfkill; then run rfkill unblock wlan || echo "the Wi-Fi switch could not be set"; fi
        restart_manager || { say fail net_restart_failed; exit 1; }
        flush_dns || echo "no name cache to clear"
        sleep 4
        if [ "$(net_manager)" = none ]; then say fail net_no_manager; exit 1; fi
        say done net_restarted "$(net_manager)"
        ;;
    flush-dns)
        need_root
        flush_dns
        r=$?
        case $r in
            0) say done net_dns_flushed ;;
            3) exit 3 ;;
            *) say fail net_dns_flush_failed; exit 1 ;;
        esac
        ;;
    *) exit 2 ;;
esac
