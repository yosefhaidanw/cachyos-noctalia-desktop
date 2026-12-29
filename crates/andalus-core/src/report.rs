//! The report for help: one text a friend can read when something does not work. It is put together
//! from fields that are known (versions, parts, screens, the checks of the Fixes page, what failed,
//! the last changes), never from whole files; what a field may say is looked at once more here, and
//! lines of the log go through [`crate::scrub`]. Nothing is written and nothing is sent: the caller
//! shows the text, and the person saves or copies it.
use crate::l10n::Lang;
use crate::scrub::{self, Names, GONE};
use crate::symptom::Symptoms;
use crate::system::{output, output_c, System};
use crate::trouble::{self, Level, Manifest};
use crate::{hardware, screens, sensors};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

/// (what it is, the packages it may come from: the first that is installed)
const VERSIONS: &[(&str, &[&str])] = &[
    ("Andalus Studio", &["andalus-studio"]),
    ("Mesa", &["mesa", "mesa-git"]),
    ("NVIDIA", &["nvidia-utils"]),
    ("Vulkan (AMD)", &["vulkan-radeon"]),
    ("Vulkan (Intel)", &["vulkan-intel"]),
    ("Plasma", &["plasma-workspace"]),
    ("KWin", &["kwin"]),
    ("Noctalia", &["noctalia", "noctalia-shell", "noctalia-git", "noctalia-shell-git"]),
    ("Qt", &["qt6-base"]),
    ("GTK", &["gtk4"]),
    ("Xwayland", &["xorg-xwayland"]),
    ("PipeWire", &["pipewire"]),
    ("systemd", &["systemd"]),
    ("Linux firmware", &["linux-firmware"]),
];

/// Whose lines of the log may be in it. Not the ones that speak of networks, telephones, windows'
/// titles, notifications, monitors' numbers or the person's files: NetworkManager, wpa_supplicant,
/// bluetoothd, Noctalia, powerdevil, the desktop portal, browsers and all other apps. When one of
/// them crashes or its service fails, that is said all the same.
const SPEAKERS: &[&str] = &["kernel", "kwin_wayland", "pipewire", "pipewire-pulse", "wireplumber", "systemd-modules-load"];
/// plasmashell: only which file of the system has the mistake.
const SHELL: &str = "plasmashell";

/// Facts of the checks that are numbers or names of system parts. (Not the printer, the devices'
/// names, the network's addresses, the time zone.)
const FACTS: &[&str] = &[
    "ts_btrfs_data", "ts_btrfs_meta", "ts_btrfs_unallocated", "ts_dns", "ts_driver", "ts_flatpak_apps", "ts_fonts", "ts_foreign", "ts_initramfs", "ts_input_method", "ts_journal", "ts_last_scrub", "ts_last_update", "ts_loader", "ts_lock_age", "ts_manager", "ts_mesa",
    "ts_min_quantum", "ts_nvidia_kind", "ts_nvidia_module", "ts_pkg_cache", "ts_plasma", "ts_quantum", "ts_rate", "ts_running", "ts_screens", "ts_server", "ts_session", "ts_sleep_mode", "ts_snapshots", "ts_steam", "ts_temp_disk", "ts_temp_ram", "ts_thumbs", "ts_tool", "ts_user_cache",
];
/// Messages whose arguments are the names of the PC's own parts.
const PARTS: &[&str] = &["gpu_found", "gpu_no_driver", "gpu_nvidia_mismatch", "gpu_dkms_missing"];

const LINES: usize = 25;
const RUNS: usize = 8;
/// A check that takes longer is left out.
const PATIENCE: Duration = Duration::from_secs(60);

/// A run in the history.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub time: u64,
    pub changes: usize,
    /// tweaks and apps by their ids in our own data
    pub ids: Vec<String>,
    pub failures: u64,
    pub undone: bool,
}

/// What the person says of it. It goes in word for word (ask [`scrub::telling`] first).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Own {
    pub text: String,
    /// a symptom's id
    pub symptom: Option<String>,
    /// steps that were tried, by their ids
    pub tried: Vec<String>,
}

/// The last full update, from pacman's log.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Update {
    /// "2026-12-27"
    pub day: String,
    pub packages: usize,
    /// those of [`TELLING`]: package, old version, new version
    pub parts: Vec<(String, String, String)>,
}

/// Packages whose update often is what changed: the kernel, graphics, what runs inside the devices.
const TELLING: &[&str] = &["linux", "linux-lts", "linux-zen", "linux-hardened", "linux-cachyos", "linux-cachyos-lts", "linux-cachyos-bore", "linux-cachyos-eac", "mesa", "vulkan-radeon", "vulkan-intel", "nvidia-utils", "nvidia-open-dkms", "linux-firmware", "amd-ucode", "intel-ucode", "sof-firmware"];

