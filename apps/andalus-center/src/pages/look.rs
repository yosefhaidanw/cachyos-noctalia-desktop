//! The desktop look (docs/14 §5): the wizard's Look step and the control center's Desktop look
//! page. Preset cards first, then one expander per choice group, by section, all from the data
//! (data/appearance): a new group or option appears without code changes.
//!
//! - Wizard: the cards and the options only choose (`Choices::look_preset`, `look_picks`); the
//!   Review step plans them with the rest of the setup.
//! - Control center: each group shows its live value, an Apply button once another option is
//!   picked (Review → Apply → History, a password only when packages are needed) and Undo for the
//!   newest run that changed it alone. A preset card opens the Review of the whole preset.
//!
//! The live values, installed fonts / icon / cursor themes and preview images are read off the UI
//! thread (`lookdata::load`).
use crate::engine::{self, Ctx, Level, TState};
use crate::i18n::{tr, trf};
use crate::lookdata::{LookCtx, LOGIN_MATCH};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::gio;
use andalus_core::catalog::Source;
use andalus_core::look::Choice;
use andalus_core::profile::Profile;
use andalus_core::tweaks::Tweak;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

pub fn wizard(st: &Rc<Studio>) -> gtk::Widget {
    build(st, false)
}

pub fn center(st: &Rc<Studio>) -> gtk::Widget {
    build(st, true)
}

fn build(st: &Rc<Studio>, center: bool) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("look.title"), if center { tr("look.sub_c") } else { tr("look.sub") });
    let at = if center { st.take_at() } else { None };
    st.fill_when_ready(&body, move |st, ctx, body| {
        if !ctx.sys.is_arch() {
            body.append(&widgets::notice(Level::Info, tr("look.unsupported"), tr("look.unsupported_d")));
            return;
        }
        let spin = widgets::spinner_box(tr("look.reading"));
        body.append(&spin);
        let (st2, ctx2, body2) = (st.clone(), ctx.clone(), body.clone());
        let page = st.page.borrow().clone();
        let (tw, sys, look) = (ctx.tweaks.clone(), ctx.sys.clone(), ctx.look.clone());
        st.spawn(async move {
            let r = engine::bg(move || crate::lookdata::load(look, tw, sys)).await;
            body2.remove(&spin);
            // the user may have left the page meanwhile
            if *st2.page.borrow() != page {
                return;
            }
            match r {
                Ok(lc) => render(&st2, &ctx2, &body2, Rc::new(lc), center, at),
                Err(e) => body2.append(&label(&trf("look.error", &[&e]), &["level-fail"])),
            }
        });
    });
    sc.upcast()
}

/// One group on the page.
struct GroupUi {
    id: String,
    row: adw::ExpanderRow,
    /// built on first expansion: (option id, its radio)
    checks: RefCell<Vec<(String, gtk::CheckButton)>>,
    apply: Option<gtk::Button>,
    /// the option reads the rest of the look when applied (look-login-match): Apply stays
    /// offered while it is in effect, to bring it up to date
    reapply: bool,
}


struct Card {
    id: String,
    widget: gtk::Button,
    state: gtk::Label,
}

struct Page {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    lc: Rc<LookCtx>,
    center: bool,
    /// control center: the option picked per group (not applied yet)
    sel: RefCell<BTreeMap<String, String>>,
    groups: RefCell<Vec<Rc<GroupUi>>>,
    cards: RefCell<Vec<Card>>,
    /// wizard: "your own mix" + reset
    custom: gtk::Box,
    custom_l: gtk::Label,
    syncing: Cell<bool>,
}

fn lang() -> andalus_core::l10n::Lang {
    crate::i18n::lang()
}

/// An option's name in the UI language; a brand stays left to right inside Arabic.
fn opt_name(t: &Tweak) -> String {
    let n = t.name_in(lang());
    if crate::i18n::is_arabic() && !n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        format!("\u{2068}{n}\u{2069}")
    } else {
        n.to_string()
    }
}

impl Page {
    fn tweak(&self, id: &str) -> Option<&Tweak> {
        self.ctx.tweak(id)
    }

    /// The option in effect: the one whose value is set, or, when nothing is set at all (a fresh
    /// desktop: the key is unset), the group's stock option.
    fn current(&self, group: &str) -> Option<String> {
        let c = self.lc.currents.get(group)?;
        c.option.clone().or_else(|| if c.value.as_deref().is_none_or(str::is_empty) { self.lc.look.default_option(group, &self.ctx.tweaks).map(|t| t.id.clone()) } else { None })
    }

