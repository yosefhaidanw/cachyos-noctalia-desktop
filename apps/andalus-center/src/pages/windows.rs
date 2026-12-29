//! "I come from Windows": what does the job of the programs one used there (each installed through
//! the usual review), where the places of Windows are here, and the way to one's files on the
//! Windows disk and to the browser's own import. Reached from Home, Apps, the end of the setup and
//! the search. What it says is in data/guides; the rule for Windows disks in core's `windisk`.
use super::apps::{pic, Ends};
use crate::engine::{self, Ctx};
use crate::i18n::{app_name, lang, tr, trf};
use crate::kit::*;
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::theme;
use crate::udisks::{self, Fail};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::App;
use andalus_core::guide::{Fit, Guide, Place, Program, Target};
use andalus_core::l10n::Lang;
use andalus_core::roles;
use andalus_core::windisk::{self, Disk, Folder, Inside, Kind};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::{Rc, Weak};

const APPS: &str = "apps";
const PLACES: &str = "places";
const FILES: &str = "files";

/// The places by what one wants to do, not by what Windows calls them.
const WHERE: [(&str, &[&str]); 6] = [
    ("wn.g_apps", &["uninstall", "exe", "store", "default-apps", "startup"]),
    ("wn.g_files", &["my-files", "drives", "recycle-bin", "disk-management"]),
    ("wn.g_look", &["snipping-tool", "display", "personalise", "night-light"]),
    ("wn.g_devices", &["sound", "keyboard", "mouse", "printers", "network"]),
    ("wn.g_system", &["control-panel", "task-manager", "drivers", "windows-update", "device-manager", "power", "cmd", "registry"]),
    ("wn.g_wrong", &["troubleshooter", "restore-point", "firewall"]),
];

/// A disk whose folders are shown.
struct Opened {
    at: String,
    inside: Inside,
    /// None: the kernel does not say
    read_only: Option<bool>,
    /// by this page: it can be closed here
    ours: bool,
}

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    guide: Guide,
    /// where each place leads on this PC (none: only the answer)
    targets: Vec<Option<Target>>,
    ends: Rc<Ends>,
    page: Page,
    entry: gtk::SearchEntry,
    tabs: Choice,
    disks: RefCell<gtk::Box>,
    opened: RefCell<HashMap<String, Opened>>,
    /// what was found last
    found: RefCell<Option<Vec<Disk>>>,
    /// what went wrong, under which disk
    trouble: RefCell<Option<(String, String)>>,
    asked: Cell<bool>,
    /// a disk is being opened or closed
    busy: Cell<bool>,
}

// ---------------------------------------------------------------------------------- finding it

/// What fits, the best first: the programs, the places by their numbers, and whether a place fits
/// best. By the same rules as the search over everything.
fn found<'a>(g: &'a Guide, q: &str) -> (Vec<&'a Program>, Vec<usize>, bool) {
    let words: Vec<(String, String)> = g.programs.iter().map(|p| (format!("{}\n{}", p.name, p.ar), p.find.clone())).chain(g.places.iter().map(|p| (format!("{}\n{}", p.name.get(Lang::En), p.name.get(Lang::Ar)), p.find.clone()))).collect();
    let n = g.programs.len();
    let all = crate::find::fitting(q, &words);
    let place_first = all.first().is_some_and(|i| *i >= n);
    let (apps, places): (Vec<usize>, Vec<usize>) = all.into_iter().partition(|i| *i < n);
    (apps.into_iter().map(|i| &g.programs[i]).collect(), places.into_iter().map(|i| i - n).collect(), place_first)
}

/// What the search over everything knows of this page: its id, its name in the window's language,
/// both names and further words. Programs that are in Apps under the same name are not said twice.
pub fn entries(g: &Guide, ctx: &Ctx) -> Vec<(String, String, String, String)> {
    let known = |p: &Program| p.fit == Fit::Same && p.apps.first().and_then(|a| ctx.cat.app(a)).is_some_and(|a| a.name_in(Lang::En).eq_ignore_ascii_case(&p.name));
    let apps = g.programs.iter().filter(|p| !known(p)).map(|p| (p.id.clone(), p.name_in(lang()).to_string(), format!("{}\n{}", p.name, p.ar), p.find.clone()));
    let places = g.places.iter().map(|p| (p.id.clone(), p.name.get(lang()).to_string(), format!("{}\n{}", p.name.get(Lang::En), p.name.get(Lang::Ar)), p.find.clone()));
    apps.chain(places).collect()
}

