//! Things that exist (devices, programs, networks), what is done once, and what leads elsewhere.
use super::{button, small_button, Level, Row, Sign};
use crate::glyph::Glyph;
use crate::i18n::tr;
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;

// ---------------------------------------------------------------------------------- a thing

/// Something that exists: its sign, its name, how it is, one thing to do with it, the rest behind it.
#[derive(Clone)]
pub struct ThingRow {
    pub row: Row,
    ends: gtk::Box,
    water: Rc<RefCell<Option<crate::court::Basin>>>,
}

pub fn thing_row(sign: Sign, name: &str, state: &str, l: Level) -> ThingRow {
    let row = Row::new(sign, name, "");
    row.add_css_class("k-thing");
    row.what_is(state, l);
    ThingRow { row, ends: gtk::Box::new(gtk::Orientation::Horizontal, 0), water: Rc::default() }
}

impl ThingRow {
    /// How it is now, in the line under its name.
    pub fn say(&self, state: &str, l: Level) {
        self.row.what_is(state, l);
    }

    /// It is the one in use: the tile is lit and a word says so.
    pub fn current(&self, on: bool) {
        self.row.lit(on);
        self.row.words(&[(tr("kit.in_use"), Some("check"), Level::Ok)]);
        self.row.state(if on { tr("kit.in_use") } else { "" }, Level::Ok);
    }

    fn put(&self, w: &impl IsA<gtk::Widget>) {
        if self.ends.first_child().is_none() {
            self.ends.add_css_class("k-ends-row");
            self.row.end_named(&self.ends, None);
        }
        self.ends.append(w);
    }

    /// The one thing done most with it, as a small raised button.
    pub fn act(&self, verb: &str, f: impl Fn() + 'static) -> gtk::Button {
        let b = small_button(verb);
        b.update_property(&[gtk::accessible::Property::Label(&format!("{verb}: {}", self.row.name()))]);
        b.connect_clicked(move |_| f());
        self.put(&b);
        b
    }

    /// A press on the row leads to all there is about it.
    pub fn open(&self, f: impl Fn() + 'static) {
        self.row.leads(f);
    }

    /// A press on the row opens `w` under it.
    pub fn opens(&self, w: &impl IsA<gtk::Widget>) {
        self.row.opens(w);
    }

    /// What is done rarely: (id, words, whether it takes something away). Those that do come last.
    pub fn more(&self, items: &[(&str, &str, bool)], f: impl Fn(&str) + 'static) {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("k-menu");
        let p = gtk::Popover::builder().child(&b).position(gtk::PositionType::Bottom).build();
        let f = Rc::new(f);
        let (keep, takes): (Vec<_>, Vec<_>) = items.iter().partition(|i| !i.2);
        for (id, text, danger) in keep.into_iter().chain(takes) {
            let i = gtk::Button::builder().child(&label(text, &[])).build();
            i.add_css_class("flat");
            if danger {
                i.add_css_class("k-takes");
            }
            let (f, id, p2) = (f.clone(), id.to_string(), p.downgrade());
            i.connect_clicked(move |_| {
                if let Some(p) = p2.upgrade() {
                    p.popdown();
                }
                f(&id);
            });
            b.append(&i);
        }
        let m = gtk::MenuButton::builder().child(&Glyph::new("more", 18)).popover(&p).valign(gtk::Align::Center).build();
        m.add_css_class("k-more");
        m.set_tooltip_text(Some(tr("kit.more")));
        let says = format!("{}: {}", tr("kit.more"), self.row.name());
        m.update_property(&[gtk::accessible::Property::Label(&says)]);
        // (the focus goes to the button inside)
        if let Some(b) = m.first_child() {
            b.update_property(&[gtk::accessible::Property::Label(&says)]);
        }
        self.put(&m);
    }

    /// How full it is (a battery, a disk), 0 to 1, as a little water before the button.
    pub fn level(&self, full: Option<f64>) {
        let mut w = self.water.borrow_mut();
        if w.is_none() && full.is_some() {
            let b = crate::court::Basin::new(&self.row.name());
            b.add_css_class("k-water");
            self.row.beside(&b);
            *w = Some(b);
        }
        if let Some(b) = w.as_ref() {
            b.set(full);
            b.set_visible(full.is_some());
        }
    }
}

/// Things under each other. Renewed, those that stay keep their place, their row and the focus.
pub struct ThingList {
    pub root: gtk::Box,
    all: RefCell<Vec<(String, ThingRow)>>,
}