    /// The option this page will set (wizard) or has picked (control center); else the live one.
    fn chosen(&self, group: &str) -> Option<String> {
        if self.center {
            return self.sel.borrow().get(group).cloned().or_else(|| self.current(group));
        }
        let st = self.st.upgrade()?;
        let c = st.ch.borrow().look_choice(&self.ctx, group);
        c.or_else(|| self.current(group))
    }

    /// The live value in words.
    fn now_text(&self, group: &str) -> String {
        match (self.current(group), self.lc.currents.get(group).and_then(|c| c.value.clone())) {
            (Some(o), _) => self.tweak(&o).map(opt_name).unwrap_or(o),
            (None, Some(v)) if !v.is_empty() => trf("look.set_by_hand", &[&widgets::ltr(&v)]),
            _ => tr("look.unreadable").to_string(),
        }
    }

    fn subtitle(&self, group: &str) -> String {
        let now = self.now_text(group);
        match self.chosen(group) {
            Some(c) if Some(&c) != self.current(group).as_ref() => {
                let new = self.tweak(&c).map(opt_name).unwrap_or(c);
                trf("look.change", &[&now, &new])
            }
            _ => now,
        }
    }

    /// Pick an option in a group (the user clicked it).
    fn pick(self: &Rc<Self>, group: &str, option: &str) {
        if self.syncing.get() {
            return;
        }
        if self.center {
            let mut sel = self.sel.borrow_mut();
            if self.current(group).as_deref() == Some(option) {
                sel.remove(group);
            } else {
                sel.insert(group.into(), option.into());
            }
        } else if let Some(st) = self.st.upgrade() {
            let mut ch = st.ch.borrow_mut();
            ch.look_picks.remove(group);
            // what the preset (or, with "keep", the PC) already gives needs no pick
            let base = ch.look_choice(&self.ctx, group).or_else(|| self.current(group));
            if base.as_deref() != Some(option) {
                ch.look_picks.insert(group.into(), option.into());
            }
        }
        self.sync();
    }

    /// Show the choices again: radios, subtitles, Apply buttons, cards.
    fn sync(&self) {
        self.syncing.set(true);
        for g in self.groups.borrow().iter() {
            let chosen = self.chosen(&g.id);
            for (id, cb) in g.checks.borrow().iter() {
                cb.set_active(Some(id) == chosen.as_ref());
            }
            // the login screen copies the look, and the look changed since: offer to copy it again
            let again = g.reapply && self.center && self.lc.login_outdated && !self.sel.borrow().contains_key(&g.id) && self.current(&g.id).as_deref() == Some(LOGIN_MATCH);
            let sub = self.subtitle(&g.id);
            g.row.set_subtitle(&if again { format!("{sub}\n{}", tr("look.login_again")) } else { sub });
            if let Some(b) = &g.apply {
                b.set_visible(again || self.sel.borrow().contains_key(&g.id));
                b.set_label(if again { tr("look.apply_again") } else { tr("look.apply") });
                // "Apply again" is an offer, not the page's main action: a quiet button
                if again {
                    b.remove_css_class("suggested-action");
                } else {
                    b.add_css_class("suggested-action");
                }
            }
        }
        self.syncing.set(false);
        if self.center {
            return;
        }
        let Some(st) = self.st.upgrade() else { return };
        let (preset, picks) = {
            let ch = st.ch.borrow();
            (ch.look_preset.clone(), ch.look_picks.len())
        };
        for c in self.cards.borrow().iter() {
            let on = c.id == preset;
            if on {
                c.widget.add_css_class("selected");
            } else {
                c.widget.remove_css_class("selected");
            }
            c.state.set_visible(on || c.state.has_css_class("in-use"));
            if on {
                c.state.set_label(tr("look.selected"));
            } else if c.state.has_css_class("in-use") {
                c.state.set_label(tr("look.in_use"));
            }
        }
        self.custom.set_visible(picks > 0);
        let name = self.lc.look.preset(&preset).map(|p| p.name_in(lang()).to_string()).unwrap_or_default();
        self.custom_l.set_label(&if preset == "keep" || name.is_empty() { tr("look.custom_keep").to_string() } else { trf("look.custom", &[&name]) });
    }
}