/// The last "full system upgrade" in the log that upgraded something, and came to its end.
fn last_update(log: &str) -> Option<Update> {
    let (mut last, mut now): (Option<Update>, Option<Update>) = (None, None);
    for l in log.lines() {
        if l.contains("[PACMAN] starting full system upgrade") {
            let day: String = l.trim_start_matches('[').chars().take(10).collect();
            let date = day.len() == 10 && day.bytes().all(|b| b.is_ascii_digit() || b == b'-');
            now = Some(Update { day: if date { day } else { "?".into() }, ..Default::default() });
        } else if l.contains("[PACMAN] Running") {
            now = None;
        } else if let (Some(u), Some((_, up))) = (now.as_mut(), l.split_once("[ALPM] upgraded ")) {
            u.packages += 1;
            if let Some((name, v)) = up.split_once(" (").filter(|(n, _)| TELLING.contains(n)) {
                if let Some((a, b)) = v.trim_end().trim_end_matches(')').split_once(" -> ") {
                    u.parts.push((name.into(), a.into(), b.into()));
                }
            }
        } else if l.contains("[ALPM] transaction completed") && now.as_ref().is_some_and(|u| u.packages > 0) {
            last = now.take();
        }
    }
    last
}

/// Everything that was read, before it is put into words. What may be personal in it is only taken
/// out by [`Raw::text`].
#[derive(Debug, Default)]
pub struct Raw {
    /// seconds since 1970, by the clock on the wall
    pub now: u64,
    pub versions: Vec<(String, String)>,
    pub update: Option<Update>,
    pub os: String,
    pub desktop: String,
    pub session: String,
    pub hardware: hardware::Facts,
    pub cpu: String,
    /// (name, driver)
    pub gpus: Vec<(String, String)>,
    pub memory: Option<u64>,
    /// (file system, size, free) of "/"
    pub disk: Option<(String, u64, u64)>,
    /// None: they could not be read
    pub screens: Option<screens::Layout>,
    /// None: it did not answer in time
    pub checks: Vec<(String, Option<trouble::Report>)>,
    /// (the person's own, unit, how it ended)
    pub failed: Vec<(bool, String, String)>,
    /// (program, signal)
    pub crashes: Vec<(String, String)>,
    /// None: the log could not be read
    pub log: Option<Vec<(String, String)>>,
    pub runs: Vec<Run>,
    pub names: Names,
    /// packages the repositories have
    pub packages: BTreeSet<String>,
    /// units the system's packages bring (templates as "getty@.service")
    pub units: BTreeSet<String>,
    pub programs: BTreeSet<String>,
    /// ids of our data
    pub ids: BTreeSet<String>,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn files(d: &str) -> impl Iterator<Item = String> {
    std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok())
}

/// "openvpn-client@work.service" → "openvpn-client@.service": what stands behind the @ is a name.
fn template(unit: &str) -> String {
    match (unit.split_once('@'), unit.rsplit_once('.')) {
        (Some((a, _)), Some((_, end))) => format!("{a}@.{end}"),
        _ => unit.to_string(),
    }
}

/// Read it all. Takes as long as the slowest check; `step` is told how many of them are through.
pub fn read(step: &dyn Fn(usize, usize)) -> Raw {
    let root = Path::new("/");
    let text = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    let (checks, sys, screens, log, crashes, failed) = std::thread::scope(|s| {
        let sys = s.spawn(System::probe);
        let screens = s.spawn(|| screens::read().ok());
        let log = s.spawn(read_log);
        let crashes = s.spawn(read_crashes);
        let failed = s.spawn(read_failed);
        let checks = read_checks(step);
        (checks, sys.join().unwrap_or_default(), screens.join().unwrap_or_default(), log.join().unwrap_or_default(), crashes.join().unwrap_or_default(), failed.join().unwrap_or_default())
    });
    let mut versions: Vec<(String, String)> = VERSIONS.iter().filter_map(|(n, p)| p.iter().find_map(|p| sys.packages.get(*p)).map(|p| (n.to_string(), p.version.clone()))).collect();
    // (this program's own, whichever package or build it came from)
    versions.insert(0, ("Andalus Center".into(), env!("CARGO_PKG_VERSION").into()));
    let gpus = sensors::display_devices(&root.join("sys/bus/pci/devices"))
        .iter()
        .zip(sensors::graphics_cards())
        .map(|(d, c)| (crate::live::gpu_name(&c.name), std::fs::read_link(d.join("driver")).ok().and_then(|l| l.file_name().map(|f| f.to_string_lossy().to_string())).unwrap_or_default()))
        .collect();
    let disk = output_c("df", &["-B1", "--output=fstype,size,avail", "/"], 5).and_then(|t| {
        let l: Vec<&str> = t.lines().nth(1)?.split_whitespace().collect();
        Some((l.first()?.to_string(), l.get(1)?.parse().ok()?, l.get(2)?.parse().ok()?))
    });
    let zone = output("date", &["+%z"], 3).map_or(0, |z| zone(&z));
    let mut ids: BTreeSet<String> = crate::tweaks::load().unwrap_or_default().into_iter().map(|t| t.id).collect();
    ids.extend(crate::catalog::Catalog::load().map(|c| c.apps.into_iter().map(|a| a.id).collect::<Vec<_>>()).unwrap_or_default());
    Raw {
        now: now().saturating_add_signed(zone),
        versions,
        update: std::fs::read("/var/log/pacman.log").ok().and_then(|b| last_update(&String::from_utf8_lossy(&b))),
        os: sys.os_name.clone(),
        desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        session: std::env::var("XDG_SESSION_TYPE").unwrap_or_default(),
        hardware: hardware::read(&crate::live::root()),
        cpu: text("/proc/cpuinfo").lines().find_map(|l| l.strip_prefix("model name")?.split_once(':').map(|(_, v)| crate::live::cpu_name(v.trim()))).unwrap_or_default(),
        gpus,
        memory: text("/proc/meminfo").lines().find_map(|l| l.strip_prefix("MemTotal:")?.split_whitespace().next()?.parse::<u64>().ok()).map(|k| k * 1024),
        disk,
        screens,
        checks,
        failed,
        crashes,
        log,
        runs: read_runs(&ids, zone),
        names: Names::here(),
        packages: sys.repo_of.into_keys().collect(),
        units: files("/usr/lib/systemd/system").chain(files("/usr/lib/systemd/user")).collect(),
        programs: files("/usr/bin").chain(files("/usr/lib")).collect(),
        ids,
    }
}

