//! Games → "The lab": what runs now with Proton, a way to open Cheat Engine in it, and copies of a
//! game's files before someone changes them. The tab is only there when it was turned on in
//! Settings > About (several presses on the version). What is safe here and why: core's lab.rs.
use super::gameready::nth_row;
use crate::engine::{self, Level};
use crate::i18n::{tr, trf};
use crate::kit::*;
use crate::studio::Studio;
use crate::theme;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::lab::{self, NotOut, Copy, CopyFail, Fail, Found, Place, Session};
use gtk::{gio, glib};
use crate::config::Table;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::Duration;

struct Ui {
    st: Weak<Studio>,
    head: Rc<Status>,
    now: Group,
    games: Group,
    tool: Group,
    running: RefCell<Vec<Session>>,
    places: RefCell<Vec<Place>>,
    /// the list of what runs was read at least once
    read: Cell<bool>,
    /// something is being unpacked
    busy: Cell<bool>,
    /// Cheat Engine, found on this PC and not chosen yet
    here: RefCell<Option<PathBuf>>,
}

thread_local! {
    static OPEN: RefCell<Weak<Ui>> = RefCell::default();
    /// the game that was started here and is waited for; it goes on when the page is left
    static WAIT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The page, when it is open, shows what is true now.
fn refresh() {
    if let Some(u) = OPEN.with_borrow(|u| u.upgrade()) {
        u.fill_now();
        u.fill_games();
        u.fill_tool();
        u.say();
    }
}

fn waits_for(compat: &Path) -> bool {
    WAIT.with_borrow(|w| w.as_deref() == Some(compat))
}

/// Cheat Engine, when it is still where it was.
fn engine_at(st: &Studio) -> Option<PathBuf> {
    let p = PathBuf::from(&st.settings.borrow().lab.engine);
    p.is_file().then_some(p)
}

/// The table that belongs to a game.
fn table_of(st: &Studio, g: &Place) -> Option<Table> {
    st.settings.borrow().lab.tables.get(&g.id.to_string()).cloned()
}

fn set_table(st: &Studio, g: &Place, t: Option<Table>) {
    let key = g.id.to_string();
    match t {
        Some(t) => st.settings.borrow_mut().lab.tables.insert(key, t),
        None => st.settings.borrow_mut().lab.tables.remove(&key),
    };
    st.settings.borrow().save();
}

fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Choose a game's table. One with a script in it is taken only after a question.
async fn choose_table(st: &Rc<Studio>, g: &Place) -> bool {
    let now = table_of(st, g).and_then(|t| Path::new(&t.path).parent().map(Path::to_path_buf)).or_else(|| engine_at(st).and_then(|e| e.parent().map(Path::to_path_buf)));
    let start = now.or_else(|| glib::user_special_dir(glib::UserDirectory::Downloads)).filter(|d| d.is_dir()).unwrap_or_else(glib::home_dir);
    let Some(p) = choose(st, tr("lab.t_which"), &start, &["ct", "zip", "7z", "rar"]).await else { return false };
    // (tables are often given away in an archive)
    let mut l = match engine::bg(move || lab::tables_in(&p)).await {
        Ok(l) => l,
        Err(e) => {
            tell(st, tr("lab.bad"), &trf("lab.bad_setup", &[&ltr(&e)]), false);
            return false;
        }
    };
    let p = if l.len() > 1 {
        let Some(i) = which(st, &l).await else { return false };
        l.swap_remove(i)
    } else {
        let Some(p) = l.pop() else {
            tell(st, tr("lab.bad"), tr("lab.t_none"), false);
            return false;
        };
        p
    };
    let Some(t) = trusted(st, &p).await else { return false };
    set_table(st, g, Some(t));
    refresh();
    true
}

/// One of several tables.
async fn which(st: &Rc<Studio>, l: &[PathBuf]) -> Option<usize> {
    let d = adw::AlertDialog::new(Some(tr("lab.t_which")), Some(tr("lab.t_several")));
    let names: Vec<String> = l.iter().map(|p| file_name(&p.to_string_lossy())).collect();
    let list = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
    list.update_property(&[gtk::accessible::Property::Label(tr("lab.t_which"))]);
    d.set_extra_child(Some(&list));
    d.add_response("cancel", tr("common.cancel"));
    d.add_response("take", tr("lab.t_take"));
    d.set_close_response("cancel");
    d.set_default_response(Some("take"));
    (d.choose_future(Some(&st.host)).await == "take").then_some(list.selected() as usize).filter(|i| *i < l.len())
}

/// What is wrong with a choice, to be read in peace; with the way to the right page.
fn tell(st: &Rc<Studio>, title: &str, text: &str, site: bool) {
    let d = adw::AlertDialog::new(Some(title), Some(text));
    d.add_response("close", tr("common.close"));
    if site {
        d.add_response("site", tr("lab.site"));
    }
    d.set_close_response("close");
    let w = Rc::downgrade(st);
    d.connect_response(Some("site"), move |_, _| {
        if let Some(st) = w.upgrade() {
            super::eac::open_uri(&st, lab::SITE);
        }
    });
    d.present(Some(&st.host));
}

/// The chosen file is only a downloader. Nothing may go online here, so the person gets the program
/// itself from where that file would have taken it.
fn only_loads(st: &Rc<Studio>, at: &str) {
    let d = adw::AlertDialog::new(Some(tr("lab.loader")), Some(&trf("lab.loader_d", &[&ltr(at)])));
    d.add_response("close", tr("common.close"));
    d.add_response("get", tr("lab.loader_go"));
    d.set_response_appearance("get", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("get"));
    d.set_close_response("close");
    d.set_prefer_wide_layout(true);
    let (w, at) = (Rc::downgrade(st), at.to_string());
    d.connect_response(Some("get"), move |_, _| {
        if let Some(st) = w.upgrade() {
            super::eac::open_uri(&st, &at);
        }
    });
    d.present(Some(&st.host));
}

/// The program is not signed by its maker, or not what was signed: only when the person says so.
async fn unsigned(st: &Rc<Studio>, p: &Path) -> bool {
    let d = adw::AlertDialog::new(Some(tr("lab.unsigned")), Some(&trf("lab.unsigned_d", &[&ltr(&p.display().to_string())])));
    d.add_response("cancel", tr("common.cancel"));
    d.add_response("use", tr("lab.unsigned_go"));
    d.set_response_appearance("use", adw::ResponseAppearance::Destructive);
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    d.choose_future(Some(&st.host)).await == "use"
}

async fn trusted(st: &Rc<Studio>, p: &Path) -> Option<Table> {
    let p2 = p.to_path_buf();
    let (script, mark) = engine::bg(move || (lab::has_script(&p2), lab::mark(&p2))).await;
    let Some(mark) = mark else {
        st.toast(&say_fail(&Fail::Gone));
        return None;
    };
    if script {
        let d = adw::AlertDialog::new(Some(tr("lab.script")), Some(tr("lab.script_d")));
        d.add_response("cancel", tr("common.cancel"));
        d.add_response("open", tr("lab.script_go"));
        d.set_close_response("cancel");
        d.set_default_response(Some("cancel"));
        if d.choose_future(Some(&st.host)).await != "open" {
            return None;
        }
    }
    Some(Table { path: p.to_string_lossy().into_owned(), mark, despite: String::new() })
}

/// The table is for another version of the game: open it anyway, or another one.
fn misfit_dialog(name: &str, m: &lab::Misfit) -> adw::AlertDialog {
    let d = adw::AlertDialog::new(Some(tr(if m.table < m.game { "lab.old_t" } else { "lab.new_t" })), Some(&trf("lab.fit_d", &[&ltr(name), &ltr(&m.table.to_string()), &ltr(&m.game.to_string())])));
    d.add_response("cancel", tr("common.cancel"));
    d.add_response("go", tr("lab.fit_go"));
    if let Some(n) = &m.nearer {
        d.set_body(&format!("{}\n\n{}", d.body(), trf("lab.fit_near", &[&in_a_line(&file_name(&n.to_string_lossy()))])));
        d.add_response("near", tr("lab.fit_use"));
    } else {
        d.add_response("other", tr("lab.go_other"));
    }
    d.set_prefer_wide_layout(true);
    let best = if m.nearer.is_some() { "near" } else { "other" };
    d.set_response_appearance(best, adw::ResponseAppearance::Suggested);
    d.set_default_response(Some(best));
    d.set_close_response("cancel");
    d
}

/// The game's table if it is there and still what it was; one that changed is asked about again, and
/// one that was made for another version of the game is told once.
async fn ready_table(st: &Rc<Studio>, g: &Place) -> Option<PathBuf> {
    loop {
        let t = table_of(st, g)?;
        let p = PathBuf::from(&t.path);
        if lab::mark(&p).as_deref() != Some(t.mark.as_str()) {
            let t = trusted(st, &p).await?;
            set_table(st, g, Some(t));
        }
        let (p2, g2) = (p.clone(), g.clone());
        let Some(m) = engine::bg(move || lab::misfit(&p2, &g2)).await.filter(|m| m.game.to_string() != t.despite) else { return Some(p) };
        let d = misfit_dialog(&file_name(&t.path), &m);
        match d.choose_future(Some(&st.host)).await.as_str() {
            "go" => {
                let now = Table { despite: m.game.to_string(), ..table_of(st, g)? };
                set_table(st, g, Some(now));
                return Some(p);
            }
            "near" => {
                let t = trusted(st, &m.nearer?).await?;
                set_table(st, g, Some(t));
                refresh();
            }
            "other" if choose_table(st, g).await => {}
            _ => return None,
        }
    }
}

/// Open Cheat Engine in a game that runs, and wait until it is seen there.
async fn open_in(st: &Rc<Studio>, compat: PathBuf, table: Option<PathBuf>) {
    let Some(exe) = engine_at(st) else {
        refresh();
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
        if let Some(u) = OPEN.with_borrow(|u| u.upgrade()) {
            u.look(l);
        }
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

/// So long a game may take to come up (its first start compiles shaders), and so long it runs
/// before the table is opened: the game itself is there by then, and so is an anti-cheat.
const PATIENCE: u32 = 600;
const SETTLE: u32 = 20;

/// Start the game through Steam, wait for it, open its table in it.
async fn play(st: &Rc<Studio>, g: Place) {
    let Some(table) = ready_table(st, &g).await else { return refresh() };
    WAIT.set(Some(g.compat.clone()));
    refresh();
    super::eac::open_uri(st, &lab::start_url(g.id));
    st.toast(&trf("lab.starting", &[&ltr(&g.name)]));
    let (mut waited, mut up) = (0, 0);
    while up < SETTLE {
        if waited >= PATIENCE {
            WAIT.set(None);
            refresh();
            return st.toast(&trf("lab.no_start", &[&ltr(&g.name)]));
        }
        glib::timeout_future(Duration::from_secs(2)).await;
        waited += 2;
        // (cancelled, or another game was started since)
        if !waits_for(&g.compat) {
            return;
        }
        let c = g.compat.clone();
        let there = engine::bg(move || lab::sessions().iter().any(|s| s.compat == c)).await;
        up = if there { up + 2 } else { 0 };
    }
    if !waits_for(&g.compat) {
        return;
    }
    WAIT.set(None);
    refresh();
    open_in(st, g.compat, Some(table)).await;
}

/// A file's name in one line of a row: a long one loses its middle, never its end. (A row must not
/// grow when a table is chosen.)
fn in_a_line(name: &str) -> String {
    const MOST: usize = 34;
    let c: Vec<char> = name.chars().collect();
    if c.len() <= MOST {
        return ltr(name);
    }
    ltr(&format!("{}…{}", c[..MOST - 13].iter().collect::<String>(), c[c.len() - 12..].iter().collect::<String>()))
}

fn small_line(text: &str) -> gtk::Label {
    label(text, &["lab-p"])
}

/// One game's window: its table, its folders, the copies.
struct Files {
    g: Place,
    table: Group,
    copies: Group,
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
        self.st.upgrade().and_then(|st| engine_at(&st))
    }

    fn set_engine(&self, p: &Path) {
        if let Some(st) = self.st.upgrade() {
            st.settings.borrow_mut().lab.engine = p.to_string_lossy().into_owned();
            st.settings.borrow().save();
        }
    }

    /// `b` does this, while the page is there.
    fn on(self: &Rc<Self>, b: gtk::Button, f: impl Fn(&Rc<Ui>) + 'static) -> gtk::Button {
        let u = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                f(&u);
            }
        });
        b
    }

    /// The heading: what there is to do here now.
    fn say(&self) {
        let l = self.running.borrow();
        let t = if self.engine().is_none() {
            tr("lab.h_first").to_string()
        } else if let Some(s) = l.iter().find(|s| s.guard.is_none()).or(l.first()) {
            trf("lab.h_run", &[&ltr(&self.place(s).name)])
        } else {
            tr("lab.h_none").to_string()
        };
        self.head.say(&format!("{}: {t}", tr("lab.title")), tr("lab.sub"));
    }

    fn place(&self, s: &Session) -> Place {
        self.places.borrow().iter().find(|p| p.compat == s.compat).cloned().unwrap_or_else(|| Place::of(s))
    }

    fn fill_now(self: &Rc<Self>) {
        self.now.clear();
        let l = self.running.borrow();
        if l.is_empty() {
            self.now.add(&Row::new(Sign::Glyph("clock"), tr("lab.none_t"), tr("lab.none")));
            return;
        }
        let ready = self.engine().is_some();
        // (one main button on the page: the first game's first)
        let mut main = ready;
        for s in l.iter() {
            let g = self.place(s);
            let what = match (s.guard, s.open, ready) {
                (Some(w), _, _) => trf("lab.guard", &[&ltr(w)]),
                (None, true, _) => tr("lab.open_d").into(),
                (None, false, true) => tr("lab.runs_d").into(),
                (None, false, false) => tr("lab.first").into(),
            };
            let row = Row::new(Sign::Glyph(if s.guard.is_some() { "lock" } else { "game" }), &g.name, &what);
            if s.guard.is_some() {
                row.state(tr("lab.guarded"), Level::Fail);
            } else if s.open {
                row.state(tr("lab.is_open"), Level::Ok);
            }
            let acts = adw::WrapBox::new();
            acts.add_css_class("lab-acts");
            acts.set_child_spacing(theme::rem(0.6));
            acts.set_line_spacing(theme::rem(0.5));
            if s.guard.is_none() && !s.open {
                let has = self.st.upgrade().is_some_and(|st| table_of(&st, &g).is_some());
                for (k, table, new) in [("lab.go_saved", true, false), (if has { "lab.go_plain" } else { "lab.go" }, false, false), (if has { "lab.go_other" } else { "lab.go_table" }, true, true)] {
                    if k == "lab.go_saved" && !has {
                        continue;
                    }
                    let g = g.clone();
                    let b = if std::mem::take(&mut main) { main_button(tr(k)) } else { button(tr(k)) };
                    let x = self.on(b, move |u| u.open(&g, table, new));
                    x.set_sensitive(ready);
                    acts.append(&x);
                }
            }
            // (a game that is in no list of Steam's; the others stand below)
            if !self.places.borrow().iter().any(|p| p.compat == g.compat) {
                acts.append(&self.on(button(tr("lab.files")), move |u| u.files(&g)));
            }
            if acts.first_child().is_some() {
                row.under(&acts);
            }
            self.now.add(&row);
        }
    }

    fn fill_games(self: &Rc<Self>) {
        self.games.clear();
        let l = self.places.borrow();
        if l.is_empty() {
            self.games.add(&Row::new(Sign::Glyph("game"), tr("lab.no_games_t"), tr("lab.no_games")));
        }
        let Some(st) = self.st.upgrade() else { return };
        for g in l.iter() {
            let table = table_of(&st, g);
            // (a line in every row: none grows when a table is chosen)
            let r = thing_row(Sign::Glyph("game"), &g.name, &table.as_ref().map_or_else(|| tr("lab.go_plain").to_string(), |t| in_a_line(&file_name(&t.path))), Level::Info);
            let (u, g2) = (Rc::downgrade(self), g.clone());
            let files = move || {
                if let Some(u) = u.upgrade() {
                    u.files(&g2);
                }
            };
            if table.is_none() {
                r.row.leads(files);
            } else {
                r.row.tells(files);
                if waits_for(&g.compat) {
                    r.act(tr("lab.stop"), || {
                        WAIT.set(None);
                        refresh();
                    });
                } else {
                    let (w, g2) = (Rc::downgrade(&st), g.clone());
                    let x = r.act(tr("lab.play"), move || {
                        if let Some(st) = w.upgrade() {
                            let g = g2.clone();
                            // (not counted as busy: a game may take minutes)
                            glib::spawn_future_local(async move { play(&st, g).await });
                        }
                    });
                    x.set_sensitive(self.engine().is_some() && !self.running.borrow().iter().any(|s| s.compat == g.compat));
                }
            }
            self.games.add(&r.row);
        }
    }

    fn fill_tool(self: &Rc<Self>) {
        let t = &self.tool;
        t.clear();
        if self.busy.get() {
            let r = Row::new(Sign::Glyph("tool"), tr("lab.unpacking"), "");
            r.busy(true);
            t.add(&r);
            return;
        }
        let folder = |p: &Path| ltr(&p.parent().unwrap_or(p).display().to_string());
        let other = |k: &'static str| {
            let r = Row::new(Sign::Glyph("find"), tr(k), "");
            let u = Rc::downgrade(self);
            r.leads(move || {
                if let Some(u) = u.upgrade() {
                    u.pick_folder();
                }
            });
            r
        };
        if let Some(p) = self.engine() {
            t.add(&Row::new(Sign::Glyph("check"), tr("lab.ready"), &folder(&p)));
            t.add(&other("lab.other"));
            return;
        }
        // (it lies on this PC already: one press)
        if let Some(p) = self.here.borrow().clone() {
            t.add(&Row::new(Sign::Glyph("check"), tr("lab.here"), &folder(&p)));
            let go = self.on(main_button(tr("lab.use")), move |u| {
                if let Some(st) = u.st.upgrade() {
                    let (u, p) = (u.clone(), p.clone());
                    st.clone().spawn(async move { u.take(&st, Found::Engine(p)).await });
                }
            });
            go.set_halign(gtk::Align::Start);
            go.add_css_class("lab-go");
            t.add_free(&go);
            t.add(&other("lab.other"));
            return;
        }
        t.add_free(&small_line(tr("lab.need")));
        let site = self.on(main_button(tr("lab.site")), |u| {
            if let Some(st) = u.st.upgrade() {
                super::eac::open_uri(&st, lab::SITE);
            }
        });
        let pick = self.on(button(tr("lab.pick")), Ui::pick_file);
        for (n, name, what, b) in [(1, "lab.s1_t", "lab.s1", site), (2, "lab.s2_t", "lab.s2", pick)] {
            let r = nth_row(n, tr(name), tr(what));
            b.set_halign(gtk::Align::Start);
            b.add_css_class("lab-under");
            r.under(&b);
            t.add(&r);
        }
        // (what unpacks an installer; whoever has the folder already does not need it)
        if !andalus_core::system::have("wine") {
            let r = do_row(Sign::Glyph("info"), "Wine", tr("lab.wine_d"), tr("lab.wine"));
            let w = self.st.clone();
            r.on_press(move || {
                if let Some(st) = w.upgrade() {
                    let title = "Wine".to_string();
                    st.review(andalus_core::profile::Profile { name: title.clone(), apps: vec!["wine-staging".into()], ..Default::default() }, title);
                }
            });
            t.add(&r.row);
        }
        t.add(&other("lab.folder"));
    }

    fn look(self: &Rc<Self>, l: Vec<Session>) {
        if self.read.replace(true) && same(&self.running.borrow(), &l) {
            return;
        }
        self.running.replace(l);
        self.fill_now();
        self.fill_games();
        self.say();
    }

    fn pick_file(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let u = self.clone();
        st.clone().spawn(async move {
            let start = glib::user_special_dir(glib::UserDirectory::Downloads).filter(|d| d.is_dir()).unwrap_or_else(glib::home_dir);
            let Some(p) = choose(&st, tr("lab.pick"), &start, &["exe", "zip", "7z", "rar"]).await else { return };
            u.work(true);
            let r = match engine::bg(move || lab::in_file(&p)).await.map_err(NotOut::Other) {
                Ok(Found::Setup(_)) if !andalus_core::system::have("wine") => {
                    u.work(false);
                    return tell(&st, tr("lab.wine"), tr("lab.wine_d"), false);
                }
                // (what comes out of an installer is the program, or an error)
                Ok(Found::Setup(p)) => engine::bg(move || lab::unpack(&p)).await.map(Found::Engine),
                r => r,
            };
            u.work(false);
            match r {
                Ok(f) => u.take(&st, f).await,
                Err(NotOut::Loader(at)) => only_loads(&st, &at),
                Err(NotOut::Other(e)) => tell(&st, tr("lab.bad"), &trf("lab.bad_setup", &[&ltr(&e)]), true),
            }
        });
    }

    fn work(self: &Rc<Self>, on: bool) {
        self.busy.set(on);
        self.fill_tool();
    }

    /// Use what was chosen, or say what it is instead and where the right one is.
    async fn take(self: &Rc<Self>, st: &Rc<Studio>, f: Found) {
        match f {
            Found::Engine(p) => {
                let p2 = p.clone();
                if !engine::bg(move || lab::is_genuine(&p2)).await && !unsigned(st, &p).await {
                    return;
                }
                self.set_engine(&p);
                self.here.replace(None);
                st.toast(tr("lab.done"));
                refresh();
            }
            Found::Linux => tell(st, tr("lab.linux"), tr("lab.linux_d"), true),
            Found::Table => tell(st, tr("lab.is_table"), tr("lab.is_table_d"), false),
            Found::Setup(_) | Found::Nothing => tell(st, tr("lab.bad"), &trf("lab.bad_folder", &[&ltr(lab::EXE)]), true),
        }
    }

    fn pick_folder(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let u = self.clone();
        st.clone().spawn(async move {
            let d = gtk::FileDialog::builder().title(tr("lab.folder")).initial_folder(&gio::File::for_path(glib::home_dir())).modal(true).build();
            let Some(p) = d.select_folder_future(Some(&st.win)).await.ok().and_then(|f| f.path()) else { return };
            let f = engine::bg(move || lab::in_folder(&p)).await;
            u.take(&st, f).await;
        });
    }

    /// Open it in a game that runs: with the game's table, with one that is chosen now (and is the
    /// game's from then on), or alone.
    fn open(self: &Rc<Self>, g: &Place, table: bool, new: bool) {
        let Some(st) = self.st.upgrade() else { return };
        let g = g.clone();
        glib::spawn_future_local(async move {
            if new && !choose_table(&st, &g).await {
                return;
            }
            let t = if table { ready_table(&st, &g).await } else { None };
            if table && t.is_none() {
                return;
            }
            open_in(&st, g.compat, t).await;
        });
    }

    /// The game's table in its window: which one, another one, none. (Both buttons are always there.)
    fn table_row(self: &Rc<Self>, f: &Rc<Files>) {
        f.table.clear();
        let Some(st) = self.st.upgrade() else { return };
        let t = table_of(&st, &f.g);
        let r = thing_row(Sign::None, &t.as_ref().map_or_else(|| tr("lab.no_table").to_string(), |t| in_a_line(&file_name(&t.path))), "", Level::Info);
        if let Some(t) = &t {
            r.row.set_tooltip_text(Some(&t.path));
        }
        let (u, w) = (Rc::downgrade(self), Rc::downgrade(f));
        r.act(tr("lab.forget"), move || {
            if let (Some(u), Some(f)) = (u.upgrade(), w.upgrade()) {
                if let Some(st) = u.st.upgrade() {
                    set_table(&st, &f.g, None);
                }
                refresh();
                u.table_row(&f);
            }
        })
        .set_sensitive(t.is_some());
        let (u, w) = (Rc::downgrade(self), Rc::downgrade(f));
        let choose = r.act(tr("lab.t_choose"), move || {
            let (Some(u), Some(f)) = (u.upgrade(), w.upgrade()) else { return };
            let Some(st) = u.st.upgrade() else { return };
            glib::spawn_future_local(async move {
                if choose_table(&st, &f.g).await {
                    u.table_row(&f);
                }
            });
        });
        f.table.add(&r.row);
        // (the button that was pressed is gone: without a new place for the keyboard Esc would do nothing)
        if choose.root().is_some() {
            choose.grab_focus();
        }
    }

    /// A game's table, its folders and the copies of its files.
    fn files(self: &Rc<Self>, g: &Place) {
        let Some(st) = self.st.upgrade() else { return };
        let s = sheet(&g.name, 38.0);
        let f = Rc::new(Files { g: g.clone(), table: group(tr("lab.table"), tr("lab.table_d")), copies: group(tr("lab.copies"), "") });
        self.table_row(&f);
        s.body.append(&f.table.root);
        // (as high from the first as with some copies in it: these are read after it is open)
        s.dialog.set_content_height(theme::rem(34.0));
        let folders = group(tr("lab.files"), tr("lab.files_d"));
        for (p, open, keep) in [(g.folder.clone(), "lab.d_game", "lab.k_game"), (g.saves(), "lab.d_saves", "lab.k_saves")] {
            let Some(p) = p else { continue };
            let r = thing_row(Sign::None, tr(open), "", Level::Info);
            let (w, p2) = (Rc::downgrade(&st), p.clone());
            r.act(tr("lab.see"), move || {
                if let Some(st) = w.upgrade() {
                    open_path(&st, &p2);
                }
            });
            let (u, w) = (Rc::downgrade(self), Rc::downgrade(&f));
            r.act(tr("lab.keep"), move || {
                let (Some(u), Some(f), p) = (u.upgrade(), w.upgrade(), p.clone()) else { return };
                let Some(st) = u.st.upgrade() else { return };
                st.clone().spawn(async move {
                    let d = gtk::FileDialog::builder().title(tr(keep)).initial_folder(&gio::File::for_path(&p)).modal(true).build();
                    let Some(p) = d.select_folder_future(Some(&st.win)).await.ok().and_then(|f| f.path()) else { return };
                    let g = f.g.clone();
                    match engine::bg(move || lab::keep(&g, &p)).await {
                        Ok(_) => st.toast(tr("lab.kept")),
                        Err(e) => st.toast(&say_copy(&e)),
                    }
                    u.copies(&f);
                });
            });
            folders.add(&r.row);
        }
        // (neither is there: a game that was taken off this PC)
        if g.folder.is_some() || g.saves().is_some() {
            s.body.append(&folders.root);
        }
        s.body.append(&f.copies.root);
        self.copies(&f);
        // (it lives as long as its window)
        s.dialog.connect_closed(move |_| {
            let _ = &f;
        });
        s.dialog.present(Some(&st.host));
    }

    fn copies(self: &Rc<Self>, f: &Rc<Files>) {
        let (u, f) = (self.clone(), f.clone());
        glib::spawn_future_local(async move {
            let g = f.g.clone();
            let l = engine::bg(move || lab::copies(&g)).await;
            f.copies.clear();
            if l.is_empty() {
                f.copies.add(&Row::new(Sign::None, tr("lab.no_copies"), ""));
            }
            for c in l {
                let name = c.from.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let mut words = vec![widgets::date(&c.at.to_string()), ltr(&glib::format_size(c.size))];
                if c.before {
                    words.push(tr("lab.before").into());
                }
                let r = do_row(Sign::None, &name, &words.join(" · "), tr("lab.back"));
                r.row.set_tooltip_text(Some(&c.from.display().to_string()));
                let (u, w) = (Rc::downgrade(&u), Rc::downgrade(&f));
                r.on_press(move || {
                    if let (Some(u), Some(f)) = (u.upgrade(), w.upgrade()) {
                        u.back(&f, &c);
                    }
                });
                f.copies.add(&r.row);
            }
        });
    }

    fn back(self: &Rc<Self>, f: &Rc<Files>, c: &Copy) {
        let Some(st) = self.st.upgrade() else { return };
        let q = Ask { title: tr("lab.back_q").into(), text: trf("lab.back_d", &[&ltr(&c.from.display().to_string())]), verb: tr("lab.back").into(), danger: false };
        let (u, f, c) = (self.clone(), f.clone(), c.clone());
        ask(&st, q, move |st| {
            st.clone().spawn({
                let st = st.clone();
                async move {
                    let g = f.g.clone();
                    match engine::bg(move || lab::put_back(&g, &c)).await {
                        Ok(()) => st.toast(tr("lab.was_back")),
                        Err(e) => st.toast(&say_copy(&e)),
                    }
                    // (as above: the pressed button goes with the old list)
                    f.table.root.child_focus(gtk::DirectionType::TabForward);
                    u.copies(&f);
                }
            });
        });
    }
}

