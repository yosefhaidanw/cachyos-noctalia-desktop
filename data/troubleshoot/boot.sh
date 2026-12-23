#!/bin/bash
# Boot: the boot loader in use (GRUB, systemd-boot, Limine, rEFInd), the installed kernels and
# their boot images, a kernel updated without a restart; rebuild the boot images and the boot menu.
# Both repairs refuse rather than risk a PC that does not start: see lib.sh ("before risky work")
# and lib/grub-menu.sh.
. "$(dirname "$0")/lib.sh"

loader() {
    # the loader that started this boot says its name (Boot Loader Interface: systemd-boot, Limine)
    local li
    li=$(tr -d '\000' 2>/dev/null < "$ROOT/sys/firmware/efi/efivars/LoaderInfo-4a67b082-0a4c-41cf-b6c7-440b29bb8c4f" | tr -cd '[:print:]')
    case $li in
        *systemd-boot*) echo systemd-boot; return ;;
        *[Ll]imine*) echo limine; return ;;
    esac
    if [ -f "$ROOT/boot/grub/grub.cfg" ] || [ -d "$ROOT/boot/grub" ]; then echo grub
    elif [ -d "$ROOT/boot/loader/entries" ] || [ -d "$ROOT/efi/loader/entries" ] || [ -f "$ROOT/boot/loader/loader.conf" ] || [ -f "$ROOT/efi/loader/loader.conf" ]; then echo systemd-boot
    elif [ -f "$ROOT/boot/limine.conf" ] || [ -f "$ROOT/boot/limine/limine.conf" ] || [ -f "$ROOT/boot/EFI/limine/limine.conf" ] || pkg limine; then echo limine
    elif [ -d "$ROOT/boot/EFI/refind" ] || pkg refind; then echo refind
    elif have bootctl && bootctl is-installed --quiet 2>/dev/null; then echo systemd-boot
    else echo unknown
    fi
}
# the initramfs generator
gen() {
    if have mkinitcpio; then echo mkinitcpio
    elif have dracut; then echo dracut
    elif [ -x "$ROOT/usr/lib/booster/regenerate_images" ]; then echo booster
    else echo none
    fi
}
# installed kernels: "<pkgbase> <version dir>"
kernels() {
    local d
    for d in "$ROOT"/usr/lib/modules/*/; do
        [ -f "$d/pkgbase" ] && echo "$(cat "$d/pkgbase") $(basename "$d")"
    done
}
# Limine on CachyOS: each kernel has a folder of its own, /boot/<machine id>/<pkgbase>
own_dir() {
    local id
    id=$(cat "$ROOT/etc/machine-id" 2>/dev/null)
    [ "$(loader)" = limine ] && [ -n "$id" ] && [ -d "$ROOT/boot/$id/$1" ] && echo "$ROOT/boot/$id/$1"
}
# where kernel $1's boot image belongs: mkinitcpio's preset says it (an initramfs, or a unified
# kernel image), else the usual name
image_of() {
    local p=$ROOT/etc/mkinitcpio.d/$1.preset v
    v=$(own_dir "$1")
    [ -n "$v" ] && { echo "$v/initramfs"; return; }
    if [ "$(gen)" = booster ]; then echo "$ROOT/boot/booster-$1.img"; return; fi
    if [ "$(gen)" = mkinitcpio ] && [ -r "$p" ]; then
        for v in default_image default_uki; do
            v=$(sed -n "s/^[[:space:]]*$v=[\"']\{0,1\}\([^\"'[:space:]]*\).*/\1/p" "$p" | tail -n 1)
            [ -n "$v" ] && { echo "$ROOT$v"; return; }
        done
    fi
    echo "$ROOT/boot/initramfs-$1.img"
}
# what is wrong with kernel $1's boot image: "missing", "old" (from before the kernel in /boot was
# written) or nothing; nothing too when that cannot be seen from here
image_fault() {
    local i k=$ROOT/boot/vmlinuz-$1 own
    i=$(image_of "$1")
    own=$(own_dir "$1")
    [ -n "$own" ] && k=$own/vmlinuz
    ls "$(dirname "$i")" >/dev/null 2>&1 || return 0
    if [ ! -e "$i" ]; then
        # other loaders keep the images under other names
        if [ "$(loader)" = grub ] || [ -n "$own" ]; then echo missing; fi
    elif [ ! -s "$i" ]; then echo missing
    elif [ -e "$k" ] && [ $(($(stat -c %Y "$k") - $(stat -c %Y "$i"))) -gt 60 ]; then echo old
    fi
}
# only its own systemd-boot tool writes entries; without one there is nothing to do
sdboot_tool() { have sdboot-manage; }

