//! Everything the GUI needs from andalus-core, computed off the UI thread: the probed system, the
//! catalog, the tweaks with their current state, preflight checks and plans.
use andalus_core::catalog::Catalog;
use andalus_core::plan::{self, Plan};
use andalus_core::profile::Profile;
use andalus_core::system::{have, output, System};
use andalus_core::tweaks::{self, Tweak};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

/// Run blocking work on a worker thread and await its result from the UI thread.
pub async fn bg<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    gtk::gio::spawn_blocking(f).await.unwrap_or_else(|_| panic!("worker thread panicked"))
}

/// A tweak's state (shared with the CLI: `Tweak::state`).
pub use andalus_core::tweaks::TweakState as TState;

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
    /// (a setting that works at once changes its own: crate::now)
    pub states: std::cell::RefCell<HashMap<String, TState>>,
    /// why a setting waits for the review; None: it may work at once
    pub waits: std::cell::RefCell<HashMap<String, Option<andalus_core::now::Wait>>>,
    /// app id -> how it is installed ("repo", "aur", "flatpak", "webapp")
    pub installed: HashMap<String, &'static str>,
    /// the setup wizard's preflight checks (one of them connects to the internet): read right
    /// after the context when the wizard is open, else when its page is first shown
    /// ([`Ctx::preflight`])
    pub pre: Arc<std::sync::OnceLock<Vec<PreCheck>>>,
    pub hw: Hardware,
    pub hostname: String,
    pub reference_tweaks: Vec<String>,
    /// the tweaks of the Andalus profile (data/profiles/andalus.toml)
    pub andalus_tweaks: Vec<String>,
    pub helper: bool,
    /// the Andalus Studio app (andalus-studio package) is installed: the desktop needs it
    pub studio: bool,
    /// the desktop look: sections, choice groups, presets (data/appearance)
    pub look: Arc<andalus_core::look::Look>,
}

impl Ctx {
    /// The preflight checks, read now (off the UI thread) unless the context has them already.
    pub async fn preflight(&self) -> Vec<PreCheck> {
        if let Some(v) = self.pre.get() {
            return v.clone();
        }
        let (cell, sys, hw, helper) = (self.pre.clone(), self.sys.clone(), self.hw.clone(), self.helper);
        bg(move || cell.get_or_init(|| preflight(&sys, &hw, helper)).clone()).await
    }

    pub fn tweak(&self, id: &str) -> Option<&Tweak> {
        self.tweaks.iter().find(|t| t.id == id)
    }

    pub fn state(&self, id: &str) -> TState {
        self.states.borrow().get(id).cloned().unwrap_or(TState::Unknown(vec![]))
    }

    /// Look options (data/appearance, one choice group each): the Look page's, never a switch on
    /// the other pages.
    pub fn is_look(t: &Tweak) -> bool {
        t.choice.is_some()
    }

    /// Tweaks shown on the Desktop page: the Andalus desktop experience.
    pub fn is_desktop(t: &Tweak) -> bool {
        let c = t.category.as_str();
        !Self::is_look(t) && (c.starts_with("desktop") || matches!(c, "andalus" | "shell" | "theme" | "theming" | "shortcuts" | "noctalia"))
    }

    pub fn is_gaming(t: &Tweak) -> bool {
        t.category == "gaming"
    }

    pub fn is_driver(t: &Tweak) -> bool {
        // a tweak made only of `includes` (kde-settings) has no actions: not a driver step
        t.id == "drivers" || t.category == "drivers" || (!t.actions.is_empty() && t.actions.iter().all(|a| matches!(a, tweaks::Action::Drivers)))
    }

    pub fn gaming_tweaks(&self) -> Vec<&Tweak> {
        self.tweaks.iter().filter(|t| Self::is_gaming(t) && !Self::is_driver(t)).collect()
    }

    pub fn driver_tweak(&self) -> Option<&Tweak> {
        self.tweaks.iter().find(|t| Self::is_driver(t))
    }

