//! `andalus games power`: full power while a Steam game runs, for every game, without a launch
//! option. A small user service, off until the person switches it on.
//!
//! It asks power-profiles-daemon to hold the mode "performance" (`HoldProfile`, the call behind
//! `powerprofilesctl launch` and CachyOS's game-performance) and gives it back when the game has
//! ended. The daemon counts its holders, so a game that also has game-performance in its launch
//! option simply has two of them. When this program ends in any way, the daemon lets go by itself.
//! It chooses a mode the person can choose in the panel; no clock, voltage, fan or priority is set.
//!
//! How it sees a game: Steam starts each one as `reaper SteamLaunch AppId=<number> -- …`. Only the
//! person's own processes are looked at, each new one twice (a program that was just started may
//! still have the name of the one before it), then never again.
use gio::glib::{self, variant::ToVariant, Variant, VariantTy};
use std::cell::RefCell;
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Seconds between two looks: with Steam running, and without.
const LOOK: u32 = 5;
const REST: u32 = 15;
/// "Start me anew": the package was updated under us.
const ANEW: i32 = 75;

// ------------------------------------------------------------------------------- is a game running

/// The person's processes, as far as they matter.
struct Procs {
    root: PathBuf,
    uid: u32,
    /// looked at for good: not a game
    known: HashSet<u32>,
    /// looked at once
    young: HashSet<u32>,
    steam: HashSet<u32>,
    games: HashSet<u32>,
    now: HashSet<u32>,
}

impl Procs {
    fn new(root: &Path, uid: u32) -> Procs {
        Procs { root: root.into(), uid, known: HashSet::new(), young: HashSet::new(), steam: HashSet::new(), games: HashSet::new(), now: HashSet::new() }
    }

    fn name(&self, pid: u32) -> Option<String> {
        std::fs::read_to_string(self.root.join(format!("{pid}/comm"))).ok()
    }

    /// `reaper SteamLaunch AppId=<number> …`
    fn is_game(&self, pid: u32) -> bool {
        let Ok(b) = std::fs::read(self.root.join(format!("{pid}/cmdline"))) else { return false };
        let mut a = b.split(|c| *c == 0);
        let first = a.next().is_some_and(|p| p.rsplit(|c| *c == b'/').next() == Some(b"reaper"));
        first && a.next() == Some(b"SteamLaunch") && a.next().is_some_and(|n| n.strip_prefix(b"AppId=").is_some_and(|n| !n.is_empty() && n.iter().all(u8::is_ascii_digit)))
    }

    /// One look. True: a game runs.
    fn look(&mut self) -> bool {
        self.now.clear();
        let Ok(dir) = std::fs::read_dir(&self.root) else { return false };
        for e in dir.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            self.now.insert(pid);
            if self.known.contains(&pid) || self.steam.contains(&pid) || self.games.contains(&pid) {
                continue;
            }
            if !e.metadata().is_ok_and(|m| m.uid() == self.uid) {
                // (a program of the system does not become one of the person's)
                self.known.insert(pid);
                continue;
            }
            match self.name(pid).as_deref().map(str::trim_end) {
                Some("reaper") if self.is_game(pid) => drop(self.games.insert(pid)),
                Some("steam") => drop(self.steam.insert(pid)),
                _ if self.young.contains(&pid) => drop(self.known.insert(pid)),
                _ => {
                    self.young.insert(pid);
                    continue;
                }
            }
            self.young.remove(&pid);
        }
        let now = &self.now;
        for s in [&mut self.known, &mut self.young, &mut self.steam, &mut self.games] {
            s.retain(|p| now.contains(p));
        }
        !self.games.is_empty()
    }
}

// ------------------------------------------------------------------------------------ what to do

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Do {
    Hold,
    LetGo,
    Nothing,
}

/// What we have asked for, and whether the person decided otherwise.
#[derive(Debug, Default)]
struct State {
    held: Option<u32>,
    /// the person chose a mode by hand during this game: it stays so until the game ends
    hands_off: bool,
}

impl State {
    fn next(&mut self, game: bool, battery: bool) -> Do {
        if !game {
            self.hands_off = false;
        }
        match (self.held.is_some(), game && !battery && !self.hands_off) {
            (false, true) => Do::Hold,
            (true, false) => Do::LetGo,
            _ => Do::Nothing,
        }
    }

    /// The daemon says that a hold has ended because another mode was chosen.
    fn released(&mut self, cookie: u32) {
        if self.held == Some(cookie) {
            self.held = None;
            self.hands_off = true;
        }
    }
}

// ----------------------------------------------------------------------------------- the daemon

