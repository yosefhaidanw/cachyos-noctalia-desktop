//! What the desktop's own widgets show, read once for all of them: one worker thread looks every
//! 2 s, only at what a widget on screen asks for, and rests while none is seen.
//!
//! The graphics card's load is a mean: the driver's number is that of the last moment and jumps
//! (25 … 97 % within a second in a game), so it is read eight times between two looks.
use crate::{battery, mpris, procs, sound, sysstat, visual};
use gtk::{gdk, glib};
use andalus_core::sensors::free_to_read;
use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How many looks a graph goes back (2 s each: two minutes).
pub const HISTORY: usize = 60;
const EVERY: Duration = Duration::from_secs(2);
/// A battery changes slowly.
const BATTERY_EVERY: Duration = Duration::from_secs(10);
const GPU_EVERY: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// processor, memory, temperatures, uptime
    Stats,
    Gpu,
    Apps,
    Disks,
    Net,
    Sound,
    /// the song that plays
    Music,
    Battery,
}

#[derive(Clone, Debug, Default)]
pub struct Data {
    pub stats: sysstat::Stats,
    pub battery: Option<battery::Battery>,
    pub vram: Option<(u64, u64)>,
    pub top: Option<Arc<procs::Top>>,
    pub disks: Vec<sysstat::Disk>,
    pub net: sysstat::Net,
    pub sound: Option<sound::Output>,
    pub playing: Option<mpris::NowPlaying>,
    /// when `playing` was asked (monotonic µs)
    pub playing_at: i64,
    /// its picture, by address
    pub art: Option<(String, gdk::Texture)>,
    pub cpu: VecDeque<f64>,
    pub gpu: VecDeque<f64>,
    pub ram: VecDeque<f64>,
    pub down: VecDeque<f64>,
    pub up: VecDeque<f64>,
    /// counts the looks (0: none yet)
    pub n: u64,
}

fn push(q: &mut VecDeque<f64>, v: f64) {
    q.push_back(v);
    while q.len() > HISTORY {
        q.pop_front();
    }
}

/// What nvidia-smi said last: when, the load in percent, memory (used, total) in bytes.
type Smi = (Instant, Option<f64>, Option<(u64, u64)>);

/// The card that drives the screens: the one with the most memory of its own among those that
/// may be read without waking them.
#[derive(Default)]
pub struct Gpu {
    dev: Option<PathBuf>,
    looked: Option<Instant>,
    sum: f64,
    n: u32,
    /// NVIDIA's own driver: its tool is asked (every other look: it is a program to start)
    smi: Option<Smi>,
}

fn number(p: PathBuf) -> Option<u64> {
    fs::read_to_string(p).ok()?.trim().parse().ok()
}

impl Gpu {
    fn find() -> Option<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir("/sys/class/drm")
            .ok()?
            .flatten()
            .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with("card") && !n.contains('-')))
            .map(|e| e.path().join("device"))
            .filter(|d| free_to_read(d))
            .collect();
        v.sort();
        v.into_iter().rev().max_by_key(|d| (d.join("gpu_busy_percent").exists(), number(d.join("mem_info_vram_total")).unwrap_or(0)))
    }

    pub fn read(&mut self) {
        // looked for again now and then: a card that slept, or was plugged in
        if self.looked.is_none_or(|l| l.elapsed() > Duration::from_secs(60)) {
            (self.dev, self.looked) = (Gpu::find(), Some(Instant::now()));
        }
        let Some(d) = self.dev.as_ref().filter(|d| free_to_read(d)) else { return };
        if let Some(v) = number(d.join("gpu_busy_percent")).filter(|v| *v <= 100) {
            self.sum += v as f64;
            self.n += 1;
        } else if fs::read_link(d.join("driver")).is_ok_and(|l| l.ends_with("nvidia")) && self.smi.as_ref().is_none_or(|s| s.0.elapsed() > Duration::from_secs(4)) {
            let out = andalus_core::system::output("nvidia-smi", &["--query-gpu=utilization.gpu,memory.used,memory.total", "--format=csv,noheader,nounits"], 5);
            let v: Vec<Option<f64>> = out.as_deref().and_then(|o| o.lines().next()).unwrap_or("").split(',').map(|x| x.trim().parse().ok()).collect();
            let mib = |i: usize| v.get(i).copied().flatten().map(|m| (m * 1048576.0) as u64);
            self.smi = Some((Instant::now(), v.first().copied().flatten().filter(|p| *p <= 100.0), mib(1).zip(mib(2))));
        }
    }

    /// The mean since the last call (0..100).
    pub fn take(&mut self) -> Option<f64> {
        let v = (self.n > 0).then_some(self.sum / self.n as f64).or(self.smi.as_ref().and_then(|s| s.1));
        (self.sum, self.n) = (0.0, 0);
        v
    }

    fn vram(&self) -> Option<(u64, u64)> {
        let d = self.dev.as_ref().filter(|d| free_to_read(d))?;
        let own = || Some((number(d.join("mem_info_vram_used"))?, number(d.join("mem_info_vram_total")).filter(|t| *t > 0)?));
        own().or(self.smi.as_ref().and_then(|s| s.2))
    }
}

