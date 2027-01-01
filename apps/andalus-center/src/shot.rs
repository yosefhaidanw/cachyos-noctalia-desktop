//! `--screenshot <file>`: render the window itself to a PNG once nothing is loading, then quit.
//! Only the app's own window is captured (no screen grab). `ANDALUS_CENTER_SHOT_AT=<ms>` takes it
//! at that moment instead, busy or not (the Apply page mid-run); `ANDALUS_CENTER_SHOT_SCROLL=<px>`
//! scrolls the page down that far first (to look at the lower part of a long page);
//! `ANDALUS_CENTER_SHOT_MAXIMIZE=<ms>[,<ms>]` maximizes the window at the first moment and restores
//! it at the second (the pages must follow a window that changes its size while they are open).
//! `ANDALUS_CENTER_SHOT_CHECK=1` says for the page in the picture what lies on top of something else,
//! reaches out of the window or is cut off (stderr, one line each: "layout: …"), and where every text
//! and icon is and in what colour ("text: …"; whoever has the picture can measure how clear it is).
//! `ANDALUS_CENTER_SHOT_CHECK=keys` then goes through the page with Tab and says what the keyboard does
//! not reach, what has no name for a screen reader and what gets the focus out of sight or is
//! small for a finger ("keys: …").
//! `ANDALUS_CENTER_SHOT_CHECK=still` chooses things on the page (in every tab, at the top and scrolled
//! down; a button that turns the page to choosing several is pressed first), takes them back, discards them, and says what moved or changed its size ("moved: …"): nothing may.
//! `=drawings` opens every part and says which words in its drawings lie on each other or run out.
//! `=sun` films what `ANDALUS_CENTER_FILM` says (see `suncheck`); `=suntime` and `=sunpages` say what
//! the change of day and night takes, here and on every page.
use crate::studio::Studio;
use gtk::{gdk, glib, graphene, gsk, prelude::*};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Words without what only steers their direction and breaks.
fn plain(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{2060}' | '\u{2066}'..='\u{2069}')).map(|c| if matches!(c, '\u{a0}' | '\u{202f}') { ' ' } else { c }).collect()
}