/// One file of these kinds (in small or capital letters).
async fn choose(st: &Rc<Studio>, title: &str, start: &Path, kinds: &[&str]) -> Option<PathBuf> {
    let f = gtk::FileFilter::new();
    for k in kinds {
        f.add_suffix(k);
    }
    f.set_name(Some(&kinds.iter().map(|k| format!("*.{k}")).collect::<Vec<_>>().join(" ")));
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

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let head = status(st);
    let p = page(st, &head);
    let (now, games) = (group(tr("lab.now"), ""), group(tr("lab.games"), ""));
    let tool = group("Cheat Engine", tr("lab.licence"));
    now.add(&loading(1));
    games.add(&loading(4));
    // what runs, and the games under it, stay together in one column. Without the program it comes first.
    let play = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(1.2));
    play.append(&now.root);
    play.append(&games.root);
    if engine_at(st).is_some() {
        p.put(&play);
        p.put(&tool.root);
    } else {
        p.put(&tool.root);
        p.put(&play);
    }
    // other programs for the same work, from the catalog
    p.last(&links(tr("lab.tools"), &[("ghidra", "lab.ghidra"), ("imhex", "lab.imhex")].map(|(id, k)| link_row(st, Sign::Glyph("apps"), tr(k), "", To::Page("center-apps", Some(id))))));
    let ui = Rc::new(Ui { st: Rc::downgrade(st), head, now, games, tool, running: RefCell::default(), places: RefCell::default(), read: Cell::new(false), busy: Cell::new(false), here: RefCell::default() });
    OPEN.set(Rc::downgrade(&ui));
    st.keep(ui.clone());
    ui.say();
    ui.fill_tool();
    let u = Rc::downgrade(&ui);
    st.spawn(async move {
        let l = engine::bg(|| lab::places(&andalus_core::data::home())).await;
        let Some(ui) = u.upgrade() else { return };
        ui.places.replace(l);
        ui.fill_games();
        if ui.engine().is_none() {
            let here = engine::bg(|| lab::around(&andalus_core::data::home())).await;
            if here.is_some() {
                ui.here.replace(here);
                ui.fill_tool();
            }
        }
        drop(ui);
        // while the page is there; not looked at while nobody sees it
        loop {
            let Some(seen) = u.upgrade().map(|u| u.now.root.is_mapped() || !u.read.get()) else { return };
            if seen {
                let l = engine::bg(lab::sessions).await;
                let Some(ui) = u.upgrade() else { return };
                ui.look(l);
            }
            glib::timeout_future(Duration::from_secs(3)).await;
        }
    });
    p.widget()
}

/// The lab's questions, for pictures of them (ANDALUS_CENTER_SHOT_PRESS=lab:<which>).
pub fn show_question(st: &Rc<Studio>, which: &str) {
    let v = |n: u64| andalus_core::winexe::Version(n << 32);
    match which {
        "loader" => only_loads(st, "https://example.org/releases/download/CheatEngine77.exe"),
        "unsigned" => {
            let st2 = st.clone();
            st.spawn(async move {
                unsigned(&st2, Path::new("/home/someone/Downloads/CheatEngine77.exe")).await;
            });
        }
        _ => {
            let nearer = (which == "near").then(|| PathBuf::from("/x/A table for this version v2.0.CT"));
            misfit_dialog("My table.CT", &lab::Misfit { table: v(1 << 16), game: v(2 << 16), nearer }).present(Some(&st.host));
        }
    }
}
