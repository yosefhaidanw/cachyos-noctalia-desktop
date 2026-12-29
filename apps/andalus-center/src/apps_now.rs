//! Which programs use the PC now (`andalus_core::procs`), for the page Speed: the steady order of its
//! rows, and closing one of them.
use andalus_core::procs::{self, App, Do, Names, Procs, Top};
use gtk::gio;
use gtk::prelude::*;
use std::sync::{Arc, Mutex};

fn names() -> Names {
    let mut n = Names::default();
    for a in gio::AppInfo::all() {
        let icon = a.icon().and_then(|i| IconExt::to_string(&i)).map(|s| s.to_string()).unwrap_or_default();
        // (`executable` has no answer for an app that is started over D-Bus only)
        let command = a.commandline().map(|c| c.display().to_string()).unwrap_or_default();
        n.add(&a.id().unwrap_or_default(), &a.display_name(), &icon, &command);
    }
    n
}

#[derive(Clone)]
pub struct Reader(Arc<Mutex<Procs>>);

impl Default for Reader {
    fn default() -> Reader {
        Reader(Arc::new(Mutex::new(Procs::new(names))))
    }
}

impl Reader {
    /// A look at the programs, compared with the last one (None: it was the first). It reads many small
    /// files: for a thread of its own. `gpu`: the graphics card's load; None leaves the card alone.
    pub fn look(&self, gpu: Option<f64>) -> Option<Top> {
        self.0.lock().ok()?.look(gpu)
    }

    /// The milliseconds between two looks. (NVIDIA's driver tells it through a program that must be started.)
    pub fn every() -> u64 {
        if std::path::Path::new("/proc/driver/nvidia/version").exists() { 5000 } else { 3000 }
    }
}

/// Made-up programs, for pictures. They have no processes: nothing can be closed.
pub fn demo() -> Option<Top> {
    std::env::var_os("ANDALUS_CENTER_APPS")?;
    let app = |key: &str, name: &str, icon: &str, cpu: f64, gpu: f64, mem: u64| App { key: key.into(), name: name.into(), icon: icon.into(), cpu, gpu: Some(gpu), mem: mem << 20, vram: 0, cpu_avg: cpu, gpu_avg: gpu, procs: vec![], paused: false };
    let apps = vec![
        app("game", "Sample Game", "applications-games", 21.0, 62.0, 5200),
        app("browser", "Browser", "web-browser", 6.0, 3.0, 4100),
        app("video", "Video Editor", "applications-multimedia", 7.4, 1.0, 900),
        app(procs::SYSTEM, "", "", 4.0, 2.0, 1800),
        app("mail", "Mail", "internet-mail", 0.3, 0.0, 400),
    ];
    Some(Top { apps, gpu_by_apps: None })
}

/// The seconds a list stays as it is before its rows may change again.
pub const REST: f64 = 10.0;

/// Which rows are shown, in which order: never a new order sooner than [`REST`] after the last one, so
/// that a row can be read and pressed. What has gone meanwhile keeps its place until then.
#[derive(Default)]
pub struct Steady {
    pub shown: Vec<String>,
    changed: f64,
}

impl Steady {
    /// `best`: the rows as they would be now. True when the list has changed.
    pub fn next(&mut self, now: f64, best: &[String]) -> bool {
        if self.shown == best || (!self.shown.is_empty() && now - self.changed < REST) {
            return false;
        }
        self.shown = best.to_vec();
        self.changed = now;
        true
    }
}

/// Where KWin's answer arrives.
const PATH: &str = "/org/andalus/Center/Close";
const IFACE: &str = "org.andalus.Center.Close";

/// Ask a program to close: its windows are closed as their own ✕ does it, so it can still ask to save.
/// Without a window it is asked to end. Only the processes of `a` are meant, and only while they are
/// still the same ones.
pub async fn close(a: &App) -> Result<(), String> {
    // (a paused one cannot close its windows)
    if a.paused {
        procs::signal(&a.procs, Do::Resume);
    }
    let pids: Vec<u32> = a.procs.iter().map(|p| p.0 as u32).collect();
    match andalus_kwin::close_windows(&pids, PATH, IFACE).await? {
        Some(n) if n > 0 => Ok(()),
        _ if procs::signal(&a.procs, Do::End) > 0 => Ok(()),
        _ => Err(String::new()),
    }
}

/// This program: it is not closed from inside itself.
pub fn is_us(a: &App) -> bool {
    a.procs.iter().any(|p| p.0 as u32 == std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_change_no_sooner_than_ten_seconds_after_the_last_change() {
        let l = |s: &str| s.chars().map(String::from).collect::<Vec<_>>();
        let mut s = Steady::default();
        assert!(s.next(100.0, &l("abc")), "the first list comes at once");
        assert!(!s.next(103.0, &l("bac")) && s.shown == l("abc"));
        // c has gone: its place stays
        assert!(!s.next(109.9, &l("ba")) && s.shown == l("abc"));
        assert!(s.next(110.0, &l("ba")) && s.shown == l("ba"));
        assert!(!s.next(119.0, &l("ab")));
        // nothing new: the time does not start again
        assert!(!s.next(121.0, &l("ba")) && s.next(122.0, &l("ab")));
    }

    #[test]
    fn made_up_programs_cannot_be_hit() {
        std::env::set_var("ANDALUS_CENTER_APPS", "1");
        assert!(demo().unwrap().apps.iter().all(|a| a.procs.is_empty()));
    }

    /// The real thing, with programs made for it: only inside a process namespace, a bus and a KWin of
    /// its own (it refuses to run elsewhere). ANDALUS_CLOSE_TEST=<pid>:<gone|stays>,…: these are asked
    /// to close one after the other; ANDALUS_CLOSE_KEEP=<pid>: this one must live on.
    #[test]
    #[ignore]
    fn a_program_is_asked_to_close_and_no_other_one() {
        let first = std::fs::read_to_string("/proc/1/comm").unwrap();
        assert!(first.trim() == "bwrap", "not in a namespace of its own: {first}");
        let there = |pid: i32| std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z "));
        let keep: i32 = std::env::var("ANDALUS_CLOSE_KEEP").unwrap().parse().unwrap();
        let r = Reader::default();
        assert!(r.look(None).is_none());
        std::thread::sleep(std::time::Duration::from_secs(1));
        let top = r.look(None).unwrap();
        for one in std::env::var("ANDALUS_CLOSE_TEST").unwrap().split(',') {
            let (pid, how) = one.split_once(':').unwrap();
            let pid: i32 = pid.parse().unwrap();
            let a = top.apps.iter().find(|a| a.procs.iter().any(|p| p.0 as i32 == pid)).unwrap_or_else(|| panic!("{pid} is in no app"));
            // (programs started from one terminal are one app: here only the one that was made for it)
            let a = App { procs: a.procs.iter().filter(|p| p.0 as i32 == pid).copied().collect(), ..a.clone() };
            assert_eq!(a.procs.len(), 1);
            gtk::glib::MainContext::default().block_on(close(&a)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1500));
            assert_eq!(there(pid), how == "stays", "{one}");
            assert!(there(keep));
            println!("{one} as asked");
        }
    }
}
