//! Step 6, Apps: the catalog by category with search, recommended badges, presets, "Show more",
//! and "replace the defaults" with the exact list of what would be removed. The control center
//! uses the same list to install and remove apps.
use crate::choices::Choices;
use crate::engine::{self, Ctx};
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::{App, Source};
use andalus_core::profile::Profile;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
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
    /// control center: apps to install / to remove
    install: RefCell<BTreeSet<String>>,
    remove: RefCell<BTreeSet<String>>,
    review: gtk::Button,
    removal_box: gtk::Box,
    generation: Cell<u32>,
    empty: gtk::Label,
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
        match self.mode {
            Mode::Wizard => {
                let ch = st.ch.borrow();
                let missing = ch.apps.iter().filter(|a| !ctx.installed.contains_key(*a)).count();
                self.counter.set_label(&trf("apps.counter", &[&ch.apps.len(), &missing]));
            }
            Mode::Center => {
                let (i, r) = (self.install.borrow().len(), self.remove.borrow().len());
                self.counter.set_label(&trf("apps.center_counter", &[&i, &r]));
                self.review.set_sensitive(i + r > 0);
            }
        }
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
    let removal_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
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
        review,
        removal_box,
        generation: Cell::new(0),
        empty,
    });
    ui.filter();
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
                Mode::Wizard => {
                    {
                        let mut ch = st.ch.borrow_mut();
                        if b.is_active() {
                            ch.apps.insert(id.clone());
                        } else {
                            ch.apps.remove(&id);
                        }
                    }
                    refresh_removals(&st, &c, &u);
                }
                Mode::Center => {
                    let installed = c.installed.contains_key(&id);
                    if installed {
                        if b.is_active() {
                            u.remove.borrow_mut().remove(&id);
                        } else {
                            u.remove.borrow_mut().insert(id.clone());
                        }
                    } else if b.is_active() {
                        u.install.borrow_mut().insert(id.clone());
                    } else {
                        u.install.borrow_mut().remove(&id);
                    }
                }
            }
            u.update_counter(&st, &c);
        });
    }
    ui
}

/// What "replace the defaults" would remove for the current selection: plan::build with only the
/// apps, on a worker thread, debounced.
fn refresh_removals(st: &Rc<Studio>, ctx: &Rc<Ctx>, ui: &Rc<Ui>) {
    let gen = ui.generation.get() + 1;
    ui.generation.set(gen);
    let (st, ctx, ui) = (st.clone(), ctx.clone(), ui.clone());
    glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
        if ui.generation.get() != gen {
            return;
        }
        let mut p = st.ch.borrow().profile(&ctx);
        p.tweaks.clear();
        p.replace_defaults = true;
        let (st2, ui2) = (st.clone(), ui.clone());
        st.spawn(async move {
            let r = engine::plan(&ctx, p).await;
            if ui2.generation.get() != gen {
                return;
            }
            widgets::clear(&ui2.removal_box);
            let on = st2.ch.borrow().replace_defaults;
            match r {
                Ok(plan) => {
                    let rem: Vec<_> = plan.remove.iter().filter(|r| r.reason.key == "replaced_by").collect();
                    let head = if rem.is_empty() {
                        tr("apps.replace_none").to_string()
                    } else if on {
                        trf("apps.replace_will", &[&rem.len()])
                    } else {
                        trf("apps.replace_would", &[&rem.len()])
                    };
                    let hl = label(&head, &["page-note"]);
                    hl.set_margin_bottom(8);
                    ui2.removal_box.append(&hl);
                    if !rem.is_empty() {
                        let lb = widgets::boxed_list();
                        for r in rem {
                            let by = r.reason.arg_in(0, crate::i18n::lang()).unwrap_or_default();
                            let row = widgets::action_row(&r.package, &trf("apps.replaced_by", &[&by]));
                            let ic = gtk::Image::from_icon_name(if on { "studio-list-remove-symbolic" } else { "studio-dialog-information-symbolic" });
                            ic.add_css_class(if on { "level-fail" } else { "dim" });
                            row.add_prefix(&ic);
                            lb.append(&row);
                        }
                        ui2.removal_box.append(&lb);
                    }
                }
                Err(e) => ui2.removal_box.append(&label(&e, &["level-fail"])),
            }
        });
    });
}

pub fn wizard(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("apps.title"), tr("apps.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        // presets
        let pg = gtk::Box::new(gtk::Orientation::Vertical, 8);
        pg.append(&label(tr("apps.presets"), &["heading"]));
        let pbox = adw::WrapBox::new();
        pbox.set_child_spacing(8);
        pbox.set_line_spacing(8);
        pg.append(&pbox);
        body.append(&pg);
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 24);
        let ui = build_ui(st, ctx, &holder, Mode::Wizard);
        let mut toggles = vec![];
        for p in &ctx.cat.presets {
            let n = Choices::preset_apps(ctx, &p.id).len();
            let lang = crate::i18n::lang();
            let name = crate::i18n::try_tr(&format!("preset.{}", p.id)).unwrap_or(p.name_in(lang));
            let b = gtk::ToggleButton::with_label(&format!("{name}  ·  {n}"));
            b.add_css_class("preset-toggle");
            b.set_tooltip_text(Some(p.description_in(lang)));
            b.set_active(st.ch.borrow().presets.contains(&p.id));
            pbox.append(&b);
            toggles.push((p.id.clone(), b));
        }
        for (id, b) in &toggles {
            let id = id.clone();
            let w = Rc::downgrade(st);
            let c = ctx.clone();
            let u = Rc::downgrade(&ui);
            b.connect_toggled(move |b| {
                let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
                st.ch.borrow_mut().set_preset(&c, &id, b.is_active());
                u.sync_checks(&st);
                u.filter();
                u.update_counter(&st, &c);
                refresh_removals(&st, &c, &u);
            });
        }
        body.append(&holder);

        // replace the defaults
        let g = widgets::group(tr("apps.replace"), tr("apps.replace_d"));
        let sw = widgets::switch_row(tr("apps.replace_switch"), tr("apps.replace_switch_d"), st.ch.borrow().replace_defaults);
        g.add(&sw);
        body.append(&g);
        ui.removal_box.set_margin_top(4);
        body.append(&ui.removal_box);
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        let u = Rc::downgrade(&ui);
        sw.connect_active_notify(move |s| {
            if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
                st.ch.borrow_mut().replace_defaults = s.is_active();
                refresh_removals(&st, &c, &u);
            }
        });
        refresh_removals(st, ctx, &ui);
        browser_settings(st, ctx, body);
        st.keep(ui);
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
            let p = Profile { name: tr("capps.profile").into(), apps, remove, ..Default::default() };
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
