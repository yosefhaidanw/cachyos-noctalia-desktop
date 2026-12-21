# shellcheck shell=bash
# Shared helpers of the Andalus troubleshooting tools (sourced by every <tool>.sh).
#
# Protocol (see crates/andalus-core/src/trouble.rs): plain lines are shown under "Details";
# tab-separated lines starting with @ are read by the app:
#   @status <ok|info|warn|fail|done> <message key> [args…]   a finding, in words
#   @fact   <message key> <value>                            a short fact
#   @offer  <action>                                         a fix that applies now
#   @item   <action> <text> [detail]                         what that fix removes / installs
# Exit codes: 0 done, 3 does not apply / nothing to do, anything else failed.
set -u
export LC_ALL=C.UTF-8

say() {
    local lv=$1 key=$2
    shift 2
    local IFS=$'\t'
    if [ $# -gt 0 ]; then printf '@status\t%s\t%s\t%s\n' "$lv" "$key" "$*"; else printf '@status\t%s\t%s\n' "$lv" "$key"; fi
}
fact() { printf '@fact\t%s\t%s\n' "$1" "${2:-}"; }
offer() { printf '@offer\t%s\n' "$1"; }
item() { printf '@item\t%s\t%s\t%s\n' "$1" "$2" "${3:-}"; }

have() { command -v "$1" >/dev/null 2>&1; }
is_root() { [ "$(id -u)" = 0 ]; }
need_root() {
    if ! is_root; then
        say fail ts_need_root
        exit 2
    fi
}
# show a command in the details, then run it (output included)
run() {
    echo "\$ $*"
    "$@" 2>&1
}
# bytes in words (1.2 GiB)
human() {
    local b=${1:-0}
    if [ "$b" -lt 1024 ] 2>/dev/null; then echo "$b B"; return; fi
    if have numfmt; then numfmt --to=iec-i --suffix=B --format='%.1f' "$b" 2>/dev/null | sed 's/\([0-9]\)\([KMGTP]\)/\1 \2/' && return; fi
    echo "$b B"
}
dsize() { du -sb "$1" 2>/dev/null | cut -f1; }
# a pacman package is installed
pkg() { pacman -Qq "$1" >/dev/null 2>&1; }
# a repository is enabled in pacman.conf
repo_on() { have pacman-conf && pacman-conf --repo-list 2>/dev/null | grep -qx "$1"; }
unit_active() { systemctl is-active --quiet "$1" 2>/dev/null; }
user_unit_active() { systemctl --user is-active --quiet "$1" 2>/dev/null; }
# a process of this name runs (any user)
running() { pgrep -x "$1" >/dev/null 2>&1; }
# the network manager in use: NetworkManager, systemd-networkd, iwd, connman, dhcpcd or none
net_manager() {
    if unit_active NetworkManager.service; then echo NetworkManager
    elif unit_active systemd-networkd.service; then echo systemd-networkd
    elif unit_active iwd.service; then echo iwd
    elif unit_active connman.service; then echo connman
    elif running dhcpcd; then echo dhcpcd
    else echo none
    fi
}
# the running dhcpcd units (dhcpcd.service or dhcpcd@<interface>.service)
dhcpcd_units() { systemctl list-units --state=active --plain --no-legend 'dhcpcd*.service' 2>/dev/null | awk '{print $1}'; }
# GPUs: one line "<vendor> <kernel driver> <pci slot>" per card (amd / nvidia / intel / other)
gpus() {
    local c d v drv
    for c in /sys/class/drm/card[0-9] /sys/class/drm/card[0-9][0-9]; do
        [ -e "$c/device/vendor" ] || continue
        d=$c/device
        case $(cat "$d/vendor" 2>/dev/null) in
            0x1002) v=amd ;;
            0x10de) v=nvidia ;;
            0x8086) v=intel ;;
            *) v=other ;;
        esac
        drv=$(basename "$(readlink -f "$d/driver" 2>/dev/null)" 2>/dev/null)
        echo "$v ${drv:-none} $(basename "$(readlink -f "$d")")"
    done | sort -u
}
gpu_vendors() { gpus | cut -d' ' -f1 | sort -u; }
has_gpu() { gpu_vendors | grep -qx "$1"; }
# the kernel module behind a sysfs device (follows device/driver/module)
dev_module() { basename "$(readlink -f "$1/driver/module" 2>/dev/null)" 2>/dev/null; }
# modules holding $1, deepest first, then $1 (the order to unload them)
unload_order() {
    local m=$1 h
    for h in /sys/module/"$m"/holders/*; do
        [ -e "$h" ] && unload_order "$(basename "$h")"
    done
    echo "$m"
}
# the radio switch of one rfkill type (wlan / bluetooth): prints "soft hard" (1 = blocked)
rfkill_state() {
    local r soft=0 hard=0
    for r in /sys/class/rfkill/rfkill*; do
        [ "$(cat "$r/type" 2>/dev/null)" = "$1" ] || continue
        [ "$(cat "$r/soft" 2>/dev/null)" = 1 ] && soft=1
        [ "$(cat "$r/hard" 2>/dev/null)" = 1 ] && hard=1
    done
    echo "$soft $hard"
}
rfkill_has() {
    local r
    for r in /sys/class/rfkill/rfkill*; do
        [ "$(cat "$r/type" 2>/dev/null)" = "$1" ] && return 0
    done
    return 1
}
# the user's home (scripts started by the app run as the user)
uhome() { echo "${HOME:-/nonexistent}"; }
# Steam: "native" and/or "flatpak", one per line
steam_kinds() {
    if pkg steam || pkg steam-native-runtime || [ -x /usr/bin/steam ]; then echo native; fi
    if have flatpak && flatpak info com.valvesoftware.Steam >/dev/null 2>&1; then echo flatpak; fi
}
# Steam library folders (native and Flatpak), one per line
steam_libraries() {
    local h base vdf
    h=$(uhome)
    for base in "$h/.local/share/Steam" "$h/.steam/steam" "$h/.var/app/com.valvesoftware.Steam/.local/share/Steam" "$h/.var/app/com.valvesoftware.Steam/data/Steam"; do
        [ -d "$base" ] || continue
        echo "$(readlink -f "$base")"
        vdf=$base/steamapps/libraryfolders.vdf
        [ -f "$vdf" ] && sed -n 's/^[[:space:]]*"path"[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$vdf"
    done | sort -u
}
