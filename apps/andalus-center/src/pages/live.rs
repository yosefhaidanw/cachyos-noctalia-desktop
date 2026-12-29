//! A page whose choices work at once: it shows what the person wants, carries it out off the window's
//! thread, one change after another, offers Undo, and shows what is really there after a failure.
use crate::i18n::{tr, trf, trn};
use crate::kit::{self, Sign};
use crate::studio::Studio;
use crate::widgets::ltr;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// A slider's change is carried out when it has been still for this long.
const STILL: Duration = Duration::from_millis(500);

/// The run of a change, if anything was changed; or why it did not work.
type Done = Result<Option<String>, String>;

/// What a change is called: the setting, and the whole sentence.
type Named = (String, String);

enum Do<T> {
    Set(T, Vec<Named>),
    Undo(String),
}

/// A change that waits until its slider has been still for a moment. It is carried out at once when
/// the slider goes out of sight (another page, a closed window): it must not be lost with it.
#[derive(Clone, Default)]
pub struct Soon(Rc<RefCell<Option<Waiting>>>);

struct Waiting {
    timer: glib::SourceId,
    /// it holds the page until it ran
    f: Box<dyn FnOnce()>,
}

impl Soon {
    pub fn new(slider: &impl IsA<gtk::Widget>) -> Soon {
        let s = Soon::default();
        let s2 = s.clone();
        slider.connect_unmap(move |_| s2.now());
        s
    }

    pub fn set(&self, f: impl FnOnce() + 'static) {
        let s = self.clone();
        let timer = glib::timeout_add_local_once(STILL, move || {
            if let Some(w) = s.0.take() {
                (w.f)();
            }
        });
        if let Some(old) = self.0.replace(Some(Waiting { timer, f: Box::new(f) })) {
            old.timer.remove();
        }
    }

    pub fn waits(&self) -> bool {
        self.0.borrow().is_some()
    }

    fn now(&self) {
        if let Some(w) = self.0.take() {
            w.timer.remove();
            (w.f)();
        }
    }
}

/// An Undo pressed after its page was left: what became of it is said all the same.
pub fn undo_away(st: &Rc<Studio>, run: String) {
    let (st2, open) = (st.clone(), st.app.hold());
    st.spawn(async move {
        let r = crate::engine::bg(move || andalus_core::keyboard::undo(&run)).await;
        st2.toast(&match r {
            Ok(true) => tr("kb.undone").to_string(),
            Ok(false) => tr("kb.undo_none").to_string(),
            Err(e) => trf("kb.failed", &[&ltr(&e)]),
        });
        drop(open);
    });
}

/// What goes wrong with the app's own files is said in the window, once.
pub fn say_troubles(st: &Rc<Studio>) {
    use crate::config::Trouble;
    let w = Rc::downgrade(st);
    crate::config::listen(move |t| {
        let Some(st) = w.upgrade().filter(|st| st.win.is_mapped()) else { return false };
        let home = |p: &std::path::Path| ltr(&p.strip_prefix(andalus_core::data::home()).map_or_else(|_| p.display().to_string(), |r| format!("~/{}", r.display())));
        match t {
            Trouble::Damaged(d) => {
                let setup = d.file.extension().is_some_and(|e| e == "toml");
                let text = match &d.kept {
                    Some(k) => trf(if setup { "fx.setup_broken_d" } else { "fx.broken_d" }, &[&home(&d.file), &home(k)]),
                    None => trf("fx.broken_there", &[&home(&d.file)]),
                };
                message(&st, tr(if setup { "fx.setup_broken" } else { "fx.broken" }), &text);
            }
            Trouble::NotSaved(why) => {
                let why = why.clone();
                st.toast_with(tr("fx.not_saved"), tr("fx.why"), move |st| message(st, tr("fx.not_saved"), &trf("fx.not_saved_d", &[&ltr(&why)])));
            }
        }
        true
    });
}

fn message(st: &Rc<Studio>, title: &str, text: &str) {
    let d = adw::AlertDialog::new(Some(title), Some(text));
    d.add_response("close", tr("common.close"));
    d.set_close_response("close");
    d.present(Some(&st.host));
}

type Again<T> = Box<dyn Fn(&T)>;

