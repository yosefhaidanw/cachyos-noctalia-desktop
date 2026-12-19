# 08 — Dual-boot stability: Secure Boot surprises, disappearing disks, Bluetooth

Symptoms reported on the second PC: Secure Boot turns on "by itself", a disk sometimes disappears
after switching Linux ⇄ Windows, Bluetooth breaks, boot entries vanish. These usually share a few
root causes. Diagnose each before fixing.

## 1. Secure Boot turning on unexpectedly
Likely causes (confirm, don't assume):
- **BIOS update / CMOS reset / "Load optimized defaults"**: many 2025-2026 boards default to Secure
  Boot **Enabled** with factory keys → unsigned Linux bootloader refuses to start ("Secure Boot
  Violation") or the firmware hides it, looking like "Linux disappeared".
- A previous **EAC attempt** (`eac-setup` / sbctl) enrolled keys and enabled it.
- Windows 11 / anti-cheat installers prompting the user to enable it.
Evidence: `mokutil --sb-state`, `sudo sbctl status` (Setup Mode, owner GUID, vendor keys),
`sudo sbctl list-enrolled-keys`, `ls /var/lib/sbctl`, `bootctl status`, `journalctl -k -b | grep -i secureboot`,
`grep -iE "sbctl|eac|signing" /var/log/pacman.log`.
Fix direction: decide one consistent target state with the user. Since Phase 3 needs Secure Boot ON
with sbctl keys + Microsoft keys, the end state is: **Secure Boot ON, user keys + Microsoft + CachyOS
EAC CA, every Linux boot binary signed** — then it no longer matters if firmware turns it on.

## 2. Disk disappearing after switching OS
- **Windows Fast Startup / hibernation**: Windows leaves NTFS volumes hibernated; Linux (ntfs3)
  refuses to mount them or mounts read-only; an fstab entry without `nofail` can drop boot into
  emergency mode. Evidence: `journalctl -b -p 4 | grep -iE "ntfs|hibern|dirty"`, `sudo ntfsinfo`
  or mount errors. Fix: user turns Fast Startup off (docs/07); fstab entries for NTFS get
  `nofail,x-systemd.device-timeout=10s`; use UUIDs.
- **NVMe in RAID / Intel VMD / AMD RAID mode** after a BIOS reset: Linux can't see the NVMe.
  Evidence: `lsblk` lacks the disk, `lspci | grep -iE "raid|vmd"`. Fix: BIOS storage mode AHCI/NVMe
  — **only after confirming Windows was installed in that mode** (switching breaks Windows boot).
- **NVMe power states / ASPM**: drive drops under load ("nvme … controller is down"). Evidence:
  `journalctl -k | grep -i nvme`, `sudo smartctl -a /dev/nvme0`. Fix: firmware update of the SSD,
  or `nvme_core.default_ps_max_latency_us=0` as a tested kernel parameter.
- Cable / M.2 slot sharing with SATA ports (motherboard manual) for SATA disks.

## 3. Bluetooth
- **Pairing keys**: both OSes use the same adapter MAC; pairing in one OS invalidates the key in the
  other → devices "connect then drop". Fix options: pair in Linux first, then Windows, then copy the
  Windows key into Linux (Windows→Linux is the safer direction), using `chntpw` on the Windows
  `SYSTEM` hive **read-only**, or re-pair on each switch. Tools: bt-dualboot (several forks — read the
  code first), bt-keys-sync. Never write to the Windows registry from Linux.
- **Fast Startup** keeps the Wi-Fi/BT combo chip in a stale state → off; full power cycle (PSU off 30 s).
- Linux side: `rfkill list`, `systemctl status bluetooth`, `journalctl -b -u bluetooth`,
  `dmesg | grep -iE "bluetooth|btusb|firmware"`, `bluetoothctl show`. Missing firmware → `linux-firmware`.
- Windows side: docs/07.

## 4. Boot entries disappearing
See docs/04 (named entry + removable fallback + boot order). With Secure Boot ON, the fallback
loader must be **signed** too (`sbctl sign -s` for GRUB/Limine; `eac-setup` handles its own files).

## Order of fixes
1. Read-only evidence for all four → one report.
2. Windows-side by the user (Fast Startup off, BT driver, EAC/Epic uninstall if broken, BitLocker key saved).
3. Storage mode / fstab `nofail` → reboot test both OSes.
4. Bootloader repair (docs/04) with Secure Boot **off** first; confirm both OSes boot.
5. Bluetooth pairing strategy.
6. Phase 3 turns Secure Boot on properly (docs/06).
