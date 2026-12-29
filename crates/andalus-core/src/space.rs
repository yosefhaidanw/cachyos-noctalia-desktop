//! "Where did my space go?": how much the person's home and a few big known places of the system
//! hold, by kind and by folder.
//!
//! It only looks: names and sizes are read, no file is opened, and nothing here writes, moves or
//! deletes. The rules:
//!
//! - counted on one thread of its own with the lowest priority for the processor (`SCHED_IDLE`) and
//!   the disk (the idle class of `ioprio_set`), and stopped by [`Counting::stop`] or by dropping it;
//! - links are not followed, and nothing below a mount point is entered or even asked for (another
//!   disk, a network folder that hangs); subvolumes of Btrfs belong to the same disk and are counted;
//! - a file's size is the room it was given (`st_blocks`), so holes do not count; a file with several
//!   names (hard links) counts once, where it was met first;
//! - Btrfs, XFS and bcachefs can share blocks between files, and Btrfs compresses: `st_blocks` knows
//!   neither, so the sum may be more than the disk uses ([`Report::shares`]);
//! - folders that may not be read are counted and named ([`Report::closed_in`]), never left out quietly.
use crate::{data, live};
use std::collections::{BTreeMap, HashSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What a file belongs to. Every file belongs to one kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Games,
    Videos,
    Pictures,
    Downloads,
    Flatpak,
    Packages,
    Machines,
    Builds,
    Data,
    Caches,
    Trash,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 12] = [Kind::Games, Kind::Videos, Kind::Pictures, Kind::Downloads, Kind::Flatpak, Kind::Packages, Kind::Machines, Kind::Builds, Kind::Data, Kind::Caches, Kind::Trash, Kind::Other];

    pub fn id(self) -> &'static str {
        ["games", "videos", "pictures", "downloads", "flatpak", "packages", "machines", "builds", "data", "caches", "trash", "other"][self as usize]
    }

    /// A folder of such a kind keeps it for all that is in it.
    fn firm(self) -> bool {
        !matches!(self, Kind::Other)
    }
}

/// The kinds as the bar of the disk shows them: few enough that their colours stay apart, and always
/// the same ones, so that a colour keeps its meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Games,
    Media,
    Files,
    Apps,
    Temporary,
}

impl Family {
    pub const ALL: [Family; 5] = [Family::Games, Family::Media, Family::Files, Family::Apps, Family::Temporary];

    pub fn id(self) -> &'static str {
        ["games", "media", "files", "apps", "temporary"][self as usize]
    }

    pub fn kinds(self) -> impl Iterator<Item = Kind> {
        Kind::ALL.into_iter().filter(move |k| k.family() == self)
    }
}

impl Kind {
    pub fn family(self) -> Family {
        match self {
            Kind::Games => Family::Games,
            Kind::Videos | Kind::Pictures => Family::Media,
            Kind::Downloads | Kind::Other => Family::Files,
            Kind::Flatpak | Kind::Machines | Kind::Builds | Kind::Data => Family::Apps,
            Kind::Packages | Kind::Caches | Kind::Trash => Family::Temporary,
        }
    }
}

/// The pieces of the disk's bar as shares of the whole disk: the five families, then what is used but
/// was not counted. Where files share their data (btrfs), the count can be more than the disk uses:
/// then the families share what is used, by their size, and nothing is left over.
pub fn pieces(families: [u64; 5], size: u64, used: u64) -> [f64; 6] {
    let mut out = [0.0; 6];
    if size == 0 {
        return out;
    }
    let (sum, used) = (families.iter().sum::<u64>() as f64, used.min(size) as f64);
    let scale = if sum > used { used / sum } else { 1.0 };
    for (o, f) in out.iter_mut().zip(families) {
        *o = f as f64 * scale / size as f64;
    }
    out[5] = (used - sum * scale).max(0.0) / size as f64;
    out
}

type Bytes = [u64; Kind::ALL.len()];

/// Folders are kept by name down to this depth; what is deeper counts for the one above.
const DEEP: usize = 6;
/// … and no more than so many of them.
const MOST: usize = 40_000;
/// The places with folders that could not be read, at most.
const NAMED: usize = 500;

