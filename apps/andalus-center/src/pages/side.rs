//! The room under "At hand" on Home: what happened lately (lately.rs) and now and then one offer
//! (suggest.rs). Who is new here has "Begin here" in its place. Empty, it is open court.
use super::home::{heading, room, short};
use super::lately::{self, Item};
use crate::engine::{self, TState};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::kit::*;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label};
use adw::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// In `Settings::begun`: it has ended for good.
const ENDED: &str = "all";
/// The lines of "Begin here": id, sign, name, sentence, page.
const BEGIN: [(&str, &str, &str, &str, &str); 3] = [("windows", "window", "wn.card", "h7.b_windows", "windows"), ("look", "look", "h7.b_look", "h7.b_look_d", "center-look"), ("map", "find", "h7.b_map", "h7.b_map_d", "map")];

fn remember(st: &Studio, f: impl FnOnce(&mut crate::config::Settings)) {
    f(&mut st.settings.borrow_mut());
    st.settings.borrow().save();
}

/// The lines of "Begin here" still to show. `changes`: how many were made here and are in effect;
/// `setup`: the first of them was the setup's.
fn to_begin(s: &crate::config::Settings, changes: usize, setup: bool) -> Vec<&'static str> {
    if !s.order_known || s.begun.iter().any(|b| b == ENDED) || changes > usize::from(setup) {
        return vec![];
    }
    BEGIN.iter().map(|b| b.0).filter(|id| !s.begun.iter().any(|b| b == id) && !(*id == "windows" && s.windows_hidden)).collect()
}

/// How many lines of "Lately" there is room for.
fn lines(w: Width, offer: bool) -> usize {
    match w {
        Width::Small => 1,
        Width::Normal => 3 - usize::from(offer),
        Width::Wide => 3,
        Width::Widest => 6,
    }
}

struct Side {
    root: gtk::Box,
    begin: gtk::Box,
    begin_head: gtk::Box,
    begin_over: gtk::Overlay,
    begin_lines: gtk::Box,
    away: gtk::Button,
    head: gtk::Label,
    rows: gtk::Box,
    ranks: RefCell<Vec<(usize, gtk::Widget)>>,
    /// what the rows say
    shown: RefCell<Vec<Item>>,
    offer: gtk::Box,
    face: RefCell<Option<Face>>,
    /// read, so that what is empty is known to be
    known: Cell<bool>,
    needs: Cell<usize>,
    /// "Undo" that was pressed, while it is under way
    undoing: RefCell<Option<gtk::Button>>,
}

impl Side {
    /// What of it is there, in a window of this width.
    fn arrange(&self, w: Width) {
        let small = w == Width::Small;
        let begins = self.begin_lines.first_child().is_some();
        let offers = self.offer.first_child().is_some();
        // (small: there is one place, and on its day it is the offer's)
        let n = if begins || (small && offers) { 0 } else { lines(w, offers) };
        if let Some(f) = self.face.borrow().as_ref() {
            f.fit(small);
        }
        let mut any = false;
        for (rank, x) in self.ranks.borrow().iter() {
            // (small: the first that there is)
            let here = if small { n > 0 && !any && self.ranks.borrow().iter().all(|(r, _)| r >= rank) } else { *rank < n };
            x.set_visible(here);
            any |= here;
        }
        self.begin.set_visible(begins);
        self.begin_head.set_visible(!small);
        // one line then, and its × on the end of it
        let over = self.away.parent().as_ref() == Some(self.begin_over.upcast_ref());
        if small && !over {
            self.begin_head.remove(&self.away);
            self.begin_over.add_overlay(&self.away);
        } else if !small && over {
            self.begin_over.remove_overlay(&self.away);
            self.begin_head.append(&self.away);
        }
        let mut line = self.begin_lines.first_child();
        let mut first = true;
        while let Some(c) = line {
            line = c.next_sibling();
            c.set_visible(!small || first);
            first = false;
        }
        self.head.set_visible(!begins && !small && (any || !self.known.get()));
        self.offer.set_visible(offers);
        // (in a small window what waits needs the height more)
        let there = begins || any || offers || !self.known.get();
        self.root.set_visible(!small || (there && self.needs.get() < 2));
        // (with nothing in it, it is open court: the room above keeps its own height)
        if there { self.root.add_css_class("room") } else { self.root.remove_css_class("room") }
    }
}

