//! `andalus-desktop trace [seconds]`: what the picker's movements look like on this machine, as a
//! short text the user can pass on. The resident instance records while the user browses. Nothing
//! personal is in it: no names of files, folders, people or the computer, no serial numbers.
use crate::i18n::t;
use crate::{pace, screens, visual};
use gtk::{gdk, gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// A frame: µs since the one before, and the screen's refresh interval.
type Frames = Vec<(i64, i64)>;

#[derive(Default)]
struct Rec {
    began: i64,
    moves: BTreeMap<&'static str, Frames>,
    /// time the drawing thread spent on each frame of the picker, µs
    work: Vec<i64>,
    /// longest the drawing thread did not answer, µs
    stall: i64,
    stalls: usize,
    notes: Vec<String>,
}

thread_local!(static REC: RefCell<Option<Rec>> = const { RefCell::new(None) });

fn with(f: impl FnOnce(&mut Rec)) {
    REC.with(|r| {
        if let Some(r) = r.borrow_mut().as_mut() {
            f(r);
        }
    });
}

pub fn on() -> bool {
    REC.with(|r| r.borrow().is_some())
}

/// A frame of the movement `what`, `dt` µs after the one before.
pub fn frame(what: &'static str, dt_us: i64, refresh_us: i64) {
    with(|r| r.moves.entry(what).or_default().push((dt_us, refresh_us)));
}

/// Something worth knowing happened.
pub fn note(what: String) {
    with(|r| {
        let at = (glib::monotonic_time() - r.began) as f64 / 1e6;
        if r.notes.len() < 40 {
            r.notes.push(format!("{at:5.1} s  {what}"));
        }
    });
}

/// Time the drawing thread's work on every frame of `w` (only while recording).
fn follow(w: &impl IsA<gtk::Widget>) -> Option<(gdk::FrameClock, [glib::SignalHandlerId; 2])> {
    let clock = w.as_ref().frame_clock()?;
    let start = Rc::new(Cell::new(0i64));
    let s = start.clone();
    let a = clock.connect_before_paint(move |_| s.set(glib::monotonic_time()));
    let b = clock.connect_after_paint(move |_| {
        let t = start.replace(0);
        if t != 0 {
            with(|r| r.work.push(glib::monotonic_time() - t));
        }
    });
    Some((clock, [a, b]))
}

/// Record for `secs` seconds (the picker, `w`, is open), then write the report to `out`.
pub fn record(w: &impl IsA<gtk::Window>, secs: u32, out: PathBuf, done: impl FnOnce() + 'static) {
    if on() {
        let _ = std::fs::write(&out, "a trace is running already\n");
        done();
        return;
    }
    REC.with(|r| *r.borrow_mut() = Some(Rec { began: glib::monotonic_time(), ..Default::default() }));
    let clock = follow(w.as_ref());
    // a heartbeat: how late it comes is how long the thread was busy with something else
    let last = Cell::new(glib::monotonic_time());
    glib::timeout_add_local(Duration::from_millis(20), move || {
        let now = glib::monotonic_time();
        let late = now - last.replace(now) - 20_000;
        if late > 30_000 {
            with(|r| {
                r.stall = r.stall.max(late);
                r.stalls += 1;
            });
        }
        if on() { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
    });
    let w = w.as_ref().downgrade();
    glib::timeout_add_local_once(Duration::from_secs(secs as u64), move || {
        let Some(rec) = REC.with(|r| r.borrow_mut().take()) else { return };
        if let Some((clock, ids)) = clock {
            for id in ids {
                clock.disconnect(id);
            }
        }
        let renderer = w.upgrade().and_then(|w| w.renderer()).map(|r| r.type_().name().to_string());
        let mut s = String::new();
        let _ = writeln!(s, "Andalus Studio {} trace, {secs} s", env!("CARGO_PKG_VERSION"));
        let animated = visual::on_screens();
        let mons = gdk::Display::default().map(|d| d.monitors());
        let rate = |c: &str| {
            let m = mons.as_ref()?.iter::<gdk::Monitor>().flatten().find(|m| m.connector().as_deref() == Some(c))?;
            Some(m.refresh_rate() as f64 / 1000.0)
        };
        for (i, x) in screens::list().iter().enumerate() {
            let (pw, ph) = x.px();
            let _ = writeln!(
                s,
                "screen {}: {pw}x{ph} at {:.0} Hz, scale {}{}{}",
                i + 1,
                rate(&x.connector).unwrap_or(0.0),
                x.scale,
                if x.main { ", main" } else { "" },
                if animated.contains(&x.connector) { ", animated layout" } else { "" }
            );
        }
        let step = pace::level(); // (known on this thread only)
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(move || {
                machine(&mut s, renderer.as_deref());
                s.push_str(&body(&rec, step));
                let _ = std::fs::write(&out, s);
            })
            .await;
            done();
        });
    });
}

