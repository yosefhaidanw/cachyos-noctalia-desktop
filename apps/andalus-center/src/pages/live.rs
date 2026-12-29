//! A page whose choices work at once: it shows what the person wants, carries it out off the window's
//! thread, one change after another, offers Undo, and shows what is really there after a failure.
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::theme::rem;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// A slider's change is carried out when it has been still for this long.
const STILL: Duration = Duration::from_millis(500);

/// The run of a change, if anything was changed; or why it did not work.
type Done = Result<Option<String>, String>;

enum Do<T> {
    Set(T),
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
        })
    }

    pub fn remember(&self, f: impl Fn(&T) + 'static) {
        self.again.borrow_mut().push(Box::new(f));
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
        self.ask(Do::Set(new));
        self.sync_soon();
    }

    fn ask(self: &Rc<Self>, d: Do<T>) {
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
            n.retain(|x| matches!((x, &d), (Do::Undo(_), Do::Set(_))));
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
        let (r, now) = crate::engine::bg(move || {
            let (r, new) = match d {
                Do::Set(new) => (write(&new, &was), Some(new)),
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
            if !self.next.borrow().iter().any(|d| matches!(d, Do::Set(_))) {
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
                st.toast_with(tr("kb.saved"), tr("kb.undo"), move |st| match w.upgrade() {
                    Some(p) => p.ask(Do::Undo(run.clone())),
                    // (the page is gone)
                    None => undo_away(st, run.clone()),
                });
            }
            Err(e) => st.toast(&trf("kb.failed", &[&ltr(&e)])),
        }
    }
}

/// A switch in a row.
pub fn flip<T: Clone + PartialEq + Send + 'static>(p: &Rc<Live<T>>, into: &gtk::Box, name: &str, what: &str, get: impl Fn(&T) -> bool + 'static, set: impl Fn(&mut T, bool) + 'static) {
    let s = super::keyboard::switch();
    into.append(&super::keyboard::row(name, what, &s).0);
    let w = Rc::downgrade(p);
    s.connect_active_notify(move |s| {
        if let Some(p) = w.upgrade() {
            p.change(|t| set(t, s.is_active()));
        }
    });
    p.remember(move |t| s.set_active(get(t)));
}

/// A list in a row. A value that is set elsewhere and not offered here is shown as `own` says it, and
/// is not lost.
#[allow(clippy::too_many_arguments)]
pub fn pick<T, V>(p: &Rc<Live<T>>, into: &gtk::Box, name: &str, what: &str, mut options: Vec<(V, String)>, own: impl Fn(&V) -> String, get: impl Fn(&T) -> V + 'static, set: impl Fn(&mut T, V) + 'static) -> gtk::DropDown
where
    T: Clone + PartialEq + Send + 'static,
    V: PartialEq + Clone + 'static,
{
    let now = get(&p.has.borrow());
    if !options.iter().any(|o| o.0 == now) {
        options.push((now.clone(), own(&now)));
    }
    let d = gtk::DropDown::from_strings(&options.iter().map(|o| o.1.as_str()).collect::<Vec<_>>());
    d.set_size_request(rem(9.0), -1);
    // as wide as its longest word, in the letters it has here: nothing beside it moves when another
    // is chosen
    let all: Vec<String> = options.iter().map(|o| o.1.clone()).collect();
    let (fit, last) = (Rc::new(move |d: &gtk::DropDown| {
        let Some(l) = first_label(d.upcast_ref()) else { return };
        let wide = |t: &str| l.create_pango_layout(Some(t)).pixel_size().0;
        let longest = all.iter().map(|t| wide(t)).max().unwrap_or(0);
        let now = d.selected_item().and_downcast::<gtk::StringObject>().map_or(0, |s| wide(&s.string()));
        d.set_size_request(-1, -1);
        let has = d.measure(gtk::Orientation::Horizontal, -1).1;
        d.set_size_request(rem(9.0).max(has - now + longest + 1), -1);
    }), Rc::new(Cell::new(0)));
    let (f2, l2) = (fit.clone(), last.clone());
    d.connect_map(move |d| {
        l2.set(rem(1.0));
        f2(d);
    });
    let d3 = d.downgrade();
    crate::theme::follow(&d, move |_| {
        if let Some(d) = d3.upgrade().filter(|d| d.is_mapped() && last.get() != rem(1.0)) {
            last.set(rem(1.0));
            fit(&d);
        }
    });
    into.append(&super::keyboard::row(name, what, &d).0);
    let values: Rc<Vec<V>> = Rc::new(options.into_iter().map(|o| o.0).collect());
    let (w, v2) = (Rc::downgrade(p), values.clone());
    d.connect_selected_notify(move |d| {
        if let (Some(p), Some(v)) = (w.upgrade(), v2.get(d.selected() as usize)) {
            p.change(|t| set(t, v.clone()));
        }
    });
    let d2 = d.clone();
    p.remember(move |t| {
        let now = get(t);
        let at = values.iter().position(|v| *v == now).map_or(gtk::INVALID_LIST_POSITION, |i| i as u32);
        if d2.selected() != at {
            d2.set_selected(at);
        }
    });
    d
}

pub(super) fn first_label(w: &gtk::Widget) -> Option<gtk::Label> {
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(l) = x.downcast_ref::<gtk::Label>().cloned().or_else(|| first_label(&x)) {
            return Some(l);
        }
        c = x.next_sibling();
    }
    None
}

