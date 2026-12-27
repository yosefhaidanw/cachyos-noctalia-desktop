# cachyos-noctalia-desktop

A reproducible, documented CachyOS desktop: **KDE Plasma 6 (Wayland) + Noctalia shell**, Windows-11
look and shortcuts, wallpaper-driven colors for the whole system, one app per role, snapshots
everywhere. Built and verified on the reference PC on 2026-12-19 (golden seed #196).

## The two apps

This repo has two apps of its own (Rust, GTK 4). They are built from one PKGBUILD and ship as two
packages, so you can install either one alone or both.

| App | Package | What it does | Guide |
|---|---|---|---|
| **Andalus Center** (مركز أندلس) | `andalus-center` | Sets up a fresh CachyOS or Arch in one go: drivers, apps, gaming, system settings and, if you want, the Andalus desktop. A setup wizard first, a control center afterwards (apps, tweaks, desktop look with presets — Andalus, Windows-like, macOS-like, KDE defaults — previews, the login screen, save / load a look, history with undo, profiles, packs from the community ([`docs/17`](docs/17-packs.md)), the Fortnite / Easy Anti-Cheat guide). English and Arabic. Also brings the `andalus` command line and the root helper | [`docs/13`](docs/13-andalus-center.md) |
| **Andalus Studio** (استوديو أندلس) | `andalus-studio` | Wallpapers, desktop layouts and taskbars for KDE Plasma + Noctalia: a slanted wallpaper carousel (Win+Alt+W), eight desktop layouts (Win+Alt+L), six taskbar styles (Win+Alt+B), animated wallpaper transitions, automatic changes. Works without Andalus Center | [`docs/09`](docs/09-andalus-desktop.md) |

The Andalus desktop that Andalus Center sets up uses Andalus Studio, so install both for the full
desktop. Names before 0.6: the setup app was called "Andalus Studio" (package `andalus-studio`
0.5.0) and the wallpaper app "Andalus Desktop". Upgrading from 0.5:
[docs/13 → Upgrade from 0.5](docs/13-andalus-center.md#upgrade-from-05).

### Install with one command

On CachyOS (or another Arch-based system), open a terminal and run, as your normal user:

```bash
curl -fsSL https://raw.githubusercontent.com/yosefhaidanw/cachyos-noctalia-desktop/main/install.sh | bash
```

It downloads the latest release, checks it against `SHA256SUMS`, installs both packages with
pacman (it asks for your password once) and opens Andalus Center, which guides you through the
rest. Run the same command again to update. Read it first: [`install.sh`](install.sh).

### Install from a release

Download the package files (do not unpack them) from the
[Releases](https://github.com/yosefhaidanw/cachyos-noctalia-desktop/releases) page, then install
one or both in a single command:

```bash
sudo pacman -U andalus-center-*.pkg.tar.zst andalus-studio-*.pkg.tar.zst
```

(Release 0.5.0 has a single package, `andalus-studio`, which was the setup app.)

### Build from source

You need `base-devel` and `git` (CachyOS has both). `makepkg` compiles the apps (a few minutes) and
runs the tests.

```bash
git clone https://github.com/yosefhaidanw/cachyos-noctalia-desktop.git
```

Both apps:

```bash
cd cachyos-noctalia-desktop/packaging/arch && makepkg -si
```

Only one of them: build without installing, then install the one you want (here Andalus Studio):

```bash
cd cachyos-noctalia-desktop/packaging/arch && makepkg -s
```

```bash
sudo pacman -U andalus-studio-*.pkg.tar.zst
```

The PKGBUILD builds from GitHub. To build your local checkout instead, add
`ANDALUS_SRC="git+file:///path/to/the/clone"` before `makepkg`.

The packages run on any x86-64 CPU from about 2009 on (`x86-64-v2`), so you can share them. A
package only for your own PC can use all of its CPU: `ANDALUS_CPU=native makepkg -si`.

### Screenshots

Andalus Studio's eight desktop layouts and six taskbars:

![The eight desktop layouts](docs/images/layouts/overview.jpg)

![The six taskbars](docs/images/bars/overview.jpg)

## Use it
- **With Andalus Center (recommended):** the setup app does all of it on a fresh CachyOS:
  drivers, apps, gaming, system settings and the Andalus desktop. It shows the plan first, asks
  for the password once per run, takes a snapshot, and can undo settings. Install it as above;
  how to use it: [`docs/13-andalus-center.md`](docs/13-andalus-center.md).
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
| `docs/09-andalus-desktop.md` | **Andalus Studio** (own Rust app, package `andalus-studio`): slanted wallpaper carousel on Win+Alt+W, eight desktop-widget layouts on Win+Alt+L (previewed over your wallpaper), six taskbar styles on Win+Alt+B, animated wallpaper transitions, automatic changes, reviewed plugins, standalone install |
| `docs/10-andalus-platform-plan.md` | the plan behind **Andalus Center**: one setup app for a fresh CachyOS (apps, drivers, gaming, tweaks, the Andalus desktop), phases and what 0.6 changed |
| `docs/11-andalus-core.md` | its engine: catalog, app roles and default apps, profiles, typed tweaks, translations (`data/i18n/ar`), read-only system probe, `andalus plan` dry runs |
| `docs/12-andalus-helper.md` | applying plans: the root helper (pkexec, typed and validated operations), `andalus apply / undo / history`, packaging |
| `docs/13-andalus-center.md` | **Andalus Center**: install (release or PKGBUILD), upgrade from 0.5, the setup wizard, the control center, undo |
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
| `install-andalus-desktop.sh` | no | build + install Andalus Studio (`apps/andalus-desktop`), the 8 layouts and their overlays, the taskbar previews, plugins, the wallpaper index |
| `capture-layout-previews.py` | no | re-capture each layout as a transparent overlay (after editing a layout / other monitor) |

## Third-party sources
Noctalia (noctalia-dev/noctalia), Darkly, Klassy, kde-material-you-colors, Win11 icon theme
(yeyushengfan258, GPL-3.0), wallpapers from dharmx/walls and D3Ext/aesthetic-wallpapers (MIT),
Caelestia Thunar CSS (adapted), Fluent icon theme (vinceliuice, GPL-3.0). Noctalia plugins used by the desktop
layouts (ClearClock by nirusaki, Mond by styrish, Quran Widget by mezoahmedii, Process Monitor by
yahya637) are downloaded by Noctalia, not stored here.
Andalus Center's interface font, IBM Plex (Sans, Sans Arabic, Serif, Mono; SIL OFL 1.1), comes from the
`ttf-ibm-plex` package and is not stored here.
What Andalus Center says about anti-cheat comes from AreWeAntiCheatYet (© 2021 Starz0r, Curve; MIT), downloaded on
request and not stored here.
Their licenses apply to their content.
Bundled here unmodified, each with its licence file: the fonts Smooch (The Smooch Project Authors), FN Octahedron
(Fox Nóvak) and Poppins (Indian Type Foundry), all SIL OFL 1.1; 35 fonts
to choose for widgets, from Google Fonts (`apps/andalus-desktop/data/fonts`, SIL OFL 1.1, Permanent Marker
Apache 2.0); the Andalus lock screen is KDE's lock screen QML
(plasma-desktop 6.8.4, GPL-2.0+/LGPL-2.0+, SPDX headers kept) with two visual edits.

No passwords, keys, tokens or account data are stored here.
