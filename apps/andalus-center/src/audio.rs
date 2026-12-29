//! The sound as it is now, for every page that shows or sets it: one [`Ear`] that listens while a
//! page is there, and the outputs to choose from ([`outputs_room`]).
use crate::glance;
use crate::i18n::tr;
use crate::kit::{radio_rows, small_button, Choice, Row, Sign};
use crate::studio::Studio;
use adw::prelude::*;
use andalus_core::audio::{self as core, Audio, Device, Fault, Mix, Place, Set, Unused, Watch};
use gtk::glib;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Changes come in bunches: they are read once.
const BUNCH: Duration = Duration::from_millis(40);
/// How long a sound card gets until its other socket is there.
const CARD: Duration = Duration::from_secs(3);

type Hears = Rc<dyn Fn(&Result<Audio, Fault>)>;
type Heard = (glib::WeakRef<gtk::Widget>, Hears);

pub struct Ear {
    now: RefCell<Option<Result<Audio, Fault>>>,
    /// how the channels of each device stood to each other when it was last loud enough to tell
    mixes: RefCell<HashMap<String, Mix>>,
    heard: RefCell<Vec<Heard>>,
    news: async_channel::Sender<News>,
    st: Weak<Studio>,
}

enum News {
    Changed,
    /// something that was set was not taken
    Refused,
}

thread_local! {
    static EAR: RefCell<Weak<Ear>> = const { RefCell::new(Weak::new()) };
}

/// The one that listens. It stops when the last page lets go of it.
pub fn ear(st: &Rc<Studio>) -> Rc<Ear> {
    if let Some(e) = EAR.with_borrow(|e| e.upgrade()) {
        return e;
    }
    let (news, hear) = async_channel::unbounded();
    let e = Rc::new(Ear { now: RefCell::default(), mixes: RefCell::default(), heard: RefCell::default(), news, st: Rc::downgrade(st) });
    EAR.with_borrow_mut(|x| *x = Rc::downgrade(&e));
    let w = Rc::downgrade(&e);
    // (the first answer counts as work of the window: a picture waits for it)
    let first = async_channel::bounded::<()>(1);
    st.spawn(async move {
        let _ = first.1.recv().await;
    });
    glib::spawn_future_local(async move {
        let mut watch: Option<Watch> = None;
        let mut first = Some(first.0);
        loop {
            let mut refused = false;
            while let Ok(n) = hear.try_recv() {
                refused |= matches!(n, News::Refused);
            }
            if watch.as_mut().is_none_or(|w| w.ended()) {
                let tell = match w.upgrade() {
                    Some(e) => e.news.clone(),
                    None => return,
                };
                watch = Watch::start(move || {
                    let _ = tell.send_blocking(News::Changed);
                });
            }
            let now = crate::engine::bg(core::read).await;
            let Some(e) = w.upgrade() else { return };
            let gone = now == Err(Fault::Silent);
            e.take(now);
            first.take();
            if refused {
                if let Some(st) = e.st.upgrade() {
                    st.toast(tr("so.refused"));
                }
            }
            drop(e);
            if gone {
                // it may come back
                glib::timeout_future(Duration::from_secs(2)).await;
                continue;
            }
            match hear.recv().await {
                Ok(News::Refused) => {
                    if let Some(e) = w.upgrade() {
                        let _ = e.news.try_send(News::Refused);
                    }
                }
                Ok(News::Changed) => {}
                Err(_) => return,
            }
            glib::timeout_future(BUNCH).await;
        }
    });
    e
}

impl Ear {
    fn take(&self, now: Result<Audio, Fault>) {
        if let Ok(a) = &now {
            let mut m = self.mixes.borrow_mut();
            for d in a.outputs.iter().chain(&a.inputs) {
                let new = Mix::of(&d.volume, m.get(&d.id));
                m.insert(d.id.clone(), new);
            }
        }
        // (told also when nothing changed: a control that was refused goes back)
        self.now.replace(Some(now));
        self.heard.borrow_mut().retain(|h| h.0.upgrade().is_some());
        let all: Vec<_> = self.heard.borrow().iter().map(|h| h.1.clone()).collect();
        let now = self.now.borrow().clone();
        if let Some(n) = now {
            all.iter().for_each(|f| f(&n));
        }
    }

