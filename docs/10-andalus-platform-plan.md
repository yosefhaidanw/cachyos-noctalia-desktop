# Andalus Studio 1.0 — plan: from wallpaper app to the one setup app

Status: **approved; phases 0–5 done** (2026-12-21; phase 3's live root install is verified in the phase 6 VM). Target: Arch-based distros, first CachyOS. Debian later.

## 1. Goal

After a fresh CachyOS install, the user installs **one** app, Andalus Studio, and it brings the PC
to the state of the reference machine (docs/00): updated, right drivers, gaming stack, the chosen
apps (old defaults replaced and removed), Brave debloated, system tweaks, and — optional — the
complete Andalus desktop (KDE Plasma + Noctalia, themes, shortcuts, layouts, wallpapers, taskbars).
Afterwards it stays as a control center: apps, updates, drivers, tweaks, maintenance, snapshots.

It does **not** reimplement distro tooling. Drivers go through `chwd`, kernels through the CachyOS
kernel manager, updates through `pacman`/`paru`. Andalus decides *what* and drives those tools.

## 2. Names

| Name | What | Today |
|---|---|---|
| **Andalus Studio** | the umbrella app: setup wizard + control center | new |
| **Andalus Desktop** | the desktop app: wallpapers, layouts, **taskbars** (Win+Alt+W / Win+Alt+L / new Win+Alt+B) | today's "Andalus Studio" |
| `andalus` | command line for both (`andalus apply profile.toml --dry-run`, `andalus desktop layout set …`) | new |

Done in phase 0: the installer and `apply-shortcuts.py` move shortcuts, unit, launchers, data and
Noctalia's bar buttons from `andalus-studio` to `andalus-desktop`.

## 3. What we learned (research, 2026-12-21)

- **CachyOS Hello** (Rust, GTK3) runs root work through `pkexec rootshell.sh` = a generic root shell
  with interpolated strings → avoid. Good: unprivileged reads with the `alpm` crate, `chwd` for
  hardware, handing kernels/apps to dedicated tools, a "fixes" list (db.lck, keyring, mirrors…).
- **CachyOS PackageInstaller**: the best model — a restricted helper started with pkexec, fixed
  verbs, validated package names, no shell, one polkit action per verb (`auth_admin_keep`).
- **Chris Titus WinUtil / linutil**: catalog = data file, one entry per app with an id per backend;
  tweaks declarative with the *original value* recorded (free undo), scripts only as an escape hatch
  with an undo script; presets = lists of ids; preconditions hide what cannot apply; risk badges
  (install, kernel, disk, systemd, removal…).
- **Omarchy**: idempotent helpers (`--needed`, verify with `pacman -Q`), a snapshot before every
  update, timestamped **migrations** with done/skipped markers, logs of every run, drop-ins instead
  of editing main config files.
- **Garuda Setup Assistant**: a resumable state machine; it updates itself first and relaunches.
- **Manjaro Application Utility**: the catalog can be refreshed from the repo without a new release.
- **UniGetUI / winget configure**: export/import of a profile, per-item progress and history,
  keep going after one failure and report each unit, show the plan before applying.
- **cosmic-initial-setup**: wizard pages with live previews (appearance, layout, launcher).
- Never: GUI as root, `pkexec bash -c "…"`, `curl | sh`, `pacman -Sy` without `-u` (partial
  upgrades), PackageKit as the backend on Arch, silent removals, success by scraping a terminal.

## 4. Architecture

```
apps/andalus-studio/        GTK4 + libadwaita: wizard + control center (runs as the user)
apps/andalus-desktop/       today's app, renamed; + Taskbars tab
crates/andalus-core/        catalog, presets, tweaks, plan, backends, state, logs, snapshots
crates/andalus-helper/      root helper (pkexec): executes a validated Plan, streams JSON progress
data/                       catalog/*.toml presets/*.toml tweaks/*.toml desktop/ bars/ migrations/
packaging/                  PKGBUILDs, polkit policy, systemd units
```

- **Unprivileged by default.** The GUI and the CLI run as the user. Reads use pacman's local database directly (installed?
  version? repo?), `chwd --list`, `systemctl is-enabled`, files.
