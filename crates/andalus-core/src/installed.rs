//! The programs on this PC, as "On this PC" lists them: everything a person can open from the menu,
//! where it came from, how much room it takes, and whether it can be taken out here or why not.
//!
//! Only files are read (menu entries, pacman's own database and its log) and Flatpak is asked for
//! its list. Before something goes, [`question`] asks pacman what would go with it: nothing is ever
//! removed that the question did not name (the helper checks that again, [`RootOp::RemoveNamed`]).
//! No way here touches what a program kept in the home folder.
use crate::catalog::Catalog;
use crate::job::{self, RootOp};
use crate::l10n::Lang;
use crate::startup::{self, command, flatpak_id, keys, local, names_in, stem, truthy};
use crate::system::System;
use crate::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where things are.
#[derive(Debug, Clone)]
pub struct Places {
    /// the menus, and which desktop this is
    pub menu: startup::Places,
    pub root: PathBuf,
    /// the folder that own menu entries are in
    pub own: PathBuf,
    /// the programs that are asked
    pub pacman: PathBuf,
    pub flatpak: PathBuf,
}

impl Places {
    pub fn now() -> Places {
        let menu = startup::Places::now();
        Places { root: menu.root.clone(), own: menu.menus.first().cloned().unwrap_or_default(), menu, pacman: "pacman".into(), flatpak: "flatpak".into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum From {
    /// the distribution's own repositories
    Repo,
    Aur,
    Flathub,
    /// a page that opens like a program
    Web,
    Steam,
    /// a menu entry somebody wrote
    Hand,
}

/// The list it stands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    App,
    /// no window: it is used in a terminal, or works by itself
    Tool,
    /// belongs to the desktop
    Desktop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remove {
    /// the program's package, and those of its extras that need it (Thunar and its plugins)
    Packages(Vec<String>),
    Flatpak(String),
    /// a Flatpak of this account alone: goes without a password ([`remove_own_flatpak`])
    OwnFlatpak(String),
    /// Andalus's own entry for a web page, with the catalogue's id
    WebApp(String),
    /// only together with the sets that ask for it (CachyOS's gaming packages): the question names
    /// all that would go
    WithSet { packages: Vec<String>, sets: Vec<String> },
    No(Why),
}

/// Why it cannot be taken out here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// these packages need it
    Needed(Vec<String>),
    System,
    /// Steam does it; the number of the game
    Steam(String),
    /// Brave does it
    Brave,
    ByHand,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// the menu entry ("org.kde.gwenview.desktop"); for a tool without one its package
    pub id: String,
    pub name: String,
    /// what it is, in a sentence; empty when nobody says
    pub what: String,
    pub icon: Option<String>,
    pub from: From,
    pub group: Group,
    /// the package or the Flatpak it is in
    pub package: Option<String>,
    /// bytes; its own, without what it shares with others
    pub size: Option<u64>,
    /// when it came, in seconds since 1970. (pacman itself only knows the last update: this is
    /// from its log.)
    pub since: Option<i64>,
    pub remove: Remove,
    /// the other programs of the same package, which go with it
    pub with: Vec<String>,
    /// the catalogue's id
    pub catalog: Option<String>,
}

// -------------------------------------------------------------------------------------- pacman

#[derive(Debug, Default)]
struct Pacman {
    size: BTreeMap<String, u64>,
    /// menu entry (its file name) -> package
    owner: BTreeMap<String, String>,
    /// packages that bring next to nothing of their own: they only ask for others
    sets: BTreeSet<String>,
    since: BTreeMap<String, i64>,
}

const MENU: &str = "usr/share/applications/";

fn field<'a>(desc: &'a str, name: &str) -> Option<&'a str> {
    let mut l = desc.lines().skip_while(|l| *l != name).skip(1);
    l.next().filter(|v| !v.is_empty())
}