pub fn when_idle(st: &Rc<Studio>, path: String) {
    walk(st);
    let start = Instant::now();
    let idle_since = std::cell::Cell::new(None::<Instant>);
    let scrolled = std::cell::Cell::new(None::<Instant>);
    let tries = std::cell::Cell::new(0u32);
    let at = std::env::var("ANDALUS_CENTER_SHOT_AT").ok().and_then(|v| v.parse::<u64>().ok()).map(Duration::from_millis);
    let st = st.clone();
    // the real pointer may rest over the window while it is shown: no hover states in the picture
    // (ANDALUS_CENTER_POINTER=1: tests that click)
    st.win.set_can_target(std::env::var_os("ANDALUS_CENTER_POINTER").is_some());
    let max = std::env::var("ANDALUS_CENTER_SHOT_MAXIMIZE").unwrap_or_default();
    for (i, ms) in max.split(',').filter_map(|v| v.trim().parse::<u64>().ok()).enumerate() {
        let w = st.win.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(ms), move || {
            if let Some(w) = w.upgrade() {
                w.set_maximized(i == 0);
            }
        });
    }
    // ANDALUS_CENTER_SHOT_PRESS=review: the bar's Review was pressed; =find:<text>: that was searched;
    // =open:<text>: and Enter pressed on the first result; =place:<id>…: that sign of the rail
    if let Ok(what) = std::env::var("ANDALUS_CENTER_SHOT_PRESS") {
        let st = st.clone();
        glib::timeout_add_local_once(Duration::from_millis(1300), move || match what.strip_prefix("find:") {
            Some(t) => crate::find::open_with(&st, t),
            None if what.starts_with("lab:") => crate::pages::lab::show_question(&st, &what["lab:".len()..]),
            // =place:<id>[,<page>,<at>]: the page was open there, then that sign of the rail was pressed
            None if what.starts_with("place:") => {
                let v: Vec<String> = what["place:".len()..].split(',').map(String::from).collect();
                if let [_, page, at] = &v[..] {
                    st.go_at(page, Some(at.clone()));
                }
                let st = st.clone();
                glib::timeout_add_local_once(Duration::from_millis(1500), move || st.go_place(&v[0]));
            }
            // =press:<place>,<words>: the button with these words was pressed at that place of the page
            None if what.starts_with("press:") => {
                let (at, words) = what["press:".len()..].split_once(',').unwrap_or_default();
                fn find(w: &gtk::Widget, is: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
                    if is(w) {
                        return Some(w.clone());
                    }
                    std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| find(&c, is))
                }
                let name = crate::kit::at_name(at);
                let said = |w: &gtk::Widget| w.is::<gtk::Button>() && find(w, &|l| l.downcast_ref::<gtk::Label>().is_some_and(|l| l.text() == words)).is_some();
                match find(st.win.upcast_ref(), &|w| w.widget_name() == name).and_then(|w| find(&w, &said)) {
                    Some(b) => drop(b.activate()),
                    None => eprintln!("press: nothing at {at} says {words}"),
                }
            }
            // =now:<setting>[-],…: these were switched on (off) at once, one press after another;
            // =gone:<app>: remove it was pressed
            None if what.starts_with("now:") => {
                for id in what["now:".len()..].split(',') {
                    let (id, on) = (id.trim_end_matches('-').to_string(), !id.ends_with('-'));
                    let say = {
                        let (w, id) = (Rc::downgrade(&st), id.clone());
                        move || {
                            if let Some(st) = w.upgrade() {
                                eprintln!("now: {id}: shown {}, busy {}, at once {}, {:?}", crate::now::shown(&st, &id), crate::now::busy(&st, &id), crate::now::can_be_now(&st, &id), crate::now::why_waits(&st, &id));
                            }
                        }
                    };
                    say();
                    crate::now::listen(&st, &st.win, say);
                    crate::now::do_now(&st, &[id], on);
                }
            }
            // =review:<app>,…[;<setting>,…][+]: the review of these (+: with the system update added)
            None if what.starts_with("review:") => {
                let plan = what["review:".len()..].trim_end_matches('+');
                let (apps, tweaks) = plan.split_once(';').unwrap_or((plan, ""));
                let all = |s: &str| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect::<Vec<_>>();
                st.update_too.set(what.ends_with('+'));
                st.review(andalus_core::profile::Profile { name: "Apps".into(), apps: all(apps), tweaks: all(tweaks), ..Default::default() }, String::new());
            }
            // =then:<app>: that is installed (simulated only), with something to do afterwards
            None if what.starts_with("then:") && st.fake.is_some() => {
                let profile = andalus_core::profile::Profile { name: "Apps".into(), apps: what["then:".len()..].split(',').map(String::from).collect(), ..Default::default() };
                st.pending.replace(Some(crate::studio::Pending::Profile { profile, setup: false, title: String::new(), next: Some((crate::i18n::tr("page.updates").into(), "updates".into())) }));
                st.go("apply");
                // (and on to the page that says so)
                let st = st.clone();
                glib::timeout_add_local_once(Duration::from_secs(5), move || st.press_next());
            }
            // =click:<words>;<words>: the buttons with these words ("_" for a space), one after another;
            // @<name>: the button or the box at the end of the row of that name;
            // +<ms> among them waits
            None if what.starts_with("click:") => {
                let words: Vec<String> = what["click:".len()..].split(';').map(|w| w.replace('_', " ")).collect();
                let st = st.clone();
                glib::spawn_future_local(async move {
                    for w in words {
                        if let Some(ms) = w.strip_prefix('+').and_then(|n| n.parse().ok()) {
                            glib::timeout_future(Duration::from_millis(ms)).await;
                            continue;
                        }
                        let win: gtk::Widget = st.win.clone().upcast();
                        let mut v = vec![];
                        let has = |b: &gtk::Widget| {
                            let mut l = vec![];
                            found(b, &|x| x.downcast_ref::<gtk::Label>().is_some_and(|l| plain(&l.text()) == w), &mut l);
                            !l.is_empty()
                        };
                        found(&win, &|x| x.is_mapped() && x.is_sensitive() && (x.is::<gtk::Button>() || x.css_name() == "toggle") && has(x), &mut v);
                        if let Some(at) = w.strip_prefix('@') {
                            let (mut rows, at) = (vec![], crate::kit::at_name(at));
                            found(&win, &|x| x.widget_name() == at, &mut rows);
                            rows.iter().for_each(|r| found(r, &|x| x.is_mapped() && !x.has_css_class("k-face") && (x.is::<gtk::Button>() || x.is::<gtk::CheckButton>()), &mut v));
                        }
                        match v.last() {
                            Some(b) => {
                                eprintln!("click: {w}");
                                if let Some(c) = b.downcast_ref::<gtk::CheckButton>() { c.set_active(!c.is_active()) } else if let Some(b) = b.downcast_ref::<gtk::Button>() { b.emit_clicked() } else { b.activate(); }
                            }
                            None => eprintln!("click: nothing says {w}"),
                        }
                        glib::timeout_future(Duration::from_millis(1100)).await;
                    }
                });
            }
            None if what.starts_with("gone:") => crate::removal::ask_app(&st, &what["gone:".len()..]),
            None => match what.strip_prefix("open:") {
                Some(t) => {
                    crate::find::open_with(&st, t);
                    glib::timeout_add_local_once(Duration::from_millis(1500), move || {
                        if let Some(e) = gtk::prelude::GtkWindowExt::focus(&st.win).and_then(|f| f.ancestor(gtk::SearchEntry::static_type())) {
                            e.emit_by_name::<()>("activate", &[]);
                        }
                    });
                }
                None => st.press_next(),
            },
        });
    }
    glib::timeout_add_local(Duration::from_millis(200), move || {
        let now = Instant::now();
        if st.is_busy() {
            idle_since.set(None);
        } else if idle_since.get().is_none() {
            idle_since.set(Some(now));
        }
        let settled = idle_since.get().is_some_and(|t| now.duration_since(t) > Duration::from_millis(1200));
        let due = match at {
            Some(t) => start.elapsed() >= t,
            None => (settled && start.elapsed() > Duration::from_millis(1500)) || start.elapsed() > Duration::from_secs(120),
        };
        let scroll = std::env::var("ANDALUS_CENTER_SHOT_SCROLL").ok().and_then(|v| v.parse::<f64>().ok());
        if due && scroll.is_some() && scrolled.get().is_none() {
            scrolled.set(Some(now));
            scroll_all(st.win.upcast_ref(), scroll.unwrap_or(0.0));
            return glib::ControlFlow::Continue;
        }
        // (the light on the floor follows softly: the picture is of where it comes to rest)
        if scrolled.get().is_some_and(|t| now.duration_since(t) < Duration::from_millis(1200)) {
            return glib::ControlFlow::Continue;
        }
        if due && std::env::var("ANDALUS_CENTER_SHOT_CHECK").is_ok_and(|v| ["still", "find", "drawings", "sun", "suntime", "sunpages", "film"].contains(&v.as_str())) {
            let (st, path) = (st.clone(), path.clone());
            glib::spawn_future_local(async move {
                match std::env::var("ANDALUS_CENTER_SHOT_CHECK").as_deref() {
                    Ok("sun") => crate::suncheck::film(&st, &path).await,
                    Ok("sunpages") => crate::suncheck::pages(&st).await,
                    Ok("suntime") => crate::suncheck::times(&st).await,
                    Ok("drawings") => drawings(&st).await,
                    Ok("find") => crate::find::audit(&st).await,
                    Ok("film") => film(&st, &path).await,
                    _ => still(&st).await,
                }
                if let Err(e) = capture(st.win.upcast_ref(), &path) {
                    eprintln!("andalus-center: screenshot: {e}");
                }
                st.win.close();
                st.app.quit();
            });
            return glib::ControlFlow::Break;
        }
        if due && std::env::var_os("ANDALUS_CENTER_SHOT_CHECK").is_some() {
            for l in layout(st.win.upcast_ref()) {
                eprintln!("layout: {l}");
            }
            texts(st.win.upcast_ref(), st.win.upcast_ref(), 1.0);
        }
        if due {
            let shot = capture(st.win.upcast_ref(), &path);
            if std::env::var("ANDALUS_CENTER_SHOT_CHECK").is_ok_and(|v| v == "keys") {
                keys(&st.win);
            }
            match shot {
                Ok(()) => println!("{path}"),
                // a page that animates (a live meter) is often between layout and drawing: take
                // the picture right after the next frame is painted instead
                Err(e) if e == "nothing was drawn" && tries.get() == 0 => {
                    tries.set(1);
                    if let Some(fc) = st.win.frame_clock() {
                        let (st2, path2) = (st.clone(), path.clone());
                        let id: Rc<std::cell::RefCell<Option<glib::SignalHandlerId>>> = Rc::default();
                        let id2 = id.clone();
                        let h = fc.connect_after_paint(move |fc| {
                            let r = capture(st2.win.upcast_ref(), &path2);
                            if r.as_ref().is_err_and(|e| e == "nothing was drawn") {
                                return;
                            }
                            match r {
                                Ok(()) => println!("{path2}"),
                                Err(e) => eprintln!("andalus-center: screenshot: {e}"),
                            }
                            if let Some(h) = id2.borrow_mut().take() {
                                fc.disconnect(h);
                            }
                            st2.win.close();
                            st2.app.quit();
                        });
                        id.replace(Some(h));
                        st.win.queue_draw();
                        return glib::ControlFlow::Break;
                    }
                    eprintln!("andalus-center: screenshot: {e}");
                }
                Err(e) => eprintln!("andalus-center: screenshot: {e}"),
            }
            st.win.close();
            st.app.quit();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

/// `film`: pictures one after the other for 8 s (`<path>-<ms>.png`), to see what moves.
async fn film(st: &Rc<Studio>, path: &str) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        let _ = capture(st.win.upcast_ref(), &format!("{path}-{:05}.png", start.elapsed().as_millis()));
        glib::timeout_future(Duration::from_millis(35)).await;
    }
}

/// `ANDALUS_CENTER_WALK=<ms>`: from then on open one page after the other, there and back, and say how
/// small the window could be on each and what became of it ("walk: …": a page that needs more room
/// than the screen has makes the window lose its maximized state). `=<ms>,<rounds>,<themes>`: so many
/// times over, then so many changes between light and dark (to see what stays in memory).
pub fn walk(st: &Rc<Studio>) {
    let Some(ms) = std::env::var("ANDALUS_CENTER_WALK").ok().map(|v| v.split(',').map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>()).filter(|v| v[0] > 0) else { return };
    let (rounds, themes, ms) = (ms.get(1).copied().unwrap_or(1), ms.get(2).copied().unwrap_or(0), ms[0]);
    let mut way = vec![];
    for p in (0..rounds).flat_map(|_| ["center-apps", "perf", "troubleshoot", "tweaks", "center-look", "thing", "map", "devices", "keyboard", "history", "phone", "windows", "games", "profiles", "settings", "status", "updates", "safety", "sensors", "startup", "space", "part-cpu", "part-disk", "eac", "dashboard"]) {
        way.extend([p, "history"]);
    }
    let (st, n) = (st.clone(), std::cell::Cell::new(0usize));
    let state = |st: &Rc<Studio>, p: &str| {
        let m = |o| st.win.measure(o, -1).0;
        eprintln!("walk: {p}: {}x{} least {}x{} maximized {} suspended {}", st.win.width(), st.win.height(), m(gtk::Orientation::Horizontal), m(gtk::Orientation::Vertical), st.win.is_maximized(), st.win.is_suspended());
    };
    glib::timeout_add_local_once(Duration::from_millis(ms), move || {
        glib::timeout_add_local(Duration::from_millis(450), move || {
            let i = n.replace(n.get() + 1);
            if i > 0 {
                state(&st, way[i - 1]);
            }
            match way.get(i) {
                Some(p) => {
                    st.go(p);
                    state(&st, &format!("{p}, at once"));
                    glib::ControlFlow::Continue
                }
                None => {
                    let left = std::cell::Cell::new(themes);
                    eprintln!("walk: end");
                    glib::timeout_add_local(Duration::from_millis(1400), move || {
                        if left.get() == 0 {
                            eprintln!("walk: themes end");
                            return glib::ControlFlow::Break;
                        }
                        left.set(left.get() - 1);
                        crate::studio::apply_appearance(if crate::theme::look().dark() { "light" } else { "dark" });
                        glib::ControlFlow::Continue
                    });
                    glib::ControlFlow::Break
                }
            }
        });
    });
}

pub fn capture(w: &gtk::Widget, path: &str) -> Result<(), String> {
    let (width, height) = (w.width(), w.height());
    if width <= 0 || height <= 0 {
        return Err("the window has no size yet".into());
    }
    let paintable = gtk::WidgetPaintable::new(Some(w));
    // ANDALUS_CENTER_SHOT_SCALE=2: twice the pixels (pictures for print and the web)
    let k = std::env::var("ANDALUS_CENTER_SHOT_SCALE").ok().and_then(|v| v.parse::<f32>().ok()).map_or(1.0, |v| v.clamp(1.0, 4.0));
    let snap = gtk::Snapshot::new();
    snap.scale(k, k);
    paintable.snapshot(&snap, width as f64, height as f64);
    let node = snap.to_node().ok_or("nothing was drawn")?;
    let native = w.native().ok_or("no native surface")?;
    let renderer = native.renderer().ok_or("no renderer")?;
    let tex: gdk::Texture = renderer.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, width as f32 * k, height as f32 * k)));
    tex.save_to_png(path).map_err(|e| e.to_string())
}