/// A slider with its name and value over it; `set` runs when it has been still for a moment. `moved`
/// is told of every step on the way (for the picture).
#[allow(clippy::too_many_arguments)]
pub fn slide<T: Clone + PartialEq + Send + 'static>(
    p: &Rc<Live<T>>,
    into: &gtk::Box,
    name: &str,
    range: (f64, f64, f64),
    say: impl Fn(f64) -> String + 'static,
    get: impl Fn(&T) -> f64 + 'static,
    set: impl Fn(&mut T, f64) + 'static,
    moved: impl Fn(f64) + 'static,
) -> gtk::Scale {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    h.add_css_class("kb-slide");
    let n = label(name, &["opt-name"]);
    n.set_hexpand(true);
    let v = label("", &["row-word"]);
    v.set_wrap(false);
    h.append(&n);
    h.append(&v);
    into.append(&h);
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, range.0, range.1, range.2);
    s.set_draw_value(false);
    s.update_property(&[gtk::accessible::Property::Label(name)]);
    into.append(&s);
    let (say, set) = (Rc::new(say), Rc::new(set));
    let wait = Soon::new(&s);
    let (wait2, say2) = (wait.clone(), say.clone());
    let (w, v2) = (Rc::downgrade(p), v.downgrade());
    s.connect_value_changed(move |s| {
        let x = (s.value() / range.2).round() * range.2;
        let word = say2(x);
        if let Some(v) = v2.upgrade() {
            v.set_label(&word);
        }
        s.update_property(&[gtk::accessible::Property::ValueText(&word)]);
        let Some(p) = w.upgrade() else { return };
        if p.quiet.get() {
            return;
        }
        moved(x);
        let set = set.clone();
        wait2.set(move || p.change(|t| set(t, x)));
    });
    let s2 = s.clone();
    p.remember(move |t| {
        // (moved a moment ago: its own turn comes)
        if wait.waits() {
            return;
        }
        let x = get(t);
        if (s2.value() - x).abs() >= range.2 / 2.0 {
            s2.set_value(x);
        }
        v.set_label(&say(x));
    });
    s
}

/// One of several, each with a sentence.
pub fn one<T: Clone + PartialEq + Send + 'static, V: PartialEq + Copy + 'static>(p: &Rc<Live<T>>, into: &gtk::Box, options: &[(V, &str, &str)], get: impl Fn(&T) -> V + Clone + 'static, set: impl Fn(&mut T, V) + Clone + 'static) {
    let mut group: Option<gtk::CheckButton> = None;
    for &(value, name, what) in options {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.append(&label(name, &["opt-name"]));
        v.append(&label(what, &["opt-what"]));
        let c = gtk::CheckButton::builder().child(&v).build();
        c.add_css_class("opt");
        c.add_css_class("kb-one");
        c.set_group(group.as_ref());
        group.get_or_insert_with(|| c.clone());
        c.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(what)]);
        let (w, set) = (Rc::downgrade(p), set.clone());
        c.connect_toggled(move |c| {
            if let (true, Some(p)) = (c.is_active(), w.upgrade()) {
                p.change(|t| set(t, value));
            }
        });
        into.append(&c);
        let get = get.clone();
        p.remember(move |t| c.set_active(get(t) == value));
    }
}

/// The rest of it is on KDE's own page.
pub fn kde_link(st: &Rc<Studio>, id: &'static str) -> gtk::Button {
    let b = super::keyboard::link(tr("ev.more_kde"));
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            widgets::launch_with(&st, "systemsettings", &[id]);
        }
    });
    b.set_visible(glib::find_program_in_path("systemsettings").is_some());
    b
}

/// The picture over the rooms, as high as the keyboard's.
pub fn board(paint: crate::pic::Free, made: f64) -> crate::pic::Pic {
    let pic = crate::pic::Pic::free(paint, made);
    pic.set_accessible_role(gtk::AccessibleRole::Img);
    pic.add_css_class("kb-board");
    let p2 = pic.downgrade();
    crate::theme::follow(&pic, move |w| {
        if let Some(p) = p2.upgrade() {
            p.set_size_request(-1, rem(match w {
                crate::theme::Width::Small => 9.0,
                crate::theme::Width::Normal => 12.0,
                _ => 14.0,
            }));
        }
    });
    pic
}

/// Read off the window's thread, then build; `none` when there is nothing to ask.
pub fn when_read<R: Send + 'static>(st: &Rc<Studio>, read: impl FnOnce() -> Option<R> + Send + 'static, fill: impl FnOnce(&Rc<Studio>, &gtk::Box, R) + 'static, none: fn() -> gtk::Box) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let spin = widgets::spinner_box(tr("common.loading"));
    holder.append(&spin);
    let (w, h) = (Rc::downgrade(st), holder.downgrade());
    st.spawn(async move {
        let r = crate::engine::bg(read).await;
        let (Some(st), Some(holder)) = (w.upgrade(), h.upgrade()) else { return };
        // (another page may be open by now)
        if holder.root().is_none() {
            return;
        }
        holder.remove(&spin);
        match r {
            Some(r) => fill(&st, &holder, r),
            None => {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
                b.add_css_class("dev-body");
                b.add_css_class("pg");
                b.append(&none());
                holder.append(&b);
            }
        }
    });
    holder.upcast()
}
