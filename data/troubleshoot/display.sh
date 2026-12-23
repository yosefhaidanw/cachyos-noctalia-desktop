#!/bin/bash
# Screens (KDE Plasma): the outputs, their mode, refresh rate, HDR and adaptive sync; re-apply
# the mode (fixes a wrong refresh rate or a black screen after sleep) or switch HDR off and on.
. "$(dirname "$0")/lib.sh"

# kscreen-doctor -o without colours
outputs_text() { timeout 10 kscreen-doctor -o 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g'; }
# "<name> <current mode id> <current mode> <hdr>" for every enabled, connected output
outputs() {
    outputs_text | awk '
        /^Output: / { if (n != "" && en && co) print n, cid, cm, hdr; n=$3; en=0; co=0; cid=""; cm=""; hdr="none" }
        /^\tenabled$/ { en=1 }
        /^\tconnected$/ { co=1 }
        /^\tModes:/ { for (i=2;i<=NF;i++) if ($i ~ /\*/) { split($i, p, ":"); cid=p[1]; cm=p[2]; gsub(/[*!]/, "", cm) } }
        /^\tHDR: / { hdr=$2 }
        END { if (n != "" && en && co) print n, cid, cm, hdr }'
}
# another mode of the same size as mode $2 of output $1 (prefer a different refresh rate)
other_mode() {
    local name=$1 cur=$2
    outputs_text | awk -v n="$name" -v cur="$cur" '
        /^Output: / { on = ($3 == n) }
        on && /^\tModes:/ {
            for (i=2;i<=NF;i++) { split($i, p, ":"); id=p[1]; m=p[2]; gsub(/[*!]/, "", m); split(m, s, "@"); ids[id]=s[1]; hz[id]=s[2] }
            split(ids[cur] "@", c, "@"); size=ids[cur]
            for (id in ids) if (id != cur && ids[id] == size && hz[id] != hz[cur]) { print id; exit }
            for (id in ids) if (id != cur) { print id; exit }
        }'
}
# set mode $2 of output $1 and see that it is in use ($3: the mode in words; ids can change)
set_mode() {
    run kscreen-doctor "output.$1.mode.$2" || return 1
    sleep 1
    outputs | awk -v n="$1" -v m="$3" '$1 == n && $3 == m {f=1} END {exit !f}'
}
hdr_on() { run kscreen-doctor "output.$1.hdr.enable" || return 1; }

case "${1:-check}" in
    detect)
        have kscreen-doctor || exit 3
        [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] || exit 3
        ;;
    check)
        echo "\$ kscreen-doctor -o"
        outputs_text
        n=0
        while read -r name cid cm hdr; do
            [ -n "$name" ] || continue
            n=$((n + 1))
            say ok disp_output "$name" "${cm:-?}"
            case $hdr in
                enabled) say info disp_hdr_on "$name"; offer hdr-toggle ;;
            esac
        done < <(outputs)
        if [ $n = 0 ]; then say fail disp_none; exit 0; fi
        fact ts_screens "$n"
        [ -n "${WAYLAND_DISPLAY:-}" ] && fact ts_session Wayland || fact ts_session X11
        offer reapply
        ;;
    reapply)
        have kscreen-doctor || exit 1
        done_any=0
        while read -r name cid cm hdr; do
            [ -n "$cid" ] || continue
            other=$(other_mode "$name" "$cid")
            if [ -n "$other" ]; then
                run kscreen-doctor "output.$name.mode.$other" || echo "that mode was refused"
                sleep 2
            fi
            # back to the mode it had: a second try, then say that it is not
            set_mode "$name" "$cid" "$cm" || set_mode "$name" "$cid" "$cm" || { say fail disp_mode_failed "$name" "$cm"; exit 1; }
            done_any=1
        done < <(outputs)
        [ $done_any = 1 ] || { say fail disp_none; exit 1; }
        say done disp_reapplied
        ;;
    hdr-toggle)
        have kscreen-doctor || exit 1
        any=0
        while read -r name cid cm hdr; do
            [ "$hdr" = enabled ] || continue
            run kscreen-doctor "output.$name.hdr.disable" || { say fail disp_hdr_failed "$name"; exit 1; }
            sleep 2
            hdr_on "$name" || { sleep 1; hdr_on "$name"; } || { say fail disp_hdr_failed "$name"; exit 1; }
            any=1
        done < <(outputs)
        [ $any = 1 ] || exit 3
        say done disp_hdr_toggled
        ;;
    *) exit 2 ;;
esac