/// Scroll every scrolled window under `w` down by `px` (as far as it goes).
fn scroll_all(w: &gtk::Widget, px: f64) {
    if let Some(sc) = w.downcast_ref::<gtk::ScrolledWindow>() {
        let a = sc.vadjustment();
        a.set_value(px.min(a.upper() - a.page_size()).max(0.0));
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        scroll_all(&ch, px);
        c = ch.next_sibling();
    }
}

/// A piece of the page that must be free: a label, an icon or a button, with what can be seen of it.
struct Piece {
    widget: gtk::Widget,
    all: graphene::Rect,
    seen: graphene::Rect,
    name: String,
}

/// Every label, icon and button on the screen now; `clip`: what the scrolled parts let through.
fn pieces(w: &gtk::Widget, root: &gtk::Widget, clip: &graphene::Rect, out: &mut Vec<Piece>) {
    if !w.is_mapped() || !w.is_child_visible() || w.opacity() < 0.01 {
        return;
    }
    let Some(b) = w.compute_bounds(root) else { return };
    let mut clip = *clip;
    if let Some(a) = w.downcast_ref::<gtk::ScrolledWindow>().map(|s| s.vadjustment()).filter(|a| a.upper() > a.page_size() + 1.0) {
        // (long lists do; the home page must not)
        eprintln!("scrolls: {:.0} of {:.0}", a.page_size(), a.upper());
        // (what scrolls runs out of the window; a cut just above its foot looks like a mistake)
        let left = root.height() as f32 - b.y() - b.height();
        if (2.0..48.0).contains(&left) {
            eprintln!("scrolls: ends {left:.0} px above the foot: {}", w.css_classes().join("."));
        }
    }
    if w.is::<gtk::Viewport>() || w.is::<gtk::Stack>() || w.is::<gtk::ListView>() {
        match clip.intersection(&b) {
            Some(c) => clip = c,
            None => return,
        }
    }
    // (the parts of a drawing lie on each other, and a number sits on its icon on purpose)
    if matches!(w.css_name().as_str(), "stage" | "scrollbar" | "tooltip") || w.has_css_class("rail-badge") {
        return;
    }
    let text = w.downcast_ref::<gtk::Label>().map(|l| l.text().to_string());
    let leaf = text.as_ref().is_some_and(|t| !t.trim().is_empty()) || w.css_name() == "glyph" || w.is::<gtk::Button>() || matches!(w.css_name().as_str(), "water" | "basin" | "switch" | "entry" | "chart");
    // (a row's face lies under its words, as wide as they are)
    let leaf = leaf && !w.has_css_class("k-face") && !w.has_css_class("k-info");
    if leaf && b.width() > 1.0 && b.height() > 1.0 {
        if let Some(seen) = clip.intersection(&b) {
            let name = text.unwrap_or_else(|| format!("{} {}", w.css_name(), w.css_classes().join(".")));
            out.push(Piece { widget: w.clone(), all: b, seen, name: name.chars().take(60).collect() });
        }
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        c = x.next_sibling();
        pieces(&x, root, &clip, out);
    }
}

