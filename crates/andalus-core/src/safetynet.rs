//! The three nets under a PC, and whether they hold: snapshots of the system (snapper, Timeshift),
//! a copy of the person's own files (Kup, Pika Backup, Vorta, Déjà Dup), and of game saves
//! (Ludusavi). Only read: from each program's own notes, as its source writes them. Andalus makes
//! no backup and sets none up.
//!
//! The rule of this file: a net "works" only when its program itself noted a success and when. What
//! cannot be read, or is in a form not known here, is "not known", never "fine".
//!
//! Where the notes are (read in the programs' sources, December 2026):
//! - Kup: `kuprc`, group `Kup settings` (`Backups enabled`, `Number of backups`) and `Plan/<n>`
//!   (`Last complete backup`, a KConfig time in UTC; `Destination type` 0 = a folder, 1 = a drive);
//! - Pika Backup: `pika-backup/backup.json` (a list with `id`, `repo`, `schedule.enabled`) and
//!   `pika-backup/history.json` (`id` → `run[]`, newest first, `last_completed.end`; an `outcome` is
//!   `{"Completed": …}`, `{"Aborted": …}` or `{"Failed": …}`);
//!   (a repository on a disk: `path`, meant from `mount_path`, `removable`, `uri`)
//! - Vorta: `Vorta/settings.db`, SQLite: `archivemodel.time` (local time) of the archives it knows,
//!   `eventlogmodel` for how the last run ended, `backupprofilemodel.schedule_mode`;
//! - Déjà Dup: dconf `/org/gnome/deja-dup/` (`last-backup`, ISO 8601 in UTC, `periodic`, `backend`);
//! - Timeshift: `/etc/timeshift/timeshift.json` (`schedule_*`, `snapshot_count`): when the last one
//!   was made is not in it;
//! - Ludusavi: `ludusavi/config.yaml` (`backup:` → `path:`), and in that folder a `mapping.yaml` for
//!   each game, with `when:` for each backup.
use crate::times;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Where things are, and what cannot be worked out here.
pub struct Env {
    pub root: PathBuf,
    pub home: PathBuf,
    /// a made-up PC: no program of the real one is run
    pub fake: bool,
    pub now: i64,
    /// "2026-12-24 19:10:55" in this PC's own time → seconds since 1970
    pub local: fn(&str) -> Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Net {
    System,
    Files,
    Games,
}

/// Where the copies go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    /// on the disk they are copies of: gone with it
    SameDisk,
    OtherDisk,
    /// a drive that is not connected now
    Away,
    Elsewhere,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// its last success, by its own notes
    Last(i64),
    /// the last run did not end well; the last success before it, if there was one
    Failed(Option<i64>),
    /// set up, and nothing was ever copied
    NeverRan,
    /// installed, not set up
    NotSetUp,
    /// set up, but switched off
    Off(Option<i64>),
    /// there, and whether it works cannot be told from here
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub net: Net,
    /// the app's id in the catalogue
    pub app: &'static str,
    pub name: &'static str,
    pub state: State,
    pub to: Where,
    /// how many copies there are, when that can be read
    pub count: Option<usize>,
    /// it runs by itself (None: not known)
    pub by_itself: Option<bool>,
    /// what can be opened to look after it: a desktop id
    pub desktop: &'static str,
}

/// A snapshot older than this, or a copy of files or saves, is worth a look.
pub const OLD_SYSTEM: i64 = 14 * 86_400;
pub const OLD_COPY: i64 = 14 * 86_400;

/// How one of them stands, in one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Holds {
    Yes,
    /// it did once; it is old, off, failed, or lies on the same disk
    Weak,
    Unknown,
    No,
}

impl Found {
    pub fn holds(&self, now: i64) -> Holds {
        let old = if self.net == Net::System { OLD_SYSTEM } else { OLD_COPY };
        match &self.state {
            State::Last(t) if now - t > old => Holds::Weak,
            // (a time to come: the clock was wrong, then or now)
            State::Last(t) if *t > now + 86_400 => Holds::Unknown,
            State::Last(_) if self.net != Net::System && self.to == Where::SameDisk => Holds::Weak,
            State::Last(_) => Holds::Yes,
            State::Failed(_) | State::Off(Some(_)) => Holds::Weak,
            State::Unknown => Holds::Unknown,
            State::NeverRan | State::NotSetUp | State::Off(None) => Holds::No,
        }
    }
}

/// The best of a net's programs decides how the net holds.
pub fn holds(list: &[Found], net: Net, now: i64) -> Holds {
    list.iter().filter(|f| f.net == net).map(|f| f.holds(now)).min().unwrap_or(Holds::No)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub list: Vec<Found>,
    /// the system's disk is Btrfs: snapper can work; else Timeshift is the way
    pub btrfs: bool,
}