    /// The bundle that already does everything tweak `id` does (the Andalus desktop experience
    /// and its single steps), if any.
    pub fn included_in(&self, id: &str) -> Option<&Tweak> {
        let t = self.tweak(id)?;
        self.tweaks.iter().find(|b| (!b.included.is_empty() || b.actions.len() > t.actions.len()) && b.includes_in(t, &self.tweaks))
    }
}

pub fn tweak_state(t: &Tweak, sys: &System) -> TState {
    t.state(sys)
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
    let gpus = andalus_core::sensors::graphics_cards().into_iter().map(|c| c.name).collect();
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

/// What pacman would download for these packages and what they need, in bytes (it only reads the
/// package lists; None: one of them is unknown there).
pub fn download_size(pkgs: &[String]) -> Option<u64> {
    let mut args = vec!["-Sp", "--print-format", "%s", "--"];
    args.extend(pkgs.iter().map(String::as_str));
    let out = output("pacman", &args, 20)?;
    let v: Vec<u64> = out.lines().filter_map(|l| l.trim().parse().ok()).collect();
    (!v.is_empty()).then(|| v.iter().sum())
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
    // the tools by name when present; a missing one says so in words (no ✓/✗ glyphs: the UI
    // face drew them like a square-root sign)
    let mut d = vec![if fs.is_empty() { "?".to_string() } else { fs }];
    for (tool, ok) in [("snapper", snapper), ("snap-pac", snap_pac)] {
        d.push(if ok { tool.to_string() } else { crate::i18n::trf("p6.tool_missing", &[&tool]) });
    }
    v.push(PreCheck { key: "pre.snapshots", level: lvl, detail: d.join(" · ") });
    let lvl = if sys.os_id == "cachyos" { Level::Ok } else if sys.is_arch() { Level::Warn } else { Level::Fail };
    v.push(PreCheck { key: "pre.os", level: lvl, detail: format!("{} · {}", sys.os_name, sys.kernel) });
    // the cards' marketing names and the driver set in words (lspci's lines: the Drivers page tooltip)
    let gpu = if hw.gpus.is_empty() { "?".to_string() } else { hw.gpus.iter().map(|g| crate::pages::dashinfo::short_gpu(g)).collect::<Vec<_>>().join(" · ") };
    let chwd = if !hw.chwd_available {
        crate::i18n::tr("drv.no_chwd").to_string()
    } else if hw.chwd_installed.is_empty() {
        crate::i18n::tr("p6.no_driver_set").to_string()
    } else {
        format!("{}: {}", crate::i18n::tr("drv.profiles"), crate::widgets::driver_sets(&hw.chwd_installed))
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

/// A scoped thread's result; its panic goes on in this thread.
fn joined<T>(r: std::thread::Result<T>) -> T {
    r.unwrap_or_else(|e| std::panic::resume_unwind(e))
}

type Loaded = std::sync::mpsc::Receiver<Result<Ctx, String>>;

/// A load started at application start-up, before the window is built (see [`take_early`]).
static EARLY: std::sync::Mutex<Option<Loaded>> = std::sync::Mutex::new(None);

/// Start loading the context now, on its own thread.
pub fn load_early() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(load());
    });
    *EARLY.lock().unwrap_or_else(|e| e.into_inner()) = Some(rx);
}

