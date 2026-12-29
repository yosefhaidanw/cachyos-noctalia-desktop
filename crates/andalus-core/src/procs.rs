//! Which apps use the computer now: processor, memory and graphics card, by *app* (as the person
//! knows it: "ELDEN RING", not `eldenring.exe`, `wineserver` and eleven helpers). Looking only reads
//! /proc and /sys: nothing is started (but NVIDIA's own tool, on NVIDIA's own driver), stored or sent.
//!
//! What the numbers mean, so that they agree with each other:
//! - **CPU** is a share of the whole processor over the time between two looks (all threads busy =
//!   100 %), as the total above the list. What the kernel and the desktop itself use is one row
//!   ("Desktop and system"), so the rows add up to the total.
//! - **GPU** per app comes from the DRM drivers' own counters (`/proc/<pid>/fdinfo`, busy
//!   nanoseconds, or cycles on Intel's xe), as nvtop reads them. The compositor's cannot be read
//!   (it runs with a capability, the kernel hides it from us): what is left of the card's load is
//!   given to the "Desktop and system" row.
//! - **Memory** is what the app has for itself (anonymous + shared memory it touched), without the
//!   program files it shares with others.
//!
//! An app is what the desktop started as one: the systemd scope or service (`app-<id>@….service`),
//! a Steam game by its number, a Wine program by its prefix; else the program's own name.
//!
//! The one thing here that acts is [`signal`]: it ends, pauses or resumes an app's processes when the
//! person asked for it (Studio's "Top apps"). A process is known by its number *and* its start, so another one
//! that got the same number is never hit; only the person's own are touched, and never the
//! desktop's parts.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The row of the desktop itself and the kernel.
pub const SYSTEM: &str = "system";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// what the app is known by between two looks
    pub key: String,
    pub name: String,
    /// an icon's name or an image file
    pub icon: String,
    /// share of the whole processor, 0..100
    pub cpu: f64,
    /// share of the graphics card, 0..100; None: the driver tells nothing about single apps
    pub gpu: Option<f64>,
    pub mem: u64,
    pub vram: u64,
    /// the same over the last seconds: what the order of the list follows
    pub cpu_avg: f64,
    pub gpu_avg: f64,
    /// its processes that can be closed or paused: the person's own, without the desktop's parts
    /// (none: nothing can be done with it here)
    pub procs: Vec<Id>,
    /// all of them are paused
    pub paused: bool,
}

/// A process: its number and when it started.
pub type Id = (u32, u64);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Top {
    pub apps: Vec<App>,
    /// the graphics card's load by its apps' own counters (Intel's drivers give no total)
    pub gpu_by_apps: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Overall,
    Cpu,
    Gpu,
    Memory,
}

impl Sort {
    pub fn from_id(s: &str) -> Sort {
        match s {
            "cpu" => Sort::Cpu,
            "gpu" => Sort::Gpu,
            "ram" => Sort::Memory,
            _ => Sort::Overall,
        }
    }
    fn of(self, a: &App, mem_total: f64) -> f64 {
        let mem = if mem_total > 0.0 { a.mem as f64 * 100.0 / mem_total } else { 0.0 };
        match self {
            // what the app strains most, as a share of the machine
            Sort::Overall => a.cpu_avg.max(a.gpu_avg).max(mem),
            Sort::Cpu => a.cpu_avg,
            Sort::Gpu => a.gpu_avg,
            Sort::Memory => mem,
        }
    }
}

/// The order of the list: the busiest first, but a row changes places only when it is clearly
/// ahead, so that the list can be read. `before` = the keys as they were shown.
pub fn order(apps: &[App], before: &[String], sort: Sort, mem_total: u64) -> Vec<App> {
    let v = |a: &App| sort.of(a, mem_total as f64);
    let place: HashMap<&str, usize> = before.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
    let mut out: Vec<App> = apps.to_vec();
    // the ones shown before keep their places at first, the others follow by value
    out.sort_by(|a, b| {
        let p = |x: &App| place.get(x.key.as_str()).copied().unwrap_or(usize::MAX);
        p(a).cmp(&p(b)).then(v(b).total_cmp(&v(a))).then(a.key.cmp(&b.key))
    });
    for i in 1..out.len() {
        let mut j = i;
        while j > 0 && v(&out[j]) > v(&out[j - 1]) * 1.12 + 0.3 {
            out.swap(j, j - 1);
            j -= 1;
        }
    }
    out
}

// ───────────────────────────── reading

