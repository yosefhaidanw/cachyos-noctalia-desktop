//! "Starts with the PC", under Performance: what opens by itself at login, what it is, the memory it
//! uses now, and a switch for each (andalus_core::startup has the rules and the undo). The parts of
//! the desktop are shown below, without a switch. Nothing that runs is stopped or started here.
use super::home::heading;
use super::machine::memory;
use super::part::{has_picture, way};
use crate::court::Basin;
use crate::engine;
use crate::i18n::{lang, tr, trf};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{self, Usage};
use andalus_core::startup::{self, Held, Program, Switched};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The memory is read again this often while the page is looked at.
const EVERY: Duration = Duration::from_secs(4);

pub fn load_css() {
    theme::sheet(include_str!("../startup.css"), 15);
}

fn picture(p: &Program, size: i32) -> gtk::Widget {
    let size = if theme::width() == Width::Widest { size * 3 / 2 } else { size };
    let icon: Option<gio::Icon> = p.icon.as_ref().and_then(|i| if i.starts_with('/') { std::path::Path::new(i).exists().then(|| gio::FileIcon::new(&gio::File::for_path(i)).upcast()) } else { Some(gio::ThemedIcon::new(i).upcast()) });
    let w: gtk::Widget = match icon.filter(has_picture) {
        Some(i) => {
            let i = gtk::Image::from_gicon(&i);
            i.set_pixel_size(size);
            i.upcast()
        }
        None => widgets::monogram(&p.name, size).upcast(),
    };
    w.set_accessible_role(gtk::AccessibleRole::Presentation);
    // (a frame of its own: the space beside it must not come out of the picture's size)
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("su-pic");
    b.set_valign(gtk::Align::Center);
    b.append(&w);
    b.upcast()
}

/// Small programs in MB: "0.0 GB" would say nothing.
fn size(b: u64) -> String {
    if b < 1 << 30 { stat_text(&format!("{} MB", (b >> 20).max(1))) } else { memory(b) }
}

/// "≈" where a part of it could only be read with what it shares with others.
fn amount(u: &Usage) -> String {
    let v = if u.bytes == 0 { memory(0) } else { size(u.bytes) };
    if u.exact { v } else { stat_text(&trf("su.about", &[&v.trim_matches('\u{200e}')])) }
}

struct Row {
    p: Program,
    root: gtk::Box,
    switch: gtk::Switch,
    bytes: gtk::Label,
    word: gtk::Label,
    now: Cell<Option<Usage>>,
}

impl Row {
    fn set(&self, u: Option<Usage>) {
        self.now.set(u);
        self.bytes.set_text(&u.as_ref().map(amount).unwrap_or_default());
        self.bytes.set_visible(u.is_some());
        self.word.set_text(match u {
            Some(_) => tr("su.runs"),
            None if self.p.gone => tr("su.gone"),
            None if self.p.inside => tr("su.inside"),
            None if self.p.waits => tr("su.waits"),
            None => tr("su.not_now"),
        });
    }

    fn look(&self, on: bool) {
        if on { self.root.remove_css_class("off") } else { self.root.add_css_class("off") }
    }
}

/// The room beside the list: what they use together, and what a switch does.
struct Side {
    basin: Basin,
    sum: gtk::Label,
    of: gtk::Label,
    on: gtk::Label,
    total: Option<u64>,
}

struct Page {
    st: std::rc::Weak<Studio>,
    rows: RefCell<Vec<Rc<Row>>>,
    side: Side,
}

impl Page {
    fn sums(&self) {
        let rows = self.rows.borrow();
        let used: Vec<Usage> = rows.iter().filter_map(|r| r.now.get()).collect();
        let u = Usage { bytes: used.iter().map(|u| u.bytes).sum(), exact: used.iter().all(|u| u.exact), processes: 0 };
        self.side.sum.set_text(&amount(&u));
        self.side.basin.set(self.side.total.filter(|t| *t > 0).map(|t| (u.bytes as f64 / t as f64).clamp(0.0, 1.0)));
        self.side.of.set_text(&self.side.total.map(|t| trf("su.of", &[&memory(t)])).unwrap_or_default());
        self.side.on.set_text(&trf("su.on_of", &[&rows.iter().filter(|r| r.switch.state()).count(), &rows.len()]));
    }

