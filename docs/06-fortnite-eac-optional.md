# 06 — Fortnite / Easy Anti-Cheat Linux v2 on CachyOS (Phase 3)

Primary source (read it live, it changes): **https://wiki.cachyos.org/configuration/easy_anti_cheat/**
(last updated 2026-11-26 when this was written). Also read Epic's own EAC Linux player guide if one
is published. If anything below disagrees with the live wiki, the wiki wins.

## What EAC Linux v2 checks
Game starts only if: Secure Boot **on** and the kernel signed with a key Epic trusts (CachyOS:
**CachyOS EAC CA**); TPM 2.0 with measured boot; kernel lockdown=integrity; only signed modules;
IOMMU on; kexec disabled; BPF LSM active. Check with `sudo eac-status` → every line `[ OK ]`, last
line `All checks passed`.

## CachyOS pieces
- `cachyos-settings` ≥ 1.4.4 (`eac-setup`, `eac-status`); GRUB support needs ≥ **1.4.5**.
- `linux-cachyos-eac` (separate kernel, used only for EAC), `systemd-boot-cachyos-signed`,
  `cachyos-eac-signing-key`, `sbctl`, `sbsigntools`, `tpm2-tools`, `efibootmgr`.
- Module packages if needed: `linux-cachyos-eac-nvidia-open` (Turing+), `-nvidia-580xx`, `-zfs`,
  `-r8125`. **Never** install `linux-cachyos-eac-headers`. DKMS modules do not load in the EAC entry.
- The normal kernel and normal bootloader stay the default; the EAC kernel is booted on demand with
  `sudo eac-setup boot` (one-time BootNext) or the menu entry **CachyOS (EAC)**. Never boot the EAC
  kernel from the Limine/GRUB menu entry ("Linux CachyOS Eac") — it fails the checks.

## Bootloader matrix
| Current bootloader | Support | Notes |
|---|---|---|
| systemd-boot | full | EAC entry in the same menu |
| Limine | full | separate CachyOS-signed systemd-boot firmware entry; keep `ENABLE_UKI=no` |
| rEFInd | full | needs ESP mounted at `/boot` |
| **GRUB** | **experimental**, only via `eac-setup` | reinstalls GRUB signed with the user key, copies EAC kernel to ESP, adds "CachyOS EAC (EFI BootNext)"; **no encrypted /boot**; if `GRUB_SAVEDEFAULT=true` don't pick that entry, use `sudo eac-setup boot` |

## Procedure (recommended path: `eac-setup`)
Run in **bash** (fish rejects some syntax): type `bash` first.
0. Preconditions: golden seed exists; `sudo pacman -Syu`; the Windows **BitLocker recovery key** is in
   the user's hands (Windows: `manage-bde -protectors -get C:`, or aka.ms/myrecoverykey); live USB
   ready; TPM 2.0 (AMD fTPM / Intel PTT) and IOMMU (AMD-Vi / VT-d) **Enabled** in BIOS.
1. If not already on sbctl keys: `systemctl reboot --firmware-setup` → Secure Boot **Disabled**,
   firmware in **Setup Mode** (GIGABYTE: Secure Boot → Secure Boot Mode *Custom* → *Reset to Setup
   Mode* / *Delete all Secure Boot variables*; wording varies by BIOS).
2. `sudo eac-setup` — checks TPM/IOMMU/boot manager, creates and enrolls keys **together with
   Microsoft's** (Windows keeps booting), adds CachyOS EAC CA, installs packages, signs normal kernels
   and the bootloader, creates the EAC entry. Read each prompt before answering.
3. Enable Secure Boot in firmware (`systemctl reboot --firmware-setup`). Windows must still boot.
4. `sudo eac-setup boot` → `sudo eac-status` → all OK.
5. Install Epic Games launcher / Fortnite exactly as Epic's Linux guide says (Proton-based).
   Launch, play a match, confirm no EAC error.