fn render(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box, lc: Rc<LookCtx>, center: bool, want: Option<String>) {
    let custom = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    custom.add_css_class("card");
    custom.add_css_class("callout");
    let custom_l = label("", &["callout-text"]);
    custom_l.set_hexpand(true);
    custom_l.set_valign(gtk::Align::Center);
    custom.append(&widgets::level_icon(Level::Info));
    custom.append(&custom_l);
    let reset = widgets::row_button(tr("look.reset"));
    custom.append(&reset);
    custom.set_visible(false);
    let page = Rc::new(Page {
        st: Rc::downgrade(st),
        ctx: ctx.clone(),
        lc: lc.clone(),
        center,
        sel: RefCell::new(BTreeMap::new()),
        groups: RefCell::new(vec![]),
        cards: RefCell::new(vec![]),
        custom: custom.clone(),
        custom_l,
        syncing: Cell::new(false),
    });
    {
        let w = Rc::downgrade(&page);
        reset.connect_clicked(move |_| {
            let Some(p) = w.upgrade() else { return };
            if let Some(st) = p.st.upgrade() {
                st.ch.borrow_mut().look_picks.clear();
            }
            p.sync();
        });
    }
    if !lc.plasma && lc.hidden_groups() > 0 {
        body.append(&widgets::notice(Level::Info, tr("look.kde_hidden"), &trf("look.kde_hidden_d", &[&lc.hidden_groups()])));
    }
    // the Andalus desktop (next step) includes the Andalus look
    if !center && st.ch.borrow().tweaks.iter().any(|t| ctx.tweak(t).is_some_and(|x| x.included.iter().any(|i| ctx.tweak(i).is_some_and(|y| y.choice.is_some())))) {
        body.append(&widgets::notice(Level::Info, tr("look.bundle"), tr("look.bundle_d")));
    }
    body.append(&presets(st, &page));
    if !center {
        body.append(&custom);
    }
    let expand: Vec<String> = std::env::var("ANDALUS_CENTER_LOOK_EXPAND").unwrap_or_default().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    // an option found in the search: its group is open and in view
    let mut found = None;
    let cols = crate::column::Cols::new();
    body.append(&cols);
    for sec in &lc.look.sections {
        if sec.tool == "export-import" {
            cols.append(&share(st, &page, sec));
            continue;
        }
        let groups = lc.groups(&sec.id, crate::i18n::is_arabic());
        if groups.is_empty() {
            continue;
        }
        let g = widgets::group(sec.name_in(lang()), sec.description_in(lang()));
        for c in groups {
            let ui = group_row(st, &page, c);
            if expand.iter().any(|e| e == &c.id || e == "all") {
                ui.row.set_expanded(true);
            }
            if want.as_ref().is_some_and(|w| *w == c.id || lc.look.options(&c.id, &ctx.tweaks).iter().any(|t| t.id == *w)) {
                ui.row.set_expanded(true);
                found = Some(ui.row.clone());
            }
            g.add(&ui.row);
        }
        cols.append(&g);
    }
    page.sync();
    st.keep(page);
    if let Some(r) = found {
        // once the page has its place in the window
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            r.child_focus(gtk::DirectionType::TabForward);
            // its options below it, not under the window's edge
            let sc = r.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>();
            if let Some((sc, y)) = sc.and_then(|sc| r.compute_point(&sc, &gtk::graphene::Point::new(0.0, 0.0)).map(|p| (sc, p.y()))) {
                let a = sc.vadjustment();
                a.set_value(a.value() + f64::from(y) - 90.0);
            }
        });
    }
}

