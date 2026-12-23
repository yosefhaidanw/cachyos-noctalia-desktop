#!/bin/bash
# Signature errors during updates ("invalid or corrupted package (PGP signature)", "unknown
# trust", "key could not be looked up"): refresh pacman's keys and the keyring packages, then
# finish the update (never a partial upgrade).
. "$(dirname "$0")/lib.sh"

keyrings() {
    local k
    for k in archlinux-keyring cachyos-keyring endeavouros-keyring manjaro-keyring chaotic-keyring; do
        pacman -Si "$k" >/dev/null 2>&1 && echo "$k"
    done
}
G=$ROOT/etc/pacman.d/gnupg
# "none", "half" (a set-up that was cut off: part of its files), "unseen" (for root only) or "ok"
key_dir() {
    [ -d "$G" ] || { echo none; return; }
    ls "$G" >/dev/null 2>&1 && [ -x "$G" ] || { echo unseen; return; }
    if [ -s "$G/trustdb.gpg" ] && [ -f "$G/gpg.conf" ] && [ -d "$G/private-keys-v1.d" ] \
        && { [ -s "$G/pubring.gpg" ] || [ -s "$G/pubring.kbx" ] || [ -d "$G/public-keys.d" ]; }; then echo ok
    else echo half
    fi
}

case "${1:-check}" in
    detect)
        have pacman-key || exit 3
        ;;
    check)
        for k in $(keyrings); do
            v=$(pacman -Q "$k" 2>/dev/null | cut -d' ' -f2)
            if [ -n "$v" ]; then fact "ts_keyring" "$k $v"; else say warn key_missing "$k"; fi
            nv=$(pacman -Si "$k" 2>/dev/null | sed -n 's/^Version *: //p' | head -1)
            [ -n "$v" ] && [ -n "$nv" ] && [ "$v" != "$nv" ] && say info key_newer "$k" "$nv"
        done
        case $(key_dir) in
            ok) say ok key_dir_ok ;;
            none) say fail key_dir_missing ;;
            half) say fail key_dir_half ;;
        esac
        [ "$(timedatectl show -p NTPSynchronized --value 2>/dev/null)" = no ] && say warn key_clock
        echo "\$ grep signature errors in /var/log/pacman.log (last 5)"
        grep -iE 'signature|keyring|unknown trust' /var/log/pacman.log 2>/dev/null | tail -n 5
        if tail -n 400 /var/log/pacman.log 2>/dev/null | grep -qiE 'invalid or corrupted package \(PGP|unknown trust|signature from .* is (invalid|marginal)'; then
            say warn key_recent_errors
        fi
        offer refresh
        ;;
    refresh)
        need_root
        need_update_ready || exit 1
        # nothing is updated yet: stopping here leaves the packages as they were
        # (--init only adds what is missing, so also after a set-up that was cut off)
        run pacman-key --init || { say fail key_setup_failed; exit 1; }
        run pacman-key --populate || { say fail key_setup_failed; exit 1; }
        # the newest keyrings first, then the rest of the update (no partial upgrade)
        ks=$(keyrings | tr '\n' ' ')
        # shellcheck disable=SC2086
        awake pacman -Sy --needed --noconfirm $ks || { say fail key_failed; exit 1; }
        awake pacman -Su --noconfirm || { say fail key_update_failed; exit 1; }
        say done key_refreshed
        ;;
    *) exit 2 ;;
esac
