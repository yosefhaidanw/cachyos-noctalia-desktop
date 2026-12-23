//! `--screenshot <file>`: render the window itself to a PNG once nothing is loading, then quit.
//! Only the app's own window is captured (no screen grab). `ANDALUS_CENTER_SHOT_AT=<ms>` takes it
//! at that moment instead, busy or not (the Apply page mid-run); `ANDALUS_CENTER_SHOT_SCROLL=<px>`
//! scrolls the page down that far first (to look at the lower part of a long page);
//! `ANDALUS_CENTER_SHOT_MAXIMIZE=<ms>[,<ms>]` maximizes the window at the first moment and restores
//! it at the second (the pages must follow a window that changes its size while they are open).
//! `ANDALUS_CENTER_SHOT_CHECK=1` says for the page in the picture what lies on top of something else,
//! reaches out of the window or is cut off (stderr, one line each: "layout: …").
use crate::studio::Studio;
use gtk::{gdk, glib, graphene, prelude::*};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub fn when_idle(st: &Rc<Studio>, path: String) {
    let start = Instant::now();
    let idle_since = std::cell::Cell::new(None::<Instant>);
    let scrolled = std::cell::Cell::new(false);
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
        if due && scroll.is_some() && !scrolled.get() {
            scrolled.set(true);
            scroll_all(st.win.upcast_ref(), scroll.unwrap_or(0.0));
            return glib::ControlFlow::Continue;
        }
        if due && std::env::var_os("ANDALUS_CENTER_SHOT_CHECK").is_some() {
            for l in layout(st.win.upcast_ref()) {
                eprintln!("layout: {l}");
            }
        }
        if due {
            match capture(st.win.upcast_ref(), &path) {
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

pub fn capture(w: &gtk::Widget, path: &str) -> Result<(), String> {
    let (width, height) = (w.width(), w.height());
    if width <= 0 || height <= 0 {
        return Err("the window has no size yet".into());
    }
    let paintable = gtk::WidgetPaintable::new(Some(w));
    let snap = gtk::Snapshot::new();
    paintable.snapshot(&snap, width as f64, height as f64);
    let node = snap.to_node().ok_or("nothing was drawn")?;
    let native = w.native().ok_or("no native surface")?;
    let renderer = native.renderer().ok_or("no renderer")?;
    let tex: gdk::Texture = renderer.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, width as f32, height as f32)));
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
    }
    if w.is::<gtk::Viewport>() || w.is::<gtk::Stack>() {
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
    out
}
