# 06 — Fortnite / Easy Anti-Cheat on Linux (OPTIONAL, high-impact — ask the user first)

Status checked 2026-12-19:
- Epic opened a **Fortnite Linux beta on 2 Dec 2026** (Windows build via Proton + Epic Games Launcher)
  using **Easy Anti-Cheat for Linux v2**: no kernel module; uses mainline kernel security features,
  eBPF and a service that runs only while the game runs. Epic says it tested Bazzite, **CachyOS**,
  Fedora, Omarchy and Ubuntu. SteamOS/Steam Deck are not supported yet.
- Reported requirements: **Secure Boot on with keys EAC recognises**, **Measured Boot**, **TPM 2.0**,
  **signed kernel and signed modules**, IOMMU on, kernel lockdown (integrity), kexec disabled,
  BPF LSM enabled. Reports say recognised keys include those of Ubuntu, Fedora, Universal Blue and
  Debian — a self-enrolled (sbctl) key may **not** be accepted.
- Epic publishes a player guide with per-distro steps. **Read Epic's official EAC Linux player guide
  first and follow it, not this summary.**

## Why this is optional and risky
Enabling Secure Boot with custom keys, signing kernels/modules (incl. any DKMS module), lockdown and
disabling kexec changes how the machine boots. Done wrong it makes Linux unbootable or breaks
Windows' Secure Boot state, BitLocker recovery, or other anti-cheats on Windows.

## Procedure for the AI (only with explicit user approval, after the golden seed exists)
1. Check prerequisites read-only: `mokutil --sb-state`, `bootctl status`, TPM (`ls /dev/tpm*`),
   IOMMU (`dmesg | grep -i iommu`), `cat /sys/kernel/security/lsm`, `cat /sys/kernel/security/lockdown`.
2. Fetch Epic's current guide; list exactly what must change on *this* machine; show the user the
   list, the risks and the rollback; wait for "yes".
3. Snapshot; keep a CachyOS live USB at hand; make sure the user knows their BitLocker recovery key
   if Windows uses BitLocker.
4. Apply the guide's steps; verify both Linux and Windows still boot.
5. Install Epic via **Heroic Games Launcher** (or the method Epic's guide names) — not random scripts.

## Do NOT
- Install Windows EAC components or "EAC fixes" from forums inside Wine prefixes by hand.
- Disable Secure Boot again on Windows' side to "fix" something without telling the user.
