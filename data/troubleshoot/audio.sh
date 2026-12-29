#!/bin/bash
# Sound: which sound server runs, the default output / input, mute and volume, whether anything is
# plugged in there, a Bluetooth headset in call mode; restart the server, unmute, or reset WirePlumber's remembered state.
. "$(dirname "$0")/lib.sh"

# pipewire | pulseaudio | none
server() {
    local n
    if have pactl; then
        n=$(timeout 5 pactl info 2>/dev/null | sed -n 's/^Server Name: //p')
        case $n in
            *PipeWire*) echo pipewire; return ;;
            PulseAudio*) echo pulseaudio; return ;;
        esac
    fi
    # socket-activated units count even when nothing started them yet
    if systemctl --user is-enabled --quiet pipewire.socket 2>/dev/null || user_unit_active pipewire.service; then echo pipewire
    elif systemctl --user is-enabled --quiet pulseaudio.socket 2>/dev/null || user_unit_active pulseaudio.service; then echo pulseaudio
    elif have pipewire; then echo pipewire
    elif have pulseaudio; then echo pulseaudio
    else echo none
    fi
}

restart() {
    case $(server) in
        pipewire)
            # several restarts in a row hit systemd's start limit: clear it first
            systemctl --user reset-failed pipewire.service pipewire-pulse.service wireplumber.service 2>/dev/null
            run systemctl --user restart pipewire.socket pipewire.service || { say fail audio_restart_failed PipeWire; return 1; }
            # pipewire-pulse and the session manager follow pipewire, restarted on their own as well
            for u in pipewire-pulse.service wireplumber.service pipewire-media-session.service; do
                case $(systemctl --user is-enabled "$u" 2>/dev/null) in ''|masked*|not-found) continue ;; esac
                # a media session that is not in use stays off
                [ $u = pipewire-media-session.service ] && ! user_unit_active $u && continue
                run systemctl --user restart "$u" || { say fail audio_restart_failed "$u"; return 1; }
            done
            sleep 2
            if user_unit_active pipewire.service; then say done audio_restarted PipeWire; else say fail audio_restart_failed PipeWire; return 1; fi
            ;;
        pulseaudio)
            if systemctl --user cat pulseaudio.service >/dev/null 2>&1; then
                run systemctl --user restart pulseaudio.socket pulseaudio.service || { say fail audio_restart_failed PulseAudio; return 1; }
            elif have pulseaudio; then
                run pulseaudio -k || echo "it was not running"
                sleep 1
                run pulseaudio --start || { say fail audio_restart_failed PulseAudio; return 1; }
            fi
            sleep 2
            if timeout 5 pactl info >/dev/null 2>&1; then say done audio_restarted PulseAudio; else say fail audio_restart_failed PulseAudio; return 1; fi
            ;;
        *) say fail audio_no_server; return 1 ;;
    esac
}

# the outputs, one per line: "<this|other> <plugged in: yes|no|?> <name for people>"; $1: this one
outputs() {
    timeout 5 pactl list sinks 2>/dev/null | awk -v d="$1" '
        function put() { if (name != "" && name != "auto_null") print (name == d ? "this" : "other") "\t" (port == "" ? "?" : (av[port] == "" ? "?" : av[port])) "\t" desc }
        /^Sink #/ { put(); name = desc = port = ""; split("", av); inp = 0 }
        /^\tName: / { name = $2 }
        /^\tDescription: / { desc = $0; sub(/^\tDescription: /, "", desc) }
        /^\tPorts:/ { inp = 1; next }
        /^\tActive Port: / { port = $3; inp = 0 }
        inp && /^\t\t/ { p = $1; sub(/:$/, "", p); av[p] = ($0 ~ /not available/) ? "no" : ($0 ~ /availability unknown/) ? "?" : ($0 ~ /available/) ? "yes" : "?" }
        END { put() }'
}
# the cards: "<active profile> <name> <name for people>"
cards() {
    timeout 5 pactl list cards 2>/dev/null | awk '
        /^Card #/ { name = desc = "" }
        /^\tName: / { name = $2 }
        /device\.description = / { desc = $0; sub(/.*= "/, "", desc); sub(/"$/, "", desc) }
        /^\tActive Profile: / { print $3 "\t" name "\t" desc }'
}

