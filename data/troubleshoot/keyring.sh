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
        if [ -d /etc/pacman.d/gnupg ]; then say ok key_dir_ok; else say fail key_dir_missing; fi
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
        [ -e /var/lib/pacman/db.lck ] && { say fail lock_busy; exit 1; }
        [ -d /etc/pacman.d/gnupg ] || run pacman-key --init
        run pacman-key --populate
        # the newest keyrings first, then the rest of the update (no partial upgrade)
        ks=$(keyrings | tr '\n' ' ')
        # shellcheck disable=SC2086
        run pacman -Sy --needed --noconfirm $ks || { say fail key_failed; exit 1; }
        run pacman -Su --noconfirm || { say fail key_update_failed; exit 1; }
        say done key_refreshed
        ;;
    *) exit 2 ;;
esac