/// The preset cards (data/appearance/presets.toml), in a wrapping grid.
fn presets(st: &Rc<Studio>, page: &Rc<Page>) -> adw::PreferencesGroup {
    let lc = &page.lc;
    let ctx = &page.ctx;
    let g = widgets::group(tr("look.presets"), if page.center { tr("look.presets_dc") } else { tr("look.presets_d") });
    let fb = gtk::FlowBox::new();
    fb.add_css_class("preset-grid");
    fb.set_selection_mode(gtk::SelectionMode::None);
    fb.set_homogeneous(true);
    fb.set_min_children_per_line(2);
    // four cards: one line when there is room, else 2 + 2 (balance_grid); "keep" is a row below
    fb.set_max_children_per_line(4);
    fb.set_column_spacing(12);
    fb.set_row_spacing(12);
    let in_use = lc.look.current_preset(&lc.currents, &ctx.tweaks).map(|p| p.id.clone());
    let mut keep: Option<gtk::Button> = None;
    for p in &lc.look.presets {
        // shown here: options this desktop can use
        let picks: Vec<&Tweak> = p.picks.iter().filter_map(|id| ctx.tweak(id)).collect();
        let b = gtk::Button::new();
        b.add_css_class("preset-card");
        b.add_css_class("card");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
        v.append(&preview_screen(page, &p.id, &picks));
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        top.set_margin_top(6);
        let name = label(p.name_in(lang()), &["heading"]);
        name.set_max_width_chars(12);
        name.set_hexpand(true);
        top.append(&name);
        let state = widgets::status(tr("look.in_use"), Level::Ok);
        if in_use.as_deref() == Some(p.id.as_str()) {
            state.add_css_class("in-use");
        } else {
            state.set_visible(false);
        }
        top.append(&state);
        v.append(&top);
        // a short line of what it feels like; the ingredients in the tooltip
        let short = crate::i18n::try_tr(&format!("pdesc.{}", p.id)).unwrap_or(p.description_in(lang()));
        let d = label(short, &["preset-desc"]);
        b.set_tooltip_text(Some(p.description_in(lang())));
        d.set_lines(3);
        d.set_max_width_chars(18);
        d.set_width_chars(16);
        d.set_ellipsize(gtk::pango::EllipsizeMode::End);
        d.set_vexpand(true);
        d.set_valign(gtk::Align::Start);
        v.append(&d);
        // where its packages come from
        let aur: std::collections::BTreeSet<&str> = picks
            .iter()
            .flat_map(|t| t.requires_apps.iter())
            .filter(|a| ctx.cat.app(a).is_some_and(|x| x.source == Source::Aur) && !ctx.installed.contains_key(a.as_str()))
            .map(String::as_str)
            .collect();
        let meta = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        if p.repo_only {
            meta.append(&widgets::badge(tr("look.repo_only"), ""));
        } else if !aur.is_empty() {
            meta.append(&widgets::badge(&trf("look.aur_n", &[&aur.len()]), ""));
        }
        if meta.first_child().is_some() {
            v.append(&meta);
        }
        b.set_child(Some(&v));
        b.update_property(&[gtk::accessible::Property::Label(p.name_in(lang())), gtk::accessible::Property::Description(p.description_in(lang()))]);
        let id = p.id.clone();
        let en = p.name.clone();
        let w = Rc::downgrade(page);
        let ws = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            let (Some(page), Some(st)) = (w.upgrade(), ws.upgrade()) else { return };
            if page.center {
                if id == "keep" {
                    return;
                }
                let local = page.lc.look.preset(&id).map(|p| p.name_in(lang()).to_string()).unwrap_or_else(|| id.clone());
                let prof = Profile { name: format!("Look: {en}"), look: Some(id.clone()), ..Default::default() };
                st.review(prof, trf("look.preset_title", &[&local]));
            } else {
                st.ch.borrow_mut().set_look_preset(&id);
                page.sync();
            }
        });
        // "keep" has nothing to apply in the control center
        if page.center && p.id == "keep" {
            continue;
        }
        page.cards.borrow_mut().push(Card { id: p.id.clone(), widget: b.clone(), state });
        // the wizard's "Keep the current look": a slim row under the cards, not a fifth card
        if p.id == "keep" {
            b.add_css_class("preset-keep");
            if let Some(stage) = v.first_child() {
                stage.set_visible(false);
            }
            d.set_lines(1);
            keep = Some(b);
            continue;
        }
        let child = gtk::FlowBoxChild::new();
        child.set_focusable(false);
        child.set_child(Some(&b));
        fb.append(&child);
    }
    widgets::balance_grid(&fb, 170, 12);
    let col = gtk::Box::new(gtk::Orientation::Vertical, 12);
    col.append(&fb);
    if let Some(k) = keep {
        col.append(&k);
    }
    g.add(&col);
    g
}

