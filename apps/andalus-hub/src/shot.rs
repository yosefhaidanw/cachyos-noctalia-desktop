//! `--screenshot <file>`: render the window itself to a PNG once nothing is loading, then quit.
//! Only the app's own window is captured (no screen grab).
use crate::studio::Studio;
use gtk::{gdk, glib, graphene, prelude::*};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The page's scrolled window: the one with the most content.
fn page_scroller(w: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
    let mut best: Option<gtk::ScrolledWindow> = None;
    let mut todo = vec![w.clone()];
    while let Some(x) = todo.pop() {
        if let Some(sw) = x.downcast_ref::<gtk::ScrolledWindow>() {
            if x.is_mapped() && best.as_ref().is_none_or(|b| b.vadjustment().upper() < sw.vadjustment().upper()) {
                best = Some(sw.clone());
            }
        }
        let mut c = x.first_child();
        while let Some(ch) = c {
            c = ch.next_sibling();
            todo.push(ch);
        }
    }
    best
}

/// `ANDALUS_HUB_SHOT_SCROLL=<pixels>|end`: scroll the page before the screenshot (to see what is
/// below the fold).
fn scroll_wanted() -> Option<f64> {
    let v = std::env::var("ANDALUS_HUB_SHOT_SCROLL").ok()?;
    if v == "end" { Some(f64::MAX) } else { v.parse().ok() }
}

pub fn when_idle(st: &Rc<Studio>, path: String) {
    let start = Instant::now();
    let idle_since = std::cell::Cell::new(None::<Instant>);
    let mut scroll = scroll_wanted();
    let st = st.clone();
    // the real pointer may rest over the window while it is shown: no hover states in the picture
    st.win.set_can_target(false);
    glib::timeout_add_local(Duration::from_millis(200), move || {
        let now = Instant::now();
        if st.is_busy() {
            idle_since.set(None);
        } else if idle_since.get().is_none() {
            idle_since.set(Some(now));
        }
        let settled = idle_since.get().is_some_and(|t| now.duration_since(t) > Duration::from_millis(1200));
        if settled && start.elapsed() > Duration::from_millis(1500) {
            if let Some(px) = scroll.take() {
                if let Some(sw) = page_scroller(st.win.upcast_ref()) {
                    let a = sw.vadjustment();
                    a.set_value(px.min(a.upper() - a.page_size()));
                }
                idle_since.set(None);
                return glib::ControlFlow::Continue;
            }
        }
        if (settled && start.elapsed() > Duration::from_millis(1500)) || start.elapsed() > Duration::from_secs(120) {
            match capture(st.win.upcast_ref(), &path) {
                Ok(()) => println!("{path}"),
                Err(e) => eprintln!("andalus-hub: screenshot: {e}"),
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