/// power-profiles-daemon's name, path and interface, and its old one. tuned-ppd and tlp-pd answer to
/// the same.
const DAEMONS: [(&str, &str); 2] = [("org.freedesktop.UPower.PowerProfiles", "/org/freedesktop/UPower/PowerProfiles"), ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles")];

struct Daemon {
    bus: gio::DBusConnection,
    name: &'static str,
    path: &'static str,
}

fn call(bus: &gio::DBusConnection, name: &str, path: &str, iface: &str, method: &str, args: &Variant, reply: &str) -> Result<Variant, String> {
    bus.call_sync(Some(name), path, iface, method, Some(args), VariantTy::new(reply).ok(), gio::DBusCallFlags::NONE, 5000, gio::Cancellable::NONE).map_err(|e| e.message().to_string())
}

impl Daemon {
    /// The daemon, when it is there and has a performance mode.
    fn find(bus: &gio::DBusConnection) -> Result<Daemon, String> {
        let mut why = String::new();
        for (name, path) in DAEMONS {
            match call(bus, name, path, "org.freedesktop.DBus.Properties", "Get", &(name, "Profiles").to_variant(), "(v)") {
                Ok(v) => {
                    let all = v.child_value(0).as_variant().and_then(|v| v.get::<Vec<std::collections::HashMap<String, Variant>>>()).unwrap_or_default();
                    let has = all.iter().any(|p| p.get("Profile").and_then(|p| p.str()) == Some("performance"));
                    return if has { Ok(Daemon { bus: bus.clone(), name, path }) } else { Err("this PC has no performance mode".into()) };
                }
                Err(e) => why = e,
            }
        }
        Err(format!("no power-profiles-daemon: {why}"))
    }

    fn hold(&self) -> Result<u32, String> {
        let v = call(&self.bus, self.name, self.path, self.name, "HoldProfile", &("performance", "A game is running", "andalus-gamepower").to_variant(), "(u)")?;
        v.child_value(0).get().ok_or_else(|| "a strange answer".into())
    }

    fn let_go(&self, cookie: u32) {
        // (it may have let go already)
        let _ = call(&self.bus, self.name, self.path, self.name, "ReleaseProfile", &(cookie,).to_variant(), "()");
    }

    /// Runs this PC on its battery? Without UPower: no.
    fn battery(&self) -> bool {
        const NAME: &str = "org.freedesktop.UPower";
        call(&self.bus, NAME, "/org/freedesktop/UPower", "org.freedesktop.DBus.Properties", "Get", &(NAME, "OnBattery").to_variant(), "(v)")
            .ok()
            .and_then(|v| v.child_value(0).as_variant()?.get::<bool>())
            .unwrap_or(false)
    }
}

/// The file this program was started from is gone or was replaced.
pub(crate) fn outdated() -> bool {
    std::fs::read_link("/proc/self/exe").is_ok_and(|p| p.to_string_lossy().ends_with(" (deleted)"))
}

struct Guard {
    procs: RefCell<Procs>,
    state: RefCell<State>,
    daemon: Daemon,
    end: glib::MainLoop,
}

impl Guard {
    /// One look and what follows from it; the seconds until the next, None: it is over.
    fn turn(&self) -> Option<u32> {
        let (game, steam) = {
            let mut p = self.procs.borrow_mut();
            (p.look(), !p.steam.is_empty())
        };
        // (asked only while a game runs)
        let battery = game && self.daemon.battery();
        let todo = self.state.borrow_mut().next(game, battery);
        match todo {
            Do::Hold => match self.daemon.hold() {
                Ok(c) => {
                    self.state.borrow_mut().held = Some(c);
                    println!("a game runs: performance mode");
                }
                Err(e) => {
                    println!("the power daemon is gone ({e})");
                    return None;
                }
            },
            Do::LetGo => {
                let had = self.state.borrow_mut().held.take();
                if let Some(c) = had {
                    self.daemon.let_go(c);
                    println!("{}: as before", if game { "on battery" } else { "the game has ended" });
                }
            }
            Do::Nothing => {}
        }
        if !game && outdated() {
            std::process::exit(ANEW);
        }
        Some(if game || steam { LOOK } else { REST })
    }

    fn wait(self: &Rc<Self>, seconds: u32) {
        let g = self.clone();
        glib::timeout_add_seconds_local_once(seconds, move || match g.turn() {
            Some(s) => g.wait(s),
            None => g.end.quit(),
        });
    }
}

fn power() -> Result<(), String> {
    let uid = std::fs::metadata("/proc/self").map_err(|e| e.to_string())?.uid();
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).map_err(|e| e.message().to_string())?;
    let daemon = match Daemon::find(&bus) {
        Ok(d) => d,
        // (nothing to do on this PC: that is no failure, and nobody starts us again)
        Err(why) => {
            println!("{why}");
            return Ok(());
        }
    };
    let g = Rc::new(Guard { procs: RefCell::new(Procs::new(Path::new("/proc"), uid)), state: RefCell::default(), daemon, end: glib::MainLoop::new(None, false) });
    let (name, path) = (g.daemon.name, g.daemon.path);
    let w = Rc::downgrade(&g);
    #[allow(deprecated)]
    let _released = bus.signal_subscribe(Some(name), Some(name), Some("ProfileReleased"), Some(path), None, gio::DBusSignalFlags::NONE, move |_, _, _, _, _, args| {
        if let (Some(g), Some(c)) = (w.upgrade(), args.try_child_value(0).and_then(|v| v.get::<u32>())) {
            g.state.borrow_mut().released(c);
        }
    });
    // (the daemon went or came back: it knows nothing of the hold any more)
    let w = Rc::downgrade(&g);
    #[allow(deprecated)]
    let _owner = bus.signal_subscribe(Some("org.freedesktop.DBus"), Some("org.freedesktop.DBus"), Some("NameOwnerChanged"), Some("/org/freedesktop/DBus"), Some(name), gio::DBusSignalFlags::NONE, move |_, _, _, _, _, _| {
        if let Some(g) = w.upgrade() {
            g.state.borrow_mut().held = None;
        }
    });
    // (no bus, no work)
    bus.set_exit_on_close(false);
    let end = g.end.clone();
    bus.connect_closed(move |_, _, _| end.quit());
    let Some(first) = g.turn() else { return Ok(()) };
    g.wait(first);
    g.end.run();
    Ok(())
}