- **One root helper**, `andalus-helper`, started through `pkexec` with its own polkit actions. Input:
  a typed JSON Plan on stdin. It re-validates everything: package names (regex), ids that exist in
  the root-owned data under `/usr/share/andalus`, typed actions only — pacman install/remove/upgrade,
  `chwd -a`, systemctl enable/disable/mask, writing drop-ins in allow-listed directories
  (`/etc/sysctl.d`, `/etc/modprobe.d`, `/etc/keyd`, `/etc/brave/policies/managed`, `/etc/ufw/applications.d`…),
  `ufw` rules, `snapper create`. Never a shell string, never a script from a user-writable place.
  One authentication per run (`auth_admin_keep`). Output: JSON lines (step, progress, log, result).
- **Backends** behind one trait (`installed / resolve / plan / execute`): pacman (official + cachyos),
  paru for AUR (as the user, PKGBUILD shown on first install), flatpak. Chosen from
  `/etc/os-release`. Later: apt.
- **Plan → review → apply.** Every selection becomes a Plan: packages to install/remove, services,
  files (with diffs), user settings. The review page shows it; the CLI prints it with `--dry-run`.
- **Idempotent.** Each action has `check()`; already in the wanted state → skipped. Running Andalus
  on the reference machine must produce an empty plan (that is our main regression test).
- **Safety.** A snapper snapshot before each apply (snap-pac adds pre/post around pacman); a full
  `-Syu` before the first install; logs per run in `~/.local/state/andalus/runs/`; history page;
  original values recorded for undo; keep going after a failed item and report it.
- **User-side tasks** (KDE settings, shortcuts, Noctalia, dotfiles) run as the user, in the session
  (D-Bus). Today's scripts become tasks first (shipped read-only in `/usr/share/andalus/tasks/`),
  then are converted one by one into typed actions (kwriteconfig6 keys, ini/json keys, files).
- **Migrations** (Omarchy style) carry desktop-preset changes to existing installs.
- **Profiles**: export the current choices to a TOML profile; import it on another PC (= the
  reference machine reproduced in one click).

## 5. The setup wizard (first run)

1. **Welcome** — language (English / Arabic, RTL), what will happen, nothing changes yet.
2. **Preflight** — internet, disk space, power, pacman lock, btrfs + snapper present, CachyOS
   edition, hardware summary (CPU, GPU, chwd profile).
3. **Update** — `andalus-studio` itself first (relaunch), then the full system (`pacman -Syu`, paru).
4. **Drivers & kernel** — `chwd` auto-config for the detected GPU (shows the profile), firmware and
   microcode check, optional LTS kernel; opens the CachyOS kernel manager for advanced choices.
5. **Gaming** (optional) — `cachyos-gaming-meta` + `cachyos-gaming-applications` (Steam,
   proton-cachyos, umu, wine-cachyos, protontricks, gamescope, Lutris, Heroic, MangoHud, goverlay),
   LACT, ntsync, the MangoHud config, the Steam launch-option tip (`WINEDLLOVERRIDES="OnlineFix64=n;SteamOverlay64=n;winmm=n,b;dnet=n;steam_api64=n;winhttp=n,b" PROTON_LOCAL_SHADER_CACHE=1 game-performance mangohud %command%`),
   optional EAC (docs/06).
6. **Apps** — the catalog (categories, search, recommended badges, presets *Essentials / Gamer /
   Creator / Andalus*), with **"replace the defaults"**: the one-app-per-role table of docs/02
   (Brave for Firefox, Thunar for Dolphin, Ghostty for Konsole, Loupe for Gwenview, Showtime for
   Haruna…) showing exactly what is removed.
