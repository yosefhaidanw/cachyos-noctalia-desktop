//! What a page is laid out with: its heading, groups, folds, facts, what stands there when there is
//! nothing to show, the buttons, and the columns.
use super::{tone, Level, Row, Sign};
use crate::column::Cols;
use crate::glyph::Glyph;
use crate::i18n::tr;
use crate::studio::Studio;
use crate::widgets::{self, label, stat_text};
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

// ---------------------------------------------------------------------------------- buttons

fn with(text: &str, classes: &[&str]) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.set_valign(gtk::Align::Center);
    for c in classes {
        b.add_css_class(c);
    }
    // (GTK ties the name to the word on it, and a fuller name given later would not be heard)
    b.reset_relation(gtk::AccessibleRelation::LabelledBy);
    b
}

/// The page's one main action: filled. At most one on a page, none while the review bar is up.
pub fn main_button(text: &str) -> gtk::Button {
    with(text, &["k-main"])
}

/// Any other action: a raised stone.
pub fn button(text: &str) -> gtk::Button {
    with(text, &["k-btn"])
}

/// The same at the end of a row.
pub fn small_button(text: &str) -> gtk::Button {
    with(text, &["k-btn", "small"])
}

/// A minor one: only words.
pub fn quiet_button(text: &str) -> gtk::Button {
    with(text, &["k-quiet"])
}

// ---------------------------------------------------------------------------------- groups

/// When what is in a group works. Said only on a page that has both kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Now,
    Review,
}

/// Rows that belong together, in a room with a title.
#[derive(Clone)]
pub struct Group {
    pub root: gtk::Box,
    head: gtk::Box,
    body: gtk::Box,
}

/// `note`: a sentence under the title. Both may be "".
pub fn group(title: &str, note: &str) -> Group {
    let root = gtk::Box::builder().orientation(gtk::Orientation::Vertical).accessible_role(gtk::AccessibleRole::Group).build();
    root.add_css_class("room");
    root.add_css_class("k-room");
    root.set_valign(gtk::Align::Start);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    head.add_css_class("k-head");
    if !title.is_empty() {
        let h = label(title, &["k-h"]);
        h.set_accessible_role(gtk::AccessibleRole::Heading);
        h.set_hexpand(true);
        h.set_valign(gtk::Align::Center);
        head.append(&h);
        root.append(&head);
        root.update_property(&[gtk::accessible::Property::Label(title)]);
    } else {
        root.add_css_class("bare");
    }
    if !note.is_empty() {
        root.append(&label(note, &["k-note"]));
    }
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&body);
    Group { root, head, body }
}

impl Group {
    pub fn add(&self, w: &impl IsA<gtk::Widget>) {
        self.body.append(w);
    }

    pub fn clear(&self) {
        widgets::clear(&self.body);
    }

    /// Something that is no row (text, a picture, a button): with the rows' distance to the edge.
    pub fn add_free(&self, w: &impl IsA<gtk::Widget>) {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("k-free");
        b.append(w);
        self.body.append(&b);
    }

    /// Say at the title's end whether this works at once or waits.
    pub fn when(&self, w: When) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class("k-when");
        b.set_valign(gtk::Align::Center);
        b.append(&Glyph::new(if w == When::Now { "check" } else { "clock" }, 15));
        let l = label(tr(if w == When::Now { "kit.now" } else { "kit.review" }), &[]);
        l.set_wrap(false);
        b.append(&l);
        self.head.append(&b);
    }

    /// At the title's end: one quiet link or one small control.
    pub fn beside(&self, w: &impl IsA<gtk::Widget>) {
        w.set_valign(gtk::Align::Center);
        self.head.append(w);
    }

    /// What is rarely needed, closed. `title` names what is in it, never "Advanced" alone.
    pub fn fold(&self, title: &str, says: &str) -> Fold {
        let f = fold(title, says);
        self.add(&f.row);
        f
    }
}

/// Closed until its row is pressed.
#[derive(Clone)]
pub struct Fold {
    pub row: Row,
    body: gtk::Box,
}

/// `says`: how it is in there, without opening it ("2 changed").
pub fn fold(title: &str, says: &str) -> Fold {
    let row = Row::new(Sign::None, title, says);
    row.add_css_class("k-fold");
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    row.opens(&body);
    Fold { row, body }
}

impl Fold {
    pub fn add(&self, w: &impl IsA<gtk::Widget>) {
        self.body.append(w);
    }

    pub fn clear(&self) {
        widgets::clear(&self.body);
    }

    pub fn says(&self, s: &str) {
        self.row.set_what(s);
    }

