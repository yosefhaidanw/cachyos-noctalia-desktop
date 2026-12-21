//! Step 6, Apps: the Andalus choice, presets, the catalog by category with search, recommended
//! badges and "Show more", and "Default apps": for every job (role) the user chose an app for,
//! the other installed apps of that job, checked = removed, unchecked = kept but no longer the
//! default. The list follows the selection live. The control center uses the same page to install
//! and remove apps.
use crate::choices::{Choices, Section};
use crate::engine::Ctx;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::{App, Source};
use andalus_core::profile::Profile;
use andalus_core::roles::{self, Other, RoleSet};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Wizard,
    Center,
}

struct Row {
    id: String,
    row: adw::ActionRow,
    check: gtk::CheckButton,
    hay: String,
    extra: bool,
    group: usize,
}

struct Ui {
    mode: Mode,
    rows: Vec<Row>,
    groups: Vec<adw::PreferencesGroup>,
    search: gtk::SearchEntry,
    more: gtk::Switch,
    counter: gtk::Label,
    syncing: Cell<bool>,
    /// control center: apps to install / to remove, and the role choices (the wizard keeps
    /// those in its Choices)
    install: RefCell<BTreeSet<String>>,
    remove: RefCell<BTreeSet<String>>,
    keep: RefCell<BTreeSet<String>>,
    defaults: RefCell<BTreeMap<String, String>>,
    review: gtk::Button,
    /// "Default apps": the role sets of the selection
    roles_box: gtk::Box,
    /// installed apps the role list will remove (checked rows)
    role_removals: Cell<usize>,
    empty: gtk::Label,
    /// runs after the selection changed (the wizard's Andalus card follows it)
    on_change: RefCell<Option<Rc<dyn Fn()>>>,
}

/// The status area of an app row: "Installed" in words, then at most one neutral tag (where it
/// comes from when that is not the repositories, else "Recommended", else "More").
fn badges(app: &App, installed: Option<&str>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.set_valign(gtk::Align::Center);
    if let Some(v) = installed {
        let t = if v == "repo" { tr("apps.installed").to_string() } else { format!("{} · {}", tr("apps.installed"), source_name(v)) };
        b.append(&widgets::status(&t, crate::engine::Level::Ok));
    }
    let tag = match app.source {
        Source::Aur => Some("AUR"),
        Source::Flatpak => Some("Flatpak"),
        Source::Webapp => Some(tr("apps.webapp")),
        _ if app.recommended => Some(tr("apps.recommended")),
        _ if app.extra => Some(tr("apps.more_badge")),
        _ => None,
    };
    if let Some(t) = tag {
        b.append(&widgets::badge(t, ""));
    }
    b
}

fn source_name(v: &str) -> &'static str {
    match v {
        "aur" => "AUR",
        "flatpak" => "Flatpak",
        "webapp" => tr("apps.webapp"),
        _ => tr("apps.repo"),
    }
}

impl Ui {
    fn filter(&self) {
        let q = self.search.text().to_lowercase();
        let q = q.trim();
        let more = self.more.is_active() || !q.is_empty();
        let mut vis = vec![false; self.groups.len()];
        for r in &self.rows {
            // a chosen (or installed) app stays visible even when it is one of the "more" apps
            let show = (more || !r.extra || r.check.is_active()) && (q.is_empty() || r.hay.contains(q));
            r.row.set_visible(show);
            if show {
                vis[r.group] = true;
            }
        }
        for (g, v) in self.groups.iter().zip(&vis) {
            g.set_visible(*v);
        }
        self.empty.set_visible(!vis.iter().any(|v| *v));
    }

    fn sync_checks(&self, st: &Studio) {
        self.syncing.set(true);
        let ch = st.ch.borrow();
        for r in &self.rows {
            r.check.set_active(ch.apps.contains(&r.id));
        }
        self.syncing.set(false);
    }

