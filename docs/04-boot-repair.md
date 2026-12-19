# 04 — Boot menu repair (Linux entry missing, BIOS shows only "Windows Boot Manager")

## What is happening
UEFI firmware boots whatever is listed in NVRAM (`efibootmgr`). Linux installs add an entry such as
"CachyOS"/"GRUB"/"Limine" pointing at a `.efi` file on an ESP. That entry disappears when:
1. **Firmware update or CMOS/BIOS reset** — GIGABYTE (B650/B850/Z790 AORUS reports) and other OEMs wipe
   or rebuild NVRAM entries; some boards drop non-Windows entries even after booting Windows.
2. **Windows** (feature updates, some anti-cheat/driver installers, `bcdboot`) re-registers Windows
   Boot Manager first and may remove unknown entries.
3. The board only re-creates entries it can *discover*: Windows (`\EFI\Microsoft\Boot\bootmgfw.efi`)
   and the **removable fallback** `\EFI\BOOT\BOOTX64.EFI`. A Linux loader that exists only at
   `\EFI\cachyos\grubx64.efi` (or `\EFI\Limine\…`) becomes invisible.
4. Less often: the Linux ESP is on a disk the firmware boots in a different mode, or the loader file
   itself is missing/corrupt (ESP not mounted during a bootloader update).

The reference machine shows the same history: today it boots through `Boot0001 "UEFI OS" →
\EFI\BOOT\BOOTX64.EFI`, i.e. the fallback copy saved it after its named entry vanished.

## Robust fix (both layers, so the next wipe is harmless)
Named NVRAM entry **plus** a fallback copy at `\EFI\BOOT\BOOTX64.EFI` on the **Linux** ESP.
Never write to the Windows ESP.

### Step 0 — Diagnose (read-only)
```bash
[ -d /sys/firmware/efi ] && echo UEFI || echo "LEGACY (stop: reinstall in UEFI mode is a separate job)"
sudo efibootmgr -v
lsblk -o NAME,SIZE,FSTYPE,PARTTYPENAME,LABEL,MOUNTPOINTS
findmnt /boot /boot/efi /efi
pacman -Q grub limine refind 2>/dev/null
sudo find /boot /boot/efi /efi -maxdepth 4 -iname "*.efi" 2>/dev/null
```
Identify: which bootloader CachyOS uses (CachyOS installs GRUB, Limine, systemd-boot or rEFInd),
which ESP is Linux's (the one mounted at /boot or /boot/efi), whether the loader file exists.

### Step 1 — Snapshot
`sudo snapper -c root create -d "before boot repair" --print-number`

### Step 2a — GRUB (reference machine uses GRUB, ESP at /boot/efi)
```bash
sudo grub-install --target=x86_64-efi --efi-directory=/boot/efi --bootloader-id=cachyos --recheck
sudo grub-install --target=x86_64-efi --efi-directory=/boot/efi --removable      # fallback copy
sudo sed -i 's/^#\?GRUB_DISABLE_OS_PROBER=.*/GRUB_DISABLE_OS_PROBER=false/' /etc/default/grub
sudo grub-mkconfig -o /boot/grub/grub.cfg     # os-prober adds "Windows Boot Manager" to the GRUB menu
```
(If the ESP is mounted at `/boot` or `/efi`, use that path in `--efi-directory`.)

**Shared-ESP caution:** if Linux and Windows share **one** ESP (single-disk installs), check
`<ESP>/EFI/BOOT/BOOTX64.EFI` first. If it exists and belongs to Windows
(`strings BOOTX64.EFI | grep -i microsoft`), **do not** run the `--removable` command — rely on the
named entry and boot order only, and tell the user.

### Step 2b — Limine
```bash
sudo limine-install 2>/dev/null || true          # CachyOS helper if present
# otherwise copy BOOTX64.EFI from /usr/share/limine/ to <ESP>/EFI/Limine/ and <ESP>/EFI/BOOT/
sudo efibootmgr --create --disk /dev/nvmeXn1 --part N --label "CachyOS (Limine)" --loader '\EFI\Limine\BOOTX64.EFI'
```
### Step 2c — systemd-boot
```bash
sudo bootctl install          # installs to the ESP, creates the NVRAM entry and \EFI\BOOT\BOOTX64.EFI
```

### Step 3 — Boot order (Linux first, Windows reachable from the Linux menu)
```bash
sudo efibootmgr                         # read the numbers
sudo efibootmgr -o XXXX,YYYY            # XXXX = Linux entry, YYYY = Windows Boot Manager
```
Do **not** delete or disable "Windows Boot Manager".

### Step 4 — Firmware settings (user does this in BIOS; the AI explains)
- Boot mode UEFI only (CSM **disabled**). Fast Boot in BIOS: off while testing.
- Boot Option #1 = the Linux entry (or "UEFI OS" on the Linux disk).
- Windows: **Fast Startup off** (Control Panel → Power Options → "Choose what the power buttons do"),
  and `powercfg /h off` if hibernation is not needed. Fast Startup keeps NTFS and devices (incl.
  Bluetooth) locked and is a frequent cause of dual-boot weirdness.

### Step 5 — Verify
Reboot → GRUB/Limine menu shows CachyOS, snapshots (grub-btrfs) and Windows. `sudo efibootmgr -v`
shows the named Linux entry first. Repeat after the next BIOS update; if it vanishes again, the
fallback copy still boots Linux.

### If Linux does not boot at all
Boot the CachyOS live USB → mount the btrfs root (`subvol=@`) at /mnt and the Linux ESP at
/mnt/boot/efi (or /mnt/boot) → `arch-chroot /mnt` → run Step 2 → exit → reboot.

Sources: Arch forum reports of GIGABYTE B650 AORUS / Z790 AORUS boards dropping GRUB entries
(bbs.archlinux.org topics 303972, 310966), Manjaro "Gigabyte BIOS update killed Grub", and the
`--removable` fallback advice from the same threads.
