# 12 — Applying changes: the root helper, apply, undo (phase 3)

Phase 3 of [the plan](10-andalus-platform-plan.md). [docs/11](11-andalus-core.md) explains how a
profile becomes a plan. This page explains how a plan becomes changes on the system, and how
those changes are undone.

```bash
andalus apply <profile>        # shows the plan, asks "Apply these changes? [y/N]", then applies
andalus apply <profile> --update   # the same, with the full system update first (recommended)
andalus history                # runs with recorded changes
andalus undo [run]             # puts back what a run changed (default: the last run)
```

## Two sides

| Side | Runs as | Does |
|---|---|---|
| `andalus` / Andalus Center | the user | builds the plan; runs paru (AUR) interactively; KDE keys, user units, files in `~`, default apps, web apps, desktop tasks; writes the journal |
| `andalus-keylight` | root, through `pkexec`, no password for the person at the PC | the colour of the keyboard's light, nothing else (below) |
| `andalus-helper` | root, through `pkexec` | one job of typed operations: snapshot, `pacman -Syu`, install, remove, Flatpak, drivers, services, files in `/etc`, power profile, firewall, groups |

One run asks for the password once for the system part. When the plan has AUR packages, paru asks
for it again (sudo, in its own terminal); the review page and the confirmation say so. The polkit action is `org.andalus.center.apply`, set to
`auth_admin`: the password is asked for every run and never cached. With `auth_admin_keep`, any
other process of the same user could reuse the authorisation for a few minutes. That process
could add the user to the `docker` group, for example, which is root-equivalent.

## The job (crates/andalus-core/src/job.rs)

A job is JSON on the helper's stdin: a run id and a list of operations.

```json
{"run":"1766300000","ops":[
  {"op":"snapshot","description":"andalus: before Gamer PC"},
  {"op":"upgrade"},
  {"op":"install","packages":["steam","obs-studio"]},
  {"op":"tweak_file","tweak":"keyd-win-search","index":1},
  {"op":"service","unit":"keyd.service","state":"enabled"},
  {"op":"ufw_allow","ports":"53317","proto":"any","from":"192.168.1.0/24","comment":"LocalSend"},
  {"op":"group_add","group":"gamemode"}]}
```

**Operations:**

