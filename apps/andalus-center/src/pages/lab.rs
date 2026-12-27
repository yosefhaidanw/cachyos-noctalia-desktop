//! Games → "The lab": what runs now with Proton, a way to open Cheat Engine in it, and copies of a
//! game's files before someone changes them. The tab is only there when it was turned on in
//! Settings > About (several presses on the version). What is safe here and why: core's lab.rs.
use super::home::{heading, room, short};
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine::{self, Level};
use crate::i18n::{tr, trf};
use crate::shelf::Head;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::lab::{self, Copy, CopyFail, Fail, Place, Session};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// c: what runs, t: the program (it comes before the list where there is one column), g: the games. (The columns of the other two tabs: the tabs stay in place.)
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["c"], &["t"], &["g"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(22.0)], rows: &[Auto, Fr(1.0)], map: &[&["c", "t"], &["g", "t"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(26.0)], rows: &[Auto, Fr(1.0)], map: &[&["c", "t"], &["g", "t"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

struct Ui {
    st: Weak<Studio>,
    now: gtk::Box,
    games: gtk::Box,
    tool: gtk::Box,
    running: RefCell<Vec<Session>>,
    places: RefCell<Vec<Place>>,
    /// the list of what runs was read at least once
    read: Cell<bool>,
    /// something is being unpacked
    busy: Cell<bool>,
}

fn ledge(text: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class("ledge");
    b
}

/// What shows when the list of running games looks different.
fn same(a: &[Session], b: &[Session]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (&a.compat, a.guard, a.open) == (&b.compat, b.guard, b.open))
}

fn say_fail(f: &Fail) -> String {
    match f {
        Fail::Over => tr("lab.f_over").into(),
        Fail::Guard(g) => trf("lab.guard", &[&ltr(g)]),
        Fail::Open => tr("lab.f_open").into(),
        Fail::Gone => tr("lab.f_gone").into(),
        Fail::Other(e) => trf("lab.f_other", &[&ltr(e)]),
    }
}

fn say_copy(f: &CopyFail) -> String {
    match f {
        CopyFail::Outside => tr("lab.c_outside").into(),
        CopyFail::Large => trf("lab.c_large", &[&ltr(&glib::format_size(lab::MOST))]),
        CopyFail::Full => tr("lab.c_full").into(),
        CopyFail::Runs => tr("lab.c_runs").into(),
        CopyFail::Other(e) => trf("lab.f_other", &[&ltr(e)]),
    }
}

impl Ui {
    /// The program, when it is still where it was.
    fn engine(&self) -> Option<PathBuf> {
        let st = self.st.upgrade()?;
        let p = PathBuf::from(&st.settings.borrow().lab.engine);
        p.is_file().then_some(p)
    }

    fn set_engine(&self, p: &Path) {
        if let Some(st) = self.st.upgrade() {
            st.settings.borrow_mut().lab.engine = p.to_string_lossy().into_owned();
            st.settings.borrow().save();
        }
    }

    fn button(self: &Rc<Self>, text: &str, f: impl Fn(&Rc<Ui>) + 'static) -> gtk::Button {
        let b = ledge(text);
        let u = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                f(&u);
            }
        });
        b
    }

    fn place(&self, s: &Session) -> Place {
        self.places.borrow().iter().find(|p| p.compat == s.compat).cloned().unwrap_or_else(|| Place::of(s))
    }

    fn fill_now(self: &Rc<Self>) {
        widgets::clear(&self.now);
        let l = self.running.borrow();
        if l.is_empty() {
            self.now.append(&label(tr("lab.none"), &["basket-sub"]));
            return;
        }
        let ready = self.engine().is_some();
        for s in l.iter() {
            let g = self.place(s);
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.add_css_class("lab-run");
            let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let name = short(&g.name, "opt-name");
            name.set_hexpand(true);
            top.append(&name);
            if s.guard.is_some() {
                top.append(&widgets::status(tr("lab.guarded"), Level::Fail));
            } else if s.open {
                top.append(&widgets::status(tr("lab.is_open"), Level::Ok));
            }
            b.append(&top);
            b.append(&label(&match (s.guard, s.open, ready) {
                (Some(w), _, _) => trf("lab.guard", &[&ltr(w)]),
                (None, true, _) => tr("lab.open_d").into(),
                (None, false, true) => tr("lab.runs_d").into(),
                (None, false, false) => tr("lab.first").into(),
            }, &["opt-what"]));
            let acts = adw::WrapBox::new();
            acts.add_css_class("lab-acts");
            acts.set_child_spacing(theme::rem(0.6));
            acts.set_line_spacing(theme::rem(0.5));
            if s.guard.is_none() && !s.open {
                let c = s.compat.clone();
                let go = self.button(tr("lab.go"), move |u| u.ask(&c, None));
                let c = s.compat.clone();
                let with = self.button(tr("lab.go_table"), move |u| u.pick_table(&c));
                for x in [&go, &with] {
                    x.set_sensitive(ready);
                    acts.append(x);
                }
            }
            // (a game that is in no list of Steam's; the others stand below)
            if !self.places.borrow().iter().any(|p| p.compat == g.compat) {
                acts.append(&self.button(tr("lab.files"), move |u| u.files(&g)));
            }
            if acts.first_child().is_some() {
                b.append(&acts);
            }
            self.now.append(&b);
        }
    }

    fn fill_games(self: &Rc<Self>) {
        widgets::clear(&self.games);
        let l = self.places.borrow();
        if l.is_empty() {
            self.games.append(&label(tr("lab.no_games"), &["basket-sub"]));
        }
        for g in l.iter() {
            let Some(st) = self.st.upgrade() else { return };
            let (u, g2) = (Rc::downgrade(self), g.clone());
            self.games.append(&super::settings::way(&st, "game", &g.name, move |_| {
                if let Some(u) = u.upgrade() {
                    u.files(&g2);
                }
            }));
        }
    }

    fn fill_tool(self: &Rc<Self>) {
        widgets::clear(&self.tool);
        self.tool.append(&heading("Cheat Engine"));
        if self.busy.get() {
            self.tool.append(&widgets::spinner_box(tr("lab.unpacking")));
            return;
        }
        let here = self.engine();
        if let Some(p) = &here {
            self.tool.append(&label(tr("lab.ready"), &["basket-sub"]));
            let at = widgets::tech(&p.parent().unwrap_or(p).display().to_string(), &["lab-path"]);
            self.tool.append(&at);
        } else {
            self.tool.append(&label(tr("lab.need"), &["basket-sub"]));
            for (n, k) in ["lab.s1", "lab.s2"].into_iter().enumerate() {
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                r.add_css_class("lab-step");
                let num = gtk::Label::new(Some(&(n + 1).to_string()));
                num.add_css_class("nth");
                num.set_valign(gtk::Align::Start);
                r.append(&num);
                let t = label(tr(k), &["line-step"]);
                t.set_hexpand(true);
                r.append(&t);
                self.tool.append(&r);
            }
            self.tool.append(&self.button(tr("lab.site"), |u| {
                if let Some(st) = u.st.upgrade() {
                    super::eac::open_uri(&st, lab::SITE);
                }
            }));
            self.tool.append(&self.button(tr("lab.pick"), Ui::pick_setup));
        }
        self.tool.append(&self.button(tr(if here.is_some() { "lab.other" } else { "lab.folder" }), Ui::pick_folder));
        self.tool.append(&label(tr("lab.licence"), &["basket-note"]));
    }

    fn look(self: &Rc<Self>, l: Vec<Session>) {
        if self.read.replace(true) && same(&self.running.borrow(), &l) {
            return;
        }
        self.running.replace(l);
        self.fill_now();
    }

    fn pick_setup(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        for (prog, app) in [("bwrap", "bubblewrap"), ("wine", "wine")] {
            if !andalus_core::system::have(prog) {
                st.toast(&trf("lab.missing", &[&ltr(app)]));
                return;
            }
        }
        let u = self.clone();
        st.clone().spawn(async move {
            let start = glib::user_special_dir(glib::UserDirectory::Downloads).filter(|d| d.is_dir()).unwrap_or_else(glib::home_dir);
            let Some(p) = choose(&st, tr("lab.pick"), &start, "*.exe").await else { return };
            u.busy.set(true);
            u.fill_tool();
            let r = engine::bg(move || lab::unpack(&p)).await;
            u.busy.set(false);
            match r {
                Ok(p) => {
                    u.set_engine(&p);
                    st.toast(tr("lab.done"));
                }
                Err(e) => st.toast(&trf("lab.bad_setup", &[&ltr(&e)])),
            }
            u.fill_tool();
            u.fill_now();
        });
    }

    fn pick_folder(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let u = self.clone();
        st.clone().spawn(async move {
            let d = gtk::FileDialog::builder().title(tr("lab.folder")).initial_folder(&gio::File::for_path(glib::home_dir())).modal(true).build();
            let Some(p) = d.select_folder_future(Some(&st.win)).await.ok().and_then(|f| f.path()) else { return };
            match lab::engine_in(&p) {
                Some(e) => {
                    u.set_engine(&e);
                    u.fill_tool();
                    u.fill_now();
                }
                None => st.toast(&trf("lab.bad_folder", &[&ltr(lab::EXE)])),
            }
        });
    }

    fn pick_table(self: &Rc<Self>, compat: &Path) {
        let Some(st) = self.st.upgrade() else { return };
        let (u, compat) = (self.clone(), compat.to_path_buf());
        st.clone().spawn(async move {
            let start = glib::user_special_dir(glib::UserDirectory::Downloads).filter(|d| d.is_dir()).unwrap_or_else(glib::home_dir);
            if let Some(t) = choose(&st, tr("lab.go_table"), &start, "*.ct").await {
                u.ask(&compat, Some(t));
            }
        });
    }

    /// Before a table with a script of its own is opened: what that means. Then open.
    fn ask(self: &Rc<Self>, compat: &Path, table: Option<PathBuf>) {
        let Some(st) = self.st.upgrade() else { return };
        let (u, compat) = (self.clone(), compat.to_path_buf());
        st.clone().spawn(async move {
            if let Some(t) = table.clone() {
                if engine::bg(move || lab::has_script(&t)).await {
                    let d = adw::AlertDialog::new(Some(tr("lab.script")), Some(tr("lab.script_d")));
                    d.add_response("cancel", tr("common.cancel"));
                    d.add_response("open", tr("lab.script_go"));
                    d.set_close_response("cancel");
                    d.set_default_response(Some("cancel"));
                    if d.choose_future(Some(&st.win)).await != "open" {
                        return;
                    }
                }
            }
            u.start(&st, compat, table).await;
        });
    }

    async fn start(self: &Rc<Self>, st: &Rc<Studio>, compat: PathBuf, table: Option<PathBuf>) {
        let Some(exe) = self.engine() else {
            self.fill_tool();
            self.fill_now();
            return st.toast(&say_fail(&Fail::Gone));
        };
        let c = compat.clone();
        let mut child = match engine::bg(move || lab::open(&c, &exe, table.as_deref())).await {
            Ok(c) => c,
            Err(e) => return st.toast(&say_fail(&e)),
        };
        st.toast(tr("lab.opening"));
        // until it is seen in the game, or has ended before that
        for _ in 0..20 {
            glib::timeout_future(Duration::from_secs(1)).await;
            let l = engine::bg(lab::sessions).await;
            let open = l.iter().any(|s| s.compat == compat && s.open);
            self.look(l);
            if open {
                std::thread::spawn(move || child.wait());
                return;
            }
            if let Ok(Some(_)) = child.try_wait() {
                break;
            }
        }
        std::thread::spawn(move || child.wait());
        let log = lab::log_file();
        st.toast_with(tr("lab.not_seen"), tr("lab.log"), move |st| show_folder(st, &log));
    }

    /// A game's folders and the copies of its files.
    fn files(self: &Rc<Self>, g: &Place) {
        let Some(st) = self.st.upgrade() else { return };
        let d = adw::Dialog::builder().title(&g.name).content_width(theme::rem(34.0)).content_height(theme::rem(32.0)).build();
        let tv = adw::ToolbarView::new();
        tv.add_top_bar(&adw::HeaderBar::new());
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("lab-files");
        b.append(&label(tr("lab.files_d"), &["basket-sub"]));
        for (p, open, keep) in [(g.folder.clone(), "lab.d_game", "lab.k_game"), (g.saves(), "lab.d_saves", "lab.k_saves")] {
            let Some(p) = p else { continue };
            let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            r.add_css_class("opt");
            let t = label(tr(open), &["opt-name"]);
            t.set_hexpand(true);
            r.append(&t);
            let see = ledge(tr("lab.see"));
            see.update_property(&[gtk::accessible::Property::Description(tr(open))]);
            let (w, p2) = (Rc::downgrade(&st), p.clone());
            see.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    open_path(&st, &p2);
                }
            });
            r.append(&see);
            let copy = ledge(tr("lab.keep"));
            copy.update_property(&[gtk::accessible::Property::Description(tr(keep))]);
            r.append(&copy);
            b.append(&r);
            let (w, u, g, bx) = (Rc::downgrade(&st), Rc::downgrade(self), g.clone(), b.downgrade());
            copy.connect_clicked(move |_| {
                let (Some(st), Some(u), Some(bx)) = (w.upgrade(), u.upgrade(), bx.upgrade()) else { return };
                let (g, p) = (g.clone(), p.clone());
                st.clone().spawn(async move {
                    let d = gtk::FileDialog::builder().title(tr(keep)).initial_folder(&gio::File::for_path(&p)).modal(true).build();
                    let Some(p) = d.select_folder_future(Some(&st.win)).await.ok().and_then(|f| f.path()) else { return };
                    let g2 = g.clone();
                    match engine::bg(move || lab::keep(&g2, &p)).await {
                        Ok(_) => st.toast(tr("lab.kept")),
                        Err(e) => st.toast(&say_copy(&e)),
                    }
                    u.copies(&g, &bx);
                });
            });
        }
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.set_widget_name("copies");
        b.append(&list);
        self.copies(g, &b);
        tv.set_content(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&b).build()));
        d.set_child(Some(&tv));
        d.present(Some(&st.win));
    }

    fn copies(self: &Rc<Self>, g: &Place, b: &gtk::Box) {
        let Some(list) = b.last_child().and_downcast::<gtk::Box>().filter(|l| l.widget_name() == "copies") else { return };
        let (u, g, b) = (self.clone(), g.clone(), b.downgrade());
        glib::spawn_future_local(async move {
            let g2 = g.clone();
            let l = engine::bg(move || lab::copies(&g2)).await;
            widgets::clear(&list);
            let h = heading(tr("lab.copies"));
            h.add_css_class("basket-part");
            list.append(&h);
            if l.is_empty() {
                list.append(&label(tr("lab.no_copies"), &["basket-sub"]));
            }
            for c in l {
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                r.add_css_class("opt");
                let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
                v.set_hexpand(true);
                v.set_valign(gtk::Align::Center);
                let name = c.from.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let n = short(&name, "opt-name");
                n.set_tooltip_text(Some(&c.from.display().to_string()));
                v.append(&n);
                let mut words = vec![widgets::date(&c.at.to_string()), ltr(&glib::format_size(c.size))];
                if c.before {
                    words.push(tr("lab.before").into());
                }
                v.append(&label(&words.join(" · "), &["opt-what"]));
                r.append(&v);
                let x = ledge(tr("lab.back"));
                x.update_property(&[gtk::accessible::Property::Description(&name)]);
                let (u, g, b) = (Rc::downgrade(&u), g.clone(), b.clone());
                x.connect_clicked(move |_| {
                    if let (Some(u), Some(b)) = (u.upgrade(), b.upgrade()) {
                        u.back(&g, &c, &b);
                    }
                });
                r.append(&x);
                list.append(&r);
            }
        });
    }

    fn back(self: &Rc<Self>, g: &Place, c: &Copy, b: &gtk::Box) {
        let Some(st) = self.st.upgrade() else { return };
        let (u, g, c, b) = (self.clone(), g.clone(), c.clone(), b.clone());
        st.clone().spawn(async move {
            let d = adw::AlertDialog::new(Some(tr("lab.back_q")), Some(&trf("lab.back_d", &[&ltr(&c.from.display().to_string())])));
            d.add_response("cancel", tr("common.cancel"));
            d.add_response("back", tr("lab.back"));
            d.set_close_response("cancel");
            if d.choose_future(Some(&st.win)).await != "back" {
                return;
            }
            let g2 = g.clone();
            match engine::bg(move || lab::put_back(&g2, &c)).await {
                Ok(()) => st.toast(tr("lab.was_back")),
                Err(e) => st.toast(&say_copy(&e)),
            }
            u.copies(&g, &b);
        });
    }
}