/// What is wrong with the page as it is laid out now.
fn layout(win: &gtk::Widget) -> Vec<String> {
    let whole = graphene::Rect::new(0.0, 0.0, win.width() as f32, win.height() as f32);
    let mut v = vec![];
    pieces(win, win, &whole, &mut v);
    let at = |r: &graphene::Rect| format!("{:.0},{:.0} {:.0}x{:.0}", r.x(), r.y(), r.width(), r.height());
    // (so that a check that saw nothing is not taken for a page without faults)
    eprintln!("checked: {} pieces", v.len());
    let mut out = vec![];
    for (i, a) in v.iter().enumerate() {
        if a.all.x() < -1.0 || a.all.x() + a.all.width() > whole.width() + 1.0 {
            out.push(format!("out of the window: {} ({})", a.name, at(&a.all)));
        }
        // cut by a box above it that is smaller than it
        if let Some(l) = a.widget.downcast_ref::<gtk::Label>() {
            if l.layout().is_ellipsized() && l.tooltip_text().is_none() {
                out.push(format!("cut without a tooltip: {}", a.name));
            }
        }
        for b in &v[i + 1..] {
            if b.widget.is_ancestor(&a.widget) || a.widget.is_ancestor(&b.widget) {
                continue;
            }
            // the readings stand in the water
            if a.widget.css_name() == "water" || b.widget.css_name() == "water" {
                let (w, o) = if a.widget.css_name() == "water" { (a, b) } else { (b, a) };
                if o.widget.parent().is_some_and(|p| w.widget.parent().is_some_and(|q| p.is_ancestor(&q))) {
                    continue;
                }
            }
            if let Some(x) = a.seen.intersection(&b.seen) {
                if x.width() > 2.0 && x.height() > 2.0 {
                    out.push(format!("on top of each other: {} ({}) and {} ({})", a.name, at(&a.all), b.name, at(&b.all)));
                }
            }
        }
    }
    drawn_words(win, &mut (0, 0), &mut out);
    out
}

/// What a drawing consists of, as far as its words are concerned.
enum Drawn {
    Word(graphene::Rect),
    /// paint that hides what is under it
    Cover(graphene::Rect),
    /// a picture in cairo: how much of what is under it each of its points hides
    Paint(graphene::Rect, Rc<Alpha>),
}

struct Alpha {
    w: usize,
    h: usize,
    stride: usize,
    data: Vec<u8>,
}

impl Alpha {
    fn of(n: &gsk::RenderNode) -> Option<Alpha> {
        use gtk::cairo;
        let b = n.bounds();
        let (w, h) = (b.width().ceil() as i32, b.height().ceil() as i32);
        let mut s = cairo::ImageSurface::create(cairo::Format::ARgb32, w.max(1), h.max(1)).ok()?;
        {
            let cr = cairo::Context::new(&s).ok()?;
            cr.translate(f64::from(-b.x()), f64::from(-b.y()));
            n.draw(&cr);
        }
        s.flush();
        let stride = s.stride() as usize;
        let data = s.data().ok()?.to_vec();
        Some(Alpha { w: w.max(1) as usize, h: h.max(1) as usize, stride, data })
    }

    /// At a part of its width and height.
    fn hides(&self, x: f32, y: f32) -> bool {
        let (x, y) = (((x * self.w as f32) as usize).min(self.w - 1), ((y * self.h as f32) as usize).min(self.h - 1));
        let i = y * self.stride + x * 4;
        u32::from_ne_bytes([self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]) >> 24 > 230
    }
}

impl Drawn {
    fn hides(&self, x: f32, y: f32) -> bool {
        match self {
            Drawn::Word(_) => false,
            Drawn::Cover(r) => r.contains_point(&graphene::Point::new(x, y)),
            Drawn::Paint(r, a) => r.contains_point(&graphene::Point::new(x, y)) && a.hides((x - r.x()) / r.width(), (y - r.y()) / r.height()),
        }
    }
}

