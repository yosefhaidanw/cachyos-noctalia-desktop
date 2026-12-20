//! Automatic changes, run by the resident instance: a new wallpaper and/or desktop layout every N
//! minutes, at login, after waking from sleep, or after the screen was locked (settings::Auto).
//! Timer = a 30 s check against the time of the last change, so it survives suspend and restarts.
//! Wake = logind PrepareForSleep(false) on the system bus; lock = org.freedesktop.ScreenSaver
//! ActiveChanged on the session bus (KDE's screen locker). Lock and wake changes are made when
//! the screen is unlocked, so the transition is seen; a suspend that also locks changes once.
use crate::{app, layouts, settings, transition};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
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
            Ok(Err(e)) => eprintln!("andalus-desktop: auto wallpaper: {e}"),
            Err(_) => {}
        }
    });
}

pub fn change_layout() {
    if !crate::noctalia::available() {
        return; // layouts are Noctalia desktop widgets
    }
    settings::touch("layout");
    let Ok(doc) = layouts::load() else { return };
    let cur = layouts::current();
    let pool: Vec<_> = doc.layouts.iter().filter(|l| l.id != cur).collect();
    if pool.is_empty() {
        return;
    }
    let l = pool[glib::random_int_range(0, pool.len() as i32) as usize];
    layouts::apply_async(l.id.clone());
}

/// Run the changes wanted for any of `whys` (each kind at most once).
fn run(app: &gtk::Application, whys: &[Why]) {
    let s = settings::load();
    if whys.iter().any(|w| wanted(&s.wall, *w)) {
        change_wallpaper(app);
    }
    if whys.iter().any(|w| wanted(&s.layout, *w)) {
        change_layout();
    }
}

/// Start the timers and listeners (once, in the resident instance).
pub fn start(app: &gtk::Application, at_login: bool) {
    settings::migrate_slideshow();
    std::thread::spawn(settings::enable_service_once);
    if at_login {
        let a = app.clone();
        glib::timeout_add_local_once(Duration::from_secs(4), move || run(&a, &[Why::Login]));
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
    // Lock and wake are remembered and run at unlock. Without a lock (wake with lock-on-resume
    // off) they run at once. Events within 10 s (monotonic clock: suspend time does not count)
    // are one burst.
    let pending: Rc<RefCell<Vec<Why>>> = Rc::default();
    let last = Rc::new(Cell::new(i64::MIN / 2));
    let fire = {
        let a = app.clone();
        let last = last.clone();
        move |whys: Vec<Why>| {
            let now = glib::monotonic_time();
            if whys.is_empty() || now - last.get() < 10_000_000 {
                return;
            }
            last.set(now);
            run(&a, &whys);
        }
    };
    if let Ok(sys) = gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>) {
        let (f, pend) = (fire.clone(), pending.clone());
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
                    let (f, pend) = (f.clone(), pend.clone());
                    // give the session (and the locker) a moment to come back
                    glib::timeout_add_local_once(Duration::from_secs(2), move || {
                        if transition::locked() {
                            pend.borrow_mut().push(Why::Wake);
                        } else {
                            f(vec![Why::Wake]);
                        }
                    });
                }
            },
        );
        std::mem::forget((sys, id));
    }
    if let Ok(ses) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        let (f, pend) = (fire.clone(), pending.clone());
        #[allow(deprecated)]
        let id = ses.signal_subscribe(
            None,
            Some("org.freedesktop.ScreenSaver"),
            Some("ActiveChanged"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, params| match params.get::<(bool,)>() {
                Some((true,)) => pend.borrow_mut().push(Why::Lock),
                Some((false,)) => {
                    let whys = std::mem::take(&mut *pend.borrow_mut());
                    let f = f.clone();
                    // let the unlock animation finish first
                    glib::timeout_add_local_once(Duration::from_millis(700), move || f(whys));
                }
                _ => {}
            },
        );
        std::mem::forget((ses, id));
    }
}
