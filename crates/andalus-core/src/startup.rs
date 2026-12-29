//! What starts with the session, and switching it off and on again.
//!
//! Two sources, both as the desktop itself reads them:
//!
//! - **autostart files** (freedesktop's autostart specification): `~/.config/autostart/*.desktop`, then
//!   the system's (`/etc/xdg/autostart`); a file of the person's stands for the system's of the same
//!   name. `OnlyShowIn`, `NotShowIn`, `TryExec` and `Hidden` count, and KDE's
//!   `X-KDE-autostart-condition`. Files with `X-systemd-skip=true` are started by a unit of the desktop
//!   whatever `Hidden` says (systemd-xdg-autostart-generator): a switch for them would do nothing.
//! - **the person's own services**: `*.service` in `~/.config/systemd/user`, and those of the system the
//!   person enabled (a link in one of the `*.wants` there). Never a system unit, and never what the
//!   distribution enables for everybody (`/etc/systemd/user`).
//!
//! Off is the standard, reversible way. A file: `Hidden=true`, in a copy when the file is the system's;
//! in the person's own only that line changes. A service: its links in `*.wants` go, as `systemctl
//! --user disable` does. Nothing that runs is stopped or started. The state before is journalled
//! (kinds [`FILE`] and [`UNIT`]) and Undo puts back the same bytes, or the same link. Switching
//! back what was switched here is that undo, as long as nobody changed it since.
//!
//! Adding a program ([`add`]) puts a copy of its menu entry in `~/.config/autostart`, as KDE's own page
//! does; where the program has an argument for it (`quiet` in the table) it starts without its window.
//! Taking it out again ([`remove`]) is the undo of that, so only for what was added here and is as
//! Andalus left it.
//!
//! What belongs to the desktop is told by `data/guides/startup.toml` and by the files themselves; it is
//! shown and cannot be switched ([`Held`]).
use crate::journal::{self, Entry, Standing};
use crate::l10n::Lang;
use crate::live::{self, Usage, Wanted};
use crate::trouble::L;
use crate::{apply, data, tweaks, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Journal kinds: an autostart file by its path, a service of the person by its name.
pub const FILE: &str = "autostart";
pub const UNIT: &str = "autostart_unit";

/// Where things are, and which desktop this is.
#[derive(Debug, Clone)]
pub struct Places {
    /// `~/.config`
    pub config: PathBuf,
    /// `/etc/xdg` and the like, the most important first
    pub system: Vec<PathBuf>,
    /// where menu entries are, the most important first
    pub menus: Vec<PathBuf>,
    /// the folders of the units that packages bring
    pub vendor: Vec<PathBuf>,
    /// `XDG_CURRENT_DESKTOP`
    pub desktops: Vec<String>,
    pub root: PathBuf,
}

impl Places {
    pub fn now() -> Places {
        let root = live::root();
        let set = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let under = |d: &str| root.join(d.trim_start_matches('/'));
        let list = |v: String| v.split(':').filter(|d| d.starts_with('/')).map(str::to_string).collect::<Vec<_>>();
        // (a made-up machine has its own /etc, whatever this session says)
        let dirs = set("XDG_CONFIG_DIRS").filter(|_| root == Path::new("/")).map(list).filter(|v| !v.is_empty()).unwrap_or_else(|| vec!["/etc/xdg".into()]);
        let share = set("XDG_DATA_HOME").filter(|d| d.starts_with('/')).map_or_else(|| data::home().join(".local/share"), PathBuf::from);
        let mut menus = vec![share.join("applications"), share.join("flatpak/exports/share/applications")];
        menus.extend(["/usr/local/share/applications", "/usr/share/applications", "/var/lib/flatpak/exports/share/applications"].map(under));
        Places {
            menus,
            config: set("XDG_CONFIG_HOME").filter(|d| d.starts_with('/')).map_or_else(|| data::home().join(".config"), PathBuf::from),
            system: dirs.iter().map(|d| under(d)).collect(),
            vendor: ["/etc/systemd/user", "/usr/local/lib/systemd/user", "/usr/lib/systemd/user"].map(under).to_vec(),
            desktops: set("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').filter(|d| !d.is_empty()).map(str::to_string).collect(),
            root,
        }
    }

    fn own(&self) -> PathBuf {
        self.config.join("autostart")
    }

    fn units(&self) -> PathBuf {
        self.config.join("systemd/user")
    }

    pub(crate) fn is_desktop(&self, list: &str) -> bool {
        list.split(';').map(str::trim).any(|d| self.desktops.iter().any(|x| x == d))
    }

    /// The path of an autostart file as the journal has it: `~/…` when it is in the home folder.
    fn key(&self, file: &str) -> String {
        let p = self.own().join(file);
        match p.strip_prefix(data::home()) {
            Ok(r) if data::home().is_absolute() => format!("~/{}", r.display()),
            _ => p.display().to_string(),
        }
    }

    /// Is this program here?
    pub(crate) fn has(&self, program: &str) -> bool {
        if program.starts_with('/') {
            // (one in the person's home is where it says, on a made-up machine too)
            return self.root.join(program.trim_start_matches('/')).exists() || Path::new(program).starts_with(data::home()) && Path::new(program).exists();
        }
        if self.root != Path::new("/") {
            return ["usr/bin", "usr/local/bin"].iter().any(|d| self.root.join(d).join(program).exists());
        }
        crate::system::have(program)
    }
}

// ------------------------------------------------------------------------------------- the files

/// The keys of a desktop file's own group; a later line wins, as everywhere.
pub(crate) fn keys(text: &str) -> BTreeMap<String, String> {
    let group = text.lines().map(str::trim).skip_while(|l| *l != HEAD).skip(1).take_while(|l| !l.starts_with('['));
    group.filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

const HEAD: &str = "[Desktop Entry]";

pub(crate) fn truthy(v: Option<&String>) -> bool {
    v.is_some_and(|v| ["true", "1", "yes", "on"].iter().any(|t| v.eq_ignore_ascii_case(t)))
}

/// The file with `Hidden=true`, or without any `Hidden` (as KDE's own page does it). Every other byte
/// stays: comments, order, line ends, what is not UTF-8.
fn with_hidden(bytes: &[u8], hidden: bool) -> Result<Vec<u8>> {
    let lines: Vec<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
    let trim = |l: &[u8]| String::from_utf8_lossy(l).trim().to_string();
    let is_key = |l: &[u8]| trim(l).split_once('=').is_some_and(|(k, _)| k.trim() == "Hidden");
    let head = lines.iter().position(|l| trim(l) == HEAD).ok_or("not a desktop file")?;
    let end = lines.iter().skip(head + 1).position(|l| trim(l).starts_with('[')).map_or(lines.len(), |n| head + 1 + n);
    let eol: &[u8] = if lines[head].ends_with(b"\r\n") { b"\r\n" } else { b"\n" };
    let there = lines[head + 1..end].iter().any(|l| is_key(l));
    let mut out = Vec::with_capacity(bytes.len() + 16);
    for (i, l) in lines.iter().enumerate() {
        let ours = i > head && i < end && is_key(l);
        if ours && !hidden {
            continue;
        }
        if ours {
            out.extend_from_slice(b"Hidden=true");
            let cut = l.iter().rposition(|b| *b != b'\n' && *b != b'\r').map_or(0, |n| n + 1);
            out.extend_from_slice(&l[cut..]);
            continue;
        }
        out.extend_from_slice(l);
        if i == head && hidden && !there {
            if !l.ends_with(b"\n") {
                out.extend_from_slice(eol);
            }
            out.extend_from_slice(b"Hidden=true");
            out.extend_from_slice(eol);
        }
    }
    Ok(out)
}

/// The words of a command line, as far as quotes go.
pub(crate) fn words(exec: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted, mut any) = (vec![], String::new(), None, false);
    let mut it = exec.chars();
    while let Some(c) = it.next() {
        match (c, quoted) {
            ('\\', _) => word.extend(it.next()),
            (c, Some(q)) if c == q => quoted = None,
            ('"' | '\'', None) => (quoted, any) = (Some(c), true),
            (c, None) if c.is_whitespace() => {
                if any || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                any = false;
            }
            _ => word.push(c),
        }
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    out
}

pub(crate) fn base(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

/// What a command line starts: the file that has to be there, and what its process will be called.
/// (For a shell or an interpreter the name says nothing: only its unit tells whether it runs.)
pub(crate) fn command(exec: &str) -> (Option<String>, Option<String>) {
    let w = words(exec);
    let skip = usize::from(w.first().is_some_and(|x| base(x) == "env"));
    let Some(first) = w.iter().skip(skip).find(|x| skip == 0 || !x.contains('=') && !x.starts_with('-')) else { return (None, None) };
    let name = base(first);
    let vague = ["sh", "bash", "zsh", "fish", "python", "python3", "flatpak", "gapplication", "gtk-launch", "systemctl", "dbus-send"].contains(&name);
    // (a web app or a game is a part of the program that opens it)
    let inside = ["://", "--app=", "--app-id=", "--profile-directory="].iter().any(|x| exec.contains(x));
    (Some(first.clone()), (!vague && !inside).then(|| name.to_string()))
}

/// The id a Flatpak's processes run under.
pub(crate) fn flatpak_id(exec: &str) -> Option<String> {
    let w = words(exec);
    let run = w.iter().position(|x| base(x) == "flatpak").and_then(|i| w[i + 1..].iter().position(|x| x == "run").map(|n| i + n + 2))?;
    w[run..].iter().find(|x| !x.starts_with('-')).cloned()
}

// ------------------------------------------------------------------------------------- the table

/// Whose a part is, and so why it has no switch here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Held {
    /// the desktop, or something every session needs
    Desktop,
    /// Andalus's own (the bar, Studio): Andalus sets it up and takes it away as a whole
    Andalus,
    /// a part of the look: chosen on the Look page
    Look,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Known {
    /// the file's or unit's name without its ending, or the program it runs; `*` at the end: any more
    names: Vec<String>,
    #[serde(default)]
    held: Option<Held>,
    /// the argument that starts it without its window
    #[serde(default)]
    quiet: Option<String>,
    say: L,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    #[allow(dead_code)]
    schema: u32,
    known: Vec<Known>,
}

fn table() -> Result<Table> {
    let p = data::dir().join("guides/startup.toml");
    let text = data::read(&p)?;
    data::schema(&text, "guides/startup.toml")?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))
}

/// For `andalus data check`.
pub fn check_table() -> Result<()> {
    let arabic = |s: &str| s.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c));
    let mut seen = BTreeSet::new();
    for k in table()?.known {
        for n in &k.names {
            if n.trim_end_matches('*').len() < 3 || !seen.insert(n.clone()) {
                return Err(format!("startup.toml: '{n}' is too short or there twice"));
            }
        }
        if k.quiet.as_ref().is_some_and(|q| !q.starts_with('-') || !q.chars().all(|c| c == '-' || c.is_ascii_lowercase())) {
            return Err(format!("startup.toml: {:?}: 'quiet' is one plain argument", k.names));
        }
        if k.names.is_empty() || k.say.en.is_empty() || arabic(&k.say.en) || !arabic(&k.say.ar) {
            return Err(format!("startup.toml: {:?}: a text in both languages is missing", k.names));
        }
    }
    Ok(())
}

