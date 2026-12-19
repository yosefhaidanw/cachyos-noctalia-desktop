//! Automatic changes, run by the resident instance: a new wallpaper and/or desktop layout every N
//! minutes, at login, after waking from sleep, or when the screen locks (see settings::Auto).
//! Timer = a 30 s check against the time of the last change, so it survives suspend and restarts.
//! Wake = logind PrepareForSleep(false) on the system bus; lock = org.freedesktop.ScreenSaver
//! ActiveChanged(true) on the session bus (KDE's screen locker).
use crate::{app, layouts, noctalia, settings, transition};
use gtk::{gio, glib};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
enum Why {
    Login,
    Wake,
    Lock,
}

fn wanted(a: &settings::Auto, why: Why) -> bool {
    match why {
        Why::Login => a.on_login,
        Why::Wake => a.on_wake,
        Why::Lock => a.on_lock,
    }
}

pub fn change_wallpaper(application: &gtk::Application) {
    let application = application.clone();
    glib::spawn_future_local(async move {
        match gio::spawn_blocking(|| app::random_wallpaper(true)).await {
            Ok(Ok(p)) => transition::play(&application, p, || {}),
            Ok(Err(e)) => eprintln!("andalus-studio: auto wallpaper: {e}"),
            Err(_) => {}
        }
    });
}

pub fn change_layout() {
    settings::touch("layout");
    std::thread::spawn(|| {
        let Ok(doc) = layouts::load() else { return };
        let cur = layouts::current();
        let pool: Vec<_> = doc.layouts.iter().filter(|l| l.id != cur).collect();
        if pool.is_empty() {
            return;
        }
        let l = pool[glib::random_int_range(0, pool.len() as i32) as usize];
        if let Err(e) = layouts::apply(&doc, l) {
            noctalia::notify("dialog-error", "Layout failed", &e);
        }
    });
}

fn run(app: &gtk::Application, why: Why) {
    let s = settings::load();
    if wanted(&s.wall, why) {
        change_wallpaper(app);
    }
    if wanted(&s.layout, why) {
        change_layout();
    }
}

/// Start the timers and listeners (once, in the resident instance).
pub fn start(app: &gtk::Application, at_login: bool) {
    settings::migrate_slideshow();
    if at_login {
        let a = app.clone();
        glib::timeout_add_local_once(Duration::from_secs(4), move || run(&a, Why::Login));
    }
    // interval timer
    let a = app.clone();
    glib::timeout_add_local(Duration::from_secs(30), move || {
        let s = settings::load();
        if s.wall.every_min > 0 && settings::since("wall") >= s.wall.every_min as u64 * 60 && !transition::locked() {
            change_wallpaper(&a);
        }
        if s.layout.every_min > 0 && settings::since("layout") >= s.layout.every_min as u64 * 60 {
            change_layout();
        }
        glib::ControlFlow::Continue
    });
    // debounce: suspend usually also locks; do one change per event burst
    let last = Rc::new(Cell::new(0u64));
    let fire = {
        let a = app.clone();
        let last = last.clone();
        move |why: Why| {
            let now = settings::now();
            if now.saturating_sub(last.get()) < 10 {
                return;
            }
            last.set(now);
            run(&a, why);
        }
    };
    if let Ok(sys) = gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>) {
        let f = fire.clone();
        #[allow(deprecated)]
        let id = sys.signal_subscribe(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, params| {
                if let Some((false,)) = params.get::<(bool,)>() {
                    let f = f.clone();
                    // give the session a moment to come back
                    glib::timeout_add_local_once(Duration::from_secs(2), move || f(Why::Wake));
                }
            },
        );
        std::mem::forget((sys, id));
    }
    if let Ok(ses) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        let f = fire.clone();
        #[allow(deprecated)]
        let id = ses.signal_subscribe(
            None,
            Some("org.freedesktop.ScreenSaver"),
            Some("ActiveChanged"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, params| {
                if let Some((true,)) = params.get::<(bool,)>() {
                    f(Why::Lock);
                }
            },
        );
        std::mem::forget((ses, id));
    }
}
