//! Which apps use the computer now, for Studio's "Top apps": `andalus_core::procs` with the names and
//! icons of the installed apps as the desktop lists them.
use andalus_core::procs::Names;
pub use andalus_core::procs::{order, signal, App, Do, Id, Sort, Top, SYSTEM};
use gtk::gio;
use gtk::prelude::*;
use std::time::{Duration, Instant};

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

/// The programs that watch for us (`pactl`, `pw-record`) and were left by the version before: an update
/// starts the new program in the old one's place, with its children. Called before any of our own.
pub fn end_leftovers() {
    let Ok(l) = std::fs::read_to_string("/proc/thread-self/children") else { return };
    for pid in l.split_whitespace().filter_map(|p| p.parse::<i32>().ok()) {
        let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        if matches!(name.trim(), "pactl" | "pw-record") {
            // SAFETY: a child of ours, not waited for yet, so the number is still its own
            unsafe {
                libc::kill(pid, libc::SIGKILL);
                libc::waitpid(pid, std::ptr::null_mut(), 0);
            }
        }
    }
}

pub struct Procs(andalus_core::procs::Procs);

impl Default for Procs {
    fn default() -> Procs {
        Procs(andalus_core::procs::Procs::new(names))
    }
}

impl Procs {
    /// See `andalus_core::procs::Procs::look`.
    pub fn look(&mut self, gpu: Option<f64>) -> Option<Top> {
        self.0.look(gpu)
    }
}

/// `andalus-desktop top [seconds]`: the list as the widget has it, for a check against other tools.
pub fn cli(args: &[String]) -> Result<(), String> {
    let secs = args.first().and_then(|s| s.parse().ok()).unwrap_or(2.0f64).clamp(0.5, 60.0);
    let mut p = Procs::default();
    let load = |t: f64| {
        let mut g = crate::feed::Gpu::default();
        let end = Instant::now() + Duration::from_secs_f64(t);
        while Instant::now() < end {
            g.read();
            std::thread::sleep(Duration::from_millis(200));
        }
        g.take()
    };
    p.look(None);
    let mut order_was = vec![];
    for _ in 0..2 {
        let g = load(secs);
        let t = p.look(g).ok_or("cannot read /proc")?;
        let l = order(&t.apps, &order_was, Sort::Overall, crate::sysstat::memory().1);
        order_was = l.iter().map(|a| a.key.clone()).collect();
        println!("graphics card {}   processor {:.1} %", g.map_or("-".into(), |g| format!("{g:.1} %")), l.iter().map(|a| a.cpu).sum::<f64>());
        for a in l.iter().take(12) {
            println!("{:<28} {:>5.1} % cpu {:>6} gpu {:>6} MB {:>6} MB vram   {} [{}]", a.name, a.cpu, a.gpu.map_or("-".into(), |g| format!("{g:.1} %")), a.mem >> 20, a.vram >> 20, a.key, a.icon);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer() {
        let mut p = Procs::default();
        assert_eq!(p.look(None), None);
        std::thread::sleep(Duration::from_millis(400));
        let t = p.look(None).unwrap();
        assert!(t.apps.iter().any(|a| a.mem > 0));
        assert!(t.apps.iter().filter(|a| a.key == SYSTEM).all(|a| a.procs.is_empty()));
        assert!(t.apps.iter().all(|a| a.procs.iter().all(|p| p.0 != std::process::id())));
        let sum: f64 = t.apps.iter().map(|a| a.cpu).sum();
        assert!((0.0..=101.0).contains(&sum), "{sum}");
    }
}
