#!/bin/bash
# KDE Plasma: the panel or desktop frozen or gone, broken icons after an update; restart the
# Plasma shell (your windows stay open), or clear Plasma's caches.
. "$(dirname "$0")/lib.sh"

caches() {
    local h c
    h=$(uhome)/.cache
    for c in "$h"/plasmashell/qmlcache "$h"/plasma_theme_*.kcache "$h"/plasma-svgelements* "$h"/icon-cache.kcache "$h"/ksycoca6_* "$h"/qmlcache; do
        [ -e "$c" ] && echo "$c"
    done
}

case "${1:-check}" in
    detect)
        have plasmashell || exit 3
        case "${XDG_CURRENT_DESKTOP:-}" in *KDE*) ;; *) exit 3 ;; esac
        ;;
    check)
        v=$(pacman -Q plasma-workspace 2>/dev/null | cut -d' ' -f2 | sed 's/-[0-9.]*$//')
        [ -n "$v" ] && fact ts_plasma "$v"
        [ -n "${WAYLAND_DISPLAY:-}" ] && fact ts_session Wayland || fact ts_session X11
        if pgrep -u "$(id -u)" -x plasmashell >/dev/null; then say ok plasma_running; else say fail plasma_not_running; fi
        offer restart-shell
        if [ -z "${WAYLAND_DISPLAY:-}" ] && have kwin_x11; then offer restart-kwin; fi
        total=0
        while read -r c; do
            [ -n "$c" ] || continue
            s=$(dsize "$c"); total=$((total + ${s:-0}))
            item clear-cache "$c" "$(human "${s:-0}")"
        done < <(caches)
        [ $total -gt 0 ] && offer clear-cache
        echo "\$ journalctl --user -u plasma-plasmashell (last 10)"
        journalctl --user -u plasma-plasmashell.service -b -n 10 --no-pager -q -o short 2>&1
        ;;
    restart-shell)
        if systemctl --user cat plasma-plasmashell.service >/dev/null 2>&1; then
            run systemctl --user restart plasma-plasmashell.service
        else
            have kquitapp6 && run kquitapp6 plasmashell
            sleep 2
            if have kstart; then kstart plasmashell >/dev/null 2>&1 & else setsid plasmashell >/dev/null 2>&1 & fi
        fi
        sleep 4
        if pgrep -u "$(id -u)" -x plasmashell >/dev/null; then say done plasma_restarted; else say fail plasma_not_running; exit 1; fi
        ;;
    restart-kwin)
        [ -z "${WAYLAND_DISPLAY:-}" ] || exit 3
        setsid kwin_x11 --replace >/dev/null 2>&1 &
        sleep 3
        say done plasma_kwin_restarted
        ;;
    clear-cache)
        while read -r c; do
            [ -n "$c" ] && run rm -rf "$c"
        done < <(caches)
        have kbuildsycoca6 && run kbuildsycoca6 --noincremental
        say done plasma_cache_cleared
        ;;
    *) exit 2 ;;
esac
