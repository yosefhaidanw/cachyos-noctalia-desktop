//! Checks of the sun (see `shot`): pictures of its way, and what it takes.
use crate::studio::{apply_appearance, Studio};
use gtk::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

async fn wait(ms: u64) {
    glib::timeout_future(Duration::from_millis(ms)).await;
}

thread_local! {
    /// the two looks it goes between (`ANDALUS_CENTER_SUN=dark,ember`; else light and dark)
    static TWO: [String; 2] = {
        let v = std::env::var("ANDALUS_CENTER_SUN").unwrap_or_default();
        let (a, b) = v.split_once(',').unwrap_or(("light", "dark"));
        [a.to_string(), b.to_string()]
    };
}

/// Whether it is the second of the two.
fn second() -> bool {
    TWO.with(|t| crate::theme::look() == look(&t[1]))
}

fn look(v: &str) -> crate::theme::Look {
    use crate::theme::Look;
    match v {
        "ember" => Look::Ember,
        "peridot" => Look::Peridot,
        "dark" => Look::Night,
        _ => Look::Day,
    }
}

fn change() {
    TWO.with(|t| apply_appearance(&t[usize::from(!second())]));
}

/// When a frame was drawn, what was in it, how the light stood, and whether it moved.
type Shot = (i64, gtk::gsk::RenderNode, crate::sunset::Light, bool);