fn read(p: impl AsRef<Path>) -> String {
    std::fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

/// "AMD/ATI Navi 48 [Radeon RX 9070…]" from hwdata's list, by the ids.
fn pci_name(ids: &str, vendor: &str, device: &str) -> Option<String> {
    let (v, d) = (vendor.trim_start_matches("0x"), device.trim_start_matches("0x"));
    let mut in_vendor = None;
    for l in ids.lines().filter(|l| !l.starts_with('#')) {
        if !l.starts_with('\t') {
            if in_vendor.is_some() {
                return None;
            }
            in_vendor = l.strip_prefix(v).filter(|r| r.starts_with(' ')).map(str::trim);
        } else if let (Some(name), Some(r)) = (in_vendor, l.strip_prefix('\t').and_then(|l| l.strip_prefix(d))) {
            return r.starts_with(' ').then(|| format!("{name} {}", r.trim()));
        }
    }
    None
}

fn machine(s: &mut String, renderer: Option<&str>) {
    let ids = read("/usr/share/hwdata/pci.ids");
    let mut cards: Vec<PathBuf> = std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("renderD"))).collect();
    cards.sort();
    for c in cards {
        let (v, d) = (read(c.join("device/vendor")), read(c.join("device/device")));
        let driver = std::fs::read_link(c.join("device/driver")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_default();
        let _ = writeln!(s, "gpu: {} ({v}:{d}, {driver})", pci_name(&ids, &v, &d).unwrap_or_else(|| "unknown".into()));
    }
    let cpu = read("/proc/cpuinfo");
    let model = cpu.lines().find_map(|l| l.strip_prefix("model name").and_then(|l| l.split_once(':'))).map_or("unknown", |x| x.1.trim());
    let _ = writeln!(s, "cpu: {model}, {} threads", std::thread::available_parallelism().map_or(0, |n| n.get()));
    let _ = writeln!(s, "drawn by: {} (GTK {}.{}.{})", renderer.unwrap_or("?"), gtk::major_version(), gtk::minor_version(), gtk::micro_version());
}

fn at(sorted: &[i64], share: f64) -> f64 {
    sorted.get(((sorted.len() as f64 * share) as usize).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0) as f64 / 1000.0
}

fn body(r: &Rec, step: u8) -> String {
    let mut s = String::from("\nmovement                 frames   fps   half   95%   worst  late   (ms between frames)\n");
    for (what, f) in &r.moves {
        // (a movement that starts again after a pause: the pause is not a frame)
        let mut d: Vec<i64> = f.iter().map(|x| x.0).filter(|d| *d < 1_000_000).collect();
        d.sort_unstable();
        let sum: i64 = d.iter().sum();
        let late = f.iter().filter(|x| pace::is_late(x.0, x.1)).count();
        let fps = if sum > 0 { d.len() as f64 * 1e6 / sum as f64 } else { 0.0 };
        let _ = writeln!(s, "{what:24} {:6} {fps:5.0} {:6.1} {:5.1} {:7.1} {:4.0}%", d.len(), at(&d, 0.5), at(&d, 0.95), at(&d, 1.0), 100.0 * late as f64 / f.len().max(1) as f64);
    }
    if r.moves.is_empty() {
        s.push_str("nothing moved\n");
    }
    let mut w = r.work.clone();
    w.sort_unstable();
    let _ = writeln!(s, "\nour work per frame: half {:.1} ms, 95% {:.1} ms, worst {:.1} ms", at(&w, 0.5), at(&w, 0.95), at(&w, 1.0));
    let _ = writeln!(s, "drawing thread kept busy over 30 ms: {} times, longest {:.0} ms", r.stalls, r.stall as f64 / 1000.0);
    let _ = writeln!(s, "picture step now: {step} of {}", pace::MAX);
    for n in &r.notes {
        let _ = writeln!(s, "{n}");
    }
    s
}

/// The command: asks the resident instance, waits, prints.
pub fn cli(args: &[String]) -> Result<(), String> {
    let secs: u32 = match args.first() {
        None => 20,
        Some(a) => a.parse().ok().filter(|s| (3..=120).contains(s)).ok_or("usage: trace [seconds, 3 to 120]")?,
    };
    println!("{}", t("The picker opens now. Browse in it until it closes: left and right with the keys and the mouse, all three pages, and set a wallpaper with Space.", "تُفتح النافذة الآن. تصفّح فيها حتى تُغلق: يمينًا ويسارًا بالمفاتيح والفأرة، وفي الصفحات الثلاث، وطبّق خلفية بمفتاح المسافة."));
    println!("{secs} {}\n", t("seconds…", "ثانية…"));
    let out = crate::paths::cache_dir().join("trace.txt");
    let _ = std::fs::remove_file(&out);
    std::fs::create_dir_all(crate::paths::cache_dir()).map_err(|e| e.to_string())?;
    crate::app::run_with(vec!["--trace".into(), secs.to_string(), out.to_string_lossy().into()]);
    let text = std::fs::read_to_string(&out).map_err(|_| t("no report came back (is this the running version? log out and in after an update)", "لم يصل أي تقرير (هل الإصدار العامل هو الحالي؟ سجّل الخروج ثم الدخول بعد التحديث)"))?;
    let _ = std::fs::remove_file(&out);
    println!("{text}\n{}", t("Nothing personal is in this report. You can copy it and send it to the developers.", "لا شيء شخصيًا في هذا التقرير. يمكنك نسخه وإرساله إلى المطوّرين."));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_pci_list() {
        let ids = "# x\n1002  AMD\n\t1234  Card One\n\t\t1002 0001  Sub\n\t7550  Card Two\n8086  Intel\n\t1234  Other\n";
        assert_eq!(pci_name(ids, "0x1002", "0x7550").as_deref(), Some("AMD Card Two"));
        assert_eq!(pci_name(ids, "0x8086", "0x1234").as_deref(), Some("Intel Other"));
        assert_eq!(pci_name(ids, "0x8086", "0x7550"), None);
        assert_eq!(pci_name("", "0x1", "0x2"), None);
    }

    #[test]
    fn the_report_reads_well() {
        let mut r = Rec::default();
        r.moves.insert("wallpapers, moving", vec![(16_667, 16_667); 90].into_iter().chain([(50_000, 16_667); 10]).collect());
        r.work = vec![2000; 10];
        let s = body(&r, 2);
        assert!(s.contains("wallpapers, moving") && s.contains(" 10%") && s.contains("   50.0"), "{s}");
        assert!(s.contains("picture step now: 2 of 3"));
        assert!(body(&Rec::default(), 0).contains("nothing moved"));
    }
}
