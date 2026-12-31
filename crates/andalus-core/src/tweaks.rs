//! Tweaks: named system or desktop settings made of typed actions (`data/tweaks/*.toml`).
//!
//! Every action can be *checked* without root and without changing anything; the plan lists the
//! actions whose check fails. There is deliberately no "run this shell snippet" action: the root
//! helper (phase 3) only executes these types, with their arguments validated.
use crate::l10n::{Arg, Text};
use crate::system::{output, System};
use crate::{data, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn list(&self) -> Vec<String> {
        match self {
            OneOrMany::One(s) => vec![s.clone()],
            OneOrMany::Many(v) => v.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitState {
    Enabled,
    Disabled,
    Masked,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// install / remove packages (pacman; AUR names go through paru)
    Packages {
        #[serde(default)]
        install: Vec<String>,
        #[serde(default)]
        remove: Vec<String>,
    },
    /// systemd unit state; `user = true` for user units
    Service {
        unit: String,
        state: UnitState,
        #[serde(default)]
        user: bool,
    },
    /// a whole file with the content of `source` (relative to the repository / data root)
    File {
        path: String,
        source: String,
        #[serde(default)]
        mode: Option<String>,
        /// earlier contents ([`task_hash`]) that stay as they are: the new one would take something
        /// from people who have it
        #[serde(default)]
        leave: Vec<String>,
    },
    /// one KDE config key (kwriteconfig6)
    Kconfig {
        file: String,
        group: OneOrMany,
        key: String,
        value: String,
    },
    /// add a keyboard layout to KDE's list ("ara") and keep every one that is there: someone's
    /// password may need them
    KeyboardLayout { add: String },
    /// power-profiles-daemon default profile
    PowerProfile { profile: String },
    /// add the user to a group (gamemode, docker, libvirt, ...)
    GroupAdd { group: String },
    /// Names in the network (`printer.local`) can be looked up ([`crate::hosts`]). Nothing to choose.
    PrinterNames,
    /// default application for a MIME type (xdg-mime, user)
    DefaultApp { desktop: String, mime: String },
    /// make an app the default for its role (data/catalog/roles.toml): the role's MIME types that
    /// its .desktop files list, plus KDE's browser / terminal setting. The .desktop files are
    /// looked up when the step runs, after the app is installed. Made by the plan, not by data.
    RoleDefault {
        role: crate::roles::Role,
        /// the app's name (shown)
        app: String,
        #[serde(default)]
        desktop: String,
        #[serde(default)]
        packages: Vec<String>,
        #[serde(default)]
        flatpak: String,
    },
    /// turn the ufw firewall on (default policy: deny incoming, allow outgoing)
    UfwEnable,
    /// CachyOS driver profiles for the detected hardware (`chwd --autoconfigure`)
    Drivers,
    /// remove orphaned packages (installed as dependencies, no longer needed; never protected ones)
    RemoveOrphans,
    /// a desktop task: `data/tasks/<script>` run once as the user (again when the script changes).
    /// Tasks get `ANDALUS_FILES` (the data root with dotfiles/, system/, ...) in their environment.
    Task { script: String },
    /// ufw: allow `ports` (e.g. "53317", "1714:1764") from the local network or a CIDR
    UfwAllow {
        ports: String,
        #[serde(default = "any")]
        proto: String,
        #[serde(default = "lan")]
        from: String,
        #[serde(default)]
        comment: String,
        /// only when one of these packages or Flatpak ids is installed (or about to be): the
        /// port of an app nobody uses stays closed
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        if_installed: Vec<String>,
    },
    /// one GSettings key of the session (`gsettings set`); `value` is GVariant text: `'Inter 10'`,
    /// `24`, `true`. A schema or key that is not installed makes the action Unavailable.
    Gsettings { schema: String, key: String, value: String },
    /// one `key = value` line of a user file (`~/…`: Ghostty's config, a TOML scalar of
    /// Noctalia's config, GTK's settings.ini). `section` "" = before any `[header]`. A missing file
    /// is left alone (nothing to configure) unless `create`.
    Keyfile {
        path: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        section: String,
        key: String,
        value: String,
        /// written between key and value on a new line (an existing line keeps its own spacing)
        #[serde(default = "eq_sep", skip_serializing_if = "is_eq_sep")]
        sep: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        create: bool,
    },
    /// a user file (`~/…`) rendered from `data/appearance/templates/<source>`, `{{name}}` replaced
    /// by `vars` (the Arabic fontconfig rule, CSS)
    Template {
        path: String,
        source: String,
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        vars: std::collections::BTreeMap<String, String>,
    },
    /// remove one KDE config key (kwriteconfig6 --delete)
    KconfigUnset { file: String, group: OneOrMany, key: String },
    /// a font role (`ui`: interface, menus, toolbars, smallest, window titles, GTK's interface
    /// font; `mono`: fixed width, GTK's monospace font): the family and/or the size, the other part
    /// kept from each key's current value
    Font {
        role: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        family: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        size: u32,
    },
    /// a Plasma theme applied live: `kind` colors (plasma-apply-colorscheme), cursor
    /// (plasma-apply-cursortheme), icons (plasma-changeicons), plasma (plasma-apply-desktoptheme).
    /// `name` "" keeps the current theme (a cursor size alone); `size` only for cursors.
    Theme {
        kind: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        size: u32,
    },
    /// the login screen (root, docs/14 §4.8; [`crate::login`]): SDDM or Plasma Login Manager.
    /// `theme` = an SDDM theme in /usr/share/sddm/themes (ignored by Plasma Login Manager, which
    /// has none); `sync` = copy the desktop's pointer, fonts, colours, icons and Plasma style to
    /// the greeter (read when the run starts, with this run's own picks on top); `reset` = take
    /// back what Andalus set, so the system's own login screen shows again
    LoginScreen {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        theme: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sync: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reset: bool,
    },
    /// the Plymouth boot splash (root): `plymouth-set-default-theme -R`, which rebuilds the
    /// initramfs (slow). Only where Plymouth is already in the boot image.
    Plymouth { theme: String },
    /// remove a user file (`~/…`); it is backed up first and Undo puts it back
    RemoveFile { path: String },
    /// the Andalus taskbar and its shell ([`crate::shell`]): `set` = bar (the style), position,
    /// visibility, size, or mode (Noctalia dark or light, and with it the colours of GTK apps)
    Shell { set: String, value: String },
}

fn eq_sep() -> String {
    " = ".into()
}
fn is_eq_sep(s: &str) -> bool {
    s == " = "
}
fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn any() -> String {
    "any".into()
}
fn lan() -> String {
    "lan".into()
}

/// What a look option shows before it is chosen (docs/14 §7): `kind` = font | icons | buttons |
/// cursor | colors | image, the rest is free-form (`family`, `theme`, `left`, `right`, `image`, …)
/// for the UI to read.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct Preview {
    pub kind: String,
    #[serde(flatten)]
    pub values: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Tweak {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    /// linutil-style flags shown as badges: root, package, removal, service, file, firewall,
    /// desktop, kernel, boot
    #[serde(default)]
    pub risk: Vec<String>,
    /// only applies when these packages are installed (or about to be)
    #[serde(default)]
    pub when_installed: Vec<String>,
    /// and one of these, for an app that comes as several packages (LocalSend: AUR or Flatpak)
    #[serde(default)]
    pub when_one_installed: Vec<String>,
    /// catalog apps this tweak needs (AUR theme apps, ...): the plan adds them whenever the tweak
    /// still has something to do
    #[serde(default)]
    pub requires_apps: Vec<String>,
    /// conditions ([`CONDITIONS`]) that must all hold here, else the tweak is unavailable (never
    /// planned): "not-laptop", "bluetooth-adapter", "no-ananicy"
    #[serde(default)]
    pub only_if: Vec<String>,
    /// conditions of which one holding means the tweak is already in effect another way
    /// ("ntsync-module": CachyOS loads ntsync itself, the package is for plain Arch)
    #[serde(default)]
    pub done_if: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(rename = "action", default)]
    pub actions: Vec<Action>,
    /// look options (data/appearance): the choice group it belongs to; choosing it replaces the
    /// other options of the group (see [`crate::look`])
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    /// the group's stock option (Plasma's / GTK's own value): what "KDE defaults" picks
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
    /// where it works: "kde" (KDE Plasma 6), "gtk" (GTK settings, any desktop), "any"; empty = any
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub desktops: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<Preview>,
    /// a community package with few users (few AUR votes): shown with a badge
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub community: bool,
    /// other tweaks this one brings, planned before it: tweak ids, or `look:<preset>` for every
    /// option of a look preset (the Andalus desktop includes `look:andalus`)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub includes: Vec<String>,
    /// session notifications after a run that changed this tweak ([`crate::settings::NOTIFY`]),
    /// beyond the ones its keys imply
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notify: Vec<String>,
    /// what must be on this PC before the option is written ([`part_here`]): "deco:org.kde.klassy",
    /// "style:Darkly", "icons:Win11", "bin:klassy-settings", … A package that failed to install (an
    /// AUR build) would otherwise leave the names of themes that are not there
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    /// options of the same group to use instead when a part is missing, the first that can
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallback: Vec<String>,
    /// `includes` resolved to tweak ids, nested includes first (filled by [`load`])
    #[serde(skip)]
    pub included: Vec<String>,
}

/// A whole tweak's state on this PC (`Tweak::state`).
#[derive(Debug, Clone, PartialEq)]
pub enum TweakState {
    /// every action already in the wanted state (or a `done_if` holds)
    Applied,
    /// these changes are needed
    Needed(Vec<Text>),
    /// some checks cannot be made without root
    Unknown(Vec<Text>),
    /// needs these packages first (`when_installed`)
    NotApplicable(Vec<String>),
    /// this PC cannot do it (an `only_if` fails, e.g. no "performance" power profile)
    Unavailable(Vec<Text>),
}

/// The result of one action's check.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum Check {
    /// already in the wanted state
    Ok,
    /// needs this change
    Needed(Text),
    /// cannot tell without root (or the tool is missing)
    Unknown(Text),
    /// this hardware cannot do it (e.g. no "performance" power profile): skipped, never planned
    Unavailable(Text),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TweakFile {
    #[serde(default)]
    tweak: Vec<Tweak>,
    /// (data/appearance: read by [`crate::look::load`])
    #[serde(default, rename = "section")]
    _section: serde::de::IgnoredAny,
    #[serde(default, rename = "choice")]
    _choice: serde::de::IgnoredAny,
    #[serde(default, rename = "preset")]
    _preset: serde::de::IgnoredAny,
}

/// Every tweak: `data/tweaks/*.toml`, then the look options of `data/appearance/*.toml`, with
/// `includes` resolved.
pub fn load() -> Result<Vec<Tweak>> {
    let mut v = vec![];
    let files = data::tomls(&data::dir().join("tweaks")).into_iter().chain(data::tomls(&data::dir().join("appearance")));
    for p in files {
        let f: TweakFile = data::read_toml(&p)?;
        v.extend(f.tweak);
    }
    let mut ids = std::collections::BTreeSet::new();
    for t in &v {
        if !ids.insert(t.id.clone()) {
            return Err(format!("duplicate tweak id '{}'", t.id));
        }
        if t.actions.is_empty() && t.includes.is_empty() {
            return Err(format!("tweak '{}' has no action", t.id));
        }
        if let Some(c) = t.only_if.iter().chain(&t.done_if).find(|c| !CONDITIONS.contains(&c.as_str())) {
            return Err(format!("tweak '{}': unknown condition '{c}'", t.id));
        }
        if let Some(n) = t.notify.iter().find(|n| !crate::settings::NOTIFY.contains(&n.as_str())) {
            return Err(format!("tweak '{}': unknown notification '{n}'", t.id));
        }
        if let Some(d) = t.desktops.iter().find(|d| !["kde", "gtk", "any"].contains(&d.as_str())) {
            return Err(format!("tweak '{}': unknown desktop '{d}' (kde, gtk, any)", t.id));
        }
        if let Some(p) = t.parts.iter().find(|p| part_here(p).is_none()) {
            return Err(format!("tweak '{}': unknown part '{p}'", t.id));
        }
        for a in &t.actions {
            a.validate().map_err(|e| format!("tweak '{}': {e}", t.id))?;
        }
    }
    resolve_includes(&mut v)?;
    Ok(v)
}

/// Fill [`Tweak::included`]: `look:<preset>` → the preset's picks; nested includes first, each id
/// once; unknown ids and loops are errors.
pub fn resolve_includes(v: &mut [Tweak]) -> Result<()> {
    if v.iter().all(|t| t.includes.is_empty()) {
        return Ok(());
    }
    let look = crate::look::load()?;
    let direct: std::collections::HashMap<String, Vec<String>> = v.iter().map(|t| (t.id.clone(), t.includes.clone())).collect();
    fn walk(id: &str, direct: &std::collections::HashMap<String, Vec<String>>, look: &crate::look::Look, out: &mut Vec<String>, path: &mut Vec<String>) -> Result<()> {
        if path.iter().any(|p| p == id) {
            return Err(format!("tweak includes loop: {} -> {id}", path.join(" -> ")));
        }
        path.push(id.to_string());
        for inc in direct.get(id).map(Vec::as_slice).unwrap_or(&[]) {
            let ids: Vec<String> = match inc.strip_prefix("look:") {
                Some(p) => look.picks(p)?,
                None => vec![inc.clone()],
            };
            for i in ids {
                if !direct.contains_key(&i) {
                    return Err(format!("tweak '{id}': includes unknown tweak '{i}'"));
                }
                walk(&i, direct, look, out, path)?;
                if !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        path.pop();
        Ok(())
    }
    for t in v.iter_mut() {
        let mut out = vec![];
        walk(&t.id, &direct, &look, &mut out, &mut vec![])?;
        t.included = out;
    }
    Ok(())
}

/// Tweaks plus one synthetic tweak `app:<id>` per catalog app with `setup` actions (applied when
/// the app is installed), so the helper can validate file actions of both the same way.
pub fn with_apps(mut tweaks: Vec<Tweak>, cat: &crate::catalog::Catalog) -> Vec<Tweak> {
    for a in cat.apps.iter().filter(|a| !a.setup.is_empty()) {
        tweaks.push(Tweak {
            id: format!("app:{}", a.id),
            name: format!("{}: setup", a.name),
            description: format!("Set up {} after installing it", a.name),
            category: "apps".into(),
            actions: a.setup.clone(),
            ..Default::default()
        });
    }
    tweaks
}

/// The tables of `chwd --list` / `--list-installed`: one entry per `>` heading (a device, or
/// "Installed profiles") with the profile names of its table, in chwd's order (highest priority
/// first). The header row is skipped by its position (the rows before the `╞` line), not by its
/// text, so a translated header ("الاسم") is never taken for a profile.
pub fn chwd_tables(t: &str) -> Vec<(String, Vec<String>)> {
    let mut v: Vec<(String, Vec<String>)> = vec![];
    let mut header = false;
    for l in t.lines() {
        let l = l.trim_end();
        if let Some(h) = l.strip_prefix('>') {
            v.push((h.trim().trim_end_matches(':').to_string(), vec![]));
        } else if l.starts_with('╭') {
            header = true;
        } else if l.starts_with('╞') {
            header = false;
        } else if let Some(row) = l.strip_prefix('│') {
            if header {
                continue;
            }
            let name = row.split('┆').next().unwrap_or("").trim().trim_end_matches('│').trim().to_string();
            if name.is_empty() {
                continue;
            }
            if v.is_empty() {
                v.push((String::new(), vec![]));
            }
            if let Some(last) = v.last_mut() {
                last.1.push(name);
            }
        }
    }
    v
}

/// Every profile name in a chwd table (`chwd --list-installed`).
pub fn chwd_names(t: &str) -> Vec<String> {
    chwd_tables(t).into_iter().flat_map(|(_, rows)| rows).collect()
}

/// The devices of `chwd --list` that have no driver profile installed: for each, its best profile
/// (the first row). A device counts as served when *any* of its profiles is installed (a hybrid
/// laptop's NVIDIA GPU may run the open or the proprietary profile; both are fine). The generic
/// `fallback` profile never counts, either way.
pub fn chwd_missing(list: &str, installed: &[String]) -> Vec<String> {
    let mut v = vec![];
    for (_, rows) in chwd_tables(list) {
        let real: Vec<&String> = rows.iter().filter(|r| r.as_str() != "fallback").collect();
        let Some(best) = real.first() else { continue };
        if !real.iter().any(|r| installed.contains(r)) && !v.contains(*best) {
            v.push((*best).clone());
        }
    }
    v
}

/// Where chwd notes the profiles it installed (world-readable): `<bus>/<kind>/profiles.toml`.
const CHWD_LOCAL: &str = "/var/lib/chwd/local";

/// chwd's own record of what it installed, read without starting chwd (it goes through every PCI
/// device, which can wake a sleeping graphics card): profile name → the vendors it is for ("1002").
/// None: there is no record, or it is written another way.
fn chwd_record(dir: &std::path::Path) -> Option<Vec<(String, String)>> {
    if !dir.is_dir() {
        return None;
    }
    let mut v: Vec<(i64, String, String)> = vec![];
    for kind in std::fs::read_dir(dir).ok()?.flatten().filter_map(|b| std::fs::read_dir(b.path()).ok()).flat_map(|r| r.flatten()) {
        let Ok(text) = std::fs::read_to_string(kind.path().join("profiles.toml")) else { continue };
        for (name, t) in text.parse::<toml::Table>().ok()? {
            let t = t.as_table()?;
            let vendors = t.get("vendor_ids").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
            v.push((t.get("priority").and_then(|x| x.as_integer()).unwrap_or(0), name, vendors));
        }
    }
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Some(v.into_iter().map(|(_, n, d)| (n, d)).collect())
}

/// Every graphics card has a driver profile for its maker, by the records alone, and one of the
/// cards sleeps: then chwd is not asked (it would wake it for nothing).
fn drivers_known_good(cards: &[crate::sensors::Card], record: &[(String, String)]) -> bool {
    let served = |vendor: &str| record.iter().any(|(n, v)| n != "fallback" && v.split_whitespace().any(|x| x == vendor));
    cards.iter().any(|c| c.asleep) && cards.iter().all(|c| served(&c.vendor))
}

/// Installed chwd profiles (None: chwd is missing or failed). Always in the C locale.
pub fn chwd_installed() -> Option<Vec<String>> {
    if !crate::system::have("chwd") {
        return None;
    }
    if let Some(r) = chwd_record(std::path::Path::new(CHWD_LOCAL)) {
        return Some(r.into_iter().map(|(n, _)| n).collect());
    }
    crate::system::output_c("chwd", &["--list-installed"], 15).map(|t| chwd_names(&t))
}

/// One state for a tweak and the tweaks it includes: Needed if any part is (their reasons
/// together), then Unknown, then Unavailable (only when nothing else is left), else Applied.
/// Included parts that are not applicable here (a KDE option on GNOME) do not count.
pub fn combine_states(own: TweakState, included: Vec<TweakState>) -> TweakState {
    let (mut needed, mut unknown, mut unavailable) = (vec![], vec![], vec![]);
    for s in std::iter::once(own).chain(included) {
        match s {
            TweakState::Needed(v) => needed.extend(v),
            TweakState::Unknown(v) => unknown.extend(v),
            TweakState::Unavailable(v) => unavailable.extend(v),
            TweakState::Applied | TweakState::NotApplicable(_) => {}
        }
    }
    if !needed.is_empty() {
        TweakState::Needed(needed)
    } else if !unknown.is_empty() {
        TweakState::Unknown(unknown)
    } else if !unavailable.is_empty() {
        TweakState::Unavailable(unavailable)
    } else {
        TweakState::Applied
    }
}

const KEYD_CONF: &str = "/etc/keyd/default.conf";

/// A keyd configuration that is not Andalus's (every version of ours starts with this line).
pub fn foreign_keyd(text: &str) -> bool {
    !text.trim().is_empty() && !text.starts_with("# keyd: tap Win alone")
}

/// keyd here is set up by the person: `default.conf` is theirs, or there is another file (a keyboard
/// may be named in one file only, and ours is for all of them).
pub fn own_keyd(dir: &std::path::Path) -> Option<String> {
    let mut v: Vec<std::path::PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "conf")).collect();
    v.sort();
    v.into_iter()
        .find(|p| if p.ends_with("default.conf") { std::fs::read_to_string(p).is_ok_and(|t| foreign_keyd(&t)) } else { true })
        .map(|p| p.to_string_lossy().to_string())
}

/// Conditions a tweak can name in `only_if` (else it is Unavailable here) and `done_if` (when one
/// holds, the tweak counts as applied whatever its actions say).
pub const CONDITIONS: &[&str] = &["not-laptop", "bluetooth-adapter", "no-ananicy", "ntsync-module", "andalus-studio", "plasma6", "cachyos-repos", "kde-login", "sddm", "plymouth", "no-other-power-tool", "no-other-firewall", "no-remote-access", "andalus-taskbar", "power-modes", "two-graphics-cards"];

fn no_taskbar() -> Text {
    t!("cond_no_taskbar", "needs the Andalus taskbar (the Noctalia shell with Andalus Studio), which is not set up here: choose the Andalus desktop first")
}

/// Is a part an option needs ([`Tweak::parts`]) on this PC? None: not a kind of part.
pub fn part_here(part: &str) -> Option<bool> {
    let (kind, name) = part.split_once(':').filter(|(_, n)| !n.is_empty() && !n.contains('/'))?;
    let home = data::home();
    let any = |dirs: &[&str], tail: &str| dirs.iter().any(|d| home.join(d).join(tail).exists()) || dirs.iter().any(|d| std::path::Path::new("/usr").join(d.trim_start_matches(".local/")).join(tail).exists());
    let qt = |tail: String| ["/usr/lib/qt6/plugins", "/usr/lib/plugins"].iter().any(|d| std::path::Path::new(d).join(&tail).exists());
    Some(match kind {
        "bin" => crate::system::have(name),
        "deco" => qt(format!("org.kde.kdecoration3/{name}.so")),
        "style" => {
            let n = name.to_lowercase();
            // (Kvantum's plugin has a name of its own)
            qt(format!("styles/{n}6.so")) || qt(format!("styles/{n}.so")) || qt(format!("styles/lib{n}.so"))
        }
        "icons" => home.join(".icons").join(name).join("index.theme").exists() || any(&[".local/share/icons"], &format!("{name}/index.theme")),
        "cursor" => home.join(".icons").join(name).join("cursors").exists() || any(&[".local/share/icons"], &format!("{name}/cursors")),
        "colors" => any(&[".local/share/color-schemes"], &format!("{name}.colors")),
        "plasma" => any(&[".local/share/plasma/desktoptheme"], &format!("{name}/metadata.json")) || any(&[".local/share/plasma/desktoptheme"], &format!("{name}/metadata.desktop")),
        "gtk" => home.join(".themes").join(name).exists() || any(&[".local/share/themes"], name),
        _ => return None,
    })
}

impl Tweak {
    /// It only changes lines of a file that is not here (the settings of a terminal nobody
    /// installed): nothing to do, so nothing can be missing.
    fn idle(&self) -> bool {
        let gone = |a: &Action| matches!(a, Action::Keyfile { path, create: false, .. } if crate::settings::user_path(path).is_some_and(|p| !p.exists()));
        !self.actions.is_empty() && self.actions.iter().all(gone)
    }

    /// The first part of the option that is not on this PC.
    pub fn missing_part(&self) -> Option<&str> {
        if self.parts.is_empty() || self.idle() {
            return None;
        }
        self.parts.iter().map(String::as_str).find(|p| part_here(p) == Some(false))
    }
}

/// A KDE Plasma 6 session (or at least Plasma 6's config tools): `XDG_CURRENT_DESKTOP` names KDE
/// and kwriteconfig6 is installed. `ANDALUS_FAKE_DESKTOP=gnome|kde` pretends (tests, screenshots).
pub fn plasma6() -> bool {
    match std::env::var("ANDALUS_FAKE_DESKTOP").ok().as_deref() {
        Some("kde") => return true,
        Some(d) if !d.is_empty() => return false,
        _ => {}
    }
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|x| x.eq_ignore_ascii_case("KDE"))) && crate::system::have("kwriteconfig6")
}