fn read_pacman(root: &Path) -> Pacman {
    let mut p = Pacman::default();
    for e in std::fs::read_dir(root.join("var/lib/pacman/local")).into_iter().flatten().flatten() {
        let Ok(desc) = std::fs::read_to_string(e.path().join("desc")) else { continue };
        let Some(name) = field(&desc, "%NAME%").map(str::to_string) else { continue };
        if let Some(s) = field(&desc, "%SIZE%").and_then(|s| s.parse().ok()) {
            p.size.insert(name.clone(), s);
        }
        let files = std::fs::read(e.path().join("files")).unwrap_or_default();
        let files = String::from_utf8_lossy(&files);
        let own = files.lines().filter(|l| l.starts_with("usr/") || l.starts_with("etc/") || l.starts_with("opt/")).filter(|l| !l.ends_with('/')).count();
        let asks = desc.lines().skip_while(|l| *l != "%DEPENDS%").skip(1).take_while(|l| !l.is_empty()).count();
        if own <= 1 && asks >= 3 {
            p.sets.insert(name.clone());
        }
        for f in files.lines().filter_map(|l| l.strip_prefix(MENU)).filter(|f| f.ends_with(".desktop")) {
            p.owner.insert(f.to_string(), name.clone());
        }
    }
    let log = std::fs::read(root.join("var/log/pacman.log")).unwrap_or_default();
    for l in String::from_utf8_lossy(&log).lines() {
        // (the last one counts: it may have gone and come back)
        if let Some((t, name)) = came(l) {
            p.since.insert(name.to_string(), t);
        }
    }
    p
}

/// `[2026-05-03T09:33:50+0300] [ALPM] installed foot (1.2-1)`
fn came(l: &str) -> Option<(i64, &str)> {
    let (t, rest) = l.strip_prefix('[')?.split_once("] [ALPM] installed ")?;
    Some((crate::times::iso(t)?, rest.split(' ').next()?))
}

// ------------------------------------------------------------------------------------- flatpak

/// "4.5\u{a0}MB" as Flatpak writes it (thousands, as GLib does).
fn bytes(t: &str) -> Option<u64> {
    let t = t.replace(['\u{a0}', '\u{202f}'], " ");
    let (n, unit) = t.trim().split_once(' ')?;
    let by = match unit.trim() {
        "byte" | "bytes" | "B" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        _ => return None,
    };
    n.replace(',', ".").parse::<f64>().ok().map(|n| (n * by) as u64)
}

struct Flat {
    size: Option<u64>,
    own: bool,
}

fn flatpaks(places: &Places) -> BTreeMap<String, Flat> {
    let prog = places.flatpak.to_string_lossy();
    let t = crate::system::output_c(&prog, &["list", "--app", "--columns=application,size,installation"], 15).unwrap_or_default();
    let mut out: BTreeMap<String, Flat> = BTreeMap::new();
    for l in t.lines() {
        let f: Vec<&str> = l.split('\t').map(str::trim).collect();
        let [id, size, place] = f[..] else { continue };
        let own = place == "user";
        // (one that is there twice counts as the PC's)
        if job::valid_flatpak(id) && !(own && out.contains_key(id)) {
            out.insert(id.into(), Flat { size: bytes(size), own });
        }
    }
    out
}

fn changed(p: &Path) -> Option<i64> {
    let t = std::fs::metadata(p).ok()?.modified().ok()?;
    t.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
}

// --------------------------------------------------------------------------------------- the list

/// The desktop's own entries that lie in the home folder (Andalus puts them there).
fn of_the_desktop(id: &str) -> bool {
    ["noctalia-", "andalus-"].iter().any(|p| id.starts_with(p)) && !id.starts_with(WEB)
}

const WEB: &str = "andalus-webapp-";

/// A package the desktop is made of, or that guards the PC.
fn desktop_package(p: &str) -> bool {
    job::protected(p) || p == "ufw" || ["plasma-", "noctalia", "andalus-", "kde-cli", "systemsettings"].iter().any(|x| p.starts_with(x))
}

