//! `--screenshot <file>`: render the window itself to a PNG once nothing is loading, then quit.
//! Only the app's own window is captured (no screen grab). `ANDALUS_CENTER_SHOT_AT=<ms>` takes it
//! at that moment instead, busy or not (the Apply page mid-run); `ANDALUS_CENTER_SHOT_SCROLL=<px>`
//! scrolls the page down that far first (to look at the lower part of a long page);
//! `ANDALUS_CENTER_SHOT_MAXIMIZE=<ms>[,<ms>]` maximizes the window at the first moment and restores
//! it at the second (the pages must follow a window that changes its size while they are open).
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