    pub fn open(&self, on: bool) {
        self.row.open(on);
    }
}

/// A row that only says something: a name and a value.
#[derive(Clone)]
pub struct FactRow {
    pub row: Row,
    value: gtk::Label,
}

pub fn fact_row(name: &str, value: &str) -> FactRow {
    let row = Row::new(Sign::None, name, "");
    row.add_css_class("k-fact");
    let v = label("", &["k-value"]);
    v.set_xalign(1.0);
    v.set_selectable(true);
    // (one can copy it, but Tab does not stop at each)
    // (selected with the mouse; no stop for Tab. Only `focusable` off would catch Tab here for good)
    v.set_can_focus(false);
    v.set_max_width_chars(34);
    row.end_named(&v, None);
    let f = FactRow { row, value: v };
    f.set(value);
    f
}

impl FactRow {
    pub fn set(&self, value: &str) {
        self.value.set_text(&stat_text(value));
    }

    /// One presses to copy it (an address, a number to tell somebody). Again after another `set`;
    /// without a value there is nothing at the row's end.
    pub fn copy(&self) {
        self.row.no_end();
        // (an empty one still has its marks for the direction)
        if !self.value.text().chars().any(char::is_alphanumeric) {
            return;
        }
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class("k-ends-row");
        self.value.set_valign(gtk::Align::Center);
        b.append(&self.value);
        b.append(&super::copy_button(&self.row.name(), &self.value.text()));
        self.row.end_named(&b, None);
    }
}

/// A day over what happened on it (seconds, as in a run's id).
pub fn day_heading(secs: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("k-day");
    let l = label(&widgets::day(secs), &[]);
    l.set_wrap(false);
    l.set_accessible_role(gtk::AccessibleRole::Heading);
    b.append(&l);
    let s = gtk::Separator::new(gtk::Orientation::Horizontal);
    s.set_hexpand(true);
    s.set_valign(gtk::Align::Center);
    b.append(&s);
    b
}

// ---------------------------------------------------------------------------------- the heading

/// The page's heading: how things are, not only what the page is called.
pub struct Status {
    pub root: gtk::Box,
    title: gtk::Label,
    sub: gtk::Label,
    sign: gtk::Stack,
    line: gtk::Box,
}

