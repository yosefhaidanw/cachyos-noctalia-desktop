//! "Starts with the PC", under Performance: what opens by itself at login, what it is, the memory it
//! uses now, and a switch for each (andalus_core::startup has the rules and the undo). The parts of
//! the desktop are shown below, without a switch. Nothing that runs is stopped or started here.
//! A program of the menu is added in a list with a search ([`add_dialog`]); one that was added here can
//! be taken out again.
use super::home::heading;
use super::machine::memory;
use super::part::{has_picture, way};
use crate::court::Basin;
use crate::engine;
use crate::i18n::{lang, tr, trf};
use crate::glyph::Glyph;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{self, Usage};
use andalus_core::startup::{self, Held, Offer, Program, Switched};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The memory is read again this often while the page is looked at.
const EVERY: Duration = Duration::from_secs(4);

pub fn load_css() {
    theme::sheet(include_str!("../startup.css"), 15);
}

fn picture(icon: Option<&str>, name: &str, size: i32) -> gtk::Widget {
    let size = if theme::width() == Width::Widest { size * 3 / 2 } else { size };
    let icon: Option<gio::Icon> = icon.and_then(|i| if i.starts_with('/') { std::path::Path::new(i).exists().then(|| gio::FileIcon::new(&gio::File::for_path(i)).upcast()) } else { Some(gio::ThemedIcon::new(i).upcast()) });
    let w: gtk::Widget = match icon.filter(has_picture) {
        Some(i) => {
            let i = gtk::Image::from_gicon(&i);
            i.set_pixel_size(size);
            i.upcast()
        }
        None => widgets::monogram(name, size).upcast(),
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
    total: Cell<Option<u64>>,
}

struct Page {
    st: std::rc::Weak<Studio>,
    list: gtk::Box,
    rows: RefCell<Vec<Rc<Row>>>,
    side: Side,
}

impl Page {
    fn sums(&self) {
        let rows = self.rows.borrow();
        let used: Vec<Usage> = rows.iter().filter_map(|r| r.now.get()).collect();
        let u = Usage { bytes: used.iter().map(|u| u.bytes).sum(), exact: used.iter().all(|u| u.exact), processes: 0 };
        self.side.sum.set_text(&amount(&u));
        self.side.basin.set(self.side.total.get().filter(|t| *t > 0).map(|t| (u.bytes as f64 / t as f64).clamp(0.0, 1.0)));
        self.side.of.set_text(&self.side.total.get().map(|t| trf("su.of", &[&memory(t)])).unwrap_or_default());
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

    /// Take out what was added here. It asks nothing: adding it again is as quick.
    fn take_out(self: &Rc<Self>, id: String, name: String) {
        let Some(st) = self.st.upgrade() else { return };
        let page = self.clone();
        st.hush();
        st.clone().spawn(async move {
            match engine::bg(move || startup::remove(&id)).await {
                Ok(()) => st.toast(&trf("su.removed", &[&name])),
                Err(e) => st.toast(&trf("su.error", &[&ltr(&e)])),
            }
            page.load().await;
        });
    }

    fn add(self: &Rc<Self>, o: Offer, quiet: bool) {
        let Some(st) = self.st.upgrade() else { return };
        let page = self.clone();
        st.clone().spawn(async move {
            let id = o.id.clone();
            match engine::bg(move || startup::add(&id, quiet)).await {
                Err(e) => st.toast(&trf("su.error", &[&ltr(&e)])),
                Ok(_) => {
                    let (page, id, name) = (page.clone(), o.id.clone(), o.name.clone());
                    st.toast_with(&trf("su.on", &[&o.name]), tr("su.undo"), move |_| page.take_out(id.clone(), name.clone()));
                }
            }
            page.load().await;
        });
    }

    /// Everything that starts, read and shown anew.
    async fn load(self: &Rc<Self>) {
        let l = lang();
        let (all, total) = engine::bg(move || (startup::read(l), live::memory_size())).await;
        let Some(st) = self.st.upgrade() else { return };
        self.side.total.set(total);
        self.rows.borrow_mut().clear();
        widgets::clear(&self.list);
        let all = match all {
            Ok(v) => v,
            Err(e) => {
                self.list.append(&widgets::notice(engine::Level::Fail, tr("su.failed"), &ltr(&e)));
                return;
            }
        };
        let (held, own): (Vec<Program>, Vec<Program>) = all.into_iter().partition(|p| p.held.is_some());
        if own.is_empty() {
            self.list.append(&label(tr("su.none"), &["room-h"]));
            self.list.append(&label(if held.is_empty() { tr("su.none_all") } else { tr("su.none_d") }, &["need-sub"]));
        }
        // (the switches stay under each other: every line keeps the room when one has the button)
        let room = own.iter().any(|p| p.added);
        for p in own {
            self.list.append(&self.row(p, room));
        }
        if !held.is_empty() {
            let h = heading(tr("su.part"));
            h.add_css_class("su-part");
            self.list.append(&h);
            self.list.append(&label(tr("su.part_d"), &["need-sub"]));
            for p in &held {
                self.list.append(&held_row(&st, p, p.held.unwrap_or(Held::Desktop)));
            }
        }
        self.sums();
    }

    fn row(self: &Rc<Self>, p: Program, room: bool) -> gtk::Box {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("su-row");
        root.append(&picture(p.icon.as_deref(), &p.name, 32));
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
        if room {
            let text = trf("su.remove", &[&p.name]);
            let out = gtk::Button::builder().child(&Glyph::new("win-close", 18)).tooltip_text(&text).valign(gtk::Align::Center).build();
            out.add_css_class("flat");
            out.add_css_class("kb-small");
            out.add_css_class("su-out");
            out.update_property(&[gtk::accessible::Property::Label(&text)]);
            if p.added {
                let (page, id, name) = (Rc::downgrade(self), p.id.clone(), p.name.clone());
                out.connect_clicked(move |b| {
                    if let Some(page) = page.upgrade() {
                        b.set_sensitive(false);
                        page.take_out(id.clone(), name.clone());
                    }
                });
            } else {
                out.set_opacity(0.0);
                out.set_sensitive(false);
            }
            root.append(&out);
        }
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
    b.append(&picture(p.icon.as_deref(), &p.name, 24));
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

fn kde() -> bool {
    glib::find_program_in_path("systemsettings").is_some() && std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().contains("KDE")
}

/// The programs of the menu that do not start yet, with a search; a press adds one.
fn add_dialog(page: &Rc<Page>) {
    let Some(st) = page.st.upgrade() else { return };
    let d = adw::Dialog::builder().title(tr("su.add")).content_width(theme::rem(30.0)).content_height(theme::rem(34.0)).build();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("find-box");
    let e = gtk::SearchEntry::builder().placeholder_text(tr("su.find")).build();
    e.add_css_class("find-entry");
    e.update_property(&[gtk::accessible::Property::Label(tr("su.add"))]);
    b.append(&widgets::search_line(&d, &e));
    let note = label(tr("su.loading_add"), &["find-place"]);
    b.append(&note);
    let list = gtk::ListBox::new();
    list.add_css_class("find-list");
    list.add_css_class("su-add");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    b.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build());
    let quiet = gtk::CheckButton::builder().label(tr("su.quiet")).active(true).build();
    quiet.add_css_class("su-quiet");
    b.append(&quiet);
    if kde() {
        let k = way(&st, tr("su.script"), tr("su.script_d"), "ext", |st| widgets::launch_with(st, "systemsettings", &["kcm_autostart"]));
        let w = d.downgrade();
        k.connect_clicked(move |_| {
            if let Some(d) = w.upgrade() {
                d.close();
            }
        });
        b.append(&k);
    }
    let all: Rc<RefCell<Vec<Offer>>> = Rc::default();
    let offers = all.clone();
    {
        let (all, w, note) = (all.clone(), e.downgrade(), note.downgrade());
        list.set_filter_func(move |r| {
            let text = w.upgrade().map(|e| crate::find::plain(e.text().trim())).unwrap_or_default();
            let all = all.borrow();
            usize::try_from(r.index()).ok().and_then(|i| all.get(i)).is_some_and(|o| [&o.name, &o.what, &o.id].iter().any(|x| crate::find::plain(x).contains(&text)))
        });
        // (what the search leaves is chosen with Enter; nothing left is said)
        let (l, n) = (list.downgrade(), note);
        let look = move || {
            let (Some(l), Some(n)) = (l.upgrade(), n.upgrade()) else { return };
            l.invalidate_filter();
            let first = (0..).map_while(|i| l.row_at_index(i)).find(gtk::ListBoxRow::is_child_visible);
            n.set_label(if first.is_some() { tr("su.pick") } else { tr("su.no_match") });
            l.select_row(first.as_ref());
        };
        // GTK tells of a new text a moment later: Enter after quick typing must not take the first of
        // the list from before
        let (again, made) = (look.clone(), RefCell::new(glib::GString::new()));
        let catch_up = Rc::new(move |e: &gtk::SearchEntry| {
            if *made.borrow() != e.text() {
                made.replace(e.text());
                again();
            }
        });
        let f = catch_up.clone();
        e.connect_search_changed(move |e| f(e));
        let (l, dlg) = (list.downgrade(), d.downgrade());
        let (lang, all) = (lang(), offers.clone());
        st.spawn(async move {
            let found = engine::bg(move || startup::offers(lang)).await.unwrap_or_default();
            let (Some(l), Some(_)) = (l.upgrade(), dlg.upgrade()) else { return };
            all.replace(found.clone());
            for o in &found {
                l.append(&offer_row(o));
            }
            look();
        });
        let pick = {
            let (page, d) = (Rc::downgrade(page), d.downgrade());
            Rc::new(move |i: i32| {
                let (Some(page), Some(d)) = (page.upgrade(), d.upgrade()) else { return };
                let o = usize::try_from(i).ok().and_then(|i| offers.borrow().get(i).cloned());
                if let Some(o) = o {
                    let q = quiet.is_active();
                    d.close();
                    page.add(o, q);
                }
            })
        };
        let f = pick.clone();
        list.connect_row_activated(move |_, r| f(r.index()));
        let l = list.downgrade();
        e.connect_activate(move |e| {
            catch_up(e);
            if let Some(r) = l.upgrade().and_then(|l| l.selected_row()) {
                pick(r.index());
            }
        });
    }
    d.set_child(Some(&b));
    d.set_focus(Some(&e));
    d.present(Some(&st.host));
}

fn offer_row(o: &Offer) -> gtk::ListBoxRow {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    r.append(&picture(o.icon.as_deref(), &o.name, 28));
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    let one = |text: &str, class: &str| {
        let l = label(text, &[class]);
        l.set_wrap(false);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        l
    };
    t.append(&one(&ltr(&o.name), "find-title"));
    if !o.what.is_empty() {
        t.append(&one(&o.what, "need-sub"));
    }
    r.append(&t);
    if o.quiet {
        let q = label(tr("su.can_quiet"), &["find-kind"]);
        q.set_wrap(false);
        q.set_valign(gtk::Align::Center);
        r.append(&q);
    }
    let row = gtk::ListBoxRow::builder().child(&r).build();
    row.update_property(&[gtk::accessible::Property::Label(&o.name), gtk::accessible::Property::Description(&o.what)]);
    row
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
    st.spawn(async move { again.set_visible(engine::bg(startup::reopens).await == Some(true)) });
    Side { basin, sum, of, on, total: Cell::new(None) }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let head = super::title(tr("page.startup"), tr("su.sub"));
    let (areas, court, room) = super::court_and_room(&head);
    let plus = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    plus.append(&Glyph::new("plus", 18));
    plus.append(&gtk::Label::new(Some(tr("su.add"))));
    let add = gtk::Button::builder().child(&plus).halign(gtk::Align::Start).sensitive(false).build();
    add.add_css_class("su-plus");
    add.update_property(&[gtk::accessible::Property::Label(tr("su.add"))]);
    court.append(&add);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.append(&widgets::spinner_box(tr("su.loading")));
    court.append(&list);
    super::tweaks::Guests::shelf(st, &court, &["hello-autostart-off"]);
    areas.put("r", &gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&room).build());
    let page = Rc::new(Page { st: Rc::downgrade(st), list: list.clone(), rows: RefCell::default(), side: side(st, &room) });
    st.keep(page.clone());
    let p = Rc::downgrade(&page);
    add.connect_clicked(move |_| {
        if let Some(p) = p.upgrade() {
            add_dialog(&p);
        }
    });
    let open = st.take_at().as_deref() == Some("add");
    st.spawn(async move {
        page.load().await;
        add.set_sensitive(true);
        if open {
            add_dialog(&page);
        }
        let (weak, list) = (Rc::downgrade(&page), list.downgrade());
        drop(page);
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
        let ids: Vec<String> = all.iter().map(|p| p.id.clone()).collect();
        drop((p, l));
        let now = engine::bg(move || startup::usage(&all)).await;
        let Some(p) = page.upgrade() else { return };
        // (the list may have been read anew meanwhile)
        let same = p.rows.borrow().iter().map(|r| &r.p.id).eq(ids.iter());
        if !same {
            continue;
        }
        p.rows.borrow().iter().zip(now).for_each(|(r, u)| r.set(u));
        p.sums();
    }
}