/// The words and the opaque paint of a drawing, in the order they are painted.
fn drawn(n: &gsk::RenderNode, t: &gsk::Transform, faint: bool, out: &mut Vec<Drawn>) {
    let at = |r: &graphene::Rect| t.transform_bounds(r);
    let solid = |c: &gdk::RGBA| !faint && c.alpha() > 0.9;
    if let Some(c) = n.downcast_ref::<gsk::ContainerNode>() {
        (0..c.n_children()).for_each(|i| drawn(&c.child(i), t, faint, out));
    } else if let Some(x) = n.downcast_ref::<gsk::TransformNode>() {
        drawn(&x.child(), &t.clone().transform(Some(&x.transform())), faint, out);
    } else if let Some(x) = n.downcast_ref::<gsk::OpacityNode>() {
        if x.opacity() > 0.02 {
            drawn(&x.child(), t, faint || x.opacity() < 0.9, out);
        }
    } else if let Some(x) = n.downcast_ref::<gsk::TextNode>() {
        if x.color().alpha() > 0.05 {
            out.push(Drawn::Word(at(&x.bounds())));
        }
    } else if n.is::<gsk::CairoNode>() {
        if !faint {
            out.extend(Alpha::of(n).map(|a| Drawn::Paint(at(&n.bounds()), Rc::new(a))));
        }
    } else if let Some(x) = n.downcast_ref::<gsk::ColorNode>() {
        if solid(&x.color()) {
            out.push(Drawn::Cover(at(&x.bounds())));
        }
    } else if let Some(x) = n.downcast_ref::<gsk::FillNode>() {
        if x.child().downcast_ref::<gsk::ColorNode>().is_some_and(|c| solid(&c.color())) {
            out.push(Drawn::Cover(at(&x.bounds())));
        }
    } else {
        // what is cut out of its child: of its words what is left, of its paint too
        let (child, edge) = if let Some(x) = n.downcast_ref::<gsk::ClipNode>() {
            (x.child(), Some(x.clip()))
        } else if let Some(x) = n.downcast_ref::<gsk::RoundedClipNode>() {
            (x.child(), Some(*x.clip().bounds()))
        } else if let Some(x) = n.downcast_ref::<gsk::ShadowNode>() {
            (x.child(), None)
        } else if let Some(x) = n.downcast_ref::<gsk::DebugNode>() {
            (x.child(), None)
        } else {
            return;
        };
        let mut inner = vec![];
        drawn(&child, t, faint, &mut inner);
        let edge = edge.map(|e| at(&e));
        out.extend(inner.into_iter().filter_map(|d| {
            let cut = |r: graphene::Rect| edge.map_or(Some(r), |e| e.intersection(&r));
            Some(match d {
                // (its corners are cut at most)
                Drawn::Paint(r, a) => Drawn::Paint(r, a),
                Drawn::Word(r) => Drawn::Word(cut(r)?),
                Drawn::Cover(r) => Drawn::Cover(cut(r)?),
            })
        }));
    }
}

/// Words of a drawing that lie on each other, and those that run out of it.
fn collisions(all: &[Drawn], w: f32, h: f32) -> Vec<String> {
    let at = |r: &graphene::Rect| format!("{:.0},{:.0} {:.0}x{:.0}", r.x(), r.y(), r.width(), r.height());
    let mut out = vec![];
    for (i, a) in all.iter().enumerate() {
        let Drawn::Word(a) = a else { continue };
        if a.x() < -1.5 || a.y() < -1.5 || a.x() + a.width() > w + 1.5 || a.y() + a.height() > h + 1.5 {
            out.push(format!("a word runs out of it ({} of {w:.0}x{h:.0})", at(a)));
        }
        for (j, b) in all.iter().enumerate().skip(i + 1) {
            let Drawn::Word(b) = b else { continue };
            let Some(x) = a.intersection(b).filter(|x| x.width() > 2.0 && x.height() > 2.0) else { continue };
            // (a window lies on the one behind it)
            let under = |p: (f32, f32)| all[i + 1..j].iter().any(|c| c.hides(x.x() + x.width() * p.0, x.y() + x.height() * p.1));
            // (its parts may be painted one by one)
            let hidden = [(0.1, 0.1), (0.9, 0.1), (0.5, 0.5), (0.1, 0.9), (0.9, 0.9), (0.3, 0.5), (0.7, 0.5)].into_iter().all(under);
            if !hidden {
                out.push(format!("words on each other ({} and {})", at(a), at(b)));
            }
        }
    }
    out
}

/// The same for every drawing on the page, seen or scrolled away: how many there are and have words,
/// and what is wrong.
fn drawn_words(w: &gtk::Widget, seen: &mut (usize, usize), out: &mut Vec<String>) {
    if !w.is_mapped() {
        return;
    }
    if matches!(w.css_name().as_str(), "pic" | "canvas" | "stage" | "chart") && w.width() > 0 && w.height() > 0 {
        let (width, height) = (f64::from(w.width()), f64::from(w.height()));
        let sn = gtk::Snapshot::new();
        gtk::WidgetPaintable::new(Some(w)).snapshot(&sn, width, height);
        let mut all = vec![];
        if let Some(n) = sn.to_node() {
            drawn(&n, &gsk::Transform::new(), false, &mut all);
        }
        seen.0 += 1;
        seen.1 += usize::from(all.iter().any(|d| matches!(d, Drawn::Word(_))));
        let place = w.compute_bounds(&w.root().map_or_else(|| w.clone(), |r| r.upcast())).map_or(String::new(), |b| format!("{:.0},{:.0}", b.x(), b.y()));
        out.extend(collisions(&all, width as f32, height as f32).into_iter().map(|t| format!("in the drawing at {place} ({}): {t}", w.css_name())));
        return;
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        c = x.next_sibling();
        drawn_words(&x, seen, out);
    }
}

/// `drawings`: the words in the drawings of every part.
async fn drawings(st: &Rc<Studio>) {
    let mut seen = (0, 0);
    let mut wrong = 0;
    for (_, p) in crate::order::all() {
        st.go_to(p);
        glib::timeout_future(Duration::from_millis(2500)).await;
        let mut out = vec![];
        drawn_words(st.win.upcast_ref(), &mut seen, &mut out);
        wrong += out.len();
        out.iter().for_each(|l| eprintln!("drawings: {}: {l}", p.id));
    }
    eprintln!("drawings: {} looked at, {} with words, {wrong} wrong", seen.0, seen.1);
}