/// One file, of this kind (in small or capital letters).
async fn choose(st: &Rc<Studio>, title: &str, start: &Path, kind: &str) -> Option<PathBuf> {
    let f = gtk::FileFilter::new();
    f.add_suffix(kind.trim_start_matches("*."));
    f.set_name(Some(kind));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    let d = gtk::FileDialog::builder().title(title).initial_folder(&gio::File::for_path(start)).filters(&fl).modal(true).build();
    d.open_future(Some(&st.win)).await.ok()?.path()
}

fn open_path(st: &Rc<Studio>, p: &Path) {
    let st2 = st.clone();
    gtk::FileLauncher::new(Some(&gio::File::for_path(p))).launch(Some(&st.win), gio::Cancellable::NONE, move |r| {
        if let Err(e) = r {
            st2.toast(&e.to_string());
        }
    });
}

fn show_folder(st: &Rc<Studio>, p: &Path) {
    let st2 = st.clone();
    gtk::FileLauncher::new(Some(&gio::File::for_path(p))).open_containing_folder(Some(&st.win), gio::Cancellable::NONE, move |r| {
        if let Err(e) = r {
            st2.toast(&e.to_string());
        }
    });
}

/// Other programs for the same work, from the catalog.
fn tools(st: &Rc<Studio>) -> gtk::Box {
    let r = room();
    r.append(&heading(tr("lab.tools")));
    for (id, k) in [("ghidra", "lab.ghidra"), ("imhex", "lab.imhex")] {
        r.append(&super::settings::way(st, "apps", tr(k), move |st| st.go_at("center-apps", Some(id.into()))));
    }
    r
}