/// The room, and what tells it how many things wait.
pub fn build(st: &Rc<Studio>) -> (gtk::Widget, Rc<dyn Fn(usize)>) {
    let vertical = || gtk::Box::new(gtk::Orientation::Vertical, 0);
    let away = gtk::Button::builder().child(&Glyph::new("win-close", 16)).tooltip_text(tr("wn.card_no")).halign(gtk::Align::End).valign(gtk::Align::Center).build();
    away.add_css_class("put-away");
    away.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("wn.card_no"), tr("h7.begin")))]);
    let s = Rc::new(Side {
        root: room(),
        begin: vertical(),
        begin_head: gtk::Box::new(gtk::Orientation::Horizontal, 0),
        begin_over: gtk::Overlay::new(),
        begin_lines: vertical(),
        away,
        head: heading(tr("h7.lately")),
        rows: vertical(),
        ranks: RefCell::default(),
        shown: RefCell::default(),
        offer: vertical(),
        face: RefCell::default(),
        known: Cell::new(false),
        needs: Cell::new(0),
        undoing: RefCell::default(),
    });
    s.root.add_css_class("lately");
    s.begin.add_css_class("begin");
    s.begin_lines.add_css_class("begin-lines");
    let h = heading(tr("h7.begin"));
    h.set_hexpand(true);
    s.begin_head.append(&h);
    s.begin_head.append(&s.away);
    s.begin.append(&s.begin_head);
    s.begin_over.set_child(Some(&s.begin_lines));
    s.begin.append(&s.begin_over);
    s.offer.add_css_class("offer");
    s.offer.set_vexpand(true);
    s.offer.set_valign(gtk::Align::End);
    for x in [s.begin.upcast_ref::<gtk::Widget>(), s.head.upcast_ref(), s.rows.upcast_ref(), s.offer.upcast_ref()] {
        s.root.append(x);
    }
    st.keep(s.clone());
    let (w, me) = (Rc::downgrade(st), Rc::downgrade(&s));
    s.away.connect_clicked(move |_| {
        if let (Some(st), Some(s)) = (w.upgrade(), me.upgrade()) {
            remember(&st, |x| x.begun = vec![ENDED.into()]);
            widgets::clear(&s.begin_lines);
            s.arrange(theme::width());
        }
    });
    let me = Rc::downgrade(&s);
    theme::follow(&s.root, move |w| {
        if let Some(s) = me.upgrade() {
            s.arrange(w);
        }
    });
    fill(st, &s, true);
    // (something was changed at once, here or by its Undo)
    let (w, me) = (Rc::downgrade(st), Rc::downgrade(&s));
    crate::now::listen(st, &s.root, move || {
        if let (Some(st), Some(s)) = (w.upgrade(), me.upgrade()) {
            if s.known.get() {
                fill(&st, &s, false);
            }
        }
    });
    let me = Rc::downgrade(&s);
    let needs = move |n| {
        if let Some(s) = me.upgrade() {
            if s.needs.replace(n) != n {
                s.arrange(theme::width());
            }
        }
    };
    (s.root.clone().upcast(), Rc::new(needs))
}