/// The checks that fit this PC, side by side. They only look, and none asks a server for packages.
fn read_checks(step: &dyn Fn(usize, usize)) -> Vec<(String, Option<trouble::Report>)> {
    let Ok(mut m) = Manifest::load() else { return vec![] };
    m.tool.retain(|t| !t.net);
    let (tx, rx) = std::sync::mpsc::channel();
    for t in &m.tool {
        let (id, tx) = (t.id.clone(), tx.clone());
        std::thread::spawn(move || {
            let r = trouble::applies(&id).then(|| trouble::run_user(&id, "check").map(|(_, r)| r).unwrap_or_default());
            let _ = tx.send((id, r));
        });
    }
    let (all, end) = (m.tool.len(), Instant::now() + PATIENCE);
    let mut got: BTreeMap<String, Option<trouble::Report>> = BTreeMap::new();
    while got.len() < all {
        step(got.len(), all);
        let Ok((id, r)) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) else { break };
        got.insert(id, r);
    }
    step(got.len(), all);
    // (one that does not fit this PC is not in it; one that never answered is)
    m.tool.iter().filter_map(|t| match got.remove(&t.id) {
        Some(None) => None,
        Some(r) => Some((t.id.clone(), r)),
        None => Some((t.id.clone(), None)),
    }).collect()
}

fn journal(args: &[&str]) -> Option<Vec<serde_json::Value>> {
    let mut a = vec!["--since=-2days", "--no-pager", "-q", "-o", "json"];
    a.extend(args);
    output("journalctl", &a, 15).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
}

fn field(v: &serde_json::Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn read_log() -> Option<Vec<(String, String)>> {
    let lines = journal(&["-p", "3", "-n", "4000", "--output-fields=SYSLOG_IDENTIFIER,_TRANSPORT,MESSAGE"])?;
    Some(
        lines
            .iter()
            .filter_map(|v| {
                // (who says so itself is not asked: any program can call itself "kernel")
                let (id, kernel) = (field(v, "SYSLOG_IDENTIFIER"), field(v, "_TRANSPORT") == "kernel");
                let known = if kernel { "kernel" } else { SPEAKERS[1..].iter().chain([&SHELL]).find(|s| **s == id)? };
                Some((known.to_string(), field(v, "MESSAGE")))
            })
            .collect(),
    )
}

fn read_crashes() -> Vec<(String, String)> {
    journal(&["-t", "systemd-coredump", "-n", "1000", "--output-fields=COREDUMP_EXE,COREDUMP_SIGNAL_NAME"]).unwrap_or_default().iter().map(|v| (field(v, "COREDUMP_EXE"), field(v, "COREDUMP_SIGNAL_NAME"))).filter(|c| !c.0.is_empty()).collect()
}

fn read_failed() -> Vec<(bool, String, String)> {
    let mut v = vec![];
    for user in [false, true] {
        let with = |a: &[&str]| {
            let mut x = if user { vec!["--user"] } else { vec![] };
            x.extend(a);
            output_c("systemctl", &x, 8).unwrap_or_default()
        };
        for l in with(&["list-units", "--failed", "--plain", "--no-legend", "--no-pager"]).lines() {
            if let Some(u) = l.split_whitespace().next().filter(|u| u.contains('.')) {
                v.push((user, u.to_string(), with(&["show", "--property=Result", "--value", "--", u]).trim().to_string()));
            }
        }
    }
    v
}

/// Seconds between this place's clock and the world's ("+0300"). It is only used for the days.
fn zone(z: &str) -> i64 {
    let z = z.trim();
    let n: i64 = z.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0);
    (n / 100 * 3600 + n % 100 * 60) * if z.starts_with('-') { -1 } else { 1 }
}

fn read_runs(ids: &BTreeSet<String>, zone: i64) -> Vec<Run> {
    let entries = crate::apply::read_journal();
    let (undos, undone) = crate::apply::undo_records();
    // what each run was to do, from its record
    let mut plans: BTreeMap<String, (Vec<String>, u64)> = BTreeMap::new();
    for e in std::fs::read_dir(crate::state::dir().join("runs")).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().ends_with("-apply.json")) {
        let Some(v) = std::fs::read(e.path()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        let list = |k: &str| v["plan"][k].as_array().into_iter().flatten().filter_map(|x| x["id"].as_str()).filter(|i| ids.contains(*i)).map(String::from).collect::<Vec<_>>();
        let mut all = list("tweaks");
        all.extend(list("apps"));
        plans.insert(field(&v, "run"), (all, v["failures"].as_u64().unwrap_or(0)));
    }
    crate::apply::runs()
        .into_iter()
        .filter(|r| !undos.contains(r))
        .take(RUNS)
        .map(|r| {
            let (ids, failures) = plans.remove(&r).unwrap_or_default();
            Run { time: r.split('-').next().and_then(|t| t.parse::<u64>().ok()).map_or(0, |t| t.saturating_add_signed(zone)), changes: entries.iter().filter(|e| e.run == r).count(), ids, failures, undone: undone.contains(&r) }
        })
        .collect()
}