pub fn build(st: &Rc<Studio>, head: &Rc<Head>) -> gtk::Widget {
    theme::sheet(include_str!("../lab.css"), 17);
    head.say(tr("lab.title"), tr("lab.sub"));
    let page = Areas::new(GAP, plan);
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.add_css_class("games");
    c.append(&head.root);
    let g = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let part = |c: &gtk::Box, k: &'static str| {
        let h = heading(tr(k));
        h.add_css_class("lab-part");
        c.append(&h);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&widgets::spinner_box(tr("common.looking")));
        c.append(&b);
        b
    };
    let (now, games) = (part(&c, "lab.now"), part(&g, "lab.games"));
    page.put("c", &c);
    page.put("g", &g);
    let side = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(GAP));
    side.set_valign(gtk::Align::Start);
    let tool = room();
    tool.add_css_class("lab-tool");
    side.append(&tool);
    side.append(&tools(st));
    page.put("t", &side);
    let ui = Rc::new(Ui { st: Rc::downgrade(st), now, games, tool, running: RefCell::default(), places: RefCell::default(), read: Cell::new(false), busy: Cell::new(false) });
    st.keep(ui.clone());
    ui.fill_tool();
    let u = Rc::downgrade(&ui);
    st.spawn(async move {
        let l = engine::bg(|| lab::places(&andalus_core::data::home())).await;
        let Some(ui) = u.upgrade() else { return };
        ui.places.replace(l);
        ui.fill_games();
        drop(ui);
        // while the page is there; not looked at while nobody sees it
        loop {
            let Some(seen) = u.upgrade().map(|u| u.now.is_mapped() || !u.read.get()) else { return };
            if seen {
                let l = engine::bg(lab::sessions).await;
                let Some(ui) = u.upgrade() else { return };
                ui.look(l);
            }
            glib::timeout_future(Duration::from_secs(3)).await;
        }
    });
    super::scrolls(&page)
}
