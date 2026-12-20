# 12 — Applying changes: the root helper, apply, undo (phase 3)

Phase 3 of [the plan](10-andalus-platform-plan.md). [docs/11](11-andalus-core.md) explains how a
profile becomes a plan. This page explains how a plan becomes changes on the system, and how
those changes are undone.

```bash
andalus apply <profile>        # shows the plan, asks "Apply these changes? [y/N]", then applies
andalus history                # runs with recorded changes
andalus undo [run]             # puts back what a run changed (default: the last run)
```

## Two sides

| Side | Runs as | Does |
|---|---|---|
| `andalus` / Andalus Studio | the user | builds the plan; runs paru (AUR) interactively; KDE keys, user units, files in `~`, default apps, web apps, desktop tasks; writes the journal |
| `andalus-helper` | root, through `pkexec` | one job of typed operations: snapshot, `pacman -Syu`, install, remove, Flatpak, drivers, services, files in `/etc`, power profile, firewall, groups |

One run asks for the password once. The polkit action is `org.andalus.studio.apply`, set to
`auth_admin_keep`.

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

- `snapshot`, `upgrade`, `install`, `remove`, `flatpak`, `drivers`
- `service`
- `tweak_file`, `restore_file`
- `power_profile`
- `ufw_allow`, `ufw_enable`, `ufw_delete`
- `group_add`

There is no operation that runs a command line or a script. An unknown `op` is rejected when the
job is parsed.

The helper writes one JSON event per line on stdout:

- `start`
- `log` (the output of pacman and the other tools)
- `before` (the state before a change, for undo)
- `done` (ok / skipped / error)
- `finished`

## What the helper refuses

Validation runs on both sides. The helper never trusts the caller, because with
`auth_admin_keep` another process of the same user could send it a job for a few minutes after
the password was typed.

| Input | Rule |
|---|---|
| package names | `a-z 0-9 @ . _ + -`, not starting with `-` or `.`; passed after `--` |
| removals | never a protected package: base, glibc, systemd, pacman, sudo, kernels (`linux*`), firmware, bootloaders, NVIDIA drivers, microcode, snapper, NetworkManager, Plasma/KWin, chwd, mesa |
| Flatpak ids | reverse-DNS with three or more parts; installed from Flathub only |
| units | known suffix (`.service`, `.timer`, …), safe characters |
| files | named as *tweak id + action number*. The helper looks both up in its own root-owned data (`/usr/share/andalus`), so the content and the target never come from the caller. The target must be in an allow-listed `/etc` directory (keyd, Brave policies, sysctl.d, modprobe.d, modules-load.d, udev rules, …). Symbolic links are not replaced. The source may not leave the data directory |
| firewall | only private networks (10/8, 172.16/12, 192.168/16); ports 1–65535; protocol any/tcp/udp |
| groups | allow-list (gamemode, docker, libvirt, vboxusers, …; never wheel/root/sudo); the user is the one pkexec reports (`PKEXEC_UID`), not a name in the job |
| power profile | power-saver, balanced, performance |
| run id | digits only (it names the backup directory) |

**As root, the helper also:**

- runs only as its installed copy `/usr/lib/andalus/andalus-helper`;
- requires that copy and `/usr/share/andalus` to be root-owned and not writable by group or others;
- clears the environment of every command it starts.

**Order and failures:**

- If `pacman -Syu` fails, later installs are skipped, because installing without the full
  update would be a partial upgrade.
- Any other failure is reported and the run continues.

`andalus-helper --check` validates a job as any user and prints what would run. The tests feed it
forbidden jobs (`cargo test -p andalus-core`, module `job`).

## Order of a run

1. **System part, as root through the helper:**
   1. snapshot;
   2. `pacman -Syu`;
   3. one pacman transaction;
   4. removals;
   5. Flatpak;
   6. drivers;
   7. root tweak actions.
2. **AUR:** `paru -S --needed …`, interactive, so its prompts and the PKGBUILD review stay with
   the user.
3. **Web apps:** a launcher that opens the URL in Brave as an app.
4. **User settings:** KDE keys (`kwriteconfig6`), user units, files in `~`, default apps, desktop
   tasks.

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
| firewall rules | deleted |
| KDE keys | old value written back, or the key deleted |
| user units, user files, default apps | put back |

A snapshot is taken before the undo too.

**Not undone automatically:**

- installed packages (they are listed, so you can remove them with pacman);
- group membership;
- desktop tasks (they keep their own backups).

The snapper snapshot taken before every run covers all of it.

## Package (packaging/)

`packaging/arch/PKGBUILD` builds `andalus`, `andalus-helper` and `andalus-desktop`. It installs:

- the helper to `/usr/lib/andalus/`;
- the data to `/usr/share/andalus/` (root-owned, read-only);
- the polkit policy.

From a local checkout:

```bash
ANDALUS_SRC="git+file://$HOME/Projects/cachyos-noctalia-desktop" makepkg -si
```

Verified on 2026-12-21:

- the package builds, and its `check()` runs the core tests;
- the extracted package's binaries and data give the same results as the repository;
- `andalus plan reference` is empty, all tweaks show as applied, and the catalog is OK.

**Still open:** an install through the helper as root. That needs root, which is not available on
this PC outside an approved session. The VM test of phase 6 covers it.