/// All of them, by name. Some milliseconds, and Flatpak's own time: not for the window's thread.
pub fn list(places: &Places, sys: &System, cat: &Catalog, lang: Lang) -> Vec<Program> {
    let pac = read_pacman(&places.root);
    let flat = flatpaks(places);
    let mut seen = BTreeSet::new();
    let mut out: Vec<Program> = vec![];
    for dir in &places.menu.menus {
        for id in names_in(dir, ".desktop") {
            if !seen.insert(id.clone()) {
                continue;
            }
            let Some(mut k) = std::fs::read(dir.join(&id)).ok().map(|b| keys(&String::from_utf8_lossy(&b))) else { continue };
            let hidden = |k: &BTreeMap<String, String>| {
                truthy(k.get("NoDisplay"))
                    || truthy(k.get("Hidden"))
                    || k.get("OnlyShowIn").is_some_and(|l| !places.menu.is_desktop(l))
                    || k.get("NotShowIn").is_some_and(|l| places.menu.is_desktop(l))
            };
            // hidden by the person: it is not in the menu, but still on the PC
            let mut put_away = false;
            if hidden(&k) {
                let below = places.menu.menus.iter().filter(|d| *d != dir).find_map(|d| std::fs::read(d.join(&id)).ok());
                match below.map(|b| keys(&String::from_utf8_lossy(&b))) {
                    Some(b) if *dir == places.own && !hidden(&b) => (k, put_away) = (b, true),
                    _ => continue,
                }
            }
            if k.get("Type").is_some_and(|t| t != "Application") {
                continue;
            }
            let Some(p) = program(places, sys, cat, &pac, &flat, &id, &k, lang) else { continue };
            if put_away && matches!(p.remove, Remove::No(_)) {
                continue;
            }
            out.push(p);
        }
    }
    // chosen from the catalogue, and in no menu: fish, a set of icons, a service
    for a in &cat.apps {
        let Some(via @ ("repo" | "aur")) = crate::plan::installed_via(a, sys) else { continue };
        let real = a.packages.pacman.iter().chain(&a.packages.aur).chain(&a.packages.aur_fallback).find_map(|x| sys.satisfied_by(x).into_iter().next());
        let Some(real) = real.filter(|r| sys.packages.get(r).is_some_and(|p| p.explicit)) else { continue };
        if out.iter().any(|p| p.package.as_ref() == Some(&real) || p.catalog.as_ref() == Some(&a.id)) {
            continue;
        }
        let text = |f, en| crate::l10n::field(lang, "app", &a.id, f, en).to_string();
        out.push(Program {
            id: real.clone(),
            name: text("name", &a.name),
            what: text("description", &a.description),
            icon: Some(a.icon.clone()).filter(|i| !i.is_empty()),
            from: if via == "aur" { From::Aur } else { From::Repo },
            group: if desktop_package(&real) { Group::Desktop } else { Group::Tool },
            size: pac.size.get(&real).copied(),
            since: pac.since.get(&real).copied(),
            remove: package(sys, &pac, &real, Some(a)),
            with: vec![],
            catalog: Some(a.id.clone()),
            package: Some(real),
        });
    }
    let of: Vec<(Option<String>, String)> = out.iter().map(|p| (p.package.clone(), p.name.clone())).collect();
    for (i, p) in out.iter_mut().enumerate() {
        let mut with: Vec<String> = of.iter().enumerate().filter(|(n, (k, _))| *n != i && k.is_some() && *k == p.package).map(|(_, (_, n))| n.clone()).collect();
        with.sort();
        with.dedup();
        with.retain(|n| *n != p.name);
        p.with = with;
    }
    out.sort_by_cached_key(|p| (p.name.to_lowercase(), p.id.clone()));
    out
}

/// Can this package go? `pacman` has the last word ([`question`]). `app`: the catalogue's app whose
/// main package it is; its extras go with it when it could not go alone.
fn package(sys: &System, pac: &Pacman, name: &str, app: Option<&crate::catalog::App>) -> Remove {
    if desktop_package(name) {
        return Remove::No(Why::System);
    }
    let held = sys.held_back(&mut vec![name.to_string()]).pop();
    if let (Some((_, by)), Some(a)) = (&held, app) {
        let extras: Vec<&String> = a.packages.pacman.iter().chain(&a.packages.aur).filter(|p| *p != name && sys.packages.contains_key(*p)).collect();
        let mut all: Vec<String> = std::iter::once(name.to_string()).chain(extras.into_iter().cloned()).collect();
        // (only what holds it, not all the catalogue counts to it)
        all.retain(|p| p == name || by.contains(p));
        let whole = all.clone();
        if !all.iter().any(|p| desktop_package(p)) && sys.held_back(&mut all).is_empty() {
            return Remove::Packages(whole);
        }
    }
    // sets that ask for it, and sets that ask for those
    let mut sets: Vec<String> = vec![];
    let mut asks = held.as_ref().map(|(_, by)| by.clone()).unwrap_or_default();
    while !asks.is_empty() && asks.iter().all(|p| pac.sets.contains(p) && !desktop_package(p)) {
        sets.append(&mut asks);
        let mut all: Vec<String> = std::iter::once(name.to_string()).chain(sets.iter().cloned()).collect();
        let more = sys.held_back(&mut all);
        if more.is_empty() {
            sets.sort();
            return Remove::WithSet { packages: vec![name.to_string()], sets };
        }
        asks = more.into_iter().flat_map(|(_, by)| by).filter(|p| p != name && !sets.contains(p)).collect();
        asks.sort();
        asks.dedup();
    }
    match held {
        Some((_, by)) => Remove::No(if by.iter().any(|p| job::protected(p)) { Why::System } else { Why::Needed(by) }),
        None => Remove::Packages(vec![name.to_string()]),
    }
}