/// The load [`load_early`] started, once.
pub fn take_early() -> Option<Loaded> {
    EARLY.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The whole context, computed on a worker thread (the preflight checks later: [`Ctx::preflight`]).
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
    // (or that these are not)
    if let Ok(v) = std::env::var("ANDALUS_CENTER_FAKE_MISSING") {
        v.split_whitespace().for_each(|p| drop(sys.packages.remove(p)));
    }
    let installed = cat.apps.iter().filter_map(|a| plan::installed_via(a, &sys).map(|v| (a.id.clone(), v))).collect();
    // checks call systemctl, kreadconfig6, chwd and task scripts: run them side by side, each task
    // script or GSettings key once (several tweaks share them; nothing changes meanwhile)
    sys.memo = Some(Default::default());
    // the hardware (lspci, chwd) and the look catalog meanwhile
    let (mut states, hw, look): (HashMap<String, TState>, _, _) = std::thread::scope(|s| {
        let hw = s.spawn(|| hardware(&sys));
        let look = s.spawn(andalus_core::look::load);
        let hs: Vec<_> = tw.iter().map(|t| s.spawn(|| (t.id.clone(), tweak_state(t, &sys)))).collect();
        let states = hs.into_iter().filter_map(|h| h.join().ok()).collect();
        (states, joined(hw.join()), joined(look.join()))
    });
    let look = Arc::new(look?);
    // later reads (Look page, plans) are live again
    sys.memo = None;
    // a tweak with `includes` (kde-settings, the Andalus desktop) also counts its included parts
    for t in tw.iter().filter(|t| !t.included.is_empty()) {
        if matches!(states.get(&t.id), Some(TState::NotApplicable(_)) | None) {
            continue;
        }
        let parts = t.included.iter().filter_map(|i| states.get(i).cloned()).collect();
        let own = states[&t.id].clone();
        states.insert(t.id.clone(), andalus_core::tweaks::combine_states(own, parts));
    }
    let waits: HashMap<_, _> = tw.iter().map(|t| (t.id.clone(), andalus_core::now::waits(t, &cat, &sys))).collect();
    let helper = andalus_core::apply::helper_available();
    let pre = Default::default();
    let hostname = std::fs::read_to_string("/etc/hostname").unwrap_or_default().trim().to_string();
    let ids: BTreeSet<&str> = tw.iter().map(|t| t.id.as_str()).collect();
    let known = |id: &str| -> Vec<String> { Profile::find(id).map(|p| p.tweaks.into_iter().filter(|t| ids.contains(t.as_str())).collect()).unwrap_or_default() };
    let reference_tweaks = known("reference");
    let andalus_tweaks = known("andalus");
    let studio = tweaks::studio_installed();
    Ok(Ctx { sys: Arc::new(sys), cat: Arc::new(cat), tweaks: Arc::new(tw), states: states.into(), waits: waits.into(), installed, pre, hw, hostname, reference_tweaks, andalus_tweaks, helper, studio, look })
}

/// plan::build on a worker thread.
pub async fn plan(ctx: &Ctx, profile: Profile) -> Result<Plan, String> {
    let (cat, tw, sys) = (ctx.cat.clone(), ctx.tweaks.clone(), ctx.sys.clone());
    bg(move || plan::build(&profile, &cat, &tw, &sys)).await
}

/// The option in effect in each group of the look; none where it was set by hand. (Files: off the
/// window's thread.)
pub fn look_now(look: &andalus_core::look::Look, tweaks: &[Tweak], sys: &System) -> Vec<String> {
    look.choices.iter().filter_map(|c| look.current(&c.id, tweaks, sys).option).collect()
}

