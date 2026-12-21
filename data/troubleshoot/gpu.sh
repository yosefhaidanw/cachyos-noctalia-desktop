#!/bin/bash
# Graphics: every GPU, its kernel driver, the Vulkan drivers (64- and 32-bit, which Steam games
# need), NVIDIA's kernel module against its user-space version after a kernel or driver update.
. "$(dirname "$0")/lib.sh"

# the Vulkan packages a vendor needs: "<64-bit> <32-bit>"
vk_pkgs() {
    case $1 in
        amd) echo "vulkan-radeon lib32-vulkan-radeon" ;;
        intel) echo "vulkan-intel lib32-vulkan-intel" ;;
        nvidia)
            if pkg nvidia-utils || pkg nvidia-open || pkg nvidia-dkms || pkg nvidia-open-dkms || [ -e /sys/module/nvidia ]; then
                echo "nvidia-utils lib32-nvidia-utils"
            else
                # nouveau: Mesa's NVK
                echo "vulkan-nouveau lib32-vulkan-nouveau"
            fi
            ;;
    esac
}

missing() {
    local v p64 p32
    for v in $(gpu_vendors); do
        read -r p64 p32 < <(vk_pkgs "$v")
        [ -n "${p64:-}" ] || continue
        # an NVIDIA proprietary user space comes under another name (nvidia-utils-beta, -cachyos…)
        if [ "$p64" = nvidia-utils ] && pacman -Qq 2>/dev/null | grep -q '^nvidia-utils'; then :; else pkg "$p64" || echo "$p64"; fi
        if repo_on multilib; then
            if [ "$p32" = lib32-nvidia-utils ] && pacman -Qq 2>/dev/null | grep -q '^lib32-nvidia-utils'; then :; else pkg "$p32" || echo "$p32"; fi
        fi
    done | sort -u
}

case "${1:-check}" in
    detect)
        [ -n "$(gpus)" ] || exit 3
        ;;
    check)
        while read -r v drv slot; do
            full=$(lspci -s "$slot" 2>/dev/null | cut -d: -f3- | sed 's/^ //; s/ (rev [0-9a-f]*)$//')
            short=$(echo "$full" | sed -n 's/.*\[\([^]]*\)\][^[]*$/\1/p')
            case $v in amd) vn=AMD ;; nvidia) vn=NVIDIA ;; intel) vn=Intel ;; *) vn= ;; esac
            if [ -n "$short" ]; then name="$vn $short"; else name=$full; fi
            say ok gpu_found "${name:-$v}" "$drv"
            case $v/$drv in
                nvidia/nvidia)
                    lic=$(modinfo -F license nvidia 2>/dev/null)
                    case $lic in *GPL*) fact ts_nvidia_kind open ;; *) fact ts_nvidia_kind proprietary ;; esac
                    kv=$(cat /sys/module/nvidia/version 2>/dev/null)
                    uv=$(pacman -Q 2>/dev/null | awk '$1 ~ /^nvidia-utils/ {print $2; exit}')
                    [ -n "$kv" ] && fact ts_nvidia_module "$kv"
                    if [ -n "$kv" ] && [ -n "$uv" ] && [ "${uv%%-*}" != "$kv" ]; then say fail gpu_nvidia_mismatch "$kv" "${uv%%-*}"; fi
                    [ "$(cat /sys/module/nvidia_drm/parameters/modeset 2>/dev/null)" = N ] && say warn gpu_nvidia_modeset
                    ;;
                nvidia/nouveau) say info gpu_nouveau ;;
                nvidia/none|amd/none|intel/none) say fail gpu_no_driver "$v" ;;
                amd/radeon) say info gpu_radeon_old ;;
            esac
        done < <(gpus)
        # NVIDIA built by DKMS: a module for the running kernel?
        if have dkms && dkms status 2>/dev/null | grep -q '^nvidia'; then
            echo "\$ dkms status"; dkms status 2>&1
            dkms status 2>/dev/null | grep '^nvidia' | grep -q "$(uname -r)" || say fail gpu_dkms_missing "$(uname -r)"
        fi
        if [ ! -d "/usr/lib/modules/$(uname -r)" ]; then say warn gpu_reboot_kernel; fi
        pkg mesa && fact ts_mesa "$(pacman -Q mesa | cut -d' ' -f2 | sed 's/^[0-9]*://; s/-[0-9.]*$//')"
        if pkg amdvlk && has_gpu amd; then say warn gpu_amdvlk; fi
        m=$(missing)
        known=$(gpu_vendors | grep -cxE 'amd|nvidia|intel')
        if [ "$known" = 0 ]; then :
        elif [ -n "$m" ]; then
            say warn gpu_vk_missing "$(echo "$m" | tr '\n' ' ' | sed 's/ $//')"
            for p in $m; do item install-vulkan "$p"; done
            offer install-vulkan
        else
            say ok gpu_vk_ok
        fi
        repo_on multilib || say warn gpu_no_multilib
        if have vulkaninfo; then
            echo "\$ vulkaninfo --summary"
            timeout 15 vulkaninfo --summary 2>&1 | sed -n '/^Devices:/,$p'
            if timeout 15 vulkaninfo --summary 2>/dev/null | grep -q "deviceName"; then
                timeout 15 vulkaninfo --summary 2>/dev/null | grep -q "PHYSICAL_DEVICE_TYPE_CPU" && ! timeout 15 vulkaninfo --summary 2>/dev/null | grep -qE "PHYSICAL_DEVICE_TYPE_(DISCRETE|INTEGRATED)_GPU" && say warn gpu_vk_software
            else
                say fail gpu_vk_none
            fi
        fi
        echo "\$ ls /usr/share/vulkan/icd.d"; ls /usr/share/vulkan/icd.d 2>&1
        ;;
    *) exit 2 ;;
esac