/// The little screen of a preset card: its buttons, button style and colours (the live ones for
/// the groups it leaves alone).
fn preview_screen(page: &Page, preset: &str, picks: &[&Tweak]) -> gtk::Widget {
    let lc = &page.lc;
    let pick = |group: &str| -> Option<&Tweak> {
        picks.iter().copied().find(|t| t.choice.as_deref() == Some(group)).or_else(|| if preset == "keep" || picks.is_empty() { page.current(group).and_then(|id| page.tweak(&id)) } else { None }).or_else(|| page.current(group).and_then(|id| page.tweak(&id)))
    };
    let pv = |t: Option<&Tweak>, k: &str| -> Option<String> { t.and_then(|t| t.preview.as_ref()).and_then(|p| p.values.get(k).cloned()) };
    let layout = pick("button-layout");
    let left = pv(layout, "left").unwrap_or_else(|| "M".into());
    let right = pv(layout, "right").unwrap_or_else(|| "IAX".into());
    let deco = pv(pick("decoration"), "theme").unwrap_or_default();
    let style = if deco == "Breeze" { crate::preview::Style::Breeze } else { crate::preview::Style::from(&pv(pick("klassy-style"), "style").unwrap_or_default()) };
    let scheme = pv(pick("colors"), "scheme").unwrap_or_else(|| "BreezeDark".into());
    let palette = crate::preview::palette_of(lc, &scheme);
    let dock = style == crate::preview::Style::Circles;
    crate::preview::screen(crate::preview::Screen { bar: crate::preview::Bar { left, right, style, margin: 7.0 }, palette, dock })
}

fn group_row(st: &Rc<Studio>, page: &Rc<Page>, c: &Choice) -> Rc<GroupUi> {
    let row = adw::ExpanderRow::new();
    row.set_use_markup(false);
    row.set_title(c.name_in(lang()));
    row.set_subtitle_lines(2);
    row.set_tooltip_text(Some(c.description_in(lang())).filter(|d| !d.is_empty()));
    // the option in effect, as a picture: the page reads at a glance with every group closed
    let now = page.current(&c.id);
    // a font or icon theme set by hand still shows as itself
    let opts = page.lc.look.options(&c.id, &page.ctx.tweaks);
    let first = opts.first().and_then(|t| t.preview.as_ref());
    let kind = first.map(|p| p.kind.clone()).unwrap_or_default();
    let sample = first.and_then(|p| p.values.get("sample").cloned()).unwrap_or_default();
    let hand = page.lc.currents.get(&c.id).and_then(|v| v.value.clone()).filter(|v| !v.is_empty());
    let by_hand = hand.as_deref().map(|h| (kind.as_str(), h, sample.as_str()));
    row.add_prefix(&crate::preview::group_thumb(&page.lc, now.as_deref().and_then(|id| page.tweak(id)), &page.ctx.tweaks, by_hand));
    let mut apply = None;
    // what Apply will ask for: the password (login screen, boot splash), a minute (boot image)
    if c.system {
        let b = widgets::badge(tr("look.b_system"), "");
        b.set_tooltip_text(Some(tr("look.b_system_tip")));
        let bx = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        bx.set_valign(gtk::Align::Center);
        bx.append(&widgets::sym("studio-system-lock-screen-symbolic"));
        bx.append(&b);
        row.add_suffix(&bx);
    }
    if c.slow {
        let b = widgets::badge(tr("look.b_slow"), "");
        b.set_tooltip_text(Some(tr("look.b_slow_tip")));
        row.add_suffix(&b);
    }
    if page.center {
        let b = widgets::row_button(tr("look.apply"));
        b.add_css_class("suggested-action");
        b.set_tooltip_text(Some(tr("look.apply_tip")));
        b.set_visible(false);
        let (w, ws, gid) = (Rc::downgrade(page), Rc::downgrade(st), c.id.clone());
        let gname = c.name_in(lang()).to_string();
        b.connect_clicked(move |_| {
            let (Some(page), Some(st)) = (w.upgrade(), ws.upgrade()) else { return };
            // nothing picked: "Apply again" of the option in effect (look-login-match)
            let Some(opt) = page.sel.borrow().get(&gid).cloned().or_else(|| page.current(&gid).filter(|o| o == LOGIN_MATCH)) else { return };
            let Some(t) = page.tweak(&opt) else { return };
            // the profile keeps the English names (they name the snapshot)
            let prof = Profile { name: format!("Look: {}", t.name), tweaks: vec![opt.clone()], ..Default::default() };
            st.review(prof, format!("{gname}: {}", opt_name(t)));
        });
        row.add_suffix(&b);
        apply = Some(b);
        if let Some(r) = page.lc.runs.get(&c.id) {
            let date = widgets::date(&r.run);
            let b = if r.alone { widgets::row_button(tr("look.undo")) } else { widgets::row_button(tr("look.history")) };
            b.set_tooltip_text(Some(&if r.alone { trf("look.undo_tip", &[&date]) } else { trf("look.history_tip", &[&date]) }));
            let (ws, run, alone) = (Rc::downgrade(st), r.run.clone(), r.alone);
            b.connect_clicked(move |_| {
                let Some(st) = ws.upgrade() else { return };
                if alone {
                    super::center::confirm_undo(&st, run.clone());
                } else {
                    st.go("history");
                }
            });
            row.add_suffix(&b);
        }
    }
    let reapply = page.lc.look.options(&c.id, &page.ctx.tweaks).iter().any(|t| t.id == LOGIN_MATCH);
    let ui = Rc::new(GroupUi { id: c.id.clone(), row: row.clone(), checks: RefCell::new(vec![]), apply, reapply });
    // the options (and their previews) are made when the group opens
    let built = Rc::new(Cell::new(false));
    let (w, wu, cid) = (Rc::downgrade(page), Rc::downgrade(&ui), c.id.clone());
    let fill = move || {
        let (Some(page), Some(ui)) = (w.upgrade(), wu.upgrade()) else { return };
        if built.replace(true) {
            return;
        }
        options(&page, &ui, &cid);
        page.sync();
    };
    let f2 = fill.clone();
    row.connect_expanded_notify(move |r| {
        if r.is_expanded() {
            f2();
        }
    });
    if row.is_expanded() {
        fill();
    }
    page.groups.borrow_mut().push(ui.clone());
    ui
}