fn read(p: impl AsRef<Path>) -> Option<String> {
    // (no question for the size first: the kernel's files say 0)
    let mut b = Vec::with_capacity(2048);
    fs::File::open(p).ok()?.read_to_end(&mut b).ok()?;
    Some(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

#[derive(Debug, PartialEq)]
struct Stat {
    comm: String,
    /// 'T' = paused
    state: char,
    ppid: u32,
    ticks: u64,
    start: u64,
}

/// /proc/<pid>/stat (the name may hold spaces and brackets: it ends at the last one).
fn parse_stat(s: &str) -> Option<Stat> {
    let (a, b) = (s.find('(')?, s.rfind(')')?);
    let f: Vec<&str> = s.get(b + 1..)?.split_whitespace().collect();
    Some(Stat {
        comm: s.get(a + 1..b)?.to_string(),
        state: f.first()?.chars().next()?,
        ppid: f.get(1)?.parse().ok()?,
        ticks: f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?,
        start: f.get(19)?.parse().ok()?,
    })
}

/// (memory of its own, owner) from /proc/<pid>/status.
fn parse_status(s: &str) -> (u64, Option<u32>) {
    let kb = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0);
    let uid = s.lines().find_map(|l| l.strip_prefix("Uid:")).and_then(|v| v.split_whitespace().next()?.parse().ok());
    ((kb("RssAnon:") + kb("RssShmem:")) * 1024, uid)
}

/// One DRM client of a process (its counters since it opened the card).
#[derive(Debug, Clone, PartialEq, Default)]
struct Client {
    card: String,
    id: String,
    /// busy time of the 3D and compute engines, in nanoseconds
    ns: u64,
    /// the same in cycles, and the clock they are counted against (Intel xe)
    cycles: u64,
    of: u64,
    vram: u64,
}

fn parse_client(s: &str) -> Option<Client> {
    let mut c = Client::default();
    let mut other = 0;
    let mut known = false;
    for l in s.lines() {
        let Some((k, v)) = l.strip_prefix("drm-").and_then(|l| l.split_once(':')) else { continue };
        let v = v.trim();
        let n = || v.split_whitespace().next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
        match k {
            "pdev" => c.card = v.into(),
            "client-id" => c.id = v.into(),
            // amdgpu; i915; nouveau and others: every engine they name
            "engine-gfx" | "engine-compute" | "engine-render" => {
                known = true;
                c.ns += n();
            }
            "cycles-rcs" | "cycles-ccs" => c.cycles += n(),
            "total-cycles-rcs" => c.of = n(),
            "total-vram" | "total-vram0" => c.vram = c.vram.max(bytes(v)),
            "memory-vram" => c.vram = c.vram.max(bytes(v)),
            _ if k.starts_with("engine-") && !k.starts_with("engine-capacity") => other += n(),
            _ => {}
        }
    }
    if !known && c.of == 0 {
        c.ns = other;
    }
    (!c.id.is_empty()).then_some(c)
}

fn bytes(v: &str) -> u64 {
    let mut f = v.split_whitespace();
    let n: u64 = f.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    n * match f.next() {
        Some("KiB") => 1 << 10,
        Some("MiB") => 1 << 20,
        Some("GiB") => 1 << 30,
        _ => 1,
    }
}

/// What a process belongs to.
#[derive(Clone, Debug, PartialEq)]
enum Owner {
    System,
    /// the desktop file's id, as systemd knows it
    Desktop(String),
    Steam(u64),
    /// a Wine prefix
    Wine(String),
    Program(String),
}

/// systemd's unit name with its escapes undone (`\x2d` = "-").
fn unescape(s: &str) -> String {
    let mut out = vec![];
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && b.get(i + 1) == Some(&b'x') {
            if let Some(v) = s.get(i + 2..i + 4).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 4;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The app in a control group: `app-<launcher>-<id>@<random>.service`, `app-<launcher>-<id>-<pid>.scope`.
fn unit_app(cgroup: &str) -> Option<Owner> {
    let path = cgroup.lines().find_map(|l| l.strip_prefix("0::"))?;
    if path.contains("/session.slice/") {
        // the desktop's own parts: the compositor, the shell, sound
        return Some(Owner::System);
    }
    let unit = path.split('/').rfind(|p| p.starts_with("app-") && (p.ends_with(".service") || p.ends_with(".scope")))?;
    let name = unit.strip_prefix("app-")?;
    let name = match name.strip_suffix(".service") {
        Some(n) => n.split('@').next().unwrap_or(n),
        None => {
            let n = name.strip_suffix(".scope")?;
            n.rsplit_once('-').filter(|(_, p)| p.chars().all(|c| c.is_ascii_digit())).map_or(n, |x| x.0)
        }
    };
    if let Some(id) = name.strip_prefix("steam-app").and_then(|i| i.parse().ok()) {
        return Some(Owner::Steam(id));
    }
    let name = name.strip_prefix("flatpak-").or(name.strip_prefix("gnome-")).unwrap_or(name);
    Some(Owner::Desktop(unescape(name)))
}

/// Programs of the desktop and the system that run outside its own slice on some computers.
const DESKTOP: &[&str] = &[
    "kwin_wayland", "kwin_x11", "Xwayland", "Xorg", "plasmashell", "kded", "ksmserver", "noctalia", "systemd", "dbus", "pipewire", "wireplumber",
    "xdg-", "polkit", "gvfs", "at-spi", "gnome-keyring", "kwalletd", "NetworkManager", "bluetoothd", "udisksd", "upowerd", "irqbalance", "earlyoom", "ananicy",
    "sddm", "login", "agetty", "rtkit", "wpa_supplicant", "avahi", "cron", "kactivitymanagerd", "kglobalaccel", "baloo", "scx_", "org_kde_", "kaccess", "ksecretd", "startplasma", "gmenudbusmenuproxy", "xembedsniproxy", "(sd-pam", "accounts-daemon", "flatpak-", "plasmalogin", "keyd",
];

/// Programs that run others: these say nothing about the app.
const HOSTS: &[&str] = &["python", "node", "java", "bash", "sh", "zsh", "fish", "perl", "ruby", "deno", "bwrap", "ld-linux", "pressure-vessel", "electron", "steam-runtime", "env"];

/// Is this program (its name as the kernel has it) a part of the desktop?
fn is_part(comm: &str) -> bool {
    comm.starts_with("andalus-deskt") || DESKTOP.iter().any(|d| comm.starts_with(d.get(..15).unwrap_or(d)))
}

/// What can be done with an app's processes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// asked to end
    End,
    /// ended at once
    Kill,
    Pause,
    Resume,
}

/// Do it to those of `procs` that are still the same ones; how many were reached.
pub fn signal(procs: &[Id], what: Do) -> usize {
    let sig = match what {
        Do::End => libc::SIGTERM,
        Do::Kill => libc::SIGKILL,
        Do::Pause => libc::SIGSTOP,
        Do::Resume => libc::SIGCONT,
    };
    let me = unsafe { libc::getuid() };
    let one = |(pid, start): Id| {
        if pid <= 1 || pid == std::process::id() {
            return false;
        }
        // SAFETY: plain system calls with numbers; the descriptor is ours and is closed below.
        // It holds on to this very process: what is checked after it is what gets the signal.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::c_long, 0 as libc::c_long) } as libc::c_int;
        if fd < 0 {
            return false;
        }
        let same = read(format!("/proc/{pid}/stat")).as_deref().and_then(parse_stat).is_some_and(|s| s.start == start && !is_part(&s.comm));
        let mine = read(format!("/proc/{pid}/status")).is_some_and(|s| parse_status(&s).1 == Some(me));
        let done = same && mine && unsafe { libc::syscall(libc::SYS_pidfd_send_signal, fd as libc::c_long, sig as libc::c_long, std::ptr::null::<libc::siginfo_t>(), 0 as libc::c_long) } == 0;
        unsafe { libc::close(fd) };
        done
    };
    let n = procs.iter().filter(|p| one(**p)).count();
    // (a paused program hears that it should end only once it runs again)
    if what == Do::End {
        signal(procs, Do::Resume);
    }
    n
}

fn file_name(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

/// The Windows program a process is ("Game.exe"), or "".
fn windows_name(comm: &str, cmdline: &str) -> String {
    let first = cmdline.split('\0').next().unwrap_or("");
    [first, comm].into_iter().find(|s| s.to_ascii_lowercase().ends_with(".exe")).map(|s| file_name(s).to_string()).unwrap_or_default()
}

/// Who a process belongs to, from its files (asked once in its life).
fn owner(cgroup: &str, environ: &str, comm: &str, exe: &str, cmdline: &str) -> Owner {
    let env = |k: &str| environ.split('\0').find_map(|e| e.strip_prefix(k)?.strip_prefix('=')).filter(|v| !v.is_empty() && *v != "0");
    let unit = unit_app(cgroup);
    if let Some(Owner::Steam(_)) = unit {
        return unit.unwrap();
    }
    // (Steam's own helpers have no number of their own)
    if let Some(id) = env("SteamAppId").and_then(|v| v.parse().ok()) {
        return Owner::Steam(id);
    }
    let program = windows_name(comm, cmdline);
    if let Some(p) = env("WINEPREFIX").filter(|_| !program.is_empty() || exe.contains("wine")) {
        return Owner::Wine(p.trim_end_matches('/').into());
    }
    if let Some(u) = unit {
        return u;
    }
    let base = file_name(exe).trim_end_matches(" (deleted)");
    let host = base.is_empty() || !base.starts_with(|c: char| c.is_ascii_alphabetic()) || HOSTS.iter().any(|h| base.starts_with(h));
    let name = if host { comm } else { base };
    if DESKTOP.iter().any(|d| name.starts_with(d)) {
        return Owner::System;
    }
    Owner::Program(name.to_string())
}

/// Windows' own programs inside a Wine prefix: never the name of the game.
fn wine_helper(n: &str) -> bool {
    let n = n.to_ascii_lowercase();
    ["", "services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "explorer.exe", "rpcss.exe", "tabtip.exe", "conhost.exe", "start.exe", "steam.exe", "xalia.exe", "wineboot.exe", "umu-run"]
        .contains(&n.as_str())
}

// ───────────────────────────── names and icons

/// What the installed apps are called: by desktop file and by program. Filled by the program that asks
/// (it knows the desktop's list of apps, this crate does not).
#[derive(Default)]
pub struct Names {
    by_id: HashMap<String, (String, String)>,
    by_exe: HashMap<String, (String, String)>,
}

impl Names {
    /// One installed app: its desktop file's name ("org.gimp.GIMP.desktop"), its name, its icon and the
    /// command that starts it (empty for one that is started over D-Bus only).
    pub fn add(&mut self, id: &str, name: &str, icon: &str, command: &str) {
        let id = id.trim_end_matches(".desktop").to_lowercase();
        let what = (name.to_string(), icon.to_string());
        let exe = file_name(command.split_whitespace().next().unwrap_or("").trim_matches('"')).to_lowercase();
        // ("steam steam://rungameid/…", "flatpak run …": the program says nothing)
        if !exe.is_empty() && !["flatpak", "env", "sh", "bash", "python3", "xdg-open"].contains(&exe.as_str()) && (exe != "steam" || id == "steam") && (id == exe || !self.by_exe.contains_key(&exe)) {
            self.by_exe.insert(exe, what.clone());
        }
        if !id.is_empty() {
            self.by_id.insert(id, what);
        }
    }

    fn find(&self, id: &str) -> Option<&(String, String)> {
        let id = id.to_lowercase();
        let id = id.trim_end_matches("-bin");
        self.by_id.get(id).or_else(|| self.by_exe.get(id))
    }
}

/// "some-tool" → "Some tool"; a name with capitals of its own stays.
fn pretty(n: &str) -> String {
    let n = n.strip_suffix(".exe").or(n.strip_suffix(".EXE")).unwrap_or(n);
    let n = n.rsplit_once('.').filter(|(a, b)| a.contains('.') && b.len() > 2).map_or(n, |x| x.1);
    if n.chars().any(|c| c.is_uppercase()) {
        return n.to_string();
    }
    let n = n.replace(['-', '_'], " ");
    let mut c = n.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn steam_roots() -> Vec<PathBuf> {
    let h = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    [".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"].iter().map(|p| h.join(p)).filter(|p| p.is_dir()).collect()
}

/// `"key"   "value"` of Valve's text files.
fn vdf(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('"').collect();
            (f.len() >= 5 && f[1] == key).then(|| f[3].to_string())
        })
        .collect()
}

/// (name, icon) of a program the person added to Steam, from its binary shortcuts file.
fn shortcut(data: &[u8], id: u64) -> Option<(String, String)> {
    let low = data.to_ascii_lowercase();
    let find = |from: usize, what: &[u8]| low.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| from + i + what.len());
    let mut at = 0;
    while let Some(i) = find(at, b"\x02appid\0") {
        let here = data.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64);
        let next = find(i, b"\x02appid\0").unwrap_or(data.len());
        if here == Some(id) {
            let text = |k: &[u8]| {
                let s = find(i, k).filter(|s| *s < next)?;
                let e = data[s..].iter().position(|b| *b == 0)?;
                Some(String::from_utf8_lossy(&data[s..s + e]).into_owned())
            };
            return Some((text(b"\x01appname\0")?, text(b"\x01icon\0").unwrap_or_default()));
        }
        at = i;
    }
    None
}

fn steam_game(id: u64) -> Option<(String, String)> {
    for root in steam_roots() {
        let mut libs = vec![root.clone()];
        libs.extend(vdf(&read(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default(), "path").into_iter().map(PathBuf::from));
        for l in &libs {
            if let Some(n) = read(l.join(format!("steamapps/appmanifest_{id}.acf"))).and_then(|t| vdf(&t, "name").into_iter().next()) {
                // Steam keeps the game's small icon under a long name of digits
                let own = fs::read_dir(root.join(format!("appcache/librarycache/{id}")))
                    .ok()
                    .and_then(|d| d.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "jpg") && p.file_stem().is_some_and(|s| s.len() == 40)));
                return Some((n, own.map(|p| p.display().to_string()).unwrap_or(format!("steam_icon_{id}"))));
            }
        }
        for u in fs::read_dir(root.join("userdata")).into_iter().flatten().flatten() {
            if let Some((n, i)) = fs::read(u.path().join("config/shortcuts.vdf")).ok().and_then(|d| shortcut(&d, id)) {
                return Some((n, if Path::new(&i).is_file() && !i.to_lowercase().ends_with(".exe") { i } else { "steam".into() }));
            }
        }
    }
    None
}

