#!/bin/bash
# Boot: the boot loader in use (GRUB, systemd-boot, Limine, rEFInd), the installed kernels and
# their boot images, a kernel updated without a restart; rebuild the boot images and the boot menu.
. "$(dirname "$0")/lib.sh"

loader() {
    # the loader that started this boot says its name (Boot Loader Interface: systemd-boot, Limine)
    local li
    li=$(tr -d '\000' < /sys/firmware/efi/efivars/LoaderInfo-4a67b082-0a4c-41cf-b6c7-440b29bb8c4f 2>/dev/null | tr -cd '[:print:]')
    case $li in
        *systemd-boot*) echo systemd-boot; return ;;
        *[Ll]imine*) echo limine; return ;;
    esac
    if [ -f /boot/grub/grub.cfg ] || [ -d /boot/grub ]; then echo grub
    elif [ -d /boot/loader/entries ] || [ -d /efi/loader/entries ] || [ -f /boot/loader/loader.conf ] || [ -f /efi/loader/loader.conf ]; then echo systemd-boot
    elif [ -f /boot/limine.conf ] || [ -f /boot/limine/limine.conf ] || [ -f /boot/EFI/limine/limine.conf ] || pkg limine; then echo limine
    elif [ -d /boot/EFI/refind ] || pkg refind; then echo refind
    elif have bootctl && bootctl is-installed --quiet 2>/dev/null; then echo systemd-boot
    else echo unknown
    fi
}
# the initramfs generator
gen() {
    if have mkinitcpio; then echo mkinitcpio
    elif have dracut; then echo dracut
    elif [ -x /usr/lib/booster/regenerate_images ]; then echo booster
    else echo none
    fi
}
# installed kernels: "<pkgbase> <version dir>"
kernels() {
    local d
    for d in /usr/lib/modules/*/; do
        [ -f "$d/pkgbase" ] && echo "$(cat "$d/pkgbase") $(basename "$d")"
    done
}

case "${1:-check}" in
    detect)
        [ -d /usr/lib/modules ] || exit 3
        ;;
    check)
        l=$(loader)
        fact ts_loader "$l"
        fact ts_initramfs "$(gen)"
        fact ts_running "$(uname -r)"
        if [ ! -d "/usr/lib/modules/$(uname -r)" ]; then say warn boot_restart_kernel; fi
        n=0
        while read -r base ver; do
            [ -n "$base" ] || continue
            n=$((n + 1))
            if [ -r /boot ] && ls /boot >/dev/null 2>&1; then
                if [ -e "/boot/vmlinuz-$base" ] || ls /boot/*/"$base"* >/dev/null 2>&1 || ls /boot/*/*/"$base"* >/dev/null 2>&1; then
                    if [ "$(gen)" != none ] && [ ! -e "/boot/initramfs-$base.img" ] && [ "$l" = grub ]; then
                        say fail boot_no_initramfs "$base"
                        offer rebuild
                    else
                        say ok boot_kernel "$base" "$ver"
                    fi
                else
                    say info boot_kernel "$base" "$ver"
                fi
            else
                # the boot partition is only readable by root here
                say ok boot_kernel "$base" "$ver"
            fi
        done < <(kernels)
        [ $n = 0 ] && say warn boot_no_kernels
        echo "\$ ls -l /boot"; ls -l /boot 2>&1
        [ "$l" = grub ] && [ -r /boot/grub/grub.cfg ] && { echo "\$ grep menuentry /boot/grub/grub.cfg"; grep -E "^menuentry|^\s*submenu" /boot/grub/grub.cfg 2>&1 | cut -c1-120; }
        [ "$l" = unknown ] && say info boot_loader_unknown
        offer rebuild
        [ "$l" = refind ] && say info boot_refind_auto
        case $l in unknown|refind) ;; *) offer update-menu ;; esac
        ;;
    rebuild)
        need_root
        # Limine on CachyOS/Arch: limine-mkinitcpio-hook builds the images and the menu entries
        if [ "$(loader)" = limine ] && have limine-mkinitcpio; then
            run limine-mkinitcpio || { say fail boot_failed; exit 1; }
            say done boot_rebuilt
            exit 0
        fi
        case $(gen) in
            mkinitcpio) run mkinitcpio -P || { say fail boot_failed; exit 1; } ;;
            dracut)
                if have dracut-rebuild; then run dracut-rebuild || { say fail boot_failed; exit 1; }
                else run dracut --regenerate-all --force || { say fail boot_failed; exit 1; }
                fi
                ;;
            booster) run /usr/lib/booster/regenerate_images || { say fail boot_failed; exit 1; } ;;
            *) say fail boot_no_generator; exit 1 ;;
        esac
        say done boot_rebuilt
        ;;
    update-menu)
        need_root
        case $(loader) in
            grub) run grub-mkconfig -o /boot/grub/grub.cfg || { say fail boot_failed; exit 1; } ;;
            systemd-boot)
                if have sdboot-manage; then run sdboot-manage gen || { say fail boot_failed; exit 1; }
                else run bootctl update --graceful
                fi
                ;;
            limine)
                if have limine-update; then run limine-update || { say fail boot_failed; exit 1; }
                elif have limine-mkinitcpio; then run limine-mkinitcpio || { say fail boot_failed; exit 1; }
                else say fail boot_no_menu_tool; exit 1
                fi
                ;;
            # rEFInd finds the kernels in /boot by itself; nothing to write
            refind) say info boot_refind_auto; exit 3 ;;
            *) say fail boot_loader_unknown; exit 1 ;;
        esac
        say done boot_menu_updated
        ;;
    *) exit 2 ;;
esac