// ------------------------------------------------------------------------------------- places

/// Is this there on this PC? Reads files: not on the UI thread.
fn is_here(t: &Target, kde: bool) -> bool {
    match t {
        Target::Settings(None) => kde,
        Target::Settings(Some(m)) => kde && ["systemsettings", "systemsettings_qwidgets"].iter().any(|d| Path::new("/usr/lib/qt6/plugins/plasma/kcms").join(d).join(format!("{m}.so")).is_file()),
        Target::App(id) => roles::find_desktop(&format!("{id}.desktop")).is_some(),
        Target::Page(..) | Target::Home | Target::Trash => true,
    }
}

fn first_here(p: &Place, kde: bool) -> Option<Target> {
    p.open.iter().filter_map(|t| Target::parse(t).ok()).find(|t| is_here(t, kde))
}

fn open_uri(st: &Rc<Studio>, uri: &str) {
    let w = Rc::downgrade(st);
    gio::AppInfo::launch_default_for_uri_async(uri, gio::AppLaunchContext::NONE, gio::Cancellable::NONE, move |r| {
        if let (Err(e), Some(st)) = (r, w.upgrade()) {
            st.toast(e.message());
        }
    });
}

pub(super) fn open_folder(st: &Rc<Studio>, p: &Path) {
    open_uri(st, &gio::File::for_path(p).uri());
}

fn follow(st: &Rc<Studio>, t: &Target) {
    match t {
        Target::Page(p, at) => st.go_at(p, at.clone()),
        Target::Settings(None) => widgets::launch(st, "systemsettings"),
        Target::Settings(Some(m)) => widgets::launch_with(st, "systemsettings", &[m]),
        Target::App(id) => match roles::find_desktop(&format!("{id}.desktop")) {
            Some(p) => widgets::launch_with(st, "gio", &["launch", &p.to_string_lossy()]),
            None => st.toast(tr("wn.none")),
        },
        Target::Home => open_folder(st, &andalus_core::data::home()),
        Target::Trash => open_uri(st, "trash:///"),
    }
}

// --------------------------------------------------------------------------------------- rows

fn fit_word(f: Fit) -> &'static str {
    tr(match f {
        Fit::Same => "wn.same",
        Fit::Close => "wn.close",
        Fit::Web => "wn.web",
        Fit::None => "wn.nothing",
    })
}

impl Ui {
    /// The program's apps that this catalog has.
    fn apps<'a>(&'a self, p: &'a Program) -> impl Iterator<Item = &'a App> {
        p.apps.iter().filter_map(|a| self.ctx.cat.app(a))
    }

    /// The one that is shown: what is installed already, else the best.
    fn shown<'a>(&'a self, p: &'a Program) -> Option<&'a App> {
        // (the very same program is never shown as another one that happens to be here)
        let here = self.apps(p).find(|a| p.fit != Fit::Same && self.ctx.installed.contains_key(&a.id));
        here.or_else(|| self.apps(p).next())
    }