# ---- the images as they were, to put back when a rebuild fails (mkinitcpio also replaces an
# image with one it calls "may not be complete")
SAFE=$ROOT/var/lib/andalus
images_save() {
    local f n=0 total=0
    while IFS= read -r f; do total=$((total + $(stat -c %s "$f"))); done < <(boot_images)
    mkdir -p "$SAFE" || return 1
    if [ "$(free_bytes "$SAFE")" -lt $((total + 209715200)) ]; then
        say fail boot_no_space "${SAFE#"$ROOT"}" "$(human "$(free_bytes "$SAFE")")" "$(human $((total + 209715200)))"
        return 2
    fi
    keep_newest "$SAFE/boot-images-" 1
    saved=$SAFE/boot-images-$(stamp)
    while [ -e "$saved" ]; do sleep 1; saved=$SAFE/boot-images-$(stamp); done
    (umask 077 && mkdir "$saved") || return 1
    while IFS= read -r f; do
        n=$((n + 1))
        cp -p "$f" "$saved/$n.img" && cmp -s "$f" "$saved/$n.img" || return 1
        printf '%s\t%s\n' "$n.img" "$f" >> "$saved/list"
    done < <(boot_images)
    # two seconds back: the EFI partition's file system counts time in steps of two seconds
    touch -d '2 seconds ago' "$saved/start" && sync -f "$saved"
}
images_restore() {
    local n f bad=0
    [ -f "$saved/list" ] || return 0
    while IFS=$'\t' read -r n f; do
        cmp -s "$saved/$n" "$f" && continue
        echo "putting back ${f#"$ROOT"}"
        if cp -p "$saved/$n" "$f.andalus-old" 2>/dev/null && cmp -s "$saved/$n" "$f.andalus-old" && sync "$f.andalus-old" && mv -f "$f.andalus-old" "$f"; then :
        else
            # no room for a second file: straight over the bad one
            rm -f "$f.andalus-old"
            cp -p "$saved/$n" "$f" && cmp -s "$saved/$n" "$f" && sync "$f" || bad=1
        fi
    done < "$saved/list"
    return $bad
}
images_failed() {
    trap - HUP INT TERM
    if images_restore; then
        rm -rf "$saved"
        say fail boot_rebuild_failed_restored
    else
        say fail boot_rebuild_failed_kept "${saved#"$ROOT"}"
    fi
    exit 1
}