// ───────────────────────────── the sampler

struct Proc {
    owner: Owner,
    /// a Windows program's own name
    exe: String,
    mine: bool,
    /// the person may close it: theirs, and not a part of the desktop
    free: bool,
    paused: bool,
    ticks: u64,
    /// memory of its own, and the look it was read at
    mem: (u64, u64),
    /// when it started, if that was while we looked
    born: Option<Instant>,
    /// its open graphics devices, and when they were looked for
    fds: Vec<String>,
    looked: Option<Instant>,
}

type Key = Id;

pub struct Procs {
    /// reads the list of installed apps
    load: fn() -> Names,
    known: HashMap<Key, Proc>,
    /// each DRM client's counters at the last look
    clients: HashMap<(String, String), Client>,
    total: Option<u64>,
    at: Option<Instant>,
    names: Option<Names>,
    names_at: Option<Instant>,
    steam: HashMap<u64, Option<(String, String)>>,
    avg: HashMap<String, (f64, f64)>,
    /// NVIDIA's own driver tells its tool, not the kernel
    nvidia: Option<bool>,
    /// how many looks there were
    n: u64,
    kernel: Kernel,
}

/// The kernel's own threads: more than half of the processes of a PC, and they do next to nothing.
/// They are counted at every fifth look; in between, their share is taken as it was.
#[derive(Default)]
struct Kernel {
    pids: HashSet<u32>,
    /// their time, and everybody's, since they were last counted
    ticks: u64,
    of: u64,
    share: f64,
}

