#!/bin/bash
# KDE Plasma: the panel or desktop frozen or gone, broken icons after an update; restart the
# Plasma shell (your windows stay open), or clear Plasma's caches.
. "$(dirname "$0")/lib.sh"

# Andalus' own bar runs as a service of the session, beside Plasma's shell
bar() { systemctl --user is-enabled --quiet noctalia.service 2>/dev/null; }
bar_runs() { pgrep -u "$(id -u)" -x noctalia >/dev/null; }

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
        if bar && ! bar_runs; then say fail bar_not_running; fi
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
            run systemctl --user restart plasma-plasmashell.service || { say fail plasma_not_running; exit 1; }
        else
            if have kquitapp6; then run kquitapp6 plasmashell || echo "it was not running"; fi
            sleep 2
            if have kstart; then kstart plasmashell >/dev/null 2>&1 & else setsid plasmashell >/dev/null 2>&1 & fi
        fi
        if bar; then
            systemctl --user reset-failed noctalia.service 2>/dev/null
            run systemctl --user restart noctalia.service || { say fail bar_not_running; exit 1; }
        fi
        sleep 4
        if bar && ! bar_runs; then say fail bar_not_running; exit 1; fi
        if pgrep -u "$(id -u)" -x plasmashell >/dev/null; then say done plasma_restarted; else say fail plasma_not_running; exit 1; fi
        ;;
    restart-kwin)
        [ -z "${WAYLAND_DISPLAY:-}" ] || exit 3
        setsid kwin_x11 --replace >/dev/null 2>&1 &
        sleep 3
        pgrep -u "$(id -u)" -x kwin_x11 >/dev/null || { say fail plasma_kwin_failed; exit 1; }
        say done plasma_kwin_restarted
        ;;
    clear-cache)
        while read -r c; do
            [ -n "$c" ] || continue
            run rm -rf "$c" || { say fail plasma_cache_failed; exit 1; }
        done < <(caches)
        if have kbuildsycoca6; then run kbuildsycoca6 --noincremental || { say fail plasma_cache_failed; exit 1; }; fi
        say done plasma_cache_cleared
        ;;
    *) exit 2 ;;
esac