pub struct Live<T: Clone + PartialEq + Send + 'static> {
    pub st: Weak<Studio>,
    /// what the page shows, and what there is (they differ while a change is under way)
    pub want: RefCell<T>,
    pub has: RefCell<T>,
    again: RefCell<Vec<Again<T>>>,
    /// the page moves a control, not the person
    quiet: Cell<bool>,
    busy: Cell<bool>,
    next: RefCell<Vec<Do<T>>>,
    read: fn() -> Option<T>,
    /// (new, before)
    write: fn(&T, &T) -> Done,
    /// after each change, once it is carried out
    after: RefCell<Option<Box<dyn Fn()>>>,
    /// what the next change is called, in the strip with its Undo
    said: RefCell<Option<Named>>,
}

impl<T: Clone + PartialEq + Send + 'static> Live<T> {
    pub fn new(st: &Rc<Studio>, now: T, read: fn() -> Option<T>, write: fn(&T, &T) -> Done) -> Rc<Live<T>> {
        Rc::new(Live {
            st: Rc::downgrade(st),
            want: RefCell::new(now.clone()),
            has: RefCell::new(now),
            again: RefCell::default(),
            quiet: Cell::new(false),
            busy: Cell::new(false),
            next: RefCell::default(),
            read,
            write,
            after: RefCell::default(),
            said: RefCell::default(),
        })
    }

    pub fn remember(&self, f: impl Fn(&T) + 'static) {
        self.again.borrow_mut().push(Box::new(f));
    }

    /// The next change is called this.
    pub fn say_next(&self, s: String) {
        self.said.replace(Some((s.clone(), s)));
    }

    /// The next change is of the setting `name`; `s` says to what.
    pub fn say_of(&self, name: &str, s: String) {
        self.said.replace(Some((name.into(), s)));
    }

    pub fn afterwards(&self, f: impl Fn() + 'static) {
        self.after.replace(Some(Box::new(f)));
    }

    /// The controls are taken away (another part of the page opens).
    pub fn forget(&self) {
        self.again.borrow_mut().clear();
    }

    /// Show the state in every control.
    pub fn sync(&self) {
        self.quiet.set(true);
        let now = self.want.borrow().clone();
        for f in self.again.borrow().iter() {
            f(&now);
        }
        self.quiet.set(false);
    }

    fn sync_soon(self: &Rc<Self>) {
        // (not from inside the control's own signal)
        let w = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(p) = w.upgrade() {
                p.sync();
            }
        });
    }

    pub fn change(self: &Rc<Self>, f: impl FnOnce(&mut T)) {
        let said = self.said.take();
        if self.quiet.get() {
            return;
        }
        let new = {
            let mut k = self.want.borrow_mut();
            let was = k.clone();
            f(&mut k);
            if *k == was {
                return;
            }
            k.clone()
        };
        self.ask(Do::Set(new, said.into_iter().collect()));
        self.sync_soon();
    }

    fn ask(self: &Rc<Self>, mut d: Do<T>) {
        let Some(st) = self.st.upgrade() else { return };
        // (a run of the engine is one at a time)
        if st.running.get() {
            st.toast(tr("toast.busy"));
            self.want.replace(self.has.borrow().clone());
            self.sync_soon();
            return;
        }
        {
            // only the newest wish counts; an Undo takes the wishes before it with it
            let mut n = self.next.borrow_mut();
            if let Do::Set(_, said) = &mut d {
                // (what it has in it of the one it replaces is taken back with it)
                let before = n.iter().filter_map(|x| if let Do::Set(_, s) = x { Some(s.clone()) } else { None }).flatten().collect();
                *said = both(before, std::mem::take(said));
            }
            n.retain(|x| matches!((x, &d), (Do::Undo(_), Do::Set(..))));
            n.push(d);
        }
        if self.busy.replace(true) {
            return;
        }
        // (the window may be closed meanwhile: the change is finished first)
        let (p, open) = (self.clone(), st.app.hold());
        st.spawn(async move {
            loop {
                let Some(d) = ({
                    let mut n = p.next.borrow_mut();
                    (!n.is_empty()).then(|| n.remove(0))
                }) else {
                    break;
                };
                p.carry_out(d).await;
            }
            p.busy.set(false);
            drop(open);
        });
    }

    async fn carry_out(self: &Rc<Self>, d: Do<T>) {
        let (was, read, write) = (self.has.borrow().clone(), self.read, self.write);
        let undo = matches!(d, Do::Undo(_));
        let said = if let Do::Set(_, s) = &d { s.clone() } else { vec![] };
        let (r, now) = crate::engine::bg(move || {
            let (r, new) = match d {
                Do::Set(new, _) => (write(&new, &was), Some(new)),
                Do::Undo(run) => (andalus_core::keyboard::undo(&run).map(|done| done.then_some(run)), None),
            };
            // what came back, or what is there after a failure
            let now = match new {
                Some(new) if r.is_ok() => Some(new),
                _ => read(),
            };
            (r, now)
        })
        .await;
        if let Some(now) = now {
            self.has.replace(now.clone());
            if !self.next.borrow().iter().any(|d| matches!(d, Do::Set(..))) {
                self.want.replace(now);
            }
        }
        self.sync();
        if let Some(f) = self.after.borrow().as_ref() {
            f();
        }
        let Some(st) = self.st.upgrade() else { return };
        match r {
            Ok(Some(_)) if undo => st.toast(tr("kb.undone")),
            Ok(None) if undo => st.toast(tr("kb.undo_none")),
            Ok(None) => {}
            Ok(Some(run)) => {
                let w = Rc::downgrade(self);
                st.toast_with(&called(&said, st.part.get().map(|p| tr(p.name))), tr("kb.undo"), move |st| match w.upgrade() {
                    Some(p) => p.ask(Do::Undo(run.clone())),
                    // (the page is gone)
                    None => undo_away(st, run.clone()),
                });
            }
            Err(e) => st.toast(&trf("kb.failed", &[&ltr(&e)])),
        }
    }
}