/// The options of a group as cards in a grid (like the preset cards): the option drawn as it will
/// look, a radio with its name, its tags and one short line (the whole text in the tooltip).
fn options(page: &Rc<Page>, ui: &Rc<GroupUi>, group: &str) {
    let ctx = &page.ctx;
    let lc = &page.lc;
    let opts = lc.look.options(group, &ctx.tweaks);
    let andalus: Vec<String> = lc.look.picks("andalus").unwrap_or_default();
    let current = page.current(group);
    let mut lead: Option<gtk::CheckButton> = None;
    let mut buttons_note = false;
    let fb = gtk::FlowBox::new();
    fb.add_css_class("choice-grid");
    fb.set_selection_mode(gtk::SelectionMode::None);
    fb.set_homogeneous(true);
    fb.set_column_spacing(10);
    fb.set_row_spacing(10);
    fb.set_valign(gtk::Align::Start);
    let mut wide_grid = false;
    for t in opts {
        if !andalus_core::look::shown(&t.desktops, lc.plasma) {
            continue;
        }
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("choice-card");
        let preview = crate::preview::card_preview(lc, t, &ctx.tweaks);
        if let Some((w, wide)) = &preview {
            wide_grid |= *wide;
            let stage = gtk::Box::new(gtk::Orientation::Vertical, 0);
            stage.add_css_class("choice-stage");
            stage.set_overflow(gtk::Overflow::Hidden);
            stage.append(w);
            card.append(&stage);
            buttons_note |= t.preview.as_ref().is_some_and(|p| p.kind == "buttons" && p.values.contains_key("left"));
        }
        let text = gtk::Box::new(gtk::Orientation::Vertical, 4);
        text.add_css_class("choice-text");
        // a taller neighbour in the line makes room below the text, not in the picture
        text.set_vexpand(true);
        text.set_valign(gtk::Align::Start);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let cb = gtk::CheckButton::new();
        cb.set_valign(gtk::Align::Center);
        match &lead {
            Some(l) => cb.set_group(Some(l)),
            None => lead = Some(cb.clone()),
        }
        let name = opt_name(t);
        let desc = t.description_in(lang());
        cb.update_property(&[gtk::accessible::Property::Label(&name), gtk::accessible::Property::Description(desc)]);
        head.append(&cb);
        let nl = label(&name, &["choice-name"]);
        nl.set_hexpand(true);
        // a long name wraps (never cut); its natural width stays small so four cards fit a line
        nl.set_wrap(true);
        nl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        nl.set_max_width_chars(12);
        head.append(&nl);
        if current.as_deref() == Some(t.id.as_str()) {
            head.append(&widgets::status(tr("look.in_use"), Level::Ok));
        }
        text.append(&head);
        let tags = adw::WrapBox::new();
        tags.set_child_spacing(6);
        tags.set_line_spacing(4);
        if andalus.contains(&t.id) {
            tags.append(&widgets::badge(tr("look.b_andalus"), ""));
        }
        // "Plasma default", unless the name already says so
        if t.default && !name.to_lowercase().contains("default") && !name.contains("افتراضي") {
            tags.append(&widgets::badge(tr("look.b_default"), ""));
        }
        if t.requires_apps.iter().any(|a| ctx.cat.app(a).is_some_and(|x| x.source == Source::Aur)) {
            tags.append(&widgets::badge("AUR", ""));
        }
        // a community theme: said in the tooltip, not as an unexplained badge
        if t.community {
            card.set_tooltip_text(Some(tr("p6.community_tip")));
        }
        if tags.first_child().is_some() {
            text.append(&tags);
        }
        if !desc.is_empty() {
            let d = label(desc, &["choice-desc"]);
            d.set_lines(2);
            d.set_ellipsize(gtk::pango::EllipsizeMode::End);
            // bounds the natural width only (the line wraps to the card): four cards fit a line
            d.set_max_width_chars(16);
            text.append(&d);
        }
        let unavailable = matches!(ctx.state(&t.id), TState::Unavailable(_));
        if unavailable {
            text.append(&label(tr("look.unavailable"), &["dim", "caption"]));
        }
        card.append(&text);
        if !desc.is_empty() {
            card.set_tooltip_text(Some(desc));
        }
        card.set_sensitive(!unavailable);
        {
            let c = card.clone();
            cb.connect_toggled(move |b| {
                if b.is_active() {
                    c.add_css_class("selected");
                } else {
                    c.remove_css_class("selected");
                }
            });
        }
        let (w, gid, oid) = (Rc::downgrade(page), group.to_string(), t.id.clone());
        cb.connect_toggled(move |b| {
            if b.is_active() {
                if let Some(p) = w.upgrade() {
                    p.pick(&gid, &oid);
                }
            }
        });
        // the whole card picks it
        let click = gtk::GestureClick::new();
        let c2 = cb.clone();
        click.connect_released(move |g, _, x, y| {
            if let Some(w) = g.widget() {
                if w.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|p| p == c2 || p.is_ancestor(&c2)) {
                    return;
                }
            }
            c2.set_active(true);
        });
        card.add_controller(click);
        let child = gtk::FlowBoxChild::new();
        child.set_focusable(false);
        child.set_child(Some(&card));
        fb.append(&child);
        ui.checks.borrow_mut().push((t.id.clone(), cb));
    }
    // fonts and icon themes need room for a line of text or a row of icons; four narrow cards share
    // a line when there is room, three stay three (no card alone on a second line)
    let n = ui.checks.borrow().len() as u32;
    fb.set_min_children_per_line(if wide_grid { 1 } else { 2 });
    fb.set_max_children_per_line(if wide_grid { 2 } else if n == 3 { 3 } else { 4 });
    // never a lone card on a line: 4 cards as 4 or 2 + 2 (never 3 + 1), at every width and in
    // both languages
    if wide_grid {
        let mut child = fb.first_child();
        while let Some(c) = child {
            c.set_size_request(300, -1);
            child = c.next_sibling();
        }
    } else {
        widgets::balance_grid(&fb, 150, 10);
    }
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.add_css_class("choice-row");
    let v = gtk::Box::new(gtk::Orientation::Vertical, 8);
    v.append(&fb);
    // where the buttons sit, said once (under the cards; in Arabic also: the mock is not mirrored)
    if buttons_note {
        v.append(&label(tr("look.buttons_note"), &["dim", "caption"]));
    }
    row.set_child(Some(&v));
    ui.row.add_row(&row);
}