    fn update_counter(&self, st: &Studio, ctx: &Ctx) {
        let rr = self.role_removals.get();
        match self.mode {
            Mode::Wizard => {
                let ch = st.ch.borrow();
                let missing = ch.apps.iter().filter(|a| !ctx.installed.contains_key(*a)).count();
                let t = if rr == 0 { trf("apps.counter", &[&ch.apps.len(), &missing]) } else { trf("roles.counter", &[&ch.apps.len(), &missing, &rr]) };
                self.counter.set_label(&t);
            }
            Mode::Center => {
                let (i, r) = (self.install.borrow().len(), self.remove.borrow().len());
                self.counter.set_label(&trf("apps.center_counter", &[&i, &(r + rr)]));
                self.review.set_sensitive(i + r > 0);
            }
        }
    }

    /// The apps whose roles count: the wizard's choice, or what the control center installs.
    fn selected(&self, st: &Studio) -> BTreeSet<String> {
        match self.mode {
            Mode::Wizard => st.ch.borrow().apps.clone(),
            Mode::Center => self.install.borrow().clone(),
        }
    }

    fn defaults(&self, st: &Studio) -> BTreeMap<String, String> {
        match self.mode {
            Mode::Wizard => st.ch.borrow().defaults.clone(),
            Mode::Center => self.defaults.borrow().clone(),
        }
    }

    /// The control center lists installed catalog apps checked (= they stay): such an app is
    /// never removed for its role unless the user unchecks it there too.
    fn center_row(&self, id: &str) -> Option<&Row> {
        if self.mode == Mode::Center { self.rows.iter().find(|r| r.id == id) } else { None }
    }

    fn kept(&self, st: &Studio, id: &str) -> bool {
        if self.center_row(id).is_some() {
            return !self.remove.borrow().contains(id);
        }
        match self.mode {
            Mode::Wizard => st.ch.borrow().keep.contains(id),
            Mode::Center => self.keep.borrow().contains(id),
        }
    }

    fn set_kept(&self, st: &Studio, id: &str, keep: bool) {
        if let Some(r) = self.center_row(id) {
            // the same choice as its row in the list (checked = stays installed)
            if keep {
                self.remove.borrow_mut().remove(id);
            } else {
                self.remove.borrow_mut().insert(id.to_string());
            }
            self.syncing.set(true);
            r.check.set_active(keep);
            self.syncing.set(false);
            return;
        }
        let mut w = match self.mode {
            Mode::Wizard => std::cell::RefMut::map(st.ch.borrow_mut(), |c| &mut c.keep),
            Mode::Center => self.keep.borrow_mut(),
        };
        if keep {
            w.insert(id.to_string());
        } else {
            w.remove(id);
        }
    }

    fn set_default(&self, st: &Studio, role: &str, app: &str) {
        match self.mode {
            Mode::Wizard => st.ch.borrow_mut().defaults.insert(role.into(), app.into()),
            Mode::Center => self.defaults.borrow_mut().insert(role.into(), app.into()),
        };
    }

    /// The control center's role choice for a newly checked app: the first one of its role.
    fn center_toggled(&self, ctx: &Ctx, id: &str, on: bool) {
        let Some(r) = ctx.cat.app(id).and_then(|a| a.role.clone()) else { return };
        let mut d = self.defaults.borrow_mut();
        let ok = d.get(&r).is_some_and(|x| self.install.borrow().contains(x));
        if on && !ok {
            d.insert(r, id.to_string());
        } else if !on && d.get(&r).is_some_and(|x| x == id) {
            d.remove(&r);
        }
    }
}

pub fn role_name(ctx: &Ctx, id: &str) -> String {
    ctx.cat.role(id).map(|r| r.name_in(crate::i18n::lang()).to_string()).unwrap_or_else(|| id.to_string())
}

fn app_name(ctx: &Ctx, id: &str) -> String {
    ctx.cat.app(id).map(crate::i18n::app_name).unwrap_or_else(|| id.to_string())
}

/// Another app's name for display (a distribution app's descriptive name translated).
fn other_name(o: &Other) -> String {
    let n = o.name_in(crate::i18n::lang());
    if crate::i18n::is_arabic() && !n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        format!("\u{2066}{n}\u{2069}")
    } else {
        n.to_string()
    }
}