### Manual key enrollment note for GIGABYTE / ASUS
`sudo sbctl enroll-keys --microsoft --custom` (**without** `--firmware-builtin`). Some boards create
duplicate entries → "Secure Boot Violation". Recovery: clear all keys in firmware (back to Setup
Mode), boot CachyOS, re-run that command. Check: `sudo sbctl list-enrolled-keys` lists
`CachyOS EAC CA` in db. Never sign the EAC kernel or the CachyOS-signed systemd-boot with sbctl
(`eac-status` would report "has 2 signatures").

## Removing it again (tested with Limine)
The wiki has no uninstall section. What worked in the test VM (Limine, Secure Boot on), run in the
normal boot:
1. `sudo efibootmgr -b <NNNN> -B` — the "CachyOS EAC" firmware entry (`efibootmgr | grep "CachyOS EAC"`).
2. `sudo pacman -Rns linux-cachyos-eac systemd-boot-cachyos-signed` (plus any
   `linux-cachyos-eac-*` module packages, and `cachyos-eac-grub-hook` with GRUB). Limine's hook
   removes the kernel's copy on the ESP and its menu entry.
3. `sudo rm -rf /boot/EFI/cachyos-eac /boot/loader/entries/cachyos-eac.conf /boot/loader/loader.conf
   /usr/local/share/applications/cachyos-eac-boot.desktop` (ESP at /boot). With systemd-boot as
   the main boot manager only `loader/entries/cachyos-eac.conf` and the menu entry go.
The keys stay enrolled (harmless; the normal boot is signed and Microsoft's keys are in db), so
the system keeps starting with Secure Boot on. Running `eac-setup` again afterwards sets it all up
again ("CachyOS EAC CA is already enrolled"). The GRUB and systemd-boot variants were not tested.

## How the Andalus Center guide was tested (2026-12-21)
QEMU/KVM, OVMF with Secure Boot (`OVMF_CODE.secboot.4m.fd`, empty keys = Setup Mode), an emulated
Intel IOMMU (DMAR table), CachyOS with Limine, on a throw-away overlay of the test disk. No TPM
could be emulated (no swtpm), so `eac-setup` stops at "No TPM 2.0 found" as it should, and the
rest was run with that one check removed from a copy of the script. Verified independently: sbctl
status / list-enrolled-keys (PK, KEK, db with Microsoft's keys and CachyOS EAC CA), efivars
SecureBoot/SetupMode, efibootmgr (Boot0002 "CachyOS EAC" at the end of BootOrder), the packages,
the files on the ESP, the signatures (sbverify), Secure Boot on after the firmware visit with the
normal Limine boot still starting, `eac-setup boot` → kernel `*-cachyos-eac` with lockdown
integrity, BPF LSM, sig_enforce, kexec disabled, `eac-status` all OK except the two TPM lines; a
plain restart returns to Limine; removal as above. Windows could only be simulated (an MSR
partition, a BitLocker header, a "Windows Boot Manager" entry) to test the detection; BitLocker
asking for its key, Windows starting under the new keys and a real TPM were not tested.

## After BIOS updates / resets
Firmware may drop the "CachyOS EAC" entry or reset keys → re-run `sudo eac-setup` (keys stay in
`/var/lib/sbctl`; back that directory up to external storage — it is a secret, never commit it).

## Troubleshooting (from the wiki)
- "system is not supported" in game → fix every `[FAIL]` in `eac-status`; usually the wrong entry was booted.
- "has 2 signatures" / "also verified by Database Key" → `sudo pacman -Syu`, then `sudo eac-setup`.
- "Boot was not verified by CachyOS EAC CA" as the only failure → firmware did not record it; MSI
  boards need Image Execution Policy / Maximum Security settings. Never "restore factory keys"
  (removes the CA and the user keys).
- Normal bootloader starts instead of EAC → `efibootmgr | grep -E 'BootNext|CachyOS EAC'`, re-run `eac-setup`.

## Never
Random forum scripts, hand-installed Windows EAC DLLs in Wine prefixes, `--firmware-builtin` on
GIGABYTE/ASUS, or turning Secure Boot off/on without telling the user (BitLocker will ask for the key).