    /// The button into a page of this app that stands in for an app (the anti-cheat guide).
    fn page_button(&self, page: &str, name: &str) -> gtk::Button {
        let b = small_button(tr("wn.guide"));
        b.add_css_class("ap-wide");
        b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr("wn.guide")))]);
        let (w, page) = (self.st.clone(), page.to_string());
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                // (the games' page has the guide inside)
                st.go_at(&page, (page == "eac").then(|| "guide".to_string()));
            }
        });
        b
    }

    /// What it was there, and what does its job here. How they differ stands behind the row.
    fn program(self: &Rc<Self>, p: &Program) -> gtk::Widget {
        let app = self.shown(p);
        let name = p.name_in(lang());
        let same = app.is_some_and(|a| p.fit == Fit::Same && a.name_in(Lang::En).eq_ignore_ascii_case(&p.name));
        let sign = app.map_or(Sign::Glyph(if p.open.is_some() { "shield" } else { "game" }), |a| Sign::Pic(pic(&self.ctx, a)));
        let row = Row::new(sign, name, "").at(&p.id);
        match app {
            Some(_) if same && !p.care => row.set_what(fit_word(p.fit)),
            // (the catch stands behind the row: it says so, until one has the program)
            Some(a) if p.care && !self.ctx.installed.contains_key(&a.id) => row.what_is(&format!("{} · {}", app_name(a), tr("wn.care")), Level::Warn),
            Some(a) => row.set_what(&format!("{} · {}", app_name(a), fit_word(p.fit))),
            None if p.open.is_some() && p.care => row.what_is(tr("wn.care"), Level::Warn),
            None if p.open.is_some() => row.set_what(tr("or.eac")),
            None => row.what_is(fit_word(p.fit), Level::Warn),
        }
        match (app, &p.open) {
            (Some(a), _) => row.end_named(&self.ends.end(a, &app_name(a)), None),
            (None, Some(page)) => row.end_named(&self.page_button(page, name), None),
            _ => {}
        }
        let (u, id) = (Rc::downgrade(self), p.id.clone());
        row.tells(move || {
            if let Some(u) = u.upgrade() {
                if let Some(p) = u.guide.programs.iter().find(|p| p.id == id) {
                    u.details(p);
                }
            }
        });
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        cell.add_css_class("ap-cell");
        row.set_vexpand(true);
        cell.append(&row);
        cell.upcast()
    }

    fn list<'a>(self: &Rc<Self>, v: impl IntoIterator<Item = &'a Program>) -> Shelf {
        let s = Shelf::new(27.0, 21.0);
        s.set_gaps(1.4, 0.0);
        v.into_iter().for_each(|p| s.put(&self.program(p)));
        s
    }

    /// Everything about one program: the honest sentence, and each app that can take its place.
    fn details(self: &Rc<Self>, p: &Program) {
        let Some(st) = self.st.upgrade() else { return };
        let d = adw::Dialog::new();
        d.set_content_width(theme::rem(34.0));
        let name = p.name_in(lang());
        d.set_title(name);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("ap-about");
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let t = label(name, &["about-title"]);
        t.set_accessible_role(gtk::AccessibleRole::Heading);
        t.set_hexpand(true);
        top.append(&t);
        let x = widgets::close_button(&d);
        x.set_valign(gtk::Align::Start);
        top.append(&x);
        b.append(&top);
        b.append(&label(p.say.get(lang()), &["about-text"]));
        for a in self.apps(p) {
            let r = Row::new(Sign::Pic(pic(&self.ctx, a)), &app_name(a), super::apps::what(a));
            r.end_named(&self.ends.end(a, &app_name(a)), None);
            b.append(&r);
        }
        // (the page that sets it up, for a program that has one)
        if let (Some(page), false) = (&p.open, p.apps.is_empty()) {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.add_css_class("ap-foot");
            let go = self.page_button(page, name);
            let d2 = d.downgrade();
            go.connect_clicked(move |_| {
                if let Some(d) = d2.upgrade() {
                    d.force_close();
                }
            });
            line.append(&go);
            b.append(&line);
        }
        self.ends.sync();
        d.set_child(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&b).build()));
        d.present(Some(&st.host));
    }

    fn place(self: &Rc<Self>, i: usize) -> Row {
        let p = &self.guide.places[i];
        let row = Row::new(Sign::None, p.name.get(lang()), p.say.get(lang())).at(&p.id);
        if let Some(t) = &self.targets[i] {
            let (w, t) = (self.st.clone(), t.clone());
            row.leads(move || {
                if let Some(st) = w.upgrade() {
                    follow(&st, &t);
                }
            });
        }
        row
    }

    /// The open view, or what the typed words find in the whole guide.
    fn fill(self: &Rc<Self>) {
        let q = self.entry.text().trim().to_string();
        self.page.clear();
        self.page.root.vadjustment().set_value(0.0);
        let block = |title: &str, w: &gtk::Widget| {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.append(&super::apps::heading(title, None));
            b.append(w);
            self.page.wide(&b);
        };
        if q.is_empty() {
            match self.tabs.now().as_str() {
                PLACES => {
                    for (name, ids) in WHERE {
                        let g = group(tr(name), "");
                        ids.iter().filter_map(|id| self.guide.places.iter().position(|p| p.id == *id)).for_each(|i| g.add(&self.place(i)));
                        self.page.put(&g.root);
                    }
                }
                FILES => self.files(),
                _ => {
                    for g in &self.guide.groups {
                        block(g.name.get(lang()), self.list(self.guide.programs.iter().filter(|p| p.group == g.id)).upcast_ref());
                    }
                }
            }
            return self.ends.sync();
        }
        let (apps, places, place_first) = found(&self.guide, &q);
        // (what fits best stands on top, whichever of the two it is)
        for show_places in [place_first, !place_first] {
            if show_places && !places.is_empty() {
                let g = group(tr("wn.found_places"), "");
                places.iter().for_each(|i| g.add(&self.place(*i)));
                self.page.wide(&g.root);
            } else if !show_places && !apps.is_empty() {
                block(tr("wn.found_apps"), self.list(apps.iter().copied()).upcast_ref());
            }
        }
        if apps.is_empty() && places.is_empty() {
            let w = self.st.clone();
            self.page.wide(&void(Void::NotHere, tr("wn.none"), tr("wn.none_d"), Some((tr("wn.none_go"), Box::new(move || {
                if let Some(st) = w.upgrade() {
                    crate::find::open_with(&st, &q);
                }
            })))));
        }
        self.ends.sync();
    }

    /// One's files on the Windows disk, and what the browser had.
    fn files(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let g = group(tr("wn.files"), tr("wn.files_d"));
        let disks = gtk::Box::new(gtk::Orientation::Vertical, 0);
        g.add_free(&disks);
        self.disks.replace(disks);
        self.page.put(&g.root);
        self.page.put(&browser(&st, &self.ctx));
        if self.asked.replace(true) && !self.busy.get() { self.show_disks() } else { self.look() }
    }

    // --------------------------------------------------------------------------------- the disks

    /// Look for Windows disks, off the UI thread.
    fn look(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let disks = self.disks.borrow().clone();
        widgets::clear(&disks);
        disks.append(&widgets::spinner_box(tr("wn.looking")));
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let v = engine::bg(windisk::list).await;
            let Some(u) = u.upgrade() else { return };
            // what is not open any more is not shown as open
            u.opened.borrow_mut().retain(|path, o| o.ours && v.iter().flatten().any(|d| d.path == *path) && (windisk::fake().is_some() || windisk::read_only(&o.at).is_some()));
            u.found.replace(v);
            u.show_disks();
        });
    }

    fn show_disks(self: &Rc<Self>) {
        let disks = self.disks.borrow().clone();
        // (the pressed button goes with the rest: the keyboard stays among the disks)
        let there = disks.focus_child().is_some();
        widgets::clear(&disks);
        let found = self.found.borrow();
        let u = Rc::downgrade(self);
        let again = move || {
            if let Some(u) = u.upgrade() {
                u.trouble.replace(None);
                glib::idle_add_local_once(move || u.look());
            }
        };
        match found.as_deref() {
            None => disks.append(&failed(tr("wn.no_list"), "", "", Some(Box::new(again)))),
            Some([]) => disks.append(&void(Void::NotHere, tr("wn.no_disk"), tr("wn.no_disk_d"), Some((tr("wn.again"), Box::new(again))))),
            Some(v) => {
                v.iter().for_each(|d| disks.append(&self.disk(d)));
                let b = quiet_button(tr("wn.again"));
                b.set_halign(gtk::Align::Start);
                b.connect_clicked(move |_| again());
                disks.append(&b);
            }
        }
        if there {
            crate::tab::step(disks.upcast_ref(), gtk::DirectionType::TabForward);
        }
    }

    fn disk(self: &Rc<Self>, d: &Disk) -> gtk::Widget {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("wn-disk");
        let name = if d.label.is_empty() { tr("wn.disk") } else { d.label.as_str() };
        let gb = (d.size as f64 / 1e9).round() as u64;
        let size = widgets::ltr(&if gb >= 1000 { format!("{:.1} TB", d.size as f64 / 1e12) } else { format!("{gb} GB") });
        let facts: Vec<String> = [size, widgets::ltr(&d.model)].into_iter().filter(|s| !widgets::plain(s).is_empty()).collect();
        let top = Row::new(Sign::Glyph("ssd"), name, &facts.join(" · "));
        b.append(&top);
        let action = |text: &str| {
            let x = small_button(text);
            x.update_property(&[gtk::accessible::Property::Label(&format!("{text}: {name}"))]);
            x
        };
        let opened = self.opened.borrow();
        match (d.kind, opened.get(&d.path)) {
            (Kind::BitLocker, _) => {
                b.append(&label(tr("wn.locked"), &["ap-state"]));
                b.append(&label(tr("wn.locked_d"), &["ap-note"]));
            }
            (_, Some(o)) => self.folders(&b, d, o),
            _ => {
                let x = action(tr(if d.mounted.is_some() { "wn.show" } else { "wn.open_ro" }));
                let (u, d2) = (Rc::downgrade(self), d.clone());
                x.connect_clicked(move |x| {
                    if let Some(u) = u.upgrade() {
                        // (it stays pressable, or it would lose the keyboard: one at a time is enough)
                        if !u.busy.get() {
                            x.set_label(tr("wn.opening"));
                            u.open_disk(d2.clone());
                        }
                    }
                });
                top.end_named(&x, None);
                if d.mounted.is_none() {
                    b.append(&label(tr("wn.pass"), &["ap-note"]));
                }
            }
        }
        if let Some((_, why)) = self.trouble.borrow().as_ref().filter(|(p, _)| *p == d.path) {
            let l = label(why, &["about-care"]);
            l.set_accessible_role(gtk::AccessibleRole::Alert);
            b.append(&l);
        }
        b.upcast()
    }

    /// What of a person's there is on an open disk.
    fn folders(self: &Rc<Self>, b: &gtk::Box, d: &Disk, o: &Opened) {
        b.append(&label(tr(if o.read_only == Some(true) { "wn.is_ro" } else { "wn.is_rw" }), &["ap-state"]));
        if o.inside.asleep {
            b.append(&widgets::notice(Level::Warn, tr("wn.asleep"), tr("wn.asleep_d")));
        }
        let door = |text: &str, sub: &str, p: &Path| {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.set_valign(gtk::Align::Center);
            v.append(&label(text, &["ap-door-name"]));
            if !sub.is_empty() {
                v.append(&label(sub, &["ap-note"]));
            }
            let x = gtk::Button::builder().child(&v).build();
            x.add_css_class("ap-door");
            let (w, p) = (self.st.clone(), p.to_path_buf());
            x.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    open_folder(&st, &p);
                }
            });
            x
        };
        if o.inside.people.is_empty() {
            b.append(&label(tr("wn.no_people"), &["ap-note"]));
        }
        let mut cloud = false;
        for p in &o.inside.people {
            b.append(&label(&trf("wn.of", &[&p.name]), &["ap-state"]));
            if p.folders.is_empty() {
                b.append(&label(tr("wn.empty"), &["ap-note"]));
                b.append(&door(&p.name, "", &p.home));
                continue;
            }
            let s = Shelf::new(13.0, 8.5);
            s.set_gaps(0.6, 0.6);
            for (f, path, c) in &p.folders {
                cloud |= c;
                let name = tr(match f {
                    Folder::Desktop => "wn.f_desktop",
                    Folder::Documents => "wn.f_documents",
                    Folder::Downloads => "wn.f_downloads",
                    Folder::Pictures => "wn.f_pictures",
                    Folder::Music => "wn.f_music",
                    Folder::Videos => "wn.f_videos",
                });
                s.put(&door(name, if *c { "OneDrive" } else { "" }, path));
            }
            b.append(&s);
        }
        b.append(&label(tr("wn.copy"), &["ap-note"]));
        if cloud {
            b.append(&label(tr("wn.cloud"), &["ap-note"]));
        }
        let line = adw::WrapBox::new();
        line.set_child_spacing(theme::rem(0.8));
        let whole = quiet_button(tr("wn.whole"));
                        let (w, at) = (self.st.clone(), o.at.clone());
        whole.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                open_folder(&st, Path::new(&at));
            }
        });
        line.append(&whole);
        if o.ours {
            let shut = quiet_button(tr("wn.shut"));
                                    let (u, d) = (Rc::downgrade(self), d.clone());
            shut.connect_clicked(move |x| {
                if let Some(u) = u.upgrade() {
                    if !u.busy.get() {
                        x.set_label(tr("wn.shutting"));
                        u.close_disk(d.clone());
                    }
                }
            });
            line.append(&shut);
        }
        b.append(&line);
    }

    /// The person pressed the button: open it read-only (unless it is open), then look what is there.
    fn open_disk(self: &Rc<Self>, d: Disk) {
        let Some(st) = self.st.upgrade() else { return };
        self.trouble.replace(None);
        self.busy.set(true);
        let u = Rc::downgrade(self);
        st.spawn(async move {
            let ours = d.mounted.is_none();
            let sample = windisk::fake().and_then(|_| std::env::var("ANDALUS_CENTER_WIN_OPEN").ok());
            let at = match (&d.mounted, &sample) {
                (_, Some(folder)) => Ok(folder.clone()),
                (Some(at), _) => Ok(at.clone()),
                _ => udisks::open(&d).await,
            };
            match at {
                Ok(at) => {
                    let p = at.clone();
                    let (inside, ro) = engine::bg(move || (windisk::inside(Path::new(&p)), windisk::read_only(&p))).await;
                    let Some(u) = u.upgrade() else { return };
                    u.busy.set(false);
                    let read_only = if sample.is_some() { Some(ours) } else { ro };
                    u.opened.borrow_mut().insert(d.path.clone(), Opened { at, inside, read_only, ours });
                    u.show_disks();
                }
                Err(e) => {
                    let Some(u) = u.upgrade() else { return };
                    u.busy.set(false);
                    let why = match &e {
                        Fail::Missing => tr("wn.e_missing").to_string(),
                        Fail::NotAllowed => tr("wn.e_allowed").to_string(),
                        Fail::Changed => tr("wn.e_changed").to_string(),
                        Fail::Listed => tr("wn.e_listed").to_string(),
                        Fail::Writable => tr("wn.e_writable").to_string(),
                        Fail::Other(m) => format!("{} {}", tr("wn.e_other"), widgets::ltr(m)),
                    };
                    u.trouble.replace(Some((d.path.clone(), why)));
                    if e == Fail::Changed { u.look() } else { u.show_disks() }
                }
            }
        });
    }

    fn close_disk(self: &Rc<Self>, d: Disk) {
        let Some(st) = self.st.upgrade() else { return };
        self.busy.set(true);
        let u = Rc::downgrade(self);
        st.clone().spawn(async move {
            let r = udisks::close(&d).await;
            let Some(u) = u.upgrade() else { return };
            u.busy.set(false);
            match r {
                Ok(()) => {
                    u.opened.borrow_mut().remove(&d.path);
                    u.trouble.replace(None);
                    st.toast(tr("wn.shut_done"));
                    u.look();
                }
                Err(_) => {
                    u.trouble.replace(Some((d.path.clone(), tr("wn.shut_fail").into())));
                    u.show_disks();
                }
            }
        });
    }
}