/// The state line under another app of a role: what happens to it.
fn other_state(o: &Other, checked: bool, has_default: bool) -> String {
    if !o.needed_by.is_empty() {
        return trf(if has_default { "roles.needed" } else { "roles.needed_nd" }, &[&o.needed_by.join(", ")]);
    }
    if o.packages.is_empty() {
        let via = match o.via.as_str() {
            "flatpak" => "Flatpak",
            "webapp" => tr("apps.webapp"),
            _ => "",
        };
        return trf(if has_default { "roles.elsewhere" } else { "roles.elsewhere_nd" }, &[&via]);
    }
    if checked {
        tr("roles.remove").to_string()
    } else if has_default {
        tr("roles.keep").to_string()
    } else {
        tr("roles.keep_nd").to_string()
    }
}

fn other_icon(ctx: &Ctx, o: &Other) -> gtk::Widget {
    if let Some(a) = ctx.cat.app(&o.id) {
        return widgets::app_icon(a, 32);
    }
    let theme = gtk::gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d));
    if !o.icon.is_empty() && theme.is_some_and(|t| t.has_icon(&o.icon)) {
        let i = gtk::Image::from_icon_name(&o.icon);
        i.set_pixel_size(32);
        return i.upcast();
    }
    widgets::monogram(&o.name, 32).upcast()
}

/// "Default apps": rebuilt from the current selection (cheap: no processes, no plan).
fn render_roles(st: &Rc<Studio>, ctx: &Rc<Ctx>, ui: &Rc<Ui>) {
    widgets::clear(&ui.roles_box);
    let sel = ui.selected(st);
    let sets: Vec<RoleSet> = roles::role_sets(&ctx.cat, &ctx.sys, &sel, &ui.defaults(st)).into_iter().filter(|s| !s.others.is_empty() || s.chosen.len() > 1).collect();
    // (the control center counts its catalog apps among the apps to remove already)
    let n: usize = sets.iter().flat_map(|s| &s.others).filter(|o| o.removable() && !ui.kept(st, &o.id) && ui.center_row(&o.id).is_none()).count();
    ui.role_removals.set(n);
    if sets.is_empty() {
        // the wizard says what will appear here; the control center shows nothing until it matters
        if ui.mode == Mode::Wizard {
            let l = label(tr("roles.none"), &["page-note"]);
            ui.roles_box.append(&l);
        }
        return;
    }
    let head = gtk::Box::new(gtk::Orientation::Vertical, 4);
    head.append(&label(tr("roles.title"), &["heading"]));
    head.append(&label(tr("roles.sub"), &["page-note"]));
    ui.roles_box.append(&head);
    for s in sets {
        let has_default = ctx.cat.role(&s.role).is_some_and(|r| r.default_app);
        let g = widgets::group(&role_name(ctx, &s.role), "");
        // the default, on the title line: a name, or a choice when several apps of the job are chosen
        let suffix = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        suffix.set_valign(gtk::Align::Center);
        if has_default && s.chosen.len() > 1 {
            let l = label(tr("roles.default"), &["dim"]);
            l.set_wrap(false);
            suffix.append(&l);
            let names: Vec<String> = s.chosen.iter().map(|a| app_name(ctx, a)).collect();
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            let dd = gtk::DropDown::from_strings(&refs);
            dd.set_valign(gtk::Align::Center);
            dd.set_selected(s.chosen.iter().position(|a| a == &s.default).unwrap_or(0) as u32);
            dd.set_tooltip_text(Some(tr("roles.pick")));
            dd.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", role_name(ctx, &s.role), tr("roles.default")))]);
            suffix.append(&dd);
            let (w, c, u, role, chosen) = (Rc::downgrade(st), ctx.clone(), Rc::downgrade(ui), s.role.clone(), s.chosen.clone());
            dd.connect_selected_notify(move |d| {
                let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
                if let Some(a) = chosen.get(d.selected() as usize) {
                    u.set_default(&st, &role, a);
                }
                // rebuild outside of the signal (it replaces this drop-down)
                let (st, c, u) = (st.clone(), c.clone(), u.clone());
                glib::idle_add_local_once(move || render_roles(&st, &c, &u));
            });
        } else if has_default {
            let l = label(&trf("roles.default_is", &[&app_name(ctx, &s.default)]), &["dim"]);
            l.set_wrap(false);
            suffix.append(&l);
        }
        g.set_header_suffix(Some(&suffix));
        for o in &s.others {
            let removable = o.removable();
            let checked = removable && !ui.kept(st, &o.id);
            let row = widgets::action_row(&other_name(o), &other_state(o, checked, has_default));
            row.add_prefix(&other_icon(ctx, o));
            if o.via == "distro" {
                row.add_suffix(&widgets::badge(tr("roles.distro"), ""));
            }
            let check = gtk::CheckButton::new();
            check.set_valign(gtk::Align::Center);
            check.set_active(checked);
            check.set_sensitive(removable);
            check.update_property(&[gtk::accessible::Property::Label(&trf("roles.remove_a11y", &[&other_name(o)]))]);
            row.add_suffix(&check);
            if removable {
                row.set_activatable_widget(Some(&check));
            }
            let (w, c, u, oc, r2) = (Rc::downgrade(st), ctx.clone(), Rc::downgrade(ui), o.clone(), row.clone());
            check.connect_toggled(move |b| {
                let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
                u.set_kept(&st, &oc.id, !b.is_active());
                r2.set_subtitle(&other_state(&oc, b.is_active(), has_default));
                if u.center_row(&oc.id).is_none() {
                    let n = u.role_removals.get();
                    u.role_removals.set(if b.is_active() { n + 1 } else { n.saturating_sub(1) });
                }
                u.update_counter(&st, &c);
            });
            g.add(&row);
        }
        ui.roles_box.append(&g);
    }
}