#[derive(Default)]
struct Shared {
    want: BTreeSet<Need>,
    data: Data,
}

static SHARED: OnceLock<(Mutex<Shared>, Condvar)> = OnceLock::new();

fn shared() -> &'static (Mutex<Shared>, Condvar) {
    SHARED.get_or_init(Default::default)
}

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    shared().0.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the widgets that can be seen need now (nothing: the thread rests).
pub fn want(n: BTreeSet<Need>) {
    let mut s = lock();
    if s.want == n {
        return;
    }
    s.want = n;
    drop(s);
    shared().1.notify_all();
}

/// The newest look.
pub fn data() -> Data {
    lock().data.clone()
}

/// How many looks there were (to see whether there is something new).
pub fn count() -> u64 {
    lock().data.n
}

/// Start the worker (once).
pub fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = std::thread::Builder::new().name("widgets-feed".into()).spawn(run);
    });
}

fn run() {
    let (mut power, mut power_at) = (battery::Sampler::default(), None::<Instant>);
    let (mut stats, mut net, mut gpu, mut apps) = (sysstat::Sampler::default(), sysstat::NetSampler::default(), Gpu::default(), procs::Procs::default());
    loop {
        let want = {
            let (m, c) = shared();
            let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
            let mut rested = false;
            while s.want.is_empty() {
                rested = true;
                s = c.wait(s).unwrap_or_else(|e| e.into_inner());
            }
            let w = s.want.clone();
            drop(s);
            if rested {
                // what was counted before the rest is not "now": start again
                (stats, net, apps) = (Default::default(), Default::default(), Default::default());
                (power, power_at) = (Default::default(), None);
                gpu.take();
                stats.sample_with(false);
                net.sample();
                if w.contains(&Need::Apps) {
                    apps.look(None);
                }
            }
            w
        };
        let has = |n| want.contains(&n);
        let with_gpu = has(Need::Gpu) || has(Need::Apps);
        // (the first look after a rest comes sooner)
        let first = lock().data.n == 0 || (has(Need::Battery) && power_at.is_none());
        // (nothing but the battery is shown: there is no use in looking more often)
        let slow = want.iter().all(|n| *n == Need::Battery) && !first;
        let end = Instant::now() + if first { EVERY / 2 } else if slow { BATTERY_EVERY } else { EVERY };
        while Instant::now() < end {
            if with_gpu {
                gpu.read();
            }
            std::thread::sleep(if with_gpu { GPU_EVERY } else { EVERY }.min(end.saturating_duration_since(Instant::now())));
            // (something else is asked for meanwhile)
            if slow && lock().want != want {
                break;
            }
        }
        let mut busy = if with_gpu { gpu.take() } else { None };
        let mut st = if has(Need::Stats) || has(Need::Apps) { Some(stats.sample_with(false)) } else { None };
        let top = has(Need::Apps).then(|| apps.look(busy)).flatten();
        busy = busy.or(top.as_ref().and_then(|t| t.gpu_by_apps).filter(|_| gpu.dev.is_some()));
        if let Some(s) = st.as_mut() {
            s.gpu = busy.map(|b| b / 100.0);
        }
        let vram = if with_gpu { gpu.vram() } else { None };
        let disks = has(Need::Disks).then(sysstat::disks);
        let net = has(Need::Net).then(|| net.sample());
        let sound = has(Need::Sound).then(sound::sample);
        let playing = has(Need::Music).then(|| (mpris::now_playing(), glib::monotonic_time()));
        // (a new song: its picture, if the player keeps it on this computer)
        let art = playing.as_ref().and_then(|p| p.0.as_ref()).filter(|n| lock().data.art.as_ref().is_none_or(|a| a.0 != n.art_url)).and_then(|n| {
            let t = visual::art_path(n).and_then(|p| gdk::Texture::from_filename(p).ok())?;
            Some((n.art_url.clone(), t))
        });
        let look = has(Need::Battery) && power_at.is_none_or(|t| t.elapsed() + EVERY / 2 >= BATTERY_EVERY);
        let charge = look.then(|| {
            power_at = Some(Instant::now());
            power.read()
        });
        let mut s = lock();
        let d = &mut s.data;
        if let Some(b) = charge {
            d.battery = b;
        }
        if let Some((n, at)) = playing {
            (d.playing, d.playing_at) = (n, at);
            d.art = art.or(d.art.take());
        }
        if let Some(st) = st {
            push(&mut d.cpu, st.cpu);
            push(&mut d.ram, st.ram);
            d.stats = st;
        }
        if with_gpu {
            d.stats.gpu = busy.map(|b| b / 100.0);
            push(&mut d.gpu, busy.unwrap_or(0.0) / 100.0);
            d.vram = vram;
        }
        if let Some(t) = top {
            d.top = Some(Arc::new(t));
        }
        if let Some(v) = disks {
            d.disks = v;
        }
        if let Some(n) = net {
            push(&mut d.down, n.down);
            push(&mut d.up, n.up);
            d.net = n;
        }
        if let Some(o) = sound {
            d.sound = o;
        }
        d.n += 1;
    }
}