/// Desktop tasks that only work when a condition holds: their action is Unavailable (with the
/// condition's reason) instead of failing at apply time.
const TASK_NEEDS: &[(&str, &str)] = &[("andalus-desktop.sh", "andalus-studio")];

/// The Andalus Studio app (`andalus-desktop`, from the andalus-studio package, or a build of the
/// repository in ~/.local/bin) is installed. `ANDALUS_CENTER_FAKE_NO_STUDIO=1` pretends it is not
/// (screenshots and UI tests).
pub fn studio_installed() -> bool {
    if std::env::var_os("ANDALUS_CENTER_FAKE_NO_STUDIO").is_some_and(|v| !v.is_empty() && v != "0") {
        return false;
    }
    data::home().join(".local/bin/andalus-desktop").is_file() || crate::system::have("andalus-desktop")
}

fn dir_has_entries(p: &str) -> bool {
    std::fs::read_dir(p).is_ok_and(|mut rd| rd.next().is_some())
}

/// A modules-load.d file anywhere systemd reads them names the module.
fn module_autoloaded(m: &str) -> bool {
    ["/etc/modules-load.d", "/run/modules-load.d", "/usr/lib/modules-load.d"].iter().any(|d| {
        std::fs::read_dir(d).is_ok_and(|rd| {
            rd.flatten().any(|e| std::fs::read_to_string(e.path()).is_ok_and(|t| t.lines().any(|l| l.split('#').next().unwrap_or("").trim() == m)))
        })
    })
}

/// Tools that set the same power settings as power-profiles-daemon: (package, its service). Starting
/// power-profiles-daemon stops them (its unit names them in `Conflicts=`), and two of them at once
/// overwrite each other. tlp-pd and tuned-ppd also answer in power-profiles-daemon's place.
const POWER_TOOLS: &[(&str, &str)] = &[
    ("tlp", "tlp.service"),
    ("tlp-pd", "tlp-pd.service"),
    ("tuned", "tuned.service"),
    ("tuned-ppd", "tuned-ppd.service"),
    ("auto-cpufreq", "auto-cpufreq.service"),
    ("system76-power", "com.system76.PowerDaemon.service"),
    ("system76-power", "system76-power.service"),
    ("laptop-mode-tools", "laptop-mode.service"),
    ("watt", "watt.service"),
];

const FIREWALLS: &[(&str, &str)] = &[("firewalld", "firewalld.service")];