fn header_tools(ui_search: &gtk::SearchEntry, more: &gtk::Switch) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    ui_search.set_hexpand(true);
    ui_search.set_placeholder_text(Some(tr("apps.search")));
    bar.append(ui_search);
    let ml = gtk::Label::new(Some(tr("apps.show_more")));
    ml.add_css_class("dim");
    let mb = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    mb.append(&ml);
    more.set_valign(gtk::Align::Center);
    more.update_property(&[gtk::accessible::Property::Label(tr("apps.show_more"))]);
    mb.append(more);
    bar.append(&mb);
    bar
}

fn build_ui(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box, mode: Mode) -> Rc<Ui> {
    let search = gtk::SearchEntry::new();
    let more = gtk::Switch::new();
    body.append(&header_tools(&search, &more));
    *st.search.borrow_mut() = Some(search.clone());
    let counter = label("", &["dim", "numeric"]);
    let review = widgets::pill_button(tr("apps.review"), true);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    counter.set_hexpand(true);
    line.append(&counter);
    if mode == Mode::Center {
        review.set_sensitive(false);
        line.append(&review);
    }
    body.append(&line);
    let roles_box = gtk::Box::new(gtk::Orientation::Vertical, 16);
    body.append(&roles_box);
    let empty = label(tr("apps.no_match"), &["dim"]);
    empty.set_halign(gtk::Align::Center);
    empty.set_visible(false);
    body.append(&empty);

    let mut rows = vec![];
    let mut groups = vec![];
    let sel: BTreeSet<String> = match mode {
        Mode::Wizard => st.ch.borrow().apps.clone(),
        Mode::Center => ctx.installed.keys().cloned().collect(),
    };
    for c in &ctx.cat.categories {
        let apps: Vec<&App> = ctx.cat.apps.iter().filter(|a| a.category == c.id).collect();
        if apps.is_empty() {
            continue;
        }
        let lang = crate::i18n::lang();
        let gname = widgets::cat_name(&c.id, c.name_in(lang));
        let g = widgets::group(&gname, "");
        let gi = groups.len();
        for a in apps {
            let desc = a.description_in(lang);
            let name = crate::i18n::app_name(a);
            let row = widgets::action_row(&name, desc);
            row.set_subtitle_lines(2);
            row.add_prefix(&widgets::app_icon(a, 32));
            row.add_suffix(&badges(a, ctx.installed.get(&a.id).copied()));
            let check = gtk::CheckButton::new();
            check.set_valign(gtk::Align::Center);
            check.set_active(sel.contains(&a.id));
            check.update_property(&[gtk::accessible::Property::Label(&name)]);
            row.add_suffix(&check);
            row.set_activatable_widget(Some(&check));
            // the control center removes packages only: a Flatpak or web app stays (for now)
            if mode == Mode::Center && matches!(ctx.installed.get(&a.id), Some(&"flatpak") | Some(&"webapp")) {
                check.set_sensitive(false);
                row.set_activatable(false);
                row.set_tooltip_text(Some(tr("capps.no_remove")));
            }
            if !a.notes.is_empty() {
                row.set_tooltip_text(Some(a.notes_in(lang)));
            }
            g.add(&row);
            // English and the translation both find it
            let hay = format!("{} {} {} {} {} {} {} {}", a.id, a.name, name, a.description, desc, a.tags.join(" "), gname, c.name).to_lowercase();
            rows.push(Row { id: a.id.clone(), row, check, hay, extra: a.extra, group: gi });
        }
        body.append(&g);
        groups.push(g);
    }
    let ui = Rc::new(Ui {
        mode,
        rows,
        groups,
        search,
        more,
        counter,
        syncing: Cell::new(false),
        install: RefCell::new(BTreeSet::new()),
        remove: RefCell::new(BTreeSet::new()),
        keep: RefCell::new(BTreeSet::new()),
        defaults: RefCell::new(BTreeMap::new()),
        review,
        roles_box,
        role_removals: Cell::new(0),
        empty,
        on_change: RefCell::new(None),
    });
    ui.filter();
    render_roles(st, ctx, &ui);
    ui.update_counter(st, ctx);
    let u = Rc::downgrade(&ui);
    ui.search.connect_search_changed(move |_| {
        if let Some(u) = u.upgrade() {
            u.filter();
        }
    });
    let u = Rc::downgrade(&ui);
    ui.more.connect_active_notify(move |_| {
        if let Some(u) = u.upgrade() {
            u.filter();
        }
    });
    for r in &ui.rows {
        let id = r.id.clone();
        let u = Rc::downgrade(&ui);
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        r.check.connect_toggled(move |b| {
            let (Some(u), Some(st)) = (u.upgrade(), w.upgrade()) else { return };
            if u.syncing.get() {
                return;
            }
            match u.mode {
                Mode::Wizard => st.ch.borrow_mut().set_app(&c, &id, b.is_active()),
                Mode::Center => {
                    let installed = c.installed.contains_key(&id);
                    if installed {
                        if b.is_active() {
                            u.remove.borrow_mut().remove(&id);
                        } else {
                            u.remove.borrow_mut().insert(id.clone());
                        }
                    } else {
                        if b.is_active() {
                            u.install.borrow_mut().insert(id.clone());
                        } else {
                            u.install.borrow_mut().remove(&id);
                        }
                        u.center_toggled(&c, &id, b.is_active());
                    }
                }
            }
            render_roles(&st, &c, &u);
            u.update_counter(&st, &c);
            let cb = u.on_change.borrow().clone();
            if let Some(cb) = cb {
                cb();
            }
        });
    }
    ui
}

