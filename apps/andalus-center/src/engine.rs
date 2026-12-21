//! Everything the GUI needs from andalus-core, computed off the UI thread: the probed system, the
//! catalog, the tweaks with their current state, preflight checks and plans.
use andalus_core::catalog::Catalog;
use andalus_core::l10n::Text;
use andalus_core::plan::{self, Plan};
use andalus_core::profile::Profile;
use andalus_core::system::{have, output, System};
use andalus_core::tweaks::{self, Check, Tweak};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

/// Run blocking work on a worker thread and await its result from the UI thread.
pub async fn bg<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    gtk::gio::spawn_blocking(f).await.unwrap_or_else(|_| panic!("worker thread panicked"))
}

#[derive(Debug, Clone, PartialEq)]
pub enum TState {
    /// every action already in the wanted state
    Applied,
    /// these changes are needed
    Needed(Vec<Text>),
    /// some checks cannot be made without root
    Unknown(Vec<Text>),
    /// needs these packages first
    NotApplicable(Vec<String>),
    /// this hardware cannot do it (e.g. no "performance" power profile)
    Unavailable(Vec<Text>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Warn,
    Fail,
    Info,
}

#[derive(Debug, Clone)]
pub struct PreCheck {
    /// string-table key of the title
    pub key: &'static str,
    pub level: Level,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct Hardware {
    pub cpu: String,
    pub gpus: Vec<String>,
    pub chwd_installed: Vec<String>,
    pub chwd_available: bool,
    /// microcode package for this CPU and whether it is installed
    pub microcode: Option<(String, bool)>,
    pub memory_gb: f64,
}

pub struct Ctx {
    pub sys: Arc<System>,
    pub cat: Arc<Catalog>,
    pub tweaks: Arc<Vec<Tweak>>,
    pub states: HashMap<String, TState>,
    /// app id -> how it is installed ("repo", "aur", "flatpak", "webapp")
    pub installed: HashMap<String, &'static str>,
    pub pre: Vec<PreCheck>,
    pub hw: Hardware,
    pub hostname: String,
    pub reference_tweaks: Vec<String>,
    /// the tweaks of the Andalus profile (data/profiles/andalus.toml)
    pub andalus_tweaks: Vec<String>,
    pub helper: bool,
    /// the Andalus Studio app (andalus-studio package) is installed: the desktop needs it
    pub studio: bool,
}

impl Ctx {
    pub fn tweak(&self, id: &str) -> Option<&Tweak> {
        self.tweaks.iter().find(|t| t.id == id)
    }

    pub fn state(&self, id: &str) -> TState {
        self.states.get(id).cloned().unwrap_or(TState::Unknown(vec![]))
    }

    /// Tweaks shown on the Desktop page: the Andalus desktop experience.
    pub fn is_desktop(t: &Tweak) -> bool {
        let c = t.category.as_str();
        c.starts_with("desktop") || matches!(c, "andalus" | "shell" | "theme" | "theming" | "shortcuts" | "noctalia" | "look")
    }

    pub fn is_gaming(t: &Tweak) -> bool {
        t.category == "gaming"
    }

    /// Brave's policy and profile settings: on the Apps page, with the browser.
    pub fn is_browser(t: &Tweak) -> bool {
        t.category == "browser"
    }

    pub fn is_driver(t: &Tweak) -> bool {
        t.id == "drivers" || t.category == "drivers" || t.actions.iter().all(|a| matches!(a, tweaks::Action::Drivers))
    }

    pub fn desktop_tweaks(&self) -> Vec<&Tweak> {
        self.tweaks.iter().filter(|t| Self::is_desktop(t)).collect()
    }

    pub fn gaming_tweaks(&self) -> Vec<&Tweak> {
        self.tweaks.iter().filter(|t| Self::is_gaming(t) && !Self::is_driver(t)).collect()
    }

    pub fn system_tweaks(&self) -> Vec<&Tweak> {
        self.tweaks.iter().filter(|t| !Self::is_desktop(t) && !Self::is_gaming(t) && !Self::is_driver(t) && !Self::is_browser(t)).collect()
    }

