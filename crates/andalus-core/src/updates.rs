//! What is new for this PC, what an update will change, and what is left to do after one.
//!
//! **Asking** ([`check`]) is the only part that uses the network, and it runs only when the person
//! presses the button for it. It works as `checkupdates` does: pacman refreshes a copy of the
//! package lists in Andalus' own cache folder, beside a link to the list of what is installed. The
//! system's own lists are never refreshed (`-Sy` alone leads to a partial update), nothing needs
//! root, nothing is downloaded but lists. Flatpak and the AUR are asked with their own programs, the
//! news ([`crate::news`]) with curl. Every one of them has a deadline and can be stopped.
//!
//! **Reading** ([`pending`], [`after`]) uses no network: what is waiting is worked out again each
//! time from the copy and from what is installed now, so it is right again after an update.
//!
//! Andalus installs nothing here: updating is pacman's work, in the person's terminal.
//!
//! `ANDALUS_UPDATES_ROOT=<folder>` stands in a made-up PC (tests, pictures): the same tree as the
//! real one (`etc/pacman.conf`, `var/lib/pacman/local`, `proc`, `usr/lib/modules` …), its home in
//! `home`, the feeds as `arch.rss` and `cachy.rss`, `bin/paru` and `bin/flatpak` if it is to have
//! them; the real one is not read then, and nothing is asked of the network.
use crate::news::{self, From, Item};
use crate::{paclog, times};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Where things are: this PC, or a made-up one.
#[derive(Debug, Clone)]
pub struct Env {
    pub root: PathBuf,
    pub home: PathBuf,
    pub cache: PathBuf,
    /// a made-up PC: its own pacman.conf, and files instead of the feeds
    pub fake: bool,
    /// so long a single question may take
    pub limit: Duration,
}

impl Env {
    pub fn here() -> Env {
        if let Some(r) = std::env::var_os("ANDALUS_UPDATES_ROOT").filter(|v| !v.is_empty()) {
            return Env::at(Path::new(&r));
        }
        let home = crate::data::home();
        let cache = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()).map_or_else(|| home.join(".cache"), PathBuf::from);
        Env { root: "/".into(), cache: cache.join("andalus/updates"), home, fake: false, limit: Duration::from_secs(90) }
    }

    pub fn at(root: &Path) -> Env {
        Env { root: root.into(), home: root.join("home"), cache: root.join("cache"), fake: true, limit: Duration::from_secs(20) }
    }

    fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn feed(&self, f: From) -> String {
        match (self.fake, f) {
            (false, f) => f.feed().into(),
            // (a test may name an address of its own in the file "feeds")
            (true, f) => std::fs::read_to_string(self.p("feeds")).map(|t| t.trim().to_string()).unwrap_or_else(|_| format!("file://{}/{}", self.root.display(), if f == From::Arch { "arch.rss" } else { "cachy.rss" })),
        }
    }

    /// The AUR helper or Flatpak, when it is here (a made-up PC has its own).
    fn tool(&self, name: &str) -> Option<String> {
        if self.fake {
            return Some(self.p("bin").join(name)).filter(|p| p.is_file()).map(|p| p.display().to_string());
        }
        crate::system::have(name).then(|| name.to_string())
    }

    /// pacman with our copy of the lists; never the system's.
    fn pacman(&self, before: &[&str], args: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = before.iter().map(|s| s.to_string()).collect();
        v.push("pacman".into());
        v.extend(args.iter().map(|s| s.to_string()));
        v.extend(["--dbpath".into(), self.lists().display().to_string(), "--logfile".into(), "/dev/null".into(), "--color".into(), "never".into(), "--noconfirm".into()]);
        if self.fake {
            v.extend(["--config".into(), self.p("etc/pacman.conf").display().to_string()]);
        }
        v
    }

    /// our copy of the package lists
    pub fn lists(&self) -> PathBuf {
        self.cache.join("db")
    }

    fn installed_db(&self) -> PathBuf {
        if !self.fake {
            // (somebody's own DBPath)
            if let Some(p) = crate::system::output_c("pacman-conf", &["DBPath"], 5).map(|s| PathBuf::from(s.trim())).filter(|p| p.join("local").is_dir()) {
                return p.join("local");
            }
        }
        self.p("var/lib/pacman/local")
    }
}

// ------------------------------------------------------------------------------------- running

/// How a program ended.
#[derive(Debug, Clone, PartialEq)]
enum Ran {
    Done { code: i32, out: String, err: String },
    /// it did not answer in time and was ended
    Slow,
    Stopped,
    Missing,
}

/// More of a program's answer than this is not kept.
const KEEP: usize = 6 << 20;

fn gather(mut from: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut all, mut buf) = (vec![], [0u8; 16 << 10]);
        while let Ok(n @ 1..) = from.read(&mut buf) {
            if all.len() < KEEP {
                all.extend_from_slice(&buf[..n]);
            }
        }
        let _ = tx.send(all);
    });
    rx
}

/// Run a program with a deadline, in a group of its own: with it go the programs it started (a
/// fakeroot's pacman). Nothing is asked of the person: there is no input.
fn run(args: &[String], limit: Duration, stop: &AtomicBool) -> Ran {
    let Some((prog, rest)) = args.split_first() else { return Ran::Missing };
    let mut c = Command::new(prog);
    c.args(rest).env("LC_ALL", "C").env("LANG", "C").env_remove("LANGUAGE").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
    let Ok(mut child) = c.spawn() else { return Ran::Missing };
    let (Some(o), Some(e)) = (child.stdout.take(), child.stderr.take()) else { return Ran::Missing };
    let (o, e) = (gather(o), gather(e));
    let start = Instant::now();
    loop {
        let stopped = stop.load(Ordering::Relaxed);
        match child.try_wait() {
            Ok(Some(st)) => {
                let text = |r: std::sync::mpsc::Receiver<Vec<u8>>| String::from_utf8_lossy(&r.recv_timeout(Duration::from_secs(2)).unwrap_or_default()).into_owned();
                return Ran::Done { code: st.code().unwrap_or(-1), out: text(o), err: text(e) };
            }
            Ok(None) if !stopped && start.elapsed() < limit => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                // (our own child's group, made above; it is not waited for yet, so its number is
                // still its own)
                let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", child.id())]).stdin(Stdio::null()).stderr(Stdio::null()).status();
                let _ = child.kill();
                let _ = child.wait();
                return if stopped { Ran::Stopped } else { Ran::Slow };
            }
        }
    }
}

// -------------------------------------------------------------------------------------- asking

/// How asking one place went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Said {
    /// never asked
    #[default]
    Never,
    Ok,
    /// nothing to ask here (no Flatpak, no AUR helper)
    NotHere,
    /// no answer: no connection, or the server refused
    Failed,
    /// no answer in time
    Slow,
    Stopped,
    /// the program for it is missing
    Tool,
}

impl Said {
    pub fn bad(self) -> bool {
        matches!(self, Said::Failed | Said::Slow | Said::Stopped | Said::Tool)
    }
}

/// One package or Flatpak with a newer version.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Update {
    pub name: String,
    pub old: String,
    pub new: String,
    /// bytes to download, when known
    #[serde(default)]
    pub size: Option<u64>,
}

/// A Flatpak: "org.gnome.Loupe/x86_64/stable", of the whole PC or of the person alone.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Flat {
    pub id: String,
    pub name: String,
    pub user: bool,
    /// the newer one's number (its beginning)
    pub commit: String,
    #[serde(default)]
    pub size: Option<u64>,
}

