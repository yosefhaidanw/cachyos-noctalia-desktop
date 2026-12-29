//! "Starts with the PC": what opens by itself at login, what it is, the memory it uses now, and a
//! switch for each (andalus_core::startup has the rules and the undo). The parts of the desktop are
//! folded below, without a switch. Nothing that runs is stopped or started here. A program of the
//! menu is added in a list with a search ([`add_dialog`]); one that was added here can be taken out
//! again.
use super::apps::picture;
use super::machine::memory;
use super::part::way;
use crate::engine;
use crate::glyph::Glyph;
use crate::i18n::{lang, tr, trf, trn};
use crate::kit::*;
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::theme;
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{self, Usage};
use andalus_core::startup::{self, Held, Offer, Program, Switched};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// The memory is read again this often while the page is looked at.
const EVERY: Duration = Duration::from_secs(4);

pub fn load_css() {
    theme::sheet(include_str!("../startup.css"), 15);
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

/// Worth a word: 300 MB, and at least a fiftieth of the memory.
fn much(bytes: u64, total: Option<u64>) -> bool {
    bytes >= (300 << 20).max(total.unwrap_or(0) / 50)
}

struct Row {
    p: Program,
    s: SwitchRow,
    now: Cell<Option<Usage>>,
}

impl Row {
    fn set(&self, u: Option<Usage>, total: Option<u64>) {
        self.now.set(u);
        let t = match u {
            Some(u) if much(u.bytes, total) => format!("{} · {}", tr("a7.su_much"), amount(&u)),
            Some(u) => amount(&u),
            None if self.p.gone => tr("su.gone").into(),
            None if self.p.inside => tr("su.inside").into(),
            None if self.p.waits => tr("su.waits").into(),
            None => tr("su.not_now").into(),
        };
        self.s.row.state(&t, Level::Info);
    }
}

struct Ui {
    st: Weak<Studio>,
    head: Rc<Status>,
    page: Page,
    add: gtk::Button,
    rows: RefCell<Vec<Rc<Row>>>,
    total: Cell<Option<u64>>,
    /// the row it was opened at
    at: RefCell<Option<String>>,
}

impl Ui {
    /// How many start, and what they use together.
    fn say(&self) {
        let rows = self.rows.borrow();
        let on = rows.iter().filter(|r| r.s.on()).count();
        let used: Vec<Usage> = rows.iter().filter_map(|r| r.now.get()).collect();
        let u = Usage { bytes: used.iter().map(|u| u.bytes).sum(), exact: used.iter().all(|u| u.exact), processes: 0 };
        let sub = match self.total.get() {
            _ if rows.is_empty() => tr("a7.su_d0").to_string(),
            Some(t) => trf("a7.su_d", &[&amount(&u), &memory(t)]),
            None => tr("su.when_d").into(),
        };
        self.head.say(&if on == 0 { tr("a7.su_t").to_string() } else { trn("a7.su_n", on, &[]) }, &sub);
    }

    /// The switch of a row was moved to `on`: do it, and move it back when that fails.
    fn change(self: &Rc<Self>, r: &Rc<Row>, on: bool) {
        let Some(st) = self.st.upgrade() else { return };
        self.say();
        let (page, r) = (self.clone(), r.clone());
        let (kind, id) = (r.p.kind, r.p.id.clone());
        st.clone().spawn(async move {
            let i = id.clone();
            let done = engine::bg(move || startup::switch(kind, &i, on)).await;
            let name = r.p.name.clone();
            match done {
                Err(e) => {
                    page.show(&r, !on);
                    st.toast(&trf("su.error", &[&ltr(&e)]));
                }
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

    fn show(&self, r: &Row, on: bool) {
        r.s.set(on);
        self.say();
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
        let (all, total) = engine::bg(move || (if super::apps::fake_fail() { Err("start-up list: Input/output error".into()) } else { startup::read(l) }, live::memory_size())).await;
        let Some(st) = self.st.upgrade() else { return };
        self.total.set(total);
        self.rows.borrow_mut().clear();
        self.page.clear();
        let all = match all {
            Ok(v) => v,
            Err(e) => {
                self.head.say(tr("page.startup"), "");
                let w = self.st.clone();
                return self.page.wide(&failed(tr("su.failed"), "", &e.to_string(), Some(Box::new(move || {
                    if let Some(st) = w.upgrade() {
                        st.rebuild();
                    }
                }))));
            }
        };
        let (held, own): (Vec<Program>, Vec<Program>) = all.into_iter().partition(|p| p.held.is_some());
        self.add.set_sensitive(true);
        if own.is_empty() {
            let u = Rc::downgrade(self);
            self.page.wide(&void(Void::Empty, tr("a7.su_t"), tr("a7.su_d0"), Some((tr("su.add"), Box::new(move || {
                if let Some(u) = u.upgrade() {
                    add_dialog(&u);
                }
            })))));
        }
        let s = grid();
        own.into_iter().for_each(|p| s.put(&cell(&self.row(p))));
        self.page.wide(&s);
        let g = group("", "");
        let more = g.fold(tr("a7.su_more"), "");
        let t = label(tr("a7.su_stays"), &["ap-note"]);
        more.add(&t);
        if let Some(r) = setting_row(&st, "hello-autostart-off") {
            more.add(r.row());
            st.keep(Rc::new(r));
        }
        let again = t.downgrade();
        st.spawn(async move {
            if engine::bg(startup::reopens).await == Some(true) {
                if let Some(t) = again.upgrade() {
                    t.set_label(&format!("{} {}", tr("a7.su_stays"), tr("su.reopens")));
                }
            }
        });
        if !held.is_empty() {
            let f = g.fold(&trn("a7.su_parts", held.len(), &[]), tr("su.part_d"));
            let s = grid();
            held.iter().for_each(|p| s.put(&cell(&held_row(&st, p, p.held.unwrap_or(Held::Desktop)))));
            f.add(&s);
        }
        self.page.wide(&g.root);
        self.say();
        if let Some(at) = self.at.take() {
            arrive_at(&self.page.root, &at);
        }
    }

    fn row(self: &Rc<Self>, p: Program) -> crate::kit::Row {
        let what = if p.gone { tr("su.gone_d") } else if p.inside { tr("su.inside_d") } else if p.what.is_empty() { tr("su.nothing_said") } else { &p.what };
        let s = switch_row(Sign::Pic(picture(p.icon.as_deref(), &p.name)), &ltr(&p.name), what, p.on);
        if p.added {
            let text = trf("su.remove", &[&p.name]);
            let out = gtk::Button::builder().child(&Glyph::new("win-close", 16)).tooltip_text(&text).valign(gtk::Align::Center).build();
            out.add_css_class("k-quiet");
            out.add_css_class("su-out");
            out.update_property(&[gtk::accessible::Property::Label(&text)]);
            let (page, id, name) = (Rc::downgrade(self), p.id.clone(), p.name.clone());
            out.connect_clicked(move |b| {
                if let Some(page) = page.upgrade() {
                    b.set_sensitive(false);
                    page.take_out(id.clone(), name.clone());
                }
            });
            s.row.beside(&out);
        }
        let (usage, root) = (p.usage, s.row.clone());
        let r = Rc::new(Row { p, s, now: Cell::new(None) });
        r.set(usage, self.total.get());
        let (page, row) = (Rc::downgrade(self), Rc::downgrade(&r));
        r.s.on_change(move |on| {
            if let (Some(page), Some(r)) = (page.upgrade(), row.upgrade()) {
                page.change(&r, on);
            }
        });
        self.rows.borrow_mut().push(r);
        root
    }
}

fn grid() -> Shelf {
    let s = Shelf::new(30.0, 22.0);
    s.set_gaps(1.6, 0.0);
    s
}

fn cell(r: &crate::kit::Row) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("ap-cell");
    b.append(r);
    b
}

/// A part of the desktop: what it is, and whose, where the others have their switch.
fn held_row(st: &Rc<Studio>, p: &Program, h: Held) -> crate::kit::Row {
    let r = crate::kit::Row::new(Sign::Pic(picture(p.icon.as_deref(), &p.name)), &ltr(&p.name), &p.what);
    if h == Held::Look {
        let w = Rc::downgrade(st);
        r.state(tr("su.look"), Level::Info);
        r.leads(move || {
            if let Some(st) = w.upgrade() {
                st.go("center-look");
            }
        });
    } else {
        r.state(if h == Held::Andalus { tr("su.andalus") } else { tr("su.desktop") }, Level::Info);
    }
    r
}

fn kde() -> bool {
    glib::find_program_in_path("systemsettings").is_some() && std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().contains("KDE")
}

/// The programs of the menu that do not start yet, with a search; a press adds one.
fn add_dialog(page: &Rc<Ui>) {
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
            let text = w.upgrade().map(|e| e.text().trim().to_string()).unwrap_or_default();
            let all = all.borrow();
            usize::try_from(r.index()).ok().and_then(|i| all.get(i)).is_some_and(|o| text.is_empty() || !crate::find::fitting(&text, &[(format!("{}\n{}", o.name, o.id), o.what.clone())]).is_empty())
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
    let r = crate::line::line(0);
    r.append(&picture(o.icon.as_deref(), &o.name));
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

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at();
    st.fill_when_ready(&holder, move |st, _, holder| {
        let head = status(st);
        head.say(tr("page.startup"), "");
        let plus = crate::line::line(0);
        plus.add_css_class("k-with-sign");
        plus.append(&Glyph::new("plus", 18));
        plus.append(&gtk::Label::new(Some(tr("su.add"))));
        let add = gtk::Button::builder().child(&plus).valign(gtk::Align::Center).sensitive(false).build();
        add.add_css_class("k-btn");
        add.update_property(&[gtk::accessible::Property::Label(tr("su.add"))]);
        head.end(&add);
        let page = page(st, &head);
        holder.append(&page.widget());
        page.wide(&loading(6));
        let ui = Rc::new(Ui { st: Rc::downgrade(st), head, page, add, rows: RefCell::default(), total: Cell::new(None), at: RefCell::new(at.clone()) });
        let open = at.as_deref() == Some("add");
        st.keep(ui.clone());
        let u = Rc::downgrade(&ui);
        ui.add.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                add_dialog(&u);
            }
        });
        st.spawn(async move {
            ui.load().await;
            if open {
                add_dialog(&ui);
            }
            let (weak, seen) = (Rc::downgrade(&ui), ui.page.root.downgrade());
            drop(ui);
            // (not one of the window's tasks: it goes on as long as the page is there)
            glib::spawn_future_local(follow(weak, seen));
        });
    });
    holder.upcast()
}

/// The memory again and again, only while somebody looks.
async fn follow(page: Weak<Ui>, seen: glib::WeakRef<gtk::ScrolledWindow>) {
    loop {
        glib::timeout_future(EVERY).await;
        let (Some(p), Some(l)) = (page.upgrade(), seen.upgrade()) else { return };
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
        p.rows.borrow().iter().zip(now).for_each(|(r, u)| r.set(u, p.total.get()));
        p.say();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lot_is_300_mb_or_a_fiftieth() {
        assert!(!much(299 << 20, Some(8 << 30)) && much(300 << 20, Some(8 << 30)) && much(300 << 20, None));
        assert!(!much(900 << 20, Some(48 << 30)) && much(1 << 30, Some(48 << 30)));
    }
}
