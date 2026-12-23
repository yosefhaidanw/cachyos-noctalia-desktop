#!/bin/bash
# Write the GRUB menu (/boot/grub/grub.cfg) without ever leaving a broken one: the new menu is made
# next to the old one, checked, and only then put in its place; the old one is kept as a backup.
# Run as root: bash …/troubleshoot/lib/grub-menu.sh (no arguments). GRUB itself is not reinstalled.
#
# Exit codes (the old menu is untouched for all but 0):
#   0  the new menu is in place
#   1  failed: grub-mkconfig, the check of its result, the backup or the write; or the new menu
#      would start a kernel without the boot image it had
#   2  wrong use, or not root
#   3  nothing to do: the menu is already as it should be
#   4  refused: another system (Windows…) in the present menu would be missing from the new one,
#      and its disk is still there
#   5  refused: /boot is not mounted or read-only, or there is no GRUB there
. "$(dirname "$0")/../lib.sh"

[ $# = 0 ] || { echo "usage: grub-menu.sh" >&2; exit 2; }
need_root

# the entries that start something other than this system's own kernels, one per line:
# <title> <id> <what it starts: file system and file> <file system>, separated by tabs
others() {
    awk '
        function clean(s) { gsub(/[\t\r]/, " ", s); return s }
        function boots(line,   n, w) {
            sub(/^[ \t]+/, "", line)
            sub(/[ \t]+$/, "", line)
            n = split(line, w, /[ \t]+/)
            if (w[1] == "search") { uuid = w[n]; return }
            # a locked disk does not show its file system: it only looks gone
            if (w[1] == "cryptomount") locked = 1
            if (w[1] ~ /^(chainloader|linux|linux16|linuxefi|multiboot|multiboot2|configfile|ntldr|kfreebsd|knetbsd|kopenbsd|xnu_kernel|xnu_kernel64|appleloader)$/) {
                cmd = w[1]
                target = (cmd == "chainloader" || cmd == "ntldr") ? w[n] : w[2]
            }
        }
        function finish(   low) {
            if (!inside) return
            inside = 0
            low = tolower(title)
            if (id ~ /^osprober-gnulinux-/ && id !~ /^osprober-gnulinux-simple-/) return
            if (id ~ /^efi-bootnext-/) {
                # firmware entries: sticks, network and drives come and go
                if (low ~ /^uefi:|usb|pxe|ipv[46]|http|network|dvd|cd-?rom|floppy|diskette|removable|hard drive/) return
            } else if (id !~ /^osprober-/) {
                if (cmd == "" || id ~ /^(gnulinux|xen|ostree)/) return
                if (sec ~ /^(15_ostree|20_linux_xen|30_uefi-firmware|35_fwupd|41_snapshots-btrfs)$/ || sec ~ /memtest/) return
                if (sec == "10_linux" && cmd ~ /^linux/) return
            }
            # this system again, started another way
            if (low ~ /cachyos eac/) return
            print clean(title) "\t" clean(id) "\t" (uuid != "" && target != "" ? clean(uuid " " target) : "") "\t" (locked ? "" : clean(uuid))
        }
        /^### BEGIN / { finish(); sec = $3; sub(/.*\//, "", sec); next }
        /^### END / { finish(); sec = ""; next }
        /^[ \t]*menuentry[ \t]/ {
            finish()
            inside = 1; id = ""; cmd = ""; target = ""; uuid = ""; locked = 0
            s = $0
            sub(/^[ \t]*menuentry[ \t]+/, "", s)
            q = substr(s, 1, 1)
            if (q == "\047" || q == "\"") {
                s = substr(s, 2)
                e = match(s, q "([ \t{]|$)") ? RSTART : length(s) + 1
            } else e = match(s, /[ \t{]/) ? RSTART : length(s) + 1
            title = substr(s, 1, e - 1)
            s = substr(s, e + 1)
            if (match(s, /(menuentry_id_option|--id)[ \t=]+[^ \t{]+/)) {
                id = substr(s, RSTART, RLENGTH)
                sub(/^(menuentry_id_option|--id)[ \t=]+/, "", id)
                gsub(/[\047"]/, "", id)
            }
            # an entry on one line
            if (match(s, /[{]/)) {
                rest = substr(s, RSTART + 1)
                last = (rest ~ /[}][ \t]*$/)
                sub(/[}][ \t]*$/, "", rest)
                m = split(rest, part, /;/)
                for (k = 1; k <= m; k++) boots(part[k])
                if (last) finish()
            }
            next
        }
        inside && /^[ \t]*[}][ \t]*$/ { finish(); next }
        inside { boots($0) }
        END { finish() }
    ' "$1"
}

# the lines of the first list that the second one no longer has. The same entry: the same title;
# or the same file on the same file system (device names and languages change titles); or, for
# another Linux, macOS…, the same id; or, for a firmware entry, the same system by another way
lost() {
    awk -F '\t' '
        function base(t) { sub(/ \([^()]*\)$/, "", t); return t }
        FILENAME == ARGV[1] { T[$1]; B[base($1)]; if ($2 != "") I[$2]; if ($3 != "") S[$3]; next }
        $1 == "" && $2 == "" { next }
        $1 in T { next }
        $3 != "" && $3 in S { next }
        $2 ~ /^osprober-/ && $2 !~ /^osprober-(efi|chain)-/ && $2 in I { next }
        $2 ~ /^efi-bootnext-/ && base($1) in B { next }
        !said[$1]++
    ' <(printf '%s\n' "$2") <(printf '%s\n' "$1")
}
# is the system of this entry (id, file system, title) really gone from the PC: its file system is
# on no disk, or the firmware no longer has the entry? In doubt it is not.
gone_for_good() {
    local id=$1 uuid=$2 label=${3% (*} by=$ROOT/dev/disk/by-uuid fw
    case $id in
        efi-bootnext-*)
            have efibootmgr && fw=$(efibootmgr 2>/dev/null) && [ -n "$fw" ] && ! grep -qF -- "$label" <<< "$fw"
            ;;
        *) [ -n "$uuid" ] && [ -n "$(ls "$by" 2>/dev/null)" ] && ! ls "$by" | grep -qixF -- "$uuid" ;;
    esac
}
# this system's kernels in a menu: "<kernel> image" for an entry that loads a boot image, "<kernel>
# bare" for one that loads none (or only the processor's microcode)
kernel_images() {
    awk '
        function finish() { if (k != "") print k, (img ? "image" : "bare"); k = ""; img = 0 }
        /^### BEGIN / { finish(); other = ($3 ~ /os-prober|memtest/); next }
        /^[ \t]*menuentry[ \t]/ { finish(); next }
        other { next }
        $1 ~ /^(linux|linux16|linuxefi)$/ { finish(); k = $2; sub(/.*\//, "", k) }
        $1 ~ /^(initrd|initrd16|initrdefi)$/ { for (i = 2; i <= NF; i++) if ($i !~ /(-uc\.img|ucode[^\/]*|microcode[^\/]*)$/) img = 1 }
        END { finish() }
    ' "$1" | sort -u
}
# the kernels that always had a boot image in the first menu and lack it somewhere in the second
lost_images() {
    awk '
        FILENAME == ARGV[1] { if ($2 == "image") had[$1]; else bare[$1]; next }
        $2 == "bare" && $1 in had && !($1 in bare) { printf "%s%s", (n++ ? ", " : ""), $1 }
    ' <(kernel_images "$1") <(kernel_images "$2")
}

# the kernels a menu starts that are really on the boot disk
own_kernels() {
    awk '$1 ~ /^(linux|linux16|linuxefi)$/ {n = $2; sub(/.*\//, "", n); print n}' "$1" | sort -u | while IFS= read -r k; do
        [ -n "$(find "$ROOT/boot/" -maxdepth 4 -name "$k" -print -quit 2>/dev/null)" ] && echo "$k"
    done
}

cfg=$ROOT/boot/grub/grub.cfg
need_boot_mounted /boot/grub || exit 5
[ -d "$ROOT/boot/grub" ] || { say fail grub_not_there; exit 5; }
for c in grub-mkconfig grub-script-check; do
    have $c || { echo "$c is missing"; say fail grub_menu_failed; exit 1; }
done
# a link (the menu kept on the EFI partition): the file it points to is the one to replace
if [ -L "$cfg" ]; then
    cfg=$(readlink -f "$cfg")
    [ -n "$cfg" ] || { say fail grub_menu_failed; exit 1; }
fi
dir=$(dirname "$cfg")
new=$cfg.andalus-new
bak=
trap 'rm -f "$new" "$new.new"' EXIT
trap 'exit 1' HUP INT TERM
# nothing was changed: say so, take the unused backup away
give_up() {
    [ -n "$bak" ] && rm -f "$bak"
    echo "$1"
    say fail grub_menu_failed
    exit 1
}

rm -f "$new" "$new.new"
# only root may read it until it has the rights of the old one: it can hold a password
(umask 077 && : > "$new") || give_up "cannot write $new"

# the titles in the system's language, as when a package update writes the menu
lang=$(sed -n 's/^LANG=//p' "$ROOT/etc/locale.conf" 2>/dev/null | tail -n 1 | tr -d "\"'")
run env -u LC_ALL LANG="${lang:-C.UTF-8}" grub-mkconfig -o "$new" || give_up "grub-mkconfig failed"
run grub-script-check "$new" || give_up "the new menu has errors"
# whole: every section that begins also ends (a full disk can cut the file off)
b=$(grep -c '^### BEGIN ' "$new")
e=$(grep -c '^### END ' "$new")
if [ "${b:-0}" = 0 ] || [ "$b" != "$e" ]; then give_up "the new menu is not complete ($b sections begin, $e end)"; fi
if ! grep -qE '^[[:space:]]*menuentry[[:space:]]' "$new" || [ -z "$(own_kernels "$new")" ]; then
    say fail grub_no_entries
    exit 1
fi

if [ -s "$cfg" ]; then
    if cmp -s "$cfg" "$new"; then say ok grub_menu_same; exit 3; fi
    old_list=$(others "$cfg") && new_list=$(others "$new") && lines=$(lost "$old_list" "$new_list") && bare=$(lost_images "$cfg" "$new") || give_up "the two menus could not be compared"
    if [ -n "$bare" ]; then
        say fail grub_no_initrd "$bare"
        exit 1
    fi
    gone=
    removed=
    # not split at tabs by read: it would join empty fields
    while IFS= read -r l; do
        [ -n "$l" ] || continue
        title=$(cut -f1 <<< "$l")
        if gone_for_good "$(cut -f2 <<< "$l")" "$(cut -f4 <<< "$l")" "$title"; then removed="$removed${removed:+, }$title"
        else gone="$gone${gone:+, }$title"
        fi
    done <<< "$lines"
    if [ -n "$gone" ]; then
        echo "in the present menu, not in the new one: $gone"
        say fail grub_would_lose "$gone"
        exit 4
    fi
    chmod --reference="$cfg" "$new" 2>/dev/null
    chown --reference="$cfg" "$new" 2>/dev/null
    bak=$cfg.andalus-backup-$(stamp)
    if ! { cp -p "$cfg" "$bak" && cmp -s "$cfg" "$bak" && sync "$bak"; }; then give_up "the old menu could not be backed up"; fi
fi
sync "$new" || give_up "the new menu could not be written"
mv -fT "$new" "$cfg" || give_up "the new menu could not be put in place"
sync "$dir" 2>/dev/null
echo "wrote $cfg"
if [ -n "$bak" ]; then
    keep_newest "$cfg.andalus-backup-" 3
    say info grub_backup "${bak#"$ROOT"}"
fi
[ -n "${removed:-}" ] && say info grub_gone "$removed"
v=$(grub_versions)
[ -n "$v" ] && say warn grub_older "${v% *}" "${v#* }"
exit 0
