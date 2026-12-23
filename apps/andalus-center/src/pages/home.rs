//! The home page's column, beside the machine: one headline, what waits for the user (numbered as
//! on the drawing) with its button, and the last change with Undo. Everything else is one step
//! away in "All checks" (pages/dashboard.rs, which also does the checking).
use super::dashboard::{self, Act, Board, Check};
use crate::engine::{self, Level};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, trn};
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::shape::Part;
use std::collections::BTreeMap;
use std::rc::Rc;

/// What is told about the checks elsewhere: the numbers on the drawing.
pub type Marks = Rc<dyn Fn(&[(Part, u32)])>;

/// Whether a check waits for the user: a problem, or an important update. (Ordinary updates come
/// every day here; they are mentioned, not counted.)
fn waits(c: &Check) -> bool {
    matches!(c.level, Some(Level::Warn | Level::Fail)) || (c.act == Some(Act::Update) && dashboard::place(c) == 2)
}

/// Where on the machine a check belongs.
fn part_of(id: &str) -> Option<Part> {
    match id {
        "0-restart" | "1-updates-imp" | "7-microcode" => Some(Part::Cpu),
        "3-snapshots" | "4-disk" => Some(Part::Disk),
        "6-drivers" => Some(Part::Gpu),
        _ => None,
    }
}

/// The numbered diamond, as on the drawing.
fn mark(n: usize) -> gtk::Widget {
    let l = gtk::Label::new(Some(&n.to_string()));
    l.add_css_class("mark-n");
    let b = gtk::CenterBox::new();
    b.set_center_widget(Some(&l));
    b.add_css_class("mark");
    b.set_size_request(24, 24);
    b.set_valign(gtk::Align::Start);
    b.set_halign(gtk::Align::Center);
    b.upcast()
}

/// One thing that waits. `roomy`: the button under the text, else beside it; `short`: the title
/// only (the rest is in "All checks" and in the tooltip).
fn need(board: &Rc<Board>, n: usize, c: &Check, roomy: bool, short: bool) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    r.add_css_class("need");
    r.append(&mark(n));
    let t = gtk::Box::new(gtk::Orientation::Vertical, 2);
    t.set_hexpand(true);
    t.append(&label(&c.title, &["need-title"]));
    let button = c.act.as_ref().and_then(|a| board.button(a));
    if let Some(b) = &button {
        b.set_valign(gtk::Align::Center);
        if n == 1 {
            b.add_css_class("suggested-action");
        }
    }
    let sub = label(&c.sub, &["need-sub"]);
    sub.set_visible(!short && !c.sub.trim().is_empty());
    if short {
        r.set_tooltip_text(Some(&c.sub));
    }
    sub.set_hexpand(true);
    t.append(&sub);
    r.append(&t);
    if let Some(b) = button {
        if roomy {
            b.set_halign(gtk::Align::Start);
            b.set_margin_top(8);
            t.append(&b);
        } else {
            r.append(&b);
        }
    }
    r
}

/// A line without a number: fine, or just to know.
fn quiet(icon: &str, title: &str, sub: &str) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    r.add_css_class("fine");
    let g = Glyph::new(icon, 21);
    g.set_valign(gtk::Align::Start);
    r.append(&g);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.append(&label(title, &[]));
    if !sub.is_empty() {
        t.append(&label(sub, &["need-sub"]));
    }
    r.append(&t);
    r
}