/// What was answered, kept until the next time (`state.json` in the cache folder).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub schema: u32,
    /// when the person last asked
    pub asked: i64,
    /// when the repositories last answered: what the lists are from
    pub lists_at: i64,
    pub repo: Said,
    pub aur: Said,
    pub flatpak: Said,
    pub news: BTreeMap<String, Said>,
    pub aur_list: Vec<Update>,
    pub flat_list: Vec<Flat>,
    pub items: Vec<Item>,
}

const SCHEMA: u32 = 1;

impl Saved {
    fn file(env: &Env) -> PathBuf {
        env.cache.join("state.json")
    }

    /// (what cannot be read is as if nothing had been asked yet)
    pub fn load(env: &Env) -> Saved {
        std::fs::read_to_string(Saved::file(env)).ok().and_then(|t| serde_json::from_str::<Saved>(&t).ok()).filter(|s| s.schema == SCHEMA).unwrap_or_default()
    }

    fn save(&self, env: &Env) {
        let f = Saved::file(env);
        let new = f.with_extension("new");
        if serde_json::to_vec(self).is_ok_and(|b| std::fs::write(&new, b).is_ok()) {
            let _ = std::fs::rename(&new, &f);
        }
    }
}

/// How long a question for the news may take.
const NEWS: Duration = Duration::from_secs(25);

/// Ask the repositories, the AUR, Flatpak and the news, side by side. What does not answer keeps
/// what it said the time before. `stop` ends it early. Only for a press of the button.
pub fn check(env: &Env, stop: &AtomicBool) -> Saved {
    let before = Saved::load(env);
    if std::fs::create_dir_all(env.lists()).is_err() {
        return Saved { schema: SCHEMA, asked: times::now(), repo: Said::Failed, ..before };
    }
    // one at a time (two windows): the other's answer is ours too
    let lock = std::fs::File::create(env.cache.join("lock"));
    if let Ok(l) = &lock {
        while matches!(l.try_lock(), Err(std::fs::TryLockError::WouldBlock)) {
            if stop.load(Ordering::Relaxed) {
                return before;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let now = Saved::load(env);
        if now.asked > before.asked {
            return now;
        }
    }
    let (repo, aur, flat, news) = std::thread::scope(|s| {
        let a = s.spawn(|| ask_repositories(env, stop));
        let b = s.spawn(|| ask_aur(env, stop));
        let c = s.spawn(|| ask_flatpak(env, stop));
        let d: Vec<_> = From::ALL.into_iter().map(|f| (f, s.spawn(move || ask_news(env, f, stop)))).collect();
        let d: Vec<_> = d.into_iter().map(|(f, t)| (f, t.join().unwrap_or((Said::Failed, vec![])))).collect();
        (a.join().unwrap_or(Said::Failed), b.join().unwrap_or((Said::Failed, vec![])), c.join().unwrap_or((Said::Failed, vec![])), d)
    });
    let now = times::now();
    let mut new = Saved { schema: SCHEMA, asked: now, repo, aur: aur.0, flatpak: flat.0, ..before };
    if repo == Said::Ok {
        new.lists_at = now;
    }
    if !aur.0.bad() {
        new.aur_list = aur.1;
    }
    if !flat.0.bad() {
        new.flat_list = flat.1;
    }
    for (f, (said, items)) in news {
        new.news.insert(f.name().into(), said);
        if said == Said::Ok {
            new.items.retain(|i| i.from != f);
            new.items.extend(items);
        }
    }
    new.items.sort_by_key(|i| std::cmp::Reverse(i.at));
    new.save(env);
    new
}

/// Refresh our copy of the package lists. pacman refuses to refresh any list unless it is root;
/// `fakeroot` tells it so, as in checkupdates, and changes nothing about what it may do.
fn ask_repositories(env: &Env, stop: &AtomicBool) -> Said {
    if !crate::system::have("pacman") || !crate::system::have("fakeroot") {
        return Said::Tool;
    }
    let (link, installed) = (env.lists().join("local"), env.installed_db());
    if std::fs::read_link(&link).ok().as_deref() != Some(&installed) {
        // (only ever a link that was made here)
        if link.is_symlink() {
            let _ = std::fs::remove_file(&link);
        }
        if std::os::unix::fs::symlink(&installed, &link).is_err() {
            return Said::Failed;
        }
    }
    // left by a check that was cut off; ours, and nobody else works here (see `lock` above)
    let _ = std::fs::remove_file(env.lists().join("db.lck"));
    // (pacman's own guard needs a real root; the older name for pacman 7.0)
    for guard in ["--disable-sandbox-filesystem", "--disable-sandbox"] {
        return match run(&env.pacman(&["fakeroot", "--"], &["-Sy", "--noprogressbar", guard]), env.limit, stop) {
            Ran::Done { code: 0, .. } => Said::Ok,
            Ran::Done { err, .. } if err.contains("unrecognized option") => continue,
            Ran::Done { .. } => Said::Failed,
            Ran::Slow => Said::Slow,
            Ran::Stopped => Said::Stopped,
            Ran::Missing => Said::Tool,
        };
    }
    Said::Tool
}

/// `name old -> new` lines (pacman -Qu, paru -Qua): with whether the person holds it back.
fn arrows(text: &str) -> Vec<(Update, bool)> {
    text.lines()
        .filter_map(|l| match l.split_whitespace().collect::<Vec<_>>().as_slice() {
            [name, old, "->", new, rest @ ..] => Some((Update { name: name.to_string(), old: old.to_string(), new: new.to_string(), size: None }, rest.contains(&"[ignored]"))),
            _ => None,
        })
        .collect()
}

fn ask_aur(env: &Env, stop: &AtomicBool) -> (Said, Vec<Update>) {
    let Some(paru) = env.tool("paru") else { return (Said::NotHere, vec![]) };
    match run(&[paru, "-Qua".into()], env.limit, stop) {
        // (1 and no words: nothing is newer)
        Ran::Done { code, out, err } if code == 0 || (code == 1 && out.trim().is_empty() && !err.contains("error")) => (Said::Ok, arrows(&out).into_iter().filter(|u| !u.1).map(|u| u.0).collect()),
        Ran::Done { .. } => (Said::Failed, vec![]),
        Ran::Slow => (Said::Slow, vec![]),
        Ran::Stopped => (Said::Stopped, vec![]),
        Ran::Missing => (Said::NotHere, vec![]),
    }
}

/// "12.3 MB", "1,2 GB", "900 bytes" → bytes.
fn bytes(s: &str) -> Option<u64> {
    let s = s.replace(['\u{a0}', '\u{202f}'], " ").replace(',', ".");
    let (n, unit) = s.trim().split_once(' ')?;
    let k: f64 = match unit.trim().to_ascii_lowercase().as_str() {
        "bytes" | "byte" | "b" => 1.0,
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        "kib" => 1024.0,
        "mib" => 1_048_576.0,
        "gib" => 1_073_741_824.0,
        _ => return None,
    };
    n.parse::<f64>().ok().filter(|n| *n >= 0.0).map(|n| (n * k) as u64)
}

fn flats(text: &str, user: bool) -> Vec<Flat> {
    text.lines()
        .filter_map(|l| match l.split('\t').map(str::trim).collect::<Vec<_>>().as_slice() {
            [id, name, commit, size] if id.matches('/').count() >= 2 && commit.len() >= 8 && commit.bytes().all(|b| b.is_ascii_hexdigit()) => {
                let id = id.strip_prefix("app/").or(id.strip_prefix("runtime/")).unwrap_or(id);
                Some(Flat { id: news::plain(id, 200), name: news::plain(name, 80), user, commit: commit.to_string(), size: bytes(size) })
            }
            _ => None,
        })
        .collect()
}

fn ask_flatpak(env: &Env, stop: &AtomicBool) -> (Said, Vec<Flat>) {
    let Some(flatpak) = env.tool("flatpak") else { return (Said::NotHere, vec![]) };
    let mut v = vec![];
    let mut any = false;
    for user in [false, true] {
        // (a place without anything installed is not asked)
        let dir = flat_dir(env, user);
        if !["app", "runtime"].iter().any(|k| std::fs::read_dir(dir.join(k)).is_ok_and(|mut d| d.next().is_some())) {
            continue;
        }
        any = true;
        match run(&[flatpak.as_str(), "remote-ls", "--updates", if user { "--user" } else { "--system" }, "--columns=ref,name,commit,download-size"].map(String::from), env.limit, stop) {
            Ran::Done { code: 0, out, .. } => v.extend(flats(&out, user)),
            Ran::Done { .. } => return (Said::Failed, vec![]),
            Ran::Slow => return (Said::Slow, vec![]),
            Ran::Stopped => return (Said::Stopped, vec![]),
            Ran::Missing => return (Said::NotHere, vec![]),
        }
    }
    (if any { Said::Ok } else { Said::NotHere }, v)
}

fn ask_news(env: &Env, from: From, stop: &AtomicBool) -> (Said, Vec<Item>) {
    // -q first: nobody's own curl settings; only https, also after a redirect; nothing is sent but
    // the question
    let only = if env.fake { "=https,http,file" } else { "=https" };
    let args = ["curl", "-q", "-sSf", "-L", "--max-redirs", "3", "--proto", only, "--proto-redir", only, "--connect-timeout", "8", "--max-time", "20", "--max-filesize", "4000000", "--compressed", "--url", &env.feed(from)].map(String::from);
    match run(&args, NEWS.min(env.limit), stop) {
        Ran::Done { code: 0, out, .. } => {
            let v = news::parse(&out, from);
            // (a sign-in page of a public network is no news)
            (if v.is_empty() { Said::Failed } else { Said::Ok }, v)
        }
        Ran::Done { code: 28, .. } | Ran::Slow => (Said::Slow, vec![]),
        Ran::Done { .. } => (Said::Failed, vec![]),
        Ran::Stopped => (Said::Stopped, vec![]),
        Ran::Missing => (Said::Tool, vec![]),
    }
}

// --------------------------------------------------------------------------- what is installed

/// The installed packages, name → version, from the names of pacman's folders.
fn installed(db: &Path) -> HashMap<String, String> {
    std::fs::read_dir(db)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().into_string().ok()?;
            let mut f = n.rsplitn(3, '-');
            let (rel, ver, name) = (f.next()?, f.next()?, f.next()?);
            Some((name.to_string(), format!("{ver}-{rel}")))
        })
        .collect()
}

