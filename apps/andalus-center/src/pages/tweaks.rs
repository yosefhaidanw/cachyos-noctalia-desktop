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
    ("hardware", "cpu"),
    ("desktop", "preferences-desktop-appearance"),
    ("input", "input-keyboard"),
    ("browser", "web-browser"),
    ("maintenance", "edit-clear-all"),
];

/// The tile a tweak belongs to: its data category, except that drivers and devices share
/// "Hardware & drivers" and the keyboard settings leave the long desktop list.
fn group_of(t: &Tweak) -> &str {
    match (t.id.as_str(), t.category.as_str()) {
        ("windows-shortcuts" | "keyd-win-search" | "shortcut-guard" | "alt-f4-power" | "numlock-on", _) => "input",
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
    hint: gtk::Label,
    rec_btn: gtk::Button,
    sel_btn: gtk::Button,
    list_box: gtk::Box,
    open: Cell<Option<usize>>,
    sel: Selection,
    /// the page's title and sentence: hidden while a group is open (the group's own title is
    /// the heading then, and the first setting moves up)
    intro: Option<gtk::Widget>,
    /// the recommended settings "Apply recommended" really changes here (None: still checking)
    todo: RefCell<Option<BTreeSet<String>>>,
}

/// What "Apply recommended" does on this PC, read from the plan it makes: the settings it changes
/// (`todo`, in the candidates' order) and the ones that cannot be done here, with why. Already
/// in place, covered by another setting or unverifiable-but-fine: neither (never "not applied").
pub(crate) struct RecState {
    pub todo: Vec<String>,
    pub not_here: Vec<(String, andalus_core::l10n::Text)>,
}

pub(crate) fn rec_state(plan: &andalus_core::plan::Plan, candidates: &[String]) -> RecState {
    let todo = candidates.iter().filter(|id| plan.tweaks.iter().any(|tc| &tc.id == *id)).cloned().collect();
    let mut not_here: Vec<(String, andalus_core::l10n::Text)> = vec![];
    for (id, why) in &plan.tweaks_skipped {
        if candidates.contains(id) && !not_here.iter().any(|(x, _)| x == id) && !plan.tweaks.iter().any(|tc| &tc.id == id) {
            not_here.push((id.clone(), why.clone()));
        }
    }
    RecState { todo, not_here }
}

/// The recommended settings that are not on yet and could be, the groups in the tiles' order.
fn candidates(ctx: &Ctx) -> Vec<String> {
    let at = |t: &Tweak| GROUPS.iter().position(|(g, _)| *g == group_of(t)).unwrap_or(GROUPS.len());
    let mut v: Vec<&Tweak> = ctx.tweaks.iter().filter(|t| !Ctx::is_look(t) && ctx.andalus_tweaks.contains(&t.id) && !matches!(ctx.state(&t.id), TState::Applied | TState::NotApplicable(_))).collect();
    v.sort_by_key(|t| at(t));
    v.into_iter().map(|t| t.id.clone()).collect()
}

/// Those of them that applying would really change here (the plan's word), for the home page.
pub(crate) async fn recommended_left(ctx: &Rc<Ctx>) -> Vec<String> {
    let c = candidates(ctx);
    if c.is_empty() {
        return c;
    }
    let p = Profile { name: "Tweaks".into(), tweaks: c.clone(), ..Default::default() };
    match crate::engine::plan(ctx, p).await {
        Ok(plan) => rec_state(&plan, &c).todo,
        Err(_) => vec![],
    }
}

/// The summary card's lines: which recommended settings are left (by name), and which cannot be
/// done on this PC (by name, with why, in a tooltip).
fn summary(ctx: &Ctx, b: &gtk::Box, rs: &RecState) {
    let name = |id: &str| ctx.tweak(id).map(|t| t.name_in(crate::i18n::lang()).to_string()).unwrap_or_else(|| id.to_string());
    if rs.todo.is_empty() {
        b.append(&label(tr("tiles.rec_done"), &["tweak-desc"]));
    } else {
        b.append(&label(&trn("tiles.rec_left", rs.todo.len(), &[]), &["tweak-desc"]));
        let names: Vec<String> = rs.todo.iter().map(|id| name(id)).collect();
        b.append(&widgets::chips(&names, "names"));
    }
    if !rs.not_here.is_empty() {
        let names: Vec<String> = rs.not_here.iter().map(|(id, _)| name(id)).collect();
        let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
        let l = label(&trf("p6.rec_not_here", &[&names.join(sep)]), &["tweak-desc", "dim-label"]);
        let why: Vec<String> = rs.not_here.iter().map(|(id, why)| format!("{}: {}", name(id), crate::i18n::tx(why))).collect();
        l.set_tooltip_text(Some(&why.join("\n")));
        b.append(&l);
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("ctw.title"), tr("tiles.tw_sub"));
    let at = st.take_at();
    st.fill_when_ready(&body, move |st, ctx, body| {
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

        // the whole recommended set, like winutil's "Standard" preset. What is left to do comes
        // from the plan "Apply recommended" makes (checked on a worker thread), so the count, the
        // names and what the button applies always agree, and what cannot be done on this PC is
        // never counted as "not applied"
        let top = gtk::Box::new(gtk::Orientation::Vertical, 16);
        let usable = all.iter().filter(|t| !matches!(ctx.state(&t.id), TState::Unavailable(_) | TState::NotApplicable(_))).count();
        let done = all.iter().filter(|t| ctx.state(&t.id) == TState::Applied).count();
        let candidates = candidates(ctx);
        let card = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        card.add_css_class("card");
        card.add_css_class("inset");
        card.add_css_class("tw-summary");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
        v.set_hexpand(true);
        v.append(&label(&trf("tiles.tw_state", &[&done, &usable]), &["tweak-title"]));
        let detail = gtk::Box::new(gtk::Orientation::Vertical, 6);
        v.append(&detail);
        card.append(&v);
        let rec_all = widgets::pill_button(tr("tiles.rec_all"), false);
        rec_all.set_valign(gtk::Align::Center);
        rec_all.set_visible(false);
        card.append(&rec_all);
        top.append(&card);
        body.append(&top);
        let todo_ids: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(vec![]));
        let (w, ids) = (Rc::downgrade(st), todo_ids.clone());
        rec_all.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                let ids = ids.borrow().clone();
                if !ids.is_empty() {
                    review(&st, ids, tr("tiles.rec_profile"));
                }
            }
        });

        let grid = tiles::grid();
        grid.update_property(&[gtk::accessible::Property::Label(tr("tiles.tw_grid"))]);
        let mut tl = vec![];
        for (g, ids) in &groups {
            let icon = GROUPS.iter().find(|(x, _)| x == g).map(|(_, i)| *i).unwrap_or("preferences-system");
            let (name, desc) = group_text(g);
            // like the Apps tiles: icon, name, one meta line; the description is in the tooltip
            // and under the opened group's title
            let tile = Tile::new(&format!("studio-{icon}-symbolic"), &name, "");
            if !desc.is_empty() {
                tile.child.set_tooltip_text(Some(&desc));
            }
            let applied = ids.iter().filter(|id| ctx.state(id) == TState::Applied).count();
            tile.set_sub(&trf("p6.n_of_applied", &[&applied, &ids.len()]));
            grid.append(&tile.child);
            tl.push(tile);
        }
        tiles::settle(&grid);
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
        let ui = Rc::new(Ui { groups, tiles: tl, grid, top, crumb, crumb_title, crumb_desc, back, actions, hint, rec_btn, sel_btn, list_box, open: Cell::new(None), sel, intro: body.first_child(), todo: RefCell::new(None) });
        if candidates.is_empty() {
            *ui.todo.borrow_mut() = Some(BTreeSet::new());
            detail.append(&label(tr("tiles.rec_done"), &["tweak-desc"]));
        } else {
            let checking = label(tr("p6.rec_checking"), &["tweak-desc", "dim-label"]);
            detail.append(&checking);
            let (c, u) = (ctx.clone(), Rc::downgrade(&ui));
            st.spawn(async move {
                let p = Profile { name: "Tweaks".into(), tweaks: candidates.clone(), ..Default::default() };
                let plan = crate::engine::plan(&c, p).await;
                let Some(u) = u.upgrade() else { return };
                widgets::clear(&detail);
                let rs = match &plan {
                    Ok(plan) => rec_state(plan, &candidates),
                    // the plan could not be made: the checks' own word
                    Err(_) => RecState { todo: candidates.iter().filter(|id| open_here(&c, id)).cloned().collect(), not_here: vec![] },
                };
                summary(&c, &detail, &rs);
                rec_all.set_visible(!rs.todo.is_empty());
                *todo_ids.borrow_mut() = rs.todo.clone();
                *u.todo.borrow_mut() = Some(rs.todo.iter().cloned().collect());
                update_buttons(&c, &u);
            });
        }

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
        // opened at a group, or at the group of a tweak
        let first = at.and_then(|w| ui.groups.iter().position(|(g, ids)| *g == w || ids.contains(&w)));
        open(st, ctx, &ui, first);
        st.keep(ui);
    });
    sc.upcast()
}

