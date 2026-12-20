# 11 — Andalus Studio core: catalog, profiles, tweaks, plans (phase 2)

Phase 2 of [the plan](10-andalus-platform-plan.md). The engine under the coming setup app is
`crates/andalus-core`, and `apps/andalus` is its command line, `andalus`. Both only **read** the
system: they work out what a profile would change and show it. Nothing is installed or changed.
The restricted root helper that applies a plan is phase 3.

```bash
cargo build --release -p andalus          # from the repo root
target/release/andalus plan reference     # this PC against the reference profile
```

## Commands

| Command | What |
|---|---|
| `andalus system` | OS, kernel, desktop; installed / explicit / foreign package counts; flatpaks; enabled units |
| `andalus catalog [category\|text]` | the app catalog by category. `✓ repo/aur/flatpak/webapp` = installed here, `★` = recommended. A search also shows the "Show more" alternatives |
| `andalus catalog check` | catalog consistency, plus every repo package name checked against the enabled repositories |
| `andalus presets` | catalog presets and built-in profiles |
| `andalus tweaks` | every tweak and its state: `✓` applied, `·` not applied, `?` cannot check without root, `n/a` its package is missing |
| `andalus plan <profile> [--json]` | the dry run. `<profile>` = a TOML file, a profile id from `data/profiles`, or `preset:<id>` |
| `andalus profile export` | this machine as a profile: the catalog apps it has and the tweaks already applied |

Every `plan` run is saved in `~/.local/state/andalus/runs/<time>-plan.json` for the History page.

## Data (`data/`)

| Path | What |
|---|---|
| `catalog/apps.toml` | 134 apps in 21 categories, plus 4 presets (Essentials, Gamer, Creator, Clone reference machine). The schema is in the file's header |
| `catalog/apps-extra.toml` | 51 alternatives (the "Show more" list) |
| `catalog/validate.py` | standalone checker for the catalog: pacman DB, `paru -Si`, Flathub |
| `tweaks/system.toml` | root tweaks: keyd, power profile, CachyOS services, firewall + LAN sharing, Bluetooth, LACT, Brave policy |
| `tweaks/desktop.toml` | user tweaks: Darkly look, fonts, KWin effects, Klassy decorations (from `scripts/apply-kde-settings.sh`) |
| `profiles/reference.toml` | the reference machine |
| `bars/*.toml` | the taskbar presets (Andalus Desktop, docs/09) |

### Tweaks

A tweak is a list of **typed actions**. There is no "run this shell" action: phase 3's root
helper only executes these types, with their arguments validated.

| `type` | Fields | Check (no root) |
|---|---|---|
| `packages` | `install`, `remove` | local pacman database (provided names count) |
| `service` | `unit`, `state` = enabled / disabled / masked, `user` | `systemctl [--user] is-enabled` |
| `file` | `path`, `source` (relative to the repo / data root), `mode` | byte-for-byte compare |
| `kconfig` | `file`, `group` (string or list for nested groups), `key`, `value` | `kreadconfig6` |
| `power_profile` | `profile` | `powerprofilesctl get` |
| `ufw_allow` | `ports` ("53317", "1714:1764"), `proto` (any/tcp/udp), `from` ("lan" = any private range, or a CIDR), `comment` | `/etc/ufw/user.rules` (world-readable); "any" also matches separate tcp + udp rules |

Other tweak fields:

- `risk` holds the badges shown in the UI: root, package, removal, service, file, firewall, desktop, kernel, boot.
- `when_installed` means the tweak only applies when those packages are installed or about to be.
- `notes` is free text.

Example:

```toml
[[tweak]]
id = "keyd-win-search"
name = "Win key opens search"
description = "…"
category = "input"
risk = ["root", "package", "file", "service"]
[[tweak.action]]
type = "packages"
install = ["keyd"]
[[tweak.action]]
type = "file"
path = "/etc/keyd/default.conf"
source = "system/etc/keyd/default.conf"
[[tweak.action]]
type = "service"
unit = "keyd.service"
state = "enabled"
```

### Profiles

```toml
name = "Gamer PC"
presets = ["gamer"]            # catalog presets
apps = ["krita"]               # extra catalog apps
exclude = ["discord"]          # taken out of the presets (and not pulled in by `requires`)
replace_defaults = true        # remove what the chosen apps replace (Dolphin, Konsole, …)
remove = ["kate"]              # extra packages to remove
tweaks = ["keyd-win-search"]
```

## How a plan is made (`plan::build`)

1. **Selected apps.** Profile presets (`extends` followed; the `reference` preset is computed
   from `installed_on_reference`), plus `apps`, minus `exclude`, plus their `requires`.
2. **Already installed?** An app counts as installed when any variant is there:
   - all its repo packages, where a package that *provides* the name counts. For example the AUR
     `localsend-bin` provides `localsend`.
   - all its AUR packages,
   - its Flatpak,
   - or, for a web app, a launcher or Brave policy that mentions the URL's host.
3. **Missing apps** are installed from their preferred source (`source`), else repo → Flatpak → AUR.
   Only the packages that are still missing are listed. Repo packages that no enabled repository
   offers become a warning. paru, flatpak and Brave are added when the transactions need them.
4. **Removals.** With `replace_defaults`, packages named in a selected app's `replaces` are
   removed, plus the profile's `remove` list. A package that provides a kept app is never removed;
   it becomes a *suggestion* instead (e.g. "LocalSend: the repos ship it now").
5. **Tweaks.** Each action of each listed tweak is checked. Failing checks become plan steps, and
   checks that need root are listed as unknown.
6. **Execution order (phase 3):**
   1. `pacman -Syu`. Never `-Sy` alone: Arch does not support partial upgrades.
   2. One pacman transaction.
   3. One paru transaction (as the user).
   4. One flatpak transaction.
   5. Web apps, removals, tweaks, then post-install steps.
   6. A snapper snapshot comes before all of it.

The plan is empty when nothing would change. **Regression test:** `andalus plan reference` on
the reference machine must print "Nothing to change". On 2026-12-21 it does: 49 of 49 apps present
and 11 of 11 tweaks already applied. The one suggestion is to move LocalSend from the AUR to the
repo package.

The machine-independent tests are `cargo test -p andalus-core`. They cover:

- the shipped catalog is consistent and every preset resolves;
- every tweak parses and every `source` file exists;
- a missing package is installed, plus the apps it `requires`;
- a replaced package is removed, but a package that provides a kept app is not;
- a system that already matches gets an empty plan;
- the pacman `desc` parser;
- the private-network check used by `ufw_allow`.

## Still to do in later phases

- **Phase 3:**
  - `andalus-helper`, which executes a plan as root through pkexec with typed, validated actions.
  - Snapshots before every apply.
  - Writing the undo journal (`state::journal`).
  - The catalog's `post_install_root` / `post_install_user` entries are still shell strings from
    the research catalog. They become typed actions before the helper runs them, for example
    `group_add` and `default_app`.
- **Phase 4:** the remaining content. That means shortcuts, menus, default apps, Noctalia + the
  Andalus desktop as tweaks, Brave's user part, gaming tweaks, and the cleanup of leftovers.
