#!/bin/bash
# Date and time: whether the clock is synchronised over the network (a wrong clock breaks
# updates and HTTPS), the time zone, and the dual-boot clock setting; switch syncing on.
. "$(dirname "$0")/lib.sh"

case "${1:-check}" in
    detect)
        have timedatectl || exit 3
        ;;
    check)
        echo "\$ timedatectl"; timedatectl 2>&1
        ntp=$(timedatectl show -p NTP --value 2>/dev/null)
        sync=$(timedatectl show -p NTPSynchronized --value 2>/dev/null)
        tz=$(timedatectl show -p Timezone --value 2>/dev/null)
        local_rtc=$(timedatectl show -p LocalRTC --value 2>/dev/null)
        [ -n "$tz" ] && fact ts_timezone "$tz"
        if [ "$sync" = yes ]; then say ok time_synced
        elif [ "$ntp" = yes ]; then say warn time_not_synced; offer sync
        else say warn time_ntp_off; offer sync
        fi
        [ "$local_rtc" = yes ] && say info time_local_rtc
        ;;
    sync)
        need_root
        run timedatectl set-ntp true
        if unit_active chronyd.service; then run chronyc makestep
        elif systemctl cat systemd-timesyncd.service >/dev/null 2>&1; then run systemctl restart systemd-timesyncd.service
        fi
        sleep 5
        if [ "$(timedatectl show -p NTPSynchronized --value 2>/dev/null)" = yes ]; then say done time_now_synced; else say info time_sync_pending; fi
        ;;
    *) exit 2 ;;
esac