/// A program's notes in JSON. None: not there, or broken.
fn json(p: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

impl Env {
    fn p(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn has(&self, progs: &[&str]) -> bool {
        progs.iter().any(|b| self.p("usr/bin").join(b).exists())
    }

    /// The app as a Flatpak, for the whole PC or the person.
    fn flat(&self, id: &str) -> bool {
        self.p("var/lib/flatpak/app").join(id).exists() || self.home.join(".local/share/flatpak/app").join(id).exists()
    }

    /// Its settings folders: the package's, then the Flatpak's. Those that are there.
    fn conf(&self, rel: &str, flat: &str) -> Vec<PathBuf> {
        [self.home.join(".config").join(rel), self.home.join(".var/app").join(flat).join("config").join(rel)].into_iter().filter(|p| p.exists()).collect()
    }

    fn mounts(&self) -> Vec<(String, String)> {
        // "43 1 0:37 /@ / rw … - btrfs /dev/nvme1n1p2 rw,…"
        let t = std::fs::read_to_string(self.p("proc/self/mountinfo")).unwrap_or_default();
        t.lines()
            .filter_map(|l| {
                let (a, b) = l.split_once(" - ")?;
                Some((a.split(' ').nth(4)?.replace("\\040", " "), b.split(' ').nth(1)?.to_string()))
            })
            .collect()
    }

    /// The disk under a device: its partition's, or the one below an encrypted one.
    fn disk(&self, dev: &str) -> Option<String> {
        let name = dev.strip_prefix("/dev/")?;
        // (/dev/mapper/luks-… is a link to dm-0)
        let mut name = match name.strip_prefix("mapper/") {
            Some(m) => std::fs::read_dir(self.p("sys/class/block")).ok()?.flatten().find(|e| std::fs::read_to_string(e.path().join("dm/name")).is_ok_and(|n| n.trim() == m))?.file_name().into_string().ok()?,
            None => name.to_string(),
        };
        for _ in 0..4 {
            let d = std::fs::canonicalize(self.p("sys/class/block").join(&name)).ok()?;
            if let Some(below) = std::fs::read_dir(d.join("slaves")).ok().and_then(|mut l| l.next()).and_then(|e| e.ok()) {
                name = below.file_name().into_string().ok()?;
            } else if d.join("partition").exists() {
                name = d.parent()?.file_name()?.to_str()?.to_string();
            } else {
                return Some(name);
            }
        }
        Some(name)
    }

    /// What is mounted where this folder is: (the folder of the mount, the device).
    fn mounted(&self, folder: &str) -> Option<(String, String)> {
        let under = |m: &str| m == "/" || folder == m || folder.strip_prefix(m).is_some_and(|r| r.starts_with('/'));
        self.mounts().into_iter().filter(|(m, _)| under(m)).max_by_key(|(m, _)| m.len())
    }

    /// The disk a folder is on. None: not a disk (the network), or not known.
    fn disk_of(&self, folder: &str) -> Option<String> {
        self.disk(&self.mounted(folder)?.1)
    }

    /// Where a folder with copies is, seen from the person's files.
    fn place(&self, folder: &str) -> Where {
        let folder = folder.strip_prefix("file://").unwrap_or(folder);
        if folder.contains("://") || folder.contains('@') && !folder.starts_with('/') {
            return Where::Elsewhere;
        }
        let folder = match folder.strip_prefix('~') {
            Some(r) => format!("{}{r}", self.home.display()),
            None => folder.to_string(),
        };
        if !folder.starts_with('/') {
            return Where::Unknown;
        }
        let inside = folder.strip_prefix(&*self.root.display().to_string()).filter(|_| self.fake).map_or(folder.clone(), |r| format!("/{}", r.trim_start_matches('/')));
        // where drives are mounted, and none is
        if ["/run/media/", "/media/", "/mnt/"].iter().any(|m| inside.starts_with(m)) && self.mounted(&inside).is_none_or(|(m, _)| m == "/") {
            return Where::Away;
        }
        match (self.disk_of(&inside), self.disk_of(&self.home_path())) {
            (Some(a), Some(b)) if a == b => Where::SameDisk,
            (Some(_), Some(_)) => Where::OtherDisk,
            _ => Where::Unknown,
        }
    }

    fn home_path(&self) -> String {
        if self.fake { "/home".into() } else { self.home.display().to_string() }
    }
}

pub fn read(env: &Env) -> Report {
    let mut list = vec![];
    list.extend(snapper(env));
    list.extend(timeshift(env));
    list.extend(kup(env));
    list.extend(pika(env));
    list.extend(vorta(env));
    list.extend(deja_dup(env));
    list.extend(ludusavi(env));
    let btrfs = std::fs::read_to_string(env.p("proc/self/mountinfo")).unwrap_or_default().lines().any(|l| l.split(' ').nth(4) == Some("/") && l.contains(" - btrfs "));
    Report { list, btrfs }
}

/// A drive that is plugged in and could hold a copy.
#[derive(Debug, Clone, PartialEq)]
pub struct Drive {
    /// the name its owner gave it, else its maker's
    pub name: String,
    pub bytes: u64,
}

/// The drives on USB with a file system, without the one the PC runs from. (udev's notes, readable
/// by all: nothing is mounted, woken or asked.)
pub fn drives(env: &Env) -> Vec<Drive> {
    let own = [env.disk_of("/"), env.disk_of(&env.home_path())];
    let mut v = vec![];
    for e in std::fs::read_dir(env.p("run/udev/data")).into_iter().flatten().flatten() {
        let Some(n) = e.file_name().to_str().and_then(|n| n.strip_prefix('b')).map(String::from) else { continue };
        let t = std::fs::read_to_string(e.path()).unwrap_or_default();
        let get = |k: &str| t.lines().find_map(|l| l.strip_prefix("E:")?.strip_prefix(k)?.strip_prefix('=')).map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
        if get("ID_BUS").as_deref() != Some("usb") || !matches!(get("ID_FS_USAGE").as_deref(), Some("filesystem" | "crypto")) {
            continue;
        }
        let Ok(dir) = std::fs::canonicalize(env.p("sys/dev/block").join(&n)) else { continue };
        let disk = dir.file_name().and_then(|d| env.disk(&format!("/dev/{}", d.to_string_lossy())));
        let bytes = std::fs::read_to_string(dir.join("size")).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0) * 512;
        // (small ones: the start partition of a stick)
        if bytes < 8_000_000_000 || disk.is_some() && own.contains(&disk) {
            continue;
        }
        v.push(Drive { name: get("ID_FS_LABEL").or_else(|| get("ID_MODEL").map(|m| m.replace('_', " "))).unwrap_or_default(), bytes });
    }
    v.sort_by_key(|d| std::cmp::Reverse(d.bytes));
    v
}

// ------------------------------------------------------------------------------------- system

/// "2026-12-24 19:10:55" anywhere in a line.
fn stamp(l: &str) -> Option<&str> {
    let digits = |s: &str, sep: char, n: &[usize]| s.split(sep).map(str::len).eq(n.iter().copied()) && s.chars().all(|c| c == sep || c.is_ascii_digit());
    l.char_indices().find_map(|(i, c)| {
        let s = l.get(i..i + 19).filter(|_| c.is_ascii_digit())?;
        let (d, t) = s.split_once(' ')?;
        (digits(d, '-', &[4, 2, 2]) && digits(t, ':', &[2, 2, 2])).then_some(s)
    })
}

/// The snapshots a boot menu lists: grub-btrfs' `submenu '| <time> | <subvolume> | …`, limine-
/// snapper-sync's `///12 │ <time>` under "Snapshots". Their times.
fn in_menu(env: &Env) -> Vec<i64> {
    let read = |p: &str| std::fs::read_to_string(env.p(p)).unwrap_or_default();
    let mut v: Vec<i64> = read("boot/grub/grub-btrfs.cfg").lines().filter(|l| l.starts_with("submenu '|")).filter_map(|l| (env.local)(stamp(l)?)).collect();
    for f in ["boot/limine.conf", "boot/limine/limine.conf", "efi/limine.conf", "boot/efi/limine.conf"] {
        let t = read(f);
        // how deep the entry "Snapshots" stands; what is right under it are the snapshots
        let mut under = None;
        for l in t.lines().map(str::trim).filter(|l| l.starts_with('/')) {
            let deep = l.bytes().take_while(|b| *b == b'/').count();
            let name = l[deep..].trim_start_matches('+').trim();
            if under.is_some_and(|u| deep <= u) {
                under = None;
            }
            if name.eq_ignore_ascii_case("snapshots") {
                under = Some(deep);
            } else if under.is_some_and(|u| deep == u + 1) {
                v.extend(stamp(name).and_then(env.local));
            }
        }
        if !v.is_empty() {
            break;
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

/// snapper's own list (`--utc --csvout list`), for a person it lets see it.
fn listed(text: &str) -> Vec<i64> {
    text.lines().filter_map(|l| times::iso(&format!("{}Z", stamp(l)?))).collect()
}

fn snapper(env: &Env) -> Option<Found> {
    if !env.has(&["snapper"]) {
        return None;
    }
    let mut f = Found { net: Net::System, app: "btrfs-assistant", name: "Snapper", state: State::NotSetUp, to: Where::SameDisk, count: None, by_itself: None, desktop: "btrfs-assistant.desktop" };
    let conf = env.p("etc/snapper/configs/root");
    if !conf.exists() {
        return Some(f);
    }
    // by itself: with every update (snap-pac's hook), or by the hour
    let hook = ["usr/share/libalpm/hooks/zz-snap-pac-post.hook", "etc/pacman.d/hooks/zz-snap-pac-post.hook"].iter().any(|h| env.p(h).exists());
    let hourly = std::fs::read_to_string(&conf).is_ok_and(|t| t.lines().any(|l| l.trim() == "TIMELINE_CREATE=\"yes\"")) && env.p("etc/systemd/system/timers.target.wants/snapper-timeline.timer").is_symlink();
    f.by_itself = Some(hook || hourly);
    let own = if env.fake { std::fs::read_to_string(env.p("snapper.csv")).ok() } else { crate::system::output_c("snapper", &["--utc", "--iso", "--csvout", "-c", "root", "list", "--columns", "number,date"], 10) };
    // (its first row is the running system, without a time: a list with that row alone is an
    // answer too, "none")
    if let Some(v) = own.map(|t| listed(&t)) {
        f.count = Some(v.len());
        f.state = v.into_iter().max().map_or(State::NeverRan, State::Last);
        return Some(f);
    }
    // the list is for root alone: the boot menu has a copy (perhaps not of all, so no number)
    // (and pacman's log says when snap-pac was given the last one)
    let told = crate::sysupdates::last_snapshot(&crate::updates::Env::at(&env.root)).map(|x| x.1);
    f.state = in_menu(env).into_iter().chain(told).max().map_or(State::Unknown, State::Last);
    Some(f)
}

fn timeshift(env: &Env) -> Option<Found> {
    if !env.has(&["timeshift", "timeshift-gtk"]) {
        return None;
    }
    let mut f = Found { net: Net::System, app: "timeshift", name: "Timeshift", state: State::NotSetUp, to: Where::Unknown, count: None, by_itself: None, desktop: "timeshift-gtk.desktop" };
    let p = env.p("etc/timeshift/timeshift.json");
    if !p.exists() {
        return Some(f);
    }
    let Some(j) = json(&p) else {
        f.state = State::Unknown;
        return Some(f);
    };
    // (it writes true, numbers and all as text)
    let yes = |k: &str| j.get(k).is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true"));
    let number = |k: &str| j.get(k).and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
    if yes("do_first_run") || j.get("backup_device_uuid").and_then(|v| v.as_str()).is_none_or(str::is_empty) {
        return Some(f);
    }
    f.count = number("snapshot_count").map(|n| n as usize);
    f.by_itself = Some(["schedule_monthly", "schedule_weekly", "schedule_daily", "schedule_hourly", "schedule_boot"].iter().any(|k| yes(k)));
    if yes("btrfs_mode") {
        f.to = Where::SameDisk;
    }
    f.state = if f.count == Some(0) { State::NeverRan } else { State::Unknown };
    Some(f)
}

// -------------------------------------------------------------------------------------- files

/// An INI file as KConfig writes it: group → key → value.
fn ini(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut all: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut group = String::new();
    for l in text.lines().map(str::trim) {
        if let Some(g) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            group = g.replace("][", "/");
        } else if let Some((k, v)) = l.split_once('=').filter(|_| !l.starts_with('#')) {
            // (`key[$e]=`)
            all.entry(group.clone()).or_default().insert(k.split('[').next().unwrap_or(k).trim().into(), v.trim().into());
        }
    }
    all
}

/// The least good of several plans decides: one that works does not cover for one that does not.
fn worst(v: Vec<(State, Where)>) -> Option<(State, Where)> {
    let rank = |s: &State| match s {
        State::Failed(_) => 0,
        State::NeverRan => 1,
        State::Unknown => 2,
        State::Off(_) => 3,
        State::NotSetUp => 4,
        State::Last(_) => 5,
    };
    v.into_iter().min_by_key(|(s, _)| (rank(s), if let State::Last(t) = s { *t } else { 0 }))
}

fn kup(env: &Env) -> Option<Found> {
    if !env.has(&["kup-daemon"]) {
        return None;
    }
    let mut f = Found { net: Net::Files, app: "kup", name: "Kup", state: State::NotSetUp, to: Where::Unknown, count: None, by_itself: None, desktop: "kcm_kup.desktop" };
    let p = env.home.join(".config/kuprc");
    let Ok(t) = std::fs::read_to_string(&p) else {
        if p.exists() {
            f.state = State::Unknown;
        }
        return Some(f);
    };
    let g = ini(&t);
    let main = g.get("Kup settings").cloned().unwrap_or_default();
    let plans: usize = main.get("Number of backups").and_then(|n| n.parse().ok()).unwrap_or(0);
    let on = main.get("Backups enabled").is_some_and(|v| v == "true");
    let v: Vec<_> = (1..=plans.min(50))
        .map(|n| {
            let empty = HashMap::new();
            let plan = g.get(&format!("Plan/{n}")).unwrap_or(&empty);
            let state = match plan.get("Last complete backup").map(|t| (t, times::kconfig(t).or_else(|| times::kconfig(&format!("{t},UTC"))))) {
                None => State::NeverRan,
                Some((_, Some(t))) => State::Last(t),
                // (an invalid time is written as zeros: it never ran)
                Some((t, None)) if t.starts_with("0,") || t.is_empty() => State::NeverRan,
                Some(_) => State::Unknown,
            };
            let to = match plan.get("Destination type").map(String::as_str) {
                Some("0") => env.place(plan.get("Filesystem destination path").map_or("~/.bup", String::as_str)),
                // (an outside drive is what it asks for, and what it is by default)
                _ => Where::OtherDisk,
            };
            // (schedule 0: only when the person starts it; 2, by hours of use, is the default)
            f.by_itself = Some(f.by_itself.unwrap_or(true) && plan.get("Schedule type").is_none_or(|s| s != "0"));
            (state, to)
        })
        .collect();
    if let Some((state, to)) = worst(v) {
        f.to = to;
        f.state = match state {
            State::Last(t) if !on => State::Off(Some(t)),
            _ if !on => State::Off(None),
            s => s,
        };
    }
    Some(f)
}

fn pika(env: &Env) -> Option<Found> {
    const FLAT: &str = "org.gnome.World.PikaBackup";
    if !env.has(&["pika-backup"]) && !env.flat(FLAT) {
        return None;
    }
    let mut f = Found { net: Net::Files, app: "pika-backup", name: "Pika Backup", state: State::NotSetUp, to: Where::Unknown, count: None, by_itself: None, desktop: "org.gnome.World.PikaBackup.desktop" };
    let Some(d) = env.conf("pika-backup", FLAT).into_iter().find(|d| d.join("backup.json").exists()) else { return Some(f) };
    let Some(plans) = json(&d.join("backup.json")).and_then(|j| j.as_array().cloned()) else {
        f.state = State::Unknown;
        return Some(f);
    };
    let history = json(&d.join("history.json"));
    let v: Vec<_> = plans
        .iter()
        .map(|b| {
            let id = b.get("id").and_then(|i| i.as_str()).unwrap_or_default();
            let h = history.as_ref().and_then(|h| h.get(id));
            let ok = h.and_then(|h| h.get("last_completed")).and_then(|r| r.get("end")).and_then(|t| times::iso(t.as_str()?));
            let last = h.and_then(|h| h.get("run")).and_then(|r| r.get(0)).and_then(|r| r.get("outcome"));
            let failed = last.is_some_and(|o| o.get("Failed").is_some());
            let state = match (history.is_some() || !d.join("history.json").exists(), ok, failed) {
                (false, ..) => State::Unknown,
                (_, ok, true) => State::Failed(ok),
                (_, Some(t), _) => State::Last(t),
                (_, None, _) => State::NeverRan,
            };
            let repo = b.get("repo");
            let text = |k: &str| repo.and_then(|r| r.get(k)).and_then(|v| v.as_str()).map(String::from);
            let to = match text("type").as_deref() {
                Some("Remote") => Where::Elsewhere,
                // (its drive may lie in a drawer: that is a good place for it)
                Some("Local") if repo.and_then(|r| r.get("removable")).and_then(|v| v.as_bool()) == Some(true) => match text("mount_path").map(|m| env.place(&m)) {
                    Some(Where::Away) => Where::Away,
                    _ => Where::OtherDisk,
                },
                Some("Local") if text("uri").is_some_and(|u| u.contains("://") && !u.starts_with("file://")) => Where::Elsewhere,
                // (the path is meant from where its drive is mounted)
                Some("Local") => text("path").map_or(Where::Unknown, |p| env.place(&Path::new(text("mount_path").as_deref().unwrap_or("/")).join(p).display().to_string())),
                _ => Where::Unknown,
            };
            let on = b.get("schedule").and_then(|s| s.get("enabled")).and_then(|e| e.as_bool());
            f.by_itself = if f.by_itself == Some(false) { Some(false) } else { on };
            (state, to)
        })
        .collect();
    if let Some((state, to)) = worst(v) {
        (f.state, f.to) = (state, to);
    }
    Some(f)
}

/// What is asked of Vorta's notes: for each profile with a place to copy to: that place, its
/// schedule, the newest archive (seconds since 1970), and how its last run ended.
const VORTA: &str = "select r.url, p.schedule_mode, (select cast(strftime('%s', max(a.time), 'utc') as integer) from archivemodel a where a.repo_id = r.id), \
    (select e.returncode from eventlogmodel e where e.repo_url = r.url and e.subcommand = 'create' order by e.id desc limit 1) \
    from backupprofilemodel p join repomodel r on r.id = p.repo_id;";

fn vorta(env: &Env) -> Option<Found> {
    const FLAT: &str = "com.borgbase.Vorta";
    if !env.has(&["vorta"]) && !env.flat(FLAT) {
        return None;
    }
    let mut f = Found { net: Net::Files, app: "vorta", name: "Vorta", state: State::NotSetUp, to: Where::Unknown, count: None, by_itself: None, desktop: "com.borgbase.Vorta.desktop" };
    let db = [env.home.join(".local/share/Vorta/settings.db"), env.home.join(".var/app").join(FLAT).join("data/Vorta/settings.db")].into_iter().find(|p| p.exists());
    let Some(db) = db else { return Some(f) };
    f.state = State::Unknown;
    // (read only, with SQLite's own program; the person's own .sqliterc is left out)
    let path = db.display().to_string();
    if path.contains(['?', '#', '%']) {
        return Some(f);
    }
    let Some(out) = crate::system::output_c("sqlite3", &["-init", "/dev/null", "-batch", "-readonly", "-separator", "\t", &format!("file:{path}?mode=ro"), VORTA], 5) else { return Some(f) };
    let v: Vec<_> = out
        .lines()
        .filter_map(|l| {
            let [url, mode, last, code] = l.split('\t').collect::<Vec<_>>().try_into().ok()?;
            let last = last.parse::<i64>().ok();
            // (borg: 0 well, 1 with warnings, from 2 on an error; -1: still running or cut off)
            let failed = code.parse::<i64>().is_ok_and(|c| (2..100).contains(&c) || c > 128);
            f.by_itself = Some(f.by_itself.unwrap_or(true) && mode != "off");
            let state = match (last, failed) {
                (l, true) => State::Failed(l),
                (Some(t), _) => State::Last(t),
                (None, _) => State::NeverRan,
            };
            Some((state, env.place(url)))
        })
        .collect();
    (f.state, f.to) = worst(v).unwrap_or((State::NotSetUp, Where::Unknown));
    Some(f)
}

fn deja_dup(env: &Env) -> Option<Found> {
    const FLAT: &str = "org.gnome.DejaDup";
    if !env.has(&["deja-dup"]) && !env.flat(FLAT) {
        return None;
    }
    let mut f = Found { net: Net::Files, app: "deja-dup", name: "Déjà Dup", state: State::NotSetUp, to: Where::Unknown, count: None, by_itself: None, desktop: "org.gnome.DejaDup.desktop" };
    // its settings: dconf (a value that was never set is not there), or the Flatpak's own file
    let keyfile = env.home.join(".var/app").join(FLAT).join("config/glib-2.0/settings/keyfile");
    let dump = match std::fs::read_to_string(&keyfile) {
        Ok(t) => t.replace("[org/gnome/deja-dup]", "[/]").replace("[org/gnome/deja-dup/", "["),
        Err(_) if env.fake => std::fs::read_to_string(env.p("dejadup.dump")).unwrap_or_default(),
        Err(_) => match crate::system::output_c("dconf", &["dump", "/org/gnome/deja-dup/"], 5) {
            Some(t) => t,
            None => {
                f.state = State::Unknown;
                return Some(f);
            }
        },
    };
    let g = ini(&dump);
    let empty = HashMap::new();
    let of = |group: &str, k: &str| g.get(group).unwrap_or(&empty).get(k).map(|v| v.trim_matches('\'').to_string()).filter(|v| !v.is_empty());
    let periodic = of("/", "periodic").is_some_and(|v| v == "true");
    f.by_itself = Some(periodic);
    f.state = match (of("/", "last-backup"), of("/", "last-run")) {
        (Some(t), _) => times::iso(&t).map_or(State::Unknown, State::Last),
        // it was started and never came to an end
        (None, Some(_)) => State::NeverRan,
        (None, None) if periodic => State::NeverRan,
        (None, None) => State::NotSetUp,
    };
    f.to = match of("/", "backend").as_deref() {
        Some("google" | "microsoft" | "rclone" | "remote" | "goa") => Where::Elsewhere,
        Some("drive") => Where::OtherDisk,
        Some("local") => of("local", "folder").map_or(Where::Unknown, |p| env.place(&if p.starts_with('/') { p } else { format!("~/{p}") })),
        _ => Where::Unknown,
    };
    Some(f)
}

// -------------------------------------------------------------------------------------- games

/// `path:` under `backup:` in Ludusavi's settings.
fn saves_folder(yaml: &str) -> Option<String> {
    let mut on = false;
    for l in yaml.lines() {
        if !l.starts_with([' ', '#']) && !l.trim().is_empty() {
            on = l.trim_end() == "backup:";
        } else if let Some(v) = l.strip_prefix("  path:").filter(|_| on) {
            let v = v.trim();
            let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).or(v.strip_prefix('\'').and_then(|v| v.strip_suffix('\''))).unwrap_or(v);
            return Some(v.to_string()).filter(|v| !v.is_empty());
        }
    }
    None
}

fn ludusavi(env: &Env) -> Option<Found> {
    const FLAT: &str = "com.github.mtkennerly.ludusavi";
    if !env.has(&["ludusavi"]) && !env.flat(FLAT) {
        return None;
    }
    // (it runs when the person starts it, or something else does: a timer, Steam's launch line)
    let mut f = Found { net: Net::Games, app: "ludusavi", name: "Ludusavi", state: State::NotSetUp, to: Where::Unknown, count: None, by_itself: None, desktop: "com.github.mtkennerly.ludusavi.desktop" };
    let Some(d) = env.conf("ludusavi", FLAT).into_iter().find(|d| d.join("config.yaml").exists()) else { return Some(f) };
    f.state = State::Unknown;
    let Some(to) = std::fs::read_to_string(d.join("config.yaml")).ok().and_then(|t| saves_folder(&t)) else { return Some(f) };
    f.to = env.place(&to);
    if f.to == Where::Away {
        return Some(f);
    }
    let folder = match to.strip_prefix("~/") {
        Some(r) => env.home.join(r),
        None if env.fake => env.root.join(to.trim_start_matches('/')),
        None => PathBuf::from(&to),
    };
    let Ok(games) = std::fs::read_dir(&folder) else {
        // (the folder is made with the first backup)
        f.state = if folder.exists() { State::Unknown } else { State::NeverRan };
        return Some(f);
    };
    let (mut n, mut last) = (0, None);
    for g in games.flatten().take(5000) {
        let Ok(t) = std::fs::read_to_string(g.path().join("mapping.yaml")) else { continue };
        let when = t.lines().filter_map(|l| times::iso(l.trim_start().trim_start_matches("- ").strip_prefix("when:")?.trim().trim_matches(['"', '\'']))).max();
        n += usize::from(when.is_some());
        last = last.max(when);
    }
    f.count = Some(n);
    f.state = last.map_or(State::NeverRan, State::Last);
    Some(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use std::fs;
    use std::os::unix::fs::symlink;

    const NOW: i64 = 1_798_139_455; // 2026-12-24T19:10:55Z

    struct Pc(Scratch);

    impl Pc {
        /// The home on one disk, a second one at /mnt/big, an encrypted third at /mnt/safe.
        fn new() -> Pc {
            let p = Pc(Scratch::new("net"));
            p.file("proc/self/mountinfo", "1 0 0:37 /@ / rw shared:1 - btrfs /dev/sda2 rw\n2 1 0:37 /@home /home rw - btrfs /dev/sda2 rw\n3 1 8:17 / /mnt/big rw - ext4 /dev/sdb1 rw\n4 1 8:17 / /mnt/safe rw - ext4 /dev/mapper/luks-1 rw\n5 1 8:1 / /mnt/other\\040part rw - ext4 /dev/sda1 rw\n");
            for (d, part) in [("sda", 1), ("sda", 2), ("sdb", 1)] {
                p.file(&format!("sys/devices/{d}/{d}{part}/partition"), "1");
                let _ = fs::create_dir_all(p.0.join("sys/class/block"));
                let _ = symlink(format!("../../devices/{d}"), p.0.join("sys/class/block").join(d));
                symlink(format!("../../devices/{d}/{d}{part}"), p.0.join("sys/class/block").join(format!("{d}{part}"))).unwrap();
            }
            p.file("sys/devices/dm-0/dm/name", "luks-1");
            fs::create_dir_all(p.0.join("sys/devices/dm-0/slaves")).unwrap();
            symlink("../../sdb/sdb1", p.0.join("sys/devices/dm-0/slaves/sdb1")).unwrap();
            symlink("../../devices/dm-0", p.0.join("sys/class/block/dm-0")).unwrap();
            for d in ["mnt/big/b", "mnt/safe/b", "mnt/other part/b", "home/.config"] {
                fs::create_dir_all(p.0.join(d)).unwrap();
            }
            p
        }
        fn file(&self, rel: &str, text: &str) {
            let f = self.0.join(rel);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, text).unwrap();
        }
        fn prog(&self, n: &str) {
            self.file(&format!("usr/bin/{n}"), "");
        }
        fn env(&self) -> Env {
            Env { root: self.0.to_path_buf(), home: self.0.join("home"), fake: true, now: NOW, local: |s| times::iso(&format!("{s}Z")) }
        }
        fn one(&self) -> Found {
            let mut l = read(&self.env()).list;
            assert_eq!(l.len(), 1, "{l:?}");
            l.remove(0)
        }
    }

    #[test]
    fn nothing_here_is_no_net() {
        let pc = Pc::new();
        let r = read(&pc.env());
        assert!(r.list.is_empty() && r.btrfs);
        assert_eq!(holds(&r.list, Net::Files, NOW), Holds::No);
    }

    #[test]
    fn only_another_drive_on_usb_is_named() {
        let pc = Pc::new();
        for (n, dir, size) in [("8:2", "sda/sda2", "500000000"), ("8:17", "sdb/sdb1", "1250000000"), ("8:18", "sdb/sdb2", "2000000")] {
            pc.file(&format!("sys/devices/{dir}/size"), size);
            fs::create_dir_all(pc.0.join("sys/dev/block")).unwrap();
            symlink(format!("../../devices/{dir}"), pc.0.join("sys/dev/block").join(n)).unwrap();
            pc.file(&format!("run/udev/data/b{n}"), "S:disk/by-uuid/1\nE:ID_BUS=usb\nE:ID_MODEL=Portable_SSD\nE:ID_FS_USAGE=filesystem\n");
        }
        assert_eq!(drives(&pc.env()), [Drive { name: "Portable SSD".into(), bytes: 640_000_000_000 }]);
        pc.file("run/udev/data/b8:17", "E:ID_BUS=ata\nE:ID_FS_USAGE=filesystem\n");
        assert!(drives(&pc.env()).is_empty());
    }

    #[test]
    fn which_disk() {
        let pc = Pc::new();
        let e = pc.env();
        for (p, w) in [
            ("/home/not made yet", Where::SameDisk),
            ("/mnt/gone/b", Where::Away),
            ("/home/.config", Where::SameDisk),
            ("~/.config", Where::SameDisk),
            ("file:///mnt/big/b", Where::OtherDisk),
            ("/mnt/safe/b", Where::OtherDisk),
            // another part of the same disk dies with it
            ("/mnt/other part/b", Where::SameDisk),
            ("/run/media/me/stick/b", Where::Away),
            ("ssh://me@host/./b", Where::Elsewhere),
            ("me@host:b", Where::Elsewhere),
            ("smb://nas/b", Where::Elsewhere),
            ("", Where::Unknown),
        ] {
            assert_eq!(e.place(p), w, "{p}");
        }
    }

    #[test]
    fn snapper_from_its_list_or_the_boot_menu() {
        let pc = Pc::new();
        pc.prog("snapper");
        assert_eq!(pc.one().state, State::NotSetUp);
        pc.file("etc/snapper/configs/root", "TIMELINE_CREATE=\"yes\"\n");
        let f = pc.one();
        assert_eq!((f.state.clone(), f.by_itself, f.holds(NOW)), (State::Unknown, Some(false), Holds::Unknown), "not readable is not known, not fine");
        pc.file("boot/grub/grub-btrfs.cfg", "submenu '| 2026-12-23 10:00:00 | @/.snapshots/2/snapshot | pre | pacman |' {\n  submenu '| 2027-01-01 10:00:00 | inner |' { echo }\n}\nsubmenu '| 2026-12-20 10:00:00 | @/.snapshots/1/snapshot | pre | x |' {\n");
        let f = pc.one();
        assert_eq!((f.state.clone(), f.count, f.holds(NOW)), (State::Last(1_798_020_000), None, Holds::Yes));
        fs::remove_file(pc.0.join("boot/grub/grub-btrfs.cfg")).unwrap();
        pc.file("boot/limine.conf", "/+CachyOS\n  //linux-cachyos 2020-01-01 10:00:00\n  //Snapshots\n    ///12 \u{2502} 2026-12-22 10:00:00\n      ////linux\n    ///11 \u{2502} 2026-12-21 10:00:00\n/Windows 2027-01-01 10:00:00\n");
        assert_eq!(pc.one().state, State::Last(1_797_933_600));
        // the person may see the list itself; `0` is the running system
        pc.file("usr/share/libalpm/hooks/zz-snap-pac-post.hook", "");
        pc.file("snapper.csv", "number,date\n0,\n1,2026-12-01 10:00:00\n2,2026-12-02 10:00:00\n");
        let f = pc.one();
        assert_eq!((f.count, f.by_itself, f.holds(NOW)), (Some(2), Some(true), Holds::Weak), "three weeks old");
        pc.file("snapper.csv", "number,date\n0,\n");
        assert_eq!((pc.one().state, pc.one().holds(NOW)), (State::NeverRan, Holds::No));
    }

    #[test]
    fn timeshift_does_not_say_when() {
        let pc = Pc::new();
        pc.prog("timeshift");
        assert_eq!(pc.one().state, State::NotSetUp);
        pc.file("etc/timeshift/timeshift.json", "{\"backup_device_uuid\":\"\",\"do_first_run\":\"true\"}");
        assert_eq!(pc.one().state, State::NotSetUp);
        pc.file("etc/timeshift/timeshift.json", "{\"backup_device_uuid\":\"a\",\"do_first_run\":\"false\",\"btrfs_mode\":\"true\",\"schedule_daily\":\"true\",\"snapshot_count\":\"4\"}");
        let f = pc.one();
        assert_eq!((f.state.clone(), f.count, f.by_itself, f.holds(NOW)), (State::Unknown, Some(4), Some(true), Holds::Unknown));
        pc.file("etc/timeshift/timeshift.json", "{ broken");
        assert_eq!(pc.one().state, State::Unknown);
    }

    #[test]
    fn kup_plans() {
        let pc = Pc::new();
        pc.prog("kup-daemon");
        assert_eq!(pc.one().state, State::NotSetUp);
        let conf = |main: &str, plans: &str| pc.file("home/.config/kuprc", &format!("[Kup settings]\n{main}\n\n{plans}"));
        conf("Backups enabled=true\nNumber of backups=1", "[Plan/1]\nDescription=x\n");
        assert_eq!((pc.one().state, pc.one().to), (State::NeverRan, Where::OtherDisk));
        let to = "Destination type=0\nFilesystem destination path[$e]=file:///mnt/big/b\n";
        conf("Backups enabled=true\nNumber of backups=1", &format!("[Plan/1]\n{to}Last complete backup=2026,12,23,7,54,13.5,UTC\n"));
        let f = pc.one();
        assert_eq!((f.state.clone(), f.to, f.by_itself, f.holds(NOW)), (State::Last(1_798_012_453), Where::OtherDisk, Some(true), Holds::Yes));
        // on the same disk it does not help when the disk dies
        conf("Backups enabled=true\nNumber of backups=1", "[Plan/1]\nDestination type=0\nFilesystem destination path=file:///home/.config\nLast complete backup=2026,12,23,7,54,13\n");
        assert_eq!((pc.one().to, pc.one().holds(NOW)), (Where::SameDisk, Holds::Weak));
        // one plan that works does not hide one that never ran; switched off; a form not known
        conf("Backups enabled=true\nNumber of backups=2", &format!("[Plan/1]\n{to}Last complete backup=2026,12,23,7,54,13,UTC\n[Plan/2]\nSchedule type=0\n"));
        assert_eq!((pc.one().state, pc.one().by_itself), (State::NeverRan, Some(false)));
        conf("Backups enabled=false\nNumber of backups=1", &format!("[Plan/1]\n{to}Last complete backup=2026,12,23,7,54,13,UTC\n"));
        assert_eq!(pc.one().state, State::Off(Some(1_798_012_453)));
        conf("Backups enabled=true\nNumber of backups=1", &format!("[Plan/1]\n{to}Last complete backup=last Tuesday\n"));
        assert_eq!(pc.one().holds(NOW), Holds::Unknown);
    }

    #[test]
    fn pika_history() {
        let pc = Pc::new();
        fs::create_dir_all(pc.0.join("var/lib/flatpak/app/org.gnome.World.PikaBackup")).unwrap();
        assert_eq!(pc.one().state, State::NotSetUp);
        let d = "home/.var/app/org.gnome.World.PikaBackup/config/pika-backup";
        pc.file(&format!("{d}/backup.json"), r#"[{"id":"a","repo":{"type":"Local","path":"b","mount_path":"/mnt/big","removable":false,"uri":"file:///mnt/big/b"},"schedule":{"enabled":true}}]"#);
        assert_eq!((pc.one().state, pc.one().to, pc.one().by_itself), (State::NeverRan, Where::OtherDisk, Some(true)));
        let run = |last: &str| pc.file(&format!("{d}/history.json"), &format!(r#"{{"a":{{"run":[{{"end":"2026-12-24T09:00:00+01:00","outcome":{last}}}],"last_completed":{{"end":"2026-12-23T08:54:13.123+01:00","outcome":{{"Completed":{{}}}}}}}}}}"#));
        run(r#"{"Completed":{"stats":{}}}"#);
        assert_eq!((pc.one().state, pc.one().holds(NOW)), (State::Last(1_798_012_453), Holds::Yes));
        run(r#"{"Failed":"Other"}"#);
        assert_eq!((pc.one().state, pc.one().holds(NOW)), (State::Failed(Some(1_798_012_453)), Holds::Weak));
        // (stopped by the person: the one before still counts)
        run(r#"{"Aborted":"User"}"#);
        assert_eq!(pc.one().state, State::Last(1_798_012_453));
        pc.file(&format!("{d}/history.json"), "{ broken");
        assert_eq!(pc.one().state, State::Unknown);
        pc.file(&format!("{d}/backup.json"), "{\"new\":\"form\"}");
        assert_eq!(pc.one().state, State::Unknown);
        pc.file(&format!("{d}/backup.json"), "[]");
        assert_eq!(pc.one().state, State::NotSetUp);
    }

    #[test]
    fn vorta_database() {
        if !crate::system::have("sqlite3") {
            return;
        }
        let pc = Pc::new();
        pc.prog("vorta");
        assert_eq!(pc.one().state, State::NotSetUp);
        let db = pc.0.join("home/.local/share/Vorta/settings.db");
        pc.file("home/.local/share/Vorta/settings.db", "not a database at all, only words");
        assert_eq!(pc.one().state, State::Unknown);
        fs::remove_file(&db).unwrap();
        let sql = |q: &str| assert!(std::process::Command::new("sqlite3").args(["-init", "/dev/null"]).arg(&db).arg(q).status().unwrap().success());
        sql("create table repomodel(id integer primary key, url text); create table backupprofilemodel(id integer primary key, name text, repo_id integer, schedule_mode text); create table archivemodel(id integer primary key, repo_id integer, time datetime); create table eventlogmodel(id integer primary key, subcommand text, returncode integer, repo_url text, end_time datetime); insert into backupprofilemodel values(1,'Default',null,'off');");
        assert_eq!(pc.one().state, State::NotSetUp);
        sql("insert into repomodel values(1,'/mnt/big/b'); update backupprofilemodel set repo_id=1, schedule_mode='interval';");
        assert_eq!((pc.one().state, pc.one().to, pc.one().by_itself), (State::NeverRan, Where::OtherDisk, Some(true)));
        sql("insert into archivemodel values(1,1,datetime('2026-12-23 07:54:13.000','localtime')); insert into eventlogmodel values(1,'create',0,'/mnt/big/b',null),(2,'prune',2,'/mnt/big/b',null);");
        let before = fs::read(&db).unwrap();
        assert_eq!((pc.one().state, pc.one().holds(NOW)), (State::Last(1_798_012_453), Holds::Yes));
        assert_eq!(fs::read(&db).unwrap(), before);
        assert_eq!(fs::read_dir(db.parent().unwrap()).unwrap().count(), 1, "nothing is left beside it");
        sql("insert into eventlogmodel values(3,'create',2,'/mnt/big/b',null);");
        assert_eq!(pc.one().state, State::Failed(Some(1_798_012_453)));
    }

    #[test]
    fn deja_dup_settings() {
        let pc = Pc::new();
        pc.prog("deja-dup");
        assert_eq!(pc.one().state, State::NotSetUp);
        pc.file("dejadup.dump", "[/]\nbackend='local'\nlast-backup='2026-12-23T07:54:13.123456Z'\nlast-run='2026-12-23T07:54:13Z'\nperiodic=true\n\n[local]\nfolder='/mnt/big/b'\n");
        let f = pc.one();
        assert_eq!((f.state.clone(), f.to, f.by_itself, f.holds(NOW)), (State::Last(1_798_012_453), Where::OtherDisk, Some(true), Holds::Yes));
        pc.file("dejadup.dump", "[/]\nlast-run='2026-12-23T07:54:13Z'\n");
        assert_eq!(pc.one().state, State::NeverRan);
        // the Flatpak keeps them in a file of its own
        pc.file("home/.var/app/org.gnome.DejaDup/config/glib-2.0/settings/keyfile", "[org/gnome/deja-dup]\nlast-backup='2026-12-23T07:54:13Z'\nbackend='google'\n");
        assert_eq!((pc.one().state, pc.one().to, pc.one().by_itself), (State::Last(1_798_012_453), Where::Elsewhere, Some(false)));
    }

    #[test]
    fn ludusavi_saves() {
        let pc = Pc::new();
        pc.prog("ludusavi");
        assert_eq!(pc.one().state, State::NotSetUp);
        pc.file("home/.config/ludusavi/config.yaml", "---\nmanifest:\n  enable: true\nroots:\n  - path: /wrong\n    store: steam\nbackup:\n  path: \"/mnt/big/saves\"\n  ignoredGames: []\nrestore:\n  path: /wrong\n");
        assert_eq!((pc.one().state, pc.one().holds(NOW)), (State::NeverRan, Holds::No));
        pc.file("mnt/big/saves/Hades/mapping.yaml", "---\nname: Hades\nbackups:\n  - name: \".\"\n    when: \"2026-12-23T07:54:13.123456789Z\"\n    children:\n      - name: x\n        when: \"2026-12-22T07:54:13Z\"\n");
        pc.file("mnt/big/saves/Celeste/mapping.yaml", "name: Celeste\nbackups:\n  - when: 2026-12-01T07:54:13Z\n");
        pc.file("mnt/big/saves/other/readme", "when: now");
        let f = pc.one();
        assert_eq!((f.count, f.state.clone(), f.to, f.holds(NOW)), (Some(2), State::Last(1_798_012_453), Where::OtherDisk, Holds::Yes));
        pc.file("home/.config/ludusavi/config.yaml", "backup: {path: /mnt/big/saves}\n");
        assert_eq!(pc.one().state, State::Unknown, "a way of writing it that is not known here");
        pc.file("home/.config/ludusavi/config.yaml", "backup:\n  path: /run/media/me/stick/saves\n");
        assert_eq!((pc.one().state, pc.one().to), (State::Unknown, Where::Away));
    }

    #[test]
    fn the_best_program_decides_and_old_is_weak() {
        let f = |state, to| Found { net: Net::Files, app: "x", name: "x", state, to, count: None, by_itself: None, desktop: "" };
        let l = [f(State::NotSetUp, Where::Unknown), f(State::Last(NOW - 60), Where::Elsewhere)];
        assert_eq!(holds(&l, Net::Files, NOW), Holds::Yes);
        assert_eq!(holds(&l[..1], Net::Files, NOW), Holds::No);
        assert_eq!(f(State::Last(NOW - 40 * 86_400), Where::OtherDisk).holds(NOW), Holds::Weak);
        assert_eq!(f(State::Last(NOW + 40 * 86_400), Where::OtherDisk).holds(NOW), Holds::Unknown);
    }
}