// ------------------------------------------------------------------------------------ the browser

fn browser(st: &Rc<Studio>, ctx: &Rc<Ctx>) -> gtk::Box {
    let g = group(tr("wn.browser"), tr("wn.browser_d"));
    for (t, d) in [("wn.b1", "wn.b1_d"), ("wn.b2", "wn.b2_d")] {
        g.add(&Row::new(Sign::None, tr(t), tr(d)));
    }
    let here: Vec<&App> = ctx.cat.apps.iter().filter(|a| a.category == "browsers" && a.webapp.is_none() && ctx.installed.contains_key(&a.id)).collect();
    if here.is_empty() {
        let w = Rc::downgrade(st);
        g.add_free(&void(Void::Empty, tr("wn.b_none"), "", Some((tr("wn.b_pick"), Box::new(move || {
            if let Some(st) = w.upgrade() {
                st.go_at("center-apps", Some("internet".into()));
            }
        })))));
        return g.root;
    }
    for a in here {
        let fox = ["firefox", "librewolf", "zen", "floorp", "waterfox"].iter().any(|f| a.id.starts_with(f));
        let name = app_name(a);
        let row = Row::new(Sign::Pic(pic(ctx, a)), &name, tr(if fox { "wn.b_firefox" } else { "wn.b_chrome" }));
        let b = small_button(tr("wn.open"));
        b.update_property(&[gtk::accessible::Property::Label(&trf("wn.open_a11y", &[&name]))]);
        let (w, ctx, id) = (Rc::downgrade(st), ctx.clone(), a.id.clone());
        b.connect_clicked(move |_| {
            let Some((st, a)) = w.upgrade().zip(ctx.cat.app(&id)) else { return };
            // (Firefox can be told which page to show; the others are only opened)
            if id == "firefox" && ctx.installed.get(&id) != Some(&"flatpak") && glib::find_program_in_path("firefox").is_some() {
                return widgets::launch_with(&st, "firefox", &["about:preferences#general"]);
            }
            let Some(role) = ctx.cat.role("browser").cloned() else { return };
            let (desktop, name) = (a.desktop.clone(), app_name(a));
            let packages: Vec<String> = a.packages.pacman.iter().chain(&a.packages.aur).cloned().collect();
            let flatpak = a.packages.flatpak.clone();
            st.clone().spawn(async move {
                let f = engine::bg(move || roles::app_desktops(&role, &desktop, &packages, &flatpak).into_iter().find_map(|d| roles::find_desktop(&d.id))).await;
                match f {
                    Some(p) => widgets::launch_with(&st, "gio", &["launch", &p.to_string_lossy()]),
                    None => st.toast(&format!("{name}: {}", tr("wn.none"))),
                }
            });
        });
        row.end_named(&b, None);
        g.add(&row);
    }
    g.root
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at().unwrap_or_default();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let head = status(st);
        head.say(tr("wn.ask"), tr("wn.ask_d"));
        let page = page(st, &head);
        holder.append(&page.widget());
        page.wide(&loading(6));
        let (w, ctx) = (Rc::downgrade(st), ctx.clone());
        st.spawn(async move {
            let kde = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().contains("KDE") && glib::find_program_in_path("systemsettings").is_some();
            let read = engine::bg(move || {
                Guide::load().map(|g| {
                    let t: Vec<Option<Target>> = g.places.iter().map(|p| first_here(p, kde)).collect();
                    (g, t)
                })
            });
            let read = read.await;
            // (another page meanwhile)
            let Some(st) = w.upgrade().filter(|_| page.root.root().is_some()) else { return };
            match read {
                Ok((guide, targets)) => show(&st, &ctx, page, &head, guide, targets, &at),
                Err(e) => {
                    page.clear();
                    page.wide(&failed(tr("wn.fail"), "", &e, None));
                    st.keep(Rc::new(page));
                }
            }
        });
    });
    holder.upcast()
}

