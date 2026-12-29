//! Live values of the PC's parts for the home page and the parts' own pages, read only.
//!
//! Temperatures, fans and a graphics card's load come from [`crate::sensors`]: same readers, same
//! rules, never a second way to the same device. This adds what the kernel keeps in memory anyway
//! (processor time, memory, sizes) and the battery. The rules are the same:
//!
//! * nothing is written, no program runs as root; `df` is the only one started, twice a minute;
//! * nothing is read while nobody looks ([`Live::set_visible`]);
//! * what may take its time (battery, disks, the processor's clock) has a thread each: one that
//!   hangs holds up neither the window nor the others, and its values become None;
//! * at most 5 % of the time is spent reading a part;
//! * a sleeping graphics card is not woken: whether it sleeps is asked of the kernel, not of it;
//! * a failed or impossible read is None, never 0 and never an example.
//!
//! | what | how often |
//! |---|---|
//! | processor load and clock, memory, "asleep" | 2 s |
//! | temperatures, fans, graphics load | as sensors.rs reads them (2 to 20 s) |
//! | battery | 5 s (the answer comes from the firmware) |
//! | space on disks | 30 s |
//!
//! `ANDALUS_LIVE_ROOT=<dir>` reads a made-up machine instead (tests, pictures): the same tree as
//! under `/`, plus a file `df` holding what `df` would print and, in the directory of an NVIDIA
//! card, a file `nvidia-smi` with its answer.
use crate::sensors::{self, Gate, Group, Heat, Kind, Monitor, State, EVERY, STUCK};
use crate::shape::{batteries, cpu_model, separate};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};

const BATTERY: Duration = Duration::from_secs(5);
const DISKS: Duration = Duration::from_secs(30);
/// Graphics cards are looked for again this often (an external one plugged in).
const CARDS: Duration = Duration::from_secs(30);
/// How far back the small charts go.
pub const HISTORY: Duration = Duration::from_secs(120);
/// "Time left" is said only after the battery has been watched this long.
const SETTLE: Duration = Duration::from_secs(30);

/// Where the machine is read from: "/", or a made-up one.
pub fn root() -> PathBuf {
    std::env::var_os("ANDALUS_LIVE_ROOT").filter(|v| !v.is_empty()).map_or_else(|| "/".into(), PathBuf::from)
}

// ------------------------------------------------------------------------------------- values

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    pub cpu: Cpu,
    pub gpus: Vec<Gpu>,
    pub memory: Memory,
    /// The disk that holds "/" first, then other built-in disks with a mounted file system.
    pub disks: Vec<Disk>,
    /// None = this PC has none (or it has not answered yet, see [`Live::pending`])
    pub battery: Option<Battery>,
    pub fans: Fans,
}

impl Values {
    pub fn system_disk(&self) -> Option<&Disk> {
        self.disks.iter().find(|d| d.system)
    }

