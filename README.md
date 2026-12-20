# cachyos-noctalia-desktop

A reproducible, documented CachyOS desktop: **KDE Plasma 6 (Wayland) + Noctalia shell**, Windows-11
look and shortcuts, wallpaper-driven colors for the whole system, one app per role, snapshots
everywhere. Built and verified on the reference PC on 2026-12-19 (golden seed #196).

## Use it
- **With Andalus Studio (recommended):** the setup app does all of it on a fresh CachyOS:
  drivers, apps, gaming, system settings and the Andalus desktop. It shows the plan first, asks
  for the password once per run, takes a snapshot, and can undo settings. Install and use:
  [`docs/13-andalus-studio.md`](docs/13-andalus-studio.md).

  ```bash
  git clone https://github.com/yosefhaidanw/cachyos-noctalia-desktop.git
  ```

  ```bash
  cd cachyos-noctalia-desktop/packaging/arch && makepkg -si
  ```
- **With an AI on another PC:** copy this repo there and paste [`AI-PROMPT.md`](AI-PROMPT.md) into the
  AI session. It diagnoses the PC (boot menu, health), repairs it, rebuilds this desktop, verifies,
  and creates a golden-seed snapshot.
- **By hand:** follow [`docs/01-build-guide.md`](docs/01-build-guide.md) phase by phase.

## Contents
| Path | What |
|---|---|
| `AI-PROMPT.md` | complete instructions for an AI session on another PC |
| `docs/00-reference-machine.md` | hardware, disks, boot, kernels, snapshots of the reference PC |
| `docs/01-build-guide.md` | ordered, idempotent build steps with exact commands |
| `docs/02-desktop-spec.md` | the finished state in detail (bar, windows, menus, Thunar, Ghostty, apps, shortcuts) |
| `docs/03-gotchas.md` | every trap found while building it |
| `docs/04-boot-repair.md` | Linux boot entry missing from BIOS: causes and robust fix |
| `docs/05-golden-seed.md` | creating and restoring the known-good snapshot |
| `docs/06-fortnite-eac-optional.md` | Fortnite / EAC Linux v2 on CachyOS (eac-setup, bootloader matrix, GIGABYTE notes) |
| `docs/07-windows-side.md` | Windows Bluetooth + Fast Startup steps (done by the user in Windows) |
| `docs/08-dual-boot-stability.md` | Secure Boot surprises, disappearing disks, Bluetooth pairing in dual boot |
| `docs/09-andalus-desktop.md` | **Andalus Desktop** (own Rust app): slanted wallpaper carousel on Win+Alt+W, eight desktop-widget layouts on Win+Alt+L (previewed over your wallpaper), six taskbar styles on Win+Alt+B, animated wallpaper transitions, automatic changes, reviewed plugins |
| `docs/10-andalus-platform-plan.md` | **Andalus Studio 1.0** plan: one setup app for a fresh CachyOS (apps, drivers, gaming, tweaks, the Andalus desktop) |
| `docs/11-andalus-core.md` | its engine (phase 2): catalog, profiles, typed tweaks, read-only system probe, `andalus plan` dry runs |
| `docs/12-andalus-helper.md` | applying plans: the root helper (pkexec, typed and validated operations), `andalus apply / undo / history`, packaging |
| `docs/13-andalus-studio.md` | **Andalus Studio**: install (PKGBUILD), the setup wizard, the control center, undo |
| `docs/history/` | the original plan and change log, decision by decision |
| `dotfiles/` | portable config files (home-relative); some are reference-only, see restore script |
| `system/etc/keyd/default.conf` | Win tap → search |
| `packages/` | explicit native/AUR package lists, hidden launcher entries |
| `scripts/` | apply/restore/verify/report scripts (bash/python, run as the desktop user unless noted) |

## Scripts
| Script | Root? | Purpose |
|---|---|---|
| `system-report.sh` | sudo recommended | read-only diagnosis report |
| `restore-dotfiles.sh` | no | copy portable dotfiles (with backup), enable Noctalia user service |
| `apply-kde-settings.sh` | no | KDE/KWin/Darkly/Klassy/input settings, key by key |
| `apply-shortcuts.py` | no | Windows-style global shortcuts via kglobalaccel D-Bus |
| `apply-desktop-menu.sh` | no | clean desktop right-click menu (restarts plasmashell) |
| `hide-launcher-entries.sh` | no | NoDisplay overrides for launcher noise |
| `set-default-apps.sh` | no | MIME defaults, one app per role |
| `apply-brave.sh` | sudo (policy file) | Brave: hardened policies, Aggressive Shields, extensions, WhatsApp app (Brave closed) |
| `apply-icon-overrides.sh` | no | Windows 11 Explorer / Fluent icons layered on klassy-dark |
| `download-wallpapers.sh` | no | 15-category wallpaper library (~1.4 GB): dharmx/walls + aesthetic-wallpapers, reviewed, plus 44 freely licensed extras (Andalus, Space, …; `data/wallpapers/extra-sources.tsv`, credits in `~/Pictures/Wallpapers/CREDITS.txt`) |
| `verify.sh` | no | read-only pass/fail checklist of the finished desktop |
| `install-andalus-desktop.sh` | no | build + install Andalus Desktop (`apps/andalus-desktop`), the 8 layouts and their overlays, the taskbar previews, plugins, the wallpaper index |
| `capture-layout-previews.py` | no | re-capture each layout as a transparent overlay (after editing a layout / other monitor) |

## Third-party sources
Noctalia (noctalia-dev/noctalia), Darkly, Klassy, kde-material-you-colors, Win11 icon theme
(yeyushengfan258, GPL-3.0), wallpapers from dharmx/walls and D3Ext/aesthetic-wallpapers (MIT),
Caelestia Thunar CSS (adapted), Fluent icon theme (vinceliuice, GPL-3.0). Noctalia plugins used by the desktop
layouts (ClearClock by nirusaki, Mond by styrish, Quran Widget by mezoahmedii, Process Monitor by
yahya637) are downloaded by Noctalia, not stored here.
Their licenses apply to their content.
Bundled here unmodified, each with its licence file: the fonts Smooch (The Smooch Project Authors), FN Octahedron
(Fox Nóvak) and Poppins (Indian Type Foundry), all SIL OFL 1.1; the Andalus lock screen is KDE's lock screen QML
(plasma-desktop 6.8.4, GPL-2.0+/LGPL-2.0+, SPDX headers kept) with two visual edits.

No passwords, keys, tokens or account data are stored here.