/// The places in the home folder whose kind is known, the more exact ones first.
const KNOWN: &[(&str, Kind)] = &[
    (".var/app/com.valvesoftware.Steam", Kind::Games),
    (".var/app/com.heroicgameslauncher.hgl", Kind::Games),
    (".var/app/net.lutris.Lutris", Kind::Games),
    (".var/app/com.usebottles.bottles", Kind::Games),
    (".var/app/org.prismlauncher.PrismLauncher", Kind::Games),
    (".local/share/Steam", Kind::Games),
    (".steam", Kind::Games),
    (".local/share/lutris", Kind::Games),
    (".local/share/bottles", Kind::Games),
    (".local/share/umu", Kind::Games),
    (".local/share/PrismLauncher", Kind::Games),
    (".config/heroic", Kind::Games),
    (".minecraft", Kind::Games),
    (".wine", Kind::Games),
    ("Games", Kind::Games),
    (".var", Kind::Flatpak),
    (".local/share/flatpak", Kind::Flatpak),
    (".cache/paru", Kind::Packages),
    (".cache/yay", Kind::Packages),
    (".local/share/containers", Kind::Machines),
    (".local/share/docker", Kind::Machines),
    (".local/share/libvirt", Kind::Machines),
    (".local/share/gnome-boxes", Kind::Machines),
    ("VirtualBox VMs", Kind::Machines),
    (".cargo", Kind::Builds),
    (".rustup", Kind::Builds),
    (".gradle", Kind::Builds),
    (".m2", Kind::Builds),
    (".npm", Kind::Builds),
    ("go/pkg", Kind::Builds),
    (".cache/ccache", Kind::Builds),
    (".cache/sccache", Kind::Builds),
    (".cache/go-build", Kind::Builds),
    (".cache/pip", Kind::Builds),
    (".cache/uv", Kind::Builds),
    (".local/share/Trash", Kind::Trash),
    (".cache", Kind::Caches),
];

/// The big places outside the home folder.
const SYSTEM: &[(&str, Kind)] = &[
    ("var/cache/pacman/pkg", Kind::Packages),
    ("var/lib/flatpak", Kind::Flatpak),
    ("var/lib/docker", Kind::Machines),
    ("var/lib/containers", Kind::Machines),
    ("var/lib/libvirt/images", Kind::Machines),
];

/// Folders of older states of the disk. What is in them is mostly shared with the files of today, so
/// a sum would count the same data once more for each: they are named, not counted.
const SNAPSHOTS: &str = ".snapshots";

/// The sum of the packages' sizes in pacman's own list.
fn installed(root: &Path) -> Option<u64> {
    let list = std::fs::read_dir(root.join("var/lib/pacman/local")).ok()?;
    let one = |p: PathBuf| {
        let t = std::fs::read_to_string(p.join("desc")).ok()?;
        let mut l = t.lines().skip_while(|l| *l != "%SIZE%");
        l.nth(1)?.trim().parse::<u64>().ok()
    };
    Some(list.flatten().filter_map(|e| one(e.path())).sum::<u64>()).filter(|n| *n > 0)
}

/// Whose files a name's ending says these are, where the folder says nothing.
fn by_ending(name: &[u8]) -> Kind {
    let Some(dot) = name.iter().rposition(|b| *b == b'.').filter(|d| *d > 0) else { return Kind::Other };
    match name[dot + 1..].to_ascii_lowercase().as_slice() {
        b"mp4" | b"mkv" | b"webm" | b"avi" | b"mov" | b"m4v" | b"wmv" | b"mpg" | b"mpeg" | b"flv" | b"m2ts" => Kind::Videos,
        b"jpg" | b"jpeg" | b"png" | b"gif" | b"webp" | b"heic" | b"avif" | b"jxl" | b"tif" | b"tiff" | b"bmp" | b"svg" | b"cr2" | b"cr3" | b"nef" | b"arw" | b"dng" | b"xcf" | b"psd" | b"kra" => Kind::Pictures,
        b"mp3" | b"flac" | b"ogg" | b"opus" | b"m4a" | b"wav" | b"aac" | b"wma" => Kind::Pictures,
        b"qcow2" | b"vdi" | b"vmdk" | b"vhd" | b"vhdx" => Kind::Machines,
        _ => Kind::Other,
    }
}