/// `ANDALUS_CENTER_SHOT_CHECK=sun`: film what `ANDALUS_CENTER_FILM` says, as it is drawn, frame by
/// frame: `turn` (day and night change), `look:<light|dark|ember|peridot>`, `go:<page>`, `scroll:<part>`, `wait:<ms>`, separated by
/// commas. The frames are `<path>-000.png` …, and `<path>-film.txt` says when each was drawn and how
/// the light stood.
pub async fn film(st: &Rc<Studio>, path: &str) {
    let win: gtk::Widget = st.win.clone().upcast();
    let (Some(clock), Some(native)) = (win.frame_clock(), win.native()) else { return };
    let frames: Rc<RefCell<Vec<Shot>>> = Rc::default();
    let (f, w, sky) = (frames.clone(), win.clone(), st.sky());
    let id = clock.connect_after_paint(move |c| {
        let sn = gtk::Snapshot::new();
        gtk::WidgetPaintable::new(Some(&w)).snapshot(&sn, f64::from(w.width()), f64::from(w.height()));
        if let Some(n) = sn.to_node() {
            f.borrow_mut().push((c.frame_time(), n, crate::sunset::now(), sky.as_ref().is_some_and(|s| s.is_on())));
        }
    });
    win.queue_draw();
    wait(120).await;
    for step in std::env::var("ANDALUS_CENTER_FILM").unwrap_or_else(|_| "turn,wait:2600".into()).split(',') {
        match step.split_once(':') {
            Some(("go", p)) => st.go(p),
            Some(("look", v)) => apply_appearance(v),
            Some(("wait", ms)) => wait(ms.parse().unwrap_or(500)).await,
            Some(("scroll", y)) => scroll(&win, y.parse().unwrap_or(0.0)),
            _ => change(),
        }
    }
    win.queue_draw();
    wait(120).await;
    clock.disconnect(id);
    let Some(r) = native.renderer() else { return };
    let mut said = String::new();
    let k = std::env::var("ANDALUS_CENTER_SHOT_SCALE").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let area = gtk::graphene::Rect::new(0.0, 0.0, win.width() as f32 * k, win.height() as f32 * k);
    let frames = frames.take();
    let first = frames.first().map_or(0, |f| f.0);
    for (i, (t, n, l, on)) in frames.iter().enumerate() {
        said += &format!("{i} {:.1} {on} {:.4} {:.4} {:.4} {:.1}\n", (t - first) as f64 / 1000.0, l.night.unwrap_or(-1.0), l.dip, l.reach, l.court);
        if let Err(e) = r.render_texture(gtk::gsk::TransformNode::new(n, &gtk::gsk::Transform::new().scale(k, k)), Some(&area)).save_to_png(path.replace(".png", &format!("-{i:03}.png"))) {
            eprintln!("sun: {e}");
        }
    }
    let _ = std::fs::write(path.replace(".png", "-film.txt"), said);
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
    let frames: Rc<RefCell<Vec<(Instant, bool)>>> = Rc::default();
    let (f, sky) = (frames.clone(), st.sky());
    clock.connect_after_paint(move |_| f.borrow_mut().push((Instant::now(), sky.as_ref().is_some_and(|s| s.is_on()))));
    let kind = win.native().and_then(|n| n.renderer()).map(|r| r.type_().name().to_string()).unwrap_or_default();
    set.set_gtk_enable_animations(true);
    eprintln!("sun: {kind}, {}x{}, moves: {}", win.width(), win.height(), crate::sky::moves(&win));
    let say = |what: &str, c0: f64, m0: f64, most: f64, n: u32| {
        let v = frames.borrow();
        let mut d: Vec<f64> = v.windows(2).filter(|w| !v.iter().any(|x| x.1) || w[0].1 && w[1].1).map(|w| (w[1].0 - w[0].0).as_secs_f64() * 1000.0).collect();
        // (with the sun: only what lies in its way. Else pauses between two runs are none of theirs, but
        // a live reading painted soon after the change still counts here: `sunpages` tells them apart)
        d.retain(|x| *x < 150.0);
        d.sort_by(f64::total_cmp);
        let at = |p: f64| d.get(((d.len() as f64 - 1.0) * p).max(0.0) as usize).copied().unwrap_or(0.0);
        let (c, m) = used();
        eprintln!("sun: {what}: {} frames each, {:.1} ms apart (95 %: {:.1}, longest {:.1}); CPU {:.0} ms each; memory {m0:.0} MB, most {most:.0}, after {m:.0} ({})", v.len() as u32 / n, at(0.5), at(0.95), at(1.0), (c - c0) / f64::from(n), kinds());
    };
    // at once; the colours in their place (the desktop has no animations); and with all that moves
    for (what, slow, on) in [("at once", true, true), ("only the colours", false, false), ("with the sun", false, true)].into_iter().cycle().take(6) {
        crate::sky::set_slow(slow);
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
        say(&format!("two looks, {what}"), c0, m0, most, 6);
    }
    // turned back on the way, quickly
    for ms in [300, 120, 500, 60, 30, 1300] {
        change();
        wait(ms).await;
    }
    eprintln!("sun: after turning back quickly: {}", if st.sky().is_some_and(|s| s.is_on()) { "STILL THERE" } else { "gone" });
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

/// When a frame began and ended, and how far the sun was.
type Frame = (Instant, Instant, Option<f64>);

/// `ANDALUS_CENTER_SHOT_CHECK=sunpages`: on every page, how long the change itself holds the window
/// up, when the new colours are there, and how evenly the sun moves (only frames of its way count:
/// a live reading painted a second later is not a dropped frame).
pub async fn pages(st: &Rc<Studio>) {
    let win: gtk::Widget = st.win.clone().upcast();
    let (Some(clock), Some(set), Some(sky)) = (win.frame_clock(), gtk::Settings::default(), st.sky()) else { return };
    let frames: Rc<RefCell<Vec<Frame>>> = Rc::default();
    let began = Rc::new(Cell::new(Instant::now()));
    let b = began.clone();
    clock.connect_before_paint(move |_| b.set(Instant::now()));
    let f = frames.clone();
    let s = sky.clone();
    clock.connect_after_paint(move |_| f.borrow_mut().push((began.get(), Instant::now(), s.is_on().then(|| crate::sunset::now().night.map_or(1.0, |p| if TWO.with(|t| look(&t[1]) > look(&t[0])) == second() { p } else { 1.0 - p })))));
    let kind = win.native().and_then(|n| n.renderer()).map(|r| r.type_().name().to_string()).unwrap_or_default();
    eprintln!("sun: {kind}, {}x{}, moves: {}, animations asked for: {}", win.width(), win.height(), crate::sky::moves(&win), set.is_gtk_enable_animations());
    let ms = |a: Instant, b: Instant| b.saturating_duration_since(a).as_secs_f64() * 1000.0;
    for p in ["dashboard", "center-apps", "perf", "troubleshoot", "tweaks", "center-look", "games", "profiles", "history", "settings", "status", "updates", "safety", "sensors", "part-cpu", "part-gpu", "eac"] {
        frames.borrow_mut().clear();
        let c0 = used().0;
        st.go(p);
        wait(1600).await;
        let c = used().0 - c0;
        {
            // (the first two have the new page to build)
            let v = frames.borrow();
            let mut d: Vec<f64> = v.windows(2).skip(2).map(|w| ms(w[0].1, w[1].1)).filter(|d| *d < 150.0).collect();
            d.sort_by(f64::total_cmp);
            let mut work: Vec<f64> = v.iter().skip(2).map(|x| ms(x.0, x.1)).collect();
            work.sort_by(f64::total_cmp);
            let part = |l: &[f64], p: f64| l.get(((l.len() as f64 - 1.0) * p).max(0.0) as usize).copied().unwrap_or(0.0);
            eprintln!("page: {p}: {} frames, middle {:.1}, 95 % {:.1}, longest {:.1}, work {:.1}, 95 % {:.1}, most {:.1} | cpu {c:.0}", v.len(), part(&d, 0.5), part(&d, 0.95), part(&d, 1.0), part(&work, 0.5), part(&work, 0.95), part(&work, 1.0));
        }
        wait(1000).await;
        let mut lines = vec![];
        for _ in 0..4 {
            frames.borrow_mut().clear();
            let (t0, c0) = (Instant::now(), used().0);
            change();
            let call = ms(t0, Instant::now());
            wait(2200).await;
            let c = used().0 - c0;
            let v = frames.borrow();
            let first = v.first().map_or(0.0, |x| ms(t0, x.1));
            // from the last frame in which the sun stood still to the first without it
            let from = v.iter().position(|x| x.2.is_some_and(|p| p > 0.0)).unwrap_or(v.len()).saturating_sub(1);
            let to = v.iter().rposition(|x| x.2.is_some()).map_or(from, |i| (i + 1).min(v.len() - 1));
            let way: Vec<_> = v.iter().skip(from).take((to + 1).saturating_sub(from)).collect();
            let mut d: Vec<f64> = way.windows(2).map(|w| ms(w[0].1, w[1].1)).collect();
            let last = d.last().copied().unwrap_or(0.0);
            let at = d.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |x| x.0 + 1);
            d.sort_by(f64::total_cmp);
            let mut work: Vec<f64> = way.iter().skip(1).map(|x| ms(x.0, x.1)).collect();
            work.sort_by(f64::total_cmp);
            let part = |p: f64| work.get(((work.len() as f64 - 1.0) * p).max(0.0) as usize).copied().unwrap_or(0.0);
            lines.push(format!("call {call:.0} there {first:.0} | way {} frames, middle {:.1}, longest {:.1} (the {at}.), last {last:.1}, work {:.1}, 95 % {:.1}, most {:.1} | cpu {c:.0}", way.len(), d.get(d.len() / 2).copied().unwrap_or(0.0), d.last().copied().unwrap_or(0.0), part(0.5), part(0.95), part(1.0)));
        }
        for l in lines {
            eprintln!("sun: {p}: {l}");
        }
    }
}