/// The lines under `%KEY%` in one of pacman's files.
fn under<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    text.lines().skip_while(|l| *l != key).skip(1).take_while(|l| !l.is_empty()).collect()
}

fn flat_dir(env: &Env, user: bool) -> PathBuf {
    if user { env.home.join(".local/share/flatpak") } else { env.p("var/lib/flatpak") }
}

/// Whether this Flatpak is still the older one (None: it is gone).
fn flat_waits(env: &Env, f: &Flat) -> Option<bool> {
    ["app", "runtime"].iter().find_map(|k| std::fs::read_link(flat_dir(env, f.user).join(k).join(&f.id).join("active")).ok()).map(|c| !c.to_string_lossy().starts_with(&f.commit))
}

// ------------------------------------------------------------------------------------- waiting

/// What an update is about, in the order it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Graphics,
    Kernel,
    Desktop,
    Apps,
    Rest,
}

/// What has to be done for the new version to be in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    Nothing,
    SignOut,
    Restart,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    pub what: Update,
    pub kind: Kind,
    pub need: Need,
    pub from: Source,
    /// comes in with the update, it is not here yet
    pub added: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Repo,
    Aur,
    Flatpak,
}

/// Changes when there may be something new to read: after a check, and after an update or an
/// installation. Never 0.
pub fn mark(env: &Env) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    // (a Flatpak that was updated has a new "active" beside its older one)
    for f in [Saved::file(env), env.installed_db(), env.p("var/lib/flatpak/.changed"), env.home.join(".local/share/flatpak/.changed")] {
        std::fs::metadata(f).and_then(|m| m.modified()).ok().hash(&mut h);
    }
    h.finish().max(1)
}

/// A program that changes packages is at work (pacman's own lock; one that is left over from long
/// ago does not count).
pub fn busy(env: &Env) -> bool {
    let at = std::fs::metadata(env.p("var/lib/pacman/db.lck")).and_then(|m| m.modified()).ok();
    at.and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < 6 * 3600)
}

/// What is waiting now.
#[derive(Debug, Clone, Default)]
pub struct Pending {
    pub saved: Saved,
    /// the most important first
    pub list: Vec<Waiting>,
    /// held back by the person's own pacman settings (IgnorePkg)
    pub held: Vec<Update>,
    /// bytes to download; None when it is not known for all of the repositories' packages
    pub size: Option<u64>,
    /// news with the packages of this PC they name, newest first
    pub news: Vec<(Item, Vec<String>)>,
    /// the last full update of the system
    pub last_update: Option<i64>,
    /// the lists could not be read although they are there
    pub unread: bool,
}

impl Pending {
    pub fn need(&self) -> Need {
        self.list.iter().map(|w| w.need).max().unwrap_or(Need::Nothing)
    }
    pub fn count(&self, from: Source) -> usize {
        self.list.iter().filter(|w| w.from == from && !w.added).count()
    }
    /// News since the last update that name a package of this PC or ask for something.
    pub fn asks(&self) -> usize {
        self.news.iter().filter(|(i, n)| self.fresh(i) && (i.act || !n.is_empty())).count()
    }
    /// It came after the last update of this PC.
    pub fn fresh(&self, i: &Item) -> bool {
        self.last_update.is_none_or(|t| i.at > t)
    }
}

fn is_kernel(n: &str) -> bool {
    n == "linux" || n.starts_with("linux-") && !["linux-api-headers", "linux-tools", "linux-docs", "linux-atm", "linux-firmware", "linux-pam", "linux-wifi-hotspot"].iter().any(|x| n.starts_with(x))
}

fn is_nvidia(n: &str) -> bool {
    n.starts_with("nvidia") || n == "opencl-nvidia" || n.starts_with("egl-") || n == "libxnvctrl"
}

/// What the newer version of a package needs to be in use. `running`: the running kernel's package.
pub fn need(name: &str, running: Option<&str>) -> Need {
    let n = name.strip_prefix("lib32-").unwrap_or(name);
    if is_kernel(n) {
        // only the kernel that runs: another one is used the next time it is chosen; and its
        // headers and extra modules (linux-cachyos-nvidia-open) go with it
        let mine = running.is_none_or(|r| n == r || n.strip_prefix(r).is_some_and(|x| x.starts_with("-nvidia") || x == "-headers"));
        return if mine && !n.ends_with("-headers") { Need::Restart } else { Need::Nothing };
    }
    const RESTART: &[&str] = &["systemd", "systemd-libs", "glibc", "dbus", "dbus-broker", "amd-ucode", "intel-ucode", "cryptsetup", "device-mapper", "polkit"];
    const SIGN_OUT: &[&str] = &["mesa", "wayland", "xorg-xwayland", "kwin", "plasma-workspace", "plasma-desktop", "pipewire", "wireplumber", "qt6-base", "qt6-declarative", "qt6-wayland", "noctalia", "quickshell"];
    if RESTART.contains(&n) || n.starts_with("linux-firmware") || is_nvidia(n) {
        Need::Restart
    } else if SIGN_OUT.contains(&n) || n.starts_with("vulkan-") {
        Need::SignOut
    } else {
        Need::Nothing
    }
}