7. **Brave** (when chosen) — the debloat + hardening policy file, Shields, extensions, WhatsApp web app.
8. **System** — performance power profile, firewall LAN rules for LocalSend / KDE Connect, keyd
   (Win key = search), services (ananicy-cpp, scx_loader, bluetooth), cleanup of leftovers
   (orphans, configs of removed apps, Hello autostart), each with risk badges.
9. **Desktop** (optional) — **Andalus Desktop experience**: KDE settings, Noctalia shell, themes,
   icons, cursors, fonts, Windows-style shortcuts, menus, default apps, Andalus Desktop with its
   layouts, the wallpaper collection and a taskbar preset — with live previews.
10. **Review** — the full plan (packages ±, files, services, user settings), snapshot name.
11. **Apply** — per-item progress, expandable log, retry/skip per item.
12. **Done** — reboot if needed, export profile, "open Andalus Desktop".

## 6. The control center (afterwards)

Dashboard (health, updates, snapshot age) · Updates · Drivers & Kernel · Apps (install, remove,
replace) · Gaming · Tweaks (applied/available, undo) · Desktop (opens Andalus Desktop) ·
Maintenance (CachyOS Hello's fixes: unlock pacman db, reset keyring, rank mirrors, clear cache,
remove orphans) · Snapshots (list, create; restore guidance) · Profiles (import/export) · History.

## 7. Andalus Desktop: the Taskbars tab

A third tab beside Wallpapers and Layouts, the same carousel with live previews. Six presets,
already validated with `noctalia config validate`:

| Preset | Look |
|---|---|
| **Glass Pill** | today's floating glass pill at the bottom, grouped capsules, auto-hide |
| **Islands** | three/four glass islands on an invisible top bar: tools (launcher, wallpapers, performance, media) · apps · status (tray, keyboard, network, bluetooth, volume, notifications) · an accent pill with the clock; clicks pass between islands |
| **Centered** | Windows 11: full-width 48 px bottom bar, start + apps in the centre, two-line clock |
| **Cupertino** | macOS: thin top menu bar (app name, status, clock) + Noctalia's dock at the bottom |
| **Minimal** | 30 px solid top strip: workspaces, clock, a few status icons |
| **Side Rail** | a floating vertical glass rail on the left |

Facts: every Noctalia bar is centred on its edge (no one-end anchoring), so islands are one
transparent bar with capsule groups per lane; `[dock]` belongs to Cupertino only; applying = replace
all `[bar…]` tables (+ `[dock]`) in `config.toml`, which Noctalia hot-reloads. Shared `[widget.*]`
settings (actions for clock, wallpapers, sysmon, keyboard) stay common to all presets.

## 8. The app catalog (data/catalog/apps.toml)

134 apps in 21 categories (max 8 per category) + 51 alternatives behind "Show more"
(`apps-extra.toml`). Every package name verified against the pacman databases, `paru -Si` and
Flathub (`data/catalog/validate.py`). Categories: Browsers · Communication · Office & Productivity ·
Desktop Defaults · Archive Tools · Media Playback & Music · Video & Audio Production · Graphics &
Photo · Gaming (Launchers & Compatibility / Performance & Overlays / Emulators) · Hardware, GPU &
Peripherals · Development · Terminal & CLI · System Utilities · Security & Privacy · Downloads,
Sharing & Sync · Fonts · Theming · Virtualization & Remote · AI Tools.

- Entry: `id, name, description, category, source (repo|aur|flatpak|webapp|meta), recommended,
  packages.{pacman,aur,flatpak,apt}, webapp.url, replaces[], conflicts[], requires[],
  post_install_root[], post_install_user[], proprietary, license, tags, notes`.
- Install order: one pacman transaction → one paru → one flatpak → web apps.
- Presets: **Essentials** (39), **Gamer** (Essentials + 21), **Creator** (Essentials + 18),
  **Andalus** (everything the reference PC has, plus Free Download Manager; id `andalus`, the old
  id `reference` still resolves).