/// This machine as a profile: the same logic as `andalus profile export`, including which app is
/// the default where several of one role are installed. `look`: the option in effect in each group of
/// the look ([`look_now`]).
pub fn export_from(cat: &Catalog, tweaks: &[Tweak], states: &HashMap<String, TState>, installed: &HashMap<String, &'static str>, look: &[String]) -> Profile {
    let apps: Vec<String> = cat.apps.iter().filter(|a| installed.contains_key(&a.id)).map(|a| a.id.clone()).collect();
    let applied: Vec<String> = tweaks.iter().filter(|t| if t.choice.is_some() { look.contains(&t.id) } else { states.get(&t.id) == Some(&TState::Applied) }).map(|t| t.id.clone()).collect();
    let defaults = andalus_core::roles::current_defaults(cat, &apps.iter().cloned().collect());
    Profile {
        // (the file is made to be given away: nothing in it says whose PC it was)
        name: "My setup".into(),
        description: "Saved with Andalus Center".into(),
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

/// A PC with only these packages, for tests: nothing of this one is asked.
#[cfg(test)]
pub fn bare(packages: &[&str]) -> Ctx {
    let mut sys = System::default();
    for p in packages {
        sys.packages.insert(p.to_string(), andalus_core::system::LocalPkg { version: "1".into(), explicit: true, ..Default::default() });
    }
    let cat = Catalog::load().unwrap();
    let installed = cat.apps.iter().filter_map(|a| plan::installed_via(a, &sys).map(|v| (a.id.clone(), v))).collect();
    Ctx {
        sys: Arc::new(sys),
        cat: Arc::new(cat),
        tweaks: Arc::new(tweaks::load().unwrap()),
        states: Default::default(),
        waits: Default::default(),
        installed,
        pre: Default::default(),
        hw: Default::default(),
        hostname: String::new(),
        reference_tweaks: vec![],
        andalus_tweaks: vec![],
        helper: true,
        studio: true,
        look: Arc::new(andalus_core::look::load().unwrap()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_never_removes_apps_on_the_importing_pc() {
        let cat = Catalog::parse("[[category]]\nid = \"x\"\nname = \"X\"\n[[app]]\nid = \"vlc\"\nname = \"VLC\"\ndescription = \"d\"\ncategory = \"x\"\nsource = \"repo\"\nrecommended = true\npackages.pacman = [\"vlc\"]\n").unwrap();
        let installed: HashMap<String, &'static str> = [("vlc".to_string(), "repo")].into_iter().collect();
        let p = export_from(&cat, &[], &HashMap::new(), &installed, &[]);
        assert_eq!(p.apps, ["vlc"]);
        assert!(!p.replace_defaults, "importing it elsewhere must not remove that PC's apps");
        assert!(p.remove.is_empty());
        assert!(p.set_defaults);
        // and it says so in the file
        assert!(!p.to_toml().contains("replace_defaults = true"));
    }

    /// The file is made to be given away: every word in it is an id of ours, so no name, path, host,
    /// address or network of this PC can be in it.
    #[test]
    fn a_saved_setup_says_nothing_about_whose_it_was() {
        let ctx = bare(&[]);
        let installed: HashMap<String, &'static str> = ctx.cat.apps.iter().map(|a| (a.id.clone(), "repo")).collect();
        let states: HashMap<String, TState> = ctx.tweaks.iter().map(|t| (t.id.clone(), TState::Applied)).collect();
        let look: Vec<String> = ctx.look.choices.iter().filter_map(|c| ctx.tweaks.iter().find(|t| t.choice.as_deref() == Some(&c.id)).map(|t| t.id.clone())).collect();
        let p = export_from(&ctx.cat, &ctx.tweaks, &states, &installed, &look);
        assert!(p.apps.len() > 100 && p.tweaks.len() > look.len() && look.iter().all(|l| p.tweaks.contains(l)));
        assert_eq!(p.tweaks.iter().filter(|t| ctx.tweak(t).is_some_and(|t| t.choice.is_some())).count(), look.len(), "one option of each group");
        let known = |s: &str| ["My setup", "Saved with Andalus Center"].contains(&s) || ctx.cat.app(s).is_some() || ctx.tweak(s).is_some() || ctx.cat.role(s).is_some();
        // (every quoted text of the file, and no comment)
        let text = p.to_toml();
        assert!(text.lines().all(|l| !l.trim_start().starts_with('#')));
        let v: Vec<&str> = text.split('"').skip(1).step_by(2).collect();
        let strange: Vec<&&str> = v.iter().filter(|s| !known(s)).collect();
        assert!(v.len() > 100 && strange.is_empty(), "{strange:?}");
    }
}