/// What is there, read anew; `first`: with it what stands under it.
fn fill(st: &Rc<Studio>, s: &Rc<Side>, first: bool) {
    let (w, me) = (Rc::downgrade(st), Rc::downgrade(s));
    let mut days = st.settings.borrow().disk_days.clone();
    let today = crate::suggest::today();
    st.spawn(async move {
        let (l, days, setup) = engine::bg(move || {
            // (one number a day: the first time Home is opened)
            if let Some(used) = (!days.contains_key(&today)).then(super::dashinfo::system_used).flatten() {
                lately::keep(&mut days, today, used);
            }
            (lately::read(6, &days), days, crate::config::last_profile().is_some())
        })
        .await;
        let (Some(st), Some(s)) = (w.upgrade(), me.upgrade()) else { return };
        if st.settings.borrow().disk_days != days {
            remember(&st, |x| x.disk_days = days);
        }
        widgets::clear(&s.begin_lines);
        let begin = to_begin(&st.settings.borrow(), l.changes, setup);
        for (id, icon, name, what, page) in BEGIN.iter().filter(|b| begin.contains(&b.0)) {
            let b = link_row(&st, Sign::Glyph(icon), tr(name), tr(what), To::Page(page, None));
            let (w, id) = (Rc::downgrade(&st), id.to_string());
            b.connect_clicked(move |b| {
                if let Some(st) = w.upgrade() {
                    remember(&st, |x| x.begun.push(id.clone()));
                }
                b.set_sensitive(false);
            });
            s.begin_lines.append(&b);
        }
        // (undone again, the first change does not bring it back)
        let ends = begin.is_empty() && !st.settings.borrow().begun.iter().any(|b| b == ENDED);
        if ends {
            remember(&st, |x| x.begun = vec![ENDED.into()]);
        }
        if *s.shown.borrow() != l.items {
            widgets::clear(&s.rows);
            let new = l.items.iter().map(|i| {
                let row = line(&st, &s, i);
                s.rows.append(&row);
                (i.rank, row.upcast())
            });
            s.ranks.replace(new.collect());
            s.shown.replace(l.items);
            s.undoing.replace(None);
        } else if !crate::now::at_work(&st) {
            // (it did not work, and that was said)
            s.undone();
        }
        s.known.set(true);
        s.arrange(theme::width());
        if !first {
            return;
        }
        if !st.settings.borrow().order_known {
            moved(&st, &s);
        } else if begin.is_empty() {
            offer(&st, &s);
        }
    });
}

fn line(st: &Rc<Studio>, s: &Rc<Side>, i: &Item) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("change");
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    let l = label(&i.line, &[]);
    l.set_lines(2);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_tooltip_text(Some(&i.all));
    t.append(&l);
    t.append(&short(&i.under, "thing-sub"));
    row.append(&t);
    if let Some(run) = i.run.clone() {
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.append(&Glyph::new("undo", 17));
        inner.append(&gtk::Label::new(Some(tr("home.undo"))));
        let u = gtk::Button::builder().child(&inner).valign(gtk::Align::Center).build();
        u.add_css_class("ledge");
        u.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("home.undo"), i.line))]);
        let (w, me) = (Rc::downgrade(st), Rc::downgrade(s));
        u.connect_clicked(move |u| {
            let (Some(st), Some(s)) = (w.upgrade(), me.upgrade()) else { return };
            // (it is seen at once that it was pressed: the run is read first, then it goes back)
            u.set_sensitive(false);
            s.undoing.replace(Some(u.clone()));
            let me = me.clone();
            super::center::undo_then(&st, run.clone(), move |at_once| {
                if let Some(s) = me.upgrade().filter(|_| !at_once) {
                    s.undone();
                }
            });
        });
        row.append(&u);
    }
    row
}

// ------------------------------------------------------------------------------------- one offer

struct Stone<'a> {
    icon: &'static str,
    name: &'a str,
    what: &'a str,
    /// what a press does, when that is more than to look at it
    does: Option<&'static str>,
    tip: Option<String>,
    /// the × in words
    no: &'static str,
}

/// The words on the stone of an offer: in a small window they are two lines, and its heading is one
/// of them.
struct Face {
    head: gtk::Box,
    name: (gtk::Label, String),
    what: (gtk::Label, String),
    does: Option<gtk::Label>,
}

