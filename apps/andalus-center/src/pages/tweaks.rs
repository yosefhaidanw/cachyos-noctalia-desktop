//! Control center, Tweaks: every system and desktop setting Andalus knows (the look options have
//! their own page), as tiles of a few groups (Performance, Gaming, Security & network, …). A
//! group opens its settings, each with one plain sentence, its state here and a "Recommended"
//! badge (the Andalus reference PC's settings); the user checks what they want and applies it, or
//! takes the group's recommended ones, always through the Review page. Like winutil's Tweaks tab
//! (a recommended set, check boxes, one Run button) and CachyOS Hello's grouped toggles.
use super::tweakrow::{self, Selection};
use crate::engine::{Ctx, TState};
use crate::i18n::{tr, trf, trn};
use crate::studio::Studio;
use crate::tiles::{self, Tile};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::profile::Profile;
use andalus_core::tweaks::Tweak;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

/// The groups in tile order: (id, icon).
const GROUPS: &[(&str, &str)] = &[
    ("performance", "power-profile-performance"),
    ("gaming", "input-gaming"),
    ("security", "security-high"),
    ("hardware", "video-display"),
    ("desktop", "preferences-desktop-appearance"),
    ("input", "input-keyboard"),
    ("browser", "web-browser"),
    ("maintenance", "edit-clear-all"),
];

/// The tile a tweak belongs to: its data category, except that drivers and devices share
/// "Hardware & drivers" and the keyboard settings leave the long desktop list.
fn group_of(t: &Tweak) -> &str {
    match (t.id.as_str(), t.category.as_str()) {
        ("windows-shortcuts" | "keyd-win-search", _) => "input",
        (_, "devices" | "drivers") => "hardware",
        (_, c) => c,
    }
}

fn group_text(g: &str) -> (String, String) {
    let t = crate::i18n::try_tr(&format!("tgrp.{g}")).map(str::to_string);
    let d = crate::i18n::try_tr(&format!("tgrp.{g}.d")).map(str::to_string);
    let (st, sd) = tweakrow::section_text(g);
    (t.unwrap_or(st), d.unwrap_or(sd))
}

/// Something still to do here: not applied, and possible on this PC now. A tweak waiting for an
/// app (`when_installed`, e.g. Brave's settings without Brave) is skipped by the plan, so it is
/// not offered as "recommended, not applied" again and again.
fn open_here(ctx: &Ctx, id: &str) -> bool {
    !matches!(ctx.state(id), TState::Applied | TState::Unavailable(_) | TState::NotApplicable(_))
}

