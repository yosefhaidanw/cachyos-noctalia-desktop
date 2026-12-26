//! Checks of the sun (see `shot`): pictures of its way, and what it takes.
use crate::shot::capture;
use crate::studio::{apply_appearance, Studio};
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

async fn wait(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await;
}

fn is_dark() -> bool {
    adw::StyleManager::default().is_dark()
}

fn change() {
    apply_appearance(if is_dark() { "light" } else { "dark" });
}

/// The way from day to night (or back) in nine pictures, and scrolling in four.
pub async fn pictures(st: &Rc<Studio>, path: &str) {
    let Some(sky) = st.sky() else { return };
    let win: gtk::Widget = st.win.clone().upcast();
    let save = |s: String| {
        if let Err(e) = capture(&win, &path.replace(".png", &format!("-{s}.png"))) {
            eprintln!("sun: {e}");
        }
    };
    for (i, y) in [0.0, 0.33, 0.66, 1.0].into_iter().enumerate() {
        scroll(&win, y);
        wait(250).await;
        save(format!("s{i:02}"));
    }
    scroll(&win, 0.0);
    wait(250).await;
    if !sky.lay(!is_dark(), 0.0) {
        eprintln!("sun: nothing to lay over");
    }
    // (held, not played)
    crate::theme::before_turn(|_| {});
    change();
    for i in 0..=8 {
        sky.at(f64::from(i) / 8.0, 0.0);
        wait(250).await;
        save(format!("{i:02}"));
    }
    sky.end();
}

fn scroll(w: &gtk::Widget, y: f64) {
    if let Some(s) = w.downcast_ref::<gtk::ScrolledWindow>() {
        let a = s.vadjustment();
        a.set_value((a.upper() - a.page_size()) * y);
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        scroll(&x, y);
        c = x.next_sibling();
    }
}

/// CPU time of this process (ms, all its threads), and its memory (MB).
fn used() -> (f64, f64) {
    let t = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let f: Vec<&str> = t.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let n = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let m = s.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|l| l.split_whitespace().next()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    ((n(11) + n(12)) * 10.0, m / 1024.0)
}

/// The memory by kind: its own, and what files and the graphics driver share with it.
fn kinds() -> String {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let v: Vec<String> = ["RssAnon", "RssFile", "RssShmem"].iter().filter_map(|k| s.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<f64>().ok()).map(|v| format!("{k} {:.0}", v / 1024.0))).collect();
    v.join(", ")
}

/// Change it for real, with and without the sun, and say what that took.
pub async fn times(st: &Rc<Studio>) {
    let win: gtk::Widget = st.win.clone().upcast();
    let (Some(clock), Some(set)) = (win.frame_clock(), gtk::Settings::default()) else { return };
    let frames: Rc<RefCell<Vec<Instant>>> = Rc::default();
    let f = frames.clone();
    clock.connect_after_paint(move |_| f.borrow_mut().push(Instant::now()));
    let kind = win.native().and_then(|n| n.renderer()).map(|r| r.type_().name().to_string()).unwrap_or_default();
    set.set_gtk_enable_animations(true);
    eprintln!("sun: {kind}, {}x{}, moves: {}", win.width(), win.height(), crate::sky::moves(&win));
    let say = |what: &str, c0: f64, m0: f64, most: f64, n: u32| {
        let v = frames.borrow();
        let mut d: Vec<f64> = v.windows(2).map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0).collect();
        // (pauses between two runs are none of theirs)
        d.retain(|x| *x < 150.0);
        d.sort_by(f64::total_cmp);
        let at = |p: f64| d.get(((d.len() as f64 - 1.0) * p).max(0.0) as usize).copied().unwrap_or(0.0);
        let (c, m) = used();
        eprintln!("sun: {what}: {} frames each, {:.1} ms apart (95 %: {:.1}, longest {:.1}); CPU {:.0} ms each; memory {m0:.0} MB, most {most:.0}, after {m:.0} ({})", v.len() as u32 / n, at(0.5), at(0.95), at(1.0), (c - c0) / f64::from(n), kinds());
    };
    for on in [false, true, false, true] {
        set.set_gtk_enable_animations(on);
        wait(600).await;
        frames.borrow_mut().clear();
        let (c0, m0) = used();
        let mut most = m0;
        for _ in 0..6 {
            change();
            for _ in 0..13 {
                wait(100).await;
                most = most.max(used().1);
            }
        }
        wait(1200).await;
        say(if on { "day and night, with the sun" } else { "day and night, without" }, c0, m0, most, 6);
    }
    // turned back on the way, quickly
    for ms in [300, 120, 500, 60, 30, 1300] {
        change();
        wait(ms).await;
    }
    eprintln!("sun: after turning back quickly: {}", if st.sky().is_some_and(|s| s.is_visible()) { "STILL THERE" } else { "gone" });
    for on in [false, true, false, true] {
        set.set_gtk_enable_animations(on);
        wait(500).await;
        frames.borrow_mut().clear();
        let (c0, m0) = used();
        for i in 0..=120 {
            scroll(&win, 1.0 - (f64::from(i) / 60.0 - 1.0).abs());
            wait(16).await;
        }
        say(if on { "scrolling down and up, with the sun" } else { "scrolling down and up, without" }, c0, m0, used().1, 1);
    }
    wait(4000).await;
    frames.borrow_mut().clear();
    let c0 = used().0;
    wait(4000).await;
    eprintln!("sun: at rest for 4 s: {} frames, CPU {:.0} ms", frames.borrow().len(), used().0 - c0);
}
