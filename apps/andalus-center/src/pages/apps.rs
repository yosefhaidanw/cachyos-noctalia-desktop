//! Step 6, Apps: the Andalus choice, presets, the catalog by category with search and recommended
//! badges (each category lists all of its apps: the main ones, then "More choices"; apps of no
//! known category are under "Other"), and "Default apps": for every job (role) the user chose an app for,
//! the other installed apps of that job, checked = removed, unchecked = kept but no longer the
//! default. The list follows the selection live. The control center uses the same page to install
//! and remove apps.
use crate::choices::{Choices, Section};
use crate::engine::Ctx;
use crate::i18n::{tr, trf, trn};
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
    /// the app's icon, made the first time the row is on screen (most of the 400+ rows never
    /// are; their icons were most of the page's memory)
    icon: RefCell<Option<Box<dyn FnOnce() -> gtk::Widget>>>,
}

struct Ui {
    mode: Mode,
    rows: Vec<Row>,
    groups: Vec<adw::PreferencesGroup>,
    /// per category, the group of its alternatives ("More choices"), if it has any
    xgroups: Vec<Option<adw::PreferencesGroup>>,
    search: gtk::SearchEntry,
    counter: gtk::Label,
    syncing: Cell<bool>,
    /// control center: apps to install / to remove, and the role choices (the wizard keeps
    /// those in its Choices)
    install: RefCell<BTreeSet<String>>,
    remove: RefCell<BTreeSet<String>>,
    keep: RefCell<BTreeSet<String>>,
    defaults: RefCell<BTreeMap<String, String>>,
    /// "Default apps": the role sets of the selection
    roles_box: gtk::Box,
    /// installed apps the role list will remove (checked rows)
    role_removals: Cell<usize>,
    empty: gtk::Label,
    /// the category tiles (one per group, same order) and the bar above an opened category
    grid: gtk::FlowBox,
    tiles: Vec<crate::tiles::Tile>,
    crumb: gtk::Box,
    crumb_title: gtk::Label,
    crumb_desc: gtk::Label,
    back: gtk::Button,
    /// the group names (a group shows its name in search results, the bar says it when opened)
    titles: Vec<String>,
    descs: Vec<String>,
    /// the opened category (a group index); None = the tiles
    open: Cell<Option<usize>>,
    /// runs after the selection changed (the wizard's Andalus card follows it)
    on_change: RefCell<Option<Rc<dyn Fn()>>>,
}

