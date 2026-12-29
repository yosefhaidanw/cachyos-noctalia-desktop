//! Mouse, night light and sleep in a home of their own: each change is a run, is read back as it was
//! set, and Undo gives every byte back. One test, alone in its program: it sets the environment.
//!
//! `ANDALUS_EVERYDAY_LIVE=input,night,power` (only in a private KDE session, for the parts that run
//! there) asks the real KWin instead of made-up answers and keeps the session bus.
use andalus_core::idle::{self, On, Power};
use andalus_core::keyboard::undo;
use andalus_core::nightlight::{self, Night, Place, When};
use andalus_core::pointer::{self, Click, Device, Profile};
use andalus_core::scratch::Scratch;
use std::path::{Path, PathBuf};

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

const FAKE: &str = include_str!("everyday-laptop.json");

fn pointers(file: &Path, run: &mut Vec<String>) {
    let own = std::fs::read_to_string(file).unwrap_or_default();
    let all = pointer::read().expect("KWin");
    println!("{} devices", all.len());
    assert!(!all.is_empty());
    for d in all {
        println!("{} touchpad={} {:?}", d.name(), d.touchpad, d.set);
        let find = || pointer::read().unwrap().into_iter().find(|x| (x.vendor, x.product) == (d.vendor, d.product)).unwrap();
        let mut set = |what: &str, f: &dyn Fn(&mut Device)| {
            let was = find();
            let mut now = was.clone();
            f(&mut now);
            // (what this device cannot do, or has already)
            if now == was {
                return;
            }
            run.push(pointer::change(&now, &was).unwrap_or_else(|e| panic!("{what}: {e}")).unwrap());
            println!("  {what}: {:?}", find().set);
            assert_eq!(find(), now, "{what}");
        };
        set("speed", &|d| d.set.speed = Some(-0.4));
        set("faster", &|d| d.set.speed = Some(0.35));
        set("flat", &|d| d.set.profile = d.set.profile.map(|_| Profile::Flat));
        set("natural", &|d| d.set.natural = d.set.natural.map(|v| !v));
        set("left", &|d| d.set.left_handed = d.set.left_handed.map(|v| !v));
        set("scroll", &|d| d.set.scroll = Some(1.5));
        set("tap", &|d| d.set.tap = d.set.tap.map(|v| !v));
        set("two", &|d| d.set.two_is_middle = d.set.two_is_middle.map(|v| !v));
        set("fingers", &|d| d.set.click = d.set.click.map(|_| Click::Fingers));
        set("typing", &|d| d.set.typing = d.set.typing.map(|v| !v));
        set("mouse", &|d| d.set.with_mouse = d.set.with_mouse.map(|v| !v));
        // everything back, and KWin with it
        for r in run.drain(..).rev() {
            assert!(undo(&r).unwrap());
        }
        if !std::env::var("ANDALUS_EVERYDAY_LIVE").unwrap_or_default().is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        assert_eq!(find(), d, "as before");
        assert_eq!(std::fs::read_to_string(file).unwrap_or_default(), own, "every byte of the person's file is back");
    }
}

fn night(cfg: &Path, live: bool) {
    let (rc, times) = (cfg.join("kwinrc"), cfg.join("knighttimerc"));
    let own = std::fs::read_to_string(&rc).unwrap_or_default();
    let had = std::fs::read_to_string(&times).unwrap_or_default();
    let first = Night::read();
    let mut runs = vec![];
    let mut set = |what: &str, f: &dyn Fn(&mut Night)| {
        let was = Night::read();
        let mut now = was.clone();
        f(&mut now);
        runs.push(nightlight::change(&now, &was).unwrap_or_else(|e| panic!("{what}: {e}")).unwrap());
        assert_eq!(Night::read(), now, "{what}");
        if live {
            std::thread::sleep(std::time::Duration::from_millis(1200));
        }
        let n = nightlight::now();
        println!("{what}: {n:?}");
        n.unwrap()
    };
    let home = (24.71, 46.68);
    let n = set("sun", &|n| n.choose(When::Sun, home));
    assert!(n.on);
    assert_eq!(Night::read().place, Place::At(home.0, home.1));
    let sun = n.next;
    let n = set("oslo", &|n| n.place = Place::At(59.91, 10.75));
    assert!(!live || n.next != sun, "another city, another sunset");
    set("times", &|n| n.choose(When::Times, home));
    let n = set("at 19:05", &|n| (n.evening, n.morning) = (19 * 60 + 5, 7 * 60));
    assert!(!live || n.next.is_some_and(|t| t % 86400 % 300 == 0), "at a time of the clock: {n:?}");
    let n = set("all day", &|n| n.choose(When::Always, home));
    assert!(!live || n.warmth < 6500, "{n:?}");
    let n = set("warmer", &|n| n.warmth = 3000);
    if live {
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert_eq!(nightlight::now().unwrap().warmth, 3000, "{n:?}");
    }
    let n = set("off", &|n| n.choose(When::Off, home));
    assert!(!n.on);
    for r in runs.iter().rev() {
        assert!(undo(r).unwrap());
    }
    assert_eq!(Night::read(), first);
    assert_eq!(std::fs::read_to_string(&rc).unwrap_or_default(), own, "every byte of the person's file is back");
    assert_eq!(std::fs::read_to_string(&times).unwrap_or_default(), had);
    if live {
        std::thread::sleep(std::time::Duration::from_millis(800));
        assert!(!nightlight::now().unwrap().on, "KWin has it off again");
    }
}