impl Table {
    fn of(&self, id: &str, program: Option<&str>) -> Option<&Known> {
        let fits = |n: &str, x: &str| match n.strip_suffix('*') {
            Some(start) => x.get(..start.len()).is_some_and(|b| b.eq_ignore_ascii_case(start)),
            None => n.eq_ignore_ascii_case(x),
        };
        let hit = |x: &str| self.known.iter().find(|k| k.names.iter().any(|n| fits(n, x)));
        hit(id).or_else(|| program.and_then(hit))
    }
}

// ---------------------------------------------------------------------------------- what there is

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Service,
}

/// Something that starts with the session, or would if it were on.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub kind: Kind,
    /// "discord.desktop", "syncthing.service"
    pub id: String,
    pub name: String,
    /// what it is, in a sentence; empty when nobody says
    pub what: String,
    pub icon: Option<String>,
    pub on: bool,
    pub held: Option<Held>,
    /// it is on, but starts only when a setting of its own says so, and that says no
    pub waits: bool,
    /// its program is not here any more
    pub gone: bool,
    /// it opens inside another program (a web app): whether it runs cannot be told
    pub inside: bool,
    /// it was added here and nobody changed it since: it can be taken out again
    pub added: bool,
    pub usage: Option<Usage>,
    /// what to look for among the processes
    wanted: Wanted,
}