impl Face {
    fn fit(&self, small: bool) {
        let ((nl, name), (wl, what)) = (&self.name, &self.what);
        self.head.set_visible(!small);
        nl.set_text(&if small { trf("h7.offer_name", &[name]) } else { name.clone() });
        if let Some(d) = &self.does {
            d.set_visible(!small);
        }
        wl.set_text(&match self.does.as_ref().filter(|_| small) {
            Some(d) => trf("h7.two", &[what, &d.text()]),
            None => what.clone(),
        });
    }
}

/// A raised stone that leads somewhere, and beside it an ×: a press on one is never the other.
fn stone(s: &Rc<Side>, x: Stone, press: impl Fn() + 'static, no: impl Fn() + 'static) -> (gtk::Box, [gtk::Label; 2], Option<gtk::Label>) {
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    inner.append(&Glyph::new(x.icon, 20));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_valign(gtk::Align::Center);
    words.set_hexpand(true);
    // (the whole sentence: it is what one decides by)
    let said = [label(x.name, &["rec-name"]), label(x.what, &["rec-what"])];
    said.iter().for_each(|l| words.append(l));
    let does = x.does.map(|d| label(d, &["rec-does"]));
    if let Some(d) = &does {
        words.append(d);
    }
    inner.append(&words);
    let b = gtk::Button::builder().child(&inner).build();
    b.add_css_class("ledge");
    b.add_css_class("rec");
    b.set_tooltip_text(x.tip.as_deref());
    let what = [x.what, x.does.unwrap_or("")].join(" ");
    b.update_property(&[gtk::accessible::Property::Label(x.name), gtk::accessible::Property::Description(what.trim())]);
    b.connect_clicked(move |_| press());
    b.set_hexpand(true);
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    cell.add_css_class("rec-cell");
    cell.append(&b);
    // (as high as the stone: Tab goes by the middle of things, and the offer comes first)
    let c = gtk::Button::builder().child(&Glyph::new("win-close", 14)).tooltip_text(x.no).build();
    c.add_css_class("put-away");
    c.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", x.no, x.name))]);
    let gone = s.gone();
    c.connect_clicked(move |_| {
        no();
        gone();
    });
    cell.append(&c);
    (cell, said, does)
}

impl Side {
    /// "Undo" can be pressed again.
    fn undone(&self) {
        if let Some(b) = self.undoing.take() {
            b.set_sensitive(true);
        }
    }

    /// What takes the offer away.
    fn gone(self: &Rc<Self>) -> impl Fn() + Clone + 'static {
        let me = Rc::downgrade(self);
        move || {
            let Some(s) = me.upgrade() else { return };
            if theme::width() == Width::Small {
                // (the last change has its place again)
                s.face.replace(None);
                widgets::clear(&s.offer);
                return s.arrange(Width::Small);
            }
            // (its height stays: what stands above it does not move under the pointer)
            s.offer.set_opacity(0.0);
            s.offer.set_sensitive(false);
            s.offer.set_can_target(false);
            if s.rows.first_child().is_none() {
                s.root.remove_css_class("room");
            }
        }
    }
}

/// For people who knew the places before 0.18: said once, in the offer's place.
fn moved(st: &Rc<Studio>, s: &Rc<Side>) {
    let known = |st: &Rc<Studio>| {
        let w = Rc::downgrade(st);
        move |go: bool| {
            if let Some(st) = w.upgrade() {
                // (who knew the old places does not begin here)
                remember(&st, |x| (x.order_known, x.begun) = (true, vec![ENDED.into()]));
                if go {
                    st.go("map");
                }
            }
        }
    };
    let (yes, no) = (known(st), known(st));
    let x = Stone { icon: "help", name: tr("or.moved"), what: tr("h7.moved_d"), does: None, tip: Some(tr("or.moved_d").into()), no: tr("wn.card_no") };
    s.offer.append(&stone(s, x, move || yes(true), move || no(false)).0);
    s.arrange(theme::width());
}

