//! Automatic changes, run by the resident instance: a new wallpaper and/or desktop layout every N
//! minutes, at login, after waking from sleep, or after the screen was locked (settings::Auto).
//! Timer = armed for the time of the last change + the interval (re-armed when the settings
//! change, after waking, and at least every 5 min), so it survives suspend and restarts; none at
//! all while no interval is set.
//! Wake = logind PrepareForSleep(false) on the system bus; lock = org.freedesktop.ScreenSaver
//! ActiveChanged on the session bus (KDE's screen locker). Lock and wake changes are made when
//! the screen is unlocked, so the transition is seen; a suspend that also locks changes once.
use crate::noctalia::Change;
use crate::screens::{self, Scope};
use crate::{app, layouts, paths, settings, transition};
use gtk::prelude::*;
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

/// A new wallpaper: one for all screens, or one for each while they have pictures of their own.
pub fn change_wallpaper(application: &gtk::Application) {
    let application = application.clone();
    glib::spawn_future_local(async move {
        let picked = gio::spawn_blocking(|| {
            let l = screens::list();
            if !screens::load().wall.differs(&l) {
                return app::random_wallpaper(true).map(|p| Change::one(&p, &Scope::All));
            }
            let mut walls: Vec<(screens::Screen, std::path::PathBuf)> = vec![];
            for s in l {
                // (another one than its neighbours', where there are enough)
                let mut p = app::random_wallpaper(true)?;
                for _ in 0..4 {
                    if !walls.iter().any(|w| w.1 == p) {
                        break;
                    }
                    p = app::random_wallpaper(true)?;
                }
                walls.push((s, p));
            }
            Ok(Change { walls, scope: None })
        });
        match picked.await {
            Ok(Ok(c)) => transition::play(&application, c, None, || {}),
            Ok(Err(e)) => eprintln!("andalus-desktop: auto wallpaper: {e}"),
            Err(_) => {}
        }
    });
}

/// Another layout: for all screens, or for each while they have layouts of their own.
pub fn change_layout() {
    std::thread::spawn(|| {
        if !crate::noctalia::available() {
            return; // layouts are Noctalia desktop widgets
        }
        settings::touch("layout");
        let Ok(doc) = layouts::load() else { return };
        let (l, st, cur) = (screens::list(), screens::load(), layouts::current());
        let other = |cur: &str| {
            let pool: Vec<_> = doc.layouts.iter().filter(|l| l.id != cur && !(l.id == crate::page::ID && crate::page::load().is_ok_and(|p| p.is_empty()))).collect();
            (!pool.is_empty()).then(|| pool[glib::random_int_range(0, pool.len() as i32) as usize].id.clone())
        };
        if !st.layout.differs(&l) {
            if let Some(id) = other(&cur) {
                layouts::apply_async(id, Scope::All);
            }
            return;
        }
        for s in &l {
            if let Some(id) = other(&layouts::shown_on(&st, s, &cur)) {
                layouts::apply_async(id, Scope::One(s.id.clone()));
            }
        }
    });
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

thread_local! {
    static TIMER: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
}

/// Seconds until an interval change is due (0: due now; None: no interval set).
fn due_in(s: &settings::Settings) -> Option<u64> {
    let left = |every: u32, what: &str| (every > 0).then(|| (every as u64 * 60).saturating_sub(settings::since(what)));
    [left(s.wall.every_min, "wall"), left(s.layout.every_min, "layout")].into_iter().flatten().min()
}

/// The interval changes that are due (as the 30 s check did before).
fn tick(app: &gtk::Application) {
    let s = settings::load();
    if s.wall.every_min > 0 && settings::since("wall") >= s.wall.every_min as u64 * 60 && !transition::locked() {
        change_wallpaper(app);
    }
    if s.layout.every_min > 0 && settings::since("layout") >= s.layout.every_min as u64 * 60 {
        change_layout();
    }
}

/// (Re)arm the interval timer for the next due change.
fn arm(app: &gtk::Application) {
    if let Some(id) = TIMER.with(|t| t.borrow_mut().take()) {
        id.remove();
    }
    let Some(left) = due_in(&settings::load()) else { return };
    // still due (the screen is locked, or the change did not happen): look again in 30 s; at most
    // 5 min ahead, as the time of the last change is wall-clock time (clock changes, suspend)
    let secs = if left == 0 { 30 } else { left.min(300) as u32 };
    let a = app.clone();
    let id = glib::timeout_add_seconds_local_once(secs, move || {
        TIMER.with(|t| t.borrow_mut().take());
        tick(&a);
        arm(&a);
    });
    TIMER.with(|t| *t.borrow_mut() = Some(id));
}

/// Re-arm the timer when the settings file changes (written in place or replaced).
fn watch_settings(app: &gtk::Application) {
    let file = paths::settings_file();
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
    let name = file.file_name().map(|n| n.to_os_string());
    let Some(mon) = file.parent().and_then(|d| gio::File::for_path(d).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, None::<&gio::Cancellable>).ok()) else {
        // no file monitoring: check every 30 s instead
        let a = app.clone();
        glib::timeout_add_seconds_local(30, move || {
            arm(&a);
            glib::ControlFlow::Continue
        });
        return;
    };
    let a = app.clone();
    mon.connect_changed(move |_, f, other, _| {
        let ours = |f: Option<&gio::File>| f.and_then(|f| f.basename()).is_some_and(|b| Some(b.into_os_string()) == name);
        if ours(Some(f)) || ours(other) {
            arm(&a);
        }
    });
    std::mem::forget(mon);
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
    arm(app);
    watch_settings(app);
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
        let (f, pend, a) = (fire.clone(), pending.clone(), app.clone());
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
                    // the interval counts wall-clock time: the time asleep too
                    arm(&a);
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