/// "2026-12-27".
fn day(t: u64) -> String {
    // (days to a date: Howard Hinnant's civil_from_days)
    let z = (t / 86400) as i64 + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

fn gib(b: u64) -> String {
    format!("{:.0} GiB", b as f64 / f64::from(1 << 30))
}

/// Those that differ in nothing but numbers once, with how often they came; the first stays first.
fn counted(v: impl IntoIterator<Item = String>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = vec![];
    let mut at: BTreeMap<String, usize> = BTreeMap::new();
    for x in v {
        let mut same = x.replace(|c: char| c.is_ascii_digit(), "0");
        while same.contains("00") {
            same = same.replace("00", "0");
        }
        let i = *at.entry(same).or_insert_with(|| {
            out.push((x, 0));
            out.len() - 1
        });
        out[i].1 += 1;
    }
    out
}

fn times((t, n): (String, usize)) -> String {
    if n > 1 { format!("{t}  (×{n})") } else { t }
}

impl Raw {
    /// An argument of a check's message: numbers, screens' sockets, packages and units everyone has.
    fn arg(&self, key: &str, a: &str) -> String {
        if PARTS.contains(&key) {
            return scrub::fact(a);
        }
        let number = |w: &str| {
            let w = w.trim_start_matches(['~', '<', '>']);
            let unit = w.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ':' || c == '-');
            w.len() < 16 && w.starts_with(|c: char| c.is_ascii_digit()) && ["", "%", "B", "K", "M", "G", "T", "KB", "MB", "GB", "TB", "KiB", "MiB", "GiB", "TiB", "Hz", "s", "ms", "min", "h", "d"].contains(&unit)
        };
        let mode = |w: &str| w.split_once('x').is_some_and(|(a, b)| number(a) && b.split('@').all(number));
        let socket = |w: &str| w.split_once('-').is_some_and(|(a, b)| ["DP", "HDMI", "eDP", "DVI", "VGA", "LVDS", "DSI"].contains(&a) && b.len() < 8 && b.bytes().all(|c| c.is_ascii_digit() || b"-ADI".contains(&c)));
        let word = |w: &str| ["KB", "MB", "GB", "TB", "KiB", "MiB", "GiB", "TiB", "Hz", "min", "/", "?", "mirrorlist", "cachyos-mirrorlist", "cachyos-v3-mirrorlist", "cachyos-v4-mirrorlist", "high-operating-temperature", "lap-detected"].contains(&w);
        // (a package can be called as the person is)
        let ok = |w: &str| number(w) || mode(w) || socket(w) || word(w) || (self.packages.contains(w) || self.units.contains(w)) && !self.names.within(w);
        let mut v: Vec<String> = a.split_whitespace().map(|w| if ok(w.trim_end_matches(',')) { w.to_string() } else if w.contains('@') && self.units.contains(&template(w)) && !self.names.within(&template(w)) { template(w) } else { GONE.to_string() }).collect();
        v.dedup_by(|a, b| a == GONE && b == GONE);
        v.join(" ")
    }

    fn fact(&self, key: &str, v: &str) -> Option<String> {
        FACTS.contains(&key).then(|| scrub::line(&scrub::fact(v), &self.names, &|p| self.programs.contains(p))).filter(|v| !v.is_empty())
    }

    /// The report. `m`: the checks' names and messages; `s`: the names of what was tried.
    pub fn text(&self, m: Option<&Manifest>, s: Option<&Symptoms>, said: &Own, lang: Lang) -> String {
        let w = |en: &'static str, ar: &'static str| if lang == Lang::Ar { ar } else { en };
        let mut o = String::new();
        // (in Arabic a version or a size keeps its own order, and every row begins at the right)
        let ar = lang == Lang::Ar;
        let own = |t: &str| if ar && t.bytes().any(|b| b.is_ascii_alphanumeric()) { format!("\u{2066}{t}\u{2069}") } else { t.to_string() };
        let right = w("", "\u{200f}");
        let and = w(", ", "، ");
        let head = |o: &mut String, t: &str| o.push_str(&format!("\n## {t}\n"));
        let row = |o: &mut String, k: &str, v: &str| {
            if !v.is_empty() {
                o.push_str(&if ar && k.is_ascii() { format!("\u{200f}{}: {v}\n", own(k)) } else { format!("{k}: {v}\n") });
            }
        };
        let none = w("none", "لا شيء");

        o.push_str(&format!("# {}{and}{}\n", w("Andalus report", "تقرير أندلس"), own(&day(self.now))));
        o.push_str(w("Names, addresses, serial numbers and your files' names are left out; […] marks a gap.\n", "حُذفت الأسماء والعناوين والأرقام التسلسلية وأسماء ملفاتك؛ والعلامة […] تعني أن شيئًا حُذف.\n"));
        let begin = std::mem::take(&mut o);

        head(&mut o, w("Versions", "الإصدارات"));
        row(&mut o, w("System", "النظام"), &own(&scrub::fact(&self.os)));
        row(&mut o, w("Linux", "نواة لينكس"), &own(&scrub::fact(&self.hardware.kernel)));
        for (n, v) in &self.versions {
            row(&mut o, n, &own(&scrub::fact(v)));
        }
        if let Some(u) = &self.update {
            let parts: Vec<String> = u.parts.iter().map(|(n, a, b)| own(&format!("{n} {} → {}", scrub::fact(a), scrub::fact(b)))).collect();
            let parts = if parts.is_empty() { String::new() } else { format!("{}{}", w("; ", "؛ "), parts.join(and)) };
            row(&mut o, w("Last full update", "آخر تحديث كامل"), &format!("{}{and}{} {}{parts}", own(&u.day), w("packages:", "الحزم:"), u.packages));
        }
        let desktop: Vec<&str> = self.desktop.split(':').filter(|d| ["KDE", "GNOME", "Hyprland", "niri", "sway", "COSMIC", "XFCE", "X-Cinnamon"].contains(d)).collect();
        let session = ["wayland", "x11", "tty"].iter().find(|s| **s == self.session).unwrap_or(&"?");
        row(&mut o, w("Desktop", "سطح المكتب"), &own(&format!("{} ({session})", if desktop.is_empty() { "?".into() } else { desktop.join(" ") })));

        head(&mut o, w("This PC", "هذا الحاسوب"));
        row(&mut o, w("Processor", "المعالج"), &own(&scrub::fact(&self.cpu)));
        for (n, d) in &self.gpus {
            row(&mut o, w("Graphics", "كرت الشاشة"), &format!("{} ({})", own(&scrub::fact(n)), if d.is_empty() { w("no driver", "بلا تعريف").to_string() } else { own(&scrub::fact(d)) }));
        }
        row(&mut o, w("Memory", "الذاكرة"), &self.memory.map(|b| own(&gib(b))).unwrap_or_default());
        if let Some((fs, size, free)) = &self.disk {
            row(&mut o, w("System disk", "قرص النظام"), &format!("{}{and}{} ({} {})", own(&scrub::fact(fs)), own(&gib(*size)), own(&gib(*free)), w("free", "حرة")));
        }
        o.push('\n');
        o.push_str(&self.hardware.facts());

        head(&mut o, w("Screens", "الشاشات"));
        match &self.screens {
            None => o.push_str(w("could not be read\n", "تعذّرت قراءتها\n")),
            Some(l) => {
                for s in &l.screens {
                    let mut v = vec![];
                    match s.now().filter(|_| s.on) {
                        Some(n) => {
                            v.push(format!("{}{and}{} ({} {:.0})", own(&format!("{}x{}", n.w, n.h)), own(&format!("{:.0} Hz", n.hz)), w("best", "الأقصى"), s.best_hz().unwrap_or(n.hz)));
                            v.push(format!("{} {:.0}%", w("scale", "التحجيم"), s.scale * 100.0));
                        }
                        None => v.push(w("off", "مطفأة").into()),
                    }
                    let yes = |b: bool| if b { w("on", "يعمل") } else { w("off", "متوقف") };
                    v.extend(s.hdr.map(|h| format!("HDR {}", yes(h))));
                    v.extend(s.vrr.map(|x| format!("VRR {}", yes(x != screens::Vrr::Never))));
                    if s.wrong_port {
                        v.push(w("plugged into the board, not the graphics card", "موصولة باللوحة الأم لا بكرت الشاشة").into());
                    }
                    let model = scrub::fact(&s.model);
                    row(&mut o, &format!("{}{}", scrub::fact(&s.name), if model.is_empty() { String::new() } else { format!(" {model}") }), &v.join(and));
                }
            }
        }

        head(&mut o, w("Checks", "الفحوصات"));
        let name = |id: &str| m.and_then(|m| m.tool(id)).map_or(id.to_string(), |t| if lang == Lang::Ar { format!("«{}»", t.name.get(lang)) } else { format!("“{}”", t.name.get(lang)) });
        let mut fine = vec![];
        for (id, r) in &self.checks {
            let Some(r) = r else {
                row(&mut o, &format!("{right}{}", name(id)), w("no answer in time", "لم يصل جواب في الوقت المحدد"));
                continue;
            };
            let mut said: Vec<&trouble::Status> = r.statuses.iter().filter(|s| s.level >= Level::Info).collect();
            said.sort_by_key(|s| std::cmp::Reverse(s.level));
            if said.is_empty() {
                fine.push(name(id));
            } else {
                o.push_str(&format!("{right}{}:\n", name(id)));
            }
            for s in &said {
                // (a message that is not in our own list may say anything)
                let args: Vec<String> = s.args.iter().map(|a| own(&self.arg(&s.key, a))).collect();
                let msg = m.filter(|m| m.msg.contains_key(&s.key)).map_or(GONE.to_string(), |m| m.text(&s.key, &args, lang));
                let sign = match s.level {
                    Level::Fail => "✗",
                    Level::Warn => "!",
                    _ => "·",
                };
                o.push_str(&format!("{right}  {sign} {msg}\n"));
            }
            let facts: Vec<String> = r.facts.iter().filter_map(|(k, v)| Some(format!("{} {}", m?.msg.get(k)?.get(lang), own(&self.fact(k, v)?)))).collect();
            if !said.is_empty() && !facts.is_empty() {
                o.push_str(&format!("{right}    {}\n", facts.join(" · ")));
            }
        }
        row(&mut o, w("Nothing found for", "لم نجد خللًا يخص"), &fine.join(and));

        head(&mut o, w("Services that failed", "خدمات تعطّلت"));
        let (known, others): (Vec<_>, Vec<_>) = self.failed.iter().partition(|f| self.units.contains(&template(&f.1)));
        for (_, u, why) in &known {
            let why = if !why.is_empty() && why.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') { why } else { "?" };
            row(&mut o, &template(u), &own(why));
        }
        if !others.is_empty() {
            row(&mut o, w("Not from a package, name left out", "ليست من حزمة، والاسم محذوف"), &others.len().to_string());
        }
        if self.failed.is_empty() {
            o.push_str(&format!("{none}\n"));
        }

        head(&mut o, w("Programs that crashed in the last two days", "برامج انهارت في اليومين الأخيرين"));
        let crash = |(exe, sig): &(String, String)| {
            let exe = if scrub::system_path(exe) { exe.as_str() } else { GONE };
            let sig = if sig.starts_with("SIG") && sig.len() < 10 && sig.bytes().all(|b| b.is_ascii_uppercase()) { sig } else { "?" };
            format!("{exe} {sig}")
        };
        let mut c = counted(self.crashes.iter().map(crash));
        c.sort_by_key(|c| std::cmp::Reverse(c.1));
        c.truncate(LINES);
        if c.is_empty() {
            o.push_str(&format!("{none}\n"));
        }
        c.into_iter().for_each(|c| o.push_str(&format!("{}\n", times(c))));

        head(&mut o, w("Errors in the log of the last two days", "أخطاء السجل في اليومين الأخيرين"));
        match &self.log {
            None => o.push_str(w("could not be read\n", "تعذّرت قراءته\n")),
            Some(l) => {
                let v = self.log_lines(l);
                if v.is_empty() {
                    o.push_str(&format!("{none}\n"));
                }
                v.into_iter().for_each(|l| o.push_str(&format!("{l}\n")));
            }
        }

        head(&mut o, w("Last changes with Andalus", "آخر التغييرات بأندلس"));
        if self.runs.is_empty() {
            o.push_str(&format!("{none}\n"));
        }
        for r in &self.runs {
            let mut v = vec![format!("{} {}", w("changes:", "التغييرات:"), r.changes)];
            if r.failures > 0 {
                v.push(format!("{} {}", w("failed:", "فشل منها:"), r.failures));
            }
            if r.undone {
                v.push(w("undone", "تم التراجع عنها").into());
            }
            let ids: Vec<&str> = r.ids.iter().filter(|i| self.ids.contains(*i)).map(String::as_str).collect();
            let more = ids.len().saturating_sub(12);
            let list = ids[..ids.len() - more].join(" ");
            o.push_str(&format!("{}  {}{}{}\n", own(&day(r.time)), v.join(and), if list.is_empty() { String::new() } else { format!("  {}", own(&format!("[{list}]"))) }, if more > 0 { format!(" +{more}") } else { String::new() }));
        }
        // the person's own words stand first, as they were written: the net is for what we read
        let mut b = begin;
        let symptom = said.symptom.as_deref().and_then(|x| s?.get(x)).map(|x| x.name.get(lang).to_string());
        let text = said.text.trim();
        if symptom.is_some() || !text.is_empty() {
            head(&mut b, w("What happens", "ما الذي يحدث"));
            symptom.into_iter().chain((!text.is_empty()).then(|| text.to_string())).for_each(|l| b.push_str(&format!("{l}\n")));
        }
        let tried: Vec<String> = said.tried.iter().filter_map(|x| s?.step.get(x)).map(|x| format!("- {}\n", x.name().get(lang).trim_end_matches('…'))).collect();
        if !tried.is_empty() {
            head(&mut b, w("Tried, without success", "جُرّب ولم ينفع"));
            b.push_str(&tried.concat());
        }
        b + &scrub::net(&o)
    }

    /// The most frequent first; a chatty program does not take the room of the others.
    fn log_lines(&self, l: &[(String, String)]) -> Vec<String> {
        let program = |p: &str| self.programs.contains(p);
        let mut out = vec![];
        for who in SPEAKERS.iter().chain([&SHELL]) {
            let of = l.iter().filter(|(w, _)| w == who).rev().filter_map(|(_, m)| {
                let t = if *who == SHELL { shell_line(m)? } else { scrub::line(m, &self.names, &program) };
                (!t.is_empty()).then_some(format!("{who}: {t}"))
            });
            let mut v = counted(of);
            v.sort_by_key(|x| std::cmp::Reverse(x.1));
            v.truncate(if *who == "kernel" { LINES } else { LINES / 3 });
            out.extend(v.into_iter().map(times));
        }
        out
    }
}