    pub fn browser_tweaks(&self) -> Vec<&Tweak> {
        self.tweaks.iter().filter(|t| Self::is_browser(t)).collect()
    }

    pub fn driver_tweak(&self) -> Option<&Tweak> {
        self.tweaks.iter().find(|t| Self::is_driver(t))
    }

    /// The bundle that already does everything tweak `id` does (the Andalus desktop experience
    /// and its single steps), if any.
    pub fn included_in(&self, id: &str) -> Option<&Tweak> {
        let t = self.tweak(id)?;
        self.tweaks.iter().find(|b| b.actions.len() > t.actions.len() && b.includes(t))
    }
}

pub fn tweak_state(t: &Tweak, sys: &System) -> TState {
    if !t.applicable(sys, &BTreeSet::new()) {
        return TState::NotApplicable(t.when_installed.iter().filter(|p| !sys.installed(p)).cloned().collect());
    }
    match t.precheck(sys) {
        Some(Check::Unavailable(why)) => return TState::Unavailable(vec![why]),
        Some(_) => return TState::Applied,
        None => {}
    }
    let mut needed = vec![];
    let mut unknown = vec![];
    let mut unavailable = vec![];
    for a in &t.actions {
        match a.check(sys) {
            Check::Ok => {}
            Check::Needed(d) => needed.push(d),
            Check::Unknown(d) => unknown.push(d),
            Check::Unavailable(d) => unavailable.push(d),
        }
    }
    if !needed.is_empty() {
        TState::Needed(needed)
    } else if !unknown.is_empty() {
        TState::Unknown(unknown)
    } else if !unavailable.is_empty() {
        TState::Unavailable(unavailable)
    } else {
        TState::Applied
    }
}

fn hardware(sys: &System) -> Hardware {
    let cpuinfo = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let cpu = cpuinfo.lines().find_map(|l| l.strip_prefix("model name")).map(|v| v.trim_start_matches([' ', '\t', ':']).trim().to_string()).unwrap_or_default();
    let vendor = cpuinfo.lines().find_map(|l| l.strip_prefix("vendor_id")).map(|v| v.trim_start_matches([' ', '\t', ':']).trim().to_string()).unwrap_or_default();
    let microcode = match vendor.as_str() {
        "AuthenticAMD" => Some("amd-ucode"),
        "GenuineIntel" => Some("intel-ucode"),
        _ => None,
    }
    .map(|p| (p.to_string(), sys.installed(p)));
    let gpus = output("lspci", &[], 5)
        .unwrap_or_default()
        .lines()
        .filter(|l| l.contains("VGA compatible controller") || l.contains("3D controller") || l.contains("Display controller"))
        .filter_map(|l| l.split_once(": ").map(|x| x.1))
        .map(|s| s.split(" (rev").next().unwrap_or(s).trim().to_string())
        .collect();
    let chwd_available = have("chwd");
    let chwd_installed = if chwd_available { tweaks::chwd_installed().unwrap_or_default() } else { vec![] };
    let memory_gb = std::fs::read_to_string("/proc/meminfo")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f64>().ok())
        .map(|kb| kb / 1024.0 / 1024.0)
        .unwrap_or(0.0);
    Hardware { cpu, gpus, chwd_installed, chwd_available, microcode, memory_gb }
}

fn internet() -> (Level, String) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::net::ToSocketAddrs;
        let r = ["archlinux.org:443", "mirror.cachyos.org:443"].iter().find_map(|h| {
            let addr = h.to_socket_addrs().ok()?.next()?;
            std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok().map(|_| h.trim_end_matches(":443").to_string())
        });
        let _ = tx.send(r);
    });
    match rx.recv_timeout(Duration::from_secs(7)) {
        Ok(Some(h)) => (Level::Ok, h),
        _ => (Level::Fail, String::new()),
    }
}