case "${1:-check}" in
    detect)
        [ "$(server)" != none ] || exit 3
        ;;
    check)
        s=$(server)
        case $s in
            pipewire) fact ts_server PipeWire ;;
            pulseaudio) fact ts_server PulseAudio ;;
            *) say fail audio_no_server; exit 0 ;;
        esac
        offer restart
        if ! have pactl; then
            say info audio_no_pactl
            exit 0
        fi
        if ! timeout 5 pactl info >/dev/null 2>&1; then
            say fail audio_not_running
            exit 0
        fi
        echo "\$ pactl info"; timeout 5 pactl info 2>&1
        sink=$(timeout 5 pactl get-default-sink 2>/dev/null)
        src=$(timeout 5 pactl get-default-source 2>/dev/null)
        case $src in @*) src= ;; esac
        sinkdesc=$(timeout 5 pactl list sinks 2>/dev/null | awk -v n="$sink" '/^\tName: /{f=($2==n)} f&&/^\tDescription: /{sub(/^\tDescription: /,""); print; exit}')
        srcdesc=$(timeout 5 pactl list sources 2>/dev/null | awk -v n="$src" '/^\tName: /{f=($2==n)} f&&/^\tDescription: /{sub(/^\tDescription: /,""); print; exit}')
        nsinks=$(timeout 5 pactl list short sinks 2>/dev/null | grep -vc auto_null)
        echo "\$ pactl list short sinks"; timeout 5 pactl list short sinks 2>&1
        echo "\$ pactl list short sources"; timeout 5 pactl list short sources 2>&1
        case $sink in @*) sink= ;; esac
        outs=$(outputs "$sink")
        plugged=$(echo "$outs" | awk -F'\t' '$1 == "this" {print $2; exit}')
        # (another one that could be heard)
        [ -n "$(echo "$outs" | awk -F'\t' '$1 == "other" && $2 != "no"')" ] && offer choose-output
        if [ -z "$sink" ] || [ "$sink" = auto_null ] || [ "$nsinks" = 0 ]; then
            say fail audio_no_output
        else
            fact ts_output "${sinkdesc:-$sink}"
            vol=$(timeout 5 pactl get-sink-volume @DEFAULT_SINK@ 2>/dev/null | grep -o '[0-9]*%' | head -1 | tr -d %)
            if timeout 5 pactl get-sink-mute @DEFAULT_SINK@ 2>/dev/null | grep -q yes; then
                say warn audio_out_muted "${sinkdesc:-$sink}"
                offer unmute
            elif [ "${vol:-100}" -le 5 ]; then
                say warn audio_out_low "${sinkdesc:-$sink}" "${vol:-0}%"
                offer unmute
            elif [ "$plugged" != no ]; then
                say ok audio_out_ok "${sinkdesc:-$sink}" "${vol}%"
            fi
            [ "$plugged" = no ] && say warn audio_not_plugged "${sinkdesc:-$sink}"
        fi
        if [ -n "$src" ] && [ "${src%.monitor}" = "$src" ]; then
            fact ts_input "${srcdesc:-$src}"
            if timeout 5 pactl get-source-mute @DEFAULT_SOURCE@ 2>/dev/null | grep -q yes; then
                say warn audio_in_muted "${srcdesc:-$src}"
                offer unmute-mic
            fi
        else
            say info audio_no_input
        fi
        # a headset in call mode while its microphone is open; a card that is switched off
        while IFS=$'\t' read -r prof name desc; do
            case $name/$prof in
                bluez_card.*/headset*) say info audio_call_mode "$desc"; offer best-sound ;;
                alsa_card.*/off) say info audio_card_off "$desc" ;;
            esac
        done < <(cards)
        if [ "$s" = pipewire ]; then
            for u in pipewire.service pipewire-pulse.service wireplumber.service; do
                systemctl --user cat "$u" >/dev/null 2>&1 || continue
                if ! user_unit_active "$u"; then say warn audio_unit_down "$u"; fi
            done
            st=$(uhome)/.local/state/wireplumber
            if [ -d "$st" ]; then
                offer reset-state
                item reset-state "$st" "$(human "$(dsize "$st")")"
            fi
        fi
        ;;
    restart)
        restart
        ;;
    unmute)
        have pactl || { say fail audio_no_pactl; exit 1; }
        run pactl set-sink-mute @DEFAULT_SINK@ 0 || { say fail audio_unmute_failed; exit 1; }
        vol=$(pactl get-sink-volume @DEFAULT_SINK@ 2>/dev/null | grep -o '[0-9]*%' | head -1 | tr -d %)
        if [ "${vol:-100}" -le 5 ]; then run pactl set-sink-volume @DEFAULT_SINK@ 30% || { say fail audio_unmute_failed; exit 1; }; fi
        say done audio_unmuted
        ;;
    unmute-mic)
        have pactl || { say fail audio_no_pactl; exit 1; }
        run pactl set-source-mute @DEFAULT_SOURCE@ 0 || { say fail audio_unmute_failed; exit 1; }
        say done audio_mic_on
        ;;
    reset-state)
        st=$(uhome)/.local/state/wireplumber
        if [ ! -d "$st" ]; then say ok audio_state_none; exit 3; fi
        bak="$st.old-$(date +%Y%m%d-%H%M%S)"
        run mv "$st" "$bak" || { say fail audio_state_failed; exit 1; }
        # moved either way: say where to, also when the restart fails (and says so itself)
        restart || { say info audio_state_reset "$bak"; exit 1; }
        say done audio_state_reset "$bak"
        ;;
    *) exit 2 ;;
esac