/// A process's memory is read at every third look (at once for a new one): it changes slowly, and
/// the kernel adds it up anew for each question.
const MEM_LOOKS: u64 = 3;
const KERNEL_LOOKS: u64 = 5;

/// (busy, total) jiffies from the first line of /proc/stat.
pub fn cpu_counters(stat: &str) -> Option<(u64, u64)> {
    let l = stat.lines().next()?;
    let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 4 {
        return None;
    }
    let idle = v[3] + v.get(4).copied().unwrap_or(0);
    let total: u64 = v.iter().take(8).sum();
    Some((total - idle, total))
}

/// The processor's counters: (all time, idle excluded: busy).
fn total_ticks() -> Option<u64> {
    read("/proc/stat").as_deref().and_then(cpu_counters).map(|c| c.1)
}

fn nvidia_driver() -> bool {
    Path::new("/proc/driver/nvidia/version").exists()
}

/// `nvidia-smi pmon`: (pid, share of the card).
fn parse_pmon(out: &str) -> Vec<(u32, f64)> {
    out.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            Some((f.get(1)?.parse().ok()?, f.get(3)?.parse().unwrap_or(0.0)))
        })
        .collect()
}

impl Procs {
    pub fn new(load: fn() -> Names) -> Procs {
        Procs { load, known: HashMap::new(), clients: HashMap::new(), total: None, at: None, names: None, names_at: None, steam: HashMap::new(), avg: HashMap::new(), nvidia: None, n: 0, kernel: Kernel::default() }
    }