- "Photoshop-like": GIMP, Krita, Photopea (web app); Office: ONLYOFFICE, LibreOffice (+ Arabic).
- Known moves: `localsend-bin` (AUR) → `localsend` (repo); Bottles → Flatpak (upstream-supported).
- Conflicts handled: LACT ↔ CoreCtrl, Snapper ↔ Timeshift; VirtualBox uses `virtualbox-host-dkms`.
- **App suggestions**: tags + "people who chose X also chose Y" from the presets, and hints from the
  system (a controller connected → controller drivers; NVIDIA → nothing to do, chwd handles it).

## 9. Content to port (from the inventory)

- **Packages**: the explicit list (258) and AUR list (15) become catalog entries and presets;
  gaps found: gaming meta packages, discord, proton-vpn, lact, bottles, localsend, paru, github-cli,
  gparted, flatpak, fonts (ttf-fira-sans is an orphan today — the Andalus preset must install it
  explicitly).
- **System**: power profile, ufw LAN rules, keyd, services; machine-specific items (GRUB Windows
  entry with a UUID, GIGABYTE NVRAM fallback, kwinoutputconfig) are **not** automatic — they become
  documented "fixes" offered only when detected.
- **Desktop**: restore-dotfiles, apply-kde-settings, apply-shortcuts, apply-desktop-menu,
  hide-launcher-entries, set-default-apps, apply-icon-overrides, apply-brave, install-andalus-studio,
  download-wallpapers (+ the reviewed exclusion list and the new Andalus wallpapers).
- **Manual steps that stay manual** (the app explains them): Brave first run + uBlock toggle,
  logins, monitor arrangement, Windows side, BIOS.

## 10. Phases

| # | Phase | Result | Verified by |
|---|---|---|---|
| 0 ✅ | **Restructure** | Cargo workspace; today's app → `apps/andalus-desktop` (binary `andalus-desktop`; the installer retires `andalus-studio` 0.3 and moves its data — no alias, the name goes to the setup app) | builds, verify.sh, shortcuts still work |
| 1 ✅ | **Taskbars** | Taskbars tab in Andalus Desktop (Win+Alt+B), 6 presets, previews, CLI `andalus-desktop bar set …` | each preset applied live and screenshotted, then restored |
| 2 ✅ | **Core engine** | catalog/preset/tweak formats, read-only probe (pacman local DB, no libalpm), Plan, `andalus plan` dry run, run records (docs/11) | unit tests; dry-run on this PC = empty plan for the reference profile |
| 3 ✅ | **Root helper + packaging** | `andalus-helper` (typed, validated job via pkexec), `andalus apply/undo/history`, journal + backups, polkit policy, PKGBUILD (docs/12) | helper tests with forbidden inputs; install of a tiny package via the helper |
| 4 ✅ | **Content** | catalog (~110 apps), presets, tweaks, gaming, Brave, desktop tasks, migrations | dry-run diff on this PC; review |
| 5 ✅ | **Studio GUI** | wizard + control center (libadwaita, English + Arabic) | screenshots of every page; keyboard use |
| 6 | **Fresh-install test** | full run in a VM with the CachyOS ISO | the VM ends equal to the reference profile (dry-run empty) |
| 7 | **Release** | docs, README, AUR-ready PKGBUILD, one-line bootstrap | a friend's PC |

Later: Debian backend (apt), signed remote catalog updates, unattended update notifications.

## 11. Rules for building it

- Never run an apply on this (reference) PC outside dry-run unless the plan is empty or the change
  is wanted here too; system changes need the owner's go-ahead (root is granted per session).
- Every phase ends with a commit, docs, `verify.sh`, and screenshots for visual work.
- The fresh-install test needs a VM (QEMU/virt-manager + the CachyOS ISO, ~3 GB): download and
  installation only with the owner's approval.