    /// The switch of a row was moved to `on`: do it, and move it back when that fails.
    fn change(self: &Rc<Self>, r: &Rc<Row>, on: bool) {
        let Some(st) = self.st.upgrade() else { return };
        let (page, r) = (self.clone(), r.clone());
        let (kind, id) = (r.p.kind, r.p.id.clone());
        st.clone().spawn(async move {
            let i = id.clone();
            let done = engine::bg(move || startup::switch(kind, &i, on)).await;
            page.show(&r, if done.is_ok() { on } else { !on });
            let name = r.p.name.clone();
            match done {
                Err(e) => st.toast(&trf("su.error", &[&ltr(&e)])),
                Ok(Switched::Same) => {}
                Ok(run) => {
                    let text = if on { trf("su.on", &[&name]) } else { trf("su.off", &[&name]) };
                    st.toast_with(&text, tr("su.undo"), move |st| {
                        let (page, r, run, id) = (page.clone(), r.clone(), run.clone(), id.clone());
                        let st2 = st.clone();
                        st.spawn(async move {
                            let back = engine::bg(move || match run {
                                Switched::New(n) => startup::take_back(&n),
                                _ => startup::switch(kind, &id, !on).map(drop),
                            });
                            match back.await {
                                Ok(()) => page.show(&r, !on),
                                Err(e) => st2.toast(&trf("su.error", &[&ltr(&e)])),
                            }
                        });
                    });
                }
            }
        });
    }

    /// The switch as things are; `state` first, so that it is not taken for a press.
    fn show(&self, r: &Row, on: bool) {
        r.switch.set_state(on);
        r.switch.set_active(on);
        r.look(on);
        self.sums();
    }

    fn row(self: &Rc<Self>, p: Program) -> gtk::Box {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("su-row");
        root.append(&picture(&p, 32));
        let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
        t.set_hexpand(true);
        t.set_valign(gtk::Align::Center);
        t.append(&label(&ltr(&p.name), &["need-title"]));
        let what = if p.gone { tr("su.gone_d") } else if p.inside { tr("su.inside_d") } else if p.what.is_empty() { tr("su.nothing_said") } else { &p.what };
        t.append(&label(what, &["need-sub"]));
        root.append(&t);
        let now = gtk::Box::new(gtk::Orientation::Vertical, 0);
        now.add_css_class("su-now");
        now.set_valign(gtk::Align::Center);
        let (bytes, word) = (label("", &["row-num"]), label("", &["need-sub"]));
        for l in [&bytes, &word] {
            l.set_xalign(1.0);
            l.set_justify(gtk::Justification::Right);
            // (its room is the same whatever it says: nothing beside it moves)
            l.set_width_chars(11);
            l.set_max_width_chars(11);
            now.append(l);
        }
        bytes.set_wrap(false);
        root.append(&now);
        let switch = gtk::Switch::builder().active(p.on).state(p.on).valign(gtk::Align::Center).build();
        switch.add_css_class("sw");
        switch.update_property(&[gtk::accessible::Property::Label(&p.name), gtk::accessible::Property::Description(what)]);
        root.append(&switch);
        let (on, usage) = (p.on, p.usage);
        let r = Rc::new(Row { p, root: root.clone(), switch, bytes, word, now: Cell::new(None) });
        r.set(usage);
        r.look(on);
        let (page, row) = (Rc::downgrade(self), Rc::downgrade(&r));
        r.switch.connect_state_set(move |s, on| {
            if let (Some(page), Some(r), true) = (page.upgrade(), row.upgrade(), s.state() != on) {
                page.change(&r, on);
            }
            glib::Propagation::Stop
        });
        self.rows.borrow_mut().push(r);
        root
    }
}

/// A part of the desktop: what it is, and whose, where the others have their switch.
fn held_row(st: &Rc<Studio>, p: &Program, h: Held) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("su-row");
    b.add_css_class("su-held");
    b.append(&picture(p, 24));
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    t.append(&label(&ltr(&p.name), &["need-title"]));
    if !p.what.is_empty() {
        t.append(&label(&p.what, &["need-sub"]));
    }
    b.append(&t);
    if h == Held::Look {
        let l = gtk::Button::builder().label(tr("su.look")).valign(gtk::Align::Center).build();
        l.add_css_class("flat");
        l.add_css_class("more-link");
        let w = Rc::downgrade(st);
        l.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go("center-look");
            }
        });
        b.append(&l);
    } else {
        let l = label(if h == Held::Andalus { tr("su.andalus") } else { tr("su.desktop") }, &["su-word"]);
        l.set_wrap(false);
        l.set_valign(gtk::Align::Center);
        l.set_margin_start(12);
        b.append(&l);
    }
    b
}