- `snapshot`, `upgrade`, `install`, `remove`, `remove_named` (what a question named; refused when more would go), `flatpak`, `flatpak_remove` (never the app's data), `drivers`
- `service`
- `tweak_file`, `restore_file`
- `power_profile`
- `ufw_allow`, `ufw_enable`, `ufw_delete`, `ufw_disable` (takes no argument; only planned by undo, when
  the journal says the firewall was off before that run)
- `group_add`
- `printer_names`, `printer_names_back`: no argument. Two fixed words (`mdns_minimal [NOTFOUND=return]`)
  into the `hosts:` line of `/etc/nsswitch.conf`, before `resolve` or `dns`, or out of it again
  (`andalus_core::hosts`). Only a line of a known form is changed, only when nss-mdns is installed,
  and only our own words are taken out
- `login_screen` (theme, sync, reset, keys) and `plymouth_theme` (theme): the login screen and
  the boot splash (docs/14 §4.8, §13.7)

There is no operation that runs a command line or a script. An unknown `op` is rejected when the
job is parsed.

The helper writes one JSON event per line on stdout:

- `start`
- `log` (the output of pacman and the other tools)
- `before` (the state before a change, for undo)
- `done` (ok / skipped / error)
- `finished`

## What the helper refuses

Validation runs on both sides, and the helper never trusts the caller. Units, firewall ports and
groups must be ones that the root-owned data names (a tweak or a catalog app's `setup`), so a job
cannot pick arbitrary ones.

| Input | Rule |
|---|---|
| package names | `a-z 0-9 @ . _ + -`, not starting with `-` or `.`; passed after `--` |
| removals | never a protected package: base, glibc, systemd, pacman, sudo, kernels (`linux*`), firmware, bootloaders, NVIDIA drivers, microcode, snapper, NetworkManager, Plasma/KWin, chwd, mesa, lvm2/mdadm/cryptsetup/zfs, dbus, pam, … As root, the whole set `pacman -Rs` would take is checked first, because dependencies leave with it |
| Flatpak ids | reverse-DNS with three or more parts; installed from Flathub only |
| units | known suffix (`.service`, `.timer`, …), safe characters, **named in the data**; masking only where the data masks (so no `debug-shell.service`, no masking dbus or the display manager) |
| files | named as *tweak id + action number*. The helper looks both up in its own root-owned data (`/usr/share/andalus`), so the content and the target never come from the caller. The target must be inside an allow-listed directory (`WRITABLE` in job.rs): `/etc/keyd/`, `/etc/brave/policies/managed/`, `/etc/sysctl.d/`, `/etc/modprobe.d/`, `/etc/modules-load.d/`, `/etc/udev/rules.d/`, `/etc/environment.d/`, `/etc/security/limits.d/`, `/etc/systemd/journald.conf.d/`, `/etc/systemd/zram-generator.conf.d/`, `/etc/ufw/applications.d/`, `/etc/xdg/autostart/`, `/etc/skel/`; absolute, normalised, never the directory itself; mode four octal digits, not world-writable, no setuid. Symbolic links are not replaced. The source may not leave the data directory |
| firewall | only private networks (10/8, 172.16/12, 192.168/16); only port/protocol pairs named in the data (LocalSend, KDE Connect) |
| groups | allow-list (gamemode, docker, libvirt, vboxusers, …; never wheel/root/sudo) and named in the data; the user is the one pkexec reports (`PKEXEC_UID`), not a name in the job |
| restores | only files the helper itself wrote in that run (a manifest in the backup directory), only if unchanged since; with the original mode (and owner, for a greeter file). Paths: the writable directories above plus the login-screen files |
| order | at most one snapshot, and only as the first op; `install` / `drivers` only after `upgrade` (a drivers-only run gets the `upgrade` too: chwd installs packages) |
| power profile | power-saver, balanced, performance; one the hardware does not offer (`powerprofilesctl list`) is skipped, not failed. The current value is the daemon's saved choice (`/var/lib/power-profiles-daemon/state.ini`), not a temporary hold by GameMode |
| run id | digits only (it names the backup directory) |
| login screen | the display manager is the one `display-manager.service` points at (SDDM or Plasma Login Manager), never a name in the job. `theme` is a plain name (`a-z A-Z 0-9 . _ -`) and must exist under `/usr/share/sddm/themes/` (SDDM); `reset` takes nothing else; `keys` only with `sync`, at most 500, each from an allow-list (`login::allowed`): kdeglobals `[General]` ColorScheme/AccentColor/the five font keys, `[WM]`, `[Icons] Theme`, `[KDE] widgetStyle/contrast`, `[Colors:*]`; kcminputrc `[Mouse] cursorTheme/cursorSize`; plasmarc `[Theme] name`. Values one line, no control characters, ≤ 300 bytes. The helper filters the keys again and drops a pointer, icon or Plasma theme that is not installed system-wide (the greeter cannot read `~`). Files it may write: the greeter's own `~/.config/{kdeglobals,kcminputrc,plasmarc}` (SDDM `/var/lib/sddm`, Plasma Login Manager `/var/lib/plasmalogin`; directories created 0700 for the greeter user, symbolic links refused, files 0644 owned by the greeter user), `/etc/sddm.conf.d/kde_settings.conf` `[Theme]` Current/CursorTheme/CursorSize/Font only, and the marker `/var/lib/andalus/login-screen.conf` |
| boot splash | a plain theme name that exists under `/usr/share/plymouth/themes/`; only when Plymouth is in use (the tool is installed and the `plymouth` hook is in mkinitcpio's HOOKS, conf.d included, or a dracut module); runs `plymouth-set-default-theme <theme> --rebuild-initrd`, which rebuilds the initramfs with the distro's own tool (limine-mkinitcpio, mkinitcpio, dracut, booster). Nothing else: no bootloader, kernel command line or ESP change |

**As root, the helper also:**

- runs only as its installed copy `/usr/lib/andalus/andalus-helper`;
- requires that copy and everything under `/usr/share/andalus` (canonical path, parents, every
  file and directory) to be root-owned and not writable by group or others;
- allows one run at a time (`/run/andalus-helper.lock`);
- clears the environment of every command it starts.

**Order and failures:**

- An installation without `pacman -Syu` in the same job is allowed, but the helper looks itself
  first: when `pacman -Qu` names a package that is not held back, the lists are newer than the
  system and it refuses (that would be a partial upgrade). Drivers always need the update.
- If `pacman -Syu` fails, later installs and drivers are skipped, because installing without
  the full update would be a partial upgrade.
- If the update, the pacman transaction or the Flatpak install fails (or is skipped), the
  removals after it are skipped too. A removal is often a replacement (Konsole goes because
  Ghostty is chosen), so it never happens while the app replacing it may be missing; plain
  removals (a profile's list, orphans) follow the same rule. A skipped op is reported as failed,
  with the reason. The rule lives in `andalus_core::job::Guard` and is unit-tested there.
- Any other failure is reported and the run continues.

`andalus-helper --check` validates a job as any user and prints what would run. The tests feed it
forbidden jobs (`cargo test -p andalus-core`, module `job`).

An independent security review (2026-12-21) checked:

- option and argument injection into pacman, flatpak, ufw, snapper, systemctl and gpasswd;
- symbolic links, TOCTOU and the backup directory;
- the environment and the trust in the data directory.

Its findings were fixed as described above: the uncached password, data-bound units, firewall
rules and groups, the restore manifest, the removal-set check, the snapshot and order rules, the
lock, the full data-tree check, and catalog id/name checks on the user side.

## Order of a run

1. **System part, as root through the helper:**
   1. snapshot;
   2. `pacman -Syu`, when it was added or is needed;
   3. one pacman transaction;
   4. Flatpak;
   5. removals (skipped when 2, 3 or 4 failed), except those that wait for an AUR build or a web
      app (step 4 below);
   6. drivers;
   7. root tweak actions.
2. **AUR:** `paru -S --needed --noprovides --sudoloop …` in a terminal window, interactive, so
   its prompts and the PKGBUILD review stay with the user (`--noprovides`: the exact packages are
   named; `--sudoloop`: one sudo prompt, before the build). Andalus Center waits for it.
3. **Web apps:** a launcher that opens the URL in Brave as an app.
4. **Removals that waited**, as root through the helper again (a second job of the same run, so
   the journal and undo treat it as one run; the password is asked once more): an app that an
   AUR build or a web app replaces is removed only when that replacement is installed now
   (`pacman -Qq` for its packages, its launcher for a web app). If it is not, the app stays and
   the run says so ("Konsole stays installed: Ghostty was not installed"). This job has a
   snapshot of its own only when the run had no first job.
5. **User settings:** KDE keys (`kwriteconfig6`), user units, files in `~`, default apps (role
   defaults: MIME types and kdeglobals browser / terminal), desktop tasks.

## Undo

Every change records the state before it in `~/.local/state/andalus/journal.jsonl`.

- Root changes report it as `before` events.
- Files the helper replaces are copied to `/var/lib/andalus/backups/<run>/` (root-only).
- User files are copied to `~/.local/state/andalus/backups/<run>/`.

`andalus undo <run>` builds the reverse:

| Change | How it is undone |
|---|---|
| services | set back to their previous state |
| files | restored from the backup, or removed if they did not exist before |
| power profile | set back to the previous profile |
| login screen | the greeter files and the marker restored or removed (kind `file`). The greeter rewrites its own files when it starts (KConfig sorts them, adds keys and recomputes the colours from the scheme), so for a greeter file "unchanged since" means its appearance keys are still the ones Andalus wrote (`login::greeter_unchanged`; the manifest keeps them) |
| boot splash | `plymouth_theme` with the theme before (kind `plymouth`; the initramfs is rebuilt again) |
| firewall rules | deleted |
| firewall on (`ufw_enable`) | `ufw disable`, when it was off before the run (the helper reports `ufw_state`) |
| names in the network (`printer_names`) | our two words out of the hosts line, when they are still as we wrote them; the rest of the line may have changed (kind `printer_names`) |
| KDE keys | old value written back, or the key deleted |
| user units, user files, default apps | put back |

A snapshot is taken before the undo too.

**Not undone automatically:**

- installed packages (they are listed, so you can remove them with pacman);
- removed packages (journal kind `removed`, e.g. orphans): listed with the `pacman -S` line that
  reinstalls them;
- driver profiles (journal kind `drivers`, the profiles installed after the run): they stay; `chwd -r
  <profile>` removes one;
- group membership;
- desktop tasks (they keep their own backups).

The snapper snapshot taken before every run covers all of it.

## The colour of the keys (andalus-keylight)

The kernel gives `multi_intensity` of a keyboard light to root only. Asking for a password for each
colour would be absurd, so this one operation has its own action, `org.andalus.center.keylight`:
`allow_active` yes, `allow_inactive` and `allow_any` no. Any program of the person at the PC can
therefore start it, and it has to be harmless whatever it is told:

- It is a program of its own. The way without a password leads to no code of `andalus-helper`, whose
  action still asks every time.
- No arguments; it reads no environment variable and no file of the person's. At most 2 KB on stdin.
- The input is names and three numbers of 0 to 255. Unknown fields are an error.
- A name has no `/` and no `..`, ends in `kbd_backlight`, and must resolve to a real multicolour LED
  under `/sys/devices`. All lights are checked before the first write.
- It writes `multi_intensity` only; the driver limits the value again.

Brightness needs none of this: logind's `SetBrightness` does it for the session.

## Package (packaging/)

`packaging/arch/PKGBUILD` (pkgbase `andalus`, version 0.6.0) builds `andalus`, `andalus-helper`,
`andalus-center` and `andalus-desktop` once, runs the core and Andalus Center tests in `check()`,
and splits the result into two packages:

| Package | Contents |
|---|---|
| `andalus-center` | `/usr/bin/andalus-center`, `/usr/bin/andalus`, the helper in `/usr/lib/andalus/`, the data in `/usr/share/andalus/` (root-owned, read-only: catalog, tweaks, profiles, `i18n`, bars, wallpapers list, tasks, the files tweaks install, the dotfiles and icons the tasks read), `andalus-keylight` beside it, the polkit policies `org.andalus.center.policy` and `org.andalus.keylight.policy`, the user unit `andalus-keylight.service`, the launcher `org.andalus.Center.desktop` and icons. Conflicts with `andalus-studio` < 0.6, which was the setup app |
| `andalus-studio` | Andalus Studio alone (docs/09): `/usr/bin/andalus-desktop`, launchers, the user unit, `/usr/share/andalus-studio/` (layouts and preview layers), the Smooch font and its fontconfig rule. It needs nothing from `andalus-center` |

The helper never removes either package: both are in its protected list.

From a local checkout:

```bash
ANDALUS_SRC="git+file://$HOME/Projects/cachyos-noctalia-desktop" makepkg -si
```

`build()` sets `RUSTFLAGS` with `--remap-path-prefix` (sources, `~/.cargo`) and
`--cfg andalus_packaged`, which drops the repository's `data/` fallback in andalus-core. The
binaries then hold no build path (makepkg's "Package contains reference to $srcdir").

It also replaces any `-C target-cpu` from makepkg.conf (CachyOS sets `native`) with
`-C target-cpu=x86-64-v2`, or `$ANDALUS_CPU` if set: a package built on an AVX-512 machine with
`native` crashed (SIGILL) on most other CPUs. After the build, a guard fails if a portable binary
holds x86-64-v3 instructions (BMI1/BMI2); AVX code that libraries choose at run time after checking
the CPU is fine. `-z pack-relative-relocs` (DT_RELR) makes the binaries 3-4% smaller.
`check()` uses the same flags, so the tests run the code as shipped.

Verified on 2026-12-21:

- the package builds, and its `check()` runs the core tests;
- the extracted package's binaries and data give the same results as the repository;
- `andalus plan reference` is empty, all tweaks show as applied, and the catalog is OK.

An install through the helper as root was tested in the phase 6 VM (a fresh CachyOS: install,
apply, undo; release notes of v0.5.0). It is not run on the reference PC.