pub fn status(st: &Rc<Studio>) -> Rc<Status> {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.add_css_class("k-status");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let sign = gtk::Stack::new();
    sign.add_css_class("k-status-sign");
    for (id, g) in [("warn", "warn"), ("fail", "warn"), ("ok", "check"), ("calm", "info")] {
        sign.add_named(&Glyph::new(g, 26), Some(id));
    }
    sign.set_visible(false);
    let title = label("", &["shelf-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.set_hexpand(true);
    line.append(&sign);
    line.append(&title);
    let wrong = st.wrong_button("k-quiet");
    st.wrong_in_head(&wrong);
    line.append(&wrong);
    root.append(&line);
    let sub = label(tr("kit.reading"), &["shelf-sub"]);
    root.append(&sub);
    let s = Rc::new(Status { root, title, sub, sign, line });
    s.title.set_text(st.part.get().map_or("", |p| tr(p.name)));
    s
}

impl Status {
    pub fn say(&self, title: &str, sub: &str) {
        self.title.set_text(&widgets::rtl(title));
        self.sub.set_text(&widgets::rtl(sub));
        // (its line stays: what comes under it must not jump)
        self.sub.set_opacity(if sub.is_empty() { 0.0 } else { 1.0 });
    }

    /// A sign before the words, when something wants attention (or was wrong and is well now).
    pub fn level(&self, l: Option<Level>) {
        self.sign.set_visible(l.is_some());
        if let Some(l) = l {
            self.sign.set_visible_child_name(match l {
                Level::Ok => "ok",
                Level::Warn => "warn",
                Level::Fail => "fail",
                Level::Info => "calm",
            });
            tone(&self.sign, l);
        }
    }

    /// At the end of the heading's line: the page's main button, or one control.
    pub fn end(&self, w: &impl IsA<gtk::Widget>) {
        w.set_valign(gtk::Align::Center);
        self.line.append(w);
    }
}

// ---------------------------------------------------------------------------------- nothing there

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Void {
    /// nothing yet: say what would be here and how it gets there
    Empty,
    /// this PC does not have it
    NotHere,
    /// the system refuses, and what works all the same
    NoRight,
    /// it did not work (never to look like "nothing there")
    Failed,
}

type Go = Box<dyn Fn()>;

/// A room that says why there is nothing in it, and has at most one thing to do about it. For
/// `Failed` without a button of its own, give ("", f): it is called "Try again".
pub fn void(k: Void, title: &str, what: &str, go: Option<(&str, Go)>) -> gtk::Box {
    let g = group("", "");
    g.root.add_css_class("k-void");
    let sign = match k {
        Void::Empty => "plus",
        Void::NotHere => "info",
        Void::NoRight => "lock",
        Void::Failed => "warn",
    };
    let row = Row::new(Sign::Glyph(sign), title, what);
    if k == Void::Failed {
        row.add_css_class("k-failed");
    }
    if let Some((verb, f)) = go {
        let b = button(if verb.is_empty() { tr("kit.again") } else { verb });
        b.connect_clicked(move |_| f());
        row.end_named(&b, None);
    }
    g.add(&row);
    g.root
}

/// The same with the program's own words in a fold.
pub fn failed(title: &str, what: &str, program: &str, again: Option<Go>) -> gtk::Box {
    let b = void(Void::Failed, title, what, again.map(|f| ("", f)));
    if !program.is_empty() {
        let f = fold(tr("kit.said"), "");
        let t = widgets::tech(program, &["k-log"]);
        t.set_selectable(true);
        f.add(&t);
        b.append(&f.row);
    }
    b
}

/// Room for `rows` rows that are being read: still outlines after a moment, a spinner after a while.
pub fn loading(rows: usize) -> gtk::Box {
    let g = group("", "");
    g.root.add_css_class("k-loading");
    g.root.set_opacity(0.0);
    let mut last = None;
    for i in 0..rows {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class("k-bone-row");
        let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
        t.add_css_class("k-tile");
        t.set_valign(gtk::Align::Center);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_valign(gtk::Align::Center);
        for (n, w) in [(0, [9.0, 7.0, 8.0][i % 3]), (1, [15.0, 17.0, 13.0][i % 3])] {
            let l = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            l.add_css_class(if n == 0 { "k-bone" } else { "k-bone-2" });
            l.set_halign(gtk::Align::Start);
            l.set_size_request(crate::theme::rem(w), -1);
            v.append(&l);
        }
        b.append(&t);
        b.append(&v);
        g.add(&b);
        last = Some(b);
    }
    g.root.update_state(&[gtk::accessible::State::Busy(true)]);
    g.root.update_property(&[gtk::accessible::Property::Label(tr("common.loading"))]);
    // (what is there within the first moment comes without a flash before it)
    let w = g.root.downgrade();
    glib::timeout_add_local_once(Duration::from_millis(300), move || {
        if let Some(b) = w.upgrade() {
            b.set_opacity(1.0);
        }
    });
    // (longer than usual: at the end of the last row, so that nothing moves)
    let w = last.map(|b| b.downgrade());
    glib::timeout_add_local_once(Duration::from_secs(3), move || {
        if let Some(b) = w.and_then(|w| w.upgrade()) {
            let s = adw::Spinner::new();
            s.set_hexpand(true);
            s.set_halign(gtk::Align::End);
            s.set_valign(gtk::Align::Center);
            s.add_css_class("k-spin");
            b.append(&s);
        }
    });
    g.root
}

/// Read off the window's thread, then build; `none` when there is nothing to ask.
pub fn when_read<R: Send + 'static>(st: &Rc<Studio>, rows: usize, read: impl FnOnce() -> Option<R> + Send + 'static, fill: impl FnOnce(&Rc<Studio>, &gtk::Box, R) + 'static, none: impl FnOnce() -> gtk::Box + 'static) -> gtk::Box {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let wait = loading(rows);
    holder.append(&wait);
    let (w, h) = (Rc::downgrade(st), holder.downgrade());
    st.spawn(async move {
        let r = crate::engine::bg(read).await;
        let (Some(st), Some(holder)) = (w.upgrade(), h.upgrade()) else { return };
        // (another page may be open by now)
        if holder.root().is_none() {
            return;
        }
        holder.remove(&wait);
        match r {
            Some(r) => fill(&st, &holder, r),
            None => holder.append(&none()),
        }
    });
    holder
}

// ---------------------------------------------------------------------------------- the page

/// The heading, under it the groups in as many columns as fit, at the end what leads elsewhere.
pub struct Page {
    pub root: gtk::ScrolledWindow,
    body: gtk::Box,
    end: gtk::Box,
    now: RefCell<Option<Cols>>,
}

pub fn page(st: &Rc<Studio>, s: &Rc<Status>) -> Page {
    let all = gtk::Box::new(gtk::Orientation::Vertical, 0);
    all.add_css_class("pg");
    all.add_css_class("k-page");
    all.append(&s.root);
    let (body, end) = (gtk::Box::new(gtk::Orientation::Vertical, 0), gtk::Box::new(gtk::Orientation::Vertical, 0));
    all.append(&body);
    all.append(&end);
    let root = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&all).vexpand(true).build();
    root.add_css_class("shelf-in");
    st.keep(s.clone());
    Page { root, body, end, now: RefCell::default() }
}