/// A folder in the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub home: PathBuf,
    /// everything that was counted
    pub bytes: u64,
    pub files: u64,
    /// by kind, in the order of [`Kind::ALL`], and the folder that holds most of it
    pub kinds: Vec<(Kind, u64, Option<PathBuf>)>,
    /// the largest folders, none inside another
    pub folders: Vec<Folder>,
    /// so many folders may not be read
    pub closed: u64,
    /// which: a folder alone by its own name (1), several in one place by that place
    pub closed_in: Vec<(PathBuf, u64)>,
    /// the big places of the system that only root may look into
    pub system_closed: Vec<PathBuf>,
    /// folders with older states of the disk: there, not counted
    pub snapshots: Vec<PathBuf>,
    /// other disks and network folders in the home folder: not entered
    pub mounts: Vec<PathBuf>,
    /// this disk can share blocks between files: the sum may be more than it uses
    pub shares: bool,
    /// (size, used) of the disk with the home folder
    pub disk: Option<(u64, u64)>,
    /// what pacman's packages take, where they are on that disk: written down by pacman, not counted
    pub programs: Option<u64>,
    pub took: Duration,
    /// seconds since 1970
    pub at: u64,
}

/// What is known while it counts.
#[derive(Debug, Default)]
struct State {
    stop: AtomicBool,
    files: AtomicU64,
    bytes: AtomicU64,
    kinds: [AtomicU64; Kind::ALL.len()],
    /// None: it still counts
    end: Mutex<Option<End>>,
}

#[derive(Debug, Clone)]
pub enum End {
    Done(Arc<Report>),
    Stopped,
    /// the home folder cannot be read
    Failed(String),
}

/// A count that runs; it stops when this is dropped.
#[derive(Debug)]
pub struct Counting(Arc<State>);

impl Counting {
    pub fn stop(&self) {
        self.0.stop.store(true, Relaxed);
    }

    /// (files, bytes) so far.
    pub fn so_far(&self) -> (u64, u64) {
        (self.0.files.load(Relaxed), self.0.bytes.load(Relaxed))
    }

    pub fn kind(&self, k: Kind) -> u64 {
        self.0.kinds[k as usize].load(Relaxed)
    }