fn sleep(file: &Path) {
    let own = std::fs::read_to_string(file).unwrap_or_default();
    let first = Power::read().expect("powerdevil");
    println!("{first:?}");
    let mut runs = vec![];
    let mut set = |what: &str, f: &dyn Fn(&mut Power)| {
        let was = Power::read().unwrap();
        let mut now = was.clone();
        f(&mut now);
        if now == was {
            return;
        }
        runs.push(idle::change(&now, &was).unwrap_or_else(|e| panic!("{what}: {e}")).unwrap());
        assert_eq!(Power::read().unwrap(), now, "{what}");
    };
    set("dim", &|p| p.mains.dim.set(Some(60)));
    set("never off", &|p| p.mains.off.set(None));
    set("off again", &|p| p.mains.off.set(Some(1800)));
    set("stays on", &|p| p.mains.idle = idle::act::SHUT_DOWN);
    set("sleep", &|p| p.of_mut(On::Battery).sleep_secs = 1800);
    set("lid", &|p| p.of_mut(On::Battery).lid = idle::act::LOCK);
    set("button", &|p| p.mains.button = idle::act::NOTHING);
    set("a mode on battery", &|p| p.of_mut(On::Battery).mode = Some("power-saver".into()));
    set("another", &|p| p.of_mut(On::Battery).mode = Some("balanced".into()));
    set("as it is", &|p| p.of_mut(On::Battery).mode = None);
    assert!(!std::fs::read_to_string(file).unwrap().contains("PowerProfile"), "the key is gone");
    set("a mode when plugged in", &|p| p.mains.mode = Some("performance".into()));
    set("other screen", &|p| p.mains.lid_rests = false);
    for r in runs.iter().rev() {
        assert!(undo(r).unwrap());
    }
    assert_eq!(Power::read().unwrap(), first);
    assert_eq!(std::fs::read_to_string(file).unwrap_or_default(), own, "every byte of the person's file is back");
}

#[test]
fn every_change_is_a_run_that_can_be_undone() {
    if !andalus_core::system::have("kwriteconfig6") {
        return;
    }
    let live = std::env::var("ANDALUS_EVERYDAY_LIVE").unwrap_or_default();
    let home = Scratch::new("everyday");
    let cfg = if live.is_empty() { home.join(".config") } else { std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).expect("a config folder of its own") };
    if live.is_empty() {
        std::env::set_var("HOME", &*home);
        for (k, d) in [("XDG_CONFIG_HOME", ".config"), ("XDG_DATA_HOME", ".local/share"), ("XDG_CACHE_HOME", ".cache"), ("XDG_RUNTIME_DIR", "run")] {
            std::env::set_var(k, home.join(d));
        }
        // no session: nothing here may speak to the desktop of whoever runs the tests
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "disabled:");
        std::env::set_var("XDG_CONFIG_DIRS", home.join("etc"));
        put(&home.join("fake.json"), FAKE);
        std::env::set_var("ANDALUS_EVERYDAY_FAKE", home.join("fake.json"));
    }
    std::env::set_var("XDG_STATE_HOME", home.join("state"));
    let on = |p: &str| live.is_empty() || live.split(',').any(|l| l == p);

    if on("input") {
        // (as KDE writes it, with a value of the person's own)
        put(&cfg.join("kcminputrc"), "[Keyboard]\nNumLock=0\n\n[Libinput][1][2][Another/Mouse]\nPointerAcceleration=0.200\n");
        pointers(&cfg.join("kcminputrc"), &mut vec![]);
    }
    if on("night") {
        put(&cfg.join("kwinrc"), "[Desktops]\nNumber=1\nRows=1\n");
        night(&cfg, !live.is_empty());
    }
    if on("power") {
        put(&cfg.join("powerdevilrc"), "[AC][Display]\nDimDisplayWhenIdle=false\n\n[Battery][SuspendAndShutdown]\nPowerButtonAction=8\n");
        sleep(&cfg.join("powerdevilrc"));
    }
}

