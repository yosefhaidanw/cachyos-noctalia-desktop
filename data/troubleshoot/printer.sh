#!/bin/bash
# Printers: the print service (CUPS), the printers it knows, stuck jobs, and network printer
# discovery (Avahi); start the service, or cancel stuck jobs.
. "$(dirname "$0")/lib.sh"

cups_unit() { systemctl cat cups.socket >/dev/null 2>&1 && echo cups.socket || echo cups.service; }

case "${1:-check}" in
    detect)
        [ -x /usr/bin/cupsd ] || [ -x /usr/sbin/cupsd ] || exit 3
        ;;
    check)
        if unit_active cups.service || unit_active cups.socket; then say ok print_running
        else say warn print_off; offer start
        fi
        if have lpstat; then
            p=$(timeout 8 lpstat -e 2>/dev/null)
            if [ -n "$p" ]; then
                fact ts_printers "$(echo "$p" | wc -l)"
                d=$(timeout 8 lpstat -d 2>/dev/null | sed -n 's/^system default destination: //p')
                [ -n "$d" ] && fact ts_default_printer "$d"
                timeout 8 lpstat -p 2>/dev/null | grep -i disabled | awk '{print $2}' | while read -r x; do say warn print_disabled "$x"; done
            else
                say info print_none
            fi
            # found, and its name leads nowhere: nothing can print on it (the page Printers repairs it)
            if [ -n "$p" ] && have avahi-browse && ! grep -Eq '^[[:space:]]*hosts[[:space:]]*:.*mdns' /etc/nsswitch.conf; then
                h=$(for t in _ipp._tcp _ipps._tcp; do timeout 6 avahi-browse -rpt "$t" 2>/dev/null; done | sed -n 's/^=;//p' | cut -d';' -f6 | sort -u | head -5)
                for x in $h; do
                    [ -n "$(timeout 4 getent ahosts "$x")" ] || { say warn print_names; break; }
                done
            fi
            j=$(timeout 8 lpstat -o 2>/dev/null)
            if [ -n "$j" ]; then
                say warn print_jobs "$(echo "$j" | wc -l)"
                echo "$j" | while read -r id _; do item cancel-jobs "$id"; done
                offer cancel-jobs
            fi
            echo "\$ lpstat -t"; timeout 8 lpstat -t 2>&1 | head -40
        fi
        if systemctl cat avahi-daemon.service >/dev/null 2>&1; then
            unit_active avahi-daemon.service || { say info print_avahi_off; offer start; }
        fi
        ;;
    start)
        need_root
        run systemctl enable --now "$(cups_unit)" || { say fail print_start_failed; exit 1; }
        sleep 1
        unit_active cups.service || unit_active cups.socket || { say fail print_start_failed; exit 1; }
        # printers on the network need Avahi; one on a cable does not
        if systemctl cat avahi-daemon.service >/dev/null 2>&1; then
            run systemctl enable --now avahi-daemon.service || say warn print_avahi_off
        fi
        say done print_started
        ;;
    cancel-jobs)
        need_root
        run cancel -a || { say fail print_cancel_failed; exit 1; }
        say done print_cancelled
        ;;
    *) exit 2 ;;
esac