struct Ui {
    groups: Vec<(String, Vec<String>)>,
    tiles: Vec<Tile>,
    grid: gtk::FlowBox,
    top: gtk::Box,
    crumb: gtk::Box,
    crumb_title: gtk::Label,
    crumb_desc: gtk::Label,
    back: gtk::Button,
    /// the opened group's actions and list
    actions: gtk::Box,
    rec_btn: gtk::Button,
    sel_btn: gtk::Button,
    list_box: gtk::Box,
    open: Cell<Option<usize>>,
    sel: Selection,
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page_w(tr("ctw.title"), tr("tiles.tw_sub"), tiles::GRID_PAGE_WIDTH);
    st.fill_when_ready(&body, |st, ctx, body| {
        let all: Vec<&Tweak> = ctx.tweaks.iter().filter(|t| !Ctx::is_look(t)).collect();
        let rec: BTreeSet<String> = ctx.andalus_tweaks.iter().cloned().collect();
        // the groups that have tweaks, in tile order (unknown categories at the end)
        let mut ids: Vec<String> = GROUPS.iter().map(|(g, _)| g.to_string()).collect();
        for t in &all {
            let g = group_of(t).to_string();
            if !ids.contains(&g) {
                ids.push(g);
            }
        }
        let groups: Vec<(String, Vec<String>)> = ids
            .into_iter()
            .map(|g| {
                let ts = all.iter().filter(|t| group_of(t) == g).map(|t| t.id.clone()).collect::<Vec<_>>();
                (g, ts)
            })
            .filter(|(_, ts)| !ts.is_empty())
            .collect();

        // the whole recommended set, like winutil's "Standard" preset
        let top = gtk::Box::new(gtk::Orientation::Vertical, 16);
        let usable = all.iter().filter(|t| !matches!(ctx.state(&t.id), TState::Unavailable(_) | TState::NotApplicable(_))).count();
        let done = all.iter().filter(|t| ctx.state(&t.id) == TState::Applied).count();
        let todo_rec: Vec<String> = rec.iter().filter(|id| all.iter().any(|t| &&t.id == id) && open_here(ctx, id)).cloned().collect();
        let card = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        card.add_css_class("card");
        card.add_css_class("inset");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
        v.set_hexpand(true);
        v.append(&label(&trf("tiles.tw_state", &[&done, &usable]), &["tweak-title"]));
        v.append(&label(&if todo_rec.is_empty() { tr("tiles.rec_done").to_string() } else { trn("tiles.rec_left", todo_rec.len(), &[]) }, &["tweak-desc"]));
        card.append(&v);
        if !todo_rec.is_empty() {
            let b = widgets::pill_button(tr("tiles.rec_all"), false);
            b.set_valign(gtk::Align::Center);
            let (w, ids) = (Rc::downgrade(st), todo_rec.clone());
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    review(&st, ids.clone(), tr("tiles.rec_profile"));
                }
            });
            card.append(&b);
        }
        top.append(&card);
        body.append(&top);

        let grid = tiles::grid();
        grid.update_property(&[gtk::accessible::Property::Label(tr("tiles.tw_grid"))]);
        let mut tl = vec![];
        for (g, ids) in &groups {
            let icon = GROUPS.iter().find(|(x, _)| x == g).map(|(_, i)| *i).unwrap_or("preferences-system");
            let (name, desc) = group_text(g);
            let tile = Tile::new(&format!("studio-{icon}-symbolic"), &name, &desc);
            let applied = ids.iter().filter(|id| ctx.state(id) == TState::Applied).count();
            let mut sub = trn("tiles.settings", ids.len(), &[]);
            if applied > 0 {
                sub = format!("{sub} · {}", trf("tiles.n_applied", &[&applied]));
            }
            tile.set_sub(&sub);
            grid.append(&tile.child);
            tl.push(tile);
        }
        body.append(&grid);

        let (crumb, back, crumb_title, crumb_desc) = tiles::crumb(tr("tiles.all_tweaks"));
        crumb.set_visible(false);
        body.append(&crumb);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        actions.add_css_class("cat-actions");
        let hint = label(tr("tiles.tw_hint"), &["page-note"]);
        hint.set_hexpand(true);
        actions.append(&hint);
        let rec_btn = widgets::pill_button("", false);
        rec_btn.set_valign(gtk::Align::Center);
        let sel_btn = widgets::pill_button("", true);
        sel_btn.set_valign(gtk::Align::Center);
        actions.append(&rec_btn);
        actions.append(&sel_btn);
        actions.set_visible(false);
        body.append(&actions);
        let list_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.append(&list_box);

        let r2 = rec.clone();
        let sel = Selection { set: Rc::new(RefCell::new(BTreeSet::new())), recommended: Rc::new(move |id: &str| r2.contains(id)) };
        let ui = Rc::new(Ui { groups, tiles: tl, grid, top, crumb, crumb_title, crumb_desc, back, actions, rec_btn, sel_btn, list_box, open: Cell::new(None), sel });

        let (w, c, u) = (Rc::downgrade(st), ctx.clone(), Rc::downgrade(&ui));
        ui.grid.connect_child_activated(move |_, child| {
            let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
            if let Some(i) = u.tiles.iter().position(|t| &t.child == child) {
                open(&st, &c, &u, Some(i));
            }
        });
        let (w, c, u) = (Rc::downgrade(st), ctx.clone(), Rc::downgrade(&ui));
        ui.back.connect_clicked(move |_| {
            if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
                open(&st, &c, &u, None);
            }
        });
        let (w, c, u) = (Rc::downgrade(st), ctx.clone(), Rc::downgrade(&ui));
        ui.rec_btn.connect_clicked(move |_| {
            let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
            let ids = u.open.get().map(|i| recommended_open(&c, &u, i)).unwrap_or_default();
            if !ids.is_empty() {
                let name = u.open.get().map(|i| group_text(&u.groups[i].0).0).unwrap_or_default();
                review(&st, ids, &name);
            }
        });
        let (w, u) = (Rc::downgrade(st), Rc::downgrade(&ui));
        ui.sel_btn.connect_clicked(move |_| {
            let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) else { return };
            let Some(i) = u.open.get() else { return };
            // the checked ones of this group, in the group's order
            let ids: Vec<String> = u.groups[i].1.iter().filter(|id| u.sel.set.borrow().contains(*id)).cloned().collect();
            if !ids.is_empty() {
                review(&st, ids, &group_text(&u.groups[i].0).0);
            }
        });
        // the page title sits above the tiles: open the grid first
        // screenshots and tests: ANDALUS_CENTER_OPEN=<group id> opens that group
        let first = std::env::var("ANDALUS_CENTER_OPEN").ok().and_then(|w| ui.groups.iter().position(|(g, _)| *g == w));
        open(st, ctx, &ui, first);
        st.keep(ui);
    });
    sc.upcast()
}