/// A setting that is not on here, at most one a day: to look at, to put away for good, or "not now".
fn offer(st: &Rc<Studio>, s: &Rc<Side>) {
    if st.settings.borrow().suggest.off {
        return;
    }
    let me = Rc::downgrade(s);
    st.with_ctx(move |st, ctx| {
        let (st2, ctx) = (st.clone(), ctx.clone());
        st.spawn(async move {
            let left = super::tweaks::recommended_left(&ctx).await;
            let Some(s) = me.upgrade() else { return };
            let had = crate::config::last_profile().map(|p| p.tweaks).unwrap_or_default();
            let before = st2.settings.borrow().suggest.clone();
            let id = st2.settings.borrow_mut().suggest.now(&left, &had, crate::suggest::today());
            if st2.settings.borrow().suggest != before {
                st2.settings.borrow().save();
            }
            if let Some(t) = id.and_then(|id| ctx.tweak(&id)) {
                put_offer(&st2, &s, t);
            }
        });
    });
}

fn put_offer(st: &Rc<Studio>, s: &Rc<Side>, t: &andalus_core::tweaks::Tweak) {
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let title = heading(tr("h7.offer"));
    title.set_hexpand(true);
    top.append(&title);
    let later = gtk::Button::with_label(tr("home.sug_later"));
    later.add_css_class("flat");
    later.add_css_class("more-link");
    top.append(&later);
    s.offer.append(&top);
    let (w, gone) = (Rc::downgrade(st), s.gone());
    later.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            remember(&st, |x| x.suggest.later());
            gone();
        }
    });
    let l = crate::i18n::lang();
    // (a name that does not say what it is for stands behind, in the tooltip)
    let (name, what) = crate::suggest::words(&t.id).map_or_else(|| (t.name_in(l).to_string(), t.description_in(l).to_string()), |(n, d)| (n.to_string(), d.to_string()));
    let at_once = crate::now::can_be_now(st, &t.id);
    let x = Stone { icon: "tune", name: &name, what: &what, does: at_once.then(|| tr("h7.at_once")), tip: Some(format!("{}\n{}", t.name_in(l), t.description_in(l))), no: tr("home.sug_no") };
    let (w, id, title) = (Rc::downgrade(st), t.id.clone(), name.clone());
    let press = move || {
        let Some(st) = w.upgrade() else { return };
        if crate::now::can_be_now(&st, &id) {
            crate::now::do_now(&st, std::slice::from_ref(&id), true);
        } else {
            super::tweaks::review(&st, vec![id.clone()], &title);
        }
    };
    let (w, id) = (Rc::downgrade(st), t.id.clone());
    let no = move || {
        if let Some(st) = w.upgrade() {
            remember(&st, |x| x.suggest.put_away(&id));
        }
    };
    let (cell, [name_l, what_l], does) = stone(s, x, press, no);
    s.face.replace(Some(Face { head: top, name: (name_l, name), what: (what_l, what), does }));
    // (turned on, here or elsewhere, it is no offer any more)
    let (w, id, gone) = (Rc::downgrade(st), t.id.clone(), s.gone());
    crate::now::listen(st, &cell, move || {
        if w.upgrade().is_some_and(|st| !crate::now::busy(&st, &id) && st.ctx.borrow().as_ref().is_some_and(|c| c.state(&id) == TState::Applied)) {
            gone();
        }
    });
    s.offer.append(&cell);
    s.arrange(theme::width());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;

    #[test]
    fn who_begins_and_who_does_not() {
        let new = Settings { order_known: true, ..Settings::default() };
        assert_eq!(to_begin(&new, 0, false), ["windows", "look", "map"]);
        assert_eq!(to_begin(&new, 1, true).len(), 3, "the setup's own changes do not end it");
        assert!(to_begin(&new, 1, false).is_empty() && to_begin(&new, 2, true).is_empty());
        assert!(to_begin(&Settings::default(), 0, false).is_empty(), "somebody who knew it before");
        assert_eq!(to_begin(&Settings { begun: vec!["look".into()], windows_hidden: true, ..new.clone() }, 0, false), ["map"]);
        assert!(to_begin(&Settings { begun: vec![ENDED.into()], ..new }, 0, false).is_empty());
    }
}