    /// Hear how it is now, and whenever it changed, while `w` lives. The widget holds the ear; `f`
    /// must not.
    pub fn follow(self: &Rc<Self>, w: &impl IsA<gtk::Widget>, f: impl Fn(&Result<Audio, Fault>) + 'static) {
        let f: Hears = Rc::new(f);
        let me = self.clone();
        w.connect_destroy(move |_| {
            let _held = &me;
        });
        self.heard.borrow_mut().push((w.upcast_ref::<gtk::Widget>().downgrade(), f.clone()));
        let now = self.now.borrow().clone();
        if let Some(n) = now {
            f(&n);
        }
    }

    pub fn audio(&self) -> Option<Audio> {
        self.now.borrow().as_ref().and_then(|r| r.clone().ok())
    }

    pub fn set(&self, s: Set) {
        let tell = self.news.clone();
        core::set(s, move |ok| {
            let _ = tell.send_blocking(if ok { News::Changed } else { News::Refused });
        });
    }

    pub fn mix(&self, id: &str) -> Mix {
        self.mixes.borrow().get(id).cloned().unwrap_or_default()
    }

    /// How loud a device is to be, its balance kept.
    pub fn loud(&self, mic: bool, id: &str, level: f64) {
        self.set(Set::Loud { mic, id: id.into(), level, mix: self.mix(id) });
    }

    /// Another balance at the loudness it has.
    pub fn balance(&self, d: &Device, b: f64) {
        let mix = self.mix(&d.id).balanced(b);
        self.mixes.borrow_mut().insert(d.id.clone(), mix.clone());
        self.set(Set::Loud { mic: false, id: d.id.clone(), level: d.volume.level(), mix });
    }

    /// Use a socket whose card uses another one; where nothing comes of it, the card gets back what it had.
    async fn switch_on(self: Rc<Self>, u: Unused) -> bool {
        let before: Vec<String> = self.audio().map(|a| a.outputs.into_iter().map(|d| d.id).collect()).unwrap_or_default();
        self.set(Set::Card { card: u.card.clone(), profile: u.profile });
        for _ in 0..CARD.as_millis() / 100 {
            glib::timeout_future(Duration::from_millis(100)).await;
            let new = self.audio().and_then(|a| a.outputs.into_iter().find(|d| d.there && !before.contains(&d.id)));
            if let Some(d) = new {
                self.set(Set::Use { mic: false, id: d.id });
                return true;
            }
        }
        self.set(Set::Card { card: u.card, profile: u.before });
        false
    }
}

// ------------------------------------------------------------------------------------- the devices to choose from

/// What stands under a device's name: how it is connected, or why nothing would be heard.
fn under(d: &Device, twin: bool) -> String {
    if !d.there {
        return tr("so.unplugged").into();
    }
    let how = match d.place {
        Place::Usb => "USB",
        Place::Bluetooth => tr("so.w_bluetooth"),
        _ if d.name.is_empty() => "",
        p => glance::place(p),
    };
    // (two that look alike: the driver's words tell them apart)
    if twin { [how, &crate::widgets::ltr(&d.driver)].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" · ") } else { how.into() }
}

/// The devices of one side as radio rows, which follow what is plugged in. A press uses it.
pub fn devices(st: &Rc<Studio>, mic: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let ear = ear(st);
    type Listed = Vec<(String, String, String)>;
    let last: RefCell<(Listed, Option<Rc<Choice>>)> = RefCell::default();
    let (w, e) = (b.downgrade(), Rc::downgrade(&ear));
    ear.follow(&b, move |a| {
        let (Some(b), Ok(a)) = (w.upgrade(), a) else { return };
        let (list, now) = if mic { (&a.inputs, &a.input) } else { (&a.outputs, &a.output) };
        let twins = core::twins(list);
        let rows: Listed = list.iter().map(|d| (d.id.clone(), glance::sound_name(d), under(d, twins.contains(d.id.as_str())))).collect();
        let mut last = last.borrow_mut();
        if last.0 != rows || last.1.is_none() {
            // (another set of devices: the keyboard stays with the list)
            let held = b.focus_child().is_some();
            crate::widgets::clear(&b);
            let v: Vec<(&str, &str, &str)> = rows.iter().map(|r| (r.0.as_str(), r.1.as_str(), r.2.as_str())).collect();
            let c = Rc::new(radio_rows(tr(if mic { "so.mic" } else { "so.outputs" }), &v, now));
            let e = e.clone();
            c.on_change(move |id| {
                if let Some(e) = e.upgrade() {
                    e.set(Set::Use { mic, id: id.into() });
                }
            });
            b.append(c.widget());
            few(&b, c.widget().upcast_ref(), rows.iter().position(|r| r.0 == *now));
            if held {
                crate::tab::step(b.upcast_ref(), gtk::DirectionType::TabForward);
            }
            *last = (rows, Some(c));
        }
        if let Some(c) = &last.1 {
            c.set(now);
        }
    });
    b
}