#[allow(clippy::too_many_arguments)]
fn program(places: &Places, sys: &System, cat: &Catalog, pac: &Pacman, flat: &BTreeMap<String, Flat>, id: &str, k: &BTreeMap<String, String>, lang: Lang) -> Option<Program> {
    let exec = k.get("Exec").map_or("", String::as_str);
    let mut p = Program {
        id: id.to_string(),
        name: local(k, "Name", lang)?,
        what: local(k, "Comment", lang).or_else(|| local(k, "GenericName", lang)).unwrap_or_default(),
        icon: k.get("Icon").filter(|i| !i.is_empty()).cloned(),
        from: From::Hand,
        group: if truthy(k.get("Terminal")) { Group::Tool } else { Group::App },
        package: None,
        size: None,
        since: None,
        remove: Remove::No(Why::ByHand),
        with: vec![],
        catalog: None,
    };
    let game = exec.split_once("steam://rungameid/").map(|(_, n)| n.chars().take_while(char::is_ascii_digit).collect::<String>());
    let flat_id = k.get("X-Flatpak").cloned().or_else(|| flatpak_id(exec)).filter(|f| flat.contains_key(f));
    if let Some(n) = game.filter(|n| !n.is_empty()) {
        (p.from, p.remove) = (From::Steam, Remove::No(Why::Steam(n)));
        p.since = changed(&places.own.join(id));
    } else if let Some(web) = id.strip_prefix(WEB) {
        let web = stem(web);
        (p.from, p.remove) = (From::Web, Remove::WebApp(web.into()));
        p.catalog = cat.app(web).map(|a| a.id.clone());
        p.since = changed(&places.own.join(id));
    } else if let Some(f) = flat_id {
        let x = &flat[&f];
        p.from = From::Flathub;
        p.size = x.size;
        // the folder of the app is made once; updates go into folders below it
        let at = if x.own { places.own.parent().map(|s| s.join("flatpak")) } else { Some(places.root.join("var/lib/flatpak")) };
        p.since = at.and_then(|d| changed(&d.join("app").join(&f)));
        p.remove = if x.own { Remove::OwnFlatpak(f.clone()) } else { Remove::Flatpak(f.clone()) };
        p.catalog = cat.apps.iter().find(|a| a.packages.flatpak == f).map(|a| a.id.clone());
        p.package = Some(f);
    } else if let Some(name) = pac.owner.get(id).filter(|n| sys.packages.contains_key(*n)) {
        p.from = if sys.repo_of.contains_key(name) { From::Repo } else { From::Aur };
        p.size = pac.size.get(name).copied();
        p.since = pac.since.get(name).copied();
        let has = |l: &[String], first: bool| l.iter().take(if first { 1 } else { usize::MAX }).any(|x| x == name);
        let by = |first: bool| cat.apps.iter().find(|a| has(&a.packages.pacman, first) || has(&a.packages.aur, first) || has(&a.packages.aur_fallback, first));
        p.remove = package(sys, pac, name, by(true));
        p.catalog = by(true).or_else(|| by(false)).map(|a| a.id.clone());
        if desktop_package(name) || p.remove == Remove::No(Why::System) || matches!(&p.remove, Remove::No(Why::Needed(by)) if by.iter().all(|b| desktop_package(b))) {
            p.group = Group::Desktop;
        }
        p.package = Some(name.clone());
    } else if of_the_desktop(id) {
        (p.group, p.remove) = (Group::Desktop, Remove::No(Why::System));
    } else if ["--app=", "--app-id="].iter().any(|x| exec.contains(x)) {
        (p.from, p.remove) = (From::Web, Remove::No(if id.starts_with("brave-") { Why::Brave } else { Why::ByHand }));
        p.since = changed(&places.own.join(id));
    } else {
        let prog = command(exec).0?;
        // an entry whose program is not here any more opens nothing
        if !places.menu.has(&prog) {
            return None;
        }
        p.since = changed(&places.own.join(id));
        p.catalog = cat.apps.iter().find(|a| a.own.is_some() && a.desktop.trim_end_matches(".desktop") == id.trim_end_matches(".desktop")).map(|a| a.id.clone());
    }
    Some(p)
}

// ----------------------------------------------------------------------------------- taking it out

/// What a question about removing names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub packages: Vec<String>,
    /// packages that nothing else needs, which go with them
    pub along: Vec<String>,
    /// bytes
    pub frees: u64,
}