/// The group's recommended tweaks that are still to do here (the plan's word once it is known).
fn recommended_open(ctx: &Ctx, ui: &Ui, i: usize) -> Vec<String> {
    let todo = ui.todo.borrow();
    ui.groups[i].1.iter().filter(|id| (ui.sel.recommended)(id) && todo.as_ref().map_or_else(|| open_here(ctx, id), |t| t.contains(*id))).cloned().collect()
}

fn update_buttons(ctx: &Ctx, ui: &Ui) {
    let Some(i) = ui.open.get() else { return };
    let r = recommended_open(ctx, ui, i).len();
    ui.rec_btn.set_label(&trf("tiles.rec_apply", &[&r]));
    ui.rec_btn.set_visible(r > 0);
    let n = ui.groups[i].1.iter().filter(|id| ui.sel.set.borrow().contains(*id)).count();
    ui.sel_btn.set_label(&trf("tiles.sel_apply", &[&n]));
    // nothing checked: no button at all (a disabled one only adds weight)
    ui.sel_btn.set_visible(n > 0);
    let all_in = ui.groups[i].1.iter().all(|id| matches!(ctx.state(id), TState::Applied | TState::NotApplicable(_) | TState::Unavailable(_)));
    ui.hint.set_label(if all_in { tr("p6.all_applied_here") } else { tr("tiles.tw_hint") });
}