pub fn thing_list(name: &str) -> ThingList {
    let root = gtk::Box::builder().orientation(gtk::Orientation::Vertical).accessible_role(gtk::AccessibleRole::List).build();
    root.update_property(&[gtk::accessible::Property::Label(name)]);
    ThingList { root, all: RefCell::default() }
}

impl ThingList {
    /// These are there now. `make` builds a row for a new one, `show` tells one what is so now (new
    /// ones too). New ones come at the end: a list never sorts itself anew while one looks at it.
    pub fn renew<T>(&self, now: &[(String, T)], make: impl Fn(&str, &T) -> ThingRow, show: impl Fn(&ThingRow, &T)) {
        let mut all = self.all.borrow_mut();
        all.retain(|(id, r)| {
            let stays = now.iter().any(|n| n.0 == *id);
            if !stays {
                self.root.remove(&r.row);
            }
            stays
        });
        for (id, t) in now {
            if !all.iter().any(|a| a.0 == *id) {
                let r = make(id, t);
                self.root.append(&r.row);
                all.push((id.clone(), r));
            }
            if let Some((_, r)) = all.iter().find(|a| a.0 == *id) {
                show(r, t);
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<ThingRow> {
        self.all.borrow().iter().find(|a| a.0 == id).map(|a| a.1.clone())
    }
}

// ---------------------------------------------------------------------------------- done once

/// A question before something is done. `danger`: it takes something away.
#[derive(Clone)]
pub struct Ask {
    pub title: String,
    pub text: String,
    pub verb: String,
    pub danger: bool,
}

/// Ask; `yes` runs only for the verb. "Cancel" is first, and what Esc and a press beside it mean.
pub fn ask(st: &Rc<Studio>, a: Ask, yes: impl FnOnce(&Rc<Studio>) + 'static) {
    let d = adw::AlertDialog::new(Some(&a.title), Some(&a.text));
    d.add_response("no", tr("common.cancel"));
    d.add_response("yes", &a.verb);
    d.set_response_appearance("yes", if a.danger { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    d.set_default_response(Some(if a.danger { "no" } else { "yes" }));
    d.set_close_response("no");
    let (w, yes) = (Rc::downgrade(st), Cell::new(Some(yes)));
    d.connect_response(Some("yes"), move |_, _| {
        if let (Some(st), Some(f)) = (w.upgrade(), yes.take()) {
            f(&st);
        }
    });
    d.present(Some(&st.host));
}

type Asks = Rc<RefCell<Option<(std::rc::Weak<Studio>, Ask)>>>;

/// Something done once: a button with a verb; while it runs a spinner, then what came of it.
#[derive(Clone)]
pub struct DoRow {
    pub row: Row,
    pub button: gtk::Button,
    asks: Asks,
}

pub fn do_row(sign: Sign, name: &str, what: &str, verb: &str) -> DoRow {
    let row = Row::new(sign, name, what);
    let button = small_button(verb);
    button.update_property(&[gtk::accessible::Property::Label(&format!("{verb}: {name}"))]);
    row.end_named(&button, None);
    DoRow { row, button, asks: Rc::default() }
}

impl DoRow {
    /// Ask first (the verb ends with "…" then).
    pub fn ask(&self, st: &Rc<Studio>, a: Ask) {
        self.asks.replace(Some((Rc::downgrade(st), a)));
    }

    /// What it does when pressed (and said yes to).
    pub fn on_press(&self, f: impl Fn() + 'static) {
        let (asks, f) = (self.asks.clone(), Rc::new(f));
        self.button.connect_clicked(move |_| {
            let q = asks.borrow().as_ref().and_then(|(st, a)| st.upgrade().map(|st| (st, a.clone())));
            match q {
                Some((st, a)) => {
                    let f = f.clone();
                    ask(&st, a, move |_| f());
                }
                None => f(),
            }
        });
    }

    /// The same for work that takes a while: Ok and Err are the sentence that stands in the row then.
    pub fn run<F: Future<Output = Result<String, String>> + 'static>(&self, f: impl Fn() -> F + 'static) {
        let row = self.row.downgrade();
        self.on_press(move || {
            let (row, work) = (row.clone(), f());
            if let Some(r) = row.upgrade() {
                r.busy(true);
            }
            glib::spawn_future_local(async move {
                let r = work.await;
                if let Some(row) = row.upgrade() {
                    row.busy(false);
                    match r {
                        Ok(t) => row.what_is(&t, Level::Ok),
                        Err(t) => row.what_is(&t, Level::Fail),
                    }
                }
            });
        });
    }

    /// What came of it.
    pub fn said(&self, s: &str, l: Level) {
        self.row.busy(false);
        self.row.what_is(s, l);
    }
}

/// Copy `text`: a small stone; pressed, it says so for a moment.
pub fn copy_button(what: &str, text: &str) -> gtk::Button {
    let s = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).transition_duration(120).build();
    s.add_named(&Glyph::new("copy", 17), Some("copy"));
    s.add_named(&Glyph::new("check", 17), Some("done"));
    let b = gtk::Button::builder().child(&s).valign(gtk::Align::Center).build();
    b.add_css_class("k-btn");
    b.add_css_class("k-square");
    b.set_tooltip_text(Some(tr("kit.copy")));
    b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {what}", tr("kit.copy")))]);
    let (text, turn) = (widgets::plain(text), Rc::new(Cell::new(0u32)));
    b.connect_clicked(move |b| {
        b.clipboard().set_text(&text);
        s.set_visible_child_name("done");
        b.set_tooltip_text(Some(tr("kit.copied")));
        b.announce(tr("kit.copied"), gtk::AccessibleAnnouncementPriority::Medium);
        let t = turn.get() + 1;
        turn.set(t);
        let (s, b, turn) = (s.downgrade(), b.downgrade(), turn.clone());
        glib::timeout_add_local_once(std::time::Duration::from_millis(1600), move || {
            if let (Some(s), Some(b), true) = (s.upgrade(), b.upgrade(), turn.get() == t) {
                s.set_visible_child_name("copy");
                b.set_tooltip_text(Some(tr("kit.copy")));
            }
        });
    });
    b
}

// ---------------------------------------------------------------------------------- links

/// Where a link leads.
#[derive(Clone)]
pub enum To {
    /// a page of ours, and the place on it
    Page(&'static str, Option<&'static str>),
    /// a page of KDE's settings; not shown where it is not installed
    Kde(&'static str),
    /// a program; not shown where it is not installed
    App(&'static str),
    Web(&'static str),
}

/// Leads away: flat, with a small stone at its end that says where to (an arrow out of a box:
/// another program).
pub fn link_row(st: &Rc<Studio>, sign: Sign, name: &str, what: &str, to: To) -> gtk::Button {
    let row = Row::new(sign, name, what);
    let own = matches!(to, To::Page(..));
    let go = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    go.add_css_class("k-go");
    let g = Glyph::new(if own { "chev" } else { "ext" }, 16);
    g.set_hexpand(true);
    go.append(&g);
    row.end_named(&go, None);
    let b = gtk::Button::builder().child(&row).build();
    b.add_css_class("k-link");
    let to_where = match to {
        To::Page(..) => "",
        To::Kde(_) => tr("kit.to_kde"),
        To::App(_) => tr("kit.to_app"),
        To::Web(_) => tr("kit.to_web"),
    };
    b.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(&[what, to_where].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(". "))]);
    if !to_where.is_empty() {
        b.set_tooltip_text(Some(to_where));
    }
    match to {
        // (which pages KDE has is looked up on another thread)
        To::Kde(id) => {
            b.set_visible(false);
            let b2 = b.downgrade();
            st.spawn(async move {
                let there = crate::engine::bg(move || crate::kdepages::has(id)).await;
                if let Some(b) = b2.upgrade() {
                    b.set_visible(there);
                }
            });
        }
        To::App(p) => b.set_visible(glib::find_program_in_path(p).is_some()),
        _ => {}
    }
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        let Some(st) = w.upgrade() else { return };
        match to {
            To::Page(p, at) => st.go_at(p, at.map(String::from)),
            To::Kde(id) => widgets::launch_with(&st, "systemsettings", &[id]),
            To::App(p) => widgets::launch(&st, p),
            To::Web(u) => {
                if let Err(e) = gio::AppInfo::launch_default_for_uri(u, gio::AppLaunchContext::NONE) {
                    st.toast(e.message());
                }
            }
        }
    });
    b
}

/// A link that cannot be used now, and `says` why: it keeps its place and stays easy to read (greyed
/// text would hide the reason), only the arrow and the press are gone.
pub fn link_rests(b: &gtk::Button, says: &str, rests: bool) {
    if let Some(row) = b.child().and_downcast::<Row>() {
        row.set_what(says);
        if let Some(go) = found(row.upcast_ref(), "k-go") {
            go.set_opacity(if rests { 0.0 } else { 1.0 });
        }
    }
    b.set_can_target(!rests);
    b.set_focusable(!rests);
}

fn found(w: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if w.has_css_class(class) {
        return Some(w.clone());
    }
    std::iter::successors(w.first_child(), gtk::Widget::next_sibling).find_map(|c| found(&c, class))
}

/// The page's last block: what leads elsewhere, flat on the floor. Not there while none of them is.
pub fn links(title: &str, all: &[gtk::Button]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("k-links");
    if !title.is_empty() {
        let h = label(title, &["k-h"]);
        h.set_accessible_role(gtk::AccessibleRole::Heading);
        b.append(&h);
    }
    let c = crate::column::Cols::with(330, 3, 2);
    for l in all {
        c.append(l);
    }
    b.append(&c);
    // (their own word: `is_visible` also asks what they stand in, and that is hidden with them)
    let any = |all: &[gtk::Button]| all.iter().any(|l| l.get_visible());
    b.set_visible(any(all));
    for l in all {
        let (b2, all) = (b.downgrade(), all.iter().map(|l| l.downgrade()).collect::<Vec<_>>());
        l.connect_visible_notify(move |_| {
            if let Some(b) = b2.upgrade() {
                b.set_visible(any(&all.iter().filter_map(|l| l.upgrade()).collect::<Vec<_>>()));
            }
        });
    }
    b
}

// ---------------------------------------------------------------------------------- files

/// A place to drop files on; a press chooses them instead (`choose`).
pub fn drop_place(title: &str, what: &str, choose: impl Fn() + 'static, dropped: impl Fn(Vec<std::path::PathBuf>) + 'static) -> gtk::Button {
    let row = Row::new(Sign::Glyph("plus"), title, what);
    let b = gtk::Button::builder().child(&row).build();
    b.add_css_class("k-drop");
    b.update_property(&[gtk::accessible::Property::Label(title), gtk::accessible::Property::Description(what)]);
    b.connect_clicked(move |_| choose());
    let t = gtk::DropTarget::new(gtk::gdk::FileList::static_type(), gtk::gdk::DragAction::COPY);
    let (w1, w2) = (row.downgrade(), row.downgrade());
    // (GTK marks the button itself while something hangs over it: :drop(active))
    t.connect_enter(move |_, _, _| {
        if let Some(r) = w1.upgrade() {
            r.lit(true);
        }
        gtk::gdk::DragAction::COPY
    });
    t.connect_leave(move |_| {
        if let Some(r) = w2.upgrade() {
            r.lit(false);
        }
    });
    let w = row.downgrade();
    t.connect_drop(move |_, v, _, _| {
        if let Some(r) = w.upgrade() {
            r.lit(false);
        }
        let files: Vec<_> = v.get::<gtk::gdk::FileList>().map(|l| l.files().iter().filter_map(|f| f.path()).collect()).unwrap_or_default();
        let any = !files.is_empty();
        if any {
            dropped(files);
        }
        any
    });
    b.add_controller(t);
    b
}

// ---------------------------------------------------------------------------------- a try

/// Something is shown for a try and goes back by itself: keep it, or put it back now. Dark as
/// water, on the page beside what is tried; the bar for the review is a stone at the window's foot.
#[derive(Clone)]
pub struct TryBar {
    pub root: gtk::Box,
    text: gtk::Label,
    keep: gtk::Button,
    back: gtk::Button,
}

/// `keep` and `back`: the verbs ("" for "Keep it" and "Put it back").
pub fn try_bar(text: &str, keep: &str, back: &str) -> TryBar {
    let or = |s: &str, d: &'static str| if s.is_empty() { tr(d).to_string() } else { s.to_string() };
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("k-try");
    let g = Glyph::new("clock", 19);
    root.append(&g);
    let l = label(text, &["k-try-text"]);
    l.set_hexpand(true);
    root.append(&l);
    let (b, k) = (super::quiet_button(&or(back, "kit.put_back")), button(&or(keep, "kit.keep")));
    root.append(&b);
    root.append(&k);
    TryBar { root, text: l, keep: k, back: b }
}

impl TryBar {
    pub fn say(&self, text: &str) {
        self.text.set_text(text);
    }

    pub fn on_keep(&self, f: impl Fn() + 'static) {
        self.keep.connect_clicked(move |_| f());
    }

    pub fn on_back(&self, f: impl Fn() + 'static) {
        self.back.connect_clicked(move |_| f());
    }
}