/// Where each text and icon on the screen is, its colour with everything that fades it, its size.
fn texts(w: &gtk::Widget, root: &gtk::Widget, fade: f64) {
    let fade = fade * w.opacity();
    if !w.is_mapped() || !w.is_child_visible() || fade < 0.01 {
        return;
    }
    let text = w.downcast_ref::<gtk::Label>().map(|l| l.text().replace('\n', " ")).filter(|t| !t.trim().is_empty());
    if text.is_some() || w.css_name() == "glyph" {
        if let Some(b) = w.compute_bounds(root) {
            let c = w.color();
            let f = w.pango_context().font_description().unwrap_or_default();
            let px = f.size() as f64 / gtk::pango::SCALE as f64 * if f.is_size_absolute() { 1.0 } else { 96.0 / 72.0 };
            let bold = f.weight() >= gtk::pango::Weight::Bold;
            eprintln!(
                "text: {:.0} {:.0} {:.0} {:.0} {:.3} {:.3} {:.3} {:.3} {px:.1} {} {} {}",
                b.x(), b.y(), b.width(), b.height(), c.red(), c.green(), c.blue(), c.alpha() as f64 * fade,
                if bold { "bold" } else { "plain" }, if w.is_sensitive() { "on" } else { "off" },
                text.map_or("<icon>".into(), |t| t.chars().take(50).collect::<String>())
            );
        }
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        c = x.next_sibling();
        texts(&x, root, fade);
    }
}

/// Everything on the page that can be pressed or typed into.
fn pressables(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
    if !w.is_mapped() || !w.is_child_visible() || !w.is_sensitive() {
        return;
    }
    // (segments: Tab stops at the chosen one, the arrows reach the others)
    if w.css_name() == "toggle" && !w.is_focusable() {
        return;
    }
    if w.is::<gtk::Button>() || w.is::<gtk::Switch>() || w.is::<gtk::Entry>() || w.is::<gtk::Text>() || w.is::<gtk::DropDown>() || w.is::<gtk::MenuButton>() || w.is::<gtk::Scale>() || w.is::<gtk::CheckButton>() || w.is_focusable() && w.css_name() == "toggle" || w.downcast_ref::<gtk::ListBoxRow>().is_some_and(|r| r.is_activatable()) {
        out.push(w.clone());
        return;
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        c = x.next_sibling();
        pressables(&x, out);
    }
}

/// The first words in `w`, to know it by.
fn words(w: &gtk::Widget) -> String {
    if let Some(l) = w.downcast_ref::<gtk::Label>() {
        return l.text().chars().take(40).collect();
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        c = x.next_sibling();
        let t = words(&x);
        if !t.trim().is_empty() {
            return t;
        }
    }
    String::new()
}

/// What can be pressed and was not on the way. (One of several and the rows of a list are reached by
/// the arrows, from the one that was.)
fn missed(root: &gtk::Widget, way: &[gtk::Widget]) -> Vec<gtk::Widget> {
    let mut all = vec![];
    pressables(root, &mut all);
    let near = |f: &gtk::Widget, w: &gtk::Widget| f.css_name() == w.css_name() && ["row", "toggle"].contains(&w.css_name().as_str()) && f.parent() == w.parent();
    let one_of = |f: &gtk::Widget, w: &gtk::Widget| w.has_css_class("k-radio") && f.has_css_class("k-radio") && f.ancestor(gtk::Box::static_type()) == w.ancestor(gtk::Box::static_type());
    all.retain(|w| !way.iter().any(|f| f == w || f.is_ancestor(w) || near(f, w) || one_of(f, w)));
    all
}

