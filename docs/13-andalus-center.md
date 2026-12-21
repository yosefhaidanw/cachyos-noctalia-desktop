# 13 — Andalus Center: install and use

Andalus Center sets up a fresh CachyOS (KDE Plasma edition), or another Arch system, in one go:
drivers, apps, gaming, system settings and, if you want, the Andalus desktop (Noctalia, themes,
Windows-style shortcuts, Andalus Studio with its layouts, taskbars and wallpapers).

**Safety:**

- It shows everything before it changes anything.
- It asks for your password once per run.
- It takes a snapshot first.
- It can undo the settings it changed.

How it works inside: [docs/10](10-andalus-platform-plan.md) (the plan),
[docs/11](11-andalus-core.md) (catalog, profiles, tweaks, plans) and
[docs/12](12-andalus-helper.md) (the root helper, apply, undo).

## Install

You need a CachyOS or Arch system with internet, and the `base-devel` and `git` packages, which
CachyOS has by default. The package is built from this repository on your PC:

```bash
git clone https://github.com/yosefhaidanw/cachyos-noctalia-desktop.git
```

```bash
cd cachyos-noctalia-desktop/packaging/arch && makepkg -si
```

`makepkg` builds the package (a few minutes: it compiles the Rust code) and runs its tests. Then it
asks for your password to install it. The package installs:

| Path | What |
|---|---|
| `/usr/bin/andalus-center` | the app |
| `/usr/bin/andalus` | the same engine on the command line |
| `/usr/bin/andalus-desktop` | the wallpaper, layout and taskbar switcher |
| `/usr/lib/andalus/andalus-helper` | the only part that runs as root |
| `/usr/share/andalus/` | the catalog, tweaks, profiles and desktop files (read-only) |
| `/usr/share/polkit-1/actions/` | the polkit rule for the password prompt |

To update later, run `git pull` in the clone, then `makepkg -si` again in `packaging/arch`. To
remove the package: `sudo pacman -R andalus-center`. The changes it made stay; undo them first if
you want them gone.

## Use

Open **Andalus Center** from the app launcher (or run `andalus-center`). The setup wizard:

1. **Welcome** — English or Arabic (the Arabic interface is right-to-left). Nothing changes yet.
2. **Check** — internet, disk space, pacman lock, snapshots, GPU and its driver profile.
3. **Drivers** — CachyOS's `chwd` picks the driver profile for your GPU, as CachyOS Hello does.
4. **Gaming** — the Gamer app set (Steam, Proton tools, Lutris, Heroic, MangoHud, …), gaming
   tweaks, and the Steam launch option recommended for every game (copy button):
   `WINEDLLOVERRIDES="OnlineFix64=n;SteamOverlay64=n;winmm=n,b;dnet=n;steam_api64=n;winhttp=n,b" PROTON_LOCAL_SHADER_CACHE=1 game-performance mangohud %command%`
   (mod/loader DLLs from the game folder and no Steam-overlay DLL, a shader cache per game,
   CachyOS's `game-performance` wrapper from cachyos-settings — leave it out on plain Arch — and
   the MangoHud overlay).
5. **Apps** — the catalog by category, with presets (Essentials, Gamer, Creator) and **Default
   apps**: every app has a job (role: browser, terminal, file manager, …, `data/catalog/roles.toml`).
   The app you choose becomes the default for its job, and the other installed apps of that job
   (Konsole when you choose Ghostty, also the distribution's own apps the catalog does not list)
   appear right away, checked: checked = removed, unchecked = stays installed, no longer the
   default. Several chosen apps of one job: pick the default. The control center's Apps page does
   the same for the apps it installs.

**Andalus** — the Apps, Gaming, System and Desktop pages start with one "Andalus" switch that sets
that part up like the Andalus reference PC: its apps plus Free Download Manager, its gaming apps
and settings, its system settings, the full Andalus desktop. `andalus-center --preset andalus` turns it
on everywhere.
6. **System** — performance, Win-key search, firewall with LAN sharing, Brave hardening, … Each
   item shows a badge for what it touches, and what is already in place is marked.
7. **Desktop** — the Andalus desktop, optional.
8. **Review** — the full plan: packages to add and remove, files, services, settings, and whether
   a password is needed.
9. **Apply** — every step as it runs. When one fails, the others continue.
10. **Done** — the run id for undo, and a profile export.

**Packages from the AUR** (for example, some themes) are built by `paru` in a terminal window, so
you can read their build files before they install.

After the first run, the same window is a **control center**:

| Section | What it does |
|---|---|
| Dashboard | system summary |
| Apps | install or remove apps |
| Tweaks | apply single settings |
| History | past runs, and **Undo** for each |
| Profiles | export this PC's choices as a file (a save dialog that starts in ~/Documents, then "Open folder"); import a file from another PC to reproduce it |

**From the terminal:**

```bash
andalus plan andalus          # what the full Andalus profile would change here (changes nothing)
```

```bash
andalus apply andalus         # do it (asks first)
```

```bash
andalus undo                  # put back what the last run changed
```

## Notes

- **Back up before a big change.** A snapper snapshot is taken before each run (when snapper is
  set up, as on CachyOS), but a snapshot is not a backup.
- **Undo:**
  - Installed packages are not removed by undo. They are listed, so you can remove them yourself.
  - Group membership is not undone either.
  - Desktop tasks keep their own backups in `~/Backups/andalus-*`.
- **After applying the Andalus desktop**, log out and in once.
- **For testers:** run `andalus plan <profile>` first and send the output along with any problem.
  The logs of every run are in `~/.local/state/andalus/runs/`.
