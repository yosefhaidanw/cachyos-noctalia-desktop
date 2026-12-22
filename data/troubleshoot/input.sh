#!/bin/bash
# Keyboard, mouse and touchpad: what is connected, the keyboard layouts and the input method;
# KDE's global shortcuts (Alt+Tab, …) when they stop answering.
. "$(dirname "$0")/lib.sh"

case "${1:-check}" in
    detect)
        [ -r /proc/bus/input/devices ] || exit 3
        ;;
    check)
        kb=$(awk '/^N: Name=/{n=$0; sub(/^N: Name="/,"",n); sub(/"$/,"",n)} /^H: Handlers=.*kbd/ && /^H: Handlers=.*event/ && /leds|sysrq/ {print n}' /proc/bus/input/devices | sort -u | grep -viE 'keyd|virtual|power button|video bus|ydotool')
        mice=$(awk '/^N: Name=/{n=$0; sub(/^N: Name="/,"",n); sub(/"$/,"",n)} /^H: Handlers=.*mouse/ {print n}' /proc/bus/input/devices | sort -u | grep -viE 'keyd|virtual|ydotool|touchpad')
        tp=$(awk '/^N: Name=/{n=$0; sub(/^N: Name="/,"",n); sub(/"$/,"",n)} /^H: Handlers=.*mouse/ {print n}' /proc/bus/input/devices | grep -i touchpad | sort -u)
        [ -n "$kb" ] && fact ts_keyboards "$(echo "$kb" | wc -l)"
        [ -n "$mice" ] && fact ts_mice "$(echo "$mice" | wc -l)"
        [ -z "$kb" ] && say warn input_no_keyboard
        [ -n "$tp" ] && say ok input_touchpad "$(echo "$tp" | head -1)"
        echo "\$ keyboards"; echo "$kb"
        echo "\$ mice"; echo "$mice"
        l=
        f=$(uhome)/.config/kxkbrc
        [ -f "$f" ] && l=$(sed -n 's/^LayoutList=//p' "$f")
        [ -z "$l" ] && have localectl && l=$(localectl status 2>/dev/null | sed -n 's/.*X11 Layout: //p')
        if [ -n "$l" ]; then say ok input_layouts "$l"; else say info input_layout_default; fi
        case "$l/${XDG_CURRENT_DESKTOP:-}" in *,*/*KDE*) say info input_switch_key ;; esac
        if have andalus && case "${XDG_CURRENT_DESKTOP:-}" in *KDE*) true ;; *) false ;; esac; then
            echo "\$ andalus shortcuts check"
            if out=$(andalus shortcuts check 2>&1); then say ok input_shortcuts_ok
            else case "$out" in *"out of use"*) say fail input_shortcuts_dead ;; esac; fi
            echo "$out"
            # offered when all looks well too: KDE does not show a partial loss
            offer fix-shortcuts
        fi
        for im in fcitx5 ibus-daemon; do running "$im" && fact ts_input_method "$im"; done
        ;;
    fix-shortcuts)
        if run andalus shortcuts fix; then say done input_shortcuts_fixed; else say fail input_shortcuts_dead; exit 1; fi
        ;;
    *) exit 2 ;;
esac