pub(crate) fn kind(name: &str, desc: &str, files: &str) -> Kind {
    let n = name.strip_prefix("lib32-").unwrap_or(name);
    if is_nvidia(n) || n == "mesa" || n.starts_with("mesa-") || n.starts_with("vulkan-") || n.starts_with("libva-") || n == "libdrm" || n == "libglvnd" {
        return Kind::Graphics;
    }
    if is_kernel(n) || n.starts_with("linux-firmware") || n.ends_with("-ucode") {
        return Kind::Kernel;
    }
    let groups = under(desc, "%GROUPS%");
    if groups.iter().any(|g| ["plasma", "kf6", "gnome", "noctalia"].contains(g)) || ["kwin", "plasma-", "kde-cli", "kdecoration", "breeze", "qt6-", "sddm", "noctalia", "quickshell", "xdg-desktop-portal", "layer-shell-qt"].iter().any(|p| n.starts_with(p)) {
        return Kind::Desktop;
    }
    if files.lines().any(|l| l.strip_prefix("usr/share/applications/").is_some_and(|f| f.ends_with(".desktop"))) { Kind::Apps } else { Kind::Rest }
}

/// The package of the running kernel ("linux-cachyos"), when its folder still says it.
pub(crate) fn running(env: &Env) -> (String, Option<String>) {
    let rel = std::fs::read_to_string(env.p("proc/sys/kernel/osrelease")).unwrap_or_default().trim().to_string();
    let base = Some(&rel).filter(|r| !r.is_empty()).and_then(|r| std::fs::read_to_string(env.p("usr/lib/modules").join(r).join("pkgbase")).ok()).map(|s| s.trim().to_string());
    (rel, base)
}

/// What is waiting, from the last answers and what is installed now. No network.
pub fn pending(env: &Env) -> Pending {
    let saved = Saved::load(env);
    let mut p = Pending { last_update: last_full(&paclog::tail(&env.root)), ..Default::default() };
    if saved.asked == 0 {
        return p;
    }
    let db = env.installed_db();
    let have = installed(&db);
    let run_ = running(env).1;
    let never = AtomicBool::new(false);
    let quick = Duration::from_secs(20);
    let read = |name: &str| {
        let d = have.get(name).map(|v| db.join(format!("{name}-{v}")));
        let t = |f: &str| d.as_ref().and_then(|d| std::fs::read(d.join(f)).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        (t("desc"), t("files"))
    };
    let mut known = true;
    if saved.lists_at > 0 {
        let sync = env.lists().join("sync");
        let (said, mut sizes) = std::thread::scope(|s| {
            let b = s.spawn(|| sizes(env, quick, &never));
            (run(&env.pacman(&[], &["-Qu"]), quick, &never), b.join().unwrap_or_default())
        });
        match said {
            // (1 with nothing said: nothing is waiting)
            Ran::Done { code: 0 | 1, out, .. } if sync.is_dir() => {
                let (held, wait): (Vec<_>, Vec<_>) = arrows(&out).into_iter().partition(|u| u.1);
                p.held = held.into_iter().map(|u| u.0).collect();
                for (mut u, _) in wait {
                    let (desc, files) = read(&u.name);
                    u.size = sizes.remove(&u.name).map(|s| s.1);
                    known &= u.size.is_some();
                    p.list.push(Waiting { kind: kind(&u.name, &desc, &files), need: need(&u.name, run_.as_deref()), from: Source::Repo, added: false, what: u });
                }
                // what comes in new with them (a package split in two, a new dependency)
                for (name, (new, size)) in sizes.into_iter().filter(|(n, _)| !have.contains_key(n)) {
                    p.list.push(Waiting { what: Update { name, old: String::new(), new, size: Some(size) }, kind: Kind::Rest, need: Need::Nothing, from: Source::Repo, added: true });
                }
            }
            _ => p.unread = true,
        }
    }
    for u in &saved.aur_list {
        // (updated or removed since)
        if have.get(&u.name) == Some(&u.old) {
            let (desc, files) = read(&u.name);
            p.list.push(Waiting { kind: kind(&u.name, &desc, &files), need: need(&u.name, run_.as_deref()), from: Source::Aur, added: false, what: u.clone() });
        }
    }
    let mut flat_size = 0;
    for f in saved.flat_list.iter().filter(|f| flat_waits(env, f) == Some(true)) {
        let app = flat_dir(env, f.user).join("app").join(&f.id).exists();
        flat_size += f.size.unwrap_or(0);
        let name = if f.name.is_empty() { f.id.split('/').next().unwrap_or(&f.id).to_string() } else { f.name.clone() };
        p.list.push(Waiting { what: Update { name, size: f.size, ..Default::default() }, kind: if app { Kind::Apps } else { Kind::Rest }, need: Need::Nothing, from: Source::Flatpak, added: false });
    }
    p.list.sort_by(|a, b| (a.kind, a.added, std::cmp::Reverse(a.need), a.what.name.len(), &a.what.name).cmp(&(b.kind, b.added, std::cmp::Reverse(b.need), b.what.name.len(), &b.what.name)));
    p.size = (known && !p.list.is_empty()).then(|| p.list.iter().filter(|w| w.from == Source::Repo).filter_map(|w| w.what.size).sum::<u64>() + flat_size);
    let names: HashSet<String> = have.into_keys().collect();
    p.news = saved.items.iter().map(|i| (i.clone(), news::names(i, &names).into_iter().map(String::from).collect())).collect();
    p.saved = saved;
    p
}

/// What a full update would bring, name → (version, bytes still to download): pacman's own answer,
/// printed instead of done.
fn sizes(env: &Env, limit: Duration, stop: &AtomicBool) -> HashMap<String, (String, u64)> {
    match run(&env.pacman(&[], &["-Su", "--print-format", "%n\t%v\t%s"]), limit, stop) {
        Ran::Done { code: 0, out, .. } => out
            .lines()
            .filter_map(|l| {
                let [n, v, s] = l.split('\t').collect::<Vec<_>>().try_into().ok()?;
                Some((n.to_string(), (v.to_string(), s.parse().ok()?)))
            })
            .collect(),
        _ => HashMap::new(),
    }
}

// --------------------------------------------------------------------------------------- after

/// A settings file an update could not simply replace.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Changed {
    /// the settings file itself ("/etc/pacman.conf")
    pub file: String,
    /// what lies beside it
    pub beside: String,
    pub kind: Beside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Beside {
    /// the package's new version; the person's own is in use
    New,
    /// the person's old one; the package was removed or its file replaced
    Save,
}

/// Why a restart is due.
#[derive(Debug, Clone, PartialEq)]
pub enum Restart {
    /// the running kernel's modules are gone: new hardware may not be recognised
    KernelGone(String),
    /// these were updated since the PC was started
    Parts(Vec<String>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct After {
    pub restart: Option<Restart>,
    /// parts of the desktop that still run on files an update replaced: signing out renews them
    pub desktop: Vec<String>,
    /// apps the same: closing and opening them is enough. Their desktop ids, or the program's name.
    pub apps: Vec<String>,
    pub changed: Vec<Changed>,
    /// folders of settings only root may look into
    pub closed: usize,
    pub last_update: Option<i64>,
}

fn last_full(log: &str) -> Option<i64> {
    paclog::fulls(log).last()?.at
}

/// Packages updated since `start` that need this to be in use. (A driver for the graphics that was
/// not there before counts too: the kernel loads it when the PC starts.)
fn since(log: &str, start: i64, running: Option<&str>, what: Need) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for l in log.lines().rev() {
        let Some(at) = paclog::stamp(l) else { continue };
        if at < start {
            break;
        }
        let named = |word: &str| l.split_once(word).and_then(|x| x.1.split(' ').next());
        let driver = |n: &&str| n.contains("nvidia") && ["-dkms", "-open"].iter().any(|e| n.ends_with(e));
        let Some(name) = named("[ALPM] upgraded ").or_else(|| named("[ALPM] installed ").filter(driver)) else { continue };
        if need(name, running) == what && !v.iter().any(|x| x == name) {
            v.push(name.into());
        }
    }
    v.sort_by(|a, b| (!is_kernel(a), a.len(), a).cmp(&(!is_kernel(b), b.len(), b)));
    v
}

/// What a run must know before it begins, to say afterwards what is due because of it.
#[derive(Debug, Clone, Default)]
pub struct Before {
    pub from: i64,
    /// the running kernel's package (its folder may be gone afterwards)
    pub kernel: Option<String>,
}

impl Before {
    pub fn now(env: &Env) -> Before {
        Before { from: crate::times::now(), kernel: running(env).1 }
    }
}

/// What a run brought that is not in use yet. What was due before it is not its doing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Due {
    pub restart: Vec<String>,
    pub sign_out: Vec<String>,
}

impl Due {
    /// For the terminal.
    pub fn line(&self) -> String {
        let names = |v: &[String]| if v.len() > 4 { format!("{} and {} more", v[..3].join(", "), v.len() - 3) } else { v.join(", ") };
        match (self.restart.as_slice(), self.sign_out.as_slice()) {
            ([], []) => "No restart is needed.".into(),
            ([], v) => format!("Sign out and in when it suits you; no restart is needed. New: {}", names(v)),
            (v, _) => format!("Restart when it suits you. Only in use after that: {}", names(v)),
        }
    }
}

pub fn due_from(env: &Env, before: &Before) -> Due {
    let log = paclog::tail(&env.root);
    let k = before.kernel.as_deref();
    Due { restart: since(&log, before.from, k, Need::Restart), sign_out: since(&log, before.from, k, Need::SignOut) }
}

/// The parts of a session that start with it: closing them is no way to renew them.
const SESSION: &[&str] = &["kwin_wayland", "kwin_x11", "plasmashell", "kded6", "ksmserver", "Xwayland", "pipewire", "pipewire-pulse", "wireplumber", "dbus-broker", "dbus-broker-launch", "dbus-daemon", "systemd", "krunner", "polkit-kde-authentication-agent-1", "quickshell", "qs", "noctalia", "startplasma-wayland", "gnome-shell"];

/// The person's own programs that still use files an update has replaced: from the list of files a
/// program has in memory, which it shows to its own user. Other users' programs (the services of
/// the system) are not looked at. (desktop parts, apps)
fn old_files(env: &Env) -> (Vec<String>, Vec<String>) {
    let (mut desktop, mut apps) = (HashSet::new(), HashSet::new());
    let proc_ = env.p("proc");
    // (whose programs are ours: those of the owner of our own entry; in a made-up PC all)
    let me = std::fs::metadata("/proc/self").map(|m| m.uid()).ok();
    for e in std::fs::read_dir(&proc_).into_iter().flatten().flatten() {
        let name = e.file_name();
        if !name.to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())) || e.metadata().ok().map(|m| m.uid()) != me {
            continue;
        }
        let Ok(maps) = std::fs::read(e.path().join("maps")) else { continue };
        if !uses_replaced(&String::from_utf8_lossy(&maps)) {
            continue;
        }
        let comm = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default().trim().to_string();
        let exe = std::fs::read_link(e.path().join("exe")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().trim_end_matches(" (deleted)").to_string())).filter(|n| !n.is_empty()).unwrap_or(comm);
        let group = std::fs::read_to_string(e.path().join("cgroup")).unwrap_or_default();
        let unit = group.trim().rsplit('/').find(|p| p.starts_with("app-") && !p.ends_with(".slice"));
        match unit.map(crate::live::unit_ids).and_then(|ids| ids.into_iter().next_back()) {
            // (what starts with the desktop has a unit of its own too)
            Some(id) if !SESSION.contains(&exe.as_str()) && !unit.is_some_and(|u| u.contains("@autostart")) => apps.insert(id),
            _ if group.contains("/app.slice/") && !SESSION.contains(&exe.as_str()) && !group.contains(".service") => apps.insert(exe),
            _ => desktop.insert(exe),
        };
    }
    let sorted = |s: HashSet<String>| {
        let mut v: Vec<_> = s.into_iter().filter(|n| !n.is_empty()).map(|n| news::plain(&n, 60)).collect();
        v.sort_by_key(|n| n.to_lowercase());
        v
    };
    (sorted(desktop), sorted(apps))
}