/// In a VM of its own only: powerdevil itself follows. The screen turns off after the minute that was
/// chosen, and the lid has its new action until Undo.
#[test]
#[ignore = "needs a private session with powerdevil, and turns its screen off"]
fn powerdevil_follows() {
    assert!(std::env::var_os("ANDALUS_LIVE_SLEEP").is_some());
    let home = Scratch::new("everyday-sleep");
    std::env::set_var("XDG_STATE_HOME", home.join("state"));
    let show = |what: &str| {
        let lid = std::process::Command::new("busctl").args(["--user", "call", "org.kde.Solid.PowerManagement", "/org/kde/Solid/PowerManagement/Actions/HandleButtonEvents", "org.kde.Solid.PowerManagement.Actions.HandleButtonEvents", "lidAction"]).output().unwrap();
        let screens: Vec<String> = std::fs::read_dir("/sys/class/drm").unwrap().flatten().filter_map(|d| std::fs::read_to_string(d.path().join("dpms")).ok()).map(|t| t.trim().to_string()).collect();
        println!("{what}: lid {} screens {screens:?}", String::from_utf8_lossy(&lid.stdout).trim());
        (String::from_utf8_lossy(&lid.stdout).trim().to_string(), screens)
    };
    let was = Power::read().unwrap();
    show("before");
    let mut now = was.clone();
    for on in [On::Mains, On::Battery] {
        now.of_mut(on).off.set(Some(60));
        now.of_mut(on).lid = idle::act::LOCK;
    }
    let run = idle::change(&now, &was).unwrap().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!(show("changed").0, "i 32");
    std::thread::sleep(std::time::Duration::from_secs(50));
    assert!(show("51 s").1.iter().any(|s| s == "On"));
    std::thread::sleep(std::time::Duration::from_secs(22));
    assert!(show("73 s").1.iter().any(|s| s == "Off"), "the screen is off");
    assert!(undo(&run).unwrap());
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_ne!(show("undone").0, "i 32");
}

/// On a private bus with stand-ins for power-profiles-daemon, UPower and powerdevil: the last sets
/// the mode of the present source each time it reads its file, as 6.8.4 does (seen in a VM).
#[test]
#[ignore = "needs stand-ins for the power services on a private bus"]
fn a_mode_chosen_by_hand_is_not_thrown_away() {
    assert!(std::env::var_os("ANDALUS_LIVE_MODE").is_some());
    let bus = |a: &[&str]| {
        let out = std::process::Command::new("busctl").arg("--user").args(a).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    const PPD: [&str; 3] = ["org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles", "org.freedesktop.UPower.PowerProfiles"];
    let active = || {
        std::thread::sleep(std::time::Duration::from_millis(600));
        bus(&[&["get-property"], &PPD[..], &["ActiveProfile"]].concat()).trim_start_matches("s ").trim_matches('"').to_string()
    };
    let by_hand = |m: &str| bus(&[&["set-property"], &PPD[..], &["ActiveProfile", "s", m]].concat());
    let mock = |m: &str| bus(&["call", "test.mock", "/mock", "test.mock", m]);
    let set = |f: &dyn Fn(&mut Power)| {
        let was = Power::read().unwrap();
        let mut now = was.clone();
        f(&mut now);
        idle::change(&now, &was).unwrap().unwrap()
    };
    assert_eq!(Power::read().unwrap().modes, ["power-saver", "balanced", "performance"]);
    let first = set(&|p| p.mains.mode = Some("power-saver".into()));
    assert_eq!(active(), "power-saver", "at once");
    assert!(undo(&first).unwrap());
    assert_eq!(active(), "balanced", "what ran before");
    set(&|p| p.mains.mode = Some("balanced".into()));
    set(&|p| p.of_mut(On::Battery).mode = Some("power-saver".into()));
    assert_eq!(active(), "balanced");
    by_hand("performance");
    let dim = set(&|p| p.mains.dim.set(Some(60)));
    assert_eq!(active(), "performance", "another setting leaves it alone");
    assert!(undo(&dim).unwrap());
    assert_eq!(active(), "performance", "and so does its undo");
    mock("unplug");
    assert_eq!(active(), "power-saver");
    mock("unplug");
    assert_eq!(active(), "balanced");
    // a game holds it: the service is told when it lets go
    mock("hold");
    let told = mock("told");
    set(&|p| p.mains.off.set(Some(300)));
    assert_eq!((active().as_str(), mock("told")), ("performance", told.clone()));
    assert!(bus(&[&["get-property"], &PPD[..], &["ActiveProfileHolds"]].concat()).contains("gamepower"), "still held");
    mock("release");
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert_ne!(mock("told"), told);
    assert_eq!(active(), "balanced");
}