pub fn wizard(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("apps.title"), tr("apps.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        // the Andalus choice, then the other presets
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 24);
        let ui_cell: Rc<RefCell<Option<std::rc::Weak<Ui>>>> = Rc::new(RefCell::new(None));
        let toggles: Rc<RefCell<Vec<(String, gtk::ToggleButton)>>> = Rc::new(RefCell::new(vec![]));
        // after the Andalus switch or a preset changed the selection: rows, presets, roles, counter
        let resync = {
            let (w, c, uc, tg) = (Rc::downgrade(st), ctx.clone(), ui_cell.clone(), toggles.clone());
            Rc::new(move || {
                let Some(st) = w.upgrade() else { return };
                let Some(u) = uc.borrow().as_ref().and_then(|u| u.upgrade()) else { return };
                u.sync_checks(&st);
                u.filter();
                render_roles(&st, &c, &u);
                u.update_counter(&st, &c);
                u.syncing.set(true);
                for (id, b) in tg.borrow().iter() {
                    b.set_active(st.ch.borrow().presets.contains(id));
                }
                u.syncing.set(false);
            })
        };
        let card = super::andalus::card(st, ctx, Section::Apps, resync.clone());
        body.append(&card.widget);
        let pg = gtk::Box::new(gtk::Orientation::Vertical, 8);
        pg.append(&label(tr("roles.presets_or"), &["heading"]));
        let pbox = adw::WrapBox::new();
        pbox.set_child_spacing(8);
        pbox.set_line_spacing(8);
        pg.append(&pbox);
        body.append(&pg);
        let ui = build_ui(st, ctx, &holder, Mode::Wizard);
        *ui_cell.borrow_mut() = Some(Rc::downgrade(&ui));
        // the card follows the hand-picked selection too
        let c2 = Rc::downgrade(&card);
        *ui.on_change.borrow_mut() = Some(Rc::new(move || {
            if let Some(c) = c2.upgrade() {
                c.sync();
            }
        }));
        for p in ctx.cat.presets.iter().filter(|p| p.id != "andalus") {
            let n = Choices::preset_apps(ctx, &p.id).len();
            let lang = crate::i18n::lang();
            let name = crate::i18n::try_tr(&format!("preset.{}", p.id)).unwrap_or(p.name_in(lang));
            let b = gtk::ToggleButton::with_label(&format!("{name}  ·  {n}"));
            b.add_css_class("preset-toggle");
            b.set_tooltip_text(Some(p.description_in(lang)));
            b.set_active(st.ch.borrow().presets.contains(&p.id));
            pbox.append(&b);
            toggles.borrow_mut().push((p.id.clone(), b));
        }
        for (id, b) in toggles.borrow().iter() {
            let id = id.clone();
            let w = Rc::downgrade(st);
            let c = ctx.clone();
            let u = Rc::downgrade(&ui);
            let (rs, cd) = (resync.clone(), Rc::downgrade(&card));
            b.connect_toggled(move |b| {
                let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
                if u.syncing.get() {
                    return;
                }
                st.ch.borrow_mut().set_preset(&c, &id, b.is_active());
                rs();
                if let Some(cd) = cd.upgrade() {
                    cd.sync();
                }
            });
        }
        body.append(&holder);
        browser_settings(st, ctx, body);
        st.keep(ui);
        st.keep(card);
    });
    sc.upcast()
}

