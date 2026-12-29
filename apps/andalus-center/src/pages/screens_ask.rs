//! A change of the screens and the question after it: "Keep it?" stands on every screen that is on
//! and counts down. Keeping needs a press; the key that is ready (Enter), Esc, closing and silence all
//! go back. The way back does not depend on this window (`andalus_core::screenguard`).
use crate::engine;
use crate::i18n::{tr, trn};
use crate::studio::Studio;
use crate::widgets::label;
use adw::prelude::*;
use andalus_core::screenguard::{self as guard, Stop, Trial};
use andalus_core::screens::{self, Setup};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub struct Job {
    pub after: Setup,
    /// the run of the History it takes back
    pub undoes: Option<String>,
    /// the game setup: remember how it was before (true), or it ends (false)
    pub game: Option<bool>,
}

/// Try `job.after`, ask, keep or go back; `done` when it is over, whatever became of it.
pub fn run(st: &Rc<Studio>, job: Job, done: impl FnOnce(&Rc<Studio>) + 'static) {
    let st2 = st.clone();
    st.spawn(async move {
        let st = st2;
        let (after, undoes) = (job.after.clone(), job.undoes.clone());
        let began = engine::bg(move || {
            let t = guard::begin(&after, undoes.as_deref())?;
            // (the connector of the main screen: its window gets the keyboard)
            let main = screens::read().ok().and_then(|l| l.main().map(|m| m.name.clone()));
            Ok((t, main))
        })
        .await;
        let (trial, main) = match began {
            Ok(x) => x,
            Err(e) => {
                st.toast(&stop_words(&e));
                return done(&st);
            }
        };
        let keep = ask(&st, &trial, main).await;
        let text = if keep {
            let game = job.game;
            let r = engine::bg(move || {
                let r = guard::keep(&trial);
                if let (Ok(_), Some(on), Ok(l)) = (&r, game, screens::read()) {
                    let _ = screens::keep_before_game(&l, on.then_some(&trial.before));
                }
                r
            })
            .await;
            match r {
                Ok(Ok(())) if job.undoes.is_some() => tr("scr.undone").to_string(),
                Ok(Ok(())) => tr("scr.kept").to_string(),
                Ok(Err(_)) => tr("scr.kept_no_history").to_string(),
                Err(e) => stop_words(&e),
            }
        } else {
            match engine::bg(guard::go_back).await {
                Ok(()) | Err(Stop::TooLate) => tr("scr.back_now").to_string(),
                Err(e) => stop_words(&e),
            }
        };
        st.toast(&text);
        done(&st);
    });
}

/// Why nothing was changed, or not for good. (The reason in detail goes to the log.)
pub(super) fn stop_words(e: &Stop) -> String {
    let (key, why) = match e {
        Stop::Refused(w) => ("scr.refused", w.as_str()),
        Stop::Back(w) => ("scr.not_taken", w.as_str()),
        Stop::Stuck(w) => ("scr.stuck", w.as_str()),
        Stop::TooLate => ("scr.too_late", ""),
    };
    if !why.is_empty() {
        eprintln!("andalus-center: screens: {why}");
    }
    tr(key).to_string()
}

struct Question {
    app: adw::Application,
    windows: RefCell<Vec<gtk::Window>>,
    counts: RefCell<Vec<gtk::Label>>,
    until: Instant,
    /// the connector of the main screen
    main: Option<String>,
    answer: async_channel::Sender<bool>,
    over: Cell<bool>,
}

impl Question {
    fn left(&self) -> u32 {
        self.until.saturating_duration_since(Instant::now()).as_secs_f64().ceil() as u32
    }

    fn say(&self, keep: bool) {
        if !self.over.replace(true) {
            let _ = self.answer.try_send(keep);
        }
    }

    fn count(&self) {
        let n = self.left();
        for l in self.counts.borrow().iter() {
            l.set_label(&trn("scr.ask_left", n as usize, &[]));
        }
        if n == 0 {
            self.say(false);
        }
    }

    /// One window on each screen there is now; the main one's comes last and has the keyboard.
    fn open(self: &Rc<Self>) {
        let old = self.windows.take();
        self.counts.borrow_mut().clear();
        let Some(d) = gdk::Display::default() else { return };
        let list = d.monitors();
        let mut all: Vec<gdk::Monitor> = (0..list.n_items()).filter_map(|i| list.item(i).and_downcast()).collect();
        all.sort_by_key(|m| self.main.is_some() && m.connector().map(String::from) == self.main);
        for m in all {
            let w = self.window();
            w.fullscreen_on_monitor(&m);
            w.present();
            self.windows.borrow_mut().push(w);
        }
        // (only now: there is always one that asks)
        old.iter().for_each(gtk::Window::destroy);
        self.count();
    }