pub(crate) fn stem(id: &str) -> &str {
    id.rsplit_once('.').map_or(id, |x| x.0)
}

pub(crate) fn local(k: &BTreeMap<String, String>, key: &str, lang: Lang) -> Option<String> {
    let own = if lang == Lang::Ar { k.get(&format!("{key}[ar]")) } else { None };
    own.or_else(|| k.get(key)).filter(|v| !v.is_empty()).cloned()
}

pub(crate) fn read_keys(p: &Path) -> Option<BTreeMap<String, String>> {
    std::fs::read(p).ok().map(|b| keys(&String::from_utf8_lossy(&b)))
}

pub(crate) fn names_in(dir: &Path, end: &str) -> Vec<String> {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    all.filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(end) && !n.starts_with('.')).collect()
}

/// KDE's own condition, `file:group:key:default`.
fn condition_holds(c: &str) -> bool {
    let f: Vec<&str> = c.split(':').collect();
    let [file, group, key, default] = f[..] else { return true };
    let v = crate::settings::kread_groups(file, &[group.to_string()], key).unwrap_or_else(|| default.to_string());
    truthy(Some(&v))
}

fn file_entry(p: &Places, t: &Table, id: &str, lang: Lang) -> Option<Program> {
    let own = read_keys(&p.own().join(id));
    let system = p.system.iter().find_map(|d| read_keys(&d.join("autostart").join(id)));
    let theirs = own.is_none();
    let on = !truthy(own.as_ref().or(system.as_ref())?.get("Hidden"));
    // (a file of two lines that only says "Hidden" is a common way to switch one of the system's off)
    let mut k = system.clone().unwrap_or_default();
    k.extend(own.unwrap_or_default());
    if k.get("Type").is_some_and(|t| t != "Application") {
        return None;
    }
    if k.get("OnlyShowIn").is_some_and(|l| !p.is_desktop(l)) || k.get("NotShowIn").is_some_and(|l| p.is_desktop(l)) {
        return None;
    }
    let exec = k.get("Exec").filter(|e| !e.is_empty())?;
    let (file, program) = command(exec);
    let missing = k.get("TryExec").filter(|x| !x.is_empty()).is_some_and(|x| !p.has(x));
    let gone = missing || file.is_some_and(|f| !p.has(&f));
    // one of the system's without its program is no program of this PC
    if gone && theirs {
        return None;
    }
    let known = t.of(stem(id), program.as_deref());
    let desktop = truthy(k.get("X-systemd-skip")) || system.as_ref().and_then(|s| s.get("OnlyShowIn")).is_some_and(|l| p.is_desktop(l));
    let kde = p.desktops.iter().any(|d| d == "KDE");
    let mut ids = vec![stem(id).to_string()];
    ids.extend(flatpak_id(exec));
    Some(Program {
        kind: Kind::File,
        // (a web app without a name of its own is called by its address)
        name: local(&k, "Name", lang).map(|n| n.strip_prefix("https://").map_or(n.clone(), |h| h.trim_end_matches('/').to_string())).unwrap_or_else(|| stem(id).to_string()),
        what: known.map(|x| x.say.get(lang).to_string()).or_else(|| local(&k, "Comment", lang)).or_else(|| local(&k, "GenericName", lang)).unwrap_or_default(),
        icon: k.get("Icon").filter(|i| !i.is_empty()).cloned(),
        on,
        held: known.and_then(|x| x.held).or(desktop.then_some(Held::Desktop)),
        waits: on && kde && k.get("X-KDE-autostart-condition").is_some_and(|c| !condition_holds(c)),
        gone,
        inside: program.is_none() && ["--app=", "--app-id="].iter().any(|x| exec.contains(x)),
        added: false,
        usage: None,
        id: id.to_string(),
        wanted: Wanted { ids, service: None, program },
    })
}

/// The folders of links that start units: "graphical-session.target.wants".
fn link_dirs(p: &Places) -> Vec<String> {
    let mut v = names_in(&p.units(), ".wants");
    v.extend(names_in(&p.units(), ".requires"));
    v.sort();
    v
}

/// The links that start a unit, a line each: "graphical-session.target.wants\t/usr/lib/…"; None: none.
fn links(p: &Places, unit: &str) -> Option<String> {
    let of = |d: &String| Some(format!("{d}\t{}", std::fs::read_link(p.units().join(d).join(unit)).ok()?.to_str()?));
    let v: Vec<String> = link_dirs(p).iter().filter_map(of).collect();
    (!v.is_empty()).then(|| v.join("\n"))
}