/// The `export-import` tool section: "Save my look…" writes `Look::export` (the option in effect
/// in every group) to a file, "Load a look…" reads one with `Look::import`; the control center
/// then reviews and applies its options like any pick, the wizard takes them as its picks.
fn share(st: &Rc<Studio>, page: &Rc<Page>, sec: &andalus_core::look::Section) -> adw::PreferencesGroup {
    let g = widgets::group(sec.name_in(lang()), sec.description_in(lang()));
    if page.center {
        let r = widgets::action_row(tr("look.save"), tr("look.save_d"));
        r.add_prefix(&widgets::sym("studio-document-save-symbolic"));
        let b = widgets::row_button(tr("look.save_btn"));
        let (ws, wp) = (Rc::downgrade(st), Rc::downgrade(page));
        b.connect_clicked(move |_| {
            let (Some(st), Some(page)) = (ws.upgrade(), wp.upgrade()) else { return };
            save_look(&st, &page);
        });
        r.add_suffix(&b);
        r.set_activatable_widget(Some(&b));
        g.add(&r);
    }
    let r = widgets::action_row(tr("look.load"), if page.center { tr("look.load_d") } else { tr("look.load_dw") });
    r.add_prefix(&widgets::sym("studio-document-open-symbolic"));
    let b = widgets::row_button(tr("look.load_btn"));
    let (ws, wp) = (Rc::downgrade(st), Rc::downgrade(page));
    b.connect_clicked(move |_| {
        let (Some(st), Some(page)) = (ws.upgrade(), wp.upgrade()) else { return };
        load_look(&st, &page);
    });
    r.add_suffix(&b);
    r.set_activatable_widget(Some(&b));
    g.add(&r);
    g
}