fn disk_free() -> Option<(u64, u64)> {
    let o = output("df", &["-B1", "--output=avail,size", "/"], 5)?;
    let l = o.lines().nth(1)?;
    let mut it = l.split_whitespace();
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

pub fn gib(b: u64) -> f64 {
    b as f64 / 1024.0 / 1024.0 / 1024.0
}

fn preflight(sys: &System, hw: &Hardware, helper: bool) -> Vec<PreCheck> {
    let mut v = vec![];
    let (lvl, host) = internet();
    v.push(PreCheck { key: "pre.internet", level: lvl, detail: host });
    match disk_free() {
        Some((free, size)) => {
            let lvl = if free < 5 << 30 { Level::Fail } else if free < 20 << 30 { Level::Warn } else { Level::Ok };
            v.push(PreCheck { key: "pre.disk", level: lvl, detail: format!("{:.0} / {:.0} GiB", gib(free), gib(size)) });
        }
        None => v.push(PreCheck { key: "pre.disk", level: Level::Warn, detail: String::new() }),
    }
    let locked = std::path::Path::new("/var/lib/pacman/db.lck").exists();
    v.push(PreCheck { key: "pre.lock", level: if locked { Level::Warn } else { Level::Ok }, detail: if locked { "/var/lib/pacman/db.lck".into() } else { String::new() } });
    let fs = output("findmnt", &["-no", "FSTYPE", "/"], 5).unwrap_or_default().trim().to_string();
    let snapper = sys.installed("snapper");
    let snap_pac = sys.installed("snap-pac");
    let lvl = if fs == "btrfs" && snapper { Level::Ok } else { Level::Warn };
    let mut d = vec![if fs.is_empty() { "?".to_string() } else { fs }];
    d.push(format!("snapper {}", if snapper { "✓" } else { "✗" }));
    d.push(format!("snap-pac {}", if snap_pac { "✓" } else { "✗" }));
    v.push(PreCheck { key: "pre.snapshots", level: lvl, detail: d.join(" · ") });
    let lvl = if sys.os_id == "cachyos" { Level::Ok } else if sys.is_arch() { Level::Warn } else { Level::Fail };
    v.push(PreCheck { key: "pre.os", level: lvl, detail: format!("{} · {}", sys.os_name, sys.kernel) });
    let gpu = if hw.gpus.is_empty() { "?".to_string() } else { hw.gpus.join(" · ") };
    let chwd = if !hw.chwd_available {
        "chwd ✗".to_string()
    } else if hw.chwd_installed.is_empty() {
        "chwd: –".to_string()
    } else {
        format!("chwd: {}", hw.chwd_installed.join(", "))
    };
    v.push(PreCheck { key: "pre.gpu", level: if hw.chwd_available { Level::Ok } else { Level::Warn }, detail: format!("{gpu}\n{chwd}") });
    // the PC's own battery (not a mouse or headset: those have scope "Device"), and no mains power
    let supplies: Vec<std::path::PathBuf> = std::fs::read_dir("/sys/class/power_supply").map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    let read = |p: &std::path::Path, f: &str| std::fs::read_to_string(p.join(f)).map(|s| s.trim().to_string()).unwrap_or_default();
    let mains = supplies.iter().any(|p| read(p, "type") == "Mains" && read(p, "online") == "1");
    let on_battery = !mains
        && supplies.iter().any(|p| read(p, "type") == "Battery" && read(p, "scope") != "Device" && read(p, "status") == "Discharging");
    v.push(PreCheck { key: "pre.power", level: if on_battery { Level::Warn } else { Level::Ok }, detail: String::new() });
    v.push(PreCheck { key: "pre.helper", level: if helper { Level::Ok } else { Level::Warn }, detail: andalus_core::job::HELPER_PATH.into() });
    v
}

/// The whole context, computed on a worker thread.
pub fn load() -> Result<Ctx, String> {
    let cat = Catalog::load()?;
    let tw = tweaks::load()?;
    let mut sys = System::probe();
    // screenshots and UI tests: pretend these packages are installed (e.g. "konsole dolphin haruna")
    if let Ok(v) = std::env::var("ANDALUS_CENTER_FAKE_INSTALLED") {
        for p in v.split_whitespace().filter(|p| andalus_core::job::valid_package(p)) {
            sys.packages.entry(p.to_string()).or_insert_with(|| andalus_core::system::LocalPkg { version: "0-fake".into(), explicit: true, ..Default::default() });
        }
    }
    let installed = cat.apps.iter().filter_map(|a| plan::installed_via(a, &sys).map(|v| (a.id.clone(), v))).collect();
    // checks call systemctl, kreadconfig6, chwd and task scripts: run them side by side
    let states: HashMap<String, TState> = std::thread::scope(|s| {
        let hs: Vec<_> = tw.iter().map(|t| s.spawn(|| (t.id.clone(), tweak_state(t, &sys)))).collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    let hw = hardware(&sys);
    let helper = andalus_core::apply::helper_available();
    let pre = preflight(&sys, &hw, helper);
    let hostname = std::fs::read_to_string("/etc/hostname").unwrap_or_default().trim().to_string();
    let ids: BTreeSet<&str> = tw.iter().map(|t| t.id.as_str()).collect();
    let known = |id: &str| -> Vec<String> { Profile::find(id).map(|p| p.tweaks.into_iter().filter(|t| ids.contains(t.as_str())).collect()).unwrap_or_default() };
    let reference_tweaks = known("reference");
    let andalus_tweaks = known("andalus");
    let studio = tweaks::studio_installed();
    Ok(Ctx { sys: Arc::new(sys), cat: Arc::new(cat), tweaks: Arc::new(tw), states, installed, pre, hw, hostname, reference_tweaks, andalus_tweaks, helper, studio })
}

/// plan::build on a worker thread.
pub async fn plan(ctx: &Ctx, profile: Profile) -> Result<Plan, String> {
    let (cat, tw, sys) = (ctx.cat.clone(), ctx.tweaks.clone(), ctx.sys.clone());
    bg(move || plan::build(&profile, &cat, &tw, &sys)).await
}

/// This machine as a profile: the same logic as `andalus profile export`, including which app is
/// the default where several of one role are installed.
pub fn export_from(cat: &Catalog, tweaks: &[Tweak], states: &HashMap<String, TState>, installed: &HashMap<String, &'static str>, hostname: &str) -> Profile {
    let apps: Vec<String> = cat.apps.iter().filter(|a| installed.contains_key(&a.id)).map(|a| a.id.clone()).collect();
    let applied: Vec<String> = tweaks.iter().filter(|t| states.get(&t.id) == Some(&TState::Applied)).map(|t| t.id.clone()).collect();
    let defaults = andalus_core::roles::current_defaults(cat, &apps.iter().cloned().collect());
    Profile {
        name: format!("{hostname} export"),
        description: "Exported from Andalus Center (Profiles → Export)".into(),
        apps,
        // never "remove every other app of the role" on the PC that imports it: that PC's own
        // apps are its owner's business (the defaults still follow this PC)
        replace_defaults: false,
        set_defaults: true,
        defaults,
        tweaks: applied,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_never_removes_apps_on_the_importing_pc() {
        let cat = Catalog::parse("[[category]]\nid = \"x\"\nname = \"X\"\n[[app]]\nid = \"vlc\"\nname = \"VLC\"\ndescription = \"d\"\ncategory = \"x\"\nsource = \"repo\"\nrecommended = true\npackages.pacman = [\"vlc\"]\n").unwrap();
        let installed: HashMap<String, &'static str> = [("vlc".to_string(), "repo")].into_iter().collect();
        let p = export_from(&cat, &[], &HashMap::new(), &installed, "pc");
        assert_eq!(p.apps, ["vlc"]);
        assert!(!p.replace_defaults, "importing it elsewhere must not remove that PC's apps");
        assert!(p.remove.is_empty());
        assert!(p.set_defaults);
        // and it says so in the file
        assert!(!p.to_toml().contains("replace_defaults = true"));
    }
}