/// Of a long list the first ones, and the one in use; the others after a press.
fn few(b: &gtk::Box, list: &gtk::Widget, now: Option<usize>) {
    const SHOWN: usize = 5;
    let rest: Vec<gtk::Widget> = std::iter::successors(list.first_child(), |c| c.next_sibling()).filter(|c| c.is_visible()).enumerate().filter(|(i, _)| *i >= SHOWN && Some(*i) != now).map(|(_, c)| c).collect();
    // (one more row is no longer than the button)
    if rest.len() < 2 {
        return;
    }
    rest.iter().for_each(|c| c.set_visible(false));
    let more = crate::kit::quiet_button(&crate::i18n::trn("so.n_more", rest.len(), &[]));
    more.set_halign(gtk::Align::Start);
    b.append(&more);
    let rest: Vec<_> = rest.iter().map(|c| c.downgrade()).collect();
    more.connect_clicked(move |m| {
        let v: Vec<_> = rest.iter().filter_map(|c| c.upgrade()).collect();
        v.iter().for_each(|c| c.set_visible(true));
        // (the keyboard goes on with the first of them)
        if let Some(c) = v.first() {
            crate::tab::step(c.upcast_ref(), gtk::DirectionType::TabForward);
        }
        m.set_visible(false);
    });
}

/// The outputs, and the sockets that have something in them but are switched off.
pub fn outputs_room(st: &Rc<Studio>) -> gtk::Widget {
    let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
    all.append(&devices(st, false));
    all.append(&switched_off(st));
    all.upcast()
}

/// The sockets that have something in them but are switched off, each with its button.
pub fn switched_off(st: &Rc<Studio>) -> gtk::Box {
    let off = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let ear = ear(st);
    let last: RefCell<Vec<Unused>> = RefCell::default();
    let (w, e) = (off.downgrade(), Rc::downgrade(&ear));
    ear.follow(&off, move |a| {
        let (Some(b), Ok(a)) = (w.upgrade(), a) else { return };
        if *last.borrow() == a.unused {
            return;
        }
        last.replace(a.unused.clone());
        crate::widgets::clear(&b);
        for u in &a.unused {
            let name = if u.name.is_empty() { glance::place(u.place).to_string() } else { glance::own(&u.name) };
            let r = Row::new(Sign::None, &name, tr("so.switched_off"));
            let go = small_button(tr("so.switch_on"));
            go.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr("so.switch_on")))]);
            r.end_named(&go, None);
            let (e, u, row) = (e.clone(), u.clone(), r.downgrade());
            go.connect_clicked(move |_| {
                let (Some(e), Some(r)) = (e.upgrade(), row.upgrade()) else { return };
                r.busy(true);
                let (row, u) = (row.clone(), u.clone());
                glib::spawn_future_local(async move {
                    if !e.switch_on(u).await {
                        if let Some(r) = row.upgrade() {
                            r.busy(false);
                            r.what_is(tr("so.no_socket"), crate::kit::Level::Fail);
                        }
                    }
                });
            });
            b.append(&r);
        }
    });
    off
}

/// A Bluetooth headset plays its best sound, or (`best` false: the way back) the sound for calls.
/// Whether it does so now; false as well where there is no headset that knows both.
pub async fn headset_best(st: &Rc<Studio>, best: bool) -> bool {
    let e = ear(st);
    let mut asked = false;
    for _ in 0..CARD.as_millis() / 50 {
        let first = e.now.borrow().is_some();
        match e.audio().and_then(|a| a.headset().cloned()) {
            Some(h) if h.in_call != best => return true,
            Some(h) if !asked => {
                asked = true;
                e.set(Set::Card { card: h.card, profile: if best { h.best } else { h.calls } });
            }
            None if first => return false,
            _ => {}
        }
        glib::timeout_future(Duration::from_millis(50)).await;
    }
    false
}

/// Start the sound service again, and wait until it answers. The person's own service: no password.
pub async fn restart(st: &Rc<Studio>) -> bool {
    let e = ear(st);
    if !crate::engine::bg(core::restart).await {
        return false;
    }
    for _ in 0..80 {
        if e.audio().is_some() {
            return true;
        }
        glib::timeout_future(Duration::from_millis(100)).await;
    }
    false
}