    pub fn end(&self) -> Option<End> {
        self.0.end.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for Counting {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The last whole count of this program's run, so that coming back to the page does not lose it.
static LAST: Mutex<Option<Arc<Report>>> = Mutex::new(None);

pub fn last() -> Option<Arc<Report>> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Can the disk under `home` share blocks between files?
pub fn shares(root: &Path, home: &Path) -> bool {
    let all = live::mount_points(root);
    all.iter().filter(|(p, _)| home.starts_with(p)).max_by_key(|(p, _)| p.as_os_str().len()).is_some_and(|(_, fs)| ["btrfs", "xfs", "bcachefs"].contains(&fs.as_str()))
}

/// Do snapshots hold what lies at `path`, so that deleting it frees nothing yet? Btrfs only: a
/// snapshot is of one subvolume (its first folder has the number 256), and snapper keeps them in it.
/// The packages' cache is often a subvolume of its own, without any.
pub fn in_snapshots(root: &Path, path: &Path) -> bool {
    let all = live::mount_points(root);
    let btrfs = all.iter().filter(|(p, _)| path.starts_with(p)).max_by_key(|(p, _)| p.as_os_str().len()).is_some_and(|(_, fs)| fs == "btrfs");
    let top = |p: &&Path| std::fs::metadata(p).is_ok_and(|m| m.ino() == 256);
    btrfs && path.ancestors().find(top).is_some_and(|p| has_snapshots(&p.join(SNAPSHOTS)))
}

/// (one that only the administrator can open is there for a reason)
fn has_snapshots(d: &Path) -> bool {
    match std::fs::read_dir(d) {
        Ok(r) => r.flatten().any(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit())),
        Err(e) => e.kind() == std::io::ErrorKind::PermissionDenied,
    }
}

/// Begin to count the home folder and the known places of the system.
pub fn start() -> Counting {
    start_in(data::home(), live::root())
}

pub fn start_in(home: PathBuf, root: PathBuf) -> Counting {
    let s = Arc::new(State::default());
    let t = s.clone();
    let run = move || {
        gently();
        let end = Walk::new(&t, home, root).run();
        if let End::Done(r) = &end {
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(r.clone());
        }
        *t.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(end);
    };
    if let Err(e) = std::thread::Builder::new().name("space".into()).spawn(run) {
        *s.end.lock().unwrap_or_else(|e| e.into_inner()) = Some(End::Failed(e.to_string()));
    }
    Counting(s)
}

/// This thread gets the processor and the disk only when nobody else wants them. (On Linux each of
/// these calls is for the calling thread alone; one that fails leaves the thread as it was.)
fn gently() {
    use std::ffi::{c_int, c_long};
    extern "C" {
        fn setpriority(which: c_int, who: u32, prio: c_int) -> c_int;
        fn sched_setscheduler(pid: c_int, policy: c_int, param: *const c_int) -> c_int;
        fn syscall(number: c_long, ...) -> c_long;
    }
    const PRIO_PROCESS: c_int = 0;
    const SCHED_IDLE: c_int = 5;
    // ioprio.h: IOPRIO_WHO_PROCESS, and the idle class (3) in the top three bits
    const WHO_PROCESS: c_long = 1;
    const IDLE_CLASS: c_long = 3 << 13;
    // (linux/sched/types.h: struct sched_param is one int, 0 for this policy)
    let param: c_int = 0;
    // SAFETY: plain numbers, and a pointer to an int that lives through the call.
    unsafe {
        setpriority(PRIO_PROCESS, 0, 19);
        sched_setscheduler(0, SCHED_IDLE, &param);
        #[cfg(target_arch = "x86_64")]
        syscall(251, WHO_PROCESS, 0 as c_long, IDLE_CLASS);
        #[cfg(target_arch = "aarch64")]
        syscall(30, WHO_PROCESS, 0 as c_long, IDLE_CLASS);
    }
}

/// A folder kept by name.
struct Node {
    up: usize,
    path: PathBuf,
    /// what lies in it and in the folders that are not kept; with its kept ones after [`Walk::add_up`]
    bytes: Bytes,
}

impl Node {
    fn sum(&self) -> u64 {
        self.bytes.iter().sum()
    }
}

struct Walk<'a> {
    s: &'a State,
    home: PathBuf,
    root: PathBuf,
    known: BTreeMap<PathBuf, Kind>,
    mounts: HashSet<PathBuf>,
    nodes: Vec<Node>,
    /// files with several names that were met
    met: HashSet<(u64, u64)>,
    /// folders that may not be read, by the folder they are in: the first of them, and how many
    shut: BTreeMap<PathBuf, (PathBuf, u64)>,
    r: Report,
}

/// A folder that waits: where, its kind, the node its bytes go to, how deep it is.
type Waits = (PathBuf, Kind, usize, usize);

const TOP: usize = usize::MAX;

impl<'a> Walk<'a> {
    fn new(s: &'a State, home: PathBuf, root: PathBuf) -> Walk<'a> {
        let mut known: BTreeMap<PathBuf, Kind> = KNOWN.iter().rev().map(|(p, k)| (home.join(p), *k)).collect();
        for (key, usual, k) in [("DOWNLOAD", "Downloads", Kind::Downloads), ("VIDEOS", "Videos", Kind::Videos), ("PICTURES", "Pictures", Kind::Pictures), ("MUSIC", "Music", Kind::Pictures)] {
            // (one that is switched off is the home folder itself)
            let p = user_dir(&home, key).unwrap_or_else(|| home.join(usual));
            if p != home {
                known.entry(p).or_insert(k);
            }
        }
        let r = Report { home: home.clone(), ..Report::default() };
        Walk { s, home, root, known, mounts: HashSet::new(), nodes: vec![], met: HashSet::new(), shut: BTreeMap::new(), r }
    }

    fn run(mut self) -> End {
        let began = Instant::now();
        let mounts = live::mount_points(&self.root);
        self.r.shares = shares(&self.root, &self.home);
        self.mounts = mounts.into_iter().map(|(p, _)| p).filter(|p| *p != self.home).collect();
        if let Err(e) = std::fs::read_dir(&self.home) {
            return End::Failed(format!("{}: {e}", self.home.display()));
        }
        let mut starts = vec![(self.home.clone(), Kind::Other)];
        starts.extend(SYSTEM.iter().map(|(p, k)| (self.root.join(p), *k)));
        for (i, (p, k)) in starts.into_iter().enumerate() {
            // (a link in such a place leads somewhere that is counted there, or is another disk's)
            if i > 0 && (p.starts_with(&self.home) || !p.symlink_metadata().is_ok_and(|m| m.is_dir())) {
                continue;
            }
            if i > 0 && std::fs::read_dir(&p).is_err() {
                self.r.system_closed.push(p);
                continue;
            }
            if !self.tree(p, k) {
                return End::Stopped;
            }
        }
        let old = self.root.join(SNAPSHOTS);
        if old.is_dir() {
            self.r.snapshots.push(old);
        }
        self.add_up();
        self.r.closed_in = std::mem::take(&mut self.shut).into_iter().map(|(up, (first, n))| (if n == 1 { first } else { up }, n)).collect();
        self.r.closed_in.sort_by_key(|c| std::cmp::Reverse(c.1));
        self.r.disk = live::disk_of(&self.root, &self.home);
        // (the same size and use: the same disk, whatever subvolume)
        self.r.programs = installed(&self.root).filter(|_| self.r.disk.is_some() && live::disk_of(&self.root, &self.root) == self.r.disk);
        self.r.took = began.elapsed();
        self.r.at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        End::Done(Arc::new(self.r))
    }

    fn closed(&mut self, p: &Path) {
        self.r.closed += 1;
        let up = p.parent().unwrap_or(p);
        if self.shut.len() < NAMED || self.shut.contains_key(up) {
            self.shut.entry(up.to_path_buf()).or_insert_with(|| (p.to_path_buf(), 0)).1 += 1;
        }
    }

    fn count(&mut self, node: usize, k: Kind, m: &std::fs::Metadata) {
        if !m.is_dir() && m.nlink() > 1 && !self.met.insert((m.dev(), m.ino())) {
            return;
        }
        let b = m.blocks() * 512;
        self.nodes[node].bytes[k as usize] += b;
        self.s.kinds[k as usize].fetch_add(b, Relaxed);
        self.s.bytes.fetch_add(b, Relaxed);
        self.s.files.fetch_add(u64::from(!m.is_dir()), Relaxed);
    }

    /// Count a folder with all that is in it; false: it was told to stop.
    fn tree(&mut self, top: PathBuf, kind: Kind) -> bool {
        self.nodes.push(Node { up: TOP, path: top.clone(), bytes: Bytes::default() });
        let mut waits: Vec<Waits> = vec![(top, kind, self.nodes.len() - 1, 0)];
        let mut subs: Vec<(PathBuf, std::fs::Metadata)> = vec![];
        // (tests and pictures of a count that runs)
        let slow = std::env::var("ANDALUS_SPACE_SLOW").ok().and_then(|v| v.parse().ok()).map(Duration::from_millis);
        while let Some((dir, mut kind, node, depth)) = waits.pop() {
            if self.s.stop.load(Relaxed) {
                return false;
            }
            slow.into_iter().for_each(std::thread::sleep);
            let list = match std::fs::read_dir(&dir) {
                Ok(l) => l,
                // (gone since it was seen: nothing to say)
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    self.closed(&dir);
                    continue;
                }
            };
            // programs mark what they can make again (bford.info/cachedir); in ~/.cache that says nothing new
            if kind == Kind::Other && dir.join("CACHEDIR.TAG").symlink_metadata().is_ok_and(|m| m.is_file()) {
                kind = Kind::Builds;
            }
            let hidden = dir.strip_prefix(&self.home).is_ok_and(|r| r.as_os_str().as_encoded_bytes().first() == Some(&b'.'));
            for (n, e) in list.enumerate() {
                if n % 512 == 511 && self.s.stop.load(Relaxed) {
                    return false;
                }
                let Ok(e) = e else {
                    self.closed(&dir);
                    break;
                };
                let folder = e.file_type().is_ok_and(|t| t.is_dir());
                // before anything is asked of it: a network folder may never answer
                if folder && !self.mounts.is_empty() && self.mounts.contains(&e.path()) {
                    self.r.mounts.push(e.path());
                    continue;
                }
                if folder && e.file_name() == SNAPSHOTS {
                    self.r.snapshots.push(e.path());
                    continue;
                }
                let Ok(m) = e.metadata() else { continue };
                if folder {
                    subs.push((e.path(), m));
                    continue;
                }
                let k = if kind != Kind::Other {
                    kind
                } else if hidden {
                    Kind::Data
                } else {
                    // (hidden files at the top of the home folder are programs' too)
                    let name = e.file_name();
                    if depth == 0 && name.as_encoded_bytes().starts_with(b".") { Kind::Data } else { by_ending(name.as_encoded_bytes()) }
                };
                self.count(node, k, &m);
            }
            for (path, m) in subs.drain(..) {
                let name = path.file_name().unwrap_or_default();
                let k = match self.known.get(&path) {
                    Some(k) => *k,
                    None if kind.firm() => kind,
                    None if name == "steamapps" => Kind::Games,
                    None if name == "node_modules" => Kind::Builds,
                    None => Kind::Other,
                };
                let to = if depth < DEEP && self.nodes.len() < MOST {
                    self.nodes.push(Node { up: node, path: path.clone(), bytes: Bytes::default() });
                    self.nodes.len() - 1
                } else {
                    node
                };
                // (its own list of names takes room as well)
                let own = if k == Kind::Other && (hidden || depth == 0 && name.as_encoded_bytes().starts_with(b".")) { Kind::Data } else { k };
                self.count(to, own, &m);
                waits.push((path, k, to, depth + 1));
            }
        }
        true
    }