/// A unit's own file: the person's, else a package's. One that is masked has none.
fn unit_file(p: &Places, unit: &str) -> Option<PathBuf> {
    // ("syncthing@me.service" is written in "syncthing@.service")
    let template = unit.split_once('@').map(|(a, b)| format!("{a}@.{}", b.rsplit_once('.').map_or("service", |x| x.1)));
    let dirs = std::iter::once(p.units()).chain(p.vendor.iter().cloned());
    let f = dirs.flat_map(|d| std::iter::once(unit.to_string()).chain(template.clone()).map(move |n| d.join(n))).find(|f| f.exists())?;
    (std::fs::canonicalize(&f).ok()? != Path::new("/dev/null")).then_some(f)
}

/// The values of a key in a group of a unit file, all of them.
fn unit_key(text: &str, group: &str, key: &str) -> Vec<String> {
    let head = format!("[{group}]");
    let lines = text.lines().map(str::trim).skip_while(|l| *l != head).skip(1).take_while(|l| !l.starts_with('['));
    lines.filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string()).collect()
}

/// The folders its links belong in, by its `[Install]`.
fn wanted_by(text: &str) -> Vec<String> {
    let of = |key: &str, end: &str| -> Vec<String> { unit_key(text, "Install", key).iter().flat_map(|v| v.split_whitespace()).filter(|t| plain(t) && t.ends_with(".target")).map(|t| format!("{t}.{end}")).collect() };
    let mut v = of("WantedBy", "wants");
    v.extend(of("RequiredBy", "requires"));
    v
}

/// One name, not a way through folders.
fn plain(n: &str) -> bool {
    !n.is_empty() && !n.starts_with(['.', '-']) && !n.contains(['/', '\0', '\n', '\t'])
}

fn service_entry(p: &Places, t: &Table, unit: &str, lang: Lang) -> Option<Program> {
    let text = String::from_utf8_lossy(&std::fs::read(unit_file(p, unit)?).ok()?).to_string();
    let on = links(p, unit).is_some();
    // (what no session starts, such as one that others call, is not ours to list)
    if !on && wanted_by(&text).is_empty() {
        return None;
    }
    let exec = unit_key(&text, "Service", "ExecStart").into_iter().rfind(|e| !e.is_empty()).unwrap_or_default();
    let (file, program) = command(exec.trim_start_matches(['-', '@', ':', '+', '!']));
    let known = t.of(stem(unit), program.as_deref());
    let what = unit_key(&text, "Unit", "Description").pop().unwrap_or_default();
    let instance = unit.split_once('@').map(|x| stem(x.1)).unwrap_or_default();
    let what = what.replace("%i", instance).replace("%I", instance);
    let name = program.clone().unwrap_or_else(|| stem(unit).to_string());
    Some(Program {
        kind: Kind::Service,
        id: unit.to_string(),
        name: name.chars().next().map(|c| c.to_uppercase().chain(name.chars().skip(1)).collect()).unwrap_or_default(),
        what: known.map(|x| x.say.get(lang).to_string()).unwrap_or(what),
        icon: Some(name),
        on,
        held: known.and_then(|x| x.held),
        waits: false,
        gone: file.is_some_and(|f| !f.contains('%') && !p.has(&f)),
        inside: false,
        added: false,
        usage: None,
        wanted: Wanted { ids: vec![], service: Some(unit.to_string()), program: None },
    })
}

/// The services that are the person's: their own files, and the links they made; and those that were
/// switched off here (nothing else would show them again).
fn services(p: &Places) -> BTreeSet<String> {
    let mut v: BTreeSet<String> = names_in(&p.units(), ".service").into_iter().collect();
    v.extend(link_dirs(p).iter().flat_map(|d| names_in(&p.units().join(d), ".service")));
    v.extend(apply::read_journal().into_iter().filter(|e| e.kind == UNIT && plain(&e.key)).map(|e| e.key));
    v
}

fn collect(p: &Places, lang: Lang) -> Result<Vec<Program>> {
    let t = table()?;
    let mut files: BTreeSet<String> = names_in(&p.own(), ".desktop").into_iter().collect();
    files.extend(p.system.iter().flat_map(|d| names_in(&d.join("autostart"), ".desktop")));
    let mut v: Vec<Program> = files.iter().filter_map(|id| file_entry(p, &t, id, lang)).collect();
    let past = Past::read();
    v.iter_mut().for_each(|e| e.added = past.added(p, &e.id).is_some());
    v.extend(services(p).iter().filter_map(|u| service_entry(p, &t, u, lang)));
    // by name, always in the same order: a row that is switched stays where it is
    v.sort_by_cached_key(|e| (e.name.to_lowercase(), e.id.clone()));
    Ok(v)
}

/// All of it, with what each uses now. Reads files and every process: for a thread of its own.
pub fn read(lang: Lang) -> Result<Vec<Program>> {
    read_in(&Places::now(), lang)
}

pub fn read_in(p: &Places, lang: Lang) -> Result<Vec<Program>> {
    let mut v = collect(p, lang)?;
    let now = usage(&v);
    v.iter_mut().zip(now).for_each(|(e, u)| e.usage = u);
    Ok(v)
}

/// How many of the person's own programs start by themselves. No process is read for it.
pub fn starting(lang: Lang) -> Result<usize> {
    Ok(collect(&Places::now(), lang)?.iter().filter(|p| p.on && p.held.is_none()).count())
}

/// What these use now, in their order; only the processes are read.
pub fn usage(v: &[Program]) -> Vec<Option<Usage>> {
    live::usage(&live::root(), &v.iter().map(|e| e.wanted.clone()).collect::<Vec<_>>())
}

/// Does the desktop open again what was open at the last logout (KDE)? None: not known here.
pub fn reopens() -> Option<bool> {
    let p = Places::now();
    let mode = p.desktops.iter().any(|d| d == "KDE").then(|| crate::settings::kread_opt("ksmserverrc", "General", "loginMode"))?;
    Some(!matches!(mode.as_deref(), Some("emptySession" | "restoreSavedSession")))
}