fn side(st: &Rc<Studio>, r: &gtk::Box) -> Side {
    r.add_css_class("su-side");
    r.append(&heading(tr("su.now")));
    let basin = Basin::new(tr("su.now"));
    r.append(&basin);
    let val = |n: &gtk::Label, k: &gtk::Label| {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("val");
        b.append(n);
        b.append(k);
        r.append(&b);
    };
    let (sum, of, on) = (label("…", &["val-n"]), label(" ", &["val-k"]), label("…", &["val-n"]));
    val(&sum, &of);
    val(&on, &label(tr("su.count"), &["val-k"]));
    r.append(&heading(tr("su.when")));
    r.append(&label(tr("su.when_d"), &["know-d"]));
    let again = label(tr("su.reopens"), &["know-d"]);
    again.set_visible(false);
    r.append(&again);
    r.append(&label(tr("su.undo_d"), &["know-d"]));
    if glib::find_program_in_path("systemsettings").is_some() && std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().contains("KDE") {
        r.append(&way(st, tr("su.add"), tr("su.add_d"), "ext", |st| widgets::launch_with(st, "systemsettings", &["kcm_autostart"])));
    }
    st.spawn(async move { again.set_visible(engine::bg(startup::reopens).await == Some(true)) });
    Side { basin, sum, of, on, total: None }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let head = super::title(tr("page.startup"), tr("su.sub"));
    let (areas, court, room) = super::court_and_room(&head);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.append(&widgets::spinner_box(tr("su.loading")));
    court.append(&list);
    areas.put("r", &gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&room).build());
    let mut side = side(st, &room);
    let weak = Rc::downgrade(st);
    let alive = areas.downgrade();
    st.spawn(async move {
        let l = lang();
        let (all, total) = engine::bg(move || (startup::read(l), live::memory_size())).await;
        let (Some(st), Some(_)) = (weak.upgrade(), alive.upgrade()) else { return };
        side.total = total;
        widgets::clear(&list);
        let all = match all {
            Ok(v) => v,
            Err(e) => {
                list.append(&widgets::notice(engine::Level::Fail, tr("su.failed"), &ltr(&e)));
                return;
            }
        };
        let page = Rc::new(Page { st: weak, rows: RefCell::default(), side });
        let (held, own): (Vec<Program>, Vec<Program>) = all.into_iter().partition(|p| p.held.is_some());
        if own.is_empty() {
            list.append(&label(tr("su.none"), &["room-h"]));
            list.append(&label(if held.is_empty() { tr("su.none_all") } else { tr("su.none_d") }, &["need-sub"]));
        }
        for p in own {
            list.append(&page.row(p));
        }
        if !held.is_empty() {
            let h = heading(tr("su.part"));
            h.add_css_class("su-part");
            list.append(&h);
            list.append(&label(tr("su.part_d"), &["need-sub"]));
            for p in &held {
                list.append(&held_row(&st, p, p.held.unwrap_or(Held::Desktop)));
            }
        }
        page.sums();
        st.keep(page.clone());
        let (weak, list) = (Rc::downgrade(&page), list.downgrade());
        drop((page, st));
        // (not one of the window's tasks: it goes on as long as the page is there)
        glib::spawn_future_local(follow(weak, list));
    });
    areas.upcast()
}

/// The memory again and again, only while somebody looks.
async fn follow(page: std::rc::Weak<Page>, list: glib::WeakRef<gtk::Box>) {
    loop {
        glib::timeout_future(EVERY).await;
        let (Some(p), Some(l)) = (page.upgrade(), list.upgrade()) else { return };
        if !l.is_mapped() || l.root().and_downcast::<gtk::Window>().is_none_or(|w| w.is_suspended()) {
            continue;
        }
        let all: Vec<Program> = p.rows.borrow().iter().map(|r| r.p.clone()).collect();
        drop((p, l));
        let now = engine::bg(move || startup::usage(&all)).await;
        let Some(p) = page.upgrade() else { return };
        p.rows.borrow().iter().zip(now).for_each(|(r, u)| r.set(u));
        p.sums();
    }
}