pub fn center(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("capps.title"), tr("capps.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let ui = build_ui(st, ctx, body, Mode::Center);
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        let u = Rc::downgrade(&ui);
        ui.review.connect_clicked(move |_| {
            let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
            let apps: Vec<String> = u.install.borrow().iter().cloned().collect();
            let mut remove = vec![];
            for id in u.remove.borrow().iter() {
                if let Some(a) = c.cat.app(id) {
                    for p in a.packages.pacman.iter().chain(&a.packages.aur) {
                        for real in c.sys.satisfied_by(p) {
                            if !remove.contains(&real) {
                                remove.push(real);
                            }
                        }
                    }
                }
            }
            // what the newly installed apps replace by role (the checked rows of "Default apps")
            // and never an installed app that is still checked in the list
            let mut keep: BTreeSet<String> = u.keep.borrow().clone();
            keep.extend(c.installed.keys().filter(|id| !u.remove.borrow().contains(*id)).cloned());
            let keep: Vec<String> = keep.into_iter().collect();
            let defaults = u.defaults.borrow().clone();
            let p = Profile { name: tr("capps.profile").into(), apps, remove, replace_defaults: true, set_defaults: true, keep, defaults, ..Default::default() };
            st.review(p, tr("capps.profile").into());
        });
        st.keep(ui);
    });
    sc.upcast()
}

/// Brave's settings (the managed policy and the profile settings, data/tweaks/browser.toml) under
/// the app list: they belong with the browser, not on the System page. Switches as on the other
/// wizard pages; each applies only once Brave is installed or chosen.
fn browser_settings(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box) {
    let tws = ctx.browser_tweaks();
    if tws.is_empty() {
        return;
    }
    let g = widgets::group(tr("apps.browser"), tr("apps.browser_d"));
    g.add(&super::tweakrow::list(st, ctx, &tws, super::tweakrow::RowMode::Choose, Rc::new(|| {})));
    body.append(&g);
}