// ------------------------------------------------------------------------------------- switching

/// The run a switch made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switched {
    /// a new change, in the History under this number
    New(String),
    /// our own change was taken back: everything is as before it
    Back(String),
    /// it was so already
    Same,
}

/// One change at a time: two quick presses are two runs, one after the other.
static ONE: Mutex<()> = Mutex::new(());

/// Switch one on or off, from the next login on. What runs now goes on running.
pub fn switch(kind: Kind, id: &str, on: bool) -> Result<Switched> {
    switch_in(&Places::now(), kind, id, on)
}

pub fn switch_in(p: &Places, kind: Kind, id: &str, on: bool) -> Result<Switched> {
    if !plain(id) {
        return Err(format!("refusing the name {id:?}"));
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let t = table()?;
    let entry = || match kind {
        Kind::File => file_entry(p, &t, id, Lang::En),
        Kind::Service => service_entry(p, &t, id, Lang::En),
    };
    // (as it is on the disk now, not as the page showed it)
    let now = entry().ok_or_else(|| format!("{id} is not there any more"))?;
    if now.held.is_some() {
        return Err(format!("{id} is a part of the desktop"));
    }
    if now.on == on {
        return Ok(Switched::Same);
    }
    let key = match kind {
        Kind::File => p.key(id),
        Kind::Service => id.to_string(),
    };
    let name = if kind == Kind::File { FILE } else { UNIT };
    // (one that was added here stays in the list when it is off: taking it out is `remove`)
    let past = Past::read();
    if let Some(run) = past.ours(name, &key).filter(|r| kind == Kind::Service || past.added(p, id).is_none_or(|runs| runs.last() != Some(r))) {
        back(&run)?;
        if entry().is_some_and(|e| e.on == on) {
            return Ok(Switched::Back(run));
        }
    }
    let run = apply::new_run_id();
    journal::touched();
    match kind {
        Kind::File => change_file(p, &run, &key, id, on)?,
        Kind::Service => change_links(p, &run, id, on)?,
    }
    journal::note_written(&run, &journal::touched());
    Ok(Switched::New(run))
}

/// The journal, read once.
struct Past {
    journal: Vec<Entry>,
    undos: BTreeSet<String>,
    undone: BTreeSet<String>,
}

impl Past {
    fn read() -> Past {
        let (undos, undone) = apply::undo_records();
        Past { journal: apply::read_journal(), undos, undone }
    }

    /// The changes of a thing that are in effect, the newest first.
    fn of<'a>(&'a self, kind: &'a str, key: &'a str) -> impl Iterator<Item = &'a Entry> {
        self.journal.iter().rev().filter(move |e| e.kind == kind && e.key == key && !self.undos.contains(&e.run) && !self.undone.contains(&e.run))
    }

    /// The run that changed this last, if nobody touched the thing since.
    fn ours(&self, kind: &str, key: &str) -> Option<String> {
        let e = self.of(kind, key).next()?;
        (journal::standing(e, &journal::left(&e.run)) == Standing::Ours).then(|| e.run.clone())
    }

    /// The runs from the last one back to the one that added this file, when each found it as the one
    /// before had left it: undoing them in this order takes the file out, and only what is ours.
    fn added(&self, p: &Places, id: &str) -> Option<Vec<String>> {
        if p.system.iter().any(|d| d.join("autostart").join(id).exists()) {
            return None;
        }
        let key = p.key(id);
        self.of(FILE, &key).next()?;
        let mut now = file_state(&p.own().join(id))?;
        let mut runs = vec![];
        for e in self.of(FILE, &key) {
            let left = journal::left(&e.run).get(&(FILE.to_string(), key.clone())).cloned()?;
            if now.is_none() || left != now {
                return None;
            }
            runs.push(e.run.clone());
            if e.before.is_none() {
                return Some(runs);
            }
            now = before_state(e)?;
        }
        None
    }
}

// --------------------------------------------------------------------------- adding and taking out

/// A program of the menu that could start with the session.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// "org.telegram.desktop.desktop"
    pub id: String,
    pub name: String,
    pub what: String,
    pub icon: Option<String>,
    /// it can start without its window
    pub quiet: bool,
}

struct Found {
    offer: Offer,
    text: Vec<u8>,
    quiet: Option<String>,
    program: Option<String>,
}

fn menu_entry(p: &Places, t: &Table, id: &str, lang: Lang) -> Option<Found> {
    let text = p.menus.iter().find_map(|d| std::fs::read(d.join(id)).ok())?;
    let k = keys(&String::from_utf8_lossy(&text));
    let hidden = ["NoDisplay", "Hidden", "Terminal"].iter().any(|x| truthy(k.get(*x)));
    if hidden || k.get("Type").is_some_and(|t| t != "Application") || k.get("OnlyShowIn").is_some_and(|l| !p.is_desktop(l)) || k.get("NotShowIn").is_some_and(|l| p.is_desktop(l)) {
        return None;
    }
    let exec = k.get("Exec").filter(|e| !e.is_empty())?;
    let (file, program) = command(exec);
    if !p.has(&file?) || k.get("TryExec").filter(|x| !x.is_empty()).is_some_and(|x| !p.has(x)) {
        return None;
    }
    let known = t.of(stem(id), program.as_deref());
    if known.is_some_and(|k| k.held.is_some()) {
        return None;
    }
    // (a game or a web app is opened by its program: the argument would go to that)
    let inside = program.is_none() && flatpak_id(exec).is_none();
    let quiet = known.filter(|_| !inside).and_then(|k| k.quiet.clone());
    let offer = Offer {
        id: id.to_string(),
        name: local(&k, "Name", lang)?,
        what: known.map(|x| x.say.get(lang).to_string()).or_else(|| local(&k, "Comment", lang)).or_else(|| local(&k, "GenericName", lang)).unwrap_or_default(),
        icon: k.get("Icon").filter(|i| !i.is_empty()).cloned(),
        quiet: quiet.is_some(),
    };
    Some(Found { offer, text, quiet, program })
}