pub fn cmd(args: &[String]) -> Result<(), String> {
    match args {
        [a] if a == "power" => power(),
        _ => Err("usage: andalus games power".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Pc(PathBuf);

    impl Pc {
        fn new(name: &str) -> Pc {
            let d = std::env::temp_dir().join(format!("andalus-gamepower-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Pc(d)
        }
        fn put(&self, pid: u32, comm: &str, cmdline: &str) {
            let d = self.0.join(pid.to_string());
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("comm"), format!("{comm}\n")).unwrap();
            std::fs::write(d.join("cmdline"), cmdline.replace(' ', "\0")).unwrap();
        }
        fn end(&self, pid: u32) {
            std::fs::remove_dir_all(self.0.join(pid.to_string())).unwrap();
        }
        fn procs(&self) -> Procs {
            Procs::new(&self.0, std::fs::metadata(&self.0).unwrap().uid())
        }
    }

    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const GAME: &str = "/home/x/.local/share/Steam/ubuntu12_32/reaper SteamLaunch AppId=620 -- /x/proton waitforexitandrun game.exe";

    #[test]
    fn a_game_is_seen_and_its_end_too() {
        let pc = Pc::new("seen");
        let mut p = pc.procs();
        pc.put(10, "bash", "bash");
        pc.put(11, "steam", "/x/steam");
        assert!(!p.look());
        assert_eq!(p.steam.len(), 1);
        pc.put(12, "reaper", GAME);
        assert!(p.look() && p.look());
        pc.end(12);
        assert!(!p.look());
        pc.end(11);
        p.look();
        assert!(p.steam.is_empty() && p.known.len() == 1, "nothing is remembered of what has ended");
    }

    #[test]
    fn a_process_that_was_just_started_is_looked_at_again() {
        let pc = Pc::new("young");
        let mut p = pc.procs();
        // (between fork and exec it still has Steam's name, or another)
        pc.put(12, "sh", "sh -c x");
        assert!(!p.look());
        pc.put(12, "reaper", GAME);
        assert!(p.look());
    }

    #[test]
    fn other_programs_with_that_name_are_no_game() {
        let pc = Pc::new("other");
        let mut p = pc.procs();
        for (i, c) in ["reaper", "/opt/REAPER/reaper song.rpp", "/x/reaper SteamLaunch AppId= --", "/x/reaper SteamLaunch", "/x/reaper -- SteamLaunch AppId=5", ""].iter().enumerate() {
            pc.put(20 + i as u32, "reaper", c);
        }
        assert!(!p.look() && !p.look());
        assert_eq!(p.known.len(), 6);
        // another person's game does not count
        pc.put(12, "reaper", GAME);
        p = Procs::new(&pc.0, p.uid + 1);
        assert!(!p.look());
    }

    #[test]
    fn it_is_held_once_and_given_back() {
        let mut s = State::default();
        assert_eq!(s.next(false, false), Do::Nothing);
        assert_eq!(s.next(true, false), Do::Hold);
        s.held = Some(7);
        assert_eq!(s.next(true, false), Do::Nothing);
        assert_eq!(s.next(true, true), Do::LetGo, "the plug was pulled out");
        s.held = None;
        assert_eq!(s.next(true, true), Do::Nothing);
        assert_eq!(s.next(true, false), Do::Hold);
        s.held = Some(8);
        assert_eq!(s.next(false, false), Do::LetGo);
    }

    #[test]
    fn what_the_person_chooses_stays_until_the_game_ends() {
        let mut s = State { held: Some(7), hands_off: false };
        s.released(6);
        assert_eq!(s.held, Some(7), "that was another one's");
        s.released(7);
        assert_eq!(s.next(true, false), Do::Nothing);
        assert_eq!(s.next(false, false), Do::Nothing);
        assert_eq!(s.next(true, false), Do::Hold, "the next game");
    }
}
