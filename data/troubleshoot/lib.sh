# shellcheck shell=bash
# Shared helpers of the Andalus troubleshooting tools (sourced by every <tool>.sh).
#
# Protocol (see crates/andalus-core/src/trouble.rs): plain lines are shown under "Details";
# tab-separated lines starting with @ are read by the app:
#   @status <ok|info|warn|fail|done> <message key> [args…]   a finding, in words
#   @fact   <message key> <value>                            a short fact
#   @offer  <action>                                         a fix that applies now
#            (an action of this tool, or a step of symptoms.toml)
#   @item   <action> <text> [detail]                         what that fix removes / installs
# Exit codes: 0 done, 3 does not apply / nothing to do, anything else failed.
set -u
export LC_ALL=C.UTF-8
# tests only: a fake tree in place of / (the root helper starts scripts with an empty environment)
ROOT=${ANDALUS_TEST_ROOT:-}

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
# like run, but the PC does not sleep or shut down meanwhile (package updates, boot images)
awake() {
    local why="Andalus Center: do not interrupt"
    if have systemd-inhibit && systemd-inhibit --what=idle --who=Andalus --why="$why" true >/dev/null 2>&1; then
        echo "\$ $*"
        systemd-inhibit --what=shutdown:sleep:idle:handle-lid-switch --mode=block --who=Andalus --why="$why" "$@" 2>&1
    else
        run "$@"
    fi
}
# bytes in words (1.2 GiB)
human() {
    local b=${1:-0}
    if [ "$b" -lt 1024 ] 2>/dev/null; then echo "$b B"; return; fi
    if have numfmt; then numfmt --to=iec-i --suffix=B --format='%.1f' "$b" 2>/dev/null | sed 's/\([0-9]\)\([KMGTP]\)/\1 \2/' && return; fi
    echo "$b B"
}
dsize() { du -sb "$1" 2>/dev/null | cut -f1; }
# free bytes of the file system holding $1, as an ordinary program sees them
free_bytes() { stat -f -c '%a %S' "$1" 2>/dev/null | awk '{printf "%.0f", $1 * $2}'; }
# empty a folder (the folder stays, nothing on other file systems is touched) and print how many
# bytes that freed; fails when something could not be deleted. A second try: an app may have
# written a file in between.
empty_dir() {
    local before after r=0
    before=$(dsize "$1")
    find "$1" -xdev -mindepth 1 -delete 2>/dev/null || find "$1" -xdev -mindepth 1 -delete >&2 || r=1
    after=$(dsize "$1")
    echo $((${before:-0} > ${after:-0} ? ${before:-0} - ${after:-0} : 0))
    return $r
}
stamp() { date +%Y%m%d-%H%M%S; }
# keep only the newest $2 of the files or folders named <$1><stamp>: ours, nothing else
keep_newest() {
    local f
    for f in "$1"[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]-[0-9][0-9][0-9][0-9][0-9][0-9]; do
        [ -e "$f" ] && printf '%s\n' "$f"
    done | sort -r | tail -n +$(($2 + 1)) | while IFS= read -r f; do rm -rf -- "$f"; done
}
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

# ---------------------------------------------------------------- before risky work