/// What a set is called: the catalogue's name for it or for one of its family
/// ("cachyos-gaming-applications" asks for "cachyos-gaming-meta"), else the package's.
pub fn set_name(cat: &Catalog, set: &str, lang: Lang) -> String {
    let family = |p: &str| p.rsplit_once('-').map(|x| x.0.to_string());
    let by = |fits: &dyn Fn(&str) -> bool| cat.apps.iter().find(|a| a.packages.pacman.iter().chain(&a.packages.aur).any(|p| fits(p)));
    let of = by(&|p| p == set).or_else(|| by(&|p| p.ends_with("-meta") && family(p) == family(set)));
    of.map_or_else(|| set.to_string(), |a| crate::l10n::field(lang, "app", &a.id, "name", &a.name).to_string())
}

impl Question {
    /// The programs a person knows by name that would go too, of [`list`]; without `asked`, the one
    /// the question is about.
    pub fn programs(&self, list: &[Program], asked: &str) -> Vec<String> {
        let goes = |p: &Program| p.package.as_ref().is_some_and(|k| self.packages.contains(k) || self.along.contains(k));
        let mut v: Vec<String> = list.iter().filter(|p| p.id != asked && p.from != From::Flathub && p.group == Group::App && goes(p)).map(|p| p.name.clone()).collect();
        v.dedup();
        v
    }

    /// What the helper is told: exactly what the question named.
    pub fn op(&self) -> RootOp {
        RootOp::RemoveNamed { packages: self.packages.clone(), along: self.along.clone() }
    }
}

/// Ask pacman what removing these would take. It only tells: nothing is changed, no password.
pub fn question(places: &Places, packages: &[String]) -> Result<Question> {
    if packages.is_empty() || !packages.iter().all(|p| job::valid_package(p)) {
        return Err("not a package".into());
    }
    let mut c = Command::new(&places.pacman);
    c.args(["-Rs", "--print", "--print-format", "%n", "--"]).args(packages).env("LC_ALL", "C").env("LANG", "C").env_remove("LANGUAGE");
    let o = c.stdin(Stdio::null()).output().map_err(|e| format!("pacman: {e}"))?;
    let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let why = format!("{err}\n{out}");
    let all = job::removal_ok(if o.status.success() { Ok(&out) } else { Err(&why) }, None, None)?;
    let size = read_pacman(&places.root).size;
    Ok(Question {
        packages: packages.to_vec(),
        frees: all.iter().filter_map(|p| size.get(p)).sum(),
        along: all.into_iter().filter(|p| !packages.contains(p)).collect(),
    })
}

/// Take out a Flatpak that only this account has. What it kept in `~/.var/app` stays.
pub fn remove_own_flatpak(places: &Places, id: &str) -> Result<()> {
    if !job::valid_flatpak(id) {
        return Err(format!("not a Flatpak: {id:?}"));
    }
    let o = Command::new(&places.flatpak).args(["uninstall", "--user", "-y", "--noninteractive", "--app", id]).stdin(Stdio::null()).output().map_err(|e| format!("flatpak: {e}"))?;
    if o.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&o.stderr).trim().to_string();
    Err(if why.is_empty() { format!("flatpak: {}", o.status) } else { why })
}