/// The names of a change that has another in it: of each setting the last.
fn both(before: Vec<Named>, new: Vec<Named>) -> Vec<Named> {
    before.into_iter().filter(|b| !new.iter().any(|n| n.0 == b.0)).chain(new.iter().cloned()).collect()
}

/// What the strip with the Undo says: what was changed, for one may be on another page by then.
fn called(said: &[Named], page: Option<&str>) -> String {
    match said {
        [one] => one.1.clone(),
        [] => page.map_or_else(|| tr("kb.saved").into(), |p| pair(p, tr("kb.saved"))),
        all => trn("un.several", all.len(), &[]),
    }
}

/// "Speed of the pointer: fast"
pub fn pair(name: &str, value: &str) -> String {
    format!("{name}: {value}")
}

/// The width of a row with its padding (`width()` is without it).
pub fn outer(row: &impl IsA<gtk::Widget>) -> i32 {
    row.compute_bounds(row).map_or(-1, |b| b.width().round() as i32)
}

/// What a row takes from top to bottom where it stands.
pub fn height(row: &impl IsA<gtk::Widget>) -> i32 {
    row.measure(gtk::Orientation::Vertical, outer(row)).0
}

/// A row that says less than before, or one in another's place: as high as `was`, so that what is
/// under it stays where it is.
pub fn at_least(row: &impl IsA<gtk::Widget>, was: i32, width: i32) {
    let now = |h: i32| {
        row.set_height_request(h);
        row.measure(gtk::Orientation::Vertical, width).0
    };
    if now(-1) < was {
        // (its padding counts too, and is not part of what is asked for)
        let more = now(was) - was;
        row.set_height_request(was - more);
    }
}

/// Where a row goes: a group of the kit, or a box of a page that has not moved yet.
pub trait Room {
    fn take(&self, w: &gtk::Widget);
}

impl Room for gtk::Box {
    fn take(&self, w: &gtk::Widget) {
        self.append(w);
    }
}

impl Room for kit::Fold {
    fn take(&self, w: &gtk::Widget) {
        self.add(w);
    }
}

impl Room for kit::Group {
    fn take(&self, w: &gtk::Widget) {
        self.add(w);
    }
}

/// A switch in a row.
pub fn flip<T: Clone + PartialEq + Send + 'static>(p: &Rc<Live<T>>, into: &impl Room, name: &str, what: &str, get: impl Fn(&T) -> bool + 'static, set: impl Fn(&mut T, bool) + 'static) -> kit::Row {
    let r = kit::switch_row(Sign::None, name, what, get(&p.want.borrow()));
    let row = r.row.clone();
    into.take(row.upcast_ref());
    let (w, name) = (Rc::downgrade(p), name.to_string());
    r.on_change(move |on| {
        if let Some(p) = w.upgrade() {
            p.say_of(&name, trf(if on { "un.on" } else { "un.off" }, &[&name]));
            p.change(|t| set(t, on));
        }
    });
    p.remember(move |t| r.set(get(t)));
    row
}