/// The group's recommended tweaks that are still to do here.
fn recommended_open(ctx: &Ctx, ui: &Ui, i: usize) -> Vec<String> {
    ui.groups[i].1.iter().filter(|id| (ui.sel.recommended)(id) && open_here(ctx, id)).cloned().collect()
}

fn update_buttons(ctx: &Ctx, ui: &Ui) {
    let Some(i) = ui.open.get() else { return };
    let r = recommended_open(ctx, ui, i).len();
    ui.rec_btn.set_label(&trf("tiles.rec_apply", &[&r]));
    ui.rec_btn.set_visible(r > 0);
    let n = ui.groups[i].1.iter().filter(|id| ui.sel.set.borrow().contains(*id)).count();
    ui.sel_btn.set_label(&trf("tiles.sel_apply", &[&n]));
    ui.sel_btn.set_sensitive(n > 0);
}

fn open(st: &Rc<Studio>, ctx: &Rc<Ctx>, ui: &Rc<Ui>, g: Option<usize>) {
    let was = ui.open.replace(g);
    ui.grid.set_visible(g.is_none());
    ui.top.set_visible(g.is_none());
    ui.crumb.set_visible(g.is_some());
    ui.actions.set_visible(g.is_some());
    widgets::clear(&ui.list_box);
    if let Some(i) = g {
        let (gid, ids) = &ui.groups[i];
        let (name, desc) = group_text(gid);
        ui.crumb_title.set_label(&name);
        ui.crumb_desc.set_label(&desc);
        ui.crumb_desc.set_visible(!desc.is_empty());
        let ts: Vec<&Tweak> = ids.iter().filter_map(|id| ctx.tweak(id)).collect();
        let (c, u) = (ctx.clone(), Rc::downgrade(ui));
        let changed: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(u) = u.upgrade() {
                update_buttons(&c, &u);
            }
        });
        let list = tweakrow::list_select(st, ctx, &ts, &ui.sel, changed);
        if gid == "performance" {
            if let Some(r) = super::system::scheduler_row(st) {
                list.append(&r);
            }
        }
        ui.list_box.append(&list);
        update_buttons(ctx, ui);
        tiles::scroll_top(&ui.grid);
        ui.back.grab_focus();
    } else {
        tiles::scroll_top(&ui.grid);
        if let Some(t) = was.and_then(|w| ui.tiles.get(w)) {
            t.child.grab_focus();
        }
    }
}

/// The Review page for these tweaks (the profile keeps the English name: it names the snapshot).
fn review(st: &Rc<Studio>, ids: Vec<String>, title: &str) {
    let p = Profile { name: "Tweaks".into(), tweaks: ids, ..Default::default() };
    st.review(p, title.to_string());
}