fn open(st: &Rc<Studio>, ctx: &Rc<Ctx>, ui: &Rc<Ui>, g: Option<usize>) {
    let was = ui.open.replace(g);
    ui.grid.set_visible(g.is_none());
    ui.top.set_visible(g.is_none());
    if let Some(i) = &ui.intro {
        i.set_visible(g.is_none());
    }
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
        ui.list_box.append(&crate::column::split(&list));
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
pub(crate) fn review(st: &Rc<Studio>, ids: Vec<String>, title: &str) {
    let p = Profile { name: "Tweaks".into(), tweaks: ids, ..Default::default() };
    st.review(p, title.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::l10n::Text;
    use andalus_core::plan::{Plan, TweakChange};

    fn change(id: &str) -> TweakChange {
        TweakChange { id: id.into(), name: id.into(), root: false, risk: vec![], steps: vec![], actions: vec![0] }
    }

    /// The owner kept pressing "Apply recommended" because the count never reached 0: the count
    /// now comes from the very plan the button applies.
    #[test]
    fn recommended_count_is_what_the_button_plans() {
        let candidates: Vec<String> = ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect();
        let plan = Plan {
            tweaks: vec![change("b"), change("e")],
            // fine already (its checks could not say "applied", the plan finds nothing to do)
            tweaks_ok: vec!["a".into()],
            // not possible on this PC: never counted as "not applied"
            tweaks_skipped: vec![("c".into(), Text::plain("needs Brave"))],
            // done by another setting of the same run
            tweaks_covered: vec![("d".into(), Text::plain("B"))],
            ..Default::default()
        };
        let rs = rec_state(&plan, &candidates);
        assert_eq!(rs.todo, ["b", "e"], "only what Apply recommended changes is left");
        assert_eq!(rs.not_here.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["c"]);
        // applying it all: the next plan has nothing left, so the count is 0
        let after = Plan { tweaks_ok: candidates.clone(), ..Default::default() };
        assert!(rec_state(&after, &candidates).todo.is_empty());
    }
}