/// The programs of the menu that are not in the list yet, by name. Reads files: for a thread of its own.
pub fn offers(lang: Lang) -> Result<Vec<Offer>> {
    offers_in(&Places::now(), lang)
}

pub fn offers_in(p: &Places, lang: Lang) -> Result<Vec<Offer>> {
    let t = table()?;
    let there = collect(p, lang)?;
    let ids: BTreeSet<String> = p.menus.iter().flat_map(|d| names_in(d, ".desktop")).collect();
    let new = |f: &Found| !there.iter().any(|e| e.id == f.offer.id || f.program.is_some() && e.wanted.program == f.program || e.kind == Kind::Service && f.program.as_deref() == Some(stem(&e.id)));
    let mut v: Vec<Offer> = ids.iter().filter_map(|id| menu_entry(p, &t, id, lang)).filter(new).map(|f| f.offer).collect();
    v.sort_by_cached_key(|o| (o.name.to_lowercase(), o.id.clone()));
    Ok(v)
}

/// The command line with one more argument for the program: before what stands for files (`%U`,
/// Flatpak's `@@u`) and before a lone `--`, after which nothing is an option any more.
fn with_argument(exec: &str, arg: &str) -> String {
    let exec = exec.trim();
    let mut at = exec.len();
    let mut from = 0;
    for w in exec.split_whitespace() {
        let i = from + exec[from..].find(w).unwrap_or(0);
        from = i + w.len();
        let bare = w.trim_matches('"');
        if bare == arg {
            return exec.to_string();
        }
        if i > 0 && (bare == "--" || bare.starts_with("@@") || bare.len() == 2 && bare.starts_with('%') && bare != "%%") {
            at = i;
            break;
        }
    }
    format!("{} {arg} {}", exec[..at].trim_end(), &exec[at..]).trim_end().to_string()
}

/// The same file with this argument in the command of its own group; every other byte stays.
fn quietly(text: &[u8], arg: &str) -> Vec<u8> {
    let (mut out, mut own) = (Vec::with_capacity(text.len() + 32), false);
    for l in text.split_inclusive(|b| *b == b'\n') {
        let line = std::str::from_utf8(l).unwrap_or_default();
        if line.trim().starts_with('[') {
            own = line.trim() == HEAD;
        }
        match line.split_once('=').filter(|(k, _)| own && k.trim() == "Exec") {
            Some((k, v)) => {
                let end = &v[v.trim_end_matches(['\r', '\n']).len()..];
                out.extend_from_slice(format!("{k}={}{end}", with_argument(v, arg)).as_bytes());
            }
            None => out.extend_from_slice(l),
        }
    }
    out
}

/// Let a program of the menu start with the session, from the next login on. Returns the run.
pub fn add(id: &str, quiet: bool) -> Result<String> {
    add_in(&Places::now(), id, quiet)
}

pub fn add_in(p: &Places, id: &str, quiet: bool) -> Result<String> {
    if !plain(id) || !id.ends_with(".desktop") {
        return Err(format!("refusing the name {id:?}"));
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let found = menu_entry(p, &table()?, id, Lang::En).ok_or_else(|| format!("{id} is not there any more"))?;
    let own = p.own().join(id);
    // (never over something that is there already, on or off)
    if std::fs::symlink_metadata(&own).is_ok() || p.system.iter().any(|d| d.join("autostart").join(id).exists()) {
        return Err(format!("{id} is in the list already"));
    }
    let body = match found.quiet.filter(|_| quiet) {
        Some(arg) => quietly(&found.text, &arg),
        None => found.text,
    };
    let (run, key) = (apply::new_run_id(), p.key(id));
    journal::touched();
    journal::add(&Entry::new(&run, FILE, &key, None))?;
    put(&own, &body, None)?;
    journal::note_written(&run, &journal::touched());
    Ok(run)
}

/// Take out what [`add`] put there, with every switch since.
pub fn remove(id: &str) -> Result<()> {
    remove_in(&Places::now(), id)
}

pub fn remove_in(p: &Places, id: &str) -> Result<()> {
    if !plain(id) {
        return Err(format!("refusing the name {id:?}"));
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let runs = Past::read().added(p, id).ok_or_else(|| format!("{id} was not added here, or was changed since"))?;
    runs.iter().try_for_each(|r| back(r))
}

/// Undo one switch.
pub fn take_back(run: &str) -> Result<()> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    back(run)
}

fn back(run: &str) -> Result<()> {
    let u = apply::plan_undo(run);
    if u.user.is_empty() || u.user.iter().any(|e| e.kind != FILE && e.kind != UNIT) {
        return Err(u.not_undone.first().map_or_else(|| "nothing to undo".into(), |t| t.render(crate::l10n::session_lang())));
    }
    let r = u.user.iter().try_for_each(|e| apply::undo_user(run, e));
    apply::record_undo(run, &u.job.run, usize::from(r.is_err()));
    r
}

/// Put `body` at `path` in one move; a link there becomes a file, what it led to is not touched.
fn put(path: &Path, body: &[u8], like: Option<&Path>) -> Result<()> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let tmp = path.with_file_name(format!(".{}.andalus-{}", path.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))?;
        std::fs::write(&tmp, body)?;
        if let Some(m) = like.and_then(|l| std::fs::metadata(l).ok()) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::File::open(&tmp)?.sync_all()?;
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err(e)
    })
}