/// "file:///usr/share/x/main.qml:12:5: TypeError: Cannot read …" → "main.qml:12 TypeError".
fn shell_line(m: &str) -> Option<String> {
    let (path, rest) = m.strip_prefix("file://")?.split_once(".qml:")?;
    let path = format!("{path}.qml");
    if !scrub::system_path(&path) {
        return None;
    }
    let mut p = rest.splitn(3, ':');
    let at: u32 = p.next()?.trim().parse().ok()?;
    let kind = ["TypeError", "ReferenceError", "SyntaxError", "RangeError"].iter().find(|k| rest.contains(&format!(" {k}:"))).unwrap_or(&"");
    Some(format!("{path}:{at} {kind}").trim().to_string())
}

/// Read and put into words: what `andalus report` prints and Andalus Center shows. Not for the
/// window's own thread.
pub fn make(lang: Lang, said: &Own, step: &dyn Fn(usize, usize)) -> String {
    let (m, s) = (Manifest::load().ok(), Symptoms::load().ok());
    read(step).text(m.as_ref(), s.as_ref(), said, lang)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn set(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// A PC nobody has. Personal things stand in every field that could have them.
    fn sample() -> Raw {
        let s = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
        let check = |t: &str| Some(trouble::parse(t));
        let screen = include_str!("../samples/screens/one.json");
        let mut layout = screens::parse_doctor(screen, &BTreeMap::new()).unwrap();
        layout.screens[0].key = "SECRET-KEY".into();
        Raw {
            now: 1_798_372_800,
            versions: s(&[("Andalus Center", "0.12.0"), ("Mesa", "3:26.3.3-1"), ("Plasma", "6.8.4-1.1"), ("KWin", "6.8.4-3.1"), ("Noctalia", "5.8.0-1.1")]),
            update: last_update(include_str!("../samples/trouble/pacman.log")),
            os: "CachyOS".into(),
            desktop: "KDE".into(),
            session: "wayland".into(),
            hardware: hardware::Facts { vendor: "Sample Maker".into(), product: "Example Laptop 15".into(), board: "EX15".into(), bios: "1.07".into(), kernel: "7.4.0-1-cachyos".into(), modes: vec!["low-power".into(), "balanced".into(), "performance".into()], ..Default::default() },
            cpu: "Ryzen 7 7840HS".into(),
            gpus: s(&[("Radeon 780M", "amdgpu")]),
            memory: Some(33_285_996_544),
            disk: Some(("btrfs".into(), 1_022_505_254_912, 407_021_477_888)),
            screens: Some(layout),
            checks: vec![
                ("audio".into(), check("@status\tok\taudio_out_ok\tMariam's AirPods\t40%\n@fact\tts_output\tMariam's AirPods\n@fact\tts_server\tPipeWire")),
                ("network".into(), check("@status\tinfo\tnet_restarted\tHome of Mariam\n@fact\tts_gateway\t192.168.178.1\n@fact\tts_dns\tsystemd-resolved")),
                ("steam".into(), check("@status\tfail\tsteam_lib32_missing\tlib32-vulkan-radeon mariams-own-package\n@fact\tts_mesa\t26.3.3")),
                ("disk-space".into(), check("@status\twarn\tdisk_nearly_full_root\t91%\t38 GB\n/home/mariam/Films 200G\n@status\twarn\tmade_up_key\tmariam")),
                ("printer".into(), check("@status\twarn\tprint_disabled\tMariam_Office\n@fact\tts_default_printer\tMariam_Office")),
                ("packages".into(), None),
                ("freeze".into(), check("@status\twarn\tfreeze_memory\tmariam-render\n@status\twarn\tfreeze_hard\t1\t3\t2026-12-26 21:40")),
                ("crashes".into(), check("@status\twarn\tcrashes_found\tmariam-tool\t3\n@status\tinfo\tcrashes_updated\tfirefox\t2")),
                ("stutter".into(), check("@status\twarn\tstutter_rate\tDP-1\t60\t180\n@status\twarn\tstutter_held\thigh-operating-temperature")),
                ("sleep".into(), check("@status\twarn\tsleep_no_wake\t2026-12-26 09:12")),
                ("since-update".into(), check("@status\tinfo\tsince_update\t2026-12-26 08:30\t41\n@status\tinfo\tsince_part_kernel\nmariam's line")),
                ("bluetooth".into(), check("@status\tinfo\taudio_call_mode\tMariam's AirPods")),
                ("update-try".into(), check("@status\tfail\ttry_holds\tlina-theme firefox")),
            ],
            failed: vec![
                (false, "cups.service".into(), "exit-code".into()),
                (false, "openvpn-client@mariams-work.service".into(), "timeout".into()),
                (true, "backup-of-mariam.service".into(), "exit-code".into()),
                (false, "run-media-mariam-USB\\x20Stick.mount".into(), "exit-code".into()),
            ],
            crashes: s(&[("/usr/bin/plasmashell", "SIGSEGV"), ("/usr/bin/plasmashell", "SIGSEGV"), ("/home/mariam/bin/my-game", "SIGABRT")]),
            log: Some(s(&[
                ("kernel", "amdgpu 0000:c4:00.0: ring gfx_0.0.0 timeout, signaled seq=1234, emitted seq=1236"),
                ("kernel", "usb 1-4: device descriptor read/64, error -71"),
                ("kernel", "usb 1-4: device descriptor read/64, error -71"),
                ("kernel", "Out of memory: Killed process 4242 (mariam-render) total-vm:123kB"),
                ("kernel", "wlan0: deauthenticated from a4:b1:c2:d3:e4:f5 (Reason: 3)"),
                ("kwin_wayland", "Invalid framebuffer status:  \"GL_FRAMEBUFFER_INCOMPLETE_ATTACHMENT\""),
                ("kwin_wayland", "cannot open /home/mariam/صور العائلة/عيد.jpg"),
                ("wireplumber", "node bluez_output.38_18_4C_AA_BB_CC.1 of host lina-pc failed"),
                ("plasmashell", "file:///usr/share/plasma/plasmoids/org.kde.plasma.x/contents/ui/main.qml:12:5: TypeError: Cannot read property 'Mariam' of null"),
                ("plasmashell", "file:///home/mariam/.local/share/plasma/x/main.qml:3: TypeError: x"),
                ("plasmashell", "Now playing: Mariam's song"),
            ])),
            runs: vec![
                Run { time: 1_798_300_000, changes: 3, ids: vec!["sticky-keys".into(), "mariams-tweak".into()], failures: 1, undone: false },
                Run { time: 1_797_000_000, changes: 14, ids: vec!["kwin-effects".into(), "steam".into()], failures: 0, undone: true },
            ],
            names: Names::new(["mariam", "Mariam Haddad", "lina-pc"]),
            packages: set(&["lib32-vulkan-radeon", "firefox", "lina-theme"]),
            units: set(&["cups.service", "openvpn-client@.service"]),
            programs: set(&["plasmashell", "kwin_wayland"]),
            ids: set(&["sticky-keys", "kwin-effects", "steam"]),
        }
    }

    const SECRETS: &[&str] = &["ariam", "Haddad", "lina", "SECRET", "192.168", "a4:b1", "38_18", "AirPods", "Office", "my-game", "العائلة", "عيد.jpg", "/home", "USB", "Films", "song", "made_up_key"];

    /// The sample in the folder `samples` is this very text (made anew with ANDALUS_WRITE=1): it also
    /// stands in for a real one in the pictures.
    #[test]
    fn nothing_personal_is_in_any_part() {
        let (m, s) = (Manifest::load().unwrap(), Symptoms::load().unwrap());
        for (lang, file) in [(Lang::En, "report-en.txt"), (Lang::Ar, "report-ar.txt")] {
            let said = Own { text: if lang == Lang::Ar { "منذ أمس، وفي كل الألعاب." } else { "Since yesterday, in every game." }.into(), symptom: Some("game-slow".into()), tried: vec!["full-power".into(), "restart-pc".into(), "no-such-step".into()] };
            let t = sample().text(Some(&m), Some(&s), &said, lang);
            let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples").join(file);
            if std::env::var_os("ANDALUS_WRITE").is_some() {
                std::fs::write(&p, &t).unwrap();
            }
            assert_eq!(std::fs::read_to_string(&p).unwrap_or_default(), t, "ANDALUS_WRITE=1 makes {file} anew");
            for s in SECRETS {
                assert!(!t.contains(s), "{s} is in the report:\n{t}");
            }
            let t = t.replace(['\u{2066}', '\u{2069}'], "");
            for s in ["7.4.0-1-cachyos", "26.3.3", "Ryzen 7 7840HS", "amdgpu 0000:c4:00.0: ring gfx_0.0.0 timeout", "(×2)", "lib32-vulkan-radeon […]", "91%", "cups.service: exit-code", "openvpn-client@.service: timeout", "/usr/bin/plasmashell SIGSEGV  (×2)", "main.qml:12 TypeError", "[sticky-keys]", "EX15", "[…] firefox", "DP-1", "high-operating-temperature", "linux-cachyos 7.3.9-1 → 7.4.0-1", "2026-12-26 21:40", "GL_FRAMEBUFFER_INCOMPLETE_ATTACHMENT"] {
                assert!(t.contains(s), "{s} is missing:\n{t}");
            }
        }
    }

    #[test]
    fn a_pc_that_says_nothing() {
        for lang in [Lang::En, Lang::Ar] {
            let t = Raw::default().text(None, None, &Own::default(), lang);
            assert!(t.contains("1970-01-01") && t.matches("\n## ").count() == 8, "{t}");
        }
    }

    #[test]
    fn the_persons_own_words_stand_as_they_are() {
        let s = Symptoms::load().unwrap();
        let said = Own { text: "  My PC lina-pc, 192.168.1.7\nsecond line ".into(), symptom: Some("no-sound".into()), tried: vec!["unmute".into()] };
        let t = sample().text(None, Some(&s), &said, Lang::En);
        assert!(t.contains("\n## What happens\nNo sound\nMy PC lina-pc, 192.168.1.7\nsecond line\n\n## Tried, without success\n- Unmute\n\n## Versions\n"), "{t}");
        // nothing said: no empty heading
        assert!(!sample().text(None, Some(&s), &Own { text: " ".into(), ..Default::default() }, Lang::En).contains("What happens"));
    }

    #[test]
    fn the_last_full_update() {
        let u = last_update(include_str!("../samples/trouble/pacman.log")).unwrap();
        assert_eq!((u.day.as_str(), u.packages, u.parts.len()), ("2026-12-26", 4, 3));
        assert_eq!(last_update("[2026-12-26T08:30:00+0300] [PACMAN] starting full system upgrade\n"), None);
        assert_eq!(last_update(""), None);
    }

    #[test]
    fn days() {
        assert_eq!([zone("+0300\n"), zone("-0330"), zone("")], [10_800, -12_600, 0]);
        assert_eq!([day(0), day(951_782_400), day(1_798_372_800), day(1_798_761_599)], ["1970-01-01", "2000-02-29", "2026-12-27", "2026-12-31"]);
    }

    #[test]
    fn every_fact_that_may_be_told_exists() {
        let m = Manifest::load().unwrap();
        for k in FACTS.iter().chain(PARTS) {
            assert!(m.msg.contains_key(*k), "{k}");
        }
    }
}