    /// A look at the processes. The first one only sets the start (None). `gpu`: the card's load
    /// over the same time, if it is known.
    pub fn look(&mut self, gpu: Option<f64>) -> Option<Top> {
        let now = Instant::now();
        let total = total_ticks()?;
        let ticks = total.saturating_sub(self.total.replace(total).unwrap_or(total));
        let ns = self.at.replace(now).map_or(0, |a| now.duration_since(a).as_nanos() as u64);
        let first = ticks == 0 || ns == 0;
        let me = unsafe { libc::getuid() };
        let nvidia = *self.nvidia.get_or_insert_with(nvidia_driver);

        let mut cpu: BTreeMap<Key, u64> = BTreeMap::new();
        let mut mem: HashMap<Key, u64> = HashMap::new();
        self.n += 1;
        let n = self.n;
        // (the second look is the first that counts)
        let threads = n <= 2 || n.is_multiple_of(KERNEL_LOOKS);
        if threads {
            self.kernel.pids.clear();
        }
        self.kernel.of += ticks;
        let mut alive: HashSet<Key> = HashSet::new();
        let pids: Vec<u32> = fs::read_dir("/proc").ok()?.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect();
        for pid in pids {
            if self.kernel.pids.contains(&pid) {
                continue;
            }
            let Some(st) = read(format!("/proc/{pid}/stat")).as_deref().and_then(parse_stat) else { continue };
            let key = (pid, st.start);
            alive.insert(key);
            if !self.known.contains_key(&key) {
                let thread = st.ppid == 2 || pid == 2;
                let status = if thread { String::new() } else { read(format!("/proc/{pid}/status")).unwrap_or_default() };
                let mut program = String::new();
                let owner = if thread {
                    Owner::System
                } else {
                    let f = |n: &str| read(format!("/proc/{pid}/{n}")).unwrap_or_default();
                    let exe = fs::read_link(format!("/proc/{pid}/exe")).map(|p| p.display().to_string()).unwrap_or_default();
                    let line = f("cmdline");
                    program = windows_name(&st.comm, &line);
                    owner(&f("cgroup"), &f("environ"), &st.comm, &exe, &line)
                };
                // (its time so far says nothing about now, unless it started since the last look)
                let young = !first && self.known.len() > 8;
                let mine = parse_status(&status).1 == Some(me);
                let free = mine && pid != std::process::id() && !is_part(&st.comm);
                self.known.insert(key, Proc { owner, exe: program, mine, free, paused: false, ticks: if young { 0 } else { st.ticks }, mem: (parse_status(&status).0, n), born: young.then_some(now), fds: vec![], looked: None });
            }
            let p = self.known.get_mut(&key)?;
            let d = st.ticks.saturating_sub(p.ticks);
            p.ticks = st.ticks;
            p.paused = st.state == 'T';
            if st.ppid == 2 || pid == 2 {
                self.kernel.pids.insert(pid);
                self.kernel.ticks += d;
                continue;
            }
            cpu.insert(key, d);
            // (not all of them at the same look)
            if p.mem.1 != n && (n + pid as u64).is_multiple_of(MEM_LOOKS) {
                p.mem = (read(format!("/proc/{pid}/status")).map_or(0, |s| parse_status(&s).0), n);
            }
            mem.insert(key, p.mem.0);
            // graphics devices are opened some time after the start: a young process is looked at
            // each time, the others now and then
            if p.mine && !nvidia && p.looked.is_none_or(|l| p.born.is_some_and(|b| now.duration_since(b) < Duration::from_secs(60)) || now.duration_since(l) > Duration::from_secs(10)) {
                p.looked = Some(now);
                p.fds = fs::read_dir(format!("/proc/{pid}/fd"))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|e| fs::read_link(e.path()).is_ok_and(|t| t.starts_with("/dev/dri")))
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
            }
        }
        self.known.retain(|k, _| alive.contains(k) || self.kernel.pids.contains(&k.0));
        if threads {
            self.kernel.share = if self.kernel.of > 0 { self.kernel.ticks as f64 / self.kernel.of as f64 } else { 0.0 };
            (self.kernel.ticks, self.kernel.of) = (0, 0);
        }
        let kernel = (self.kernel.share * ticks as f64).round() as u64;

