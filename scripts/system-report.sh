#!/usr/bin/env bash
# READ-ONLY health/boot report. Changes nothing. Run with sudo for full output:
#   sudo bash scripts/system-report.sh > ~/system-report.txt 2>&1
s() { echo; echo "===== $* ====="; }
s OS;            cat /etc/os-release | head -4; uname -a; uptime
s HARDWARE;      cat /sys/class/dmi/id/{sys_vendor,board_vendor,board_name,bios_version,bios_date} 2>/dev/null; lscpu | grep -E "Model name|^CPU\(s\)"; free -h; lspci -nnk | grep -A3 -E "VGA|3D|Network|Ethernet|Audio|USB controller" | head -60; lsusb
s FIRMWARE/BOOT; [ -d /sys/firmware/efi ] && echo "UEFI mode" || echo "LEGACY BIOS mode"; mokutil --sb-state 2>/dev/null; bootctl status 2>/dev/null | head -30; efibootmgr -v 2>/dev/null
s ESP;           findmnt -no SOURCE,TARGET,FSTYPE /boot /boot/efi /efi 2>/dev/null; for d in /boot/efi /efi /boot; do [ -d "$d/EFI" ] && { echo "$d/EFI:"; find "$d/EFI" -maxdepth 2 -iname "*.efi" | sort; }; done
s BOOTLOADER;    pacman -Q grub limine refind systemd 2>/dev/null; grep -vE "^#|^$" /etc/default/grub 2>/dev/null; ls /boot; cat /boot/limine.conf /boot/limine/limine.conf 2>/dev/null | head -40
s DISKS;         lsblk -o NAME,SIZE,FSTYPE,LABEL,PARTLABEL,PARTTYPENAME,UUID,MOUNTPOINTS; cat /etc/fstab
s BTRFS/SNAPPER; btrfs subvolume list / 2>/dev/null | head -30; snapper -c root list 2>/dev/null | tail -15; pacman -Q snapper snap-pac grub-btrfs btrfs-assistant limine-snapper-sync 2>/dev/null
s SMART;         for d in /dev/nvme?n1 /dev/sd?; do [ -e "$d" ] && { echo "--$d"; smartctl -H -A "$d" 2>/dev/null | grep -iE "result|Percentage Used|Media and Data|Critical Warning|Reallocated|Pending|Temperature" ; }; done
s SERVICES;      systemctl --failed --no-legend; systemctl --user --failed --no-legend 2>/dev/null
s ERRORS;        journalctl -b -p 3 --no-pager | tail -60
s PREV-BOOT;     journalctl -b -1 -p 3 --no-pager 2>/dev/null | tail -30
s KERNEL;        pacman -Q | grep -E "^linux-cachyos|^linux |^linux-lts|nvidia|mesa |vulkan-radeon|amd-ucode|intel-ucode"; cat /proc/cmdline
s NETWORK/BT;    nmcli -t device 2>/dev/null; rfkill list; systemctl is-active bluetooth NetworkManager; bluetoothctl show 2>/dev/null | head -12
s AUDIO;         systemctl --user is-active pipewire wireplumber 2>/dev/null; wpctl status 2>/dev/null | head -40
s DESKTOP;       echo "$XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP"; plasmashell --version 2>/dev/null; kwin_wayland --version 2>/dev/null
s PACKAGES;      pacman -Qqen | wc -l; pacman -Qqem; pacman -Qdtq | head -40
s WINDOWS-SIDE;  for p in $(lsblk -rno PATH,FSTYPE | awk '$2=="ntfs"{print $1}'); do echo "$p"; ntfsinfo -m "$p" 2>/dev/null | grep -i "Volume Flags"; done; echo "(hibernated/dirty NTFS = Windows Fast Startup is ON)"
s PACMAN-LOG;    grep -E "\[ALPM\] (installed|removed|upgraded)" /var/log/pacman.log | tail -40