pub fn column(st: &Rc<Studio>, marks: Marks) -> gtk::Widget {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.add_css_class("side");
    let title = label(tr("home.checking"), &["home-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    let sub = label("", &["home-sub"]);
    sub.set_visible(false);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // an overheated part comes before everything else (pages/machine.rs fills it)
    let alarm = gtk::Box::new(gtk::Orientation::Vertical, 0);
    alarm.set_widget_name("alarm");
    let more = gtk::Button::builder().label(tr("home.all")).halign(gtk::Align::Start).build();
    more.add_css_class("flat");
    more.add_css_class("more-link");
    let w = Rc::downgrade(st);
    more.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("status");
        }
    });
    let last = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    last.add_css_class("last");
    last.set_vexpand(true);
    last.set_valign(gtk::Align::End);
    last.set_visible(false);
    for x in [alarm.upcast_ref::<gtk::Widget>(), title.upcast_ref(), sub.upcast_ref(), rows.upcast_ref(), more.upcast_ref(), last.upcast_ref()] {
        col.append(x);
    }
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&col).build();
    sc.set_margin_top(crate::studio::TOP);

    let w = Rc::downgrade(st);
    let show = move |board: &Rc<Board>, checks: &BTreeMap<&'static str, Check>| {
        let Some(st) = w.upgrade() else { return };
        let mut v: Vec<(&&str, &Check)> = checks.iter().collect();
        v.sort_by_key(|(_, c)| dashboard::place(c));
        let needs: Vec<_> = v.iter().filter(|(_, c)| waits(c)).collect();
        let pending = v.iter().any(|(_, c)| c.level.is_none());
        let n = needs.len();
        let failed = needs.iter().any(|(_, c)| c.level == Some(Level::Fail));
        title.set_text(&if n > 0 {
            trn(if failed { "home.attention" } else { "home.waiting" }, n, &[])
        } else if pending {
            tr("home.checking").to_string()
        } else {
            tr("home.fine").to_string()
        });
        let at = board.checked_at();
        let when = if at.is_empty() { String::new() } else { trf("home.checked", &[&ltr(&at)]) };
        sub.set_text(&[tr("home.fine_d"), &when].join(" "));
        sub.set_visible(n == 0 && !pending);
        widgets::clear(&rows);
        let small = st.win.width() > 0 && (st.win.width() < crate::column::NARROW || st.win.height() < 760);
        let mut on: Vec<(Part, u32)> = vec![];
        for (i, (id, c)) in needs.iter().enumerate() {
            rows.append(&need(board, i + 1, c, n <= 3 && !small, small));
            if let Some(p) = part_of(id) {
                on.push((p, i as u32 + 1));
            }
        }
        for (id, c) in &v {
            let updates = **id == "1-updates" && c.act == Some(Act::Update);
            if updates && !waits(c) {
                let r = quiet("arrow", &c.title, &c.sub);
                if let Some(b) = board.button(&Act::Update) {
                    b.set_valign(gtk::Align::Center);
                    r.append(&b);
                }
                rows.append(&r);
            } else if n == 0 && c.level == Some(Level::Ok) {
                rows.append(&quiet("check", &c.title, ""));
            }
        }
        marks(&on);
        st.set_needs(n);
    };
    let st2 = st.clone();
    let hold = gtk::Box::new(gtk::Orientation::Vertical, 0);
    hold.append(&sc);
    sc.set_vexpand(true);
    // the context first (what is installed, the drivers), then the checks
    st.with_ctx(move |st, ctx| {
        let b = dashboard::checks(st, ctx, Box::new(show));
        st.keep(b);
    });
    last_change(&st2, &last);
    hold.upcast()
}

/// "Last change, 2 hours ago" with Undo: the newest run that is still in effect.
fn last_change(st: &Rc<Studio>, b: &gtk::Box) {
    let (st, b) = (st.clone(), b.clone());
    st.clone().spawn(async move {
        let (runs, journal, (undos, undone)) = engine::bg(|| (apply::runs(), apply::read_journal(), apply::undo_records())).await;
        let Some(run) = runs.into_iter().find(|r| !undos.contains(r) && !undone.contains(r)) else { return };
        let n = journal.iter().filter(|e| e.run == run).count();
        if n == 0 {
            return;
        }
        let secs = run.parse::<i64>().ok().map(|t| (gtk::glib::real_time() / 1_000_000 - t).max(0));
        let when = secs.map(dashboard::ago).unwrap_or_else(|| widgets::date(&run));
        let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
        t.set_hexpand(true);
        t.append(&label(&trf("home.last", &[&when]), &["need-sub"]));
        t.append(&label(&trn("home.changes", n, &[]), &[]));
        b.append(&t);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.append(&Glyph::new("undo", 17));
        inner.append(&gtk::Label::new(Some(tr("home.undo"))));
        let u = gtk::Button::builder().child(&inner).valign(gtk::Align::Center).build();
        u.add_css_class("pill");
        u.update_property(&[gtk::accessible::Property::Label(tr("home.undo"))]);
        let w = Rc::downgrade(&st);
        u.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                super::center::confirm_undo(&st, run.clone());
            }
        });
        b.append(&u);
        b.set_visible(true);
    });
}