# ---- systemd-boot and Limine: a copy of the menu files, compared after their tool ran
menu_files() {
    find "$ROOT/boot/loader/entries" "$ROOT/efi/loader/entries" "$ROOT/boot/efi/loader/entries" -maxdepth 1 -type f -name '*.conf' 2>/dev/null
    find "$ROOT/boot" "$ROOT/efi" -maxdepth 4 -type f -name limine.conf 2>/dev/null
}
menu_save() {
    local f n=0
    mkdir -p "$SAFE" || return 1
    keep_newest "$SAFE/boot-menu-" 2
    saved=$SAFE/boot-menu-$(stamp)
    while [ -e "$saved" ]; do sleep 1; saved=$SAFE/boot-menu-$(stamp); done
    (umask 077 && mkdir "$saved") || return 1
    while IFS= read -r f; do
        n=$((n + 1))
        cp -p "$f" "$saved/$n.conf" || return 1
        printf '%s\t%s\n' "$n.conf" "$f" >> "$saved/list"
    done < <(menu_files | sort -u)
    sync -f "$saved"
}
# entries that start a system (systemd-boot: linux, efi, uki; Limine: a path)
menu_count() { menu_files | sort -u | while IFS= read -r f; do cat "$f"; done | grep -ciE '^[[:space:]]*((linux|efi|uki)[[:space:]]|(kernel_)?path:|image_path:)'; }
# what a systemd-boot entry starts, without its title: two files that say the same are one entry
entry_starts() { awk 'tolower($1) ~ /^(linux|efi|uki|initrd|options)$/ {$1 = tolower($1); print}' "$1" | sort; }
# the systemd-boot entries ($saved) that are gone although what they start is still there: put back,
# their titles printed
entries_back() {
    local n f base target same g names=
    while IFS=$'\t' read -r n f; do
        case $f in */loader/entries/*) ;; *) continue ;; esac
        target=$(awk 'tolower($1) ~ /^(linux|efi|uki)$/ {print $2; exit}' "$saved/$n")
        [ -n "$target" ] || continue
        [ -f "$f" ] && grep -qiE '^[[:space:]]*(linux|efi|uki)[[:space:]]' "$f" && continue
        base=${f%/loader/entries/*}
        [ -e "$base/${target#/}" ] || continue
        # only renamed?
        same=
        for g in "$base"/loader/entries/*.conf; do
            [ -f "$g" ] && [ "$(entry_starts "$g")" = "$(entry_starts "$saved/$n")" ] && same=1
        done
        [ -n "$same" ] && continue
        cp -p "$saved/$n" "$f" || return 1
        g=$(sed -n 's/^[[:space:]]*title[[:space:]]\{1,\}//p' "$f" | head -n 1)
        names="$names${names:+, }${g:-$(basename "$f")}"
    done < "$saved/list"
    printf '%s' "$names"
}
# Limine's entries, one per line: <title> <what it starts, without its checksum>
limine_entries() {
    awk '
        /^[ \t]*\/+/ { t = $0; sub(/^[ \t]*\/+[+]?[ \t]*/, "", t); sub(/[ \t]+$/, "", t); next }
        tolower($0) ~ /^[ \t]*(path|kernel_path|image_path):/ { p = $0; sub(/^[^:]*:[ \t]*/, "", p); sub(/#[0-9a-fA-F]*[ \t]*$/, "", p); print t "\t" p }
    ' "$@" /dev/null
}
# the titles of Limine entries ($saved) that are gone and are not this system's own kernels
limine_lost() {
    local n f id own old=() now=()
    while IFS=$'\t' read -r n f; do
        case $f in */limine.conf) old+=("$saved/$n"); [ -f "$f" ] && now+=("$f") ;; esac
    done < "$saved/list"
    [ ${#old[@]} -gt 0 ] || return 0
    id=$(cat "$ROOT/etc/machine-id" 2>/dev/null)
    own=$(kernels | cut -d' ' -f1 | tr '\n' ' ')
    awk -F '\t' -v id="$id" -v own="$own" '
        BEGIN { k = split(own, o, " ") }
        FILENAME == ARGV[1] { P[$2]; T[$1]++; next }
        { path[++c] = $2; title[c] = $1; W[$1]++ }
        END {
            for (i = 1; i <= c; i++) {
                if (path[i] in P || W[title[i]] <= T[title[i]] + 0) continue
                if (id != "" && index(path[i], "/" id "/")) continue
                mine = 0
                for (j = 1; j <= k; j++) if (path[i] ~ ("/vmlinuz-" o[j] "$")) mine = 1
                if (!mine && !said[title[i]]++) printf "%s%s", (n++ ? ", " : ""), title[i]
            }
        }' <(limine_entries "${now[@]}") <(limine_entries "${old[@]}")
}
# after the loader's own tool ran: is every entry still there? Says what is not and fails.
# $1: how many entries there were
menu_compare() {
    local n f names bad=0
    [ -f "$saved/list" ] || return 0
    if [ "$1" -gt 0 ] && [ "$(menu_count)" = 0 ]; then
        # nothing left to start: the old files again, whatever they are
        while IFS=$'\t' read -r n f; do
            cmp -s "$saved/$n" "$f" || cp -p "$saved/$n" "$f" || bad=1
        done < "$saved/list"
        sync
        if [ $bad = 0 ]; then say fail boot_menu_restored; else say fail boot_menu_lost "*" "${saved#"$ROOT"}"; fi
        return 1
    fi
    names=$(entries_back) || { say fail boot_menu_lost "*" "${saved#"$ROOT"}"; return 1; }
    [ -n "$names" ] && say warn boot_entries_back "$names"
    # Limine's file holds checksums of the images, which may be new by now: the old file is not put
    # back, only kept
    names=$(limine_lost)
    [ -z "$names" ] || { say fail boot_menu_lost "$names" "${saved#"$ROOT"}"; return 1; }
    return 0
}
# run the loader's own tool ($@) between the two
menu_run() {
    local before r=0
    menu_save || { say fail boot_menu_failed; exit 1; }
    before=$(menu_count)
    awake "$@" || r=1
    menu_compare "$before" || exit 1
    sync
    return $r
}
# a kernel with no boot image: a menu written now would start it without one
need_images() {
    local base
    [ "$(gen)" = none ] && return 0
    while read -r base _; do
        [ "$(image_fault "$base")" = missing ] && { say fail boot_no_initramfs "$base"; return 1; }
    done < <(kernels)
    return 0
}
# after a rebuild: has every kernel its image, and ($1 = fresh) was it really made just now?
# (mkinitcpio passes over a kernel whose preset says nothing, and still reports success)
images_checked() {
    local base i fault bad=0 id
    id=$(cat "$ROOT/etc/machine-id" 2>/dev/null)
    while read -r base _; do
        fault=$(image_fault "$base")
        i=$(image_of "$base")
        if [ -z "$fault" ] && [ "${1:-}" = fresh ] && [ -e "$i" ] && ! [ "$i" -nt "$saved/start" ]; then fault=old; fi
        # Limine: the other kernels have a folder, this one has none
        if [ -z "$fault" ] && [ "$(loader)" = limine ] && [ -z "$(own_dir "$base")" ] && [ ! -e "$i" ] \
            && [ -n "$id" ] && ls "$ROOT/boot/$id"/*/initramfs* >/dev/null 2>&1; then fault=missing; fi
        [ -n "$fault" ] || continue
        [ "$fault" = missing ] && say fail boot_no_initramfs "$base"
        say fail boot_kernel_unsafe "$base"
        bad=1
    done < <(kernels)
    return $bad
}
# mkinitcpio builds only for kernels that have a preset: a missing one is made from the template,
# with the kernel it names, as mkinitcpio's own pacman hook does
presets_made() {
    local base ver p t=$ROOT/usr/share/mkinitcpio/hook.preset k
    while read -r base ver; do
        p=$ROOT/etc/mkinitcpio.d/$base.preset
        [ -e "$p" ] || [ -L "$p" ] && continue
        if [ -e "$p.pacsave" ]; then
            run mv -- "$p.pacsave" "$p" || return 1
        elif [ -f "$t" ]; then
            echo "making ${p#"$ROOT"} from the template"
            mkdir -p "${p%/*}" && sed "s|%PKGBASE%|$base|g" "$t" > "$p.andalus-new" && chmod 644 "$p.andalus-new" && mv -f "$p.andalus-new" "$p" || { rm -f "$p.andalus-new"; return 1; }
        else continue
        fi
        k=$ROOT/boot/vmlinuz-$base
        if [ ! -e "$k" ] && [ -f "$ROOT/usr/lib/modules/$ver/vmlinuz" ] && grep -qF "/boot/vmlinuz-$base" "$p"; then
            install -Dm644 "$ROOT/usr/lib/modules/$ver/vmlinuz" "$k.andalus-new" && mv -f "$k.andalus-new" "$k" || { rm -f "$k.andalus-new"; return 1; }
        fi
    done < <(kernels)
    return 0
}
# plain dracut names its images by version. True when GRUB's menu starts a kernel with an image of
# another name: that one would stay as it is
dracut_misses() {
    local base ver
    [ "$(loader)" = grub ] && ! have dracut-rebuild || return 1
    while read -r base ver; do
        [ "$(basename "$(readlink -m "$(image_of "$base")")")" = "initramfs-$ver.img" ] || return 0
    done < <(kernels)
    return 1
}

case "${1:-check}" in
    detect)
        [ -d "$ROOT/usr/lib/modules" ] || exit 3
        ;;
    check)
        l=$(loader)
        fact ts_loader "$l"
        fact ts_initramfs "$(gen)"
        fact ts_running "$(uname -r)"
        if [ ! -d "$ROOT/usr/lib/modules/$(uname -r)" ]; then say warn boot_restart_kernel; fi
        while read -r t; do
            [ -n "$t" ] || continue
            ls "$ROOT$t/" >/dev/null 2>&1
            is_mounted "$t" || say warn boot_not_mounted "$t"
        done < <(boot_mounts)
        n=0
        bare=0
        while read -r base ver; do
            [ -n "$base" ] || continue
            n=$((n + 1))
            if [ "$(gen)" != none ]; then fault=$(image_fault "$base"); else fault=; fi
            case $fault in
                missing) say fail boot_no_initramfs "$base"; offer rebuild; bare=1 ;;
                old) say warn boot_old_initramfs "$base"; offer rebuild ;;
                *) say ok boot_kernel "$base" "$ver" ;;
            esac
        done < <(kernels)
        [ $n = 0 ] && say warn boot_no_kernels
        # /boot is often for root only: then a broken image cannot be seen from here
        if [ $n -gt 0 ] && [ "$(gen)" != none ] && ! ls "$ROOT/boot/" >/dev/null 2>&1; then say info boot_unseen; offer rebuild; fi
        echo "\$ ls -l /boot"; ls -l "$ROOT/boot" 2>&1
        [ "$l" = grub ] && [ -r "$ROOT/boot/grub/grub.cfg" ] && { echo "\$ grep menuentry /boot/grub/grub.cfg"; grep -E "^menuentry|^\s*submenu" "$ROOT/boot/grub/grub.cfg" 2>&1 | cut -c1-120; }
        case $l in
            unknown) say info boot_loader_unknown ;;
            refind) say info boot_refind_auto ;;
            grub)
                v=$(grub_versions)
                [ -n "$v" ] && say info grub_older "${v% *}" "${v#* }"
                # the images first: a menu written now would start a kernel without one
                [ $bare = 1 ] || offer update-menu
                ;;
            systemd-boot) if ! sdboot_tool; then say info boot_sdboot_auto; elif [ $bare = 0 ]; then offer update-menu; fi ;;
            limine) if [ $bare = 0 ] && { have limine-update || have limine-mkinitcpio; }; then offer update-menu; fi ;;
        esac
        ;;
    rebuild)
        need_root
        miss=0
        while read -r base _; do
            [ "$(image_fault "$base")" = missing ] && miss=$((miss + 1))
        done < <(kernels)
        need_no_lock && need_power && need_boot_mounted && need_boot_space $miss || exit 1
        # Limine on CachyOS/Arch: limine-mkinitcpio-hook builds the images and the menu entries,
        # with checksums: old images could not simply be put back
        if [ "$(loader)" = limine ] && have limine-mkinitcpio; then
            menu_run limine-mkinitcpio || { say fail boot_rebuild_failed; exit 1; }
            images_checked || exit 1
            say done boot_rebuilt
            exit 0
        fi
        g=$(gen)
        [ "$g" = none ] && { say fail boot_no_generator; exit 1; }
        if [ "$g" = dracut ] && dracut_misses; then say fail boot_dracut_names; exit 1; fi
        saved=
        images_save || { r=$?; [ -n "$saved" ] && rm -rf "$saved"; [ $r = 2 ] || say fail boot_no_copy; exit 1; }
        trap images_failed HUP INT TERM
        [ "$g" != mkinitcpio ] || presets_made || images_failed
        case $g in
            mkinitcpio) awake mkinitcpio -P || images_failed ;;
            dracut)
                if have dracut-rebuild; then awake dracut-rebuild || images_failed
                else awake dracut --regenerate-all --force || images_failed
                fi
                ;;
            booster) awake "$ROOT/usr/lib/booster/regenerate_images" || images_failed ;;
        esac
        # it says it worked: were images really written, and is each one there?
        fresh=0
        while IFS= read -r f; do
            [ -s "$f" ] || images_failed
            [ "$f" -nt "$saved/start" ] && fresh=1
        done < <(boot_images)
        [ $fresh = 1 ] || images_failed
        if [ -f "$saved/list" ]; then
            while IFS=$'\t' read -r _ f; do [ -s "$f" ] || images_failed; done < "$saved/list"
        fi
        sync
        trap - HUP INT TERM
        # dracut may write elsewhere for other loaders: an image of mkinitcpio's may only lie around
        want=fresh
        [ "$g" = dracut ] && [ "$(loader)" != grub ] && want=
        # what was not made again is as it was before, so the copies are not needed
        images_checked $want || { rm -rf "$saved"; exit 1; }
        rm -rf "$saved"
        say done boot_rebuilt
        ;;
    update-menu)
        need_root
        need_no_lock || exit 1
        case $(loader) in grub|systemd-boot|limine) need_images || exit 1 ;; esac
        case $(loader) in
            grub)
                bash "$(dirname "$0")/lib/grub-menu.sh"
                r=$?
                # its own words said what went wrong
                [ $r = 0 ] || exit $r
                ;;
            systemd-boot)
                if ! sdboot_tool; then say info boot_sdboot_auto; exit 3; fi
                need_boot_mounted || exit 1
                menu_run sdboot-manage gen || { say fail boot_menu_failed; exit 1; }
                ;;
            limine)
                # these also build boot images
                need_power && need_boot_mounted && need_boot_space || exit 1
                if have limine-update; then menu_run limine-update || { say fail boot_menu_failed; exit 1; }
                elif have limine-mkinitcpio; then menu_run limine-mkinitcpio || { say fail boot_menu_failed; exit 1; }
                else say fail boot_no_menu_tool; exit 1
                fi
                images_checked || exit 1
                ;;
            # rEFInd finds the kernels in /boot by itself; nothing to write
            refind) say info boot_refind_auto; exit 3 ;;
            *) say fail boot_loader_unknown; exit 1 ;;
        esac
        say done boot_menu_updated
        ;;
    *) exit 2 ;;
esac