fn toml_filter() -> gio::ListStore {
    let f = gtk::FileFilter::new();
    f.add_pattern("*.toml");
    f.set_name(Some(tr("look.filter")));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    fl
}

fn save_look(st: &Rc<Studio>, page: &Rc<Page>) {
    let d = gtk::FileDialog::builder().title(tr("look.save")).initial_name("andalus-look.toml").initial_folder(&gio::File::for_path(super::done::documents_dir())).modal(true).build();
    d.set_filters(Some(&toml_filter()));
    let st2 = st.clone();
    let (look, tw, sys) = (page.lc.look.clone(), page.ctx.tweaks.clone(), page.ctx.sys.clone());
    st.spawn(async move {
        let Ok(file) = d.save_future(Some(&st2.win)).await else { return };
        let Some(path) = file.path() else { return };
        // reads every group's live value: off the UI thread
        let r = engine::bg(move || std::fs::write(&path, look.export(&tw, &sys)).map_err(|e| e.to_string())).await;
        match r {
            Ok(()) => st2.toast(tr("look.saved")),
            Err(e) => st2.toast(&e),
        }
    });
}

/// Why a look file was refused, in words: a newer format, or not a look file.
fn import_error(e: &str) -> String {
    if e.starts_with("look file version") {
        tr("look.newer").to_string()
    } else if e.contains("picks nothing") {
        tr("look.empty").to_string()
    } else {
        trf("look.bad_file", &[&e])
    }
}

fn load_look(st: &Rc<Studio>, page: &Rc<Page>) {
    let d = gtk::FileDialog::builder().title(tr("look.load")).initial_folder(&gio::File::for_path(super::done::documents_dir())).modal(true).build();
    d.set_filters(Some(&toml_filter()));
    let st2 = st.clone();
    let page = page.clone();
    st.spawn(async move {
        let Ok(file) = d.open_future(Some(&st2.win)).await else { return };
        let Some(path) = file.path() else { return };
        let (look, tw) = (page.lc.look.clone(), page.ctx.tweaks.clone());
        let r = engine::bg(move || std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| look.import(&t, &tw))).await;
        let (ids, warnings) = match r {
            Ok(x) => x,
            Err(e) => {
                st2.toast(&import_error(&e));
                return;
            }
        };
        if !warnings.is_empty() {
            // "unknown look option 'x' (skipped)" → x
            let names: Vec<String> = warnings.iter().map(|w| w.split('\'').nth(1).unwrap_or(w).to_string()).collect();
            st2.toast(&trf("look.skipped", &[&widgets::ltr(&names.join(", "))]));
        }
        if page.center {
            // only what would change; the rest is already so
            let todo: Vec<String> = ids.into_iter().filter(|id| page.tweak(id).and_then(|t| t.choice.as_deref()).is_none_or(|g| page.current(g).as_deref() != Some(id.as_str()))).collect();
            if todo.is_empty() {
                st2.toast(tr("look.same"));
                return;
            }
            let prof = Profile { name: "Look: from a file".into(), tweaks: todo, ..Default::default() };
            st2.review(prof, tr("look.load_title").to_string());
        } else {
            {
                let mut ch = st2.ch.borrow_mut();
                ch.set_look_preset("keep");
                for id in ids {
                    if let Some(g) = page.tweak(&id).and_then(|t| t.choice.clone()) {
                        if page.current(&g).as_deref() != Some(id.as_str()) {
                            ch.look_picks.insert(g, id);
                        }
                    }
                }
            }
            page.sync();
            st2.toast(tr("look.loaded"));
        }
    });
}