    /// Every folder with what is in the ones below it, then the answers.
    fn add_up(&mut self) {
        let mut below: Vec<Vec<usize>> = vec![vec![]; self.nodes.len()];
        // (a folder always comes after the one it is in)
        for i in (0..self.nodes.len()).rev() {
            let up = self.nodes[i].up;
            if up != TOP {
                let b = self.nodes[i].bytes;
                self.nodes[up].bytes.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                below[up].push(i);
            }
        }
        let tops: Vec<usize> = (0..self.nodes.len()).filter(|i| self.nodes[*i].up == TOP).collect();
        self.r.bytes = tops.iter().map(|i| self.nodes[*i].sum()).sum();
        self.r.files = self.s.files.load(Relaxed);
        for k in Kind::ALL {
            let of = |i: usize| self.nodes[i].bytes[k as usize];
            let all: u64 = tops.iter().map(|i| of(*i)).sum();
            // where most of it is: down as long as one folder holds more than the half
            let mut at = tops.iter().copied().max_by_key(|i| of(*i)).filter(|i| of(*i) > 0);
            while let Some(next) = at.and_then(|a| below[a].iter().copied().max_by_key(|i| of(*i))).filter(|i| of(*i) * 2 > all) {
                at = Some(next);
            }
            self.r.kinds.push((k, all, at.map(|a| self.nodes[a].path.clone())));
        }
        // the largest folders: below the tops, each opened as long as one in it holds nearly all
        let mut v: Vec<usize> = tops.iter().flat_map(|t| if *t == tops[0] { below[*t].clone() } else { vec![*t] }).collect();
        let open = |mut i: usize| {
            while let Some(n) = below[i].iter().copied().find(|n| self.nodes[*n].sum() * 10 >= self.nodes[i].sum() * 8 && self.nodes[*n].sum() > 0) {
                i = n;
            }
            i
        };
        v.iter_mut().for_each(|i| *i = open(*i));
        // one that holds a large part of everything says little: what is in it is said instead
        for _ in 0..FOLDERS {
            v.sort_by_key(|i| std::cmp::Reverse(self.nodes[*i].sum()));
            let Some(at) = v.iter().take(FOLDERS).position(|i| {
                let whole = self.nodes[*i].sum();
                let first = below[*i].iter().map(|n| self.nodes[*n].sum()).max().unwrap_or(0);
                whole * 4 > self.r.bytes && first * 4 >= whole
            }) else { break };
            let i = v.remove(at);
            v.extend(below[i].iter().map(|n| open(*n)));
        }
        v.sort_by_key(|i| (std::cmp::Reverse(self.nodes[*i].sum()), self.nodes[*i].path.clone()));
        self.r.folders = v.iter().take(FOLDERS).filter(|i| self.nodes[**i].sum() > 0).map(|i| Folder { path: self.nodes[*i].path.clone(), bytes: self.nodes[*i].sum() }).collect();
    }
}

/// So many of the largest folders.
const FOLDERS: usize = 10;

/// `XDG_<key>_DIR` of user-dirs.dirs; the file is a line of shell for each.
fn user_dir(home: &Path, key: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).ok()?;
    let v = text.lines().find_map(|l| l.trim().strip_prefix(&format!("XDG_{key}_DIR="))).map(|v| v.trim_matches('"').to_string())?;
    let p = match v.strip_prefix("$HOME") {
        Some(r) => home.join(r.trim_matches('/')),
        None => PathBuf::from(v),
    };
    p.is_absolute().then(|| p.components().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_family_and_the_bar_fits_the_disk() {
        assert_eq!(Family::ALL.iter().flat_map(|f| f.kinds()).count(), Kind::ALL.len());
        assert!(Family::ALL.iter().all(|f| f.kinds().next().is_some()));
        let p = pieces([200, 40, 100, 100, 10], 1000, 500);
        assert_eq!(p.map(|x| (x * 1000.0).round()), [200.0, 40.0, 100.0, 100.0, 10.0, 50.0]);
        // copies that share their data: never more than is used
        let p = pieces([800, 200, 0, 0, 0], 1000, 500);
        assert_eq!(p.map(|x| (x * 1000.0).round()), [400.0, 100.0, 0.0, 0.0, 0.0, 0.0]);
        // nothing counted yet, and no disk
        assert_eq!(pieces([0; 5], 1000, 500), [0.0, 0.0, 0.0, 0.0, 0.0, 0.5]);
        assert_eq!(pieces([1; 5], 0, 0), [0.0; 6]);
    }
    use crate::scratch::Scratch;
    use std::os::unix::fs::{symlink, PermissionsExt};

    const MB: usize = 1 << 20;

    fn put(p: PathBuf, bytes: usize) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        // (not zeros: a disk that compresses would keep nothing of them)
        let mut x = 1u32;
        let body: Vec<u8> = (0..bytes).map(|_| { x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (x >> 24) as u8 }).collect();
        std::fs::write(p, body).unwrap();
    }