/// The status area of an app row: "Installed" in words, then at most one neutral tag (where it
/// comes from when that is not the repositories, else "Recommended"; the alternatives have their own heading).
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
    /// What shows: with a search, the matching apps of every category; else the tiles, or the
    /// opened category's list under its back bar.
    fn filter(&self) {
        let q = self.search.text().to_lowercase();
        let q = q.trim();
        let open = if q.is_empty() { self.open.get() } else { None };
        let tiles = q.is_empty() && open.is_none();
        // per category: any main app shown, any alternative shown
        let mut vis_main = vec![false; self.groups.len()];
        let mut vis_x = vec![false; self.groups.len()];
        for r in &self.rows {
            let show = q.is_empty() || r.hay.contains(q);
            r.row.set_visible(show);
            if show && !tiles && open.is_none_or(|o| o == r.group) {
                if let Some(icon) = r.icon.borrow_mut().take() {
                    r.row.add_prefix(&icon());
                }
            }
            if show {
                if r.extra {
                    vis_x[r.group] = true;
                } else {
                    vis_main[r.group] = true;
                }
            }
        }
        let vis: Vec<bool> = vis_main.iter().zip(&vis_x).map(|(a, b)| *a || *b).collect();
        for (i, g) in self.groups.iter().enumerate() {
            let here = !tiles && open.is_none_or(|o| o == i);
            g.set_visible(here && vis_main[i]);
            // the bar names the opened category; search results name their group
            let title = glib::markup_escape_text(&self.titles[i]).to_string();
            g.set_title(if open.is_some() { "" } else { &title });
            if let Some(x) = &self.xgroups[i] {
                x.set_visible(here && vis_x[i]);
                // an opened category, or a search hit only among the alternatives: "More choices";
                // search results under the main apps of the same category keep the plain title
                let xt = if open.is_some() || vis_main[i] { tr("apps.alternatives").to_string() } else { trf("apps.alternatives_in", &[&self.titles[i]]) };
                x.set_title(&glib::markup_escape_text(&xt));
            }
        }
        for (t, v) in self.tiles.iter().zip(&vis) {
            t.child.set_visible(*v);
        }
        self.grid.set_visible(tiles);
        self.crumb.set_visible(open.is_some());
        if let Some(o) = open {
            self.crumb_title.set_label(&self.titles[o]);
            self.crumb_desc.set_label(&self.descs[o]);
            self.crumb_desc.set_visible(!self.descs[o].is_empty());
        }
        self.empty.set_visible(!tiles && !vis.iter().enumerate().any(|(i, v)| *v && open.is_none_or(|o| o == i)));
        self.update_tiles();
    }

    /// Each tile's count line: the apps it lists, and how many are chosen (wizard) or installed
    /// (control center), with the pending changes.
    fn update_tiles(&self) {
        for (gi, t) in self.tiles.iter().enumerate() {
            let rows: Vec<&Row> = self.rows.iter().filter(|r| r.group == gi).collect();
            let mut text = trn("tiles.apps", rows.len(), &[]);
            match self.mode {
                Mode::Wizard => {
                    let n = rows.iter().filter(|r| r.check.is_active()).count();
                    if n > 0 {
                        text = format!("{text} · {}", trf("tiles.n_chosen", &[&n]));
                    }
                }
                Mode::Center => {
                    let (inst, rem) = (self.install.borrow(), self.remove.borrow());
                    let n = rows.iter().filter(|r| r.check.is_active() && !inst.contains(&r.id)).count() + rows.iter().filter(|r| rem.contains(&r.id)).count();
                    if n > 0 {
                        text = format!("{text} · {}", trf("tiles.n_installed", &[&n]));
                    }
                    let c = rows.iter().filter(|r| inst.contains(&r.id) || rem.contains(&r.id)).count();
                    if c > 0 {
                        text = format!("{text} · {}", trn("tiles.changes", c, &[]));
                    }
                }
            }
            t.set_sub(&text);
        }
    }

    /// Open a category (None: back to the tiles), at the top of the page.
    fn open_cat(&self, g: Option<usize>) {
        let was = self.open.replace(g);
        self.filter();
        crate::tiles::scroll_top(&self.grid);
        match (g, was) {
            (Some(_), _) => {
                self.back.grab_focus();
            }
            (None, Some(w)) => {
                if let Some(t) = self.tiles.get(w) {
                    t.child.grab_focus();
                }
            }
            _ => {}
        }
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
                let t = trf("apps.center_counter", &[&i, &(r + rr)]);
                self.counter.set_label(&t);
                // the bottom bar comes with the first change: "2 to install · 1 to remove  [Review]"
                st.pending_bar((i + r > 0).then_some(t.as_str()), tr("apps.review"));
            }
        }
        self.update_tiles();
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
        ui.roles_box.append(&crate::column::Cols::of(&g));
    }
}

/// A category's tile icon (the app's own symbolic set, the same under any icon theme).
fn cat_icon(id: &str) -> String {
    let n = match id {
        "browsers" => "web-browser",
        "communication" => "chat-message-new",
        "office" => "x-office-document",
        "notes" => "document-edit",
        "desktop" => "computer",
        "archive" => "archive",
        "media" => "folder-music",
        "production" => "camera-video",
        "graphics" => "applications-graphics",
        "cad" => "applications-engineering",
        "gaming" => "input-gaming",
        "gaming-tools" => "power-profile-performance",
        "emulators" => "media-optical",
        "hardware" => "cpu",
        "development" => "code",
        "terminal" => "utilities-terminal",
        "system" => "applications-system",
        "security" => "security-high",
        "sync" => "folder-download",
        "fonts" => "font-x-generic",
        "theming" => "preferences-desktop-appearance",
        "virtualization" => "vm",
        "education" => "education",
        "ai" => "applications-science",
        _ => "view-grid",
    };
    format!("studio-{n}-symbolic")
}