fn show(st: &Rc<Studio>, ctx: &Rc<Ctx>, page: Page, head: &Rc<Status>, guide: Guide, targets: Vec<Option<Target>>, at: &str) {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("ap-line");
    let entry = gtk::SearchEntry::builder().placeholder_text(tr("wn.search")).hexpand(true).build();
    entry.add_css_class("ap-field");
    entry.update_property(&[gtk::accessible::Property::Label(tr("wn.search"))]);
    line.append(&entry);
    // where it was opened: something of the guide, or "files"
    let tab = if at == FILES {
        FILES
    } else if at == PLACES || guide.places.iter().any(|p| p.id == at) {
        PLACES
    } else {
        APPS
    };
    let tabs = seg(tr("wn.ask"), &[(APPS, tr("wn.t_apps")), (PLACES, tr("wn.t_places")), (FILES, tr("wn.t_files"))], tab);
    tabs.widget().set_valign(gtk::Align::Center);
    line.append(tabs.widget());
    head.root.append(&line);
    let ui = Rc::new(Ui {
        st: Rc::downgrade(st),
        ctx: ctx.clone(),
        guide,
        targets,
        ends: Ends::new(st, ctx),
        page,
        entry,
        tabs,
        disks: RefCell::default(),
        opened: RefCell::default(),
        found: RefCell::default(),
        trouble: RefCell::default(),
        asked: Cell::new(false),
        busy: Cell::new(false),
    });
    st.search.replace(Some(ui.entry.clone()));
    let u = Rc::downgrade(&ui);
    ui.entry.connect_search_changed(move |_| {
        if let Some(u) = u.upgrade() {
            u.fill();
        }
    });
    ui.entry.connect_stop_search(|e| e.set_text(""));
    let u = Rc::downgrade(&ui);
    ui.tabs.on_change(move |_| {
        let Some(u) = u.upgrade() else { return };
        // (a view is where one goes, not a part of what was typed; the emptied field fills the page)
        if u.entry.text().is_empty() { u.fill() } else { u.entry.set_text("") }
    });
    let e = Rc::downgrade(&ui.ends);
    st.waits(move || {
        if let Some(e) = e.upgrade() {
            e.sync();
        }
    });
    if let Ok(q) = std::env::var("ANDALUS_CENTER_TYPED") {
        ui.entry.set_text(&q);
    }
    ui.fill();
    if !at.is_empty() {
        arrive_at(&ui.page.root, at);
    }
    // (pictures and tests, with disks that are not real: as if the first one's button was pressed)
    if tab == FILES && windisk::fake().is_some() && std::env::var_os("ANDALUS_CENTER_WIN_PRESS").is_some() {
        let u = Rc::downgrade(&ui);
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            if let Some(u) = u.upgrade() {
                let d = u.found.borrow().iter().flatten().find(|d| d.kind == Kind::Ntfs).cloned();
                if let Some(d) = d {
                    u.open_disk(d);
                }
            }
        });
    }
    if let Ok(id) = std::env::var("ANDALUS_CENTER_DETAILS") {
        if let Some(p) = ui.guide.programs.iter().find(|p| p.id == id) {
            ui.details(p);
        }
    }
    st.keep(ui);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_in_both_languages_however_it_is_typed() {
        let g = Guide::load().unwrap();
        let apps = |q: &str| found(&g, q).0.iter().map(|p| p.id.as_str()).collect::<Vec<_>>();
        let places = |q: &str| found(&g, q).1.iter().map(|i| g.places[*i].id.as_str()).collect::<Vec<_>>();
        for q in ["photosh", "فوتوشوب", "PHOTOSHOP", "adobe photo"] {
            assert!(apps(q).contains(&"photoshop"), "{q}");
        }
        assert!(apps("أوفيس").contains(&"office") && apps("اوفيس").contains(&"office"));
        assert_eq!(apps("notepad++"), ["notepad-pp"]);
        assert!(places("مدير المهام").contains(&"task-manager") && places("مهام").contains(&"task-manager"));
        assert!(places(".exe").contains(&"exe") && places("c:").contains(&"drives"));
        assert!(places("سلة").contains(&"recycle-bin"));
        assert!(apps("xyzzy").is_empty() && places("xyzzy").is_empty());
    }

    /// Questions as people ask them; the right answer stands among the first three.
    #[test]
    fn questions_find_their_answer() {
        let g = Guide::load().unwrap();
        let all: Vec<(String, String)> = g.programs.iter().map(|p| (format!("{}\n{}", p.name, p.ar), p.find.clone())).chain(g.places.iter().map(|p| (format!("{}\n{}", p.name.get(Lang::En), p.name.get(Lang::Ar)), p.find.clone()))).collect();
        let ids: Vec<&str> = g.programs.iter().map(|p| p.id.as_str()).chain(g.places.iter().map(|p| p.id.as_str())).collect();
        let count = |text: &str| {
            let lines: Vec<(&str, &str)> = text.lines().filter_map(|l| l.split_once('\t')).collect();
            let wrong: Vec<String> = lines
                .iter()
                .filter_map(|(right, q)| {
                    assert!(right.split('|').all(|r| ids.contains(&r)), "{right}");
                    let v: Vec<&str> = crate::find::fitting(q, &all).into_iter().take(3).map(|i| ids[i]).collect();
                    if std::env::var_os("ANDALUS_RANKS").is_some() {
                        println!("rank\t{q}\t{}", v.iter().position(|x| right.split('|').any(|r| r == *x)).map_or(9, |n| n + 1));
                    }
                    (!right.split('|').any(|r| v.contains(&r))).then(|| format!("{q}: {v:?}, not {right}"))
                })
                .collect();
            (lines.len(), wrong)
        };
        let (n, wrong) = count(include_str!("windows-questions.tsv"));
        assert!(n >= 20 && wrong.len() * 100 <= n * 10, "{wrong:#?}");
        // ANDALUS_QUESTIONS=<file.tsv>: others
        if let Ok(f) = std::env::var("ANDALUS_QUESTIONS") {
            let (n, wrong) = count(&std::fs::read_to_string(f).unwrap());
            println!("{} of {n} right", n - wrong.len());
            if std::env::var_os("ANDALUS_SHOW").is_some() {
                println!("{wrong:#?}");
            }
        }
    }

    #[test]
    fn every_place_stands_in_one_group() {
        for p in &Guide::load().unwrap().places {
            assert_eq!(WHERE.iter().filter(|w| w.1.contains(&p.id.as_str())).count(), 1, "{}", p.id);
        }
    }

    #[test]
    fn a_page_a_place_leads_to_exists() {
        let g = Guide::load().unwrap();
        for t in g.places.iter().flat_map(|p| &p.open) {
            if let Ok(Target::Page(p, _)) = Target::parse(t) {
                assert!(p.starts_with("part-") || crate::studio::is_center(&p), "{t}");
            }
        }
        for p in g.programs.iter().filter_map(|p| p.open.as_deref()) {
            assert!(!crate::studio::page_key(p).is_empty(), "{p}");
        }
    }
}