/// A library or program of the system in memory whose file is gone. (Not fonts, caches or files a
/// program made and removed itself.)
fn uses_replaced(maps: &str) -> bool {
    maps.lines().any(|l| {
        let Some(l) = l.strip_suffix(" (deleted)") else { return false };
        // address, rights, offset, device, inode, path
        let mut f = l.split_ascii_whitespace();
        let runs = f.nth(1).is_some_and(|r| r.contains('x'));
        runs && l.find('/').map(|i| &l[i..]).is_some_and(|p| ["/usr/lib/", "/usr/lib32/", "/usr/bin/", "/opt/"].iter().any(|d| p.starts_with(d)))
    })
}

/// `.pacnew`, `.pacsave` under /etc, and beside the settings files packages have elsewhere.
/// (found, folders that could not be looked into)
fn beside(env: &Env) -> (Vec<Changed>, usize) {
    let (mut v, mut closed) = (vec![], 0);
    let shown = |p: &Path| format!("/{}", p.strip_prefix(&env.root).unwrap_or(p).display());
    let take = |p: &Path, v: &mut Vec<Changed>| {
        let s = shown(p);
        let numbered = s.rsplit_once(".pacsave.").is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let (file, kind) = if let Some(f) = s.strip_suffix(".pacnew") {
            (f, Beside::New)
        } else if let Some(f) = s.strip_suffix(".pacsave") {
            (f, Beside::Save)
        } else if numbered {
            (s.rsplit_once(".pacsave.").map_or("", |x| x.0), Beside::Save)
        } else {
            return;
        };
        let c = Changed { file: file.to_string(), beside: s.clone(), kind };
        if !v.contains(&c) {
            v.push(c);
        }
    };
    let mut dirs = vec![(env.p("etc"), 0)];
    let mut left = 20_000;
    while let Some((d, deep)) = dirs.pop() {
        let Ok(list) = std::fs::read_dir(&d) else {
            closed += 1;
            continue;
        };
        for e in list.flatten() {
            left -= 1;
            if left <= 0 {
                break;
            }
            // (links are not followed)
            match e.file_type() {
                Ok(t) if t.is_dir() && deep < 12 => dirs.push((e.path(), deep + 1)),
                Ok(t) if t.is_file() => take(&e.path(), &mut v),
                _ => {}
            }
        }
    }
    // settings files outside /etc (a boot loader's): only the package lists know them
    for e in std::fs::read_dir(env.installed_db()).into_iter().flatten().flatten() {
        let Ok(files) = std::fs::read(e.path().join("files")) else { continue };
        // (the list of settings files stands at the end)
        let Some(at) = files.windows(8).rposition(|w| w == b"%BACKUP%") else { continue };
        for l in under(&String::from_utf8_lossy(&files[at..]), "%BACKUP%") {
            let f = l.split('\t').next().unwrap_or(l);
            if !f.starts_with("etc/") {
                for end in [".pacnew", ".pacsave"] {
                    let p = env.p(&format!("{f}{end}"));
                    if p.is_file() {
                        take(&p, &mut v);
                    }
                }
            }
        }
    }
    v.sort();
    (v, closed)
}