/// The first of these tools that is in charge here: its service is enabled, or running now. A
/// package that only lies there unused changes nothing.
fn other_tool(list: &[(&'static str, &str)], sys: &System) -> Option<&'static str> {
    list.iter().find(|(_, unit)| sys.service_enabled(unit, false) || unit_running(unit)).map(|(p, _)| *p)
}

/// systemd keeps a control group for every running service: no process is started to ask.
fn unit_running(unit: &str) -> bool {
    std::path::Path::new("/sys/fs/cgroup/system.slice").join(unit).is_dir()
}

/// A unit's state as `systemctl show` gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitNow {
    /// `UnitFileState`, as `is-enabled` prints it; empty: no such unit
    pub enabled: String,
    /// `ActiveState`: active, inactive, failed, activating, …
    pub active: String,
}

impl UnitNow {
    pub fn read(unit: &str, user: bool) -> Option<UnitNow> {
        let mut a = vec!["show", "--property=UnitFileState,ActiveState"];
        if user {
            a.insert(0, "--user");
        }
        a.extend(["--", unit]);
        crate::system::output_c("systemctl", &a, 5).map(|t| UnitNow::parse(&t))
    }
    pub fn parse(t: &str) -> UnitNow {
        let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").trim().to_string();
        UnitNow { enabled: get("UnitFileState="), active: get("ActiveState=") }
    }
    /// It runs now (or is about to).
    pub fn running(&self) -> bool {
        matches!(self.active.as_str(), "active" | "activating" | "reloading" | "refreshing")
    }
}

/// Can power-profiles-daemon offer "performance" here? It takes it from the firmware's modes or from
/// the processor's driver.
fn performance_mode(root: &std::path::Path) -> bool {
    ["sys/firmware/acpi/platform_profile_choices", "sys/devices/system/cpu/cpufreq/policy0/energy_performance_available_preferences"].iter().any(|f| std::fs::read_to_string(root.join(f)).is_ok_and(|t| t.split_whitespace().any(|w| w == "performance")))
}

/// `Err(why)` when the condition does not hold.
pub fn condition(name: &str, sys: &System) -> std::result::Result<(), Text> {
    match name {
        // by its case or by a battery of its own: a handheld or a laptop whose firmware does not
        // say what it is counts too
        "not-laptop" => {
            if crate::sensors::laptop() { Err(t!("cond_laptop", "this PC runs on a battery: this setting would drain it and heat the PC up")) } else { Ok(()) }
        }
        // switching a firewall on would lock out whoever reaches this PC over SSH
        "no-remote-access" => {
            let on = std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|t| t.lines().any(|l| l.trim() == "ENABLED=yes"));
            let ssh = ["sshd.service", "sshd.socket"].iter().any(|u| sys.service_enabled(u, false) || unit_running(u));
            if ssh && !on {
                Err(t!("cond_ssh", "this PC accepts SSH connections, and switching the firewall on would cut them off. To switch it on yourself, first allow the port your SSH uses (22 unless you changed it): {}", "sudo ufw allow 22/tcp && sudo ufw enable"))
            } else {
                Ok(())
            }
        }
        "bluetooth-adapter" => {
            if dir_has_entries("/sys/class/bluetooth") { Ok(()) } else { Err(t!("cond_no_bluetooth", "no Bluetooth adapter found")) }
        }
        "no-ananicy" => {
            if sys.service_enabled("ananicy-cpp.service", false) {
                Err(t!("cond_ananicy", "ananicy-cpp is on: CachyOS advises against GameMode with it (both change process priorities); use game-performance instead"))
            } else {
                Ok(())
            }
        }
        "no-other-power-tool" => match other_tool(POWER_TOOLS, sys) {
            Some(t) => Err(t!("cond_power_tool", "{} already manages the power settings here: only one tool may, so Andalus leaves it in charge", t)),
            None => Ok(()),
        },
        "no-other-firewall" => match other_tool(FIREWALLS, sys) {
            Some(t) => Err(t!("cond_firewall", "{} is already the firewall here: two firewalls get in each other's way, so Andalus leaves it in charge", t)),
            None => Ok(()),
        },
        "power-modes" => {
            if performance_mode(&crate::live::root()) { Ok(()) } else { Err(t!("cond_power_modes", "this PC offers no power mode Performance")) }
        }
        "two-graphics-cards" => {
            if crate::gameready::second_card(&crate::live::root()).is_some() { Ok(()) } else { Err(t!("cond_two_cards", "for a laptop with an NVIDIA card and a second graphics card")) }
        }
        "ntsync-module" => {
            if std::path::Path::new("/dev/ntsync").exists() || module_autoloaded("ntsync") { Ok(()) } else { Err(t!("cond_ntsync", "the ntsync module is not loaded at boot")) }
        }
        "andalus-studio" => {
            if studio_installed() {
                Ok(())
            } else {
                Err(t!(
                    "cond_no_studio",
                    "needs the Andalus Studio app, which is not installed: get the andalus-studio package from the Andalus releases on GitHub, or build it with makepkg in packaging/arch"
                ))
            }
        }
        "andalus-taskbar" => {
            if crate::shell::here() { Ok(()) } else { Err(no_taskbar()) }
        }
        "plasma6" => {
            if plasma6() { Ok(()) } else { Err(t!("cond_no_plasma6", "needs KDE Plasma 6")) }
        }
        "kde-login" => match crate::login::manager() {
            Some(_) => Ok(()),
            None => Err(t!("cond_no_kde_login", "the login screen is not SDDM or Plasma Login Manager")),
        },
        "sddm" => match crate::login::manager() {
            Some(crate::login::Manager::Sddm) => Ok(()),
            _ => Err(t!("cond_no_sddm", "SDDM is not the login screen here")),
        },
        "plymouth" => crate::login::plymouth_in_use(std::path::Path::new("/")).map_err(|why| t!("no_plymouth", "the boot splash needs Plymouth in the boot image ({})", why)),
        "cachyos-repos" => {
            if sys.repo_of.values().any(|r| r.starts_with("cachyos")) { Ok(()) } else { Err(t!("cond_no_cachyos", "needs the CachyOS repositories")) }
        }
        other => Err(t!("cond_unknown", "unknown condition {}", format!("{other:?}"))),
    }
}

/// Any of these packages (or Flatpak ids) installed, or about to be.
pub fn any_installed(sys: &System, list: &[String], incoming: &std::collections::BTreeSet<String>) -> bool {
    list.is_empty() || list.iter().any(|p| sys.installed(p) || sys.flatpaks.contains(p) || incoming.contains(p))
}

/// Every package a setting or a look installs. Nothing depends on such a font or theme, so pacman
/// calls it an orphan while the desktop is written in it.
pub fn named_packages() -> &'static std::collections::BTreeSet<String> {
    static NAMED: std::sync::OnceLock<std::collections::BTreeSet<String>> = std::sync::OnceLock::new();
    NAMED.get_or_init(|| {
        let of = |a: &Action| if let Action::Packages { install, .. } = a { install.clone() } else { vec![] };
        load().unwrap_or_default().iter().flat_map(|t| t.actions.iter().flat_map(of)).collect()
    })
}

/// Those of `pacman -Qdtq` that may go: neither the system's nor `named`.
pub fn orphans<'a>(said: &'a str, named: &std::collections::BTreeSet<String>) -> Vec<&'a str> {
    said.split_whitespace().filter(|p| !crate::job::protected(p) && !named.contains(*p)).collect()
}

/// The settings of KDE Material You Colors, but for how often it looks (every 2 s until Andalus 0.21):
/// no reason to call a look that is in use changed.
fn same_but_pace(a: &str, b: &str) -> bool {
    let rest = |t: &str| t.lines().filter(|l| !l.starts_with("main_loop_delay")).map(str::to_string).collect::<Vec<_>>();
    rest(a) == rest(b)
}

/// `bash <task> --check` with a 30 s limit; the exit code. Only the code is read, so a task may stop
/// at its first difference (`ANDALUS_CHECK_QUICK`; listing them all is for a check run by hand).
fn task_check(p: &std::path::Path) -> Option<i32> {
    let mut c = std::process::Command::new("bash")
        .arg(p)
        .arg("--check")
        .env("ANDALUS_FILES", data::files_root())
        .env("ANDALUS_DATA", data::dir())
        .env("ANDALUS_CHECK_QUICK", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    // most checks end within a few ms: look again soon at first, then every 20 ms
    let mut nap = 1;
    loop {
        match c.try_wait() {
            Ok(Some(st)) => return st.code(),
            Ok(None) if start.elapsed().as_secs() < 30 => {
                std::thread::sleep(std::time::Duration::from_millis(nap));
                nap = (nap * 2).min(20);
            }
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return None;
            }
        }
    }
}

pub fn task_hash(b: &[u8]) -> String {
    format!("{:016x}", b.iter().fold(0xcbf29ce484222325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100000001b3)))
}

pub fn task_marker(script: &str) -> PathBuf {
    crate::state::dir().join("tasks").join(format!("{script}.done"))
}

/// The task can put back what it changed (`--undo`): its script sets `TASK_CAN_UNDO=1` on a line
/// of its own before it sources lib/common.sh.
pub fn task_can_undo(script: &str) -> bool {
    valid_task(script) && std::fs::read_to_string(data::dir().join("tasks").join(script)).is_ok_and(|t| script_can_undo(&t))
}

/// The task keeps a record of the desktop from before it (`records` of lib/common.sh).
pub fn task_records(script: &str) -> bool {
    valid_task(script) && std::fs::read_to_string(data::dir().join("tasks").join(script)).is_ok_and(|t| t.lines().any(|l| l.trim_start().starts_with("records \"")))
}

/// What people call a task, and why it has no undo (data/tasks/tasks.toml).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskInfo {
    /// The script's name without ".sh".
    pub id: String,
    pub name: String,
    /// Why Undo leaves it: only for a task without `--undo`.
    #[serde(default)]
    pub no_undo: String,
}

/// Every task's [`TaskInfo`].
pub fn task_infos() -> Result<Vec<TaskInfo>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct File {
        task: Vec<TaskInfo>,
    }
    Ok(data::read_toml::<File>(&data::dir().join("tasks/tasks.toml"))?.task)
}

pub fn task_info(id: &str) -> Option<TaskInfo> {
    let id = data::current_id("task", id);
    task_infos().ok()?.into_iter().find(|t| t.id == id)
}

fn script_can_undo(text: &str) -> bool {
    text.lines().take_while(|l| !l.trim_start().starts_with("source ")).any(|l| l.trim() == "TASK_CAN_UNDO=1")
}

/// Task scripts: a plain file name in data/tasks (no path).
pub fn valid_task(script: &str) -> bool {
    !script.is_empty() && script.len() <= 64 && script.ends_with(".sh") && script.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) && !script.starts_with('.')
}

pub fn source_path(source: &str) -> PathBuf {
    data::files_root().join(source)
}

fn private_net(cidr: &str) -> bool {
    let ip = cidr.split('/').next().unwrap_or("");
    let o: Vec<u8> = ip.split('.').filter_map(|x| x.parse().ok()).collect();
    o.len() == 4 && (o[0] == 10 || (o[0] == 172 && (16..32).contains(&o[1])) || (o[0] == 192 && o[1] == 168))
}

/// power-profiles-daemon's saved state (world-readable): the profile chosen last, which it
/// restores at boot.
pub const PPD_STATE: &str = "/var/lib/power-profiles-daemon/state.ini";

/// `Profile=` of the `[State]` group of [`PPD_STATE`].
pub fn saved_power_profile(ini: &str) -> Option<String> {
    let mut in_state = false;
    for l in ini.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            in_state = l == "[State]";
        } else if in_state {
            if let Some(v) = l.strip_prefix("Profile=") {
                let v = v.trim();
                return (!v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then(|| v.to_string());
            }
        }
    }
    None
}

/// Profile names in `powerprofilesctl list` ("* performance:" / "  balanced:"; the indented
/// "CpuDriver: …" lines below each are details).
pub fn power_profiles(list: &str) -> Vec<String> {
    list.lines()
        .map(|l| l.strip_prefix('*').unwrap_or(l))
        .filter(|l| l.len() - l.trim_start().len() <= 2)
        .filter_map(|l| l.trim().strip_suffix(':'))
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .map(str::to_string)
        .collect()
}

/// A property of the power-profiles daemon, as busctl's JSON. The daemon's own tool is a Python
/// program (70 ms of processor time for each question); this is the same question.
fn power_property(name: &str) -> Option<serde_json::Value> {
    ["org.freedesktop.UPower.PowerProfiles", "net.hadess.PowerProfiles"].iter().find_map(|n| {
        let path = format!("/{}", n.replace('.', "/"));
        let said = output("busctl", &["--system", "--json=short", "--timeout=5", "get-property", n, &path, n, name], 6)?;
        Some(serde_json::from_str::<serde_json::Value>(&said).ok()?.get("data")?.clone())
    })
}

/// The power profile in use now.
fn power_profile() -> Option<String> {
    power_property("ActiveProfile").and_then(|v| v.as_str().map(str::to_string)).or_else(|| output("powerprofilesctl", &["get"], 5))
}

/// The power profiles this machine offers.
fn power_profiles_offered() -> Vec<String> {
    match power_property("Profiles").as_ref().map(power_profiles_in) {
        Some(l) if !l.is_empty() => l,
        _ => power_profiles(&output("powerprofilesctl", &["list"], 5).unwrap_or_default()),
    }
}

fn power_profiles_in(v: &serde_json::Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|p| p.get("Profile")?.get("data")?.as_str().map(str::to_string)).collect()
}

/// `xdg-mime default <desktop> <mime>`, the way that works on every desktop. On KDE Plasma 6 the
/// command takes its KDE branch, which calls `qtpaths`, and a fresh install may not have it
/// ("qtpaths: command not found"); the generic branch writes the same file,
/// `~/.config/mimeapps.list` ([Default Applications], which KDE reads too).
pub fn xdg_mime_default(desktop: &str, mime: &str) -> std::process::Command {
    let mut c = std::process::Command::new("xdg-mime");
    c.args(["default", desktop, mime]).env_remove("KDE_SESSION_VERSION").env_remove("KDE_FULL_SESSION").env("XDG_CURRENT_DESKTOP", "X-Generic");
    c
}