/// Two to four short words in a row. None of them is lit while it is set to something else.
#[allow(clippy::too_many_arguments)]
pub fn words<T, V>(p: &Rc<Live<T>>, into: &impl Room, name: &str, what: &str, options: &[(V, &str)], get: impl Fn(&T) -> V + 'static, set: impl Fn(&mut T, V) + 'static) -> kit::Row
where
    T: Clone + PartialEq + Send + 'static,
    V: PartialEq + Copy + 'static,
{
    let ids: Vec<String> = (0..options.len()).map(|i| i.to_string()).collect();
    let all: Vec<(&str, &str)> = ids.iter().zip(options).map(|(i, o)| (i.as_str(), o.1)).collect();
    let values: Rc<Vec<V>> = Rc::new(options.iter().map(|o| o.0).collect());
    let at = |all: &[V], v: V| all.iter().position(|x| *x == v).map_or_else(String::new, |i| i.to_string());
    let r = kit::seg_row(name, what, &all, &at(&values, get(&p.want.borrow())));
    into.take(r.widget());
    let row = r.row().cloned().unwrap_or_else(|| kit::Row::new(Sign::None, "", ""));
    let (w, v2) = (Rc::downgrade(p), values.clone());
    let (name, says) = (name.to_string(), options.iter().map(|o| o.1.to_string()).collect::<Vec<_>>());
    r.on_change(move |id| {
        if let (Some(p), Some((v, said))) = (w.upgrade(), id.parse::<usize>().ok().and_then(|i| v2.get(i).zip(says.get(i)))) {
            p.say_of(&name, pair(&name, said));
            p.change(|t| set(t, *v));
        }
    });
    p.remember(move |t| r.set(&at(&values, get(t))));
    row
}

/// A list in a row. A value that is set elsewhere and not offered here is shown as `own` says it, and
/// is not lost.
#[allow(clippy::too_many_arguments)]
pub fn pick<T, V>(p: &Rc<Live<T>>, into: &impl Room, name: &str, what: &str, options: Vec<(V, String)>, own: impl Fn(&V) -> String, get: impl Fn(&T) -> V + 'static, set: impl Fn(&mut T, V) + 'static) -> kit::Row
where
    T: Clone + PartialEq + Send + 'static,
    V: PartialEq + Clone + 'static,
{
    let n = name.to_string();
    let r = picked(p, |all, now| kit::list_row(name, what, all, now), options, own, (name, move |_: &V, said: &str| pair(&n, said)), get, set);
    into.take(r.widget());
    r.row().cloned().unwrap_or_else(|| kit::Row::new(Sign::None, "", ""))
}

