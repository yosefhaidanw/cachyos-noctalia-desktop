# 11 — Andalus Center core: catalog, profiles, tweaks, plans (phase 2)

Phase 2 of [the plan](10-andalus-platform-plan.md). The engine under the coming setup app is
`crates/andalus-core`, and `apps/andalus` is its command line, `andalus`. Both only **read** the
system: they work out what a profile would change and show it. Nothing is installed or changed.
Applying a plan (`andalus apply`, the root helper, undo) is phase 3: [docs/12](12-andalus-helper.md).
Both ship in the `andalus-center` package.

```bash
cargo build --release -p andalus          # from the repo root
target/release/andalus plan reference     # this PC against the reference profile
```

## Commands

| Command | What |
|---|---|
| `andalus system` | OS, kernel, desktop; installed / explicit / foreign package counts; flatpaks; enabled units |
| `andalus catalog [category\|text]` | the app catalog by category. `✓ repo/aur/flatpak/webapp` = installed here, `★` = recommended. A search also shows the "Show more" alternatives |
| `andalus catalog check` | catalog consistency, every repo package name checked against the enabled repositories (CachyOS-only packages with an `aur_fallback` pass), the packages of every tweak, and the look data (`Look::problems`) |
| `andalus presets` | catalog presets and built-in profiles |
| `andalus tweaks` | every tweak and its state, evaluated as in Andalus Center (`Tweak::state`: `when_installed`, then `only_if` / `done_if`, then the actions): `✓` applied, `·` not applied, `?` cannot check without root, `n/a` its package is missing or this PC cannot do it (an `only_if` fails) |
| `andalus plan <profile> [--json]` | the dry run. `<profile>` = a TOML file, a profile id from `data/profiles`, or `preset:<id>` |
| `andalus profile export` | this machine as a profile: the catalog apps it has, the tweaks already applied and the look option in effect per group (with `replace_defaults = false`: importing it never removes the other PC's apps) |
| `andalus report [--ar]` | the report for help: versions, parts, screens, checks, failed services, crashes, errors of the log, last changes. Printed, never saved or sent; what is personal is left out (`report.rs`: known fields only, `scrub.rs`: how lines of the log are cleaned) |
| `andalus hardware report` | what this PC lets Linux do with fans, power modes and the keyboard's light: model, board, BIOS version, kernel, the driver files present. Reads only; no serial numbers, no names. Facts per model: `data/hardware/laptops.toml` |
| `andalus keyboard light restore` | the chosen colour of the keys again (the user unit `andalus-keylight.service` runs it once at sign-in) |
| `andalus look` | the desktop look groups (docs/14) and the option in effect in each; `look show <group\|preset>`; `look plan\|apply <preset\|option> [--yes]` (same path as `apply look:<id>`, journalled) |

`plan` is a dry run and writes nothing. `apply` saves its run in `~/.local/state/andalus/runs/<time>-apply.json`.

## Data (`data/`)

| Path | What |
|---|---|
| `catalog/apps.toml` | 156 apps in 24 categories, plus 4 presets (Essentials, Gamer, Creator, Andalus = the reference PC's apps + Free Download Manager; the old id `reference` still resolves). The schema is in the file's header |
| `catalog/roles.toml` | the 13 jobs an app can do (browser, terminal, file manager, text editor, image/video/music player, document viewer, office, archive manager, torrent client, mail, system monitor) with their MIME types, plus the distribution apps the catalog does not list (`[[preinstalled]]`: Haruna, Cachy Browser, Plasma System Monitor, KMail, GNOME's apps, …) |
| `catalog/apps-extra.toml` | 278 alternatives and community-popular suggestions (the "Show more" list; search also finds them) |
| `catalog/validate.py` | standalone checker for the catalog: pacman DB, `paru -Si`, Flathub. Run it in a scratch folder holding `catalog.toml` (apps.toml + apps-extra.toml concatenated), `installed.txt` (`pacman -Qq`), `archofficial.txt` (`pacman -Slq core extra multilib`) and `flathub.txt` (`flatpak remote-ls flathub --app --columns=application,name`) |
| `tweaks/system.toml` | the System page, by category: performance (power profile, CachyOS services), security (firewall + LAN sharing), devices (Bluetooth), maintenance (Hello autostart, orphans); plus `drivers` (its own page) |
| `tweaks/gaming.toml` | NTSync, MangoHud layout, gamemode group, LACT |
| `tweaks/browser.toml` | Brave: the managed policy (root) and the profile settings (user); shown on the Apps page |
| `tweaks/desktop.toml` | the Andalus desktop and its single steps (tasks), keyd (Win key = search), the typed KDE tweaks (Darkly look, fonts, KWin effects, Klassy decorations; each brings its packages / apps), `kde-desktop-basics`, `arabic-font`, `gtk-apps-match` |
| `appearance/*.toml` | the desktop look (docs/14 §13): sections, choice groups, options (tweaks with `choice`) and presets; `appearance/templates/` for `template` actions |
| `i18n/ar/*.toml` | Arabic for all of the above (see [Translations](#translations)) |
| `profiles/reference.toml` | the reference machine |
| `bars/*.toml` | the taskbar presets (Andalus Studio, docs/09) |

### Tweaks

A tweak is a list of **typed actions**. There is no "run this shell" action: phase 3's root
helper only executes these types, with their arguments validated.

| `type` | Fields | Check (no root) |
|---|---|---|
| `packages` | `install`, `remove` | local pacman database (provided names count) |
| `service` | `unit`, `state` = enabled / disabled / masked, `user` | `systemctl [--user] is-enabled` |
| `file` | `path`, `source` (relative to the repo / data root), `mode` | byte-for-byte compare |
| `kconfig` | `file`, `group` (string or list for nested groups), `key`, `value` | `kreadconfig6` |
| `power_profile` | `profile` | `Profile=` in `/var/lib/power-profiles-daemon/state.ini` (the saved choice; GameMode's temporary holds do not count), else `powerprofilesctl get` |
| `ufw_allow` | `ports` ("53317", "1714:1764"), `proto` (any/tcp/udp), `from` ("lan" = the network this PC is on now, or a CIDR), `comment`, `if_installed` (any of these packages / Flatpak ids, else nothing to do) | `/etc/ufw/user.rules` (world-readable); "any" also matches separate tcp + udp rules |
| `drivers` | – | `chwd --list` / `--list-installed` in the C locale (chwd translates its tables); a device counts as served when any of its non-fallback profiles is installed; no chwd = unavailable ("CachyOS only") |
| `ufw_enable` | – | `ENABLED=yes` in `/etc/ufw/ufw.conf` |
| `printer_names` | – | the `hosts:` line of `/etc/nsswitch.conf` asks nss-mdns; a line of an unknown form = unavailable |
| `group_add` | `group` | the user's groups (group database) |
| `default_app` | `desktop`, `mime` | `xdg-mime query default` |
| `remove_orphans` | – | `pacman -Qdtq`, without protected packages; cannot be undone |
| `task` | `script` (in `data/tasks/`) | the task's own `--check` until it has run once (see *Tasks* below) |
| `kconfig_unset` | `file`, `group`, `key` | key absent (`kreadconfig6`) |
| `gsettings` | `schema`, `key`, `value` (GVariant text) | `gsettings get`, normalised |
| `keyfile` | `path` (`~/…`), `section`, `key`, `value`, `sep`, `create` | that one line of the file |
| `template` | `path` (`~/…`), `source` (`appearance/templates/`), `vars` | rendered file, byte for byte |
| `font` | `role` (ui / mono), `family`, `size` | KDE font keys of the role + GSettings font |
| `theme` | `kind` (colors / icons / cursor / plasma), `name`, `size` | the KDE key; applied with the `plasma-apply-*` tools in a session |
| `role_default` | made by the plan, not written in data | see step 4 of *How a plan is made* below |

Other tweak fields:

- `risk` holds the badges shown in the UI: root, package, removal, service, file, firewall, desktop, kernel, boot.
- `when_installed` means the tweak only applies when those packages are installed or about to be;
  `when_one_installed` names packages of which one is enough (LocalSend: AUR or Flatpak).
- `requires_apps` lists catalog apps the tweak needs, such as the AUR theme apps of the desktop
  tweaks. While the tweak still has something to do, the plan adds them, with "needed by <tweak>",
  plus paru when they come from the AUR. A tweak whose checks all pass adds nothing: whatever it
  needs is evidently there (the reference PC has the Win11 icons from the upstream installer).
- `only_if` names conditions that must hold here, else the tweak is unavailable and never planned:
  `not-laptop` (DMI chassis type), `bluetooth-adapter` (`/sys/class/bluetooth`), `no-ananicy`
  (ananicy-cpp.service not enabled; CachyOS advises against GameMode with it).
- `done_if` names conditions of which one holding means the tweak is already in effect another way:
  `ntsync-module` (`/dev/ntsync` or a modules-load.d entry; CachyOS loads it itself).
- `notes` is free text (shown as the row's tooltip in English).
- `includes` = other tweak ids or `look:<preset>`: done as part of this tweak (expanded when the
  plan is made; a look option the user names wins over the preset's for its group).
  `Tweak::state_with` counts them in the state.
- Look fields (docs/14 §13): `choice`, `default`, `desktops`, `preview`, `community`, and
  `notify` (reloads after the run: fonts, font-changed, style, kwin, klassy, menus,
  material-you-stop, sticky-keys, motion, double-click). Conditions `plasma6` and `cachyos-repos` join `only_if`.
- Every new action kind is undoable: the old value goes to the journal before the write
  (`~/.local/state/andalus/journal.jsonl`, kinds `kconfig`, `gsettings`, `keyfile`, `theme`,
  `user_file`).

Example:

```toml
[[tweak]]
id = "keyd-win-search"
name = "Win key opens search"
description = "…"
category = "desktop"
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
replace_defaults = true        # remove the other installed apps of each chosen app's role
keep = ["konsole"]             # ...except these (they only stop being the default)
set_defaults = true            # each chosen app becomes the default for its role
remove = ["kate"]              # extra packages to remove
tweaks = ["keyd-win-search"]

[defaults]                     # several chosen apps of one role: which one is the default
terminal = "kitty"
```

### Translations

English is the data itself and the templates in the code (`crates/andalus-core/src/l10n.rs`), so
English output never depends on a file. Arabic lives in `data/i18n/ar/`; all files of a language
are merged into one table keyed `kind.id.field`:

| File | What |
|---|---|
| `catalog.toml` | categories, presets, profiles |
| `apps.toml`, `apps-extra.toml` | app descriptions and notes |
| `app-names.toml` | app names that describe rather than name a product (`Photopea (تطبيق ويب)`); brands stay as they are |
| `roles.toml` | role names and the distribution apps of `roles.toml` |
| `tweaks.toml` | tweak names, descriptions and notes |
| `templates.toml` | the texts the engine generates: plan steps, checks, warnings, removal reasons, helper operations, apply and undo notes (`[template]`, by the key of `t!("key", "English", …)`; `{}` or `{1}`…`{9}` for arguments) |

A missing translation falls back to English. Engine texts are `l10n::Text` values (a template key,
the English template and typed arguments) rendered in the user's language by Andalus Center.
Package names, paths and commands stay as they are and are isolated left-to-right inside Arabic
text; right-to-left text that starts with a Latin word gets a right-to-left mark. The tests check
that every Arabic file parses and names existing ids, that every template has one English and one
Arabic text, and that Arabic covers all data (apps, categories, roles, tweaks, presets, profiles;
distribution apps optional). The `andalus` command line prints English.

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
4. **Roles and removals.** Apps carry a `role` (`catalog/roles.toml`). For each role with a chosen
   app (`roles::role_sets`): the default is the profile's `[defaults]` pick, else the reference
   PC's, a recommended one, the first in the catalog. The other installed apps of the role are
   the catalog apps whose main package (or Flatpak) is installed and the role's `[[preinstalled]]`
   apps. With `replace_defaults` their main package is removed, unless the profile `keep`s them,
   another installed package depends on them (kept, with a warning: pacman would refuse), or they
   are a Flatpak / web app. With `set_defaults` the plan adds a `role_default` user step per role
   (`plan.defaults`): the role's MIME types that the app's .desktop files list (found at run time
   with `pacman -Qlq` / Flatpak exports, so a freshly installed app works), plus kdeglobals
   `BrowserApplication` / `TerminalApplication` + `TerminalService`. Each type and key is
   journalled with its old value, so Undo puts it back (a type that had no default is taken out of
   `~/.config/mimeapps.list` again). The check reads the mimeapps.list files and mimeinfo.cache
   directly (what `xdg-mime query default` finds), so an unchanged default adds nothing. Packages
   named in a selected app's `replaces` (other builds of the same app: `localsend-bin`, `p7zip`)
   are removed too, plus the profile's `remove` list. A package that provides a kept app is never removed;
   it becomes a *suggestion* instead (e.g. "LocalSend: the repos ship it now").
5. **Tweaks.** Each action of each listed tweak is checked. Failing checks become plan steps, and
   checks that need root are listed as unknown. A check can also say the hardware cannot do it
   (a VM offers no `performance` power profile): that tweak is skipped, never planned.
   **De-duplication:** the same action in two selected tweaks (the same task, KDE key, file,
   service or firewall rule, whatever its comment) is planned once, in the first tweak that has it.
   A tweak whose changes are all done by an earlier one is listed as "included in" it, so the
   desktop bundle plus its single steps run each task once. `apply::prepare` and `undo` de-duplicate
   the same way. App `setup` actions count too: LocalSend's firewall rule is the one
   firewall-lan-sharing adds.
6. **Execution order (phase 3):**
   1. `pacman -Syu`, when the person added it or it is needed this time (below). Never `-Sy` alone:
      Arch does not support partial upgrades.
   2. One pacman transaction.
   3. One paru transaction (as the user).
   4. One flatpak transaction.
   5. Web apps, removals, tweaks, then post-install steps.
   6. A snapper snapshot comes before all of it.

**The system update is recommended, not compulsory** (`instep.rs`, `Plan::update`). Installing from
package lists that are as old as the system is no partial upgrade: the new program is the one built
for exactly this system. So a run installs without `pacman -Syu` unless it was added, or unless one
of these holds, and then the reason is said:

- the lists are newer than what is installed (`pacman -Qu` names something that is not held back);
- graphics drivers are installed (`chwd`);
- a package is not in the lists, or up to three of its servers all say that its file is gone
  (404 or 410; only the heads are asked, and no answer is no reason).

A Flatpak, a web app, a setting and a removal never need it.

The plan is empty when nothing would change. **Regression test:** `andalus plan reference` on
the reference machine must print "Nothing to change". On 2026-12-21 it does: 49 of 49 apps present
and 11 of 11 tweaks already applied. The one suggestion is to move LocalSend from the AUR to the
repo package.

The machine-independent tests are `cargo test -p andalus-core` (they always read the repository's
`data/`, not an installed copy in `/usr/share/andalus`). They cover:

- the shipped catalog is consistent and every preset resolves;
- roles with fake installed sets: a chosen terminal lists the installed ones (catalog and
  distribution apps, main package only), several chosen apps of a role get one default and are
  never removed, a kept app only loses the default, an app another package depends on is kept with
  a warning, a Flatpak is not removable, and nothing happens without `replace_defaults` /
  `set_defaults`;
- every tweak parses and every `source` file exists;
- a missing package is installed, plus the apps it `requires`;
- a replaced package is removed, but a package that provides a kept app is not;
- a system that already matches gets an empty plan;
- the pacman `desc` parser;
- the private-network check used by `ufw_allow`.
- the chwd table parser, with English and Arabic output;
- the translations (see *Translations* above).

## Content (phase 4)

The desktop setup that lived in `scripts/*.sh` is now **tasks** in `data/tasks/`, grouped into
tweaks, plus gaming and cleanup tweaks and three new profiles.

### Tasks (`data/tasks/*.sh`)

A tweak runs a task with `{ type = "task", script = "<name>.sh" }`. The task runs as the user
(never root, no sudo) with `ANDALUS_FILES` (the repo root, or `/usr/share/andalus` when installed)
and `ANDALUS_DATA`. Run by hand, a task finds both itself.

The shared rules are in `data/tasks/lib/common.sh`:

- Tasks are idempotent. A second run changes nothing.
- A user file that a task replaces is first copied to `~/Backups/andalus-<task>-<time>/`.
- `--check` is read-only. It exits 0 when the machine already matches, 1 when the task would
  change something (the differences go to stderr), and 2 when it cannot tell. The engine uses it
  until the task has run once (marker).
- Tasks that download also take `--dry-run`.

`scripts/*.sh` are now thin wrappers around these tasks, so one copy of the logic serves both
the repository and the installed package. Two of them do a little more than the task:
`apply-brave.sh` also installs the policy with sudo, and `install-andalus-desktop.sh` also
builds the app into `~/.local/bin` first. `apply-shortcuts.py` is unchanged; the shortcuts task
calls it.

| Task | What it does | `--check` on the reference PC (2026-12-21) |
|---|---|---|
| `dotfiles.sh` | Configs for GTK 3/4, Ghostty, fish + starship, the Arabic font rule, Thunar (actions, shortcuts, xfconf settings) and Material You colours, plus `~/Scripts` and their launchers. App-written state is not compared: Thunar's `last-*` properties, commented accelerators, starship's Noctalia palette | 1: the 7 maintenance launchers here still say `konsole -e`, which is not installed (the repo says Ghostty) |
| `noctalia.sh` | Noctalia's `config.toml` (compared as TOML, ignoring the user's later choices: the taskbar preset, the wallpaper and the colour-scheme variant; `telemetry_enabled = false` is explicit), the hidden `noctalia-*.desktop` launchers, the user unit (enabled), removal of the old autostart entry, and `~/.local/state/noctalia/.setup-complete` for a new account, so Noctalia 5.8's first-run wizard ("Welcome to Noctalia", with its anonymous-ping question) does not appear | 0 |
| `kde-settings.sh` | 63 KDE keys: Darkly, Klassy, fonts, KWin, cursor, us+ara. Also: the Win tap is left to keyd, GTK gsettings are set, then `klassy-settings -g` and a KWin reconfigure | 0 |
| `win11-icons.sh` | Win11 icon theme: git clone from GitHub, then its `install.sh` into `~/.local/share/icons` | 0 |
| `icon-overrides.sh` | `andalus/scalable` overrides in klassy-dark (Thunar, Discord, btop) | 0 |
| `launcher-entries.sh` | Local `NoDisplay` copies for `packages/hidden-launcher-entries.txt` | 0 |
| `default-apps.sh` | One app per role through xdg-mime (written through its generic branch, `mime_default` in `lib/common.sh`: the KDE branch needs `qtpaths`, which a fresh Plasma 6 install may lack). The check resolves MIME aliases and skips types that shared-mime-info does not know | 1: 17 types differ here (tiff goes to Papers, epub/xps go to ONLYOFFICE, some video types are unset) |
| `andalus-desktop.sh` | Andalus Studio for this user: retires 0.3, installs the icon, launchers and the user unit (pointing at `/usr/bin` or `~/.local/bin`), layouts and overlays, taskbar previews, Smooch and its fontconfig rule, and the lock screen (Plasma 6.8 only). It enables the reviewed plugins once, builds the index, and sets Canvas the first time only | 0 |
| `shortcuts.sh` | Windows-style shortcuts. The check parses the `SHORTCUTS` table with `ast` and compares it with `kglobalshortcutsrc`. Applying needs the session D-Bus | 0 |
| `desktop-menu.sh` | Removes Plasma panel containments and cleans the desktop right-click menu. It restarts plasmashell only when something changed. `ANDALUS_PANELS=keep` leaves the panels | 0 |
| `brave-user.sh` | Brave profile part: Shields Aggressive, new-tab widgets off, Privacy Badger + Consent-O-Matic, name and icon of a WhatsApp launcher that Brave made. It leaves the default browser and the autostart alone. Brave must be closed | 0 |
| `wallpapers.sh` | **~1.4 GB download.** dharmx + D3Ext (deduplicated against what is already there) + the reviewed extras + CREDITS. It downloads only what is missing and moves reviewed-out images to the backup | 0 |
| `mangohud-config.sh` | `~/.config/MangoHud/MangoHud.conf` (with this home's path) + `~/MangoHud` | 0 |
| `hello-autostart-off.sh` | Removes `~/.config/autostart/cachyos-hello.desktop` (a copy from `/etc/skel`; CachyOS Hello stays installed) | 1: still present here |

Each task was also run for real in an empty scratch `$HOME`, from both the repo and a read-only
copy of the packaged data: check gives 1, apply, then check gives 0, and a second apply changes
nothing. There was no session bus, and `pkill`/`systemctl`/`noctalia` were stubs.

### Tweaks

- **`desktop.toml`**: the typed kconfig tweaks as before, plus:
  - **`andalus-desktop`**: the whole desktop. It installs the repo packages it needs (noctalia,
    ghostty, thunar, python-dbus, adw-gtk-theme, bibata, inter, JetBrains Mono Nerd, noto, fira
    sans, git, keyd), installs keyd's config (a bare Win tap opens search; a press held longer
    than `overload_tap_timeout = 300` ms is not a tap), then runs the tasks in order: dotfiles → noctalia → win11-icons → kde-settings →
    icon-overrides → launcher-entries → default-apps → andalus-desktop → shortcuts →
    desktop-menu.
  - **`andalus-wallpapers`**: the 1.4 GB collection, kept separate on purpose.
  - The single steps, each on its own: `noctalia-shell`, `desktop-dotfiles`, `kde-settings`,
    `win11-icons`, `icon-overrides`, `windows-shortcuts`, `desktop-menu`, `launcher-cleanup`,
    `default-apps`, `andalus-desktop-app`, `keyd-win-search`. `andalus-desktop-app` needs the
    `andalus-studio` package (or `scripts/install-andalus-desktop.sh`): the task stops with "it
    comes with the andalus-studio package" when the app is missing.
- **`browser.toml`**: `brave-debloat` (the policy file; HTTPS upgrades Standard, so plain-HTTP
  pages such as a router's still open) and `brave-user` (the profile part), shown on the Apps page.
- **`gaming.toml`**:
  - `ntsync` installs `ntsync-autoload`, from extra. On CachyOS, `cachyos-settings` already loads
    the module through `/usr/lib/modules-load.d/ntsync.conf`, so this tweak adds no `/etc` file.
  - `mangohud-config` (task).
  - `gamemode-group` (`group_add`; gamemode's polkit rule trusts that group). `only_if =
    ["no-ananicy"]`: CachyOS advises against GameMode together with ananicy-cpp.
  - `gpu-control-lact` (moved here from system.toml).
- **`system.toml`**: `hello-autostart-off` and `remove-orphans` (category maintenance).
  `cachyos-services` enables ananicy-cpp (its notes give its measured cost: under 0.1 % of a core
  when quiet, about 2 % during big builds) and `scx-loader` enables scx_loader (split in 0.7.9 so
  either can be kept alone; both read their state from the services, so a PC that had the old
  combined tweak shows both applied). scx-loader says plainly that scx_loader starts no scheduler by
  itself: the scheduler is chosen in CachyOS Kernel Manager, and the System page shows the running
  one read-only.

### Profiles

| Profile | What |
|---|---|
| `reference` | As before, plus every phase-4 tweak whose check passes here. `andalus plan reference` still says "Nothing to change" |
| `andalus` | Fresh CachyOS → the Andalus reference PC. The Andalus preset (its apps + Free Download Manager), Klassy/Darkly/Material You/Bibata, `replace_defaults` + `set_defaults`, drivers, keyd, power profile, services, firewall, Bluetooth, NTSync, MangoHud layout, Brave policy + profile, `andalus-desktop`, `andalus-wallpapers` and `hello-autostart-off` |
| `gamer` | Includes the Gamer preset, drivers, ntsync, MangoHud config, gamemode group, performance, services, firewall, Bluetooth, Brave and `hello-autostart-off` |
| `minimal` | Drivers, firewall, CachyOS services, Bluetooth and `hello-autostart-off`; no apps, no desktop changes |

`andalus` leaves out `remove-orphans` on purpose. Here, that tweak would also remove
`ttf-fira-sans`, which the layouts use but no package depends on.

### Packaging

`package()` now also installs `data/tasks` and the files the tasks read under `/usr/share/andalus`:

- `dotfiles/`, without the reference machine's own KDE, monitor and panel files or Noctalia state;
- `icons/`;
- `packages/hidden-launcher-entries.txt`;
- `scripts/apply-shortcuts.py`;
- `scripts/wallpaper-exclude.txt`.

### Engine limits found

- A task's marker hashes only the task file. A change to `lib/common.sh`,
  `scripts/apply-shortcuts.py`, the dotfiles or the icons does not mark the task as needing to
  run again. The fix would be a hash over the files the task reads, or a version line in it.
- A `packages` action goes through pacman only, so AUR names (klassy, darkly-bin,
  kde-material-you-colors) have to be catalog apps. The tweaks name them in `requires_apps`.
- A package that is already installed as a dependency is not marked explicit. `remove-orphans`
  then still removes it, even when a selected tweak lists it. That is why `andalus` has no
  orphan cleanup.
- No unit test checks that each `script =` exists in `data/tasks`. This was checked by hand.
- After a task runs, the engine trusts its marker and never runs `--check` again. When a part
  could not be applied yet (Noctalia not running, Brave never started), the task exits 0 with a
  note, and only a changed task file brings it back.

## Still to do

- **Phase 3** is done ([docs/12](12-andalus-helper.md)): the helper, snapshots before every apply
  and the undo journal. The catalog's old `post_install_root` / `post_install_user` shell strings
  are gone; an app's extra steps are typed `setup` actions (the same types as tweaks).
- **Phase 4:** done above, except that the tasks are not yet converted into typed actions (for
  example `kconfig` and `default_app`), and there are no migrations yet.