    fn wait(c: &Counting) -> End {
        loop {
            if let Some(e) = c.end() {
                return e;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn done(home: &Path, root: &Path) -> Arc<Report> {
        match wait(&start_in(home.into(), root.into())) {
            End::Done(r) => r,
            e => panic!("{e:?}"),
        }
    }

    #[test]
    fn every_file_once_and_under_its_kind() {
        let pc = Scratch::new("space");
        let h = pc.join("home/x");
        let at = |p: &str| h.join(p);
        put(at(".local/share/Steam/steamapps/common/Big Game/data.pak"), 6 * MB);
        put(at("Projects/lib/steamapps/common/Other/x.mkv"), MB);
        put(at("Videos/trip.mkv"), 2 * MB);
        put(at("Documents/talk.MP4"), MB);
        put(at("Bilder/a.jpg"), MB);
        put(at("Music/a.flac"), MB);
        put(at("Downloads/film.mkv"), 2 * MB);
        put(at(".var/app/org.x.Y/data/a"), MB);
        put(at(".var/app/com.valvesoftware.Steam/a"), MB);
        put(at(".cache/yay/a.zst"), MB);
        put(at(".cache/other/a"), MB);
        put(at("Code/app/target/debug/a"), MB);
        put(at("Code/app/target/CACHEDIR.TAG"), 40);
        put(at("Code/web/node_modules/x/a.png"), MB);
        put(at("VMs/disk.qcow2"), MB);
        put(at(".config/thing/a.png"), MB);
        put(at(".local/share/Trash/files/a.mkv"), MB);
        put(at("Documents/letter.odt"), MB);
        put(at(".config/user-dirs.dirs"), 0);
        std::fs::write(at(".config/user-dirs.dirs"), "# x\nXDG_PICTURES_DIR=\"$HOME/Bilder\"\nXDG_VIDEOS_DIR=\"$HOME/\"\n").unwrap();
        put(pc.join("var/cache/pacman/pkg/a.pkg.tar.zst"), 2 * MB);
        // a second name for a file, a link to a folder, a link in a circle, a hole
        std::fs::hard_link(at("Videos/trip.mkv"), at("Documents/again.mkv")).unwrap();
        symlink(pc.join("var"), at("Documents/var")).unwrap();
        symlink("..", at("Documents/up")).unwrap();
        std::fs::File::create(at("Documents/hole.img")).unwrap().set_len(1 << 33).unwrap();
        // another disk, a snapshot, and folders of others
        put(at("Mounted disk/a.mkv"), MB);
        put(at(".snapshots/1/snapshot/a.mkv"), MB);
        put(at("Private/a"), MB);
        put(pc.join("var/lib/docker/a"), MB);
        put(pc.join("proc/self/mountinfo"), 0);
        std::fs::write(pc.join("proc/self/mountinfo"), format!("1 1 0:37 / / rw - btrfs /dev/a rw\n2 1 0:99 / {}/Mounted\\040disk rw - nfs4 host:/x rw\n", h.display())).unwrap();
        std::fs::write(pc.join("df"), "head\n1000 600 400 /\n").unwrap();
        for (n, size) in [("a-1", 300), ("b-2", 200)] {
            put(pc.join(format!("var/lib/pacman/local/{n}/desc")), 0);
            std::fs::write(pc.join(format!("var/lib/pacman/local/{n}/desc")), format!("%NAME%\nx\n\n%SIZE%\n{size}\n\n%DEPENDS%\n7\n")).unwrap();
        }
        let shut = [at("Private"), pc.join("var/lib/docker")];
        shut.iter().for_each(|p| std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o000)).unwrap());

        let r = done(&h, &pc);
        shut.iter().for_each(|p| std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap());
        let mb = |k: Kind| r.kinds[k as usize].1 / MB as u64;
        assert_eq!(Kind::ALL.map(mb), [8, 3, 2, 2, 1, 3, 1, 2, 1, 1, 1, 1], "{:?}", r.kinds);
        assert_eq!(r.kinds.iter().map(|k| k.1).sum::<u64>(), r.bytes);
        assert_eq!(r.kinds[Kind::Games as usize].2, Some(at(".local/share/Steam/steamapps/common/Big Game")));
        assert_eq!(r.kinds[Kind::Packages as usize].2, Some(pc.join("var/cache/pacman/pkg")));
        assert_eq!((r.closed, r.closed_in.clone()), (1, vec![(at("Private"), 1)]));
        assert_eq!(r.system_closed, [pc.join("var/lib/docker")]);
        assert_eq!((r.mounts.clone(), r.snapshots.clone()), (vec![at("Mounted disk")], vec![at(".snapshots")]));
        assert!(r.shares);
        assert_eq!((r.disk, r.programs), (Some((1000, 600)), Some(500)));
        // none of the largest folders is inside another
        assert_eq!(r.folders[0].path, at(".local/share/Steam/steamapps/common/Big Game"));
        for a in &r.folders {
            assert!(!r.folders.iter().any(|b| a.path != b.path && a.path.starts_with(&b.path)), "{a:?}");
        }
        assert!(last().is_some());
    }

    #[test]
    fn snapshots_are_numbered_folders() {
        let pc = Scratch::new("space-held");
        let d = pc.join(".snapshots");
        assert!(!has_snapshots(&d));
        std::fs::create_dir_all(&d).unwrap();
        assert!(!has_snapshots(&d), "set up, none taken yet");
        std::fs::create_dir_all(d.join("12/snapshot")).unwrap();
        assert!(has_snapshots(&d));
    }

    #[test]
    fn it_stops_and_says_when_there_is_nothing_to_read() {
        let pc = Scratch::new("space-stop");
        (0..300).for_each(|i| put(pc.join(format!("h/{i}/a")), 1));
        let s = State::default();
        s.stop.store(true, Relaxed);
        assert!(matches!(Walk::new(&s, pc.join("h"), pc.to_path_buf()).run(), End::Stopped));
        assert_eq!(s.files.load(Relaxed), 0);
        // and one that nobody waits for any more is told to stop
        let c = start_in(pc.join("h"), pc.to_path_buf());
        let state = c.0.clone();
        drop(c);
        assert!(state.stop.load(Relaxed));
        assert!(matches!(wait(&start_in(pc.join("none"), pc.to_path_buf())), End::Failed(_)));
    }

    /// The thread's own priorities, as the kernel tells them; this one keeps its own.
    #[test]
    fn only_its_own_thread_is_gentle() {
        let of = || std::fs::read_to_string("/proc/thread-self/stat").ok().map(|t| t.rsplit(") ").next().unwrap().split(' ').map(str::to_string).collect::<Vec<_>>()).map(|f| (f[16].clone(), f[38].clone()));
        let before = of();
        let there = std::thread::spawn(move || { gently(); of() }).join().unwrap();
        // (field 19 nice, field 41 policy: 5 is SCHED_IDLE)
        assert_eq!(there, Some(("19".into(), "5".into())));
        assert_eq!(of(), before);
    }

    /// `ANDALUS_SPACE_OF=<folder> cargo test --release … space::tests::cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn cost() {
        let home = std::env::var_os("ANDALUS_SPACE_OF").map_or_else(data::home, PathBuf::from);
        let rss = || std::fs::read_to_string("/proc/self/status").unwrap().lines().filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS")).collect::<Vec<_>>().join(" ");
        println!("before {}", rss());
        let r = done(&home, Path::new("/"));
        println!("after {}\n{} files, {} MB, {:?}, disk {:?}, closed {} {:?} {:?}, snapshots {:?}, mounts {:?}", rss(), r.files, r.bytes >> 20, r.took, r.disk, r.closed, r.closed_in, r.system_closed, r.snapshots, r.mounts);
        r.kinds.iter().for_each(|k| println!("{:10} {:8} MB {:?}", k.0.id(), k.1 >> 20, k.2));
        r.folders.iter().for_each(|f| println!("{:8} MB {}", f.bytes >> 20, f.path.display()));
    }
}