        // the graphics card, by process: (card, share), video memory
        let mut on_gpu: HashMap<Key, (HashMap<String, f64>, u64)> = HashMap::new();
        let mut told = false;
        let mut clients = HashMap::new();
        if nvidia {
            // (the tool itself takes a moment; a laptop's sleeping card is not woken: nothing to show)
            if !first && gpu.is_some() {
                if let Some(out) = crate::system::output("nvidia-smi", &["pmon", "-c", "1", "-s", "u"], 4) {
                    told = true;
                    for (pid, share) in parse_pmon(&out) {
                        if let Some(k) = cpu.keys().find(|k| k.0 == pid) {
                            on_gpu.entry(*k).or_default().0.insert("nvidia".into(), share);
                        }
                    }
                }
            }
        } else {
            for key in cpu.keys() {
                let Some(p) = self.known.get(key) else { continue };
                for fd in &p.fds {
                    let Some(c) = read(format!("/proc/{}/fdinfo/{fd}", key.0)).as_deref().and_then(parse_client) else { continue };
                    let id = (c.card.clone(), c.id.clone());
                    // one client may be open in several processes: it counts once
                    if clients.contains_key(&id) {
                        continue;
                    }
                    told = true;
                    let share = match self.clients.get(&id) {
                        Some(b) if c.of > b.of => c.cycles.saturating_sub(b.cycles) as f64 / (c.of - b.of) as f64,
                        Some(b) if ns > 0 && c.of == 0 => c.ns.saturating_sub(b.ns) as f64 / ns as f64,
                        _ => 0.0,
                    };
                    let e = on_gpu.entry(*key).or_default();
                    *e.0.entry(c.card.clone()).or_default() += share * 100.0;
                    e.1 += c.vram;
                    clients.insert(id, c);
                }
            }
        }
        self.clients = clients;
        if first {
            return None;
        }

        // by app
        struct Sum {
            owner: Owner,
            ticks: u64,
            mem: u64,
            cards: HashMap<String, f64>,
            vram: u64,
            /// the Windows program with the most memory that is not one of Windows' own
            wine: (u64, String),
            procs: Vec<Id>,
            /// so many of them are not paused
            awake: usize,
        }
        let mut sums: HashMap<String, Sum> = HashMap::new();
        for (key, d) in &cpu {
            let p = &self.known[key];
            let id = match &p.owner {
                Owner::System => SYSTEM.to_string(),
                Owner::Desktop(i) => format!("app:{}", i.to_lowercase()),
                Owner::Steam(i) => format!("steam:{i}"),
                Owner::Wine(p) => format!("wine:{p}"),
                Owner::Program(n) => format!("exe:{n}"),
            };
            let s = sums.entry(id).or_insert_with(|| Sum { owner: p.owner.clone(), ticks: 0, mem: 0, cards: HashMap::new(), vram: 0, wine: Default::default(), procs: vec![], awake: 0 });
            s.ticks += d;
            if p.free {
                s.procs.push(*key);
                s.awake += usize::from(!p.paused);
            }
            let m = mem.get(key).copied().unwrap_or(0);
            s.mem += m;
            if !wine_helper(&p.exe) && m >= s.wine.0 {
                s.wine = (m, p.exe.clone());
            }
            if let Some((cards, vram)) = on_gpu.get(key) {
                for (c, v) in cards {
                    *s.cards.entry(c.clone()).or_default() += v;
                }
                s.vram += vram;
            }
        }
        let sys = sums.entry(SYSTEM.into()).or_insert_with(|| Sum { owner: Owner::System, ticks: 0, mem: 0, cards: HashMap::new(), vram: 0, wine: Default::default(), procs: vec![], awake: 0 });
        sys.ticks += kernel;
        sys.procs.clear();