/// Take out a web page that Andalus set up as a program: its launcher, and its start with the PC when
/// that starts the same page. Nothing of the browser's profile: whoever sets it up again is still
/// signed in. (There is no icon to take: the launcher only names one of the icon theme.) Undone like
/// any run.
pub fn remove_webapp(run: &str, id: &str) -> Result<()> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
        return Err(format!("refusing web app id {id:?}"));
    }
    let file = format!("{WEB}{id}.desktop");
    let menu = crate::data::home().join(".local/share/applications").join(&file);
    let read = |p: &Path| std::fs::symlink_metadata(p).ok().filter(|m| m.is_file()).and_then(|_| std::fs::read(p).ok()).map(|b| keys(&String::from_utf8_lossy(&b)));
    let k = read(&menu).ok_or_else(|| format!("{} is not there", menu.display()))?;
    let url = k.get("Exec").and_then(|e| e.strip_prefix("brave --app=https://")).filter(|u| !u.contains(' '));
    let Some(url) = url.filter(|u| k.get("Comment").is_some_and(|c| *c == format!("Web app (https://{u})"))) else {
        return Err(format!("{} was not written by Andalus, or was changed since: it stays", menu.display()));
    };
    let start = startup::Places::now().config.join("autostart").join(&file);
    let mut gone = vec![];
    if read(&start).is_some_and(|k| k.get("Exec").is_some_and(|e| e.split(' ').any(|w| w.strip_prefix("--app=https://") == Some(url)))) {
        gone.push(start);
    }
    gone.push(menu);
    for p in &gone {
        crate::apply::remove_user_file(run, p)?;
    }
    crate::journal::note_written(run, &crate::journal::touched());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use crate::system::LocalPkg;
    use std::os::unix::fs::PermissionsExt;

    /// A made-up PC, with stand-ins for pacman and Flatpak.
    struct Pc {
        d: Scratch,
        places: Places,
        sys: System,
    }

    impl Pc {
        fn new(tag: &str) -> Pc {
            let d = Scratch::new(tag);
            let own = d.join("home/.local/share/applications");
            let menus = vec![own.clone(), d.join("home/.local/share/flatpak/exports/share/applications"), d.join("usr/share/applications"), d.join("var/lib/flatpak/exports/share/applications")];
            let menu = startup::Places { config: d.join("home/.config"), system: vec![], menus, vendor: vec![], desktops: vec!["KDE".into()], root: d.to_path_buf() };
            let places = Places { menu, root: d.to_path_buf(), own, pacman: d.join("pacman"), flatpak: d.join("flatpak") };
            let repo_of = ["viewer", "office", "shell", "plasma-desktop", "codec", "editor", "starship"].iter().map(|p| (p.to_string(), "extra".to_string())).collect();
            let sys = System { repo_of, ..Default::default() };
            Pc { d, places, sys }
        }
        fn file(&self, p: &str, t: &str) {
            let p = self.d.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        fn script(&self, p: &str, t: &str) {
            self.file(p, &format!("#!/bin/sh\nD='{}'\n{t}", self.d.display()));
            std::fs::set_permissions(self.d.join(p), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        fn entry(&self, dir: &str, id: &str, name: &str, exec: &str, more: &str) {
            self.file(&format!("{dir}/{id}.desktop"), &format!("[Desktop Entry]\nType=Application\nName={name}\nName[ar]=ع {name}\nExec={exec}\n{more}"));
        }
        fn package(&mut self, name: &str, size: u64, deps: &[&str], entries: &[&str]) {
            let files: String = entries.iter().map(|e| format!("usr/share/applications/{e}.desktop\n")).collect();
            self.file(&format!("var/lib/pacman/local/{name}-1-1/desc"), &format!("%NAME%\n{name}\n\n%INSTALLDATE%\n1790000000\n\n%SIZE%\n{size}\n\n"));
            self.file(&format!("var/lib/pacman/local/{name}-1-1/files"), &format!("%FILES%\nusr/\nusr/bin/{name}\n{files}\n"));
            self.sys.packages.insert(name.into(), LocalPkg { version: "1-1".into(), explicit: true, depends: deps.iter().map(|d| d.to_string()).collect(), provides: vec![] });
        }
        fn list(&self, lang: Lang) -> Vec<Program> {
            list(&self.places, &self.sys, &Catalog::load().unwrap(), lang)
        }
    }

    const SYS: &str = "usr/share/applications";
    const OWN: &str = "home/.local/share/applications";

    fn full(tag: &str) -> Pc {
        let mut pc = Pc::new(tag);
        pc.package("viewer", 5_000_000, &["codec"], &["viewer"]);
        pc.entry(SYS, "viewer", "Viewer", "viewer %U", "Comment=Look at pictures\nIcon=viewer\n");
        pc.package("codec", 300, &[], &["codec-tool"]);
        pc.entry(SYS, "codec-tool", "Codec Tool", "codec", "");
        pc.package("office", 9, &[], &["writer", "calc"]);
        pc.entry(SYS, "writer", "Writer", "office --writer", "");
        pc.entry(SYS, "calc", "Calc", "office --calc", "");
        pc.package("plasma-desktop", 9, &["shell"], &["panel"]);
        pc.entry(SYS, "panel", "Panel", "plasmashell", "");
        pc.package("shell", 9, &[], &["shell"]);
        pc.entry(SYS, "shell", "Shell", "shell", "Terminal=true\n");
        pc.package("from-aur", 9, &[], &["from-aur"]);
        pc.entry(SYS, "from-aur", "Aurora", "from-aur", "Terminal=true\n");
        pc.package("starship", 9, &[], &[]);
        // an extra of its own holds it, and may go with it
        pc.package("thunar", 9, &[], &["thunar"]);
        pc.entry(SYS, "thunar", "Files", "thunar", "");
        pc.package("thunar-volman", 9, &["thunar"], &[]);
        pc.package("shooter", 9, &[], &["shooter"]);
        pc.entry(SYS, "shooter", "Shooter", "shooter", "");
        pc.package("racer", 9, &[], &["racer"]);
        pc.entry(SYS, "racer", "Racer", "racer", "");
        pc.package("mod-tool", 9, &["racer"], &[]);
        pc.package("games-meta", 0, &["shooter", "x1", "x2"], &[]);
        pc.package("games-more", 0, &["games-meta", "racer", "x3"], &[]);
        for (p, deps) in [("games-meta", "shooter\nx1\nx2"), ("games-more", "games-meta\nracer\nx3")] {
            pc.file(&format!("var/lib/pacman/local/{p}-1-1/desc"), &format!("%NAME%\n{p}\n\n%DEPENDS%\n{deps}\n\n"));
            pc.file(&format!("var/lib/pacman/local/{p}-1-1/files"), "%FILES%\nusr/\n");
        }
        // in no menu
        pc.entry(SYS, "part", "Part", "viewer", "NoDisplay=true\n");
        pc.entry(SYS, "gnome-only", "Gnome only", "viewer", "OnlyShowIn=GNOME;\n");
        // put away by the person: one can go, the other cannot
        pc.entry(OWN, "calc", "Calc", "office --calc", "NoDisplay=true\n");
        pc.entry(OWN, "codec-tool", "Codec Tool", "codec", "NoDisplay=true\n");
        pc.entry(OWN, "A Game", "A Game", "steam steam://rungameid/4242", "");
        pc.entry(OWN, "andalus-webapp-photopea", "Photopea", "brave --app=https://www.photopea.com", "");
        pc.entry(OWN, "brave-abc-Default", "WhatsApp", "brave --profile-directory=Default --app-id=abc", "");
        pc.entry(OWN, "noctalia-search", "Search", "noctalia msg x", "");
        pc.entry(OWN, "mine", "Mine", "/usr/bin/mine", "");
        pc.entry(OWN, "gone", "Gone", "/opt/gone/run", "");
        pc.file("usr/bin/mine", "");
        pc.entry("var/lib/flatpak/exports/share/applications", "org.a.App", "Flat", "/usr/bin/flatpak run --branch=stable org.a.App", "X-Flatpak=org.a.App\n");
        pc.entry("home/.local/share/flatpak/exports/share/applications", "org.b.App", "Own flat", "/usr/bin/flatpak run org.b.App", "X-Flatpak=org.b.App\n");
        pc.file("var/lib/flatpak/app/org.a.App/x", "");
        pc.script("flatpak", "case \"$1\" in\nlist) printf 'org.a.App\\t4.5\\302\\240MB\\tsystem\\norg.b.App\\t1.2\\302\\240GB\\tuser\\n' ;;\nuninstall) echo \"$*\" >> \"$D/did\" ;;\nesac\n");
        pc.script("pacman", "echo \"$*\" >> \"$D/did\"\ncase \"$*\" in\n*codec) echo ':: removing codec breaks dependency '\"'codec'\"' required by viewer' >&2; exit 1 ;;\n*) echo viewer; echo codec ;;\nesac\n");
        pc.file("var/log/pacman.log", "[1999-01-01 10:00] installed old (1)\n[2026-05-01T00:00:00+0000] [ALPM] installed viewer (0.9-1)\n[2026-05-03T03:00:10+0300] [ALPM] installed viewer (1-1)\n[2026-06-01T00:00:00+0000] [ALPM] upgraded viewer (1-1 -> 1-2)\n");
        pc
    }

    #[test]
    fn everything_a_person_can_open_is_listed_once() {
        let pc = full("installed");
        let l = pc.list(Lang::En);
        let names: Vec<&str> = l.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["A Game", "Aurora", "Calc", "Files", "Flat", "Mine", "Own flat", "Panel", "Photopea", "Racer", "Search", "Shell", "Shooter", "Starship Prompt", "Viewer", "WhatsApp", "Writer"]);
        let get = |n: &str| l.iter().find(|p| p.name == n || p.id == n).unwrap();
        let v = get("Viewer");
        assert_eq!((v.from, v.group, v.size, v.what.as_str()), (From::Repo, Group::App, Some(5_000_000), "Look at pictures"));
        assert_eq!(v.remove, Remove::Packages(vec!["viewer".into()]));
        assert_eq!(v.since, (crate::times::iso("2026-05-03T00:00:10Z")), "when it came, not its last update");
        assert_eq!(get("Writer").with, ["Calc"], "they go together");
        assert_eq!(get("Panel").remove, Remove::No(Why::System));
        assert_eq!((get("Shell").group, &get("Shell").remove), (Group::Desktop, &Remove::No(Why::System)));
        assert_eq!((get("Aurora").from, get("Aurora").group), (From::Aur, Group::Tool));
        assert_eq!((get("starship").group, get("starship").catalog.as_deref()), (Group::Tool, Some("starship")));
        assert_eq!(get("Files").remove, Remove::Packages(vec!["thunar".into(), "thunar-volman".into()]));
        let f = get("Flat");
        assert_eq!((f.from, f.size, &f.remove), (From::Flathub, Some(4_500_000), &Remove::Flatpak("org.a.App".into())));
        assert!(f.since.is_some());
        assert_eq!((get("Own flat").size, &get("Own flat").remove), (Some(1_200_000_000), &Remove::OwnFlatpak("org.b.App".into())));
        assert_eq!(get("A Game").remove, Remove::No(Why::Steam("4242".into())));
        assert_eq!((get("Photopea").from, &get("Photopea").remove, get("Photopea").catalog.as_deref()), (From::Web, &Remove::WebApp("photopea".into()), Some("photopea")));
        assert_eq!(get("WhatsApp").remove, Remove::No(Why::Brave));
        assert_eq!((get("Search").group, &get("Search").remove), (Group::Desktop, &Remove::No(Why::System)));
        assert_eq!((get("Mine").from, &get("Mine").remove), (From::Hand, &Remove::No(Why::ByHand)));
        // a set asks for it, and another set for that one: all or nothing
        let set = Remove::WithSet { packages: vec!["shooter".into()], sets: vec!["games-meta".into(), "games-more".into()] };
        assert_eq!(get("Shooter").remove, set);
        assert_eq!(get("Racer").remove, Remove::No(Why::Needed(vec!["games-more".into(), "mod-tool".into()])), "a real program needs it, too");
        assert!(pc.list(Lang::Ar).iter().any(|p| p.name == "ع Viewer"));
        // all of this only looked
        assert!(!pc.d.join("did").exists());
    }

    #[test]
    fn a_question_names_what_goes_along() {
        let pc = full("question");
        let q = question(&pc.places, &["viewer".into()]).unwrap();
        assert_eq!(q, Question { packages: vec!["viewer".into()], along: vec!["codec".into()], frees: 5_000_300 });
        assert_eq!(q.op(), RootOp::RemoveNamed { packages: vec!["viewer".into()], along: vec!["codec".into()] });
        let l = pc.list(Lang::En);
        let all = Question { packages: vec!["shooter".into(), "games-meta".into()], along: vec!["office".into(), "starship".into()], frees: 0 };
        assert_eq!(all.programs(&l, "shooter.desktop"), ["Calc", "Writer"], "programs by the names in the menu");
        assert_eq!(set_name(&Catalog::load().unwrap(), "no-such-set", Lang::En), "no-such-set");
        for s in ["cachyos-gaming-meta", "cachyos-gaming-applications"] {
            assert_eq!(set_name(&Catalog::load().unwrap(), s, Lang::En), "CachyOS gaming set");
        }
        assert_eq!(question(&pc.places, &["codec".into()]).unwrap_err(), "still needed by viewer: refused");
        for bad in ["--cascade", "-c", "A", ""] {
            assert!(question(&pc.places, &[bad.into()]).is_err(), "{bad:?}");
        }
        assert!(question(&pc.places, &[]).is_err());
        let did = std::fs::read_to_string(pc.d.join("did")).unwrap();
        assert!(did.lines().count() == 2 && did.lines().all(|l| l.starts_with("-Rs --print --print-format %n -- ")), "it only asks: {did}");
    }

    #[test]
    fn an_own_flatpak_goes_and_its_data_stays() {
        let pc = full("ownflat");
        assert!(remove_own_flatpak(&pc.places, "--all").is_err());
        remove_own_flatpak(&pc.places, "org.b.App").unwrap();
        assert_eq!(std::fs::read_to_string(pc.d.join("did")).unwrap(), "uninstall --user -y --noninteractive --app org.b.App\n");
    }

    #[test]
    fn sizes_as_flatpak_writes_them() {
        for (t, n) in [("4.5\u{a0}MB", Some(4_500_000)), ("1,2 GB", Some(1_200_000_000)), ("812 bytes", Some(812)), ("35.0\u{202f}kB", Some(35_000)), ("", None), ("?", None)] {
            assert_eq!(bytes(t), n, "{t:?}");
        }
    }

    /// The list of the PC this runs on, to look at: `--ignored --nocapture`.
    #[test]
    #[ignore = "reads this PC"]
    fn show() {
        let t = std::time::Instant::now();
        let sys = System::probe();
        println!("system {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let l = list(&Places::now(), &sys, &Catalog::load().unwrap(), Lang::En);
        println!("list {:?}", t.elapsed());
        for p in l {
            println!("{:?} {} | {:?} {:?} {:?} | {:?} | {:?} {:?}", p.group, p.name, p.from, p.size, p.since, p.remove, p.catalog, p.with);
        }
    }
}