impl Page {
    /// A group. Groups fill the columns one after the other, as they are read.
    pub fn put(&self, w: &impl IsA<gtk::Widget>) {
        let mut now = self.now.borrow_mut();
        let c = now.get_or_insert_with(|| {
            let c = Cols::with(500, 3, 18);
            c.add_css_class("k-cols");
            self.body.append(&c);
            c
        });
        c.append(w);
    }

    /// Over all columns: a drawing, a shelf of looks, a long list.
    pub fn wide(&self, w: &impl IsA<gtk::Widget>) {
        self.now.take();
        w.add_css_class("k-wide");
        self.body.append(w);
    }

    /// Always under everything else.
    pub fn last(&self, w: &impl IsA<gtk::Widget>) {
        self.end.append(w);
    }

    /// Take everything away but the heading.
    pub fn clear(&self) {
        self.now.take();
        widgets::clear(&self.body);
        widgets::clear(&self.end);
    }

    pub fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
}

/// Search or a link asked for a place on this page: go there, open what it is folded in, ring it,
/// and give it the focus. Called when the page is filled.
pub fn arrive(st: &Rc<Studio>, p: &Page) {
    if let Some(id) = st.take_at() {
        arrive_at(&p.root, &id);
    }
}

/// Something is ringed already.
pub fn has_arrived(under: &impl IsA<gtk::Widget>) -> bool {
    fn ringed(w: &gtk::Widget) -> bool {
        w.has_css_class("found") || std::iter::successors(w.first_child(), |c| c.next_sibling()).any(|c| ringed(&c))
    }
    ringed(under.upcast_ref())
}

/// The same for a place whose id is known. False: it is not there.
pub fn arrive_at(under: &impl IsA<gtk::Widget>, id: &str) -> bool {
    let Some(w) = named(under.upcast_ref(), &super::at_name(id)) else { return false };
    ring(w);
    true
}

/// The same for the row or the group with this name on it (a row stands before a heading).
pub fn arrive_named(under: &impl IsA<gtk::Widget>, name: &str) -> bool {
    fn look(w: &gtk::Widget, is: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
        if is(w) {
            return Some(w.clone());
        }
        std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| look(&c, is))
    }
    let under = under.upcast_ref();
    let row = look(under, &|w| w.get_visible() && w.downcast_ref::<Row>().is_some_and(|r| r.name() == name));
    // (a group's title stands in its head, the head in the room)
    let head = || look(under, &|w| (w.has_css_class("k-h") || w.has_css_class("room-h")) && w.downcast_ref::<gtk::Label>().is_some_and(|l| widgets::plain(&l.text()) == name));
    let Some(w) = row.or_else(|| head().and_then(|h| h.ancestor(gtk::Box::static_type())).map(|h| h.parent().filter(|_| h.has_css_class("k-head")).unwrap_or(h))) else { return false };
    ring(w);
    true
}

/// Open what it is folded in, ring it for a while, and give it the focus.
fn ring(w: gtk::Widget) {
    // (a fold that is asked for by name is opened too)
    let mut up = Some(w.clone());
    while let Some(p) = up {
        if let Some(r) = p.downcast_ref::<Row>() {
            r.open(true);
        }
        up = p.parent();
    }
    w.add_css_class("found");
    // (what was opened needs a moment until it has its height)
    let (weak, tries) = (w.downgrade(), Cell::new(0));
    glib::timeout_add_local(Duration::from_millis(90), move || {
        // (the page may be left again by now)
        let Some(w) = weak.upgrade().filter(|w| w.root().is_some()) else { return glib::ControlFlow::Break };
        crate::shelf::show(&w);
        if tries.replace(tries.get() + 1) < 2 {
            return glib::ControlFlow::Continue;
        }
        crate::tab::step(w.upcast_ref(), gtk::DirectionType::TabForward);
        let weak = w.downgrade();
        glib::timeout_add_local_once(Duration::from_secs(4), move || {
            if let Some(w) = weak.upgrade() {
                w.remove_css_class("found");
            }
        });
        glib::ControlFlow::Break
    });
}

fn named(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if w.widget_name() == name {
        return Some(w.clone());
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(f) = named(&x, name) {
            return Some(f);
        }
        c = x.next_sibling();
    }
    None
}