# a laptop on battery with too little charge: prints the charge and succeeds when work that must
# not be cut off has to wait. Batteries of mice and headsets (scope Device) do not count.
low_battery() {
    local p cap best=
    for p in "$ROOT"/sys/class/power_supply/*; do
        [ "$(cat "$p/scope" 2>/dev/null)" = Device ] && continue
        case $(cat "$p/type" 2>/dev/null) in
            Mains|USB|Wireless) [ "$(cat "$p/online" 2>/dev/null)" = 1 ] && return 1 ;;
            Battery)
                case $(cat "$p/status" 2>/dev/null) in Charging|Full) return 1 ;; esac
                cap=$(cat "$p/capacity" 2>/dev/null)
                case $cap in ''|*[!0-9]*) continue ;; esac
                if [ -z "$best" ] || [ "$cap" -gt "$best" ]; then best=$cap; fi
                ;;
        esac
    done
    [ -n "$best" ] && [ "$best" -lt 40 ] && echo "$best"
}
need_power() {
    local c
    if c=$(low_battery); then say fail power_low "$c%"; return 1; fi
    return 0
}
is_mounted() { awk -v t="$1" '$2 == t && $3 != "autofs" {f=1} END {exit !f}' "$ROOT/proc/self/mounts" 2>/dev/null; }
# the boot partitions fstab lists (/boot, the EFI partition), one mount point per line; an EFI
# partition mounted by hand only (noauto) is left to the person, one that mounts itself on use
# counts, and /boot always does: kernels go there
boot_mounts() { awk '$1 !~ /^#/ && $2 ~ /^\/(boot|efi|esp)(\/|$)/ && ($2 ~ /^\/boot\/*$/ || "," $4 "," !~ /,noauto,/ || "," $4 ~ /,x-systemd\.automount/) {sub(/\/+$/, "", $2); print $2}' "$ROOT/etc/fstab" 2>/dev/null | sort -u; }
# every boot partition is there and can be written (writing into the empty folder below an
# unmounted /boot changes nothing that the PC starts from). $1: only what holds this folder
need_boot_mounted() {
    local t only=${1:-}
    while read -r t; do
        [ -n "$t" ] || continue
        if [ -n "$only" ]; then case "$only/" in "$t"/*) ;; *) continue ;; esac; fi
        # wakes an automount
        ls "$ROOT$t/" >/dev/null 2>&1
        if ! is_mounted "$t"; then say fail boot_not_mounted "$t"; return 1; fi
        if [ ! -w "$ROOT$t" ]; then say fail boot_read_only "$t"; return 1; fi
    done < <(boot_mounts)
    return 0
}
# the boot images (initramfs, unified kernel images) that exist, one path per line
boot_images() {
    local d
    for d in /boot /efi $(boot_mounts); do
        [ -d "$ROOT$d" ] || continue
        find "$ROOT$d/" -maxdepth 6 -type f \( -name 'initramfs*' -o -name 'initrd*' -o -name 'booster-*' -o -path '*/EFI/Linux/*.efi' \) 2>/dev/null
    done | sed 's|//*|/|g' | sort -u
}
# room for new boot images: 1.25 times the largest one, plus 32 MiB, on each file system that
# holds some (with less, mkinitcpio writes straight over the working image); $1: how many
# images are missing and come on top; $2 = tight: only the least a new image needs (for updates:
# pacman's own way, a small boot partition would otherwise never get one)
need_boot_space() {
    local miss=${1:-0} tight=${2:-} f dev size free need seen=0
    while read -r dev size f; do
        [ -n "$f" ] || continue
        seen=1
        free=$(free_bytes "$f")
        need=$((size * 5 / 4 + size * miss + 33554432))
        [ -n "$tight" ] && need=$((size / 4 + size * miss + 16777216))
        if [ "${free:-0}" -lt $need ]; then say fail boot_no_space "$(dirname "${f#"$ROOT"}")" "$(human "${free:-0}")" "$(human $need)"; return 1; fi
    done < <(boot_images | while IFS= read -r f; do stat -c '%d %s %n' "$f"; done | sort -k1,1 -k2,2nr | awk '!s[$1]++')
    if [ $seen = 0 ] && [ -d "$ROOT/boot" ]; then
        # none yet: a usual size
        free=$(free_bytes "$ROOT/boot")
        need=$((83886080 * (miss > 0 ? miss : 1) + 33554432))
        if [ "${free:-0}" -lt $need ]; then say fail boot_no_space /boot "$(human "${free:-0}")" "$(human $need)"; return 1; fi
    fi
    return 0
}
# Do these arguments of pacman, or of a program that takes the same ones, change packages or the
# lists? $1: 1 when it does so without an operation too (paru)
changes_packages() {
    local alone=$1 a all=; shift
    for a in "$@"; do
        case $a in
            --) break ;;
            --sync) all+=S ;; --upgrade) all+=U ;; --remove) all+=R ;; --database) all+=D ;; --query) all+=Q ;;
            --files) all+=F ;; --deptest) all+=T ;; --version) all+=V ;; --help) all+=h ;; --refresh) all+=y ;;
            --search|--info|--list|--groups|--print|--print-format*) all+=p ;;
            --*) ;;
            -*) all+=${a#-} ;;
        esac
    done
    case $all in
        *[QTVhGP]*) return 1 ;;
        *y*) return 0 ;;
        *S*) [[ $all != *[silgp]* ]] ;;
        *R*) [[ $all != *p* ]] ;;
        *[UD]*) return 0 ;;
        *F*) return 1 ;;
        *) [ "$alone" = 1 ] ;;
    esac
}
# pacman's lock. LOCK_IS: none, work (LOCK_BY: the program, when it is known), fresh (young, and
# nobody known works) or left (an update was cut off, or the PC went back to a snapshot that was
# taken during one). When in doubt it is at work. The same rule as andalus-core/src/lock.rs.
lock_state() {
    local f=$ROOT/var/lib/pacman/db.lck made now boot d name k v rest root maybe= args
    LOCK_IS=none; LOCK_BY=; LOCK_AGE=0
    [ -e "$f" ] || return 0
    made=$(stat -c %Y "$f" 2>/dev/null); now=$(date +%s)
    if [ -z "$made" ]; then [ -e "$f" ] && LOCK_IS=work; return 0; fi
    LOCK_AGE=$((now - made))
    boot=$(sed -n 's/^btime //p' "$ROOT/proc/stat" 2>/dev/null)
    for d in "$ROOT"/proc/[0-9]*; do
        { read -r name < "$d/comm"; } 2>/dev/null || continue
        case $name in
            pacman)
                root=
                while read -r k v rest; do [ "$k" = Uid: ] && { [ "${rest%%[[:space:]]*}" = 0 ] && root=1; break; }; done 2>/dev/null < "$d/status"
                { mapfile -d '' -t args < "$d/cmdline"; } 2>/dev/null
                [ -n "$root" ] && changes_packages 0 "${args[@]:1}" && { LOCK_BY=pacman; break; }
                ;;
            paru|yay|pikaur|aura|trizen)
                { mapfile -d '' -t args < "$d/cmdline"; } 2>/dev/null
                changes_packages 1 "${args[@]:1}" && maybe=$name
                ;;
            makepkg|pamac|pamac-daemon|octopi-helper|packagekitd) maybe=$name ;;
        esac
    done
    # a program that has the lock open (as the user only your own can be seen, as root all)
    if [ -z "$LOCK_BY" ]; then
        d=$(find "$ROOT"/proc/[0-9]*/fd -lname "$f" -print -quit 2>/dev/null)
        [ -n "$d" ] && { LOCK_BY=$(cat "${d%/fd/*}/comm" 2>/dev/null); LOCK_BY=${LOCK_BY:-pacman}; }
    fi
    if [ ! -e "$f" ]; then LOCK_BY=
    elif [ -n "$LOCK_BY" ]; then LOCK_IS=work
    elif [ "$made" -gt "$now" ]; then LOCK_IS=fresh
    # from before the PC started: whoever made it is gone, however young it is
    elif [ -n "$boot" ] && [ "$made" -lt "$boot" ] && [ "$boot" -le "$now" ]; then LOCK_IS=left
    elif [ -n "$maybe" ]; then LOCK_IS=work; LOCK_BY=$maybe
    elif [ "$LOCK_AGE" -lt 600 ]; then LOCK_IS=fresh
    else LOCK_IS=left
    fi
    return 0
}
need_no_lock() {
    lock_state
    case $LOCK_IS in
        none) return 0 ;;
        left) say fail lock_left ;;
        *) say fail lock_busy ;;
    esac
    return 1
}
# before a full update from a script: it may bring a kernel and build boot images
need_update_ready() { need_no_lock && need_power && need_boot_mounted && need_boot_space 0 tight; }

# GRUB: "<package version> <version on the boot disk>" when they differ (grub-install copies its
# modules and their version to /boot/grub; an update of the package alone does not)
grub_versions() {
    local p v a b
    if [ -d "$ROOT/sys/firmware/efi" ]; then
        p=x86_64-efi
        [ "$(cat "$ROOT/sys/firmware/efi/fw_platform_size" 2>/dev/null)" = 32 ] && p=i386-efi
    else
        p=i386-pc
    fi
    for v in grub_package_version grub_version; do
        a=$(sed -n "s/^$v=\"\(.*\)\"\$/\1/p" "$ROOT/usr/lib/grub/$p/modinfo.sh" 2>/dev/null)
        b=$(sed -n "s/^$v=\"\(.*\)\"\$/\1/p" "$ROOT/boot/grub/$p/modinfo.sh" 2>/dev/null)
        if [ -n "$a" ] && [ -n "$b" ]; then
            [ "$a" != "$b" ] && echo "$a $b"
            return 0
        fi
    done
    return 0
}