/// A fixed picture of a busy evening, for the gallery and for screenshots.
pub fn demo() -> Data {
    let wave = |a: f64, b: f64, k: f64| (0..HISTORY).map(|i| a + b * ((i as f64 * k).sin() * 0.6 + (i as f64 * k * 2.7).sin() * 0.4)).collect::<VecDeque<f64>>();
    let app = |key: &str, name: &str, icon: &str, cpu: f64, gpu: f64, mem: u64| procs::App { key: key.into(), name: name.into(), icon: icon.into(), cpu, gpu: Some(gpu), mem: mem << 20, vram: 0, cpu_avg: cpu, gpu_avg: gpu, procs: if key == procs::SYSTEM { vec![] } else { vec![(0, 0); 4] }, paused: key == "d" };
    let (disks, net) = sysstat::demo_disks();
    let mut stats = sysstat::demo();
    (stats.gpu, stats.gpu_temp) = (Some(0.64), Some(58.0));
    Data {
        stats,
        battery: Some(battery::Battery { level: 0.76, state: battery::State::Discharging, left: Some(11_400) }),
        vram: Some((6 << 30, 16 << 30)),
        top: Some(Arc::new(procs::Top {
            apps: vec![
                app("a", "SuperTuxKart", "supertuxkart", 9.4, 52.0, 2100),
                app("b", "Firefox", "firefox", 4.1, 3.2, 2900),
                app(procs::SYSTEM, "Desktop and system", "computer", 2.2, 6.1, 1200),
                app("c", "Blender", "blender", 3.0, 1.8, 1700),
                app("d", "Kdenlive", "kdenlive", 1.9, 0.9, 900),
                app("e", "Thunderbird", "thunderbird", 0.8, 0.0, 620),
                app("f", "GIMP", "gimp", 0.5, 0.2, 540),
                app("g", "Obs Studio", "com.obsproject.Studio", 0.4, 0.1, 410),
                app("h", "VLC", "vlc", 0.3, 0.1, 260),
                app("i", "Files", "org.gnome.Nautilus", 0.1, 0.0, 180),
                app("j", "Terminal", "utilities-terminal", 0.1, 0.0, 90),
                app("k", "Calculator", "accessories-calculator", 0.0, 0.0, 60),
            ],
            gpu_by_apps: Some(58.0),
        })),
        disks,
        net,
        sound: Some(sound::demo()),
        playing: Some(mpris::NowPlaying { title: "Granada".into(), artist: "Andalus Ensemble".into(), playing: false, music: true, length_us: 214_000_000, position_us: 83_000_000, ..Default::default() }),
        playing_at: 0,
        art: None,
        cpu: wave(0.24, 0.12, 0.31),
        gpu: wave(0.6, 0.16, 0.19),
        ram: wave(0.41, 0.01, 0.1),
        down: wave(2.4e6, 1.9e6, 0.4).into_iter().map(|v| v.max(0.0)).collect(),
        up: wave(3.0e5, 2.0e5, 0.5).into_iter().map(|v| v.max(0.0)).collect(),
        n: 1,
    }
}
