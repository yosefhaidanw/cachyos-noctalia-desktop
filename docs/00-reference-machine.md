# 00 — Reference machine ("AndalusPC", golden seed 2026-12-19)

This is the machine the desktop was built and verified on. Use it as the **target state**, but
never copy hardware-specific values blindly onto another PC (monitor connector names, disk UUIDs,
partition layout, GPU tuning).

## Hardware
| Part | Model |
|---|---|
| Board | GIGABYTE B850 AORUS ELITE WIFI7 |
| CPU | AMD Ryzen 7 9800X3D (8C/16T) |
| GPU | AMD Radeon RX 9070 XT (RDNA4, Mesa / RADV) |
| RAM | 48 GB (46.6 GiB usable), zram swap 46.7 GB |
| Monitor | Xiaomi "Mi Monitor" 27", 2560×1440 @ **180 Hz**, connector DP-3, **HDR on**, SDR brightness 1200, max luminance 1250, wide color gamut on, VRR Automatic, scale 100 % |
| Keyboard + mouse | UGREEN 2.4 GHz slim combo (USB 2b89:3632) + Logitech G502 X LIGHTSPEED |
| Audio | HyperX Cloud III (USB) |
| Wi-Fi/BT | Onboard Realtek (BT 0bda:8922), Wi-Fi 7 |

## Disks and boot
| Disk | Partition | Use |
|---|---|---|
| nvme1n1 (1 TB) | p1 300 MB vfat `EFI_BOOT` | **Windows** ESP |
| | p2 931 GB NTFS "Win 11 Pro x64" | Windows 11 (never touched from Linux) |
| nvme0n1 (1 TB) | p1 512 MB vfat → `/boot/efi` | **Linux** ESP (GRUB) |
| | p2 883 GB btrfs | `/` with subvolumes `@ @home @root @srv @cache @tmp @log`, `noatime,compress=zstd` |
| | p3 70 GB NTFS `SHARED` → `/mnt/shared` | shared data (`ntfs3`, `nofail,uid=1000,gid=1000,umask=000,windows_names`) |

- Firmware: UEFI, **Secure Boot disabled**, TPM 2.0 present.
- Bootloader: **GRUB 2.16** (CachyOS theme), `GRUB_TIMEOUT=5`, `GRUB_TIMEOUT_STYLE=menu`,
  `GRUB_DISABLE_OS_PROBER=false` (Windows appears in the GRUB menu),
  cmdline `nowatchdog nvme_load=YES splash loglevel=3`.
- Kernels: `linux-cachyos` (7.3.x) + `linux-cachyos-lts` (fallback). `amd-ucode`.
- NVRAM today: `Boot0001 "UEFI OS" → \EFI\BOOT\BOOTX64.EFI` (GRUB at the removable fallback
  path) is first, `Boot0000 Windows Boot Manager` second. The named "CachyOS/GRUB" entry had
  already been lost once — this is the known GIGABYTE NVRAM issue described in `04-boot-repair.md`.
- Snapshots: snapper (`root` config) + snap-pac (pre/post on every pacman transaction) +
  grub-btrfs (snapshots bootable from GRUB) + btrfs-assistant (GUI).
  Golden seed = **snapshot #196** (`important=yes`, no cleanup algorithm).

## Software baseline
- CachyOS (rolling, Arch-based), KDE Plasma **6.8.4** on **Wayland**, KWin 6.8.4.
- Shell on top of Plasma: **Noctalia 5.8.0** (native C++ layer-shell shell, package `noctalia`).
- User login shell: **fish 4.9** (+ starship prompt). Locale en_US.UTF-8, keyboard layouts `us,ara`.
- Package lists: `packages/native-explicit.txt` (244), `packages/foreign-aur.txt` (12).