/// How an autostart file is now: "link <where to>", "file <hash>", None: there is none.
fn file_state(path: &Path) -> Option<Option<String>> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_symlink() => std::fs::read_link(path).ok()?.to_str().map(|t| Some(format!("link {t}"))),
        Ok(_) => std::fs::read(path).ok().map(|b| Some(format!("file {}", tweaks::task_hash(&b)))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
        Err(_) => None,
    }
}

/// Keep what is at `path` for Undo of `run`; returns what the journal says of it.
fn keep(run: &str, key: &str, path: &Path) -> Result<Option<String>> {
    match file_state(path).ok_or_else(|| format!("{} cannot be read", path.display()))? {
        Some(s) if s.starts_with("file ") => {
            let to = apply::backup_path(run, key);
            let copy = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display())).and_then(|b| put(&to, &b, Some(path)));
            copy.map_err(|e| format!("not changed, because it could not be saved first: {e}"))?;
            Ok(Some(format!("file {run}")))
        }
        other => Ok(other),
    }
}

fn change_file(p: &Places, run: &str, key: &str, id: &str, on: bool) -> Result<()> {
    let own = p.own().join(id);
    let there = std::fs::symlink_metadata(&own).is_ok();
    let system = p.system.iter().map(|d| d.join("autostart").join(id)).find(|f| f.exists());
    let from = if there { own.clone() } else { system.clone().ok_or_else(|| format!("{id} is not there any more"))? };
    let body = with_hidden(&std::fs::read(&from).map_err(|e| format!("{}: {e}", from.display()))?, !on)?;
    // a file that only said "Hidden" would now hide the system's with nothing: it has to go
    let nothing = on && !keys(&String::from_utf8_lossy(&body)).contains_key("Exec");
    if nothing && system.is_none() {
        return Err(format!("{id} says nothing that could be started"));
    }
    let before = keep(run, key, &own)?;
    journal::add(&Entry::new(run, FILE, key, before))?;
    if nothing {
        return std::fs::remove_file(&own).map_err(|e| format!("{}: {e}", own.display()));
    }
    put(&own, &body, there.then_some(own.as_path()))
}

/// Make the links of a unit exactly these ("folder\ttarget" lines).
fn set_links(p: &Places, unit: &str, to: Option<&str>) -> Result<()> {
    let want: Vec<(&str, &str)> = to.unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).collect();
    if !plain(unit) || want.iter().any(|(d, _)| !plain(d) || !(d.ends_with(".wants") || d.ends_with(".requires"))) {
        return Err("bad journal entry".into());
    }
    for (d, target) in &want {
        let at = p.units().join(d).join(unit);
        if std::fs::read_link(&at).is_ok_and(|t| t == Path::new(target)) {
            continue;
        }
        let err = |e: std::io::Error| format!("{}: {e}", at.display());
        std::fs::create_dir_all(p.units().join(d)).map_err(err)?;
        std::os::unix::fs::symlink(target, &at).map_err(err)?;
    }
    for d in link_dirs(p).iter().filter(|d| !want.iter().any(|(w, _)| w == d)) {
        let at = p.units().join(d).join(unit);
        // (only links are ours: a file there is somebody's own doing)
        if std::fs::read_link(&at).is_ok() {
            std::fs::remove_file(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        }
    }
    // systemd reads its links again, as after `systemctl disable`; nothing starts or stops by that
    if p.root == Path::new("/") {
        let _ = crate::system::output("systemctl", &["--user", "daemon-reload"], 20);
    }
    Ok(())
}

fn change_links(p: &Places, run: &str, unit: &str, on: bool) -> Result<()> {
    let to = if on {
        let f = unit_file(p, unit).ok_or_else(|| format!("{unit} is not there any more"))?;
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        // (as this system will know it, not as the made-up one lies on this disk)
        let f = f.strip_prefix(&p.root).ok().filter(|_| p.root != Path::new("/") && !f.starts_with(&p.config)).map_or(f.clone(), |r| Path::new("/").join(r));
        let v: Vec<String> = wanted_by(&text).iter().map(|d| format!("{d}\t{}", f.display())).collect();
        if v.is_empty() {
            return Err(format!("{unit} does not say when it starts"));
        }
        Some(v.join("\n"))
    } else {
        None
    };
    journal::add(&Entry::new(run, UNIT, unit, links(p, unit)))?;
    set_links(p, unit, to.as_deref())
}

// --------------------------------------------------------------------------------- the history

/// How a journalled thing is now ([`journal::live`]).
pub fn live_state(kind: &str, key: &str) -> Option<Option<String>> {
    if kind == UNIT { Some(links(&Places::now(), key)) } else { file_state(&data::expand(key)) }
}

/// The state before `e`, in the form of [`live_state`].
pub fn before_state(e: &Entry) -> Option<Option<String>> {
    match e.before.as_deref().and_then(|b| b.strip_prefix("file ")) {
        Some(run) if e.kind == FILE => file_state(&apply::backup_path(run, &e.key)).filter(Option::is_some),
        _ => Some(e.before.clone()),
    }
}

