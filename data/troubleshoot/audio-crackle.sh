#!/bin/bash
# Crackling or cutting-out sound on PipeWire: show the buffer size (quantum) and raise the
# smallest one PipeWire may use (Arch Wiki, PipeWire: "Audio cutting out"), or take that back.
. "$(dirname "$0")/lib.sh"

conf() { echo "$(uhome)/.config/pipewire/pipewire.conf.d/60-andalus-quantum.conf"; }
pconf() { echo "$(uhome)/.config/pipewire/pipewire-pulse.conf.d/60-andalus-quantum.conf"; }

pw_restart() {
    systemctl --user reset-failed pipewire.service pipewire-pulse.service wireplumber.service 2>/dev/null
    run systemctl --user restart pipewire.service pipewire-pulse.service || return 1
    sleep 1
    user_unit_active pipewire.service
}

case "${1:-check}" in
    detect)
        have pipewire && (user_unit_active pipewire.service || systemctl --user is-enabled --quiet pipewire.socket 2>/dev/null) || exit 3
        ;;
    check)
        if have pw-metadata; then
            echo "\$ pw-metadata -n settings"
            m=$(timeout 5 pw-metadata -n settings 2>&1)
            echo "$m"
            rate=$(echo "$m" | sed -n "s/.*key:'clock.rate' value:'\([0-9]*\)'.*/\1/p" | head -1)
            q=$(echo "$m" | sed -n "s/.*key:'clock.quantum' value:'\([0-9]*\)'.*/\1/p" | head -1)
            minq=$(echo "$m" | sed -n "s/.*key:'clock.min-quantum' value:'\([0-9]*\)'.*/\1/p" | head -1)
            [ -n "$rate" ] && fact ts_rate "$rate Hz"
            [ -n "$q" ] && fact ts_quantum "$q"
            [ -n "$minq" ] && fact ts_min_quantum "$minq"
        fi
        if [ -f "$(conf)" ]; then
            say ok crackle_raised
            offer undo
        elif [ "${minq:-0}" -ge 1024 ] 2>/dev/null; then
            say ok crackle_raised
        else
            say info crackle_hint
            offer raise
        fi
        ;;
    raise)
        mkdir -p "$(dirname "$(conf)")" "$(dirname "$(pconf)")" || { say fail crackle_failed; exit 1; }
        cat > "$(conf)" <<'C' || { rm -f "$(conf)"; say fail crackle_failed; exit 1; }
# Andalus Center (Troubleshoot > Sound): larger audio buffers against crackling.
# Remove this file (or use "Back to the default" there) to undo.
context.properties = {
    default.clock.min-quantum = 1024
}
C
        cat > "$(pconf)" <<'C' || { rm -f "$(conf)" "$(pconf)"; say fail crackle_failed; exit 1; }
# Andalus Center (Troubleshoot > Sound): larger audio buffers for PulseAudio apps.
pulse.properties = {
    pulse.min.quantum = 1024/48000
}
C
        echo "wrote $(conf)"
        echo "wrote $(pconf)"
        if ! pw_restart; then
            # no sound at all is worse than crackling: back to how it was
            rm -f "$(conf)" "$(pconf)"
            pw_restart || true
            say fail audio_restart_failed PipeWire
            exit 1
        fi
        say done crackle_now_raised
        ;;
    undo)
        if [ ! -f "$(conf)" ] && [ ! -f "$(pconf)" ]; then exit 3; fi
        run rm -f "$(conf)" "$(pconf)" || { say fail crackle_failed; exit 1; }
        pw_restart || { say fail audio_restart_failed PipeWire; exit 1; }
        say done crackle_undone
        ;;
    *) exit 2 ;;
esac