/// The same with a sentence of its own for each change: `says` gets the value and what the list calls it.
#[allow(clippy::too_many_arguments)]
pub fn pick_saying<T, V>(p: &Rc<Live<T>>, into: &impl Room, name: &str, what: &str, options: Vec<(V, String)>, own: impl Fn(&V) -> String, says: impl Fn(&V, &str) -> String + 'static, get: impl Fn(&T) -> V + 'static, set: impl Fn(&mut T, V) + 'static) -> kit::Row
where
    T: Clone + PartialEq + Send + 'static,
    V: PartialEq + Clone + 'static,
{
    let r = picked(p, |all, now| kit::list_row(name, what, all, now), options, own, (name, says), get, set);
    into.take(r.widget());
    r.row().cloned().unwrap_or_else(|| kit::Row::new(Sign::None, "", ""))
}

/// The same without a row: for a table. `key`: the setting, apart from the others of the page.
pub fn pick_alone<T, V>(p: &Rc<Live<T>>, key: &str, options: Vec<(V, String)>, own: impl Fn(&V) -> String, says: impl Fn(&V, &str) -> String + 'static, get: impl Fn(&T) -> V + 'static, set: impl Fn(&mut T, V) + 'static) -> gtk::Widget
where
    T: Clone + PartialEq + Send + 'static,
    V: PartialEq + Clone + 'static,
{
    picked(p, kit::list, options, own, (key, says), get, set).widget().clone().upcast()
}

fn picked<T, V>(p: &Rc<Live<T>>, make: impl FnOnce(Vec<(String, String)>, &str) -> kit::Choice, mut options: Vec<(V, String)>, own: impl Fn(&V) -> String, (key, says): (&str, impl Fn(&V, &str) -> String + 'static), get: impl Fn(&T) -> V + 'static, set: impl Fn(&mut T, V) + 'static) -> kit::Choice
where
    T: Clone + PartialEq + Send + 'static,
    V: PartialEq + Clone + 'static,
{
    let now = get(&p.has.borrow());
    if !options.iter().any(|o| o.0 == now) {
        options.push((now.clone(), own(&now)));
    }
    let values: Rc<Vec<V>> = Rc::new(options.iter().map(|o| o.0.clone()).collect());
    let at = move |all: &[V], v: &V| all.iter().position(|x| x == v).map_or_else(|| "?".to_string(), |i| i.to_string());
    let texts: Vec<String> = options.iter().map(|o| o.1.clone()).collect();
    let r = make(options.into_iter().enumerate().map(|(i, o)| (i.to_string(), o.1)).collect(), &at(&values, &now));
    let whole = r.clone();
    let (w, v2, key) = (Rc::downgrade(p), values.clone(), key.to_string());
    r.on_change(move |id| {
        if let (Some(p), Some((v, said))) = (w.upgrade(), id.parse::<usize>().ok().and_then(|i| v2.get(i).zip(texts.get(i)))) {
            p.say_of(&key, says(v, said));
            p.change(|t| set(t, v.clone()));
        }
    });
    p.remember(move |t| {
        let id = at(&values, &get(t));
        if id != "?" {
            r.set(&id);
        }
    });
    whole
}

/// A slider with its name and value over it; `set` runs when it has been still for a moment.
#[allow(clippy::too_many_arguments)]
pub fn slide<T: Clone + PartialEq + Send + 'static>(p: &Rc<Live<T>>, into: &impl Room, name: &str, a: kit::Amount, ends: (&str, &str), say: impl Fn(f64) -> String + Clone + 'static, get: impl Fn(&T) -> f64 + 'static, set: impl Fn(&mut T, f64) + 'static) -> kit::SlideRow {
    let r = kit::slide_row(Sign::None, name, a, ends, get(&p.want.borrow()), say.clone());
    into.take(r.row.upcast_ref());
    let (w, name) = (Rc::downgrade(p), name.to_string());
    r.on_rest(move |x| {
        if let Some(p) = w.upgrade() {
            p.say_of(&name, pair(&name, &say(x)));
            p.change(|t| set(t, x));
        }
    });
    let r2 = r.clone();
    p.remember(move |t| r2.set(get(t)));
    r
}

/// One of several, each with a sentence.
pub fn one<T: Clone + PartialEq + Send + 'static, V: PartialEq + Copy + 'static>(p: &Rc<Live<T>>, into: &impl Room, name: &str, options: &[(V, &str, &str)], get: impl Fn(&T) -> V + Clone + 'static, set: impl Fn(&mut T, V) + Clone + 'static) {
    let ids: Vec<String> = (0..options.len()).map(|i| i.to_string()).collect();
    let all: Vec<(&str, &str, &str)> = ids.iter().zip(options).map(|(i, o)| (i.as_str(), o.1, o.2)).collect();
    let values: Rc<Vec<V>> = Rc::new(options.iter().map(|o| o.0).collect());
    let at = move |all: &[V], v: V| all.iter().position(|x| *x == v).map_or_else(String::new, |i| i.to_string());
    let r = kit::radio_rows(name, &all, &at(&values, get(&p.want.borrow())));
    into.take(r.widget());
    let (w, v2) = (Rc::downgrade(p), values.clone());
    let (name, says) = (name.to_string(), options.iter().map(|o| o.1.to_string()).collect::<Vec<_>>());
    r.on_change(move |id| {
        if let (Some(p), Some((v, said))) = (w.upgrade(), id.parse::<usize>().ok().and_then(|i| v2.get(i).zip(says.get(i)))) {
            p.say_of(&name, if name.is_empty() { said.clone() } else { pair(&name, said) });
            p.change(|t| set(t, *v));
        }
    });
    p.remember(move |t| r.set(&at(&values, get(t))));
}

/// A page of the kit whose state is read first, off the window's thread. The heading is the page's
/// own (`head` is that of the tabs), and stands there from the first moment.
pub fn page<R: Send + 'static>(st: &Rc<Studio>, head: &crate::shelf::Head, rows: usize, read: impl FnOnce() -> Option<R> + Send + 'static, fill: impl FnOnce(&Rc<Studio>, &Rc<kit::Page>, &Rc<kit::Status>, R) + 'static, none: impl FnOnce(&kit::Status) -> gtk::Box + 'static) -> gtk::Widget {
    head.root.set_visible(false);
    let s = kit::status(st);
    let p = Rc::new(kit::page(st, &s));
    let (p2, s2, s3) = (Rc::downgrade(&p), s.clone(), s);
    let b = kit::when_read(st, rows, read, move |st, _, r| {
        if let Some(p) = p2.upgrade() {
            p.clear();
            fill(st, &p, &s2, r);
        }
    }, move || none(&s3));
    p.wide(&b);
    let w = p.widget();
    st.keep(p);
    w
}

/// The page's groups in columns, two of them also in a small window: rows of short words and
/// sliders can still be read there, and everything lies above the edge.
pub fn columns(p: &kit::Page) -> crate::column::Cols {
    let c = own_columns();
    p.wide(&c);
    c
}

/// The same in a box that is filled anew by itself.
pub fn columns_in(b: &gtk::Box) -> crate::column::Cols {
    let c = own_columns();
    b.append(&c);
    c
}

fn own_columns() -> crate::column::Cols {
    let c = crate::column::Cols::with(500, 3, 18);
    c.add_css_class("k-cols");
    let c2 = c.downgrade();
    crate::theme::follow(&c, move |w| {
        if let Some(c) = c2.upgrade() {
            c.least(if w == crate::theme::Width::Small { 350 } else { 500 });
        }
    });
    c
}

/// Carries out the newest of many wishes, one after another and never faster than `gap`: what a slider
/// tells the screen while it moves.
pub struct Newest<T> {
    next: RefCell<Option<T>>,
    busy: Cell<bool>,
    gap: Duration,
    f: std::sync::Arc<dyn Fn(T) -> Result<(), String> + Send + Sync>,
    failed: Box<dyn Fn(String)>,
}

impl<T: Send + 'static> Newest<T> {
    pub fn new(gap: Duration, f: impl Fn(T) -> Result<(), String> + Send + Sync + 'static, failed: impl Fn(String) + 'static) -> Rc<Newest<T>> {
        Rc::new(Newest { next: RefCell::new(None), busy: Cell::new(false), gap, f: std::sync::Arc::new(f), failed: Box::new(failed) })
    }

    pub fn go(self: &Rc<Self>, t: T) {
        self.next.replace(Some(t));
        if self.busy.replace(true) {
            return;
        }
        let me = self.clone();
        glib::spawn_future_local(async move {
            while let Some(t) = me.next.take() {
                let f = me.f.clone();
                if let Err(e) = crate::engine::bg(move || f(t)).await {
                    (me.failed)(e);
                }
                glib::timeout_future(me.gap).await;
            }
            me.busy.set(false);
        });
    }
}

/// Hear a signal of one of KDE's programs while the page is there.
pub fn hear(st: &Rc<Studio>, from: &'static str, path: Option<&'static str>, iface: &'static str, signal: &'static str, f: impl Fn() + 'static) {
    let w = Rc::downgrade(st);
    st.spawn(async move {
        let Ok(bus) = gtk::gio::bus_get_future(gtk::gio::BusType::Session).await else { return };
        let sub = bus.subscribe_to_signal(Some(from), Some(iface), Some(signal), path, None, gtk::gio::DBusSignalFlags::NONE, move |_| f());
        if let Some(st) = w.upgrade() {
            st.keep(Rc::new(sub));
        }
    });
}

/// The rest of it is on KDE's own page.
pub fn kde_link(st: &Rc<Studio>, id: &'static str) -> gtk::Button {
    kit::link_row(st, Sign::None, tr("ev.more_kde"), "", kit::To::Kde(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_names_what_its_undo_takes_back() {
        let n = |a: &str, b: &str| (a.to_string(), b.to_string());
        let one = both(vec![n("Mode", "Mode: Quiet")], vec![n("Mode", "Mode: Fast")]);
        assert_eq!(called(&one, None), "Mode: Fast");
        // (two that were carried out together)
        let two = both(one, vec![n("Lid", "Lid: Sleeps")]);
        assert_eq!(two.len(), 2);
        assert_eq!(called(&two, None), trn("un.several", 2, &[]));
        assert_eq!(called(&[], Some("Keyboard")), format!("Keyboard: {}", tr("kb.saved")));
    }
}