    /// The card to show when there is room for one: a separate one, else the first.
    pub fn main_gpu(&self) -> Option<&Gpu> {
        self.gpus.iter().find(|g| g.separate == Some(true)).or(self.gpus.first())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Temp {
    pub celsius: f64,
    /// °C from which it counts as warm; None = no known limit
    pub warm: Option<f64>,
    /// °C from which it counts as hot; None = no known limit
    pub limit: Option<f64>,
    /// its maker lets it run at that limit under full load: hot is no fault
    pub by_design: bool,
    /// how warm it has been for a while now (a short boost is no news)
    pub heat: Heat,
}

/// A value of the last two minutes. `value` None = a gap: nobody looked, or there was no answer.
/// Lines must not be drawn across it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub ago: Duration,
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cpu {
    /// "Ryzen 7 9800X3D"
    pub name: Option<String>,
    pub temp: Option<Temp>,
    /// its sensor has not moved for ten minutes: do not call the temperature normal
    pub frozen: bool,
    /// per cent of all cores together, over the last two seconds
    pub load: Option<f64>,
    /// The fastest core's clock now. Not the average: resting cores report anything from their
    /// lowest to their last clock, and an average of that says nothing.
    pub ghz: Option<f64>,
    /// °C, two minutes
    pub history: Vec<Point>,
    /// per cent, two minutes
    pub loads: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    /// its place on the bus ("0000:03:00.0")
    pub id: String,
    /// "Radeon RX 9070 XT"
    pub name: Option<String>,
    /// a card or chip of its own; false = part of the processor; None = cannot be told
    pub separate: Option<bool>,
    /// the kernel driver ("amdgpu"); None = none is loaded
    pub driver: Option<String>,
    /// Asleep, or whether its values can be read. Everything below is None unless this is Ok.
    pub state: State,
    pub temp: Option<Temp>,
    /// per cent; amdgpu and NVIDIA's own driver only
    pub load: Option<f64>,
    /// bytes; amdgpu and NVIDIA's own driver only. For graphics inside the processor this is the
    /// part of the memory set aside for it.
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub fan: Option<Speed>,
    /// °C, two minutes
    pub history: Vec<Point>,
    /// per cent, two minutes
    pub loads: Vec<Point>,
}

/// Bytes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Memory {
    /// what the system can use: a little less than what is installed
    pub total: Option<u64>,
    /// total less what programs could still get (`MemAvailable`)
    pub used: Option<u64>,
    /// 0 = no swap
    pub swap_total: Option<u64>,
    pub swap_used: Option<u64>,
    pub zram: Option<Zram>,
    /// from the firmware's list of modules, when udev has published it
    pub installed: Option<Installed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zram {
    /// memory moved into it
    pub holds: u64,
    /// the room that takes, compressed; part of [`Memory::used`]
    pub takes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub total: u64,
    /// the size of each module
    pub modules: Vec<u64>,
    pub slots: usize,
    /// "DDR5"
    pub kind: Option<String>,
    /// MT/s it runs at
    pub speed: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Disk {
    /// "nvme0n1"
    pub dev: String,
    pub model: Option<String>,
    /// the whole disk, bytes
    pub size: Option<u64>,
    pub ssd: Option<bool>,
    /// it holds "/"
    pub system: bool,
    /// its mounted file systems ("/" first); one that is mounted in several places counts once
    pub spaces: Vec<Space>,
    pub temp: Option<Temp>,
    /// Always None here: the kernel's files do not tell it. (udisks does: `health::Reports`.)
    pub health: Option<f64>,
}

/// A mounted file system, with the numbers of `df`. On btrfs `used` and `available` do not add up
/// to `size`: some is set aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Space {
    pub mount: String,
    pub fs: String,
    pub size: u64,
    pub used: u64,
    pub available: u64,
}

impl Space {
    /// How full it is, as `df` counts: of what can be used.
    pub fn percent(&self) -> Option<f64> {
        let all = self.used + self.available;
        (all > 0).then_some(self.used as f64 * 100.0 / all as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Charging,
    OnBattery,
    Full,
    /// plugged in, not charging: held at its charge limit, or too warm
    Held,
}

/// All batteries of the PC as one.
#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub count: usize,
    pub percent: Option<f64>,
    pub power: Option<Power>,
    /// per cent of its first capacity that is left
    pub health: Option<f64>,
    /// Until empty on battery, until full (or the charge limit) while charging. None in the first
    /// half minute, and when the battery does not say how much it gives.
    pub left: Option<Duration>,
    /// a charge limit can be set on this PC
    pub limits: bool,
    /// the present one, per cent (100 = none)
    pub limit: Option<u8>,
    /// Per cent since it was unplugged, or since this program first looked. Stays until it is
    /// unplugged the next time.
    pub history: Vec<Point>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Speed {
    Rpm(f64),
    Percent(f64),
}

impl Speed {
    pub fn stopped(self) -> bool {
        matches!(self, Speed::Rpm(0.0) | Speed::Percent(0.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Board,
    Graphics,
    /// a laptop's or handheld's own
    Laptop,
}

/// A fan reading. Not always one fan: a connector of the board may drive three.
#[derive(Debug, Clone, PartialEq)]
pub struct Fan {
    /// as sensors.rs names it
    pub name: sensors::Name,
    /// None = asleep, or no answer
    pub speed: Option<Speed>,
    pub whose: Whose,
    /// it stands still (normal when cool). False when there is no reading.
    pub stopped: bool,
    /// a connector of the board that has read 0 all the time: perhaps nothing is plugged in
    pub maybe_empty: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fans {
    pub list: Vec<Fan>,
    /// Whether this PC tells the speed of the fans that are not the graphics card's. Some(false) =
    /// it does not, which is common; None = not known yet.
    pub case_reported: Option<bool>,
}

// ------------------------------------------------------------------------------------- reader

/// The last answer of a thread.
struct Seen<T> {
    value: Option<T>,
    /// when the read under way began
    asked: Option<Instant>,
}

impl<T> Default for Seen<T> {
    fn default() -> Self {
        Seen { value: None, asked: None }
    }
}

impl<T> Seen<T> {
    fn stuck(&self) -> bool {
        self.asked.is_some_and(|t| t.elapsed() > STUCK)
    }
    fn get(&self) -> Option<&T> {
        self.value.as_ref().filter(|_| !self.stuck())
    }
    fn waiting(&self) -> bool {
        self.value.is_none() && !self.stuck()
    }
}

#[derive(Default)]
struct Parts {
    cpu: Seen<CpuNow>,
    kept: Seen<Kept>,
    /// with the places where each one's sensor may sit
    disks: Seen<Vec<(Disk, Vec<PathBuf>)>>,
    battery: Seen<Option<Battery>>,
}

#[derive(Default)]
struct Shared {
    gate: Gate,
    parts: Mutex<Parts>,
}

impl Shared {
    fn parts(&self) -> MutexGuard<'_, Parts> {
        self.parts.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A thread for one part. `f` gets "nobody looked for a while" and answers with the value and when
/// to ask again.
fn reader<T: Send + 'static>(sh: &Arc<Shared>, pick: fn(&mut Parts) -> &mut Seen<T>, mut f: impl FnMut(bool) -> (T, Duration) + Send + 'static) {
    let sh = sh.clone();
    std::thread::spawn(move || {
        let mut next = Duration::ZERO;
        let mut first = true;
        while let Some(gap) = sh.gate.pause(next) {
            let began = Instant::now();
            pick(&mut sh.parts()).asked = Some(began);
            let (v, every) = f(gap || std::mem::take(&mut first));
            let took = began.elapsed();
            let mut p = sh.parts();
            let s = pick(&mut p);
            s.asked = None;
            s.value = Some(v);
            next = every.max(took * 20).min(Duration::from_secs(120));
        }
    });
}

struct Readers(Arc<Shared>);

impl Readers {
    fn new(root: PathBuf, sensors: Arc<sensors::Shared>) -> Readers {
        let sh = Arc::new(Shared::default());
        let r = root.clone();
        let (mut last, mut loads) = (None, Ring::new(HISTORY));
        reader(&sh, |p| &mut p.cpu, move |gap| {
            let load = cpu_load(&r, &mut last);
            loads.push(SystemTime::now(), load, gap);
            let v = CpuNow { load, ghz: clock(&r), loads: loads.clone() };
            // a load needs two looks: the second one soon
            let soon = v.load.is_none() && last.is_some();
            (v, if soon { Duration::from_millis(500) } else { EVERY })
        });
        let mut k = Keeper::new(root.clone(), sensors);
        reader(&sh, |p| &mut p.kept, move |gap| (k.look(gap), EVERY));
        let r = root.clone();
        reader(&sh, |p| &mut p.disks, move |_| (disks(&r), DISKS));
        let mut b = Watch::default();
        reader(&sh, |p| &mut p.battery, move |gap| {
            let v = b.look(&root, gap);
            let every = if v.is_some() { BATTERY } else { DISKS };
            (v, every)
        });
        Readers(sh)
    }
}

impl Drop for Readers {
    fn drop(&mut self) {
        self.0.gate.stop();
    }
}

/// Somebody who looks at the values. All of them share one set of readers.
pub struct Live {
    sh: Arc<Shared>,
    sensors: Monitor,
    visible: Cell<bool>,
    _own: Option<Readers>,
}

impl Live {
    pub fn start() -> Live {
        static READERS: OnceLock<Readers> = OnceLock::new();
        let m = Monitor::start();
        let r = READERS.get_or_init(|| Readers::new(root(), m.shared()));
        Live::on(r.0.clone(), m, None)
    }

    fn on(sh: Arc<Shared>, sensors: Monitor, own: Option<Readers>) -> Live {
        sh.gate.look(true);
        Live { sh, sensors, visible: Cell::new(true), _own: own }
    }

    #[cfg(test)]
    fn of(root: &Path) -> Live {
        let m = Monitor::of(root);
        let r = Readers::new(root.to_path_buf(), m.shared());
        Live::on(r.0.clone(), m, Some(r))
    }

    /// Whether somebody can see the values; while nobody can, nothing is read.
    pub fn set_visible(&self, visible: bool) {
        self.sensors.set_visible(visible);
        if self.visible.replace(visible) != visible {
            self.sh.gate.look(visible);
        }
    }

    /// Whether a part has not given its first answer yet (and is not given up on).
    pub fn pending(&self) -> bool {
        let p = self.sh.parts();
        p.cpu.waiting() || p.kept.waiting() || p.disks.waiting() || p.battery.waiting() || self.sensors.pending()
    }

    /// The latest values; never waits for a device.
    pub fn latest(&self) -> Values {
        let now = self.sensors.latest();
        let waiting = self.sensors.pending();
        put_together(&self.sh.parts(), &now, waiting)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.set_visible(false);
    }
}

fn put_together(p: &Parts, now: &[sensors::Now], waiting: bool) -> Values {
    let kept = p.kept.get();
    let c = p.cpu.get();
    let cpu = Cpu {
        name: kept.and_then(|k| k.cpu.clone()),
        temp: cpu_temp(now),
        frozen: now.iter().any(|n| n.device.group == Group::Cpu && n.frozen),
        load: c.and_then(|c| c.load),
        ghz: c.and_then(|c| c.ghz),
        history: kept.map(|k| k.temps.points()).unwrap_or_default(),
        loads: c.map(|c| c.loads.points()).unwrap_or_default(),
    };
    let gpus = kept.map(|k| k.cards.iter().map(|c| c.with(now)).collect()).unwrap_or_default();
    let sensor = |at: &[PathBuf]| now.iter().find(|n| n.device.group == Group::Drive && at.iter().any(|a| n.device.dir.starts_with(a))).and_then(temp);
    let disks = p.disks.get().map(|v| v.iter().map(|(d, at)| Disk { temp: sensor(at), ..d.clone() }).collect()).unwrap_or_default();
    let fans = fans(now, kept.is_some_and(|k| k.portable), waiting || kept.is_none());
    Values { cpu, gpus, memory: kept.map(|k| k.memory.clone()).unwrap_or_default(), disks, battery: p.battery.get().cloned().flatten(), fans }
}

// ------------------------------------------------------------------------- temperatures and fans

/// The temperature that stands for a device; of several (an old processor's cores) the highest.
fn temp(n: &sensors::Now) -> Option<Temp> {
    let all = n.device.inputs.iter().zip(&n.values).zip(&n.heat).filter(|((i, _), _)| i.main && i.kind == Kind::Temp);
    all.filter_map(|((i, v), h)| Some(Temp { celsius: (*v)?, warm: i.warm, limit: i.hot, by_design: n.device.by_design, heat: *h })).max_by(|a, b| a.celsius.total_cmp(&b.celsius))
}

fn cpu_temp(now: &[sensors::Now]) -> Option<Temp> {
    now.iter().filter(|n| n.device.group == Group::Cpu).filter_map(temp).max_by(|a, b| a.celsius.total_cmp(&b.celsius))
}

fn speed(kind: Kind, v: Option<f64>) -> Option<Speed> {
    match kind {
        Kind::Fan => v.map(Speed::Rpm),
        Kind::FanPercent => v.map(Speed::Percent),
        Kind::Temp => None,
    }
}

fn fans(now: &[sensors::Now], portable: bool, waiting: bool) -> Fans {
    let mut list = vec![];
    for n in now {
        for (i, input) in n.device.inputs.iter().enumerate().filter(|(_, i)| i.kind != Kind::Temp) {
            let speed = speed(input.kind, n.values.get(i).copied().flatten());
            let whose = match n.device.group {
                Group::Gpu => Whose::Graphics,
                _ if portable => Whose::Laptop,
                _ => Whose::Board,
            };
            let maybe_empty = n.device.connectors && input.name.key == "fan" && n.peak.get(i).copied().flatten() == Some(0.0);
            list.push(Fan { name: input.name.clone(), speed, whose, stopped: speed.is_some_and(Speed::stopped), maybe_empty });
        }
    }
    let case = list.iter().any(|f| f.whose != Whose::Graphics);
    Fans { list, case_reported: if case { Some(true) } else { (!waiting).then_some(false) } }
}

// ------------------------------------------------------------------------------------ history

/// The values of a while, oldest first. Wall-clock time: it goes on while the computer sleeps.
#[derive(Debug, Clone)]
struct Ring {
    v: VecDeque<(SystemTime, Option<f64>)>,
    keep: Duration,
}

impl Ring {
    fn new(keep: Duration) -> Ring {
        Ring { v: VecDeque::new(), keep }
    }

    /// `gap`: nobody looked before this one.
    fn push(&mut self, at: SystemTime, value: Option<f64>, gap: bool) {
        if gap && value.is_some() {
            self.push(at, None, false);
        }
        // one mark is enough for a gap, and none is needed before the first value
        if value.is_some() || self.v.back().is_some_and(|(_, v)| v.is_some()) {
            self.v.push_back((at, value));
        }
        while self.v.front().is_some_and(|(t, _)| at.duration_since(*t).is_ok_and(|a| a > self.keep)) {
            self.v.pop_front();
        }
    }

    fn points(&self) -> Vec<Point> {
        let now = SystemTime::now();
        // (a clock set back: values "from the future" are left out)
        self.v.iter().filter_map(|(t, value)| Some(Point { ago: now.duration_since(*t).ok().filter(|a| *a <= self.keep)?, value: *value })).collect()
    }
}

// ---------------------------------------------------------------------------------- processor

struct CpuNow {
    load: Option<f64>,
    ghz: Option<f64>,
    loads: Ring,
}

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn number<T: std::str::FromStr>(p: &Path) -> Option<T> {
    read(p)?.parse().ok()
}

fn list(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// The first line of /proc/stat: (time at work, all time). Waiting for a disk is not work.
fn cpu_times(stat: &str) -> Option<(u64, u64)> {
    let l = stat.lines().next()?.strip_prefix("cpu ")?;
    // user nice system idle iowait irq softirq steal; guests are part of user
    let v: Vec<u64> = l.split_whitespace().take(8).map_while(|x| x.parse().ok()).collect();
    let all: u64 = v.iter().sum();
    (v.len() >= 4).then(|| (all - v[3] - v.get(4).copied().unwrap_or(0), all))
}

/// The load since the last look; None the first time and when that is too long ago to mean "now".
fn cpu_load(root: &Path, last: &mut Option<(Instant, u64, u64)>) -> Option<f64> {
    let (busy, all) = cpu_times(&fs::read_to_string(root.join("proc/stat")).ok()?)?;
    let (at, b, a) = last.replace((Instant::now(), busy, all))?;
    // a made-up machine stands still: its file says it all
    if (b, a) == (busy, all) && root != Path::new("/") && all > 0 {
        return Some(busy as f64 * 100.0 / all as f64);
    }
    let (busy, all) = (busy.checked_sub(b)?, all.checked_sub(a).filter(|d| *d > 0)?);
    (at.elapsed() < Duration::from_secs(10)).then(|| (busy as f64 * 100.0 / all as f64).min(100.0))
}

/// GHz of the fastest core now.
fn clock(root: &Path) -> Option<f64> {
    let policies = list(&root.join("sys/devices/system/cpu/cpufreq"));
    let mut khz: Vec<f64> = policies.iter().filter(|p| file_name(p).starts_with("policy")).filter_map(|p| number(&p.join("scaling_cur_freq"))).collect();
    if khz.is_empty() {
        // no frequency driver (a virtual machine)
        let info = fs::read_to_string(root.join("proc/cpuinfo")).unwrap_or_default();
        khz = info.lines().filter_map(|l| l.strip_prefix("cpu MHz")?.split_once(':')?.1.trim().parse::<f64>().ok()).map(|m| m * 1000.0).collect();
    }
    khz.into_iter().map(|k| k / 1e6).filter(|g| (0.1..=10.0).contains(g)).reduce(f64::max)
}

/// The processor as people say it: "AMD Ryzen 7 9800X3D 8-Core Processor" → "Ryzen 7 9800X3D",
/// "12th Gen Intel(R) Core(TM) i7-12700H" → "Core i7-12700H".
pub fn cpu_name(model: &str) -> String {
    let mut t = model.to_string();
    for mark in ["(R)", "(TM)", "(tm)", "(r)"] {
        t = t.replace(mark, " ");
    }
    // the clock, and the graphics inside
    for from in [" @ ", " w/ ", " with "] {
        if let Some(p) = t.find(from) {
            t.truncate(p);
        }
    }
    let mut w: Vec<&str> = t.split_whitespace().collect();
    if let Some(p) = w.iter().position(|x| *x == "Gen").filter(|p| *p <= 1) {
        w.drain(..=p);
    }
    let known = matches!(w.first(), Some(&"AMD" | &"Intel"));
    if known {
        w.remove(0);
        w.retain(|x| !matches!(*x, "CPU" | "Processor") && !x.ends_with("-Core"));
    }
    match w.join(" ") {
        s if s.is_empty() => model.trim().to_string(),
        // "Intel N100": the letter alone says nothing
        s if known && s.len() < 6 => format!("{} {s}", model.split(['(', ' ']).next().unwrap_or_default()),
        s => s,
    }
}

// ----------------------------------------------------------------------- what the kernel keeps

/// Values that cost no device anything: memory, and which graphics card sleeps.
#[derive(Clone)]
struct Kept {
    cpu: Option<String>,
    portable: bool,
    memory: Memory,
    cards: Vec<Card>,
    temps: Ring,
}

#[derive(Clone)]
struct Card {
    id: String,
    /// its real place under /sys/devices
    dir: PathBuf,
    name: Option<String>,
    separate: Option<bool>,
    driver: Option<String>,
    asleep: bool,
    temps: Ring,
    loads: Ring,
}

struct Keeper {
    root: PathBuf,
    sensors: Arc<sensors::Shared>,
    cpu: Option<String>,
    portable: bool,
    installed: Option<Installed>,
    cards: Vec<Card>,
    scanned: Option<Instant>,
    temps: Ring,
}

impl Keeper {
    fn new(root: PathBuf, sensors: Arc<sensors::Shared>) -> Keeper {
        Keeper { root, sensors, cpu: None, portable: false, installed: None, cards: vec![], scanned: None, temps: Ring::new(HISTORY) }
    }

    fn look(&mut self, gap: bool) -> Kept {
        if self.scanned.is_none() {
            self.cpu = fs::read_to_string(self.root.join("proc/cpuinfo")).ok().and_then(|t| cpu_model(&t).map(cpu_name));
            self.portable = matches!(crate::shape::detect(&self.root).shape, crate::shape::Shape::Laptop | crate::shape::Shape::Handheld);
            self.installed = fs::read_to_string(self.root.join("run/udev/data/+dmi:id")).ok().and_then(|t| installed(&t));
        }
        if self.scanned.is_none_or(|t| t.elapsed() >= CARDS) {
            self.scan();
            self.scanned = Some(Instant::now());
        }
        let now = self.sensors.latest();
        let at = SystemTime::now();
        self.temps.push(at, cpu_temp(&now).map(|t| t.celsius), gap);
        for c in &mut self.cards {
            c.asleep = sensors::asleep_at(&c.dir);
            let g = c.with(&now);
            c.temps.push(at, g.temp.map(|t| t.celsius), gap);
            c.loads.push(at, g.load, gap);
        }
        let memory = Memory { installed: self.installed.clone(), ..memory(&self.root) };
        Kept { cpu: self.cpu.clone(), portable: self.portable, memory, cards: self.cards.clone(), temps: self.temps.clone() }
    }

    fn scan(&mut self) {
        let found = sensors::display_devices(&self.root.join("sys/bus/pci/devices"));
        self.cards.retain(|c| found.iter().any(|d| file_name(d) == c.id));
        for d in found {
            let driver = fs::read_link(d.join("driver")).ok().map(|l| file_name(&l));
            if let Some(c) = self.cards.iter_mut().find(|c| c.id == file_name(&d)) {
                c.driver = driver;
                continue;
            }
            let dir = fs::canonicalize(&d).unwrap_or(d.clone());
            self.cards.push(Card { id: file_name(&d), name: card_name(&d), separate: separate(&d), driver, asleep: true, temps: Ring::new(HISTORY), loads: Ring::new(HISTORY), dir });
        }
        self.cards.sort_by(|a, b| a.id.cmp(&b.id));
    }
}

impl Card {
    /// The card with what its sensor said. (NVIDIA's has no hwmon: its device is the card itself.)
    fn with(&self, now: &[sensors::Now]) -> Gpu {
        let n = now.iter().find(|n| n.device.group == Group::Gpu && if n.device.smi { file_name(&n.device.dir) == self.id } else { n.device.dir.starts_with(&self.dir) });
        // sensors.rs visits a card that may sleep rarely; whether it sleeps is known at any time
        let state = match n.map(|n| n.state) {
            _ if self.asleep => State::Asleep,
            // it woke up since the last visit
            Some(State::Asleep) => State::Waiting,
            Some(s) => s,
            None => State::Ok,
        };
        let n = n.filter(|_| state == State::Ok);
        let fan = n.and_then(|n| n.device.inputs.iter().zip(&n.values).find(|(i, _)| i.kind != Kind::Temp && i.main).and_then(|(i, v)| speed(i.kind, *v)));
        let load = n.map(|n| n.load).unwrap_or_default();
        Gpu {
            id: self.id.clone(),
            name: self.name.clone(),
            separate: self.separate,
            driver: self.driver.clone(),
            state,
            temp: n.and_then(temp),
            load: load.percent,
            vram_used: load.vram_used,
            vram_total: load.vram_total,
            fan,
            history: self.temps.points(),
            loads: self.loads.points(),
        }
    }
}

/// A card's name as people say it. AMD: from the list that comes with its driver library (chip and
/// revision, exact), since the PCI list only knows the chip ("RX 9070/9070 XT/9070 GRE").
pub(crate) fn card_name(dev: &Path) -> Option<String> {
    let id = |f: &str| read(&dev.join(f)).map(|v| v.trim_start_matches("0x").to_uppercase()).unwrap_or_default();
    if id("vendor") == "1002" {
        let ids = fs::read("/usr/share/libdrm/amdgpu.ids").unwrap_or_default();
        if let Some(n) = amd_lookup(&String::from_utf8_lossy(&ids), &id("device"), &id("revision")) {
            return Some(gpu_name(&n));
        }
    }
    Some(sensors::pci_name(dev)).filter(|n| !n.is_empty()).map(|n| gpu_name(&n))
}

/// "7550, C0, AMD Radeon RX 9070 XT" (with tabs)
fn amd_lookup(ids: &str, device: &str, revision: &str) -> Option<String> {
    ids.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
        let mut f = l.splitn(3, ',').map(str::trim);
        (f.next()? == device && f.next()? == revision).then(|| f.next().map(str::to_string)).flatten()
    })
}

/// "NVIDIA Corporation AD107M [GeForce RTX 4060 Max-Q / Mobile]" → "GeForce RTX 4060 Laptop",
/// "AMD Radeon 780M Graphics" → "Radeon 780M".
pub fn gpu_name(full: &str) -> String {
    // the marketing name is the last [bracket], unless that is the maker's own
    let inner = match (full.rfind('['), full.rfind(']')) {
        (Some(a), Some(b)) if b > a + 1 && &full[a + 1..b] != "AMD/ATI" => &full[a + 1..b],
        (Some(_), Some(b)) => &full[b + 1..],
        _ => full,
    };
    let t = inner.replace("(TM)", " ").replace("(R)", " ");
    let mut t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    for maker in ["AMD ", "ATI ", "Intel ", "NVIDIA "] {
        if let Some(r) = t.strip_prefix(maker).filter(|r| !r.starts_with("Corporation") && *r != "Graphics") {
            t = r.to_string();
        }
    }
    let mobile = t.contains("Mobile") || t.contains("Max-Q");
    for from in [" Max-Q", " Mobile", " Lite Hash Rate", " / "] {
        if let Some(p) = t.find(from).filter(|_| mobile || from == " Lite Hash Rate") {
            t.truncate(p);
        }
    }
    if mobile {
        t.push_str(" Laptop");
    }
    match t.strip_suffix(" Graphics") {
        Some(s) if s.starts_with("Radeon") && s.contains(|c: char| c.is_ascii_digit()) => s.to_string(),
        _ => t,
    }
}

fn memory(root: &Path) -> Memory {
    let info = fs::read_to_string(root.join("proc/meminfo")).unwrap_or_default();
    let get = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(':')?.split_whitespace().next()?.parse::<u64>().ok()).map(|kb| kb * 1024);
    let total = get("MemTotal").filter(|t| *t > 0);
    let used = total.zip(get("MemAvailable")).and_then(|(t, a)| t.checked_sub(a));
    let swap = get("SwapTotal");
    Memory { total, used, swap_total: swap, swap_used: swap.zip(get("SwapFree")).and_then(|(t, f)| t.checked_sub(f)), zram: zram(root), installed: None }
}

/// All zram devices in use as swap. `mm_stat`: data in, data compressed, memory taken, …
fn zram(root: &Path) -> Option<Zram> {
    let swaps = fs::read_to_string(root.join("proc/swaps")).ok()?;
    let names = swaps.lines().filter_map(|l| l.split_whitespace().next()?.strip_prefix("/dev/")).filter(|n| n.starts_with("zram"));
    let mut sum: Option<Zram> = None;
    for n in names {
        let stat = read(&root.join("sys/block").join(n).join("mm_stat"))?;
        let v: Vec<u64> = stat.split_whitespace().map_while(|x| x.parse().ok()).collect();
        let (holds, takes) = (*v.first()?, *v.get(2)?);
        let s = sum.get_or_insert(Zram { holds: 0, takes: 0 });
        s.holds += holds;
        s.takes += takes;
    }
    sum
}

/// The memory modules, from the firmware's table as udev publishes it to everybody (systemd 248 and
/// newer; the table itself is for root). The same place holds serial numbers: they are not read.
fn installed(udev: &str) -> Option<Installed> {
    let get = |k: String| udev.lines().find_map(|l| l.strip_prefix("E:")?.strip_prefix(k.as_str())?.strip_prefix('='));
    let slots: usize = get("MEMORY_ARRAY_NUM_DEVICES".into())?.parse().ok().filter(|n| (1..=256).contains(n))?;
    let of = |i: usize, f: &str| get(format!("MEMORY_DEVICE_{i}_{f}"));
    let filled: Vec<(usize, u64)> = (0..slots).filter_map(|i| Some((i, of(i, "SIZE")?.parse().ok().filter(|s| *s > 0)?))).collect();
    let first = filled.first()?.0;
    Some(Installed {
        total: filled.iter().map(|(_, s)| s).sum(),
        modules: filled.iter().map(|(_, s)| *s).collect(),
        slots,
        kind: of(first, "TYPE").filter(|t| *t != "Unknown").map(str::to_string),
        speed: of(first, "CONFIGURED_SPEED_MTS").or_else(|| of(first, "SPEED_MTS")).and_then(|s| s.parse().ok()),
    })
}

// -------------------------------------------------------------------------------------- disks

#[derive(Debug, PartialEq)]
struct Mount {
    /// "259:5"
    number: String,
    target: String,
    fs: String,
    source: String,
}

/// /proc/self/mountinfo; of two on the same place the later one is the visible one.
fn mounts(text: &str) -> Vec<Mount> {
    let mut v: Vec<Mount> = vec![];
    for l in text.lines() {
        let Some((a, b)) = l.split_once(" - ") else { continue };
        let (a, b): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
        let (Some(number), Some(target), Some(fs), Some(source)) = (a.get(2), a.get(4), b.first(), b.get(1)) else { continue };
        let target = unescape(target);
        v.retain(|m| m.target != target);
        v.push(Mount { number: number.to_string(), target, fs: fs.to_string(), source: unescape(source) });
    }
    v
}

/// Every mounted place, with its kind of file system.
pub fn mount_points(root: &Path) -> Vec<(PathBuf, String)> {
    mounts(&fs::read_to_string(root.join("proc/self/mountinfo")).unwrap_or_default()).into_iter().map(|m| (m.target.into(), m.fs)).collect()
}

/// (size, used) of the disk a folder lies on, as `df` counts them.
pub fn disk_of(root: &Path, p: &Path) -> Option<(u64, u64)> {
    let all = mounts(&fs::read_to_string(root.join("proc/self/mountinfo")).unwrap_or_default());
    let on = all.iter().filter(|m| p.starts_with(&m.target)).max_by_key(|m| m.target.len())?;
    df(root, &[on]).into_values().next().map(|d| (d.0, d.1))
}

/// "\040" → " " (blanks in mountinfo).
fn unescape(s: &str) -> String {
    ["\\040", "\\011", "\\012", "\\134"].iter().zip([" ", "\t", "\n", "\\"]).fold(s.to_string(), |s, (a, b)| s.replace(a, b))
}

/// The disks under a block device: a partition's disk, those under encryption, LVM or RAID.
fn whole(sys: &Path, name: &str, depth: u8) -> Vec<String> {
    let block = sys.join("block");
    if depth > 6 || name.is_empty() {
        return vec![];
    }
    if let Some(mapped) = name.strip_prefix("mapper/") {
        let dm = list(&block).into_iter().find(|d| read(&d.join("dm/name")).as_deref() == Some(mapped));
        return dm.map(|d| whole(sys, &file_name(&d), depth + 1)).unwrap_or_default();
    }
    if name.contains('/') {
        return vec![];
    }
    let here = block.join(name);
    if here.exists() {
        let mut v: Vec<String> = list(&here.join("slaves")).iter().flat_map(|s| whole(sys, &file_name(s), depth + 1)).collect();
        v.dedup();
        return if v.is_empty() { vec![name.to_string()] } else { v };
    }
    let disk = list(&block).into_iter().find(|d| d.join(name).is_dir());
    disk.map(|d| whole(sys, &file_name(&d), depth + 1)).unwrap_or_default()
}

/// A stick, a card or a disk in a USB case.
fn external(block: &Path) -> bool {
    read(&block.join("removable")).as_deref() == Some("1")
        || read(&block.join("device/type")).as_deref() == Some("SD")
        || fs::canonicalize(block).is_ok_and(|p| p.components().any(|c| c.as_os_str().to_string_lossy().starts_with("usb")))
}

fn disks(root: &Path) -> Vec<(Disk, Vec<PathBuf>)> {
    let sys = root.join("sys");
    let all = mounts(&fs::read_to_string(root.join("proc/self/mountinfo")).unwrap_or_default());
    let mut found: Vec<(Disk, Vec<PathBuf>)> = vec![];
    let mut seen: Vec<&str> = vec![];
    let mut order: Vec<&Mount> = all.iter().filter(|m| m.source.starts_with("/dev/")).collect();
    // "/" first, then the shortest path of a file system mounted in several places
    order.sort_by_key(|m| (m.target != "/", m.target.len()));
    let mut wanted: Vec<(usize, &Mount)> = vec![];
    for m in order {
        let boot = ["/boot", "/efi"].iter().any(|b| m.target.starts_with(b));
        if boot || seen.contains(&m.source.as_str()) {
            continue;
        }
        seen.push(&m.source);
        let mut on = whole(&sys, m.source.trim_start_matches("/dev/"), 0);
        if on.is_empty() {
            // "/dev/root": by its number
            let n = fs::read_link(sys.join("dev/block").join(&m.number)).ok().map(|l| file_name(&l)).unwrap_or_default();
            on = whole(&sys, &n, 0);
        }
        // several (RAID): the first stands for them
        let Some(dev) = on.into_iter().next().filter(|d| !["loop", "zram", "ram", "sr", "nbd"].iter().any(|p| d.starts_with(p))) else { continue };
        let block = sys.join("block").join(&dev);
        let system = m.target == "/";
        let i = match found.iter().position(|(d, _)| d.dev == dev) {
            Some(i) => i,
            None if !system && external(&block) => continue,
            None => {
                found.push(disk(&block, dev, system));
                found.len() - 1
            }
        };
        wanted.push((i, m));
    }
    // two questions, so that a sick disk does not take the answer for "/" with it
    let (first, rest): (Vec<&Mount>, Vec<&Mount>) = wanted.iter().map(|(_, m)| *m).partition(|m| m.target == "/");
    let mut answers = df(root, &first);
    answers.extend(df(root, &rest));
    for (i, m) in wanted {
        if let Some((size, used, available)) = answers.get(&m.target).copied() {
            found[i].0.spaces.push(Space { mount: m.target.clone(), fs: m.fs.clone(), size, used, available });
        }
    }
    found
}

/// The disk, and the places where its sensor may sit.
fn disk(block: &Path, dev: String, system: bool) -> (Disk, Vec<PathBuf>) {
    let device = block.join("device");
    let model = read(&device.join("model")).or_else(|| read(&device.join("name"))).map(|m| m.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut at: Vec<PathBuf> = fs::canonicalize(&device).into_iter().collect();
    // NVMe with several paths: the sensor sits at the controller, a link beside the disk
    at.extend(list(&device).into_iter().filter(|p| file_name(p).strip_prefix("nvme").is_some_and(|n| n.parse::<u32>().is_ok())).filter_map(|p| fs::canonicalize(p).ok()));
    let d = Disk {
        model,
        size: number::<u64>(&block.join("size")).filter(|s| *s > 0).map(|s| s * 512),
        ssd: read(&block.join("queue/rotational")).map(|r| r == "0"),
        system,
        spaces: vec![],
        temp: None,
        health: None,
        dev,
    };
    (d, at)
}

/// (size, used, available) per place, as `df` counts them.
fn df(root: &Path, on: &[&Mount]) -> HashMap<String, (u64, u64, u64)> {
    if on.is_empty() {
        return HashMap::new();
    }
    let text = if root == Path::new("/") {
        let mut a = vec!["-B1", "--output=size,used,avail,target", "--"];
        a.extend(on.iter().map(|m| m.target.as_str()));
        crate::system::output("df", &a, 5)
    } else {
        fs::read_to_string(root.join("df")).ok()
    };
    parse_df(&text.unwrap_or_default())
}

fn parse_df(text: &str) -> HashMap<String, (u64, u64, u64)> {
    let line = |l: &str| {
        let mut rest = l.trim();
        let mut next = || {
            let (a, b) = rest.split_once(char::is_whitespace)?;
            rest = b.trim_start();
            a.parse::<u64>().ok()
        };
        let n = (next()?, next()?, next()?);
        (n.0 > 0).then(|| (rest.to_string(), n))
    };
    text.lines().filter_map(line).collect()
}

// ------------------------------------------------------------------------------------ battery

/// One battery as its driver tells it. Energies in µWh, power in µW.
#[derive(Debug, Clone, Default, PartialEq)]
struct Cell1 {
    status: String,
    percent: Option<f64>,
    now: Option<f64>,
    full: Option<f64>,
    design: Option<f64>,
    power: Option<f64>,
}

fn cell(dir: &Path) -> Cell1 {
    let get = |f: &str| number::<f64>(&dir.join(f)).filter(|v| v.is_finite());
    // drivers count in energy (µWh) or in charge (µAh). One voltage turns all charges into energies,
    // so that several batteries can be added up and "time left" is exact for one
    let volt = get("voltage_min_design").or_else(|| get("voltage_now")).filter(|v| *v > 0.0).map_or(1.0, |v| v / 1e6);
    let both = |e: &str, c: &str| get(e).or_else(|| get(c).map(|c| c * volt));
    Cell1 {
        status: read(&dir.join("status")).unwrap_or_default(),
        percent: get("capacity").filter(|c| (0.0..=100.0).contains(c)),
        now: both("energy_now", "charge_now").filter(|v| *v >= 0.0),
        full: both("energy_full", "charge_full").filter(|v| *v > 0.0),
        design: both("energy_full_design", "charge_full_design").filter(|v| *v > 0.0),
        // some drivers count what flows out as negative
        power: both("power_now", "current_now").map(f64::abs),
    }
}

/// The sum of all, None as soon as one is unknown.
fn sum(cells: &[Cell1], f: fn(&Cell1) -> Option<f64>) -> Option<f64> {
    cells.iter().map(f).sum()
}

fn power(cells: &[Cell1]) -> Option<Power> {
    let any = |s: &str| cells.iter().any(|c| c.status == s);
    if any("Charging") {
        Some(Power::Charging)
    } else if any("Discharging") {
        // of two, one rests while the other works
        Some(Power::OnBattery)
    } else if any("Not charging") {
        Some(Power::Held)
    } else {
        any("Full").then_some(Power::Full)
    }
}

fn percent(cells: &[Cell1]) -> Option<f64> {
    let by_energy = sum(cells, |c| c.now).zip(sum(cells, |c| c.full)).map(|(n, f)| (n * 100.0 / f).min(100.0));
    match cells {
        [one] => one.percent.or(by_energy),
        _ => by_energy.or_else(|| sum(cells, |c| c.percent).map(|p| p / cells.len() as f64)),
    }
}

/// A new battery may hold a little more than promised; a tenth more, or next to nothing, is a wrong
/// number.
fn health(cells: &[Cell1]) -> Option<f64> {
    let h = sum(cells, |c| c.full)? * 100.0 / sum(cells, |c| c.design)?;
    (5.0..=110.0).contains(&h).then(|| h.min(100.0))
}

/// The power that flows, evened out over a minute; nothing before it was watched for [`SETTLE`].
#[derive(Default)]
struct Flow {
    power: Option<Power>,
    since: Option<Instant>,
    last: Option<Instant>,
    even: Option<f64>,
}

impl Flow {
    fn push(&mut self, at: Instant, power: Option<Power>, now: Option<f64>, gap: bool) -> Option<f64> {
        if gap || power != self.power {
            *self = Flow { power, ..Flow::default() };
        }
        let now = now.filter(|w| *w > 0.0)?;
        let since = *self.since.get_or_insert(at);
        let dt = self.last.replace(at).map_or(0.0, |l| at.duration_since(l).as_secs_f64());
        let k = 1.0 - (-dt / 60.0).exp();
        let even = self.even.map_or(now, |e| e + (now - e) * k);
        self.even = Some(even);
        (at.duration_since(since) >= SETTLE).then_some(even)
    }
}

/// How long `flow` needs for `energy`; less than a minute or more than two days is no answer.
fn time(energy: f64, flow: f64) -> Option<Duration> {
    let s = energy * 3600.0 / flow;
    (60.0..=172_800.0).contains(&s).then(|| Duration::from_secs(s as u64))
}

struct Watch {
    flow: Flow,
    history: Ring,
    limit: (bool, Option<u8>),
    looks: u32,
}

impl Default for Watch {
    fn default() -> Watch {
        // a day; a value a minute
        Watch { flow: Flow::default(), history: Ring::new(Duration::from_secs(86_400)), limit: (false, None), looks: 0 }
    }
}

impl Watch {
    fn look(&mut self, root: &Path, gap: bool) -> Option<Battery> {
        let dirs = batteries(root);
        if dirs.is_empty() {
            *self = Watch::default();
            return None;
        }
        // on some laptops this one asks the embedded controller: once a minute is enough
        if self.looks.is_multiple_of(12) {
            let files: Vec<PathBuf> = dirs.iter().map(|d| d.join("charge_control_end_threshold")).filter(|f| f.exists()).collect();
            self.limit = (!files.is_empty(), files.iter().find_map(|f| number::<u8>(f)).filter(|l| (1..=100).contains(l)));
        }
        self.looks = self.looks.wrapping_add(1);
        let cells: Vec<Cell1> = dirs.iter().map(|d| cell(d)).collect();
        Some(self.judge(&cells, Instant::now(), SystemTime::now(), gap))
    }

    fn judge(&mut self, cells: &[Cell1], at: Instant, wall: SystemTime, gap: bool) -> Battery {
        let (power, percent) = (power(cells), percent(cells));
        if power == Some(Power::OnBattery) {
            if self.flow.power != power {
                self.history.v.clear();
            }
            let due = |(t, v): &(SystemTime, Option<f64>)| *v != percent || wall.duration_since(*t).is_ok_and(|d| d.as_secs() >= 60);
            if gap || self.history.v.back().is_none_or(due) {
                self.history.push(wall, percent, gap);
            }
        }
        // an idle one of two gives 0; one that says nothing leaves the sum unknown
        let flow = self.flow.push(at, power, sum(cells, |c| c.power), gap);
        let (now, full) = (sum(cells, |c| c.now), sum(cells, |c| c.full));
        let left = match power {
            Some(Power::OnBattery) => now.zip(flow).and_then(|(n, f)| time(n, f)),
            Some(Power::Charging) => {
                let goal = full.map(|f| f * f64::from(self.limit.1.unwrap_or(100)) / 100.0);
                goal.zip(now).zip(flow).and_then(|((g, n), f)| time(g - n, f))
            }
            _ => None,
        };
        Battery { count: cells.len(), percent, power, health: health(cells), left, limits: self.limit.0, limit: self.limit.1, history: self.history.points() }
    }
}

// ----------------------------------------------------------------------- who uses the memory

/// A program (all its processes together) and the memory it uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryUser {
    /// "Brave", "kwin_wayland"
    pub name: String,
    /// its desktop file without ".desktop" (for the icon and the translated name)
    pub desktop: Option<String>,
    pub bytes: u64,
    /// Shared memory counted once (PSS). False = a process of another user among them, whose own
    /// figure counts what it shares in full: "about".
    pub exact: bool,
    pub processes: usize,
}

/// The `n` programs that use the most memory now. Takes some 50 to 150 ms: call it from a thread of
/// its own when somebody asks, not over and over.
pub fn top_memory(n: usize) -> Vec<MemoryUser> {
    top_memory_in(&root(), n)
}

/// How much memory this PC has: what is built in, else what the system sees.
pub fn memory_size() -> Option<u64> {
    let r = root();
    let built_in = fs::read_to_string(r.join("run/udev/data/+dmi:id")).ok().and_then(|t| installed(&t));
    built_in.map(|i| i.total).or(memory(&r).total)
}

/// Something whose use is asked for: found by its unit, else by its program.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Wanted {
    /// the desktop ids its unit may have ("discord")
    pub ids: Vec<String>,
    /// a service of the person ("syncthing.service"): what runs in it
    pub service: Option<String>,
    /// the name of its program, when that says which one it is
    pub program: Option<String>,
}

/// What it uses now, all its processes together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub bytes: u64,
    /// see [`MemoryUser::exact`]
    pub exact: bool,
    pub processes: usize,
}

/// What each of these uses now; None: it does not run. As costly as [`top_memory`].
pub fn usage(root: &Path, wanted: &[Wanted]) -> Vec<Option<Usage>> {
    let proc_ = root.join("proc");
    let all = processes(&proc_);
    let mains = mains(&all);
    let mut groups: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for pid in all.keys() {
        groups.entry(owner(*pid, &all, &mains)).or_default().push(*pid);
    }
    let names: BTreeMap<u32, String> = all.iter().map(|(p, x)| (*p, program(&proc_.join(p.to_string()), &x.comm))).collect();
    let apps = Apps::read(root);
    let of = |w: &Wanted| -> Vec<u32> {
        if let Some(s) = &w.service {
            // (a launcher's service also holds the apps it started: those are not the service)
            let main = |g: &str| mains.get(g).copied();
            let app = |p: u32| groups.values().find(|v| v.contains(&p)).is_some_and(|v| v.iter().any(|x| apps.of_program(&names[x]).is_some()));
            return all.iter().filter(|(p, x)| x.group.rsplit('/').next() == Some(s) && (main(&x.group) == Some(**p) || !app(**p))).map(|(p, _)| *p).collect();
        }
        let by_id = |unit: &str| unit_ids(unit).iter().any(|u| w.ids.iter().any(|i| i.eq_ignore_ascii_case(u)));
        let by_program = |pids: &[u32]| w.program.as_ref().is_some_and(|n| pids.iter().any(|p| names[p].eq_ignore_ascii_case(n)));
        groups.iter().filter(|(unit, pids)| by_id(unit) || by_program(pids)).flat_map(|(_, pids)| pids.iter().copied()).collect()
    };
    wanted
        .iter()
        .map(|w| {
            let pids = of(w);
            let pss: Vec<Option<u64>> = pids.iter().map(|p| pss(&proc_.join(p.to_string()))).collect();
            let bytes = pss.iter().zip(&pids).map(|(s, p)| s.unwrap_or(all[p].rss)).sum();
            (!pids.is_empty()).then(|| Usage { bytes, exact: pss.iter().all(Option::is_some), processes: pids.len() })
        })
        .collect()
}

fn processes(proc_: &Path) -> BTreeMap<u32, Process> {
    let pids = fs::read_dir(proc_).map(|r| r.flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok()).collect::<Vec<_>>()).unwrap_or_default();
    pids.into_iter().filter_map(|p| Some((p, process(&proc_.join(p.to_string()))?))).collect()
}

struct Process {
    parent: u32,
    comm: String,
    group: String,
    rss: u64,
}

fn process(dir: &Path) -> Option<Process> {
    let status = fs::read_to_string(dir.join("status")).ok()?;
    let get = |k: &str| status.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(':')).map(str::trim);
    // the kernel's own threads have none
    let rss = get("VmRSS")?.split_whitespace().next()?.parse::<u64>().ok()? * 1024;
    let group = fs::read_to_string(dir.join("cgroup")).unwrap_or_default();
    let group = group.lines().find_map(|l| l.strip_prefix("0::")).unwrap_or_default().to_string();
    Some(Process { parent: get("PPid")?.parse().ok()?, comm: get("Name")?.to_string(), group, rss })
}

/// The app's unit in a cgroup path: "app-org.kde.kate-1234.scope".
fn app_unit(group: &str) -> Option<&str> {
    group.split('/').rev().find(|p| p.starts_with("app-") && (p.ends_with(".scope") || p.ends_with(".service")))
}

/// Which program a process belongs to: the app's unit when the desktop made one (its own, or that of
/// the process that started it), else the topmost process that started it inside its service. A
/// launcher's service holds every app it starts: there each child is a program of its own.
fn owner(pid: u32, all: &BTreeMap<u32, Process>, mains: &HashMap<&str, u32>) -> String {
    let (mut at, mut below) = (pid, pid);
    for _ in 0..64 {
        let Some(p) = all.get(&at) else { break };
        if let Some(u) = app_unit(&p.group) {
            return u.to_string();
        }
        match all.get(&p.parent) {
            Some(up) if up.group == p.group || app_unit(&up.group).is_some() => {
                below = at;
                at = p.parent;
            }
            _ => break,
        }
    }
    let main = all.get(&at).is_some_and(|p| mains.get(p.group.as_str()) == Some(&at));
    format!("pid {}", if main { below } else { at })
}

/// Per cgroup the process that was started from outside; of several the first (the others lost their
/// parent and were handed over).
fn mains(all: &BTreeMap<u32, Process>) -> HashMap<&str, u32> {
    let mut m = HashMap::new();
    for (pid, p) in all {
        if all.get(&p.parent).is_none_or(|up| up.group != p.group) {
            m.entry(p.group.as_str()).or_insert(*pid);
        }
    }
    m
}

fn top_memory_in(root: &Path, n: usize) -> Vec<MemoryUser> {
    let proc_ = root.join("proc");
    let all = processes(&proc_);
    let mains = mains(&all);
    let mut groups: HashMap<String, Vec<u32>> = HashMap::new();
    for pid in all.keys() {
        groups.entry(owner(*pid, &all, &mains)).or_default().push(*pid);
    }
    let apps = Apps::read(root);
    // programs of one name are one (a browser started twice)
    let mut named: HashMap<String, (Option<String>, Vec<u32>)> = HashMap::new();
    for (unit, mut pids) in groups {
        pids.sort_by_key(|p| std::cmp::Reverse(all[p].rss));
        let (name, id) = apps.name(&unit, pids.iter().map(|p| program(&proc_.join(p.to_string()), &all[p].comm)));
        let e = named.entry(name).or_default();
        e.0 = e.0.take().or(id);
        e.1.extend(pids);
    }
    let rss = |pids: &[u32]| pids.iter().map(|p| all[p].rss).sum::<u64>();
    let mut v: Vec<_> = named.into_iter().collect();
    v.sort_by_key(|(name, (_, pids))| (std::cmp::Reverse(rss(pids)), name.clone()));
    // the exact figure costs more: only for those that can still be among the first
    v.truncate(n * 2 + 4);
    let mut v: Vec<MemoryUser> = v
        .into_iter()
        .map(|(name, (desktop, pids))| {
            let pss: Vec<Option<u64>> = pids.iter().map(|p| pss(&proc_.join(p.to_string()))).collect();
            let bytes = pss.iter().zip(&pids).map(|(s, p)| s.unwrap_or(all[p].rss)).sum();
            MemoryUser { name, desktop, bytes, exact: pss.iter().all(Option::is_some), processes: pids.len() }
        })
        .collect();
    v.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    v.truncate(n);
    v
}

fn pss(dir: &Path) -> Option<u64> {
    let t = fs::read_to_string(dir.join("smaps_rollup")).ok()?;
    t.lines().find_map(|l| l.strip_prefix("Pss:")?.split_whitespace().next()?.parse::<u64>().ok()).map(|kb| kb * 1024)
}

/// The name of the program a process runs: its file, or for an interpreter what it interprets. Of the
/// command line only that one file name is used: the rest may hold anything.
fn program(dir: &Path, comm: &str) -> String {
    let base = |s: &str| s.rsplit(['/', '\\']).next().unwrap_or(s).to_string();
    let args = || -> Vec<String> { fs::read(dir.join("cmdline")).map(|b| b.split(|c| *c == 0).map(|a| String::from_utf8_lossy(a).to_string()).collect()).unwrap_or_default() };
    let Ok(exe) = fs::read_link(dir.join("exe")) else {
        // not ours to see (another user's, or one with extra rights). The kernel keeps 15 letters of
        // the name; the command line has the rest
        return args().first().map(|a| base(a)).filter(|n| comm.len() == 15 && n.starts_with(comm)).unwrap_or(comm.to_string());
    };
    let exe = file_name(&exe).trim_end_matches(" (deleted)").to_string();
    let cut = |s: String| [".exe", ".py", ".sh", ".js", ".jar"].iter().find_map(|x| s.strip_suffix(x)).unwrap_or(&s).to_string();
    if exe.starts_with("wine") {
        // "Z:\games\Game.exe"
        return args().first().map(|a| cut(base(a))).filter(|n| !n.is_empty()).unwrap_or(exe);
    }
    if ["python", "bash", "sh", "node", "java", "perl", "ruby", "electron"].iter().any(|i| exe.strip_prefix(i).is_some_and(|r| r.chars().all(|c| c.is_ascii_digit() || c == '.'))) {
        let script = args().into_iter().skip(1).find(|a| a.contains('/') && !a.starts_with('-'));
        // "/usr/lib/code/app.asar": the directory says what it is
        let named = script.map(|s| if s.ends_with("app.asar") { base(s.trim_end_matches("/app.asar").trim_end_matches("/resources")) } else { cut(base(&s)) });
        return named.filter(|n| !n.is_empty()).unwrap_or(exe);
    }
    exe
}

/// What the installed desktop files call the programs.
pub(crate) struct Apps(Vec<App>);

struct App {
    id: String,
    name: String,
    /// the program it starts ("brave"); empty for one that starts something inside another program (a
    /// web app, a Steam game) or that menus do not show (a helper)
    program: String,
}

impl Apps {
    pub(crate) fn read(root: &Path) -> Apps {
        let mut dirs = vec![];
        if root == Path::new("/") {
            let home = crate::data::home().join(".local/share");
            dirs.extend([home.join("applications"), home.join("flatpak/exports/share/applications")]);
        }
        dirs.extend(["usr/local/share/applications", "usr/share/applications", "var/lib/flatpak/exports/share/applications"].map(|d| root.join(d)));
        let files = dirs.iter().flat_map(|d| list(d)).filter(|f| f.extension().is_some_and(|x| x == "desktop"));
        Apps(files.filter_map(|f| App::parse(f.file_stem()?.to_str()?, &fs::read_to_string(&f).ok()?)).collect())
    }

    /// (name, desktop file) of a program: by its unit, else by the largest of its processes that has a
    /// desktop file, else the largest one's own name.
    fn name(&self, unit: &str, programs: impl Iterator<Item = String>) -> (String, Option<String>) {
        let known = |a: &App| (a.name.clone(), Some(a.id.clone()));
        if let Some(a) = unit_ids(unit).iter().find_map(|id| self.0.iter().find(|a| a.id.eq_ignore_ascii_case(id))) {
            return known(a);
        }
        let programs: Vec<String> = programs.collect();
        if let Some(a) = programs.iter().find_map(|p| self.of_program(p)) {
            return known(a);
        }
        (programs.into_iter().next().unwrap_or_default(), None)
    }

    /// (name, desktop file) of a desktop file's id.
    pub(crate) fn by_id(&self, id: &str) -> Option<(String, String)> {
        self.0.iter().find(|a| a.id.eq_ignore_ascii_case(id)).map(|a| (a.name.clone(), a.id.clone()))
    }

    /// The same of the program with that file name.
    pub(crate) fn by_program(&self, p: &str) -> Option<(String, String)> {
        self.of_program(p).map(|a| (a.name.clone(), a.id.clone()))
    }

    fn of_program(&self, p: &str) -> Option<&App> {
        let mine = |a: &&App| !p.is_empty() && a.program.eq_ignore_ascii_case(p);
        let last = |a: &App| a.id.rsplit('.').next().is_some_and(|l| l.eq_ignore_ascii_case(p));
        self.0.iter().filter(mine).min_by_key(|a| (!last(a), a.id.len()))
    }
}

impl App {
    fn parse(id: &str, text: &str) -> Option<App> {
        let entry = text.lines().map(str::trim).skip_while(|l| *l != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('['));
        let (mut name, mut exec, mut hidden) = (None, "", false);
        for l in entry {
            match l.split_once('=').map(|(k, v)| (k.trim(), v.trim())) {
                Some(("Name", v)) => name = Some(v.to_string()),
                Some(("Exec", v)) => exec = v,
                Some(("NoDisplay", v)) => hidden = v == "true",
                _ => {}
            }
        }
        let inside = ["://", "--app", "--profile-directory", "flatpak run"].iter().any(|x| exec.contains(x));
        let word = exec.split_whitespace().map(|w| w.trim_matches('"')).find(|w| !w.ends_with("env") && !w.contains('='));
        let program = word.filter(|_| !inside && !hidden).and_then(|w| w.rsplit('/').next()).unwrap_or_default().to_string();
        Some(App { id: id.to_string(), name: name.filter(|n| !n.is_empty())?, program })
    }
}

/// The desktop ids a unit may stand for: "app-flatpak-com.spotify.Client-123.scope" →
/// "flatpak-com.spotify.Client", "com.spotify.Client".
pub(crate) fn unit_ids(unit: &str) -> Vec<String> {
    let Some(u) = unit.strip_prefix("app-") else { return vec![] };
    let u = match (u.strip_suffix(".scope"), u.strip_suffix(".service")) {
        (Some(s), _) => s.rsplit_once('-').map_or(s, |(a, _)| a),
        (_, Some(s)) => s.split('@').next().unwrap_or(s),
        _ => return vec![],
    };
    // (the launcher's name comes before the first plain "-"; one inside a name is written "\x2d")
    [Some(u), u.split_once('-').map(|(_, r)| r)].into_iter().flatten().map(|s| s.replace("\\x2d", "-")).collect()
}

// -------------------------------------------------------------------------------------- tests

/// Made-up machines for the tests of this module and of shape.rs.
#[cfg(test)]
pub(crate) mod fake {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    pub struct Tree(crate::scratch::Scratch);

    impl Tree {
        pub fn new() -> Tree {
            Tree(crate::scratch::Scratch::new("live"))
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
        pub fn file(self, p: &str, text: &str) -> Tree {
            let p = self.0.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, format!("{text}\n")).unwrap();
            self
        }
        pub fn files(self, dir: &str, files: &[(&str, &str)]) -> Tree {
            files.iter().fold(self, |t, (f, c)| t.file(&format!("{dir}/{f}"), c))
        }
        pub fn link(self, p: &str, to: &str) -> Tree {
            let p = self.0.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            let _ = fs::remove_file(&p);
            symlink(to, p).unwrap();
            self
        }
        /// A PCI device with its place under /sys/devices, and the sensor in it (`hwmon/hwmon3/…`).
        pub fn pci(self, addr: &str, files: &[(&str, &str)]) -> Tree {
            let dir = format!("sys/devices/pci0000:00/{addr}");
            let mut t = self.files(&dir, files).link(&format!("sys/bus/pci/devices/{addr}"), &format!("../../../devices/pci0000:00/{addr}"));
            for (f, _) in files {
                if let Some(h) = f.strip_prefix("hwmon/").and_then(|r| r.split('/').next()) {
                    t = t.link(&format!("{dir}/hwmon/{h}/device"), "../..").link(&format!("sys/class/hwmon/{h}"), &format!("../../devices/pci0000:00/{addr}/hwmon/{h}"));
                }
            }
            t
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Tree;
    use super::*;

    fn wait(l: &Live, done: impl Fn(&Values) -> bool) -> Values {
        let t = Instant::now();
        loop {
            let v = l.latest();
            if (!l.pending() && done(&v)) || t.elapsed() > Duration::from_secs(5) {
                return v;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn nvme(t: Tree) -> Tree {
        let ctrl = "sys/devices/pci0000:00/0000:04:00.0/nvme/nvme0";
        t.files(ctrl, &[("model", "Samsung SSD 990 PRO 1TB   "), ("hwmon1/name", "nvme"), ("hwmon1/temp1_input", "41850"), ("hwmon1/temp1_label", "Composite"), ("hwmon1/temp1_max", "81850")])
            .link(&format!("{ctrl}/hwmon1/device"), "..")
            .link("sys/class/hwmon/hwmon1", "../../devices/pci0000:00/0000:04:00.0/nvme/nvme0/hwmon1")
            .files(&format!("{ctrl}/nvme0n1"), &[("size", "1953525168"), ("queue/rotational", "0"), ("removable", "0"), ("nvme0n1p2/partition", "2"), ("nvme0n1p3/partition", "3")])
            .link(&format!("{ctrl}/nvme0n1/device"), "..")
            .link("sys/block/nvme0n1", "../devices/pci0000:00/0000:04:00.0/nvme/nvme0/nvme0n1")
    }

    #[test]
    fn a_whole_laptop_with_its_card_asleep() {
        let t = Tree::new()
            .file("sys/class/dmi/id/chassis_type", "10")
            .file("proc/cpuinfo", "model name\t: AMD Ryzen 7 8845HS w/ Radeon 780M Graphics")
            .file("proc/stat", "cpu  120 0 30 850 0 0 0 0 0 0\ncpu0 1 1 1 1")
            .file("sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq", "1400000")
            .file("sys/devices/system/cpu/cpufreq/policy1/scaling_cur_freq", "4850000")
            .file("proc/meminfo", "MemTotal: 15900000 kB\nMemAvailable: 9900000 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB")
            .file("proc/self/mountinfo", "43 1 0:37 /@ / rw shared:1 - btrfs /dev/nvme0n1p2 rw")
            .file("df", "1B-blocks Used Avail Mounted on\n510000000000 210000000000 295000000000 /")
            .files("sys/devices/platform/k10temp/hwmon/hwmon0", &[("name", "k10temp"), ("temp1_input", "64000"), ("temp1_label", "Tctl")])
            .link("sys/class/hwmon/hwmon0", "../../devices/platform/k10temp/hwmon/hwmon0")
            .files("sys/devices/platform/asus/hwmon/hwmon4", &[("name", "asus"), ("fan1_input", "2400"), ("fan1_label", "cpu_fan"), ("fan2_input", "0"), ("fan2_label", "gpu_fan")])
            .link("sys/class/hwmon/hwmon4", "../../devices/platform/asus/hwmon/hwmon4")
            .pci("0000:01:00.0", &[("class", "0x030000"), ("vendor", "0x10de"), ("device", "0x28e0"), ("power/control", "auto"), ("power/runtime_status", "suspended"), ("power_state", "D3cold"), ("nvidia-smi", "45, 50, 30, 12, 100, 8188")])
            .link("sys/devices/pci0000:00/0000:01:00.0/driver", "../../../bus/pci/drivers/nvidia")
            .files("sys/class/power_supply/BAT0", &[("type", "Battery"), ("present", "1"), ("status", "Discharging"), ("capacity", "76"), ("energy_now", "38000000"), ("energy_full", "50000000"), ("energy_full_design", "56000000"), ("power_now", "9500000"), ("charge_control_end_threshold", "80")]);
        let t = nvme(t);
        let l = Live::of(t.path());
        let v = wait(&l, |v| v.cpu.load.is_some() && v.cpu.temp.is_some() && !v.cpu.history.is_empty());
        assert_eq!(v.cpu.name.as_deref(), Some("Ryzen 7 8845HS"));
        assert_eq!((v.cpu.load, v.cpu.ghz), (Some(15.0), Some(4.85)));
        assert_eq!(v.cpu.temp, Some(Temp { celsius: 64.0, warm: Some(85.0), limit: Some(95.0), by_design: true, heat: Heat::Normal }));
        assert_eq!(v.cpu.history.last().unwrap().value, Some(64.0));
        assert_eq!(v.cpu.loads.last().unwrap().value, Some(15.0));
        let g = &v.gpus[0];
        assert_eq!((g.state, g.separate, g.driver.as_deref()), (State::Asleep, Some(true), Some("nvidia")));
        assert_eq!((g.temp, g.load, g.vram_used, g.fan), (None, None, None, None), "not asked");
        assert!(g.history.is_empty());
        assert_eq!((v.memory.used, v.memory.swap_total, v.memory.zram, &v.memory.installed), (Some(6_000_000 * 1024), Some(0), None, &None));
        let d = v.system_disk().unwrap();
        assert_eq!((d.model.as_deref(), d.ssd, d.size, d.health), (Some("Samsung SSD 990 PRO 1TB"), Some(true), Some(1953525168 * 512), None));
        assert_eq!(d.temp.unwrap().celsius, 41.85);
        assert_eq!(d.spaces[0], Space { mount: "/".into(), fs: "btrfs".into(), size: 510000000000, used: 210000000000, available: 295000000000 });
        assert!((d.spaces[0].percent().unwrap() - 41.58).abs() < 0.01, "of what can be used");
        let b = v.battery.unwrap();
        assert_eq!((b.percent, b.power, b.left, b.limits, b.limit), (Some(76.0), Some(Power::OnBattery), None, true, Some(80)));
        assert_eq!(b.health.unwrap().round(), 89.0);
        assert_eq!(b.history.len(), 1);
        assert_eq!(v.fans.case_reported, Some(true));
        let f: Vec<_> = v.fans.list.iter().filter(|f| f.whose == Whose::Laptop).map(|f| (f.name.key, f.speed, f.stopped)).collect();
        assert_eq!(f, [("cpu_fan", Some(Speed::Rpm(2400.0)), false), ("gpu_fan", Some(Speed::Rpm(0.0)), true)]);
        assert!(v.fans.list.iter().any(|f| f.whose == Whose::Graphics && f.speed.is_none() && !f.stopped), "asleep is not \"stopped\"");
    }

    #[test]
    fn an_amd_card_at_rest_and_a_board_that_says_nothing() {
        let card = [
            ("class", "0x030000"),
            ("vendor", "0x1002"),
            ("device", "0xffff"),
            ("gpu_busy_percent", "3"),
            ("mem_info_vram_total", "17095983104"),
            ("mem_info_vram_used", "2321158144"),
            ("hwmon/hwmon3/name", "amdgpu"),
            ("hwmon/hwmon3/temp1_input", "38000"),
            ("hwmon/hwmon3/temp1_label", "edge"),
            ("hwmon/hwmon3/fan1_input", "0"),
        ];
        let t = Tree::new().file("sys/class/dmi/id/chassis_type", "3").pci("0000:03:00.0", &card);
        let l = Live::of(t.path());
        // (the history may start one look after the first value)
        let v = wait(&l, |v| v.gpus.first().is_some_and(|g| g.temp.is_some() && !g.history.is_empty()));
        let g = v.main_gpu().unwrap();
        assert_eq!((g.separate, g.state, g.load), (Some(true), State::Ok, Some(3.0)));
        assert_eq!((g.vram_used, g.vram_total), (Some(2321158144), Some(17095983104)));
        assert_eq!(g.fan, Some(Speed::Rpm(0.0)));
        assert!(g.fan.unwrap().stopped());
        assert_eq!((v.fans.list.len(), v.fans.case_reported), (1, Some(false)));
        // everything else is missing on this machine: None, no zeros
        assert_eq!((v.cpu, v.memory, v.battery, v.disks), (Cpu::default(), Memory::default(), None, vec![]));
        // it falls asleep: known before the next visit
        fs::create_dir_all(t.path().join("sys/devices/pci0000:00/0000:03:00.0/power")).unwrap();
        fs::write(t.path().join("sys/devices/pci0000:00/0000:03:00.0/power/runtime_status"), "suspended").unwrap();
        std::thread::sleep(EVERY + Duration::from_millis(300));
        let g = l.latest().gpus.remove(0);
        assert_eq!((g.state, g.temp, g.load), (State::Asleep, None, None));
        assert_eq!(g.history.last().unwrap().value, None, "a gap");
        assert_eq!(g.loads.last().unwrap().value, None, "a gap");
    }

    #[test]
    fn a_sleeping_card_is_not_touched() {
        // pipes instead of files: whoever opened one would hang
        let asleep = [("class", "0x030000"), ("vendor", "0x1002"), ("power/runtime_status", "suspended"), ("power_state", "D3hot"), ("hwmon/hwmon1/name", "amdgpu")];
        let t = Tree::new().pci("0000:03:00.0", &asleep);
        let dev = t.path().join("sys/devices/pci0000:00/0000:03:00.0");
        for f in ["gpu_busy_percent", "mem_info_vram_total", "mem_info_vram_used", "board_info", "config", "hwmon/hwmon1/temp1_input", "hwmon/hwmon1/temp1_label", "hwmon/hwmon1/temp1_crit", "hwmon/hwmon1/fan1_input", "hwmon/hwmon1/in1_input"] {
            assert!(std::process::Command::new("mkfifo").arg(dev.join(f)).status().unwrap().success());
        }
        assert!(!crate::shape::detect(t.path()).gpu, "in1_input: part of the processor");
        let l = Live::of(t.path());
        let v = wait(&l, |v| !v.gpus.is_empty());
        assert!(!l.pending(), "every thread came back");
        assert_eq!((v.gpus[0].state, l.sensors.latest()[0].state), (State::Asleep, State::Asleep));
    }

    #[test]
    fn a_part_that_hangs_holds_up_nobody() {
        let t = Tree::new().file("proc/meminfo", "MemTotal: 1000 kB\nMemAvailable: 400 kB").files("sys/class/power_supply/BAT0", &[("type", "Battery")]);
        let pipe = t.path().join("sys/class/power_supply/BAT0/capacity");
        assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
        let l = Live::of(t.path());
        std::thread::sleep(Duration::from_millis(400));
        let v = l.latest();
        assert_eq!((v.memory.used, v.battery), (Some(600 * 1024), None));
        assert!(l.pending());
        l.sh.parts().battery.asked = Some(Instant::now() - STUCK * 2);
        assert!(!l.sh.parts().battery.waiting(), "given up on");
        let began = Instant::now();
        drop(l);
        assert!(began.elapsed() < Duration::from_millis(200));
        let _ = fs::OpenOptions::new().write(true).open(&pipe);
    }

    #[test]
    fn nothing_is_read_while_nobody_looks() {
        let t = Tree::new().file("proc/meminfo", "MemTotal: 1000 kB\nMemAvailable: 400 kB");
        let l = Live::of(t.path());
        std::thread::sleep(Duration::from_millis(300));
        l.set_visible(false);
        let t = t.file("proc/meminfo", "MemTotal: 1000 kB\nMemAvailable: 100 kB");
        std::thread::sleep(EVERY + Duration::from_millis(300));
        assert_eq!(l.latest().memory.used, Some(600 * 1024));
        l.set_visible(true);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(l.latest().memory.used, Some(900 * 1024));
        drop((l, t));
    }

    #[test]
    fn load_needs_two_looks() {
        assert_eq!(cpu_times("cpu  10 0 10 70 10 0 0 0 5 0\n"), Some((20, 100)));
        assert_eq!(cpu_times("cpu0 1 2 3 4"), None);
        let t = Tree::new().file("proc/stat", "cpu  10 0 10 70 10 0 0 0 0 0");
        let mut last = None;
        assert_eq!(cpu_load(t.path(), &mut last), None);
        let t = t.file("proc/stat", "cpu  40 0 10 130 20 0 0 0 0 0");
        assert_eq!(cpu_load(t.path(), &mut last), Some(30.0));
        // long ago: a new start
        last = Some((Instant::now() - Duration::from_secs(60), 0, 0));
        assert_eq!(cpu_load(t.path(), &mut last), None);
    }

    #[test]
    fn names_as_people_say_them() {
        for (full, short) in [
            ("AMD Ryzen 7 9800X3D 8-Core Processor", "Ryzen 7 9800X3D"),
            ("AMD Ryzen 7 8845HS w/ Radeon 780M Graphics", "Ryzen 7 8845HS"),
            ("AMD Ryzen 7 5700U with Radeon Graphics", "Ryzen 7 5700U"),
            ("12th Gen Intel(R) Core(TM) i7-12700H", "Core i7-12700H"),
            ("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz", "Core i7-8700K"),
            ("Intel(R) Core(TM) Ultra 5 125U", "Core Ultra 5 125U"),
            ("Intel(R) Xeon(R) CPU E5-2670 v3 @ 2.30GHz", "Xeon E5-2670 v3"),
            ("Intel(R) N100", "Intel N100"),
            ("AMD Custom APU 0405", "Custom APU 0405"),
            ("QEMU Virtual CPU version 2.5+", "QEMU Virtual CPU version 2.5+"),
        ] {
            assert_eq!(cpu_name(full), short);
        }
        for (full, short) in [
            ("AMD Radeon RX 9070 XT", "Radeon RX 9070 XT"),
            ("AMD Radeon 780M Graphics", "Radeon 780M"),
            ("AMD Radeon Graphics", "Radeon Graphics"),
            ("Advanced Micro Devices, Inc. [AMD/ATI] Navi 48 [Radeon RX 9070/9070 XT/9070 GRE]", "Radeon RX 9070/9070 XT/9070 GRE"),
            ("Advanced Micro Devices, Inc. [AMD/ATI] HawkPoint1", "HawkPoint1"),
            ("NVIDIA Corporation AD104 [GeForce RTX 4070]", "GeForce RTX 4070"),
            ("NVIDIA Corporation AD107M [GeForce RTX 4060 Max-Q / Mobile]", "GeForce RTX 4060 Laptop"),
            ("NVIDIA Corporation GA106M [GeForce RTX 3060 Mobile / Max-Q]", "GeForce RTX 3060 Laptop"),
            ("NVIDIA Corporation GA106 [GeForce RTX 3060 Lite Hash Rate]", "GeForce RTX 3060"),
            ("Intel Corporation Alder Lake-P GT2 [Iris Xe Graphics]", "Iris Xe Graphics"),
            ("Intel Corporation Meteor Lake-P [Intel Arc Graphics]", "Arc Graphics"),
            ("Intel Corporation Meteor Lake-P [Intel Graphics]", "Intel Graphics"),
        ] {
            assert_eq!(gpu_name(full), short);
        }
        assert_eq!(amd_lookup("# v\n1.0.0\n7550,\tC0,\tAMD Radeon RX 9070 XT\n", "7550", "C0").as_deref(), Some("AMD Radeon RX 9070 XT"));
        assert_eq!(amd_lookup("7550,\tC0,\tAMD Radeon RX 9070 XT\n", "7550", "C1"), None);
    }

    #[test]
    fn memory_with_zram_and_the_modules() {
        let t = Tree::new()
            .file("proc/meminfo", "MemTotal:       48914360 kB\nMemFree: 1 kB\nMemAvailable:   30091180 kB\nSwapTotal:      48913404 kB\nSwapFree:       43267160 kB")
            .file("proc/swaps", "Filename\tType\tSize\tUsed\tPriority\n/dev/zram0  partition\t48913404\t5646244\t100")
            .file("sys/block/zram0/mm_stat", "5405122560 2201483124 2273181696        0 2615205888    15831        4   162792   168216");
        let m = memory(t.path());
        assert_eq!((m.total, m.used, m.swap_used), (Some(48914360 * 1024), Some(18823180 * 1024), Some(5646244 * 1024)));
        assert_eq!(m.zram, Some(Zram { holds: 5405122560, takes: 2273181696 }));
        assert_eq!(memory(Tree::new().path()), Memory::default());
        let udev = "E:MEMORY_ARRAY_NUM_DEVICES=4\nE:MEMORY_DEVICE_0_PRESENT=0\nE:MEMORY_DEVICE_0_TYPE=Unknown\nE:MEMORY_DEVICE_1_SIZE=25769803776\nE:MEMORY_DEVICE_1_TYPE=DDR5\nE:MEMORY_DEVICE_1_SPEED_MTS=6400\nE:MEMORY_DEVICE_1_CONFIGURED_SPEED_MTS=6000\nE:MEMORY_DEVICE_3_SIZE=25769803776";
        let i = installed(udev).unwrap();
        assert_eq!((i.total, i.modules.len(), i.slots, i.kind.as_deref(), i.speed), (48 << 30, 2, 4, Some("DDR5"), Some(6000)));
        assert_eq!(installed("E:ID_VENDOR=x"), None);
    }

    #[test]
    fn disks_under_everything() {
        let t = Tree::new()
            .file(
                "proc/self/mountinfo",
                "1 1 0:37 /@home /home rw - btrfs /dev/mapper/luks-1 rw\n2 1 0:37 /@ / rw shared:1 - btrfs /dev/mapper/luks-1 rw\n3 1 259:1 / /boot/efi rw - vfat /dev/nvme0n1p1 rw\n4 1 8:1 / /mnt/big\\040disk rw - ext4 /dev/sda1 rw\n5 1 8:17 / /run/media/x rw - exfat /dev/sdb1 rw\n6 1 0:57 / /tmp rw - tmpfs tmpfs rw\n7 1 0:99 / /net rw - nfs4 host:/x rw\n8 1 7:0 / /snap rw - squashfs /dev/loop0 ro",
            )
            .file("df", "header\n1000 400 500 /\n9000 1000 7000 /mnt/big disk\n5 5 5 /run/media/x")
            .file("sys/block/dm-0/dm/name", "luks-1")
            .file("sys/block/dm-0/slaves/nvme0n1p2/partition", "2")
            .file("sys/block/loop0/size", "8")
            .files("sys/block/sda", &[("sda1/partition", "1"), ("queue/rotational", "1"), ("device/model", "WDC WD40EZRZ"), ("size", "100")])
            .files("sys/devices/pci0/usb3/3-1/block/sdb", &[("sdb1/partition", "1"), ("removable", "0")])
            .link("sys/block/sdb", "../devices/pci0/usb3/3-1/block/sdb");
        let v: Vec<Disk> = disks(nvme(t).path()).into_iter().map(|(d, _)| d).collect();
        assert_eq!(v.iter().map(|d| (d.dev.as_str(), d.system, d.ssd)).collect::<Vec<_>>(), [("nvme0n1", true, Some(true)), ("sda", false, Some(false))]);
        assert_eq!(v[0].spaces.iter().map(|s| (s.mount.as_str(), s.used)).collect::<Vec<_>>(), [("/", 400)], "/home is the same file system");
        assert_eq!((v[1].spaces[0].mount.as_str(), v[1].spaces[0].available), ("/mnt/big disk", 7000));
    }

    fn one(status: &str, now: f64, power: Option<f64>) -> Cell1 {
        Cell1 { status: status.into(), percent: Some(now.round()), now: Some(now * 1e6), full: Some(100e6), design: Some(120e6), power: power.map(|p| p * 1e6) }
    }

    #[test]
    fn time_left_is_said_late_and_evenly() {
        let mut w = Watch::default();
        let (t, wall) = (Instant::now(), SystemTime::now());
        let mut at = |s: u64, c: &[Cell1], gap: bool| w.judge(c, t + Duration::from_secs(s), wall, gap);
        assert_eq!(at(0, &[one("Discharging", 50.0, Some(10.0))], false).left, None);
        assert_eq!(at(20, &[one("Discharging", 50.0, Some(10.0))], false).left, None);
        assert_eq!(at(30, &[one("Discharging", 50.0, Some(10.0))], false).left, Some(Duration::from_secs(5 * 3600)));
        // a short peak changes little
        let l = at(35, &[one("Discharging", 50.0, Some(40.0))], false).left.unwrap().as_secs_f64() / 3600.0;
        assert!((3.9..4.2).contains(&l), "{l}");
        assert_eq!(at(40, &[one("Discharging", 50.0, Some(0.0))], false).left, None, "0 W is no answer");
        assert_eq!(at(45, &[one("Discharging", 50.0, None)], false).left, None);
        // plugged in: everything starts again
        assert_eq!(at(50, &[one("Charging", 50.0, Some(50.0))], false).left, None);
        assert_eq!(at(80, &[one("Charging", 50.0, Some(50.0))], false).left, Some(Duration::from_secs(3600)));
        assert_eq!(at(85, &[one("Charging", 50.0, Some(50.0))], true).left, None, "nobody looked in between");
        assert_eq!(at(200, &[one("Full", 100.0, Some(0.0))], false).left, None);
        w.limit = (true, Some(80));
        w.judge(&[one("Charging", 50.0, Some(30.0))], t, wall, false);
        assert_eq!(w.judge(&[one("Charging", 50.0, Some(30.0))], t + SETTLE, wall, false).left, Some(Duration::from_secs(3600)), "to its limit");
    }

    #[test]
    fn two_batteries_are_one() {
        let two = [one("Not charging", 100.0, Some(0.0)), one("Discharging", 20.0, Some(12.0))];
        let b = Watch::default().judge(&two, Instant::now(), SystemTime::now(), false);
        assert_eq!((b.count, b.percent, b.power), (2, Some(60.0), Some(Power::OnBattery)));
        assert_eq!(b.health.map(f64::round), Some(83.0));
        // one of them says nothing about its size
        let odd = [one("Discharging", 40.0, None), Cell1 { status: "Unknown".into(), percent: Some(60.0), ..Cell1::default() }];
        let b = Watch::default().judge(&odd, Instant::now(), SystemTime::now(), false);
        assert_eq!((b.percent, b.health, b.left), (Some(50.0), None, None));
        // in charge (µAh), with a current that counts down
        let t = Tree::new().files("b", &[("status", "Discharging"), ("charge_now", "2000000"), ("charge_full", "4000000"), ("charge_full_design", "4100000"), ("current_now", "-1000000"), ("voltage_min_design", "7700000"), ("voltage_now", "8100000")]);
        let c = cell(&t.path().join("b"));
        assert_eq!((percent(std::slice::from_ref(&c)), time(c.now.unwrap(), c.power.unwrap())), (Some(50.0), Some(Duration::from_secs(7200))));
        // a capacity that cannot be
        for (full, design, h) in [(105.0, 100.0, Some(100.0)), (130.0, 100.0, None), (1.0, 100.0, None)] {
            assert_eq!(health(&[Cell1 { full: Some(full), design: Some(design), ..Cell1::default() }]), h);
        }
    }

    #[test]
    fn charge_since_it_was_unplugged() {
        let mut w = Watch::default();
        let (t, wall) = (Instant::now(), SystemTime::now() - Duration::from_secs(600));
        let mut at = |s: u64, status: &str, p: f64, gap: bool| {
            let d = Duration::from_secs(s);
            w.judge(&[one(status, p, None)], t + d, wall + d, gap).history.iter().map(|p| p.value).collect::<Vec<_>>()
        };
        assert_eq!(at(0, "Discharging", 90.0, false), [Some(90.0)]);
        assert_eq!(at(5, "Discharging", 90.0, false), [Some(90.0)], "nothing new");
        assert_eq!(at(10, "Discharging", 89.0, false).len(), 2);
        assert_eq!(at(200, "Discharging", 85.0, true), [Some(90.0), Some(89.0), None, Some(85.0)]);
        assert_eq!(at(210, "Charging", 86.0, false).len(), 4, "kept while plugged in");
        assert_eq!(at(400, "Discharging", 99.0, false), [Some(99.0)], "a new start");
    }

    #[test]
    fn history_forgets_and_marks_gaps() {
        let mut r = Ring::new(HISTORY);
        let t = SystemTime::now() - Duration::from_secs(200);
        let at = |s: u64| t + Duration::from_secs(s);
        r.push(at(0), None, true);
        assert!(r.v.is_empty(), "no gap before the beginning");
        r.push(at(10), Some(1.0), false);
        r.push(at(100), Some(2.0), false);
        r.push(at(150), Some(3.0), true);
        r.push(at(152), None, false);
        r.push(at(154), None, false);
        assert_eq!(r.points().iter().map(|p| p.value).collect::<Vec<_>>(), [Some(2.0), None, Some(3.0), None]);
        // the computer slept for an hour
        r.push(at(3800), Some(4.0), true);
        assert_eq!(r.v.iter().map(|p| p.1).collect::<Vec<_>>(), [Some(4.0)]);
    }

    #[test]
    fn programs_by_their_names() {
        assert_eq!(unit_ids("app-flatpak-com.spotify.Client-123.scope"), ["flatpak-com.spotify.Client", "com.spotify.Client"]);
        assert_eq!(unit_ids("app-arch\\x2dupdate\\x2dtray@autostart.service"), ["arch-update-tray"]);
        assert_eq!(app_unit("/user.slice/app.slice/app-discord-80604.scope"), Some("app-discord-80604.scope"));
        assert_eq!(app_unit("/user.slice/app.slice/app-dbus.slice/x.service"), None);
        let p = |t: Tree, pid: u32, parent: u32, name: &str, exe: &str, group: &str, rss: u64, pss: Option<u64>| {
            let t = t.file(&format!("proc/{pid}/status"), &format!("Name:\t{name}\nPPid:\t{parent}\nVmRSS:\t{rss} kB")).file(&format!("proc/{pid}/cgroup"), &format!("0::{group}"));
            let t = if exe.is_empty() { t } else { t.link(&format!("proc/{pid}/exe"), exe) };
            match pss {
                Some(s) => t.file(&format!("proc/{pid}/smaps_rollup"), &format!("Rss: {rss} kB\nPss: {s} kB\nPss_Dirty: 1 kB")),
                None => t,
            }
        };
        let (browser, launcher) = ("/app.slice/app-org.chromium.Chromium-20.scope", "/app.slice/launcher.service");
        let t = Tree::new()
            .file("usr/share/applications/brave-browser.desktop", "[Desktop Entry]\nName=Brave\nName[ar]=x\nExec=brave %U\n[Desktop Action new]\nName=New window")
            .file("usr/share/applications/webapp.desktop", "[Desktop Entry]\nName=WhatsApp\nExec=/opt/brave-bin/brave --app-id=x")
            .file("usr/share/applications/steam.desktop", "[Desktop Entry]\nName=Steam\nExec=/usr/bin/steam %U")
            .file("usr/share/applications/helper.desktop", "[Desktop Entry]\nName=Helper\nExec=helper\nNoDisplay=true")
            .file("usr/share/applications/A game.desktop", "[Desktop Entry]\nName=A game\nExec=steam steam://rungameid/1");
        // a browser in a unit of a wrong name; a child that ended up in the launcher's service
        let t = p(t, 20, 1, "brave", "/opt/brave-bin/brave", browser, 500, Some(300));
        let t = p(t, 21, 20, "brave", "/opt/brave-bin/brave", launcher, 400, Some(200));
        // the launcher, and an app it started
        let t = p(t, 10, 1, "launcher", "/usr/bin/launcher", launcher, 100, Some(90));
        let t = p(t, 30, 10, "steam.sh", "/usr/bin/bash", launcher, 5, Some(1));
        let t = p(t, 31, 30, "steam", "/home/x/steam", launcher, 300, Some(250));
        let t = p(t, 32, 31, "steamwebhelper", "/home/x/steamwebhelper", launcher, 350, Some(260));
        // the screen's own program and its hidden helper: named after the larger one
        let t = p(t, 50, 1, "a-long-name-tha", "", "/session.slice/wm.service", 40, None).file("proc/50/cmdline", "/usr/bin/a-long-name-that-goes-on\0--secret\0");
        let t = p(t, 51, 50, "helper", "/usr/bin/helper", "/session.slice/wm.service", 8, Some(6));
        // another user's
        let t = p(t, 40, 1, "sddm", "", "/system.slice/sddm.service", 50, None);
        let v = top_memory_in(t.path(), 3);
        let short: Vec<_> = v.iter().map(|u| (u.name.as_str(), u.bytes / 1024, u.exact, u.processes)).collect();
        assert_eq!(short, [("Steam", 511, true, 3), ("Brave", 500, true, 2), ("launcher", 90, true, 1)]);
        assert_eq!(v[1].desktop.as_deref(), Some("brave-browser"));
        // the same programs, asked for by name
        let w = |id: &str, prog: &str| Wanted { ids: vec![id.into()], service: None, program: Some(prog.to_string()).filter(|p| !p.is_empty()) };
        let s = |unit: &str| Wanted { service: Some(unit.into()), ..Wanted::default() };
        let u = usage(t.path(), &[w("org.chromium.Chromium", ""), w("x", "steam"), w("steam", ""), s("launcher.service"), s("wm.service"), s("none.service")]);
        assert_eq!(u.iter().map(|u| u.map(|u| (u.bytes / 1024, u.exact, u.processes))).collect::<Vec<_>>(), [Some((500, true, 2)), Some((511, true, 3)), None, Some((90, true, 1)), Some((46, false, 2)), None]);
        assert_eq!(top_memory_in(t.path(), 9)[3..].iter().map(|u| (u.name.as_str(), u.exact)).collect::<Vec<_>>(), [("sddm", false), ("a-long-name-that-goes-on", false), ("helper", true)]);
    }

    /// This PC (read-only): `cargo test -p andalus-core --offline -- --ignored --nocapture this_pc`
    #[test]
    #[ignore]
    fn this_pc() {
        println!("{:#?}", crate::shape::detect(&root()));
        let l = Live::start();
        wait(&l, |v| v.cpu.load.is_some() && v.cpu.temp.is_some());
        std::thread::sleep(Duration::from_secs(5));
        println!("{:#?}", l.latest());
        let t = Instant::now();
        let top = top_memory(8);
        println!("{:?}", t.elapsed());
        for u in top {
            println!("{u:?}");
        }
    }

    /// What reading costs: CPU time of this process over a minute.
    #[test]
    #[ignore]
    fn cost() {
        let used = || {
            let s = fs::read_to_string("/proc/self/schedstat").unwrap_or_default();
            let all = fs::read_dir("/proc/self/task").unwrap().flatten().filter_map(|t| fs::read_to_string(t.path().join("schedstat")).ok()).filter_map(|s| s.split(' ').next()?.parse::<u64>().ok()).sum::<u64>();
            (all, s)
        };
        let l = Live::start();
        std::thread::sleep(Duration::from_secs(8));
        for (what, visible) in [("visible", true), ("hidden", false)] {
            l.set_visible(visible);
            let a = used().0;
            let secs = if visible { 60 } else { 10 };
            for _ in 0..secs / 2 {
                std::thread::sleep(Duration::from_secs(2));
                std::hint::black_box(l.latest());
            }
            println!("{what}: {:.3} % of one core", (used().0 - a) as f64 / 1e7 / secs as f64);
        }
    }
}