        // new apps get installed while we run
        if self.names_at.is_none_or(|t| now.duration_since(t) > Duration::from_secs(600)) {
            (self.names, self.names_at) = (Some((self.load)()), Some(now));
        }
        let blend = 1.0 - (-(ns as f64 / 1e9) / 6.0).exp();
        let mut apps: Vec<App> = vec![];
        for (key, s) in sums {
            let (name, icon) = self.named(&s.owner, &s.wine.1);
            // an app may use both cards of a laptop: the busier one
            let busy = s.cards.values().fold(0.0f64, |a, b| a.max(*b)).min(100.0);
            apps.push(App {
                name,
                icon,
                cpu: s.ticks as f64 * 100.0 / ticks as f64,
                gpu: told.then_some(busy),
                mem: s.mem,
                vram: s.vram,
                cpu_avg: 0.0,
                gpu_avg: 0.0,
                paused: !s.procs.is_empty() && s.awake == 0,
                procs: s.procs,
                key,
            });
        }
        let by_apps: f64 = apps.iter().filter_map(|a| a.gpu).sum();
        // the rest of the card's load is the compositor's (its counters are hidden from us)
        if let (Some(all), Some(s)) = (gpu, apps.iter_mut().find(|a| a.key == SYSTEM)) {
            if let Some(g) = s.gpu.as_mut() {
                *g += (all - by_apps).clamp(0.0, 100.0);
            }
        }
        let mut avg = HashMap::new();
        for a in &mut apps {
            let (c, g) = self.avg.get(&a.key).copied().unwrap_or((a.cpu, a.gpu.unwrap_or(0.0)));
            (a.cpu_avg, a.gpu_avg) = (c + (a.cpu - c) * blend, g + (a.gpu.unwrap_or(0.0) - g) * blend);
            avg.insert(a.key.clone(), (a.cpu_avg, a.gpu_avg));
        }
        self.avg = avg;
        Some(Top { apps, gpu_by_apps: told.then_some(by_apps.min(100.0)) })
    }

    fn named(&mut self, o: &Owner, wine: &str) -> (String, String) {
        let names = self.names.get_or_insert_with(self.load);
        match o {
            Owner::System => ("Desktop and system".into(), "computer".into()),
            Owner::Desktop(id) | Owner::Program(id) => names.find(id).cloned().unwrap_or_else(|| (pretty(id), id.to_lowercase())),
            Owner::Steam(id) => {
                let (name, icon) = self.steam.entry(*id).or_insert_with(|| steam_game(*id)).clone().unwrap_or_default();
                // (one added by hand often carries its starter's file name)
                let file = name.is_empty() || name.to_ascii_lowercase().ends_with(".exe");
                let name = if file && !wine.is_empty() { pretty(wine) } else if name.is_empty() { "Steam game".into() } else { name };
                (name, if icon.is_empty() { "steam".into() } else { icon })
            }
            Owner::Wine(p) => (if wine.is_empty() { pretty(file_name(p)) } else { pretty(wine) }, "wine".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_are_parsed() {
        let s = "42 (a (b) c) S 7 1 1 0 -1 4194304 1 0 0 0 30 12 0 0 20 0 1 0 9876 1 2 3";
        assert_eq!(parse_stat(s), Some(Stat { comm: "a (b) c".into(), state: 'S', ppid: 7, ticks: 42, start: 9876 }));
        assert_eq!(parse_stat("42 (x"), None);
        assert_eq!(parse_status("Name:\tx\nUid:\t1000\t1000\nRssAnon:\t  100 kB\nRssFile:\t 900 kB\nRssShmem:\t 20 kB\n"), (120 * 1024, Some(1000)));
    }

    #[test]
    fn graphics_counters_of_each_driver() {
        let amd = "pos:\t0\ndrm-driver:\tamdgpu\ndrm-client-id:\t71\ndrm-pdev:\t0000:03:00.0\ndrm-total-vram:\t2048 KiB\ndrm-memory-vram:\t1024 KiB\ndrm-engine-gfx:\t500 ns\ndrm-engine-compute:\t20 ns\ndrm-engine-dec:\t9 ns\n";
        assert_eq!(parse_client(amd), Some(Client { card: "0000:03:00.0".into(), id: "71".into(), ns: 520, cycles: 0, of: 0, vram: 2 << 20 }));
        let i915 = "drm-client-id: 5\ndrm-pdev: 0000:00:02.0\ndrm-engine-render: 300 ns\ndrm-engine-capacity-video: 2\ndrm-engine-video: 50 ns\n";
        assert_eq!(parse_client(i915).unwrap().ns, 300);
        let xe = "drm-client-id: 5\ndrm-pdev: 0000:00:02.0\ndrm-cycles-rcs: 40\ndrm-total-cycles-rcs: 400\ndrm-cycles-vcs: 7\ndrm-total-cycles-vcs: 400\n";
        let c = parse_client(xe).unwrap();
        assert_eq!((c.cycles, c.of, c.ns), (40, 400, 0));
        assert_eq!(parse_client("pos: 0\nflags: 02\n"), None);
        assert_eq!(parse_pmon("# gpu   pid  type    sm   mem   enc   dec   command\n# Idx     #   C/G     %     %     %     %   name\n    0   1234     G    37    12     -     -   game\n    0   99     C     -     -     -     -   x\n"), [(1234, 37.0), (99, 0.0)]);
    }

    #[test]
    fn a_process_belongs_to_the_app_that_was_started() {
        let u = |c: &str| unit_app(&format!("0::/user.slice/user-1000.slice/user@1000.service/{c}\n"));
        let d = |s: &str| Some(Owner::Desktop(s.into()));
        assert_eq!(u("app.slice/app-discord@f1db.service"), d("discord"));
        assert_eq!(u("app.slice/app-com.anthropic.Claude-2778.scope"), d("com.anthropic.Claude"));
        assert_eq!(u("app.slice/app-flatpak-org.gimp.GIMP-123.scope"), d("org.gimp.GIMP"));
        assert_eq!(u(r"app.slice/app-brave\x2dbrowser@1.service"), d("brave-browser"));
        assert_eq!(u("app.slice/app-steam-app1245620-5054.scope"), Some(Owner::Steam(1245620)));
        assert_eq!(u("session.slice/plasma-kwin_wayland.service"), Some(Owner::System));
        assert_eq!(u("app.slice/ollama.service"), None);
        let none = "0::/system.slice/x.service";
        assert_eq!(owner(none, "SteamAppId=0\0", "python3", "/usr/bin/python3.14", "python3\0/x.py"), Owner::Program("python3".into()));
        assert_eq!(owner(none, "A=1\0SteamAppId=570\0", "dota2", "/x/dota2", "dota2"), Owner::Steam(570));
        assert_eq!(owner(none, "WINEPREFIX=/g/pfx/\0", "Game.exe", "/usr/bin/wine-preloader", r"Z:\g\Game.exe"), Owner::Wine("/g/pfx".into()));
        assert_eq!(owner(none, "", "systemd-journal", "", ""), Owner::System);
        assert_eq!(owner(none, "", "ollama", "/usr/bin/ollama", "ollama\0serve"), Owner::Program("ollama".into()));
        assert_eq!(pretty("some-tool"), "Some tool");
        assert_eq!(pretty("eldenring.exe"), "Eldenring");
        assert_eq!(pretty("org.kde.kate"), "Kate");
    }

    #[test]
    fn steam_names() {
        assert_eq!(vdf("\"AppState\"\n{\n\t\"appid\"\t\t\"570\"\n\t\"name\"\t\t\"Dota 2\"\n", "name"), ["Dota 2"]);
        let mut b = b"\0shortcuts\0\x000\0\x02appid\0\x01\0\0\0\x01AppName\0First\0\x01icon\0\0\x08\x001\0\x02appid\0".to_vec();
        b.extend(2567791199u32.to_le_bytes());
        b.extend(b"\x01AppName\0Second game\0\x01Exe\0\"/x\"\0\x01icon\0/i.png\0\x08\x08");
        assert_eq!(shortcut(&b, 2567791199), Some(("Second game".into(), "/i.png".into())));
        assert_eq!(shortcut(&b, 1), Some(("First".into(), "".into())));
        assert_eq!(shortcut(&b, 7), None);
    }

    #[test]
    fn rows_change_places_only_when_clearly_ahead() {
        let app = |k: &str, c: f64| App { key: k.into(), cpu_avg: c, cpu: c, ..App::default() };
        let keys = |v: &[App]| v.iter().map(|a| a.key.clone()).collect::<Vec<_>>();
        let first = order(&[app("b", 5.0), app("a", 9.0), app("c", 1.0)], &[], Sort::Cpu, 0);
        assert_eq!(keys(&first), ["a", "b", "c"]);
        // b is a little ahead of a now: nothing moves; far ahead: it does
        let near = order(&[app("b", 9.5), app("a", 9.0), app("c", 1.0)], &keys(&first), Sort::Cpu, 0);
        assert_eq!(keys(&near), ["a", "b", "c"]);
        let far = order(&[app("b", 9.5), app("a", 9.0), app("c", 40.0), app("new", 20.0)], &keys(&first), Sort::Cpu, 0);
        assert_eq!(keys(&far), ["c", "new", "a", "b"]);
    }

    #[test]
    fn only_the_very_process_is_reached() {
        let mut c = std::process::Command::new("sleep").arg("60").spawn().unwrap();
        let state = |pid: u32| read(format!("/proc/{pid}/stat")).as_deref().and_then(parse_stat).unwrap();
        let id = (c.id(), state(c.id()).start);
        // another one's start: not this process
        assert_eq!(signal(&[(id.0, id.1 + 1)], Do::Kill), 0);
        assert!(c.try_wait().unwrap().is_none());
        assert_eq!(signal(&[(1, 0), (std::process::id(), state(std::process::id()).start)], Do::Kill), 0);
        let wait = |want: char| (0..100).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            state(id.0).state == want
        });
        assert_eq!(signal(&[id], Do::Pause), 1);
        assert!(wait('T'));
        assert_eq!(signal(&[id], Do::Resume), 1);
        assert!(wait('S'));
        // one that is paused ends too
        signal(&[id], Do::Pause);
        assert!(wait('T'));
        assert_eq!(signal(&[id], Do::End), 1);
        assert!(!c.wait().unwrap().success());
        assert_eq!(signal(&[id], Do::End), 0);
        assert!(is_part("kwin_wayland") && is_part("plasmashell") && is_part("NetworkManager") && is_part("andalus-desktop") && is_part("gmenudbusmenupr") && !is_part("firefox"));
    }
}