    fn window(self: &Rc<Self>) -> gtk::Window {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("ask-box");
        b.set_halign(gtk::Align::Center);
        b.set_valign(gtk::Align::Center);
        let t = label(tr("scr.ask"), &["ask-title"]);
        t.set_accessible_role(gtk::AccessibleRole::Heading);
        b.append(&t);
        let n = label("", &["ask-sub"]);
        n.set_width_chars(34);
        n.set_max_width_chars(46);
        b.append(&n);
        self.counts.borrow_mut().push(n);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, crate::theme::rem(1.0));
        row.set_homogeneous(true);
        let (back, keep) = (gtk::Button::with_label(tr("scr.ask_back")), gtk::Button::with_label(tr("scr.ask_keep")));
        back.add_css_class("basket-go");
        keep.add_css_class("ledge");
        for (x, yes) in [(&back, false), (&keep, true)] {
            let q = Rc::downgrade(self);
            x.connect_clicked(move |_| {
                if let Some(q) = q.upgrade() {
                    q.say(yes);
                }
            });
            row.append(x);
        }
        b.append(&row);
        let w = gtk::Window::builder().application(&self.app).decorated(false).title(tr("scr.ask")).child(&b).default_widget(&back).build();
        w.add_css_class("ask-win");
        gtk::prelude::GtkWindowExt::set_focus(&w, Some(&back));
        let q = Rc::downgrade(self);
        w.connect_close_request(move |_| {
            if let Some(q) = q.upgrade() {
                q.say(false);
            }
            glib::Propagation::Stop
        });
        let keys = gtk::EventControllerKey::new();
        let q = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, k, _, _| {
            if let (gdk::Key::Escape, Some(q)) = (k, q.upgrade()) {
                q.say(false);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        w.add_controller(keys);
        w
    }
}

/// Ask on every screen; true: keep.
async fn ask(st: &Rc<Studio>, t: &Trial, main: Option<String>) -> bool {
    let secs = t.ask();
    if secs < 3 {
        // (the change took so long that the timer is about to go back: no time to read a question)
        return false;
    }
    // the windows need the new screens: GTK hears of them a moment after KDE is done
    glib::timeout_future(Duration::from_millis(400)).await;
    let (answer, heard) = async_channel::bounded(1);
    let q = Rc::new(Question {
        app: st.app.clone(),
        windows: RefCell::default(),
        counts: RefCell::default(),
        until: Instant::now() + Duration::from_secs(secs.into()),
        main,
        answer,
        over: Cell::new(false),
    });
    q.open();
    // a screen comes or goes meanwhile: the question stands on those that are there then
    let monitors = gdk::Display::default().map(|d| d.monitors());
    let hears = monitors.as_ref().map(|m| {
        let q = Rc::downgrade(&q);
        m.connect_items_changed(move |_, _, _, _| {
            let q = q.clone();
            // (a screen that has just come has no size yet)
            glib::timeout_add_local_once(Duration::from_millis(150), move || {
                if let Some(q) = q.upgrade().filter(|q| !q.over.get()) {
                    q.open();
                }
            });
        })
    });
    let q2 = Rc::downgrade(&q);
    glib::timeout_add_local(Duration::from_millis(200), move || match q2.upgrade().filter(|q| !q.over.get()) {
        Some(q) => {
            q.count();
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
    if let Ok(p) = std::env::var("ANDALUS_CENTER_ASK_SHOT") {
        let q = Rc::downgrade(&q);
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let Some(q) = q.upgrade() else { return };
            eprintln!("ask: {} windows", q.windows.borrow().len());
            let w = q.windows.borrow().last().cloned();
            if let Some(Err(e)) = w.map(|w| crate::shot::capture(w.upcast_ref(), &p)) {
                eprintln!("andalus-center: screenshot: {e}");
            }
        });
    }
    let keep = heard.recv().await.unwrap_or(false);
    q.over.set(true);
    if let (Some(m), Some(h)) = (monitors, hears) {
        m.disconnect(h);
    }
    q.windows.take().iter().for_each(gtk::Window::destroy);
    keep
}