/// Tab from the start of the window until it comes round, and what that shows.
fn keys(win: &gtk::ApplicationWindow) {
    let root: &gtk::Widget = win.upcast_ref();
    let name = |w: &gtk::Widget| format!("{} {} \"{}\"", w.css_name(), w.css_classes().join("."), words(w));
    gtk::prelude::GtkWindowExt::set_focus(win, gtk::Widget::NONE);
    // (a list's row asks whether it has the focus, and in a window that is not the active one nothing
    // has: Tab would stay on it for ever. Several windows at once wait for each other.)
    let since = Instant::now();
    let active = || {
        while !win.is_active() && since.elapsed() < Duration::from_secs(45) {
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let mut way: Vec<gtk::Widget> = vec![];
    let (mut again, mut fresh, mut beside) = (0, 0, 0);
    for _ in 0..1500 {
        active();
        // (as the key does it)
        let before = gtk::prelude::GtkWindowExt::focus(win);
        root.emit_by_name::<()>("move-focus", &[&gtk::DirectionType::TabForward]);
        let moved = gtk::prelude::GtkWindowExt::focus(win) != before;
        let Some(f) = gtk::prelude::GtkWindowExt::focus(win) else { continue };
        if way.last() == Some(&f) && again < 3 {
            eprintln!("keys: stays ({moved}) at {}", name(&f));
            again += 1;
            continue;
        }
        again = 0;
        if let Some(i) = way.iter().position(|w| *w == f) {
            // (round to the start is right; anywhere else the focus is caught on the page)
            // (while a part has no place yet, GTK leaves it out)
            if i == 0 && fresh < 4 && !missed(root, &way).is_empty() {
                fresh += 1;
                way.clear();
                gtk::prelude::GtkWindowExt::set_focus(win, gtk::Widget::NONE);
                continue;
            }
            if i > 0 {
                eprintln!("keys: caught: from {} back to {}", way.last().map(name).unwrap_or_default(), name(&f));
            }
            break;
        }
        // (the scrolled parts follow the focus)
        while glib::MainContext::default().iteration(false) {}
        let look = || f.compute_bounds(root).is_some_and(|b| {
            let mut up = f.parent();
            let mut ok = b.y() > -1.0 && b.y() < win.height() as f32 && b.x() > -1.0 && b.x() < win.width() as f32;
            while let Some(p) = up {
                if p.is::<gtk::Viewport>() {
                    if let Some(v) = p.compute_bounds(root) {
                        ok &= b.y() + b.height().min(v.height()) <= v.y() + v.height() + 4.0 && b.y() + b.height() >= v.y();
                    }
                }
                up = p.parent();
            }
            ok
        });
        // (GTK scrolls there in a short movement)
        let since = std::time::Instant::now();
        let mut seen = look();
        while !seen && since.elapsed() < Duration::from_millis(700) {
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(2));
            seen = look();
        }
        // (a finger needs about 32 px at least)
        // (with its padding: `width` and `height` are those of the content)
        let (w, h) = f.compute_bounds(&f).map_or((0.0, 0.0), |b| (b.width(), b.height()));
        if (f.is::<gtk::Button>() || f.is::<gtk::Switch>()) && w.min(h) < 32.0 {
            eprintln!("keys: small for a finger: {w:.0}x{h:.0} {}", name(&f));
        }
        // (the bar for what waits lies over the page: what has the keyboard is never under it)
        let mut bar = vec![];
        found(root, &|w| w.has_css_class("actionbar-bottom"), &mut bar);
        if let Some(bar) = bar.first().filter(|b| !f.is_ancestor(*b)).cloned() {
            let hidden = || f.compute_bounds(root).zip(bar.compute_bounds(root)).is_some_and(|(f, b)| f.intersection(&b).is_some_and(|i| i.height() > 1.0));
            let since = std::time::Instant::now();
            let mut under = hidden();
            while (under || since.elapsed() < Duration::from_millis(60)) && since.elapsed() < Duration::from_millis(900) {
                glib::MainContext::default().iteration(false);
                std::thread::sleep(Duration::from_millis(2));
                under = hidden();
            }
            beside += 1;
            if under && !f.is::<gtk::ScrolledWindow>() {
                eprintln!("keys: under the bar: {}", name(&f));
            }
        }
        if !seen {
            eprintln!("keys: out of sight: {}", name(&f));
        }
        if words(&f).trim().is_empty() && f.tooltip_text().is_none() && !gtk::test_accessible_has_property(&f, gtk::AccessibleProperty::Label) && !gtk::test_accessible_has_relation(&f, gtk::AccessibleRelation::LabelledBy) {
            eprintln!("keys: no name: {}", name(&f));
        }
        way.push(f);
    }
    for w in missed(root, &way) {
        eprintln!("keys: not reached: {}", name(&w));
    }
    let mut all = vec![];
    pressables(root, &mut all);
    if !win.is_active() {
        eprintln!("keys: the window was not the active one: this says nothing");
    }
    eprintln!("keys: {} stops, {} to press", way.len(), all.len());
    // and back: the same stops the other way round
    gtk::prelude::GtkWindowExt::set_focus(win, gtk::Widget::NONE);
    let mut back: Vec<gtk::Widget> = vec![];
    for _ in 0..way.len() {
        root.emit_by_name::<()>("move-focus", &[&gtk::DirectionType::TabBackward]);
        back.extend(gtk::prelude::GtkWindowExt::focus(win));
    }
    if let Some((f, b)) = way.iter().rev().zip(&back).find(|(f, b)| f != b) {
        eprintln!("keys: back goes another way: {} instead of {}", name(b), name(f));
    }
    if beside > 0 {
        eprintln!("keys: {beside} stops with the bar over the page");
    }
    for (i, f) in way.iter().enumerate() {
        let b = f.compute_bounds(root).unwrap_or(graphene::Rect::new(0.0, 0.0, 0.0, 0.0));
        eprintln!("way: {i} {:.0},{:.0} {}", b.x(), b.y(), name(f));
    }
}

// ---------------------------------------------------------------------------- nothing moves

/// Every widget under `w` for which `f` says so, the ones that are on the screen now.
fn found(w: &gtk::Widget, f: &dyn Fn(&gtk::Widget) -> bool, out: &mut Vec<gtk::Widget>) {
    if !w.is_mapped() {
        return;
    }
    if f(w) {
        out.push(w.clone());
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        c = x.next_sibling();
        found(&x, f, out);
    }
}

type Stand = std::collections::HashMap<gtk::Widget, (graphene::Rect, String)>;

/// Where everything is, and how far everything is scrolled.
fn stand(win: &gtk::Widget) -> Stand {
    let mut all = vec![];
    // (what is in the bar comes and goes with it; its place is looked at)
    // (a switch's knob is what was moved; the Games page's command is longer with every option, inside
    // a frame that is looked at)
    // (a toast floats over the page and slides in)
    found(win, &|w| w.css_name() != "slider" && w.css_name() != "toast" && !std::iter::successors(w.parent(), |p| p.parent()).any(|p| p.css_name() == "toast") && !w.has_css_class("lo-cmd") && !std::iter::successors(Some(w.clone()), |p| p.parent()).any(|p| p.has_css_class("sill")), &mut all);
    all.into_iter()
        .filter_map(|w| {
            let b = w.compute_bounds(win)?;
            let v = w.downcast_ref::<gtk::ScrolledWindow>().map_or(0.0, |s| s.vadjustment().value());
            Some((w.clone(), (b, format!("{} {} \"{}\" scrolled {v:.0}", w.css_name(), w.css_classes().join("."), words(&w)))))
        })
        .collect()
}

/// What stands elsewhere now, of all that is there both times.
fn moved(when: &str, a: &Stand, b: &Stand) -> usize {
    let mut n = 0;
    for (w, (r, name)) in a {
        let Some((q, now)) = b.get(w) else { continue };
        // (a list's own word is as long as it is; its button is looked at)
        if w.parent().is_some_and(|p| p.ancestor(gtk::DropDown::static_type()).is_some()) {
            continue;
        }
        // (the word beside a tick box says something else now; the room it stands in is looked at)
        if w.parent().is_some_and(|p| p.has_css_class("k-says")) {
            continue;
        }
        let far = [r.x() - q.x(), r.y() - q.y(), r.width() - q.width(), r.height() - q.height()].iter().any(|d| d.abs() > 0.01);
        let tail = |s: &str| s.rsplit(' ').next().map(str::to_string);
        if far || tail(name) != tail(now) {
            n += 1;
            if n < 6 {
                eprintln!("moved: {when}: {name}: {:.1},{:.1} {:.1}x{:.1} -> {:.1},{:.1} {:.1}x{:.1} {:?}", r.x(), r.y(), r.width(), r.height(), q.x(), q.y(), q.width(), q.height(), tail(now));
            }
        }
    }
    n
}

async fn still(st: &Rc<Studio>) {
    let win: gtk::Widget = st.win.clone().upcast();
    let wait = |ms| glib::timeout_future(Duration::from_millis(ms));
    let all = |f: &dyn Fn(&gtk::Widget) -> bool| {
        let mut v = vec![];
        found(&win, f, &mut v);
        v
    };
    let press = |w: &gtk::Widget| {
        if let Some(b) = w.downcast_ref::<gtk::Button>() {
            b.emit_clicked();
        } else if let Some(s) = w.downcast_ref::<gtk::Switch>() {
            s.set_active(!s.is_active());
        } else if let Some(c) = w.downcast_ref::<gtk::CheckButton>() {
            c.set_active(!c.is_active());
        }
    };
    let tabs = all(&|w| w.has_css_class("tab")).len().max(1);
    let (mut looks, mut picks, mut wrong, mut seen) = (0, 0, 0, 0);
    for t in 0..tabs {
        if let Some(b) = all(&|w| w.has_css_class("tab")).into_iter().nth(t).and_downcast::<gtk::ToggleButton>() {
            b.set_active(true);
            wait(500).await;
        }
        for down in [0.0, 0.5] {
            let scrolls: Vec<gtk::Adjustment> = all(&|w| w.is::<gtk::ScrolledWindow>()).iter().filter_map(|w| w.downcast_ref::<gtk::ScrolledWindow>()).map(|s| s.vadjustment()).collect();
            if down > 0.0 && scrolls.iter().all(|a| a.upper() <= a.page_size() + 1.0) {
                continue;
            }
            scrolls.iter().for_each(|a| a.set_value((a.upper() - a.page_size()) * down));
            wait(200).await;
            // what can be chosen: cards, switches, apps
            let can = || {
                all(&|w| {
                    w.is_sensitive()
                        && (w.has_css_class("app-add") || w.has_css_class("k-tick") || w.is::<gtk::Switch>() && w.has_css_class("sw") && !w.downcast_ref::<gtk::Switch>().is_some_and(|s| s.is_active()) || w.is::<gtk::Button>() && w.parent().is_some_and(|p| p.has_css_class("app-row")) && w.has_css_class("more-link") || w.has_css_class("card-face") && w.parent().is_some_and(|p| p.has_css_class("no-foot") && !p.has_css_class("now")))
                })
            };
            // one of several, and lists: each is chosen, then what it was
            let first = stand(&win);
            seen = seen.max(first.len());
            for d in all(&|w| w.is_sensitive() && w.is::<gtk::DropDown>()) {
                let Some(d) = d.downcast_ref::<gtk::DropDown>() else { continue };
                let (was, n) = (d.selected(), d.model().map_or(0, |m| m.n_items()));
                for to in [(was + 1) % n.max(1), was] {
                    d.set_selected(to);
                    picks += 1;
                    looks += 1;
                    wait(350).await;
                    wrong += moved(&format!("tab {t} at {down}: list"), &first, &stand(&win));
                }
            }
            let ways = all(&|w| w.is_sensitive() && (w.has_css_class("kb-one") || w.has_css_class("k-radio")));
            let on = ways.iter().find(|w| w.downcast_ref::<gtk::CheckButton>().is_some_and(|c| c.is_active())).cloned();
            for c in ways.iter().chain(&on).filter_map(|w| w.downcast_ref::<gtk::CheckButton>()) {
                c.set_active(true);
                picks += 1;
                looks += 1;
                wait(700).await;
                wrong += moved(&format!("tab {t} at {down}: one of several"), &first, &stand(&win));
            }
            // a button that turns the page to choosing several (.k-mode): in, out again with Esc, and in
            for b in all(&|w| w.is_sensitive() && w.has_css_class("k-mode")) {
                // (a list that has only just come is laid out first)
                wait(900).await;
                let was = stand(&win);
                for (when, by_key) in [("several", false), ("several, left with Esc", true), ("several again", false)] {
                    if by_key { let _ = st.go_up(); } else { press(&b) }
                    picks += 1;
                    looks += 1;
                    wait(450).await;
                    let now = stand(&win);
                    // (rows that were made anew would be no longer the same: nobody could say where they went)
                    let lost = was.keys().filter(|w| w.css_name() == "krow" && !now.contains_key(*w)).count();
                    eprintln!("still: {when}: {} rows, {} ticks", now.keys().filter(|w| w.css_name() == "krow").count(), all(&|w| w.has_css_class("k-tick")).len());
                    if lost > 0 {
                        eprintln!("moved: {when}: {lost} rows were made anew");
                    }
                    wrong += lost + moved(&format!("tab {t} at {down}: {when}"), &was, &now);
                }
            }
            let list = can();
            if list.is_empty() {
                continue;
            }
            let start = stand(&win);
            seen = seen.max(start.len());
            let mut check = |when: &str| {
                looks += 1;
                let n = moved(&format!("tab {t} at {down}: {when}"), &start, &stand(&win));
                wrong += n;
            };
            let some: Vec<gtk::Widget> = [0, list.len() / 2, list.len() - 1].iter().map(|i| list[*i].clone()).collect();
            for w in &some {
                press(w);
                picks += 1;
                wait(350).await;
                check("chosen");
            }
            for w in some.iter().rev() {
                press(w);
                wait(350).await;
                check("taken back");
            }
            // all that is recommended, then everything discarded
            press(&some[0]);
            for l in all(&|w| w.has_css_class("head-link")) {
                if st.page.borrow().as_str() == "tweaks" {
                    press(&l);
                }
            }
            picks += 1;
            wait(350).await;
            check("many chosen");
            st.drop_waiting();
            wait(450).await;
            check("discarded");
        }
    }
    eprintln!("still: {tabs} tabs, {picks} times chosen, {looks} comparisons of up to {seen} widgets, {wrong} moved");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_a_drawing_may_not_lie_on_each_other() {
        let r = |x: f32, y: f32, w: f32| graphene::Rect::new(x, y, w, 12.0);
        let word = |x, y, w| Drawn::Word(r(x, y, w));
        assert!(collisions(&[word(0.0, 0.0, 40.0), word(41.0, 0.0, 40.0)], 100.0, 50.0).is_empty());
        assert_eq!(collisions(&[word(0.0, 0.0, 40.0), word(30.0, 4.0, 40.0)], 100.0, 50.0).len(), 1);
        // (a window lies over the first)
        assert!(collisions(&[word(0.0, 0.0, 40.0), Drawn::Cover(graphene::Rect::new(20.0, 0.0, 80.0, 50.0)), word(30.0, 4.0, 40.0)], 100.0, 50.0).is_empty());
        assert_eq!(collisions(&[word(70.0, 0.0, 40.0)], 100.0, 50.0).len(), 1);
    }
}