/// The user's default app for a MIME type ("" = none); None when xdg-mime is missing. Queries keep
/// the real desktop: on Plasma 6 they already use the generic lookup, and they must still see the
/// desktop's own list (kde-mimeapps.list).
pub fn xdg_mime_query(mime: &str) -> Option<String> {
    let o = std::process::Command::new("xdg-mime").args(["query", "default", mime]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// "any" in words, "tcp"/"udp" as they are.
pub fn proto_arg(proto: &str) -> Arg {
    if proto == "any" { Arg::Text(t!("proto_any", "any")) } else { Arg::from(proto) }
}

fn j(v: &[impl AsRef<str>]) -> String {
    v.iter().map(AsRef::as_ref).collect::<Vec<&str>>().join(" ")
}

/// "install a b; remove c" (either part may be missing).
pub fn packages_text(install: &[impl AsRef<str>], remove: &[impl AsRef<str>]) -> Text {
    match (install.is_empty(), remove.is_empty()) {
        (false, false) => t!("pkg_install_remove", "install {}; remove {}", j(install), j(remove)),
        (false, true) => t!("pkg_install", "install {}", j(install)),
        (true, false) => t!("pkg_remove", "remove {}", j(remove)),
        (true, true) => t!("pkg_none", ""),
    }
}

impl Action {
    /// Identity for de-duplication: two selected tweaks (or an app's setup) with the same action
    /// do it once. A firewall rule is the same rule whatever its comment says.
    pub fn dedup_key(&self) -> String {
        match self {
            Action::UfwAllow { ports, proto, from, .. } => format!("ufw_allow|{ports}|{proto}|{from}"),
            other => serde_json::to_string(other).unwrap_or_else(|_| other.describe()),
        }
    }

    /// True when the action needs root to apply.
    pub fn needs_root(&self) -> bool {
        match self {
            Action::Packages { .. } | Action::PowerProfile { .. } | Action::UfwAllow { .. } | Action::GroupAdd { .. } | Action::UfwEnable | Action::PrinterNames => true,
            Action::DefaultApp { .. } | Action::RoleDefault { .. } | Action::Task { .. } => false,
            Action::Drivers | Action::RemoveOrphans => true,
            Action::Service { user, .. } => !user,
            Action::File { path, .. } => !path.starts_with("~/"),
            Action::Kconfig { .. } | Action::KconfigUnset { .. } | Action::Gsettings { .. } | Action::Keyfile { .. } | Action::Template { .. } | Action::Font { .. } | Action::Theme { .. } | Action::KeyboardLayout { .. } => false,
            Action::LoginScreen { .. } | Action::Plymouth { .. } => true,
            Action::RemoveFile { .. } | Action::Shell { .. } => false,
        }
    }

    /// `value = "@dark(a|b)"` of a gsettings key, a file's line or a shell setting: `a` while the
    /// desktop's colours are dark, else `b` (Plasma's own GTK theme has both, and follows them).
    /// The action with the value that counts, for `dark` or for the colours in effect now; None: it
    /// has one value whatever the colours.
    pub fn by_colours(&self, dark: Option<bool>) -> Option<Action> {
        let mut a = self.clone();
        let (Action::Gsettings { value, .. } | Action::Keyfile { value, .. } | Action::Shell { value, .. }) = &mut a else { return None };
        let (d, l) = value.strip_prefix("@dark(")?.strip_suffix(')')?.split_once('|')?;
        *value = if dark.unwrap_or_else(crate::settings::dark_colours) { d } else { l }.to_string();
        Some(a)
    }

    /// Data checks made when the tweaks load: names that become command arguments or file paths.
    pub fn validate(&self) -> std::result::Result<(), String> {
        if let (Some(d), Some(l)) = (self.by_colours(Some(true)), self.by_colours(Some(false))) {
            return d.validate().and_then(|_| l.validate());
        }
        use crate::settings as st;
        match self {
            Action::KeyboardLayout { add } if add.is_empty() || !add.bytes().all(|b| b.is_ascii_lowercase()) => return Err(format!("bad keyboard layout {add:?}")),
            Action::Keyfile { path, key, value, sep, .. } => {
                if st::user_path(path).is_none() {
                    return Err(format!("keyfile path must be ~/…: {path}"));
                }
                if key.is_empty() || key.contains(['=', '\n']) || value.contains('\n') || !sep.contains('=') {
                    return Err(format!("bad keyfile line {key:?} {value:?}"));
                }
            }
            Action::Template { path, source, vars } => {
                if st::user_path(path).is_none() {
                    return Err(format!("template path must be ~/…: {path}"));
                }
                match st::template_path(source) {
                    Some(p) if p.is_file() => {}
                    _ => return Err(format!("missing template data/appearance/templates/{source}")),
                }
                st::render_source(source, vars)?;
            }
            Action::Font { role, family, size } => {
                if st::font_role(role).is_none() {
                    return Err(format!("unknown font role {role:?} (ui, mono)"));
                }
                if family.is_empty() && *size == 0 || !family.is_empty() && !st::valid_family(family) || *size > 72 {
                    return Err(format!("bad font {family:?} {size}"));
                }
            }
            Action::Theme { kind, name, size } => {
                if st::theme_kind(kind).is_none() {
                    return Err(format!("unknown theme kind {kind:?} ({})", st::THEME_KINDS.join(", ")));
                }
                if name.is_empty() && (*size == 0 || kind != "cursor") || !name.is_empty() && !st::valid_theme_name(name) || *size > 0 && kind != "cursor" {
                    return Err(format!("bad theme {kind} {name:?} {size}"));
                }
            }
            Action::Gsettings { schema, key, .. } => {
                let ok = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
                if !ok(schema) || !ok(key) {
                    return Err(format!("bad gsettings key {schema} {key}"));
                }
            }
            Action::LoginScreen { theme, sync, reset } => {
                if !theme.is_empty() && !st::valid_theme_name(theme) || *reset && (*sync || !theme.is_empty()) || !*reset && !*sync && theme.is_empty() {
                    return Err(format!("bad login_screen (theme {theme:?}, sync {sync}, reset {reset}): reset alone, or a theme and/or sync"));
                }
            }
            Action::Plymouth { theme } => {
                if !st::valid_theme_name(theme) {
                    return Err(format!("bad plymouth theme {theme:?}"));
                }
            }
            Action::Shell { set, value } if !crate::shell::values(set).is_some_and(|v| v.contains(&value.as_str())) => {
                return Err(format!("bad taskbar setting {set:?} {value:?}"));
            }
            Action::RemoveFile { path } if st::user_path(path).is_none() => {
                return Err(format!("remove_file path must be ~/…: {path}"));
            }
            _ => {}
        }
        Ok(())
    }

    /// What the action sets, without the value: two actions with the same target are two choices
    /// for one setting (look read-back, [`crate::look::Look::current`]). None for actions that are
    /// not one setting (packages, tasks, …).
    pub fn target(&self) -> Option<String> {
        Some(match self {
            Action::Kconfig { file, group, key, .. } | Action::KconfigUnset { file, group, key } => format!("kconfig|{file}|{}|{key}", group.list().join("/")),
            Action::Gsettings { schema, key, .. } => format!("gsettings|{schema}|{key}"),
            Action::Keyfile { path, section, key, .. } => format!("keyfile|{path}|{section}|{key}"),
            Action::Template { path, .. } | Action::RemoveFile { path } => format!("template|{path}"),
            Action::LoginScreen { .. } => "login|screen".into(),
            Action::Plymouth { .. } => "plymouth|theme".into(),
            Action::Font { role, family, .. } => format!("font|{role}|{}", if family.is_empty() { "size" } else { "family" }),
            Action::Theme { kind, name, .. } => format!("theme|{kind}|{}", if name.is_empty() { "size" } else { "name" }),
            Action::File { path, .. } => format!("file|{path}"),
            Action::Shell { set, .. } => format!("shell|{set}"),
            Action::DefaultApp { mime, .. } => format!("default_app|{mime}"),
            _ => return None,
        })
    }

    /// The value this action sets, comparable with [`Action::live_value`] of the same target.
    pub fn wanted_value(&self) -> Option<String> {
        if let Some(a) = self.by_colours(None) {
            return a.wanted_value();
        }
        Some(match self {
            Action::Kconfig { value, .. } => value.clone(),
            Action::KconfigUnset { .. } => String::new(),
            Action::Gsettings { value, .. } => crate::settings::gvariant_norm(value),
            Action::Keyfile { value, .. } => value.clone(),
            Action::Template { source, vars, .. } => crate::settings::render_source(source, vars).ok()?,
            Action::Font { family, size, .. } => if family.is_empty() { size.to_string() } else { family.clone() },
            Action::Theme { name, size, .. } => if name.is_empty() { size.to_string() } else { name.clone() },
            Action::File { source, .. } => String::from_utf8_lossy(&std::fs::read(source_path(source)).ok()?).to_string(),
            Action::RemoveFile { .. } => String::new(),
            Action::LoginScreen { theme, sync, reset } => crate::login::wanted(theme, *sync, *reset),
            Action::Plymouth { theme } => theme.clone(),
            Action::Shell { value, .. } => value.clone(),
            Action::DefaultApp { desktop, .. } => desktop.clone(),
            _ => return None,
        })
    }

    /// The live value of this action's target here, read now (None: unset, or cannot be read).
    pub fn live_value(&self) -> Option<String> {
        use crate::settings as st;
        match self {
            Action::Kconfig { file, group, key, .. } | Action::KconfigUnset { file, group, key } => {
                let g = group.list();
                let mut a = vec!["--file".to_string(), file.clone()];
                for x in &g {
                    a.extend(["--group".to_string(), x.clone()]);
                }
                a.extend(["--key".to_string(), key.clone(), "--default".into(), "\u{1}unset".into()]);
                let ar: Vec<&str> = a.iter().map(String::as_str).collect();
                let v = crate::kconfig::kreadconfig6(&ar)?.trim_end_matches('\n').to_string();
                // KDE Material You Colors writes `DefaultProfile=Profile 1.profile` (an empty
                // profile with its colours over the built-in one): still Konsole's default
                let stock = file == "konsolerc" && key == "DefaultProfile" && st::konsole_profile_is_stock(&v);
                (v != "\u{1}unset" && !stock).then_some(v).or_else(|| matches!(self, Action::KconfigUnset { .. }).then(String::new))
            }
            Action::Gsettings { schema, key, .. } => st::gsettings_get(schema, key).map(|v| st::gvariant_norm(&v)),
            Action::Keyfile { path, section, key, .. } => st::keyfile_get(&std::fs::read_to_string(st::user_path(path)?).ok()?, section, key),
            Action::File { path, .. } => std::fs::read_to_string(data::expand(path)).ok(),
            // a missing file reads as "" (what removing it sets)
            Action::Template { path, .. } | Action::RemoveFile { path } => match std::fs::read_to_string(data::expand(path)) {
                Ok(t) => Some(t),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
                Err(_) => None,
            },
            Action::LoginScreen { .. } => Some(crate::login::live(std::path::Path::new("/"))),
            Action::Plymouth { .. } => crate::login::plymouth_current(std::path::Path::new("/")),
            Action::Font { role, family, .. } => {
                let (keys, gkey, _, _) = st::font_role(role)?;
                let now = st::kread_opt("kdeglobals", keys[0].group, keys[0].key)
                    .and_then(|v| st::qt_font(&v))
                    .or_else(|| st::gsettings_get("org.gnome.desktop.interface", gkey).and_then(|v| st::gtk_font(&v)))?;
                Some(if family.is_empty() { (now.1.round() as u32).to_string() } else { now.0 })
            }
            Action::Theme { kind, name, .. } => {
                if name.is_empty() {
                    return st::cursor_size_now().map(|s| s.to_string());
                }
                let (f, g, k, _) = st::theme_kind(kind)?;
                st::kread_opt(f, g, k)
            }
            Action::Shell { set, .. } => crate::shell::live(set),
            Action::DefaultApp { mime, .. } => xdg_mime_query(mime).filter(|v| !v.is_empty()),
            _ => None,
        }
    }

    /// One line for the plan (English).
    pub fn describe(&self) -> String {
        self.text().to_string()
    }

    /// One line for the plan, translatable.
    pub fn text(&self) -> Text {
        if let Some(a) = self.by_colours(None) {
            return a.text();
        }
        match self {
            Action::Packages { install, remove } => packages_text(install, remove),
            Action::Service { unit, state, user } => match (state, user) {
                (UnitState::Enabled, false) => t!("svc_enable", "systemctl enable --now {}", unit),
                (UnitState::Disabled, false) => t!("svc_disable", "systemctl disable --now {}", unit),
                (UnitState::Masked, false) => t!("svc_mask", "systemctl mask --now {}", unit),
                (UnitState::Enabled, true) => t!("svc_user_enable", "systemctl --user enable --now {}", unit),
                (UnitState::Disabled, true) => t!("svc_user_disable", "systemctl --user disable --now {}", unit),
                (UnitState::Masked, true) => t!("svc_user_mask", "systemctl --user mask --now {}", unit),
            },
            Action::File { path, source, .. } => t!("file_write", "write {} (from {})", path, source),
            Action::Kconfig { file, group, key, value } => {
                t!("kconfig", "{}", format!("{file} [{}] {key}={value}", group.list().join("][")))
            }
            Action::PowerProfile { profile } => t!("power_profile", "power profile: {} (also after reboot)", profile),
            Action::GroupAdd { group } => t!("group_add", "add you to the '{}' group (takes effect at the next login)", group),
            Action::PrinterNames => t!("printer_names", "find devices by their name in the network ({}: mdns_minimal)", crate::hosts::FILE),
            Action::DefaultApp { desktop, mime } => t!("default_app", "default app for {}: {}", mime, desktop),
            Action::RoleDefault { role, app, .. } => t!("role_default", "{}: {} becomes the default", role.arg(), app),
            Action::KeyboardLayout { add } => t!("keyboard_layout", "add the keyboard layout {}, keeping yours", add),
            Action::UfwEnable => t!("ufw_enable", "firewall on (deny incoming by default)"),
            Action::Drivers => t!("drivers", "drivers: chwd --autoconfigure"),
            Action::RemoveOrphans => t!("remove_orphans", "remove orphaned packages"),
            Action::Task { script } => t!("task", "desktop task {}", script),
            Action::Gsettings { schema, key, value } => t!("gsettings", "{}", format!("gsettings {schema} {key} {value}")),
            Action::Keyfile { path, section, key, value, .. } => {
                let s = if section.is_empty() { String::new() } else { format!("[{section}] ") };
                t!("keyfile", "{}: {}", path, format!("{s}{key} = {value}"))
            }
            Action::Template { path, .. } => t!("template_write", "write {}", path),
            Action::Shell { set, value } => match set.as_str() {
                "bar" => t!("shell_bar", "taskbar: {}", value),
                "mode" if value == "light" => t!("shell_light", "taskbar and GTK colours: light"),
                "mode" => t!("shell_dark", "taskbar and GTK colours: dark"),
                _ => t!("shell_set", "taskbar: {} = {}", set, value),
            },
            Action::RemoveFile { path } => t!("file_remove", "remove {} (a copy is kept for Undo)", path),
            Action::LoginScreen { theme, sync, reset } => match (*reset, *sync) {
                (true, _) => t!("login_reset", "login screen: back to the system's own settings"),
                (false, true) if theme.is_empty() => t!("login_sync", "login screen: your pointer, fonts, colours and icons"),
                (false, true) => t!("login_sync_theme", "login screen: theme {} with your pointer, fonts, colours and icons", theme),
                (false, false) => t!("login_theme", "login screen: theme {}", theme),
            },
            Action::Plymouth { theme } => t!("plymouth_theme", "boot splash: {} (rebuilds the boot image; takes a minute)", theme),
            Action::KconfigUnset { file, group, key } => t!("kconfig_unset", "{} (removed)", format!("{file} [{}] {key}", group.list().join("]["))),
            Action::Font { role, family, size } => {
                let what = match (family.is_empty(), *size) {
                    (false, 0) => family.clone(),
                    (true, n) => format!("{n} pt"),
                    (false, n) => format!("{family} {n} pt"),
                };
                if role == "mono" { t!("font_mono", "fixed-width font: {}", what) } else { t!("font_ui", "interface font: {}", what) }
            }
            Action::Theme { kind, name, size } => {
                let n = if name.is_empty() { format!("{size} px") } else if *size > 0 { format!("{name} {size} px") } else { name.clone() };
                match kind.as_str() {
                    "colors" => t!("theme_colors", "colour scheme: {}", n),
                    "cursor" => t!("theme_cursor", "pointer: {}", n),
                    "icons" => t!("theme_icons", "icons: {}", n),
                    _ => t!("theme_plasma", "Plasma style: {}", n),
                }
            }
            Action::UfwAllow { ports, proto, from, comment, .. } => {
                let from = if from == "lan" { Arg::Text(t!("lan", "lan")) } else { Arg::from(from) };
                let proto = proto_arg(proto);
                if comment.is_empty() {
                    t!("ufw_allow", "firewall: allow {} {} from {}", proto, ports, from)
                } else {
                    t!("ufw_allow_c", "firewall: allow {} {} from {}  ({})", proto, ports, from, comment)
                }
            }
        }
    }

    /// [`Action::check`], with packages about to be installed counted for `if_installed` (a firewall
    /// rule for an app this run installs is needed even though the app is not here yet).
    pub fn check_in(&self, sys: &System, incoming: &std::collections::BTreeSet<String>) -> Check {
        match self {
            Action::UfwAllow { ports, proto, from, comment, if_installed } if !if_installed.is_empty() => {
                if !any_installed(sys, if_installed, incoming) {
                    return Check::Ok;
                }
                Action::UfwAllow { ports: ports.clone(), proto: proto.clone(), from: from.clone(), comment: comment.clone(), if_installed: vec![] }.check(sys)
            }
            _ => self.check(sys),
        }
    }

    /// Read-only check against the probed system.
    pub fn check(&self, sys: &System) -> Check {
        if let Some(a) = self.by_colours(None) {
            return a.check(sys);
        }
        match self {
            Action::Packages { install, remove } => {
                let missing: Vec<&str> = install.iter().filter(|p| !sys.installed(p)).map(String::as_str).collect();
                let present: Vec<&str> = remove.iter().filter(|p| sys.packages.contains_key(*p)).map(String::as_str).collect();
                if missing.is_empty() && present.is_empty() { Check::Ok } else { Check::Needed(packages_text(&missing, &present)) }
            }
            // nor is it ours to switch on what they set up and left off
            Action::Service { unit, state: UnitState::Enabled, user: false } if unit == "keyd.service" && !sys.service_enabled(unit, false) && own_keyd(std::path::Path::new("/etc/keyd")).is_some() => {
                Check::Unavailable(t!("cond_keyd", "keyd already has your own settings here ({}): Andalus does not replace them", own_keyd(std::path::Path::new("/etc/keyd")).unwrap_or_default()))
            }
            Action::Service { unit, state, user } => {
                let now = UnitNow::read(unit, *user).unwrap_or_default();
                let got = now.enabled.clone();
                let ok = match state {
                    UnitState::Enabled => matches!(got.as_str(), "enabled" | "enabled-runtime" | "static" | "alias"),
                    UnitState::Disabled => matches!(got.as_str(), "disabled" | "" | "not-found"),
                    UnitState::Masked => got.starts_with("masked"),
                };
                // switched on, but it crashed: that is not "applied" (a fan service above all)
                if ok && *state == UnitState::Enabled && now.active == "failed" {
                    return Check::Needed(t!("svc_failed", "{}: switched on, but it stopped with an error (systemctl status {})", unit, unit));
                }
                if ok { Check::Ok } else { Check::Needed(if got.is_empty() { t!("now_unknown", "{} (now: unknown)", self.text()) } else { t!("now", "{} (now: {})", self.text(), got) }) }
            }
            // a keyd set up by the person: their keys, not ours to replace
            Action::File { path, .. } if path == KEYD_CONF && own_keyd(std::path::Path::new("/etc/keyd")).is_some() => {
                Check::Unavailable(t!("cond_keyd", "keyd already has your own settings here ({}): Andalus does not replace them", own_keyd(std::path::Path::new("/etc/keyd")).unwrap_or_default()))
            }
            Action::File { path, source, leave, .. } => {
                let want = match std::fs::read(source_path(source)) {
                    Ok(b) => b,
                    Err(e) => return Check::Unknown(t!("source_err", "source {}: {}", source, e.to_string())),
                };
                match std::fs::read(data::expand(path)) {
                    Ok(have) if have == want || leave.contains(&task_hash(&have)) => Check::Ok,
                    Ok(_) => Check::Needed(t!("file_differs", "{} differs from {}", path, source)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Check::Needed(t!("file_missing", "{} is missing", path)),
                    Err(e) => Check::Unknown(t!("path_err", "{}: {}", path, e.to_string())),
                }
            }
            Action::Kconfig { file, group, key, value } => {
                let mut args = vec!["--file".to_string(), file.clone()];
                for g in group.list() {
                    args.push("--group".into());
                    args.push(g);
                }
                args.push("--key".into());
                args.push(key.clone());
                // an empty value must be written, not just missing: KWin's ButtonsOnRight has a
                // non-empty default ("HIAX") that a missing key falls back to
                if value.is_empty() {
                    args.extend(["--default".into(), "\u{1}unset".into()]);
                }
                let a: Vec<&str> = args.iter().map(String::as_str).collect();
                match crate::kconfig::kreadconfig6(&a) {
                    Some(v) if v.trim_end_matches('\n') == "\u{1}unset" => Check::Needed(t!("now_quoted", "{} (now: '{}')", self.text(), "")),
                    Some(v) if v.trim_end_matches('\n') == value => Check::Ok,
                    Some(v) if stays(file, key, value, v.trim()) => Check::Ok,
                    Some(v) => Check::Needed(t!("now_quoted", "{} (now: '{}')", self.text(), v.trim())),
                    None => Check::Unavailable(t!("needs_kde", "needs KDE Plasma ({} is missing)", "kreadconfig6")),
                }
            }
            Action::KconfigUnset { .. } => {
                if !crate::system::have("kreadconfig6") {
                    return Check::Unavailable(t!("needs_kde", "needs KDE Plasma ({} is missing)", "kreadconfig6"));
                }
                match self.live_value() {
                    Some(v) if !v.is_empty() => Check::Needed(t!("now_quoted", "{} (now: '{}')", self.text(), v)),
                    _ => Check::Ok,
                }
            }
            Action::Gsettings { schema, key, value } => {
                use crate::settings as st;
                if !crate::system::have("gsettings") {
                    return Check::Unavailable(t!("tool_missing", "{} is not available", "gsettings"));
                }
                if !sys.gsettings_has(schema, key) {
                    return Check::Unavailable(t!("gsettings_missing", "GSettings key {} is not installed here", format!("{schema} {key}")));
                }
                match sys.gsettings_get(schema, key) {
                    Some(v) if st::gvariant_norm(&v) == st::gvariant_norm(value) => Check::Ok,
                    Some(v) => Check::Needed(t!("now", "{} (now: {})", self.text(), st::gvariant_norm(&v))),
                    None => Check::Unknown(t!("gsettings_no_answer", "gsettings did not answer for {}", format!("{schema} {key}"))),
                }
            }
            Action::Keyfile { path, section, key, value, create, .. } => {
                let Some(p) = crate::settings::user_path(path) else { return Check::Unknown(t!("path_err", "{}: {}", path, "not under ~/")) };
                match std::fs::read_to_string(&p) {
                    Ok(t) => match crate::settings::keyfile_get(&t, section, key) {
                        Some(v) if v == *value => Check::Ok,
                        Some(v) => Check::Needed(t!("now", "{} (now: {})", self.text(), v)),
                        None => Check::Needed(self.text()),
                    },
                    // the program it configures is not set up here: nothing to change
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound && !create => Check::Ok,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Check::Needed(self.text()),
                    Err(e) => Check::Unknown(t!("path_err", "{}: {}", path, e.to_string())),
                }
            }
            Action::Template { path, source, vars } => {
                let want = match crate::settings::render_source(source, vars) {
                    Ok(w) => w,
                    Err(e) => return Check::Unknown(t!("source_err", "source {}: {}", source, e)),
                };
                match std::fs::read_to_string(data::expand(path)) {
                    Ok(have) if have == want || source == "material-you.conf" && same_but_pace(&have, &want) => Check::Ok,
                    Ok(_) => Check::Needed(t!("file_differs", "{} differs from {}", path, source)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Check::Needed(t!("file_missing", "{} is missing", path)),
                    Err(e) => Check::Unknown(t!("path_err", "{}: {}", path, e.to_string())),
                }
            }
            Action::LoginScreen { theme, sync, reset } => crate::login::check(self, theme, *sync, *reset),
            Action::Plymouth { theme } => {
                let root = std::path::Path::new("/");
                if let Err(why) = crate::login::plymouth_in_use(root) {
                    return Check::Unavailable(t!("no_plymouth", "the boot splash needs Plymouth in the boot image ({})", why));
                }
                if !crate::login::plymouth_theme_installed(root, theme) {
                    return Check::Unavailable(t!("plymouth_missing", "the boot splash theme {} is not installed", theme));
                }
                match crate::login::plymouth_current(root) {
                    Some(t) if t == *theme => Check::Ok,
                    Some(t) => Check::Needed(t!("now", "{} (now: {})", self.text(), t)),
                    None => Check::Needed(self.text()),
                }
            }
            Action::Shell { set, value } => match crate::shell::live(set) {
                Some(v) if v == *value => Check::Ok,
                Some(v) => Check::Needed(t!("now", "{} (now: {})", self.text(), v)),
                None if crate::shell::here() => Check::Needed(self.text()),
                None => Check::Unavailable(no_taskbar()),
            },
            Action::RemoveFile { path } => {
                let Some(p) = crate::settings::user_path(path) else { return Check::Unknown(t!("path_err", "{}: {}", path, "not under ~/")) };
                if p.exists() { Check::Needed(self.text()) } else { Check::Ok }
            }
            Action::Font { role, family, size } => {
                use crate::settings as st;
                let Some((keys, gkey, _, _)) = st::font_role(role) else { return Check::Unknown(self.text()) };
                let kde = crate::system::have("kreadconfig6");
                let gtk = crate::system::have("gsettings") && sys.gsettings_has("org.gnome.desktop.interface", gkey);
                if !kde && !gtk {
                    return Check::Unavailable(t!("needs_kde_or_gtk", "needs KDE Plasma or GSettings"));
                }
                let mut wrong = vec![];
                if kde {
                    for k in keys {
                        let now = st::kread_opt("kdeglobals", k.group, k.key).and_then(|v| st::qt_font(&v));
                        if !st::font_ok(now, family, *size, k.offset) {
                            wrong.push(k.key.to_string());
                        }
                    }
                }
                if gtk && !st::font_ok(sys.gsettings_get("org.gnome.desktop.interface", gkey).and_then(|v| st::gtk_font(&v)), family, *size, 0) {
                    wrong.push(gkey.to_string());
                }
                if wrong.is_empty() { Check::Ok } else { Check::Needed(t!("now", "{} (now: {})", self.text(), format!("{} to change", wrong.join(", ")))) }
            }
            Action::Theme { kind, name, size } => {
                use crate::settings as st;
                let Some((f, g, k, _)) = st::theme_kind(kind) else { return Check::Unknown(self.text()) };
                if !crate::system::have("kreadconfig6") {
                    return Check::Unavailable(t!("needs_kde", "needs KDE Plasma ({} is missing)", "kreadconfig6"));
                }
                let name_ok = name.is_empty() || st::kread_opt(f, g, k).as_deref() == Some(name.as_str());
                let size_ok = *size == 0 || st::cursor_size_now() == Some(*size);
                if name_ok && size_ok {
                    Check::Ok
                } else {
                    let now = st::kread_opt(f, g, k).unwrap_or_default();
                    Check::Needed(if now.is_empty() { t!("now_none", "{} (now: none)", self.text()) } else { t!("now", "{} (now: {})", self.text(), now) })
                }
            }
            Action::PowerProfile { profile } => {
                // the daemon keeps the last choice across reboots in its state file: that is the
                // setting (GameMode or the desktop may hold another profile for a while, which
                // `powerprofilesctl get` would show); the live value only when there is no file
                let saved = std::fs::read_to_string(PPD_STATE).ok().and_then(|t| saved_power_profile(&t));
                match saved.or_else(power_profile) {
                    Some(v) if v.trim() == profile => Check::Ok,
                    Some(v) => {
                        // a VM or a "placeholder" platform driver offers only balanced + power-saver
                        let offered = power_profiles_offered();
                        if !offered.is_empty() && !offered.iter().any(|p| p == profile) {
                            Check::Unavailable(t!("power_unavailable", "power profile '{}' is not available on this hardware (offered: {})", profile, offered.join(", ")))
                        } else {
                            Check::Needed(t!("power_change", "power profile {} -> {}", v.trim(), profile))
                        }
                    }
                    None => Check::Unknown(t!("tool_missing", "{} is not available", "powerprofilesctl")),
                }
            }
            Action::GroupAdd { group } => {
                if sys.groups.iter().any(|g| g == group) { Check::Ok } else { Check::Needed(self.text()) }
            }
            Action::PrinterNames => match crate::hosts::now() {
                crate::hosts::Names::Ours | crate::hosts::Names::Asked => Check::Ok,
                crate::hosts::Names::Without => Check::Needed(self.text()),
                crate::hosts::Names::Strange => Check::Unavailable(t!("printer_names_own", "{} has its own way of looking names up: Andalus leaves it as it is", crate::hosts::FILE)),
            },
            Action::DefaultApp { desktop, mime } => match xdg_mime_query(mime) {
                Some(v) if v == *desktop => Check::Ok,
                Some(v) if v.is_empty() => Check::Needed(t!("now_none", "{} (now: none)", self.text())),
                Some(v) => Check::Needed(t!("now", "{} (now: {})", self.text(), v)),
                None => Check::Unknown(t!("tool_missing", "{} is not available", "xdg-mime")),
            },
            Action::RoleDefault { role, desktop, packages, flatpak, .. } => {
                let files = crate::roles::app_desktops(role, desktop, packages, flatpak);
                if files.is_empty() {
                    return Check::Needed(t!("once_installed", "{} (once it is installed)", self.text()));
                }
                // (settled only when every way of asking has the same answer)
                let world = crate::opens::World::now();
                let mut wrong: Vec<String> = crate::roles::mime_map(role, &files)
                    .into_iter()
                    .filter(|(m, d)| world.opens(m).is_none_or(|o| o.id != *d || o.other.is_some()))
                    .map(|(m, _)| m)
                    .collect();
                let main = crate::roles::main_file(role, &files);
                let kde_key = match role.kde.as_str() {
                    "browser" => Some("BrowserApplication"),
                    "terminal" => Some("TerminalService"),
                    _ => None,
                };
                if let Some(k) = kde_key {
                    if crate::kconfig::kreadconfig6(&["--file", "kdeglobals", "--group", "General", "--key", k]).map(|v| v.trim().to_string()).as_deref() != Some(main.id.as_str()) {
                        wrong.push(format!("kdeglobals {k}"));
                    }
                }
                if wrong.is_empty() { Check::Ok } else { Check::Needed(t!("role_default_wrong", "{} ({} to change)", self.text(), wrong.len())) }
            }
            Action::Drivers => {
                if !crate::system::have("chwd") {
                    return Check::Unavailable(t!("cachyos_only", "CachyOS only (chwd)"));
                }
                if chwd_record(std::path::Path::new(CHWD_LOCAL)).is_some_and(|r| drivers_known_good(&crate::sensors::graphics_cards(), &r)) {
                    return Check::Ok;
                }
                match (crate::system::output_c("chwd", &["--list"], 15), chwd_installed()) {
                    (Some(avail), Some(installed)) => {
                        let missing = chwd_missing(&avail, &installed);
                        if missing.is_empty() { Check::Ok } else { Check::Needed(t!("chwd_missing", "missing chwd profiles: {}", missing.join(", "))) }
                    }
                    _ => Check::Unknown(t!("chwd_no_answer", "chwd did not answer")),
                }
            }
            Action::RemoveOrphans => match crate::system::unneeded(sys) {
                Some(o) => {
                    let v = orphans(&o, named_packages());
                    if v.is_empty() { Check::Ok } else { Check::Needed(t!("orphans", "remove orphaned packages ({}): {}", v.len(), v.join(" "))) }
                }
                // pacman -Qdtq exits 1 when there are none
                None => Check::Ok,
            },
            Action::Task { script } => {
                if !valid_task(script) {
                    return Check::Unknown(t!("task_invalid", "invalid task name {}", format!("{script:?}")));
                }
                if let Some((_, c)) = TASK_NEEDS.iter().find(|(t, _)| t == script) {
                    if let Err(why) = condition(c, sys) {
                        return Check::Unavailable(why);
                    }
                }
                let p = data::dir().join("tasks").join(script);
                // the script's own read-only `--check` decides (0 = already so, 1 = changes needed); the
                // marker of a successful run only counts when the check cannot tell
                match std::fs::read(&p) {
                    Ok(b) => match sys.task_memo(script, || task_check(&p)) {
                        Some(0) => Check::Ok,
                        Some(1) => Check::Needed(self.text()),
                        _ if std::fs::read_to_string(task_marker(script)).is_ok_and(|h| h.trim() == task_hash(&b)) => Check::Ok,
                        _ => Check::Unknown(t!("task_unknown", "{}: --check could not tell", script)),
                    },
                    Err(e) => Check::Unknown(t!("path_err", "{}: {}", p.display().to_string(), e.to_string())),
                }
            }
            Action::KeyboardLayout { add } => {
                if !crate::system::have("kreadconfig6") {
                    return Check::Unavailable(t!("needs_kde", "needs KDE Plasma ({} is missing)", "kreadconfig6"));
                }
                let (list, variants, on) = crate::settings::keyboard_now();
                if on && crate::settings::layouts_with(&list, &variants, add).is_none() { Check::Ok } else { Check::Needed(self.text()) }
            }
            Action::UfwEnable => match std::fs::read_to_string("/etc/ufw/ufw.conf") {
                Ok(t) if t.lines().any(|l| l.trim() == "ENABLED=yes") => Check::Ok,
                Ok(_) => Check::Needed(self.text()),
                Err(e) => Check::Unknown(t!("path_err", "{}: {}", "/etc/ufw/ufw.conf", e.to_string())),
            },
            Action::UfwAllow { ports, proto, from, if_installed, .. } => {
                if !any_installed(sys, if_installed, &Default::default()) {
                    return Check::Ok;
                }
                // "lan" = the network this PC is on now (what apply would open), not any private one
                let lan = if from == "lan" { crate::job::lan_cidr() } else { None };
                let src_ok = |s: &str| if from == "lan" { lan.as_deref().map_or_else(|| private_net(s), |l| s == l) } else { s == from };
                let rules = match std::fs::read_to_string("/etc/ufw/user.rules") {
                    Ok(t) => t,
                    Err(e) => return Check::Unknown(t!("path_err", "{}: {}", "/etc/ufw/user.rules", e.to_string())),
                };
                let found = ufw_open(&rules, ports, proto, src_ok);
                if found { Check::Ok } else { Check::Needed(self.text()) }
            }
        }
    }
}

/// Do ufw's rules hold this opening? (one rule, or for "any" one for TCP and one for UDP; whoever
/// made it: the rule counts, not the setting it came from)
fn ufw_open(rules: &str, ports: &str, proto: &str, from: impl Fn(&str) -> bool) -> bool {
    let has = |p: &str| crate::guard::ufw_rules(rules).any(|r| r.action == "allow" && r.proto == p && r.ports == ports && from(r.from));
    has(proto) || proto == "any" && has("tcp") && has("udp")
}

/// Who chose "less motion" (the tweak of that name, or KDE's slider at its end) keeps it: the look's
/// usual speed of 1.0 does not bring the movement back.
pub(crate) fn stays(file: &str, key: &str, value: &str, now: &str) -> bool {
    file == "kdeglobals" && key == "AnimationDurationFactor" && value == "1.0" && now.parse::<f64>() == Ok(0.0)
}

/// When a change can be seen, from soonest to latest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TakesEffect {
    Now,
    /// new windows have it; an app that was open takes it when it is opened again
    Reopen,
    /// after logging out and in (the login screen itself, group membership, session services)
    Login,
    Restart,
}

impl Action {
    fn takes_effect(&self) -> TakesEffect {
        use TakesEffect::*;
        let gtk = |p: &str| p.contains("/gtk-3.0/") || p.contains("/gtk-4.0/");
        match self {
            Action::Drivers | Action::Plymouth { .. } => Restart,
            Action::File { path, .. } if path.starts_with("/etc/modprobe.d/") || path.starts_with("/etc/modules-load.d/") => Restart,
            Action::GroupAdd { .. } | Action::LoginScreen { .. } => Login,
            Action::File { path, .. } if path.starts_with("/etc/environment.d/") => Login,
            // KWin and the login screen read NumLock as they start
            Action::Kconfig { file, .. } | Action::KconfigUnset { file, .. } if file == "kcminputrc" => Login,
            Action::Kconfig { file, .. } | Action::KconfigUnset { file, .. } if file == "ksplashrc" => Login,
            // the desktop's own shell and its launchers (their notes say the same)
            Action::Task { script } if script == "noctalia.sh" => Login,
            Action::Task { script } if ["gtk-theme.sh", "gtk-buttons-height.sh", "window-buttons.sh", "thunar-explorer.sh", "brave-user.sh", "dotfiles.sh"].contains(&script.as_str()) => Reopen,
            Action::Kconfig { file, key, .. } | Action::KconfigUnset { file, key, .. } if key == "widgetStyle" || ["darklyrc", "konsolerc", "Kvantum/kvantum.kvconfig"].contains(&file.as_str()) => Reopen,
            Action::Theme { kind, .. } if kind == "cursor" || kind == "icons" => Reopen,
            Action::Font { .. } | Action::Gsettings { .. } => Reopen,
            Action::Keyfile { path, .. } if gtk(path) || path.contains("/ghostty/") => Reopen,
            Action::Template { path, .. } if gtk(path) || path.contains("/fontconfig/") => Reopen,
            // (the sound service reads it as it starts)
            Action::Template { path, .. } if path.contains("/wireplumber/") => Login,
            _ => Now,
        }
    }
}

impl Tweak {
    /// When all of it can be seen.
    pub fn takes_effect(&self) -> TakesEffect {
        self.actions.iter().map(Action::takes_effect).max().unwrap_or(TakesEffect::Now)
    }

    /// Applies here? (`when_installed` and `when_one_installed`: present now or in `incoming`)
    pub fn applicable(&self, sys: &System, incoming: &std::collections::BTreeSet<String>) -> bool {
        self.when_installed.iter().all(|p| sys.installed(p) || incoming.contains(p)) && any_installed(sys, &self.when_one_installed, incoming)
    }

    /// The packages it needs that are neither here nor in `incoming`; of those that will do for each
    /// other, the first.
    pub fn needs(&self, sys: &System, incoming: &std::collections::BTreeSet<String>) -> Vec<String> {
        let mut v: Vec<String> = self.when_installed.iter().filter(|p| !sys.installed(p) && !incoming.contains(*p)).cloned().collect();
        if !any_installed(sys, &self.when_one_installed, incoming) {
            v.extend(self.when_one_installed.first().cloned());
        }
        v
    }

    pub fn needs_root(&self) -> bool {
        self.actions.iter().any(Action::needs_root)
    }

    /// The tweak's own conditions, before any action is checked: `Unavailable` when an `only_if`
    /// fails, `Ok` when a `done_if` holds, None = check the actions.
    pub fn precheck(&self, sys: &System) -> Option<Check> {
        for c in &self.only_if {
            if let Err(why) = condition(c, sys) {
                return Some(Check::Unavailable(why));
            }
        }
        if self.done_if.iter().any(|c| condition(c, sys).is_ok()) {
            return Some(Check::Ok);
        }
        None
    }

    /// The tweak's state on this PC, the same for Andalus Center and the `andalus` CLI: packages
    /// it needs (`when_installed`), then its own conditions (`only_if`, `done_if`), then every
    /// action's check.
    pub fn state(&self, sys: &System) -> TweakState {
        if !self.applicable(sys, &std::collections::BTreeSet::new()) {
            return TweakState::NotApplicable(self.needs(sys, &std::collections::BTreeSet::new()));
        }
        match self.precheck(sys) {
            Some(Check::Unavailable(why)) => return TweakState::Unavailable(vec![why]),
            Some(_) => return TweakState::Applied,
            None => {}
        }
        let (mut needed, mut unknown, mut unavailable) = (vec![], vec![], vec![]);
        if let Some(p) = self.missing_part() {
            needed.push(t!("unmet_missing", "{} is not installed", p.split_once(':').map_or(p, |x| x.1)));
        }
        for a in &self.actions {
            match a.check(sys) {
                Check::Ok => {}
                Check::Needed(d) => needed.push(d),
                Check::Unknown(d) => unknown.push(d),
                Check::Unavailable(d) => unavailable.push(d),
            }
        }
        if !needed.is_empty() {
            TweakState::Needed(needed)
        } else if !unknown.is_empty() {
            TweakState::Unknown(unknown)
        } else if !unavailable.is_empty() {
            TweakState::Unavailable(unavailable)
        } else {
            TweakState::Applied
        }
    }

    /// [`Tweak::state`] counting the tweaks this one includes (`includes`): a tweak made only of
    /// includes (kde-settings) is Applied when they all are. `all` = the loaded tweaks.
    pub fn state_with(&self, sys: &System, all: &[Tweak]) -> TweakState {
        let own = self.state(sys);
        if self.included.is_empty() || matches!(own, TweakState::NotApplicable(_)) {
            return own;
        }
        let states: Vec<TweakState> = self.included.iter().filter_map(|id| all.iter().find(|t| &t.id == id)).map(|t| t.state(sys)).collect();
        combine_states(own, states)
    }

    /// [`Tweak::includes`], with the tweaks this one includes counted as its own: the Andalus
    /// desktop does everything the Arabic-font tweak does through its look option.
    pub fn includes_in(&self, other: &Tweak, all: &[Tweak]) -> bool {
        if self.includes(other) {
            return true;
        }
        if self.id == other.id || self.included.is_empty() {
            return false;
        }
        // a tweak made only of includes: all of them among ours
        if !other.included.is_empty() && !other.included.iter().all(|i| self.included.contains(i) || *i == self.id) {
            return false;
        }
        let mut merged = self.clone();
        for id in &self.included {
            if let Some(t) = all.iter().find(|t| &t.id == id) {
                merged.actions.extend(t.actions.iter().cloned());
                merged.requires_apps.extend(t.requires_apps.iter().cloned());
            }
        }
        merged.included.clear();
        merged.id = format!("{}+", self.id);
        other.actions.is_empty() && !other.included.is_empty() || merged.includes(other)
    }

    /// Does this tweak already do everything `other` does (a bundle and one of its single steps)?
    /// Package actions count by name: `other`'s packages must all be among this tweak's.
    pub fn includes(&self, other: &Tweak) -> bool {
        if self.id == other.id {
            return false;
        }
        if self.included.contains(&other.id) {
            return true;
        }
        if other.actions.is_empty() {
            return false;
        }
        let (mut inst, mut rem) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        let mut keys = std::collections::BTreeSet::new();
        for a in &self.actions {
            match a {
                Action::Packages { install, remove } => {
                    inst.extend(install.iter());
                    rem.extend(remove.iter());
                }
                _ => {
                    keys.insert(a.dedup_key());
                }
            }
        }
        let mut real = 0;
        for a in &other.actions {
            match a {
                Action::Packages { install, remove } => {
                    if !install.iter().all(|p| inst.contains(p)) || !remove.iter().all(|p| rem.contains(p)) {
                        return false;
                    }
                }
                _ => {
                    real += 1;
                    if !keys.contains(&a.dedup_key()) {
                        return false;
                    }
                }
            }
        }
        real > 0 && other.requires_apps.iter().all(|a| self.requires_apps.contains(a))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn less_motion_outlives_the_look() {
        use super::stays;
        assert!(stays("kdeglobals", "AnimationDurationFactor", "1.0", "0") && stays("kdeglobals", "AnimationDurationFactor", "1.0", "0.0"));
        assert!(!stays("kdeglobals", "AnimationDurationFactor", "1.0", "0.5") && !stays("kdeglobals", "AnimationDurationFactor", "0", "1.0"));
        assert!(!stays("kdeglobals", "widgetStyle", "1.0", "0") && !stays("kdeglobals", "AnimationDurationFactor", "1.0", ""));
    }

    use super::*;

    #[test]
    fn the_saved_power_profile_is_read_from_the_state_file() {
        let ini = "[State]\nbattery_aware=true\nCpuDriver=amd_pstate\nPlatformDriver=placeholder\nProfile=performance\n\n[Actions]\ntrickle_charge=true\n";
        assert_eq!(saved_power_profile(ini).as_deref(), Some("performance"));
        assert_eq!(saved_power_profile("[Actions]\nProfile=balanced\n"), None, "only [State]");
        assert_eq!(saved_power_profile("[State]\nProfile=\n"), None);
        assert_eq!(saved_power_profile(""), None);
    }

    /// Plasma's own GTK theme has a dark and a light side: Noctalia and GTK 4 apps take the side the
    /// desktop's colours have.
    #[test]
    fn breeze_for_gtk_follows_the_colours() {
        let t = load().unwrap().into_iter().find(|t| t.id == "look-gtk-breeze").unwrap();
        let with = |dark| t.actions.iter().filter_map(|a| a.by_colours(Some(dark))).filter_map(|a| a.wanted_value()).collect::<Vec<_>>();
        assert_eq!(with(true), ["'prefer-dark'", "true", "true", "dark"]);
        assert_eq!(with(false), ["'default'", "false", "false", "light"]);
        assert!(Action::Shell { set: "mode".into(), value: "@dark(dark|grey)".into() }.validate().is_err(), "both sides are checked");
    }

    #[test]
    fn shipped_tweaks_parse() {
        let t = load().expect("tweaks load");
        assert!(!t.is_empty());
        for tw in &t {
            for a in &tw.actions {
                if let Action::File { source, .. } = a {
                    assert!(source_path(source).exists(), "{}: missing source {source}", tw.id);
                }
            }
        }
    }

    #[test]
    fn brave_installs_nothing_by_itself_and_an_old_policy_stays() {
        let t = load().unwrap();
        let shipped = t.iter().find(|x| x.id == "brave-debloat").unwrap();
        let Action::File { source, mode, leave, .. } = &shipped.actions[0] else { panic!("a file") };
        let text = std::fs::read_to_string(source_path(source)).unwrap();
        assert!(!text.contains("InstallForceList") && !text.to_lowercase().contains("whatsapp"), "a program comes only when it was asked for");
        assert!(serde_json::from_str::<serde_json::Value>(&text).unwrap()["BraveRewardsDisabled"] == true);
        // (the shipped action, on a file of this test)
        let d = crate::scratch::Scratch::new("policy");
        let p = d.join("andalus-brave.json");
        let a = Action::File { path: p.display().to_string(), source: source.clone(), mode: mode.clone(), leave: leave.clone() };
        let check = || a.check(&Default::default());
        assert!(matches!(check(), Check::Needed(_)), "a new PC gets it");
        std::fs::write(&p, &text).unwrap();
        assert!(matches!(check(), Check::Ok));
        let old = include_str!("../tests/brave-policy-0.19.json");
        assert!(old.contains("WebAppInstallForceList"));
        std::fs::write(&p, old).unwrap();
        assert!(matches!(check(), Check::Ok), "who has WhatsApp from it keeps it");
        std::fs::write(&p, old.replace("true", "false")).unwrap();
        assert!(matches!(check(), Check::Needed(_)), "anything else is brought up to date");
    }

    #[test]
    fn every_task_exists_and_is_valid() {
        let t = load().expect("tweaks load");
        for tw in &t {
            for a in &tw.actions {
                if let Action::Task { script } = a {
                    assert!(valid_task(script), "{}: bad task name {script}", tw.id);
                    assert!(data::dir().join("tasks").join(script).is_file(), "{}: missing data/tasks/{script}", tw.id);
                }
            }
        }
    }

    #[test]
    fn chwd_tables_english_and_arabic() {
        let list = "> 0000:03:00.0 (0300:1002:7550) VGA compatible controller AMD:\n\n╭──────────┬──────────╮\n│ Name     ┆ Priority │\n╞══════════╪══════════╡\n│ amd      ┆ 4        │\n├╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌┤\n│ fallback ┆ 3        │\n╰──────────┴──────────╯\n";
        assert_eq!(chwd_tables(list), vec![("0000:03:00.0 (0300:1002:7550) VGA compatible controller AMD".to_string(), vec!["amd".to_string(), "fallback".to_string()])]);
        assert_eq!(chwd_missing(list, &[]), vec!["amd"]);
        assert!(chwd_missing(list, &["amd".into()]).is_empty());
        assert_eq!(chwd_missing(list, &["fallback".into()]), vec!["amd"], "fallback alone does not serve the GPU");
        let inst = "> Installed profiles:\n\n╭──────┬──────────╮\n│ Name ┆ Priority │\n╞══════╪══════════╡\n│ amd  ┆ 4        │\n╰──────┴──────────╯\n";
        assert_eq!(chwd_names(inst), vec!["amd"]);
        // chwd 1.25 under an Arabic locale (verbatim): the translated header is not a profile
        let ar = "> الملفات التعريفية المُثبَّتة:\n\n╭──────┬─────────╮\n│ الاسم ┆ الأولوية │\n╞══════╪═════════╡\n│ amd  ┆ 4       │\n╰──────┴─────────╯\n";
        assert_eq!(chwd_names(ar), vec!["amd"]);
        let ar_list = "> 0000:03:00.0 (0300:1002:7550) VGA compatible controller AMD:\n\n╭──────────┬─────────╮\n│ الاسم     ┆ الأولوية │\n╞══════════╪═════════╡\n│ amd      ┆ 4       │\n├╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌┤\n│ fallback ┆ 3       │\n╰──────────┴─────────╯\n";
        assert_eq!(chwd_missing(ar_list, &chwd_names(ar)), Vec::<String>::new());
        assert_eq!(chwd_missing(ar_list, &[]), vec!["amd"]);
        // a hybrid laptop: Intel + NVIDIA; any profile of the NVIDIA list serves it
        let hybrid = "> 0000:00:02.0 (0300:8086:a7a0) VGA compatible controller Intel:\n\n╭──────────┬──────────╮\n│ Name     ┆ Priority │\n╞══════════╪══════════╡\n│ intel    ┆ 4        │\n├╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌┤\n│ fallback ┆ 3        │\n╰──────────┴──────────╯\n\n> 0000:01:00.0 (0302:10de:28e0) 3D controller NVIDIA:\n\n╭─────────────────────┬──────────╮\n│ Name                ┆ Priority │\n╞═════════════════════╪══════════╡\n│ nvidia-open-prime   ┆ 10       │\n├╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌┤\n│ nvidia-dkms-prime   ┆ 9        │\n├╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌┼╌╌╌╌╌╌╌╌╌╌┤\n│ fallback            ┆ 3        │\n╰─────────────────────┴──────────╯\n";
        assert_eq!(chwd_missing(hybrid, &["intel".into(), "nvidia-dkms-prime".into()]), Vec::<String>::new());
        assert_eq!(chwd_missing(hybrid, &["intel".into()]), vec!["nvidia-open-prime"]);
        assert_eq!(chwd_missing(hybrid, &[]), vec!["intel", "nvidia-open-prime"]);
        assert!(valid_task("restore-dotfiles.sh") && !valid_task("../x.sh") && !valid_task("a/b.sh") && !valid_task("x") && !valid_task(".x.sh"));
    }

    #[test]
    fn power_profile_list() {
        let vm = "  balanced:\n    CpuDriver:\tintel_pstate\n    PlatformDriver:\tplaceholder\n\n* power-saver:\n    CpuDriver:\tintel_pstate\n    PlatformDriver:\tplaceholder\n";
        assert_eq!(power_profiles(vm), vec!["balanced", "power-saver"]);
        let pc = "* performance:\n    CpuDriver:\tamd_pstate\n    Degraded:   no\n\n  balanced:\n    CpuDriver:\tamd_pstate\n";
        assert_eq!(power_profiles(pc), vec!["performance", "balanced"]);
        assert!(power_profiles("").is_empty());
        // trimmed output (the helper's capture) still parses
        assert_eq!(power_profiles(vm.trim()), vec!["balanced", "power-saver"]);
    }

    #[test]
    fn the_daemon_names_its_profiles() {
        let v = serde_json::json!([{"Profile": {"type": "s", "data": "power-saver"}, "Driver": {"type": "s", "data": "multiple"}}, {"Profile": {"type": "s", "data": "balanced"}}, {"Driver": {"type": "s", "data": "x"}}]);
        assert_eq!(power_profiles_in(&v), ["power-saver", "balanced"]);
        assert!(power_profiles_in(&serde_json::json!("balanced")).is_empty());
    }

    #[test]
    fn bundle_includes_its_single_steps() {
        let t = load().expect("tweaks load");
        let get = |id: &str| t.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("tweak {id}"));
        let bundle = get("andalus-desktop");
        for id in ["noctalia-shell", "desktop-dotfiles", "kde-settings", "kde-desktop-basics", "arabic-font", "gtk-apps-match", "icon-overrides", "windows-shortcuts", "desktop-menu", "launcher-cleanup", "default-apps", "andalus-desktop-app", "keyd-win-search"] {
            assert!(bundle.includes_in(get(id), &t), "andalus-desktop should include {id}");
        }
        for id in ["andalus-wallpapers", "brave-user", "andalus-desktop", "look-icons-papirus"] {
            assert!(!bundle.includes_in(get(id), &t), "andalus-desktop should not include {id}");
        }
        assert!(bundle.included.contains(&"look-icons-andalus".to_string()) && bundle.included.contains(&"kde-desktop-basics".to_string()));
    }

    #[test]
    fn when_a_change_shows() {
        use TakesEffect::*;
        let t = load().expect("tweaks load");
        let when = |id: &str| t.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("tweak {id}")).takes_effect();
        for id in ["look-effects-off", "look-minimize-magiclamp", "look-switcher-grid", "look-klassy-circles", "shortcut-guard", "alt-f4-power", "windows-shortcuts"] {
            assert_eq!(when(id), Now, "{id}");
        }
        for id in ["look-style-breeze", "look-font-inter", "look-gtk-adw-dark", "look-cursor-breeze", "thunar-explorer", "look-arabic-amiri"] {
            assert_eq!(when(id), Reopen, "{id}");
        }
        for id in ["numlock-on", "look-login-match", "look-splash-none", "gamemode-group", "noctalia-shell", "andalus-desktop"] {
            assert_eq!(when(id), Login, "{id}");
        }
        assert_eq!(when("look-boot-bgrt"), Restart);
    }

    #[test]
    fn the_desktops_font_is_no_orphan() {
        let named = ["ttf-fira-sans".to_string()].into();
        assert_eq!(orphans("ttf-fira-sans\nold-lib\n", &named), ["old-lib"]);
        assert!(orphans("ttf-fira-sans\n", &named).is_empty());
    }

    #[test]
    fn task_undo_marker() {
        assert!(script_can_undo("#!/usr/bin/env bash\n# x\nTASK_CAN_UNDO=1\nsource \"$(dirname \"$0\")/lib/common.sh\"\n"));
        // only before common.sh is sourced (common.sh reads it), and only as its own line
        assert!(!script_can_undo("source lib/common.sh\nTASK_CAN_UNDO=1\n"));
        assert!(!script_can_undo("# TASK_CAN_UNDO=1 is not set here\nsource lib/common.sh\n"));
        assert!(task_can_undo("window-buttons.sh"));
        for t in ["gtk-theme.sh", "klassy-icons.sh", "klassy-icons-light.sh", "icon-overrides.sh", "icon-overrides-light.sh", "material-you.sh"] {
            assert!(task_can_undo(t), "{t}: a part of the look that undo leaves behind");
        }
        assert!(!task_can_undo("brave-user.sh"));
        assert!(!task_can_undo("../window-buttons.sh"));
    }

    #[test]
    fn unified_window_buttons_is_wired() {
        let t = load().expect("tweaks load");
        let tw = t.iter().find(|x| x.id == "unified-window-buttons").expect("tweak");
        assert_eq!(tw.category, "desktop");
        assert!(tw.actions.iter().any(|a| matches!(a, Action::Task { script } if script == "window-buttons.sh")));
        assert!(data::dir().join("tasks/window-buttons.sh").is_file());
        // the task comes after the Klassy keys it reads
        let last = tw.actions.last().unwrap();
        assert!(matches!(last, Action::Task { .. }));
        let kv = |k: &str| tw.actions.iter().find_map(|a| match a {
            Action::Kconfig { key, value, .. } if key == k => Some(value.clone()),
            _ => None,
        });
        assert_eq!(kv("PercentMaximizedTopBottomMargins").as_deref(), Some("100"));
        assert_eq!(kv("FullHeightButtonWidthMarginLeft"), kv("FullHeightButtonWidthMarginRight"));
        // the Andalus title-bar style agrees with it (else each would undo the other)
        let win11 = t.iter().find(|x| x.id == "look-klassy-win11").expect("look-klassy-win11");
        for a in &tw.actions {
            if let Action::Kconfig { file, key, value, .. } = a {
                if file != "klassy/klassyrc" {
                    continue;
                }
                for b in &win11.actions {
                    if let Action::Kconfig { file: f2, key: k2, value: v2, .. } = b {
                        if f2 == file && k2 == key {
                            assert_eq!(v2, value, "look-klassy-win11 {key}");
                        }
                    }
                }
            }
        }
        let prof = std::fs::read_to_string(data::dir().join("profiles/andalus.toml")).unwrap();
        assert!(prof.contains("\"unified-window-buttons\""), "recommended: in the Andalus profile");
    }

    #[test]
    fn required_apps_exist() {
        let t = load().expect("tweaks load");
        let cat = crate::catalog::Catalog::load().expect("catalog");
        for tw in &t {
            for a in &tw.requires_apps {
                assert!(cat.app(a).is_some(), "{}: unknown app {a} in requires_apps", tw.id);
            }
        }
    }

    #[test]
    fn firewall_rule_identity_ignores_the_comment() {
        let a = Action::UfwAllow { ports: "53317".into(), proto: "any".into(), from: "lan".into(), comment: "LocalSend".into(), if_installed: vec!["localsend".into()] };
        let b = Action::UfwAllow { ports: "53317".into(), proto: "any".into(), from: "lan".into(), comment: String::new(), if_installed: vec![] };
        assert_eq!(a.dedup_key(), b.dedup_key());
    }

    /// Both new switches read On where the old setting, which did the two at once, was applied.
    #[test]
    fn the_openings_know_the_old_settings_rules() {
        let all = load().unwrap();
        let line = |proto: &str, ports: &str, net: &str| format!("### tuple ### allow {proto} {ports} 0.0.0.0/0 any {net} in comment=6b\n");
        let home = "192.168.1.0/24";
        let old = [line("any", "53317", home), line("tcp", "1714:1764", home), line("udp", "1714:1764", home)].concat();
        let on = |id: &str, rules: &str, net: &str| {
            let t = all.iter().find(|t| t.id == id).unwrap();
            let mut v = t.actions.iter().filter_map(|a| match a {
                Action::UfwAllow { ports, proto, .. } => Some(ufw_open(rules, ports, proto, |s| s == net)),
                _ => None,
            });
            let first = v.next().expect(id);
            first && v.all(|x| x)
        };
        for id in ["firewall-kdeconnect", "firewall-localsend"] {
            assert!(on(id, &old, home), "{id}");
            assert!(!on(id, &old, "10.0.0.0/24"), "{id}: that was another network");
            assert!(!on(id, "", home), "{id}");
        }
        assert!(!on("firewall-kdeconnect", &line("tcp", "1714:1764", home), home), "half of it is not it");
        assert!(!on("firewall-steam", &old, home) && !on("firewall-minecraft", &old, home) && !on("firewall-sunshine", &old, home));
    }

    #[test]
    fn an_opening_needs_its_app() {
        let all = load().unwrap();
        let t = |id: &str| all.iter().find(|t| t.id == id).unwrap();
        let none = std::collections::BTreeSet::new();
        let mut sys = System::default();
        sys.packages.insert("ufw".into(), Default::default());
        assert!(matches!(t("firewall-localsend").state(&sys), TweakState::NotApplicable(p) if p == ["localsend"]), "without LocalSend it is not On");
        sys.flatpaks.insert("org.localsend.localsend_app".into());
        assert!(t("firewall-localsend").applicable(&sys, &none) && !t("firewall-kdeconnect").applicable(&sys, &none));
        assert!(t("firewall-kdeconnect").applicable(&sys, &["kdeconnect".to_string()].into()));
    }

    #[test]
    fn lan_ranges() {
        assert!(private_net("192.168.100.0/24") && private_net("10.0.0.0/8") && private_net("172.20.0.0/16"));
        assert!(!private_net("0.0.0.0/0") && !private_net("8.8.8.0/24") && !private_net("172.40.0.0/16"));
    }
}

#[cfg(test)]
mod condition_tests {
    use super::*;

    #[test]
    fn someones_own_keyd_is_seen_in_any_file() {
        let d = crate::scratch::Scratch::new("keyd");
        assert_eq!(own_keyd(&d), None);
        std::fs::write(d.join("default.conf"), "# keyd: tap Win alone -> Win+S\n[ids]\n*\n").unwrap();
        std::fs::write(d.join("common"), "[main]\n").unwrap();
        assert_eq!(own_keyd(&d), None);
        std::fs::write(d.join("laptop.conf"), "[ids]\n*\n").unwrap();
        assert!(own_keyd(&d).unwrap().ends_with("laptop.conf"));
        std::fs::remove_file(d.join("laptop.conf")).unwrap();
        std::fs::write(d.join("default.conf"), "[ids]\n*\n[main]\ncapslock = esc\n").unwrap();
        assert!(own_keyd(&d).unwrap().ends_with("default.conf"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn conditions_are_known() {
        let sys = System::default();
        assert!(condition("bogus", &sys).is_err());
        let t: Tweak = toml::from_str("id = \"x\"\nname = \"X\"\ndescription = \"d\"\ncategory = \"c\"\nonly_if = [\"no-ananicy\"]\n[[action]]\ntype = \"group_add\"\ngroup = \"gamemode\"\n").unwrap();
        let mut sys = System::default();
        assert_eq!(t.precheck(&sys), None, "ananicy-cpp off: check the actions");
        sys.services.insert("ananicy-cpp.service".into());
        assert!(matches!(t.precheck(&sys), Some(Check::Unavailable(_))));
    }

    #[test]
    fn the_state_honours_only_if_and_done_if() {
        // a package that is not installed: Needed, unless a condition says otherwise
        let tw = |extra: &str| -> Tweak {
            toml::from_str(&format!("id = \"x\"\nname = \"X\"\ndescription = \"d\"\ncategory = \"c\"\n{extra}\n[[action]]\ntype = \"packages\"\ninstall = [\"zzz-not-there\"]\n")).unwrap()
        };
        let mut sys = System::default();
        assert!(matches!(tw("").state(&sys), TweakState::Needed(_)));
        assert_eq!(tw("done_if = [\"no-ananicy\"]").state(&sys), TweakState::Applied);
        sys.services.insert("ananicy-cpp.service".into());
        assert!(matches!(tw("only_if = [\"no-ananicy\"]").state(&sys), TweakState::Unavailable(_)));
        assert!(matches!(tw("when_installed = [\"steam\"]").state(&sys), TweakState::NotApplicable(p) if p == ["steam"]));
    }

    #[test]
    fn the_studio_task_is_unavailable_without_andalus_studio() {
        // (the only test that reads this variable)
        std::env::set_var("ANDALUS_CENTER_FAKE_NO_STUDIO", "1");
        let sys = System::default();
        assert!(!studio_installed());
        let why = match (Action::Task { script: "andalus-desktop.sh".into() }).check(&sys) {
            Check::Unavailable(w) => w.to_string(),
            other => panic!("{other:?}"),
        };
        assert!(why.contains("andalus-studio") && why.contains("makepkg"), "{why}");
        assert!(condition("andalus-studio", &sys).is_err());
        std::env::remove_var("ANDALUS_CENTER_FAKE_NO_STUDIO");
    }
    /// KDE keeps a launcher's own shortcut (X-KDE-Shortcuts) out of kglobalshortcutsrc while it is
    /// unchanged: the shortcuts task must read that as set, or "Apply recommended" never ends
    /// (the Andalus Studio keys Win+Alt+W / L / B / E showed as "not applied" after every apply).
    #[test]
    fn launcher_shortcuts_count_from_the_launcher() {
        let script = data::dir().join("tasks").join("shortcuts.sh");
        if std::process::Command::new("python3").arg("-V").output().is_err() || !script.is_file() {
            return;
        }
        let d = crate::scratch::Scratch::new("shortcuts");
        let (home, sys) = (d.join("home"), d.join("sys"));
        std::fs::create_dir_all(home.join(".config")).unwrap();
        std::fs::create_dir_all(sys.join("applications")).unwrap();
        std::fs::write(home.join(".config/kglobalshortcutsrc"), "[kwin]\n").unwrap();
        let run = || {
            let o = std::process::Command::new("bash")
                .arg(&script)
                .arg("--check")
                .env("HOME", &home)
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("XDG_DATA_HOME")
                .env("XDG_DATA_DIRS", &sys)
                .output()
                .unwrap();
            String::from_utf8_lossy(&o.stderr).to_string()
        };
        let without = run();
        assert!(without.contains("andalus-desktop-bars.desktop / _launch: none -> Meta+Alt+B"), "{without}");
        for (f, k) in [("wallpapers", "W"), ("layouts", "L"), ("bars", "B"), ("widgets", "E")] {
            let text = format!("[Desktop Entry]\nType=Application\nName=x\nExec=andalus-desktop {f}\nX-KDE-Shortcuts=Meta+Alt+{k}\n");
            std::fs::write(sys.join("applications").join(format!("andalus-desktop-{f}.desktop")), text).unwrap();
        }
        let with = run();
        assert!(!with.contains("andalus-desktop-"), "{with}");
        // a key the user removed in System Settings is a difference again
        std::fs::write(home.join(".config/kglobalshortcutsrc"), "[services][andalus-desktop-bars.desktop]\n_launch=none\n").unwrap();
        let removed = run();
        assert!(removed.contains("andalus-desktop-bars.desktop / _launch: none -> Meta+Alt+B") && !removed.contains("andalus-desktop-layouts"), "{removed}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