/// Put back what was there before `e`.
pub fn undo(run: &str, e: &Entry) -> Result<()> {
    if e.kind == UNIT {
        return set_links(&Places::now(), &e.key, e.before.as_deref());
    }
    let path = data::expand(&e.key);
    // (what is there now is kept too, should somebody miss it)
    keep(&format!("before-undo-{run}-{}", apply::new_run_id()), &e.key, &path)?;
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    match e.before.as_deref().map(|b| b.split_once(' ').unwrap_or((b, ""))) {
        Some(("file", r)) => {
            let kept = apply::backup_path(r, &e.key);
            put(&path, &std::fs::read(&kept).map_err(|e| format!("{}: {e}", kept.display()))?, Some(&kept))
        }
        Some(("link", to)) => {
            let tmp = path.with_file_name(format!(".{}.andalus-{}", path.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
            std::os::unix::fs::symlink(to, &tmp).and_then(|()| std::fs::rename(&tmp, &path)).map_err(err)
        }
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(err(e)),
            _ => Ok(()),
        },
        _ => Err("bad journal entry".into()),
    }
}

/// The name a journal key stands for: "discord", "syncthing".
pub fn short_name(key: &str) -> &str {
    stem(base(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_one_line_changes() {
        let off = |s: &str| String::from_utf8(with_hidden(s.as_bytes(), true).unwrap()).unwrap();
        let on = |s: &str| String::from_utf8(with_hidden(s.as_bytes(), false).unwrap()).unwrap();
        assert_eq!(off("# mine\n[Desktop Entry]\nName=A\n\n[Desktop Action x]\nHidden=false\n"), "# mine\n[Desktop Entry]\nHidden=true\nName=A\n\n[Desktop Action x]\nHidden=false\n");
        assert_eq!(off("[Desktop Entry]\r\nName=A\r\nHidden = false\r\nExec=a"), "[Desktop Entry]\r\nName=A\r\nHidden=true\r\nExec=a");
        assert_eq!(off("[Desktop Entry]\r\nName=A"), "[Desktop Entry]\r\nHidden=true\r\nName=A");
        assert_eq!(off("[Desktop Entry]"), "[Desktop Entry]\nHidden=true\n");
        assert_eq!(off("[Desktop Entry]\nHidden=false"), "[Desktop Entry]\nHidden=true");
        assert_eq!(on("[Desktop Entry]\nHidden=true\nName=A\nHidden=true\n[x]\nHidden=true\n"), "[Desktop Entry]\nName=A\n[x]\nHidden=true\n");
        assert!(with_hidden(b"Name=A\n", true).is_err());
        // bytes that are no text stay what they are
        let odd = b"[Desktop Entry]\nName=\xff\xfe\nExec=a\n";
        let hidden = with_hidden(odd, true).unwrap();
        assert_eq!(with_hidden(&hidden, false).unwrap(), odd);
    }

    #[test]
    fn what_a_command_starts() {
        let c = |s: &str| command(s);
        assert_eq!(c("/usr/bin/discord --start-minimized"), (Some("/usr/bin/discord".into()), Some("discord".into())));
        assert_eq!(c("env LANG=C \"/opt/My App/run\" %U"), (Some("/opt/My App/run".into()), Some("run".into())));
        assert_eq!(c("/bin/sh -c \"sleep 3 && x --tray\""), (Some("/bin/sh".into()), None));
        assert_eq!(c("brave --app-id=abc"), (Some("brave".into()), None));
        assert_eq!(c(""), (None, None));
        assert_eq!(flatpak_id("/usr/bin/flatpak run --command=x com.discordapp.Discord -m").as_deref(), Some("com.discordapp.Discord"));
        assert_eq!(flatpak_id("discord run x"), None);
    }

    #[test]
    fn an_argument_goes_before_the_files() {
        for (exec, want) in [
            ("/usr/bin/steam %U", "/usr/bin/steam -silent %U"),
            ("Telegram -- %U", "Telegram -silent -- %U"),
            ("flatpak run --command=x a.b.C @@u %U @@", "flatpak run --command=x a.b.C -silent @@u %U @@"),
            ("\"/opt/My App/run\"", "\"/opt/My App/run\" -silent"),
            ("steam -silent %U", "steam -silent %U"),
        ] {
            assert_eq!(with_argument(exec, "-silent"), want);
        }
        let t = quietly(b"[Desktop Entry]\r\nName=\xff\r\nExec=a %U\r\n[Desktop Action x]\r\nExec=a b\r\n", "-q");
        assert_eq!(t, b"[Desktop Entry]\r\nName=\xff\r\nExec=a -q %U\r\n[Desktop Action x]\r\nExec=a b\r\n");
    }

    #[test]
    fn the_table_is_whole_and_holds_what_a_session_needs() {
        check_table().unwrap();
        let t = table().unwrap();
        let held = |id: &str, prog: Option<&str>| t.of(id, prog).and_then(|k| k.held);
        for id in ["org.kde.plasmashell", "polkit-kde-authentication-agent-1", "gnome-keyring-secrets", "pam_kwallet_init", "kaccess", "at-spi-dbus-bus", "org.fcitx.Fcitx5", "powerdevil", "xdg-user-dirs"] {
            assert_eq!(held(id, None), Some(Held::Desktop), "{id}");
        }
        for id in ["noctalia", "andalus-desktop", "andalus-desktop-refresh", "andalus-shortcuts"] {
            assert_eq!(held(id, None), Some(Held::Andalus), "{id}");
        }
        assert_eq!(held("kde-material-you-colors", None), Some(Held::Look));
        // by the program too: somebody's own file for the input method has any name
        assert_eq!(held("my keyboard", Some("fcitx5")), Some(Held::Desktop));
        for id in ["org.kde.kdeconnect.daemon", "steam", "discord", "arch-update-tray", "something else"] {
            assert_eq!(held(id, Some(id)), None, "{id}");
        }
    }

    /// `cargo test -p andalus-core --lib startup::tests::this_pc -- --ignored --nocapture`: only reads
    #[test]
    #[ignore]
    fn this_pc() {
        let t = std::time::Instant::now();
        for p in read(Lang::En).unwrap() {
            println!("{:5} {:?} {:38} {:30} {:?} {}{}{} | {}", p.on, p.kind, p.id, p.name, p.held, u8::from(p.waits), u8::from(p.gone), u8::from(p.inside), p.usage.map_or("-".into(), |u| format!("{} MB in {}{}", u.bytes >> 20, u.processes, if u.exact { "" } else { " (about)" })));
        }
        println!("{:?}, reopens {:?}", t.elapsed(), reopens());
    }
}