/// When this PC was started.
pub fn started(env: &Env) -> Option<i64> {
    std::fs::read_to_string(env.p("proc/stat")).ok()?.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok())
}

/// Why a restart is due now, whatever brought it.
pub fn restart_now(env: &Env) -> Option<Restart> {
    let (rel, base) = running(env);
    let modules = env.p("usr/lib/modules");
    if modules.is_dir() && !rel.is_empty() && !modules.join(&rel).is_dir() {
        Some(Restart::KernelGone(rel))
    } else {
        started(env).map(|s| since(&paclog::tail(&env.root), s, base.as_deref(), Need::Restart)).filter(|v| !v.is_empty()).map(Restart::Parts)
    }
}

/// What is left to do after updates. No network, no root.
pub fn after(env: &Env) -> After {
    let ((desktop, apps), (changed, closed)) = std::thread::scope(|s| {
        let a = s.spawn(|| old_files(env));
        let b = s.spawn(|| beside(env));
        (a.join().unwrap_or_default(), b.join().unwrap_or_default())
    });
    After { restart: restart_now(env), desktop, apps, changed, closed, last_update: last_full(&paclog::tail(&env.root)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};

    /// A made-up PC with its own small repository, asked by the real pacman.
    struct Pc(Scratch);

    impl Pc {
        fn new() -> Pc {
            let p = Pc(Scratch::new("updates"));
            p.file("etc/pacman.conf", &format!("[options]\nArchitecture = auto\nSigLevel = Never\nIgnorePkg = heldback\n[core]\nServer = file://{}/repo\n", p.0.display()));
            p.file("var/lib/pacman/local/ALPM_DB_VERSION", "9\n");
            p.file("proc/sys/kernel/osrelease", "7.4.0-1-cachyos\n");
            p.file("usr/lib/modules/7.4.0-1-cachyos/pkgbase", "linux-cachyos\n");
            p.file("repo/core.db", "");
            p
        }
        fn env(&self) -> Env {
            Env::at(&self.0)
        }
        fn file(&self, rel: &str, text: &str) {
            let f = self.0.join(rel);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, text).unwrap();
        }
        fn here(&self, name: &str, ver: &str, groups: &str, files: &str) {
            let d = format!("var/lib/pacman/local/{name}-{ver}");
            self.file(&format!("{d}/desc"), &format!("%NAME%\n{name}\n\n%VERSION%\n{ver}\n\n%GROUPS%\n{groups}\n\n"));
            self.file(&format!("{d}/files"), files);
        }
        fn repo(&self, list: &[(&str, &str, u64, &str)]) {
            let tree = self.0.join("tree");
            let _ = fs::remove_dir_all(&tree);
            fs::create_dir_all(&tree).unwrap();
            for (n, v, size, more) in list {
                self.file(&format!("tree/{n}-{v}/desc"), &format!("%FILENAME%\n{n}-{v}-x86_64.pkg.tar.zst\n\n%NAME%\n{n}\n\n%VERSION%\n{v}\n\n%CSIZE%\n{size}\n\n%ISIZE%\n1\n\n%ARCH%\nany\n\n{more}"));
            }
            let ok = Command::new("bsdtar").args(["-czf"]).arg(self.0.join("repo/core.db")).arg("-C").arg(&tree).args(list.iter().map(|(n, v, ..)| format!("{n}-{v}"))).status().unwrap().success();
            assert!(ok);
        }
    }

    fn able() -> bool {
        ["pacman", "fakeroot", "bsdtar"].iter().all(|p| crate::system::have(p))
    }

    static GO: AtomicBool = AtomicBool::new(false);

    #[test]
    fn never_asked_says_so_and_reads_nothing() {
        let pc = Pc::new();
        let p = pending(&pc.env());
        assert_eq!((p.saved.asked, p.list.len(), p.unread), (0, 0, false));
        assert!(!pc.env().cache.exists(), "looking leaves nothing behind");
    }

    #[test]
    fn the_real_pacman_reads_a_private_copy() {
        if !able() {
            return;
        }
        let pc = Pc::new();
        for (n, v, g, f) in [
            ("linux-cachyos", "7.4.0-1", "", ""),
            ("linux-lts", "6.18.1-1", "", ""),
            ("mesa", "1:26.0.1-1", "", ""),
            ("dolphin", "26.12-1", "", "%FILES%\nusr/share/applications/org.kde.dolphin.desktop\n"),
            ("kio", "6.21-1", "kf6", ""),
            ("zlib", "1.3-1", "", ""),
            ("heldback", "1-1", "", ""),
            ("same", "1-1", "", ""),
        ] {
            pc.here(n, v, g, f);
        }
        pc.repo(&[
            ("linux-cachyos", "7.4.1-1", 150_000_000, ""),
            ("linux-lts", "6.18.2-1", 100, ""),
            ("mesa", "1:26.0.2-1", 9_000_000, "%DEPENDS%\nmesa-new\n\n"),
            ("mesa-new", "1-1", 500, ""),
            ("dolphin", "26.12.1-1", 100, ""),
            ("kio", "6.22-1", 100, ""),
            ("zlib", "1.3.1-1", 100, ""),
            ("heldback", "2-1", 100, ""),
            ("same", "1-1", 100, ""),
        ]);
        pc.file("arch.rss", "<item><title>mesa needs manual intervention</title><link>https://archlinux.org/news/a/</link><pubDate>Thu, 24 Dec 2026 19:10:55 +0000</pubDate></item>");
        let before = walk(&pc.0.join("var"));
        let env = pc.env();
        let s = check(&env, &GO);
        assert_eq!(s.repo, Said::Ok);
        assert_eq!((s.news["Arch Linux"], s.news["CachyOS"]), (Said::Ok, Said::Failed));
        assert_eq!(walk(&pc.0.join("var")), before, "the system's own database is as it was");
        let p = pending(&env);
        let of = |k: Kind| p.list.iter().filter(|w| w.kind == k).map(|w| w.what.name.as_str()).collect::<Vec<_>>();
        assert_eq!(of(Kind::Graphics), ["mesa"]);
        assert_eq!(of(Kind::Kernel), ["linux-cachyos", "linux-lts"], "the running one first: it needs the restart");
        assert_eq!((of(Kind::Desktop), of(Kind::Apps)), (vec!["kio"], vec!["dolphin"]));
        assert_eq!(of(Kind::Rest), ["zlib", "mesa-new"]);
        assert_eq!(p.held.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(), ["heldback"]);
        assert_eq!((p.size, p.need(), p.count(Source::Repo)), (Some(159_000_900), Need::Restart, 6));
        assert_eq!((p.news[0].1.as_slice(), p.asks()), (&["mesa".to_string()][..], 1));
        // after the update nothing is waiting, without asking again
        for (n, old, new) in [("linux-cachyos", "7.4.0-1", "7.4.1-1"), ("linux-lts", "6.18.1-1", "6.18.2-1"), ("mesa", "1:26.0.1-1", "1:26.0.2-1"), ("dolphin", "26.12-1", "26.12.1-1"), ("kio", "6.21-1", "6.22-1"), ("zlib", "1.3-1", "1.3.1-1")] {
            fs::remove_dir_all(pc.0.join(format!("var/lib/pacman/local/{n}-{old}"))).unwrap();
            pc.here(n, new, "", "");
        }
        pc.here("mesa-new", "1-1", "", "");
        let p = pending(&env);
        assert_eq!((p.list.len(), p.size, p.need(), p.unread), (0, None, Need::Nothing, false));
    }

    #[test]
    fn several_hundred_and_none() {
        if !able() {
            return;
        }
        let pc = Pc::new();
        let names: Vec<String> = (0..700).map(|i| format!("package-{i:03}")).collect();
        for n in &names {
            pc.here(n, "1-1", "", "");
        }
        pc.repo(&names.iter().map(|n| (n.as_str(), "1-1", 10, "")).collect::<Vec<_>>());
        let env = pc.env();
        assert_eq!(check(&env, &GO).repo, Said::Ok);
        let p = pending(&env);
        assert!(p.list.is_empty() && !p.unread && p.saved.lists_at > 0);
        // (pacman asks for what is newer, by the second)
        std::thread::sleep(Duration::from_millis(1100));
        pc.repo(&names.iter().map(|n| (n.as_str(), "2-1", 10, "")).collect::<Vec<_>>());
        assert_eq!(check(&env, &GO).repo, Said::Ok);
        let p = pending(&env);
        assert_eq!((p.list.len(), p.size), (700, Some(7000)));
    }

    #[test]
    fn offline_keeps_the_last_answer() {
        if !able() {
            return;
        }
        let pc = Pc::new();
        pc.here("zlib", "1-1", "", "");
        pc.repo(&[("zlib", "2-1", 5, "")]);
        let env = pc.env();
        let first = check(&env, &GO);
        fs::remove_file(pc.0.join("repo/core.db")).unwrap();
        // (left by a check that was cut off)
        fs::write(env.lists().join("db.lck"), "").unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        let s = check(&env, &GO);
        assert_eq!((s.repo, s.lists_at), (Said::Failed, first.lists_at), "when the lists are from is not made newer");
        assert!(s.asked > first.asked);
        assert_eq!(pending(&env).list.len(), 1);
    }

    #[test]
    fn a_network_that_hangs_ends() {
        if !able() {
            return;
        }
        // it takes the connection and never says a word
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        std::thread::spawn(move || l.incoming().map(|c| c.map(std::mem::forget)).for_each(drop));
        let pc = Pc::new();
        pc.file("etc/pacman.conf", &format!("[options]\nArchitecture = auto\nSigLevel = Never\nDisableDownloadTimeout\n[core]\nServer = http://{at}/\n"));
        pc.file("feeds", &format!("http://{at}/feed"));
        let mut env = pc.env();
        env.limit = Duration::from_secs(2);
        let t = Instant::now();
        let s = check(&env, &GO);
        assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
        assert_eq!((s.repo, s.news["Arch Linux"]), (Said::Slow, Said::Slow));
        assert!(!left_running(&pc.0), "nothing of it goes on");
        // and the person can stop it
        env.limit = Duration::from_secs(60);
        let stop = AtomicBool::new(false);
        let t = Instant::now();
        let s = std::thread::scope(|sc| {
            let c = sc.spawn(|| check(&env, &stop));
            std::thread::sleep(Duration::from_millis(1200));
            stop.store(true, Ordering::Relaxed);
            c.join().unwrap()
        });
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        assert_eq!(s.repo, Said::Stopped);
        assert!(!left_running(&pc.0));
    }

    /// Some program still has this folder in its command line.
    fn left_running(root: &Path) -> bool {
        let root = root.display().to_string();
        fs::read_dir("/proc").unwrap().flatten().filter(|e| e.file_name() != *std::process::id().to_string()).any(|e| fs::read(e.path().join("cmdline")).is_ok_and(|c| String::from_utf8_lossy(&c).contains(&root)))
    }

    fn walk(d: &Path) -> Vec<(PathBuf, std::time::SystemTime)> {
        let mut v = vec![];
        for e in fs::read_dir(d).unwrap().flatten() {
            v.push((e.path(), e.metadata().unwrap().modified().unwrap()));
            if e.path().is_dir() {
                v.extend(walk(&e.path()));
            }
        }
        v.sort();
        v
    }

    #[test]
    fn flatpaks_as_flatpak_lists_them() {
        let t = "org.gnome.Loupe/x86_64/stable\tLoupe\t1234567890ab\t12.3\u{a0}MB\norg.freedesktop.Platform/x86_64/25.08\t\tffffffffffff\t1,2 GB\nerror: something\nx/y/z\tName\tnot-a-commit\t1 MB\n";
        let v = flats(t, false);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].size, v[1].size), (Some(12_300_000), Some(1_200_000_000)));
        let pc = Pc::new();
        let env = pc.env();
        let app = |c: &str| {
            let d = pc.0.join("var/lib/flatpak/app/org.gnome.Loupe/x86_64/stable");
            fs::create_dir_all(&d).unwrap();
            let _ = fs::remove_file(d.join("active"));
            symlink(c, d.join("active")).unwrap();
        };
        app("0000000000000000");
        Saved { schema: SCHEMA, asked: 5, flatpak: Said::Ok, flat_list: v, ..Default::default() }.save(&{ fs::create_dir_all(&env.cache).unwrap(); env.clone() });
        let p = pending(&env);
        assert_eq!(p.list.len(), 1, "the runtime is not here any more");
        assert_eq!((p.list[0].what.name.as_str(), p.list[0].kind, p.list[0].from), ("Loupe", Kind::Apps, Source::Flatpak));
        app("1234567890abcdef");
        assert!(pending(&env).list.is_empty(), "updated since");
    }

    #[test]
    fn the_aur_and_flatpak_are_asked_with_their_own_programs() {
        let pc = Pc::new();
        let env = pc.env();
        let s = check(&env, &GO);
        assert_eq!((s.aur, s.flatpak), (Said::NotHere, Said::NotHere));
        let bin = |n: &str, text: &str| {
            pc.file(&format!("bin/{n}"), &format!("#!/bin/sh\n{text}\n"));
            fs::set_permissions(pc.0.join("bin").join(n), fs::Permissions::from_mode(0o755)).unwrap();
            std::thread::sleep(Duration::from_millis(1100));
        };
        pc.here("tool-bin", "1-1", "", "");
        pc.file("home/.local/share/flatpak/app/org.x.Y/x86_64/stable/f", "");
        symlink("aaaaaaaaaaaa", pc.0.join("home/.local/share/flatpak/app/org.x.Y/x86_64/stable/active")).unwrap();
        bin("paru", "echo 'tool-bin 1-1 -> 2-1'; echo 'mine 1-1 -> 2-1 [ignored]'");
        bin("flatpak", "case \"$*\" in *--user*) printf 'org.x.Y/x86_64/stable\\tWhy\\tbbbbbbbbbbbb\\t5 MB\\n';; *) exit 1;; esac");
        let s = check(&env, &GO);
        assert_eq!((s.aur, s.flatpak, s.aur_list.len()), (Said::Ok, Said::Ok, 1));
        let p = pending(&env);
        assert_eq!((p.count(Source::Aur), p.count(Source::Flatpak)), (1, 1));
        // paru's way of saying "none", and an error that keeps what was known
        bin("paru", "exit 1");
        bin("flatpak", "exit 1");
        let s = check(&env, &GO);
        assert_eq!((s.aur, s.aur_list.len(), s.flatpak, s.flat_list.len()), (Said::Ok, 0, Said::Failed, 1));
    }

    #[test]
    fn a_damaged_answer_is_none() {
        let pc = Pc::new();
        let env = pc.env();
        for t in ["", "{", "[]", "{\"schema\":99,\"asked\":4}", "{\"schema\":1,\"asked\":\"x\"}"] {
            pc.file("cache/state.json", t);
            assert_eq!(Saved::load(&env), Saved::default(), "{t}");
        }
    }

    #[test]
    fn what_needs_a_restart() {
        let r = Some("linux-cachyos");
        for (n, w) in [
            ("linux-cachyos", Need::Restart),
            ("linux-cachyos-nvidia-open", Need::Restart),
            ("linux-cachyos-headers", Need::Nothing),
            ("linux-cachyos-lts", Need::Nothing),
            ("linux-api-headers", Need::Nothing),
            ("linux-firmware-amdgpu", Need::Restart),
            ("lib32-nvidia-utils", Need::Restart),
            ("systemd", Need::Restart),
            ("mesa", Need::SignOut),
            ("kwin", Need::SignOut),
            ("firefox", Need::Nothing),
            ("systemd-sysvcompat", Need::Nothing),
        ] {
            assert_eq!(need(n, r), w, "{n}");
        }
        // its package is not known (the folder is gone): better once too often
        assert_eq!(need("linux-cachyos-lts", None), Need::Restart);
    }

    #[test]
    fn after_an_update() {
        let pc = Pc::new();
        let env = pc.env();
        assert_eq!(after(&env), After::default());
        pc.file("proc/stat", "cpu 1 2\nbtime 1798000000\n");
        // (1798139455 = 2026-12-24T19:10:55Z)
        let log = "[2026-12-01T10:00:00+0100] [PACMAN] Running 'pacman -Syu'\n[2026-12-01T10:00:01+0100] [PACMAN] starting full system upgrade\n[2026-12-01T10:00:09+0100] [ALPM] transaction completed\n[2026-12-01T10:00:09+0100] [ALPM] upgraded systemd (1 -> 2)\n[2026-12-24T19:10:50+0000] [PACMAN] Running 'pacman -Syu'\n[2026-12-24T19:10:55+0000] [PACMAN] starting full system upgrade\n[2026-12-24T19:11:00+0000] [ALPM] upgraded firefox (1 -> 2)\n";
        pc.file("var/log/pacman.log", log);
        let a = after(&env);
        assert_eq!((a.restart, a.last_update), (None, Some(1_796_115_601)), "begun and not finished is no update");
        pc.file("var/log/pacman.log", &format!("{log}[2026-12-24T19:11:00+0000] [ALPM] upgraded glibc (1 -> 2)\n[2026-12-24T19:11:00+0000] [ALPM] upgraded linux-cachyos (1 -> 2)\n[2026-12-24T19:11:01+0000] [ALPM] upgraded linux-cachyos-lts (1 -> 2)\n[2026-12-24T19:11:02+0000] [ALPM] transaction completed\ngarbage \u{fffd}\n[broken\n"));
        let a = after(&env);
        assert_eq!((a.restart, a.last_update), (Some(Restart::Parts(vec!["linux-cachyos".into(), "glibc".into()])), Some(1_798_139_455)));
        fs::rename(pc.0.join("usr/lib/modules/7.4.0-1-cachyos"), pc.0.join("usr/lib/modules/7.4.1-1-cachyos")).unwrap();
        assert_eq!(after(&env).restart, Some(Restart::KernelGone("7.4.0-1-cachyos".into())));
    }

    #[test]
    fn a_run_answers_only_for_itself() {
        let pc = Pc::new();
        let env = pc.env();
        let l = |min: u32, what: &str| format!("[2026-12-24T19:{min:02}:00+0000] [ALPM] {what}\n");
        let at = |min: i64| Before { from: 1_798_138_800 + min * 60, kernel: Some("linux-cachyos".into()) };
        // before the run: a new kernel; in it: something removed, a small app
        let old = l(1, "upgraded linux-cachyos (1 -> 2)");
        pc.file("var/log/pacman.log", &format!("{old}{}{}{}", l(5, "removed vlc (1-1)"), l(5, "installed jq (1-1)"), l(5, "upgraded firefox (1 -> 2)")));
        assert_eq!(due_from(&env, &at(4)), Due::default());
        assert_eq!(due_from(&env, &at(0)).restart, ["linux-cachyos"]);
        assert_eq!(due_from(&env, &at(4)).line(), "No restart is needed.");
        // the desktop: signing out; another kernel: nothing
        pc.file("var/log/pacman.log", &format!("{old}{}{}", l(5, "upgraded mesa (1 -> 2)"), l(5, "upgraded linux-cachyos-lts (1 -> 2)")));
        assert_eq!(due_from(&env, &at(4)), Due { restart: vec![], sign_out: vec!["mesa".into()] });
        // a driver that is new here, and what the list names
        pc.file("var/log/pacman.log", &format!("{old}{}{}{}", l(5, "installed nvidia-open-dkms (1-1)"), l(5, "installed systemd-x (1-1)"), l(6, "upgraded systemd (1 -> 2)")));
        assert_eq!(due_from(&env, &at(4)).restart, ["systemd", "nvidia-open-dkms"]);
    }

    #[test]
    fn programs_on_replaced_files() {
        let gone = "7f95-7f96 r-xp 00000000 00:25 891391                     /usr/lib/libQt6Core.so.6.10.1 (deleted)\n";
        assert!(uses_replaced(gone));
        for no in [
            "7f95-7f96 r-xp 00000000 00:25 891391   /usr/lib/libQt6Core.so.6.10.1\n",
            "7f95-7f96 rw-s 00000000 00:01 5   /memfd:wayland (deleted)\n",
            "7f95-7f96 r--p 00000000 00:01 5   /usr/lib/locale/x (deleted)\n",
            "7f95-7f96 r-xp 00000000 00:01 5   /home/me/build/app (deleted)\n",
            "",
        ] {
            assert!(!uses_replaced(no), "{no}");
        }
        let pc = Pc::new();
        for (pid, comm, group, maps) in [
            ("10", "kwin_wayland", "0::/user.slice/user-1000.slice/user@1000.service/session.slice/plasma-kwin_wayland.service", gone),
            ("11", "dolphin", "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-org.kde.dolphin@abc.service", gone),
            ("12", "dolphin", "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-org.kde.dolphin@abd.service", gone),
            ("13", "kate", "0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-org.kde.kate-13.scope", ""),
            ("14", "indexer", "0::/user.slice/user-1000.slice/user@1000.service/background.slice/x.service", gone),
        ] {
            pc.file(&format!("proc/{pid}/comm"), comm);
            pc.file(&format!("proc/{pid}/cgroup"), group);
            pc.file(&format!("proc/{pid}/maps"), maps);
        }
        let a = after(&pc.env());
        assert_eq!((a.desktop, a.apps), (vec!["indexer".to_string(), "kwin_wayland".into()], vec!["org.kde.dolphin".to_string()]));
    }

    #[test]
    fn settings_files_beside() {
        let pc = Pc::new();
        for f in ["etc/pacman.conf.pacnew", "etc/ssh/sshd_config.pacsave", "etc/a.pacsave.1", "etc/a.pacsave.x", "etc/note.pacnew.txt", "usr/share/tool/tool.conf.pacnew", "usr/share/tool/other.pacnew"] {
            pc.file(f, "x");
        }
        pc.here("tool", "1-1", "", "%FILES%\nusr/share/tool/tool.conf\n\n%BACKUP%\nusr/share/tool/tool.conf\t0123\netc/pacman.conf\t0123\n\n");
        let shut = pc.0.join("etc/closed");
        fs::create_dir_all(&shut).unwrap();
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
        let a = after(&pc.env());
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).unwrap();
        let v: Vec<_> = a.changed.iter().map(|c| (c.file.as_str(), c.kind)).collect();
        assert_eq!(v, [("/etc/a", Beside::Save), ("/etc/pacman.conf", Beside::New), ("/etc/ssh/sshd_config", Beside::Save), ("/usr/share/tool/tool.conf", Beside::New)]);
        assert_eq!(a.closed, 1);
        assert!(pc.0.join("etc/pacman.conf.pacnew").exists());
    }
}