fn header_tools(ui_search: &gtk::SearchEntry) -> gtk::Box {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    ui_search.set_hexpand(true);
    ui_search.set_placeholder_text(Some(tr("apps.search")));
    bar.append(ui_search);
    bar
}

fn build_ui(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box, mode: Mode, at: Option<String>) -> Rc<Ui> {
    let search = gtk::SearchEntry::new();
    body.append(&header_tools(&search));
    *st.search.borrow_mut() = Some(search.clone());
    let counter = label("", &["dim", "numeric"]);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    counter.set_hexpand(true);
    line.append(&counter);
    // the control center's pending changes and Review are in the bottom bar (Studio::pending_bar)
    line.set_visible(mode == Mode::Wizard);
    body.append(&line);
    let roles_box = gtk::Box::new(gtk::Orientation::Vertical, 16);
    let empty = label(tr("apps.no_match"), &["dim"]);
    empty.set_halign(gtk::Align::Center);
    empty.set_visible(false);
    let grid = crate::tiles::grid();
    grid.update_property(&[gtk::accessible::Property::Label(tr("tiles.apps_grid"))]);
    body.append(&grid);
    let (crumb, back, crumb_title, crumb_desc) = crate::tiles::crumb(tr("tiles.all_apps"));
    crumb.set_visible(false);
    body.append(&crumb);
    let mut tiles = vec![];
    let mut titles = vec![];
    let mut descs = vec![];

    let mut rows = vec![];
    let mut groups = vec![];
    let mut xgroups = vec![];
    let sel: BTreeSet<String> = match mode {
        Mode::Wizard => st.ch.borrow().apps.clone(),
        Mode::Center => ctx.installed.keys().cloned().collect(),
    };
    // every app in exactly one tile: its category's, else "Other" (Catalog::groups)
    for (c, apps) in ctx.cat.groups() {
        let lang = crate::i18n::lang();
        let (cid, cicon, cname) = match c {
            Some(c) => (c.id.as_str(), c.icon.as_str(), c.name_in(lang)),
            None => ("other", "", tr("cat.other")),
        };
        let gname = widgets::cat_name(cid, cname);
        let g = widgets::group(&gname, "");
        let gi = groups.len();
        let tile = crate::tiles::Tile::new(&cat_icon(cid), &gname, "");
        // the short name on the tile; the full one in its tooltip and under the opened heading
        let full = crate::i18n::try_tr(&format!("catf.{cid}")).filter(|f| *f != gname).map(str::to_string);
        if let Some(f) = &full {
            tile.child.set_tooltip_text(Some(f));
        }
        // an app whose own icon is nowhere on this PC shows its category's (the theme's colour
        // icon, else the tile's symbolic one), never a blank
        let fallback = if !cicon.is_empty() && gtk::gdk::Display::default().is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(cicon)) { cicon.to_string() } else { cat_icon(cid) };
        grid.append(&tile.child);
        tiles.push(tile);
        titles.push(gname.clone());
        descs.push(crate::i18n::try_tr(&format!("cat.{cid}.d")).map(str::to_string).or(full).unwrap_or_default());
        // the alternatives (apps-extra.toml) under their own heading, below the main apps
        let xg = apps.iter().any(|a| a.extra).then(|| widgets::group(tr("apps.alternatives"), tr("apps.alternatives_d")));
        let (main, more) = (widgets::boxed_list(), widgets::boxed_list());
        for a in apps {
            let desc = a.description_in(lang);
            let name = crate::i18n::app_name(a);
            let row = widgets::action_row(&name, desc);
            row.set_subtitle_lines(2);
            if !a.caution.is_empty() {
                row.set_subtitle(&format!("{desc}\n{} {}", tr("capps.caution"), a.caution_in(lang)));
                row.set_subtitle_lines(6);
            }
            let (cx, id, fb) = (ctx.clone(), a.id.clone(), fallback.clone());
            let icon: Box<dyn FnOnce() -> gtk::Widget> = Box::new(move || match cx.cat.app(&id) {
                Some(a) => widgets::app_icon_or(a, &fb, 32),
                None => widgets::monogram(&id, 32).upcast(),
            });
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
            if a.extra { more.append(&row) } else { main.append(&row) }
            // English and the translation both find it
            let hay = format!("{} {} {} {} {} {} {} {}", a.id, a.name, name, a.description, desc, a.tags.join(" "), gname, c.map_or("other", |c| c.name.as_str())).to_lowercase();
            rows.push(Row { id: a.id.clone(), row, check, hay, extra: a.extra, group: gi, icon: RefCell::new(Some(icon)) });
        }
        g.add(&crate::column::split(&main));
        body.append(&g);
        groups.push(g);
        if let Some(x) = &xg {
            x.add(&crate::column::split(&more));
            body.append(x);
        }
        xgroups.push(xg);
    }
    crate::tiles::settle(&grid);
    body.append(&empty);
    body.append(&roles_box);
    let ui = Rc::new(Ui {
        mode,
        rows,
        groups,
        xgroups,
        search,
        counter,
        syncing: Cell::new(false),
        install: RefCell::new(BTreeSet::new()),
        remove: RefCell::new(BTreeSet::new()),
        keep: RefCell::new(BTreeSet::new()),
        defaults: RefCell::new(BTreeMap::new()),
        roles_box,
        role_removals: Cell::new(0),
        empty,
        grid,
        tiles,
        crumb,
        crumb_title,
        crumb_desc,
        back,
        titles,
        descs,
        open: Cell::new(None),
        on_change: RefCell::new(None),
    });
    let u = Rc::downgrade(&ui);
    ui.grid.connect_child_activated(move |_, child| {
        if let Some(u) = u.upgrade() {
            if let Some(i) = u.tiles.iter().position(|t| &t.child == child) {
                u.open_cat(Some(i));
            }
        }
    });
    let u = Rc::downgrade(&ui);
    ui.back.connect_clicked(move |_| {
        if let Some(u) = u.upgrade() {
            u.open_cat(None);
        }
    });
    // screenshots and tests: ANDALUS_CENTER_OPEN=<category id> opens that category
    if let Some(want) = at {
        let gi = ctx.cat.groups().iter().position(|(c, _)| c.map_or("other", |c| c.id.as_str()) == want);
        if gi.is_some() {
            ui.open.set(gi);
        } else {
            // an app's name, from the search over everything
            ui.search.set_text(&want);
        }
    }
    ui.filter();
    render_roles(st, ctx, &ui);
    ui.update_counter(st, ctx);
    let u = Rc::downgrade(&ui);
    ui.search.connect_search_changed(move |_| {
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

impl Drop for Ui {
    fn drop(&mut self) {
        // the page is gone: the icon lookups it needed (other icon themes, the software catalogs'
        // icon lists) are made again when asked
        widgets::release_icon_lookups();
    }
}

pub fn wizard(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("apps.title"), tr("apps.sub"));
    let at = st.take_at();
    st.fill_when_ready(&body, move |st, ctx, body| {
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
        let ui = build_ui(st, ctx, &holder, Mode::Wizard, at);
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
    let at = st.take_at();
    st.fill_when_ready(&body, move |st, ctx, body| {
        let ui = build_ui(st, ctx, body, Mode::Center, at);
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        let u = Rc::downgrade(&ui);
        st.on_next(move || {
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
    g.add(&crate::column::split(&super::tweakrow::list(st, ctx, &tws, super::tweakrow::RowMode::Choose, Rc::new(|| {}))));
    body.append(&g);
}
