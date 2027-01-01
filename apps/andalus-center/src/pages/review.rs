//! Review: what will change, in groups (what goes, what comes, the settings and the look), and
//! beside it what to know before it starts: the password, the way back. At the bottom the system
//! update, recommended and only added by the person. Nothing changes until "Apply".
use crate::changes::{self, Mark};
use crate::engine::{self, Ctx};
use crate::i18n::{tr, trf, tx};
use crate::studio::{Mode, Pending, Studio};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::instep::Why;
use andalus_core::plan::Plan;
use andalus_core::profile::Profile;
use andalus_core::tweaks::{Action, TakesEffect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A tweak's name in the current language (`app:<id>` = an app's setup).
fn tweak_name(ctx: &Ctx, id: &str, en: &str) -> String {
    let lang = crate::i18n::lang();
    match id.strip_prefix("app:") {
        Some(app) => andalus_core::l10n::setup_name(lang, app, ctx.cat.app(app).map_or(en.trim_end_matches(": setup"), |a| a.name.as_str())),
        None => ctx.tweak(id).map(|t| t.name_in(lang)).unwrap_or_else(|| en.to_string()),
    }
}

/// Is this plan entry a desktop look option (its own group on this page)?
pub(super) fn is_look(ctx: &Ctx, id: &str) -> bool {
    ctx.tweak(id).is_some_and(Ctx::is_look)
}

/// The plan's settings for "Technical details", one entry per setting (never one per step):
/// its name and what its steps do.
fn settings(ctx: &Ctx, plan: &Plan) -> Vec<(String, Vec<String>)> {
    let mut v = vec![];
    for tc in &plan.tweaks {
        let name = match ctx.tweak(&tc.id).filter(|t| Ctx::is_look(t)) {
            Some(t) => crate::apply_view::tweak_title(t, &ctx.look),
            None => tweak_name(ctx, &tc.id, &tc.name),
        };
        let actions: Vec<Action> = match tc.id.strip_prefix("app:") {
            Some(app) => ctx.cat.app(app).map(|a| a.setup.clone()).unwrap_or_default(),
            None => ctx.tweak(&tc.id).map(|t| t.actions.clone()).unwrap_or_default(),
        };
        let mut ops: Vec<String> = vec![];
        for &i in &tc.actions {
            if let Some(a) = actions.get(i) {
                let t = tx(&a.text());
                if !ops.contains(&t) {
                    ops.push(t);
                }
            }
        }
        v.push((name, ops));
    }
    v
}

/// So many can have large pictures and more words; more of them stand closer together.
pub(super) const FEW: usize = 6;

/// A picture's size (rem) among so many.
pub(super) fn size(n: usize) -> (f64, f64) {
    if n <= FEW { (7.2, 4.5) } else { (4.8, 3.0) }
}

/// A part of the look that changes: how it is, and how it will be.
struct LookCard {
    card: changes::Card,
    was: gtk::Box,
    will: gtk::Box,
    group: Option<String>,
    caption: String,
    id: String,
}

/// The look changes, one card per part: "Icons: Papirus" and what it needs.
fn look_cards(ctx: &Ctx, plan: &Plan) -> Vec<LookCard> {
    let all: Vec<_> = plan.tweaks.iter().filter(|tc| is_look(ctx, &tc.id)).filter_map(|tc| ctx.tweak(&tc.id)).collect();
    let (w, h) = size(all.len());
    let slot = |class: &str| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class(class);
        // (its place, until the picture is made)
        b.append(&crate::pic::Pic::tweak("", None, "studio-preferences-desktop-appearance-symbolic").sized(w * 0.8, h * 0.8));
        b
    };
    all.iter()
        .map(|t| {
            let apps: Vec<String> = t.requires_apps.iter().filter(|a| !ctx.installed.contains_key(a.as_str())).filter_map(|a| ctx.cat.app(a)).map(crate::i18n::app_name).collect();
            let caption = if apps.is_empty() { String::new() } else { trf("rev.look_pkgs", &[&apps.join(if crate::i18n::is_arabic() { "، " } else { ", " })]) };
            let pair = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            pair.add_css_class("chg-pair");
            let (was, will) = (slot("chg-was"), slot("chg-will"));
            let to = crate::glyph::Glyph::new("chev", 16);
            to.add_css_class("chg-to");
            to.set_valign(gtk::Align::Center);
            pair.append(&was);
            pair.append(&to);
            pair.append(&will);
            let card = changes::Card::pictured(&pair, &crate::apply_view::tweak_title(t, &ctx.look), &caption, Mark::None, if all.len() <= FEW { 2 } else { 1 });
            LookCard { card, was, will, group: t.choice.clone(), caption, id: t.id.clone() }
        })
        .collect()
}

/// What each look part is now, read off the UI thread: its picture before the new one, and its
/// name in front of the caption.
fn look_now(st: &Rc<Studio>, ctx: &Rc<Ctx>, cards: Vec<LookCard>) {
    let (look, tw, sys) = (ctx.look.clone(), ctx.tweaks.clone(), ctx.sys.clone());
    let ctx = ctx.clone();
    st.spawn(async move {
        let Ok(lc) = engine::bg(move || crate::lookdata::load(look, tw, sys)).await else { return };
        let (w, h) = size(cards.len());
        let put = |slot: &gtk::Box, id: &str| {
            let Some(t) = ctx.tweak(id) else { return };
            while let Some(c) = slot.first_child() {
                slot.remove(&c);
            }
            slot.append(&crate::mock::option(&lc, t, &ctx.tweaks).sized(w * 0.8, h * 0.8));
        };
        for c in &cards {
            put(&c.will, &c.id);
            let Some(now) = c.group.as_ref().and_then(|g| lc.currents.get(g)) else { continue };
            let and = |s: String| if c.caption.is_empty() { s } else { format!("{s} · {}", c.caption) };
            // already this option, with a few of its settings still different
            if now.option.as_ref() == Some(&c.id) {
                put(&c.was, &c.id);
                c.card.set_caption(&and(tr("rev.look_partly").to_string()));
                continue;
            }
            let own = now.option.as_deref().and_then(|o| ctx.tweak(o));
            let value = now.value.clone().filter(|v| !v.is_empty());
            let usual = c.group.as_deref().and_then(|g| ctx.look.default_option(g, &ctx.tweaks));
            if let Some(t) = own.or(usual.filter(|_| value.is_none())) {
                put(&c.was, &t.id);
            } else if let (Some(v), Some(p)) = (&value, ctx.tweak(&c.id).and_then(|t| t.preview.as_ref()).filter(|p| p.kind == "font")) {
                // a font Andalus does not offer still has a picture: itself
                while let Some(x) = c.was.first_child() {
                    c.was.remove(&x);
                }
                c.was.append(&crate::mock::font(&lc, v, p.values.get("sample").map_or("", String::as_str)).sized(w * 0.8, h * 0.8));
            }
            let name = own.map(|t| t.name_in(crate::i18n::lang()).to_string()).or(value.map(|v| widgets::value_name(&v))).or(usual.map(|t| t.name_in(crate::i18n::lang()).to_string()));
            if let Some(n) = name {
                c.card.set_caption(&and(trf("rev.look_now", &[&n])));
            }
        }
    });
}

/// A removed package by name: the catalog app or the distribution's own app it belongs to, else
/// the package itself.
fn removed_name(ctx: &Ctx, pkg: &str) -> String {
    if let Some(a) = ctx.cat.apps.iter().find(|a| a.packages.pacman.iter().chain(&a.packages.aur).any(|p| p == pkg)) {
        return crate::i18n::app_name(a);
    }
    if let Some(p) = ctx.cat.preinstalled.iter().find(|p| p.packages.iter().any(|x| x == pkg)) {
        let n = p.name_in(crate::i18n::lang());
        return if n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) { n.to_string() } else { widgets::ltr(n) };
    }
    widgets::ltr(pkg)
}

/// Every app the plan removes, by name, once each, in plan order: "Konsole, Dolphin, …".
pub fn removed_names(ctx: &Ctx, plan: &Plan) -> String {
    let mut v: Vec<String> = vec![];
    for r in &plan.remove {
        let n = removed_name(ctx, &r.package);
        if !v.contains(&n) {
            v.push(n);
        }
    }
    if crate::i18n::is_arabic() {
        // right to left even when every name is Latin (the first one on the right)
        format!("\u{200f}{}", v.join("، "))
    } else {
        v.join(", ")
    }
}

/// Lines of text with a sign, under a heading.
fn lines(title: &str, desc: &str, rows: &[(String, String)], icon: &str, class: &str) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for (t, s) in rows {
        v.append(&line(icon, class, t, s));
    }
    changes::section(title, 0, desc, &v)
}

/// A sign and what it means, with a quieter line under it.
pub fn line(icon: &str, class: &str, text: &str, sub: &str) -> gtk::Box {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    h.add_css_class("know");
    if !icon.is_empty() {
        let i = gtk::Image::from_icon_name(icon);
        i.set_valign(gtk::Align::Start);
        if !class.is_empty() {
            i.add_css_class(class);
        }
        h.append(&i);
    }
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_hexpand(true);
    v.append(&label(text, &["know-t"]));
    if !sub.is_empty() {
        v.append(&label(sub, &["know-d"]));
    }
    h.append(&v);
    h
}

fn chips(title: &str, desc: &str, items: &[String], kind: &str) -> gtk::Box {
    changes::section(title, 0, desc, &widgets::chips(items, kind))
}

/// What the plan is, as text, folded.
fn as_text(plan: &Plan) -> gtk::Expander {
    let l = label(&plan.to_string(), &["mono", "plan-text"]);
    l.set_selectable(true);
    l.set_direction(gtk::TextDirection::Ltr);
    let e = gtk::Expander::new(Some(tr("rev.as_text")));
    e.set_child(Some(&l));
    e
}

/// The plan is empty: say so, and what the setup does then.
fn nothing(st: &Rc<Studio>, page: &crate::court::Areas, c: &gtk::Box, r: &gtk::Box, plan: &Plan) {
    widgets::clear(c);
    if st.mode.get() == Mode::Wizard {
        // (the page's own question is answered: nothing is to be done)
        if let Some(h) = c.parent().and_then(|p| p.first_child()).filter(|h| h.has_css_class("shelf-head")) {
            h.set_visible(false);
        }
        c.append(&super::title(tr("tr.empty"), tr("tr.empty_d")));
        r.append(&super::home::heading(tr("td.next")));
        super::done::know_next(st, r);
        page.put("r", r);
        st.set_next(tr("rev.finish"), "suggested");
        st.next_sensitive(true);
        let w = Rc::downgrade(st);
        st.on_next(move || {
            if let Some(st) = w.upgrade() {
                st.setup_over(true);
                st.set_mode(Mode::Center, "dashboard");
            }
        });
        return;
    }
    c.append(&super::title(tr("rev.empty"), &trf("rev.empty_d", &[&plan.apps_selected, &plan.apps_present, &plan.tweaks_ok.len()])));
    st.show_next(false);
}

/// The whole plan in one sentence, without its full stop. (That nothing goes stands under it in the
/// Center.)
fn sentence(ctx: &Ctx, plan: &Plan, setup: bool) -> String {
    use crate::i18n::trn;
    let mut v = vec![];
    if !plan.apps.is_empty() {
        v.push(trn("tr.apps", plan.apps.len(), &[]));
    }
    if !plan.defaults.is_empty() {
        v.push(trn("tr.jobs", plan.defaults.len(), &[]));
    }
    let look = plan.tweaks.iter().any(|t| is_look(ctx, &t.id));
    let n = plan.tweaks.iter().filter(|t| !is_look(ctx, &t.id)).count();
    if n > 0 {
        v.push(trn("tr.sets", n, &[]));
    }
    if look {
        v.push(tr("tr.look").to_string());
    }
    let gone = changes::removed(ctx, plan).len();
    if gone > 0 {
        v.push(trn("tr.gone", gone, &[]));
    } else if setup {
        v.push(tr("tr.no_remove").to_string());
    }
    v.join(if crate::i18n::is_arabic() { "، " } else { ", " })
}

/// Something in it only works after a restart, as far as the settings themselves say. (What the
/// update brings is known later: [`Update::restart`].)
fn restarts(ctx: &Ctx, plan: &Plan) -> bool {
    plan.tweaks.iter().filter_map(|t| ctx.tweak(&t.id)).any(|t| t.takes_effect() == TakesEffect::Restart)
}

/// The page has said everything and the press on its button is the answer; asked once more is only
/// what cannot be taken back with Undo: something goes, or the PC has to be restarted afterwards.
fn ask_first(ctx: &Ctx, plan: &Plan, restart: bool) -> Option<(String, String)> {
    let gone = changes::removed(ctx, plan).len();
    let names = removed_names(ctx, plan);
    let after = if restart { tr("ut.ask_restart_d") } else { "" };
    match (gone, restart) {
        (0, false) => None,
        (0, true) => Some((tr("ut.ask_restart").into(), after.into())),
        // (one is asked about by its name)
        (n, _) => Some((if n == 1 { trf("a7.ask", &[&names]) } else { crate::i18n::trn("ut.ask_gone", n, &[]) }, [if n == 1 { "" } else { &names }, tr("ut.ask_gone_d"), after].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n\n"))),
    }
}

/// What stands in the way on this PC, before it starts (the setup).
fn first(ctx: &Ctx, r: &gtk::Box, root: bool) {
    use crate::engine::Level;
    // (the helper and the drivers have their own words)
    let Some(pre) = ctx.pre.get() else { return };
    for p in pre.iter().filter(|p| p.level != Level::Ok && !matches!(p.key, "pre.helper" | "pre.gpu") && (root || p.key == "pre.internet")) {
        let (icon, class) = if p.level == Level::Fail { ("studio-status-problem-symbolic", "level-fail") } else { ("studio-status-attention-symbolic", "level-warn") };
        let hint = crate::i18n::try_tr(&format!("{}.hint", p.key)).unwrap_or_default();
        let l = line(icon, class, crate::i18n::try_tr(p.key).unwrap_or(p.key), hint);
        l.set_tooltip_text(Some(&p.detail).filter(|d| !d.is_empty()).map(|d| d.as_str()));
        r.append(&l);
    }
}

/// One thing of the plan, as it was asked for.
#[derive(Clone)]
enum Item {
    App(String),
    /// the packages of an app that would go
    Gone(Option<String>, Vec<String>),
    Default(String),
    /// a setting or a part of the look
    Set(String),
}

/// The profile without this; `None`: it comes with something else, and goes only with that.
/// `look`: the parts of the look in the plan, for a ready look that is taken apart.
fn without(p: &Profile, i: &Item, look: &[String]) -> Option<Profile> {
    let mut n = p.clone();
    match i {
        Item::App(id) => {
            n.apps.retain(|a| a != id);
            n.defaults.retain(|_, a| a != id);
            if !p.presets.is_empty() && !p.exclude.contains(id) {
                n.exclude.push(id.clone());
            }
        }
        Item::Gone(app, packages) => {
            n.remove.retain(|r| !packages.contains(r) && Some(r) != app.as_ref());
            if let Some(a) = app.as_ref().filter(|a| p.replace_defaults && !p.keep.contains(a)) {
                n.keep.push(a.clone());
            }
        }
        Item::Default(role) => {
            n.defaults.remove(role);
        }
        Item::Set(id) => {
            n.tweaks.retain(|t| t != id);
            if p.look.is_some() && look.contains(id) {
                n.look = None;
                for l in look.iter().filter(|l| *l != id && !p.tweaks.contains(l)) {
                    n.tweaks.push(l.clone());
                }
            }
        }
    }
    (n != *p).then_some(n)
}

/// A card's cross: the review once more, without it; what waits forgets it as well.
fn can_leave(st: &Rc<Studio>, card: &changes::Card, name: &str, i: Item, look: &[String]) {
    let Some(Pending::Profile { profile, setup, title, next }) = st.pending.borrow().clone() else { return };
    let Some(p) = without(&profile, &i, look) else { return };
    let w = Rc::downgrade(st);
    card.leave_out(name, move || {
        let Some(st) = w.upgrade() else { return };
        if setup {
            // (made anew from the answers)
            use crate::tour::Leave;
            st.answer(|t| match &i {
                Item::App(id) => t.leave(Leave::App(id)),
                Item::Gone(app, _) => t.leave(Leave::Gone(app.as_deref().unwrap_or_default())),
                Item::Default(role) => t.leave(Leave::Default(role)),
                Item::Set(id) => t.leave(Leave::Set(id)),
            });
            st.go("review");
            return;
        }
        {
            let mut w = st.waiting.borrow_mut();
            match &i {
                Item::App(id) => {
                    w.apps.remove(id);
                    w.defaults.retain(|_, a| a != id);
                }
                Item::Gone(app, packages) => {
                    w.out.retain(|_, (_, p)| !p.iter().any(|p| packages.contains(p)));
                    if let Some(a) = app {
                        w.remove.remove(a);
                        w.replace.remove(a);
                    }
                }
                Item::Default(role) => drop(w.defaults.remove(role)),
                Item::Set(id) => {
                    w.tweaks.remove(id);
                    w.look.retain(|_, l| l != id);
                }
            }
        }
        st.review_then(p.clone(), title.clone(), next.clone());
    });
}

/// The court: what goes first (nothing may leave unnoticed), then what comes, the default apps,
/// the settings and the look. Package names, files and services are under "Technical details".
/// Gives the place under what goes, for what goes with it.
fn what(st: &Rc<Studio>, ctx: &Rc<Ctx>, c: &gtk::Box, plan: &Plan) -> gtk::Box {
    let along = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
    let looks: Vec<String> = plan.tweaks.iter().filter(|tc| is_look(ctx, &tc.id)).map(|tc| tc.id.clone()).collect();
    let gone = changes::removed(ctx, plan);
    if !gone.is_empty() {
        let g = changes::grid();
        for r in &gone {
            // (chosen by hand in Apps, not by a profile)
            let own = {
                let w = st.waiting.borrow();
                r.app.as_ref().is_some_and(|a| w.remove.contains(a)) || w.out.values().any(|(_, p)| p.iter().any(|p| r.packages.contains(p)))
            };
            let card = changes::Card::new(changes::app_icon(ctx, r.app.as_deref(), &r.name, 40), &r.name, if own { tr("rev.why_you") } else { &r.why }, Mark::Remove);
            can_leave(st, &card, &r.name, Item::Gone(r.app.clone(), r.packages.clone()), &looks);
            g.put(&card.child);
        }
        let s = changes::section(tr("a6.r_remove"), gone.len(), tr("rev.remove_d"), &g);
        s.append(&along);
        c.append(&s);
    }
    if !plan.apps.is_empty() {
        let g = changes::grid();
        for a in &plan.apps {
            let name = ctx.cat.app(&a.id).map(crate::i18n::app_name).unwrap_or_else(|| a.name.clone());
            // an app the profile did not pick says which chosen setting needs it
            let cap = match &a.needed_by {
                Some(t) => trf("rev.app_needed", &[&tx(t)]),
                None => changes::app_caption(ctx, &a.id, &a.via),
            };
            let card = changes::Card::new(changes::app_icon(ctx, Some(&a.id), &name, 40), &name, &cap, Mark::None);
            card.child.set_tooltip_text(changes::app_tooltip(ctx, &a.id).as_deref());
            if a.needed_by.is_none() {
                can_leave(st, &card, &name, Item::App(a.id.clone()), &looks);
            }
            g.put(&card.child);
        }
        c.append(&changes::section(tr("a6.r_install"), plan.apps.len(), "", &g));
    }
    if !plan.defaults.is_empty() {
        let g = changes::grid();
        for d in &plan.defaults {
            let name = ctx.cat.app(&d.app).map(crate::i18n::app_name).unwrap_or_else(|| d.name.clone());
            let role = super::apps::role_name(ctx, &d.role);
            let kept: Vec<String> = d.kept.iter().map(tx).collect();
            let cap = if kept.is_empty() { role.to_string() } else { format!("{role} · {}", trf("rev.default_kept", &[&kept.join(sep)])) };
            let card = changes::Card::new(changes::app_icon(ctx, Some(&d.app), &name, 40), &name, &cap, Mark::None);
            can_leave(st, &card, &format!("{role}: {name}"), Item::Default(d.role.clone()), &looks);
            g.put(&card.child);
        }
        c.append(&changes::section(tr("a6.r_defaults"), plan.defaults.len(), "", &g));
    }
    let tweaks: Vec<_> = plan.tweaks.iter().filter(|tc| !is_look(ctx, &tc.id)).collect();
    if !tweaks.is_empty() {
        let few = tweaks.len() <= FEW;
        let (w, h) = size(tweaks.len());
        let g = changes::picture_grid(few);
        for tc in &tweaks {
            let card = changes::Card::pictured(&changes::tweak_picture(ctx, &tc.id).sized(w, h), &tweak_name(ctx, &tc.id, &tc.name), &changes::tweak_caption(ctx, &tc.id), if tc.root { Mark::Lock } else { Mark::None }, if few { 2 } else { 1 });
            if tc.root {
                card.child.set_tooltip_text(Some(tr("a6.r_lock")));
            }
            can_leave(st, &card, &tweak_name(ctx, &tc.id, &tc.name), Item::Set(tc.id.clone()), &looks);
            g.put(&card.child);
        }
        let hint = if tweaks.iter().any(|t| t.root) { tr("a6.r_settings_d") } else { "" };
        c.append(&changes::section(tr("a6.r_settings"), tweaks.len(), hint, &g));
    }
    let look = look_cards(ctx, plan);
    if !look.is_empty() {
        let g = changes::picture_grid(look.len() <= FEW);
        for c in &look {
            can_leave(st, &c.card, &ctx.tweak(&c.id).map(|t| t.name_in(crate::i18n::lang()).to_string()).unwrap_or_default(), Item::Set(c.id.clone()), &looks);
            g.put(&c.card.child);
        }
        c.append(&changes::section(tr("rev.look_t"), look.len(), "", &g));
        look_now(st, ctx, look);
    }
    along
}

/// What could not be checked, warnings, suggestions, what is already fine.
fn notes(ctx: &Ctx, c: &gtk::Box, plan: &Plan) {
    if !plan.warnings.is_empty() {
        let rows: Vec<(String, String)> = plan.warnings.iter().map(|w| (tx(w), String::new())).collect();
        c.append(&lines(tr("rev.warnings"), "", &rows, "studio-status-attention-symbolic", "level-warn"));
    }
    if !plan.unknown.is_empty() {
        let rows: Vec<(String, String)> = plan.unknown.iter().map(|(id, d)| (tx(d), tweak_name(ctx, id, id))).collect();
        c.append(&lines(tr("rev.unknown"), tr("rev.unknown_d"), &rows, "studio-help-circle-symbolic", "level-info"));
    }
    if !plan.suggestions.is_empty() {
        // a known suggestion in plain words; the command-level text stays in "as text" below
        let rows: Vec<(String, String)> = plan
            .suggestions
            .iter()
            .map(|w| match (w.key, w.arg_in(0, crate::i18n::lang())) {
                ("repo_now", Some(app)) => (trf("p6.repo_now", &[&app]), String::new()),
                _ => (tx(w), String::new()),
            })
            .collect();
        c.append(&lines(tr("rev.suggestions"), tr("rev.suggestions_d"), &rows, "studio-tip-symbolic", "level-info"));
    }
    if !plan.tweaks_ok.is_empty() || !plan.tweaks_skipped.is_empty() || !plan.tweaks_covered.is_empty() {
        let name = |id: &str| tweak_name(ctx, id, id);
        let mut items: Vec<String> = plan.tweaks_ok.iter().map(|id| name(id)).collect();
        items.extend(plan.tweaks_covered.iter().map(|(id, by)| trf("rev.covered", &[&name(id), &tx(by)])));
        items.extend(plan.tweaks_skipped.iter().map(|(id, why)| format!("{} ({}) — {}", name(id), tx(why), tr("rev.not_here"))));
        c.append(&chips(tr("rev.already"), tr("rev.already_d"), &items, "names"));
    }
}

/// The technical side, folded, for whoever wants to check it: packages, files, services.
fn technical(ctx: &Ctx, plan: &Plan) -> gtk::Expander {
    let tech = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if !plan.pacman.is_empty() {
        tech.append(&chips(&trf("rev.pacman", &[&plan.pacman.len()]), tr("rev.pacman_d"), &plan.pacman, "add"));
    }
    if !plan.flatpak.is_empty() {
        tech.append(&chips(&trf("rev.flatpak", &[&plan.flatpak.len()]), tr("rev.flatpak_d"), &plan.flatpak, "add"));
    }
    if !plan.aur.is_empty() {
        tech.append(&chips(&trf("rev.aur", &[&plan.aur.len()]), "", &plan.aur, "add"));
    }
    if !plan.remove.is_empty() {
        let pk: Vec<String> = plan.remove.iter().map(|r| r.package.clone()).collect();
        tech.append(&chips(&trf("rev.remove", &[&pk.len()]), "", &pk, "del"));
    }
    if !plan.webapps.is_empty() {
        let rows: Vec<(String, String)> = plan.webapps.iter().map(|(id, url)| (ctx.cat.app(id).map(crate::i18n::app_name).unwrap_or_else(|| id.clone()), widgets::ltr(url))).collect();
        tech.append(&lines(&trf("rev.web", &[&rows.len()]), tr("rev.web_d"), &rows, "", ""));
    }
    let mut set: Vec<(String, String)> = settings(ctx, plan).into_iter().map(|(name, ops)| (name, ops.join("\n"))).collect();
    if !plan.defaults.is_empty() {
        let l: Vec<String> = plan.defaults.iter().map(|d| tx(&d.action.text())).collect();
        set.push((tr("a6.r_defaults").to_string(), l.join("\n")));
    }
    if !set.is_empty() {
        tech.append(&lines(&trf("p6.tech_settings", &[&set.len()]), tr("p6.tech_settings_d"), &set, "", ""));
    }
    tech.append(&as_text(plan));
    let exp = gtk::Expander::new(Some(tr("a6.r_tech")));
    exp.add_css_class("chg-tech");
    exp.set_child(Some(&tech));
    exp
}

/// The full system update beside the plan: recommended and never in it by itself, as a row at the
/// bottom that can be ticked. Only where the plan cannot be done without it does it come along, and
/// then the row says why.
#[derive(Default)]
struct Update {
    /// why it has to come first this time
    why: RefCell<Option<Why>>,
    /// what it brings is only in use after a restart (as far as the last check knows)
    restart: Cell<bool>,
    /// told when it is added or left out
    changed: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl Update {
    /// The run starts with it.
    fn goes(&self, st: &Studio) -> bool {
        st.update_too.get() || self.why.borrow().is_some()
    }

    fn tell(&self) {
        let all = self.changed.borrow().clone();
        all.iter().for_each(|f| f());
    }
}

/// Why it is needed, in words.
fn why_words(ctx: &Ctx, w: &Why) -> String {
    match w {
        Why::Behind(_) => tr("rev.up_behind").into(),
        Why::Drivers => tr("rev.up_drivers").into(),
        Why::Old(v) => {
            let names: Vec<String> = v.iter().take(3).map(|n| removed_name(ctx, n)).collect();
            trf("rev.up_old", &[&names.join(if crate::i18n::is_arabic() { "، " } else { ", " })])
        }
    }
}

/// How much waits, as far as the last check knows; and what it needs afterwards.
fn waits(p: &andalus_core::updates::Pending) -> (Option<String>, andalus_core::updates::Need) {
    use andalus_core::updates::{Need, Source};
    if p.saved.asked == 0 || p.unread {
        return (None, Need::Nothing);
    }
    let n = p.count(Source::Repo);
    let need = p.list.iter().filter(|w| w.from == Source::Repo).map(|w| w.need).max().unwrap_or(Need::Nothing);
    let mut t = if n == 0 {
        tr("un.up_none").to_string()
    } else {
        let size = p.size.filter(|s| *s > 0).map(|s| format!(" ({})", trf("upd.size", &[&super::updates::amount(s)]))).unwrap_or_default();
        crate::i18n::trn("un.up_n", n, &[&size])
    };
    if let Some(k) = match need {
        Need::Restart => Some("un.up_restart"),
        Need::SignOut => Some("un.up_out"),
        Need::Nothing => None,
    } {
        t = format!("{t} {}", tr(k));
    }
    (Some(t), need)
}

/// Pictures: `ANDALUS_CENTER_FAKE_NEED=behind|old` (the update is needed this time).
fn made_up_need(plan: &Plan) -> Option<Option<Why>> {
    match std::env::var("ANDALUS_CENTER_FAKE_NEED").ok()?.as_str() {
        "behind" => Some(Some(Why::Behind(12))),
        "old" => Some(plan.pacman.first().map(|p| Why::Old(vec![p.clone()]))),
        _ => Some(None),
    }
}

/// The row for it, at the bottom of the page. Without an installation it is only there when
/// something waits.
fn update_row(st: &Rc<Studio>, ctx: &Rc<Ctx>, plan: &Plan, up: &Rc<Update>) -> gtk::Box {
    use andalus_core::instep;
    use crate::kit::{tick_row, Level, Row, Sign, Stand};
    let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let installs = instep::installs(plan);
    // (`known`: how much waits; `news`: what to read first)
    let show = {
        let (room, up, ctx) = (room.downgrade(), up.clone(), ctx.clone());
        Rc::new(move |st: &Rc<Studio>, known: &str, news: Option<&str>| {
            let Some(room) = room.upgrade() else { return };
            widgets::clear(&room);
            let why = up.why.borrow().clone();
            let (title, hint, row): (_, _, gtk::Widget) = match &why {
                Some(w) => {
                    let r = Row::new(Sign::Glyph("up"), tr("rev.up_first"), format!("{} {known}", why_words(&ctx, w)).trim());
                    r.state(tr("rev.up_needed"), Level::Info);
                    (tr("rev.up_head"), "", r.upcast())
                }
                None => {
                    let r = tick_row(Sign::Glyph("up"), tr("rev.up_t"), if known.is_empty() { tr("rev.up_d") } else { known }, if st.update_too.get() { Stand::Chosen } else { Stand::Off });
                    r.words(tr("rev.up_off"), tr("rev.up_on"), tr("rev.up_on"));
                    let (w, up) = (Rc::downgrade(st), up.clone());
                    r.on_choose(move |on| {
                        if let Some(st) = w.upgrade() {
                            st.update_too.set(on);
                            up.tell();
                        }
                    });
                    (tr("tiles.recommended"), tr("rev.up_hint"), r.row.clone().upcast())
                }
            };
            let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
            list.add_css_class("k-list");
            list.append(&row);
            if let Some(t) = news {
                list.append(&line("studio-status-attention-symbolic", "level-warn", &trf("ut.u_first", &[&t]), tr("un.up_news")));
            }
            room.append(&changes::section(title, 0, hint, &list));
        })
    };
    up.why.replace(made_up_need(plan).unwrap_or(plan.has_drivers().then_some(Why::Drivers)));
    if installs {
        show(st, "", None);
    }
    let (st, plan, up) = (st.clone(), plan.clone(), up.clone());
    let made_up = st.fake.is_some() || made_up_need(&plan).is_some();
    st.clone().spawn(async move {
        let p = engine::bg(super::updates::known).await;
        let (said, need) = waits(&p);
        up.restart.set(need == andalus_core::updates::Need::Restart);
        let some = p.count(andalus_core::updates::Source::Repo) > 0;
        if !installs && !some && !st.update_too.get() {
            return;
        }
        // (the news that names something on this PC is for this update as much as for one on its page)
        let (known, news) = (said.unwrap_or_default(), super::updates::first_to_read(&p));
        show(&st, &known, news.as_deref());
        up.tell();
        if made_up || !installs {
            return;
        }
        // what this PC knows is there at once; the servers are asked last
        let p2 = plan.clone();
        let mut why = engine::bg(move || instep::here(&p2)).await;
        if why.is_none() {
            let wanted = plan.pacman.clone();
            why = Some(engine::bg(move || instep::missing(&wanted)).await).filter(|v| !v.is_empty()).map(Why::Old);
        }
        if why.is_some() && why != *up.why.borrow() {
            up.why.replace(why);
            show(&st, &known, news.as_deref());
            up.tell();
        }
    });
    room
}

/// Does it install or remove packages of the system? (Then pacman has to be free.)
pub fn packages(p: &Plan) -> bool {
    !p.pacman.is_empty() || !p.aur.is_empty() || p.drivers || p.remove.iter().any(|r| !r.flatpak)
}

/// The room: what to know before it starts, the AUR choice, and Apply.
fn before(st: &Rc<Studio>, ctx: &Rc<Ctx>, r: &gtk::Box, plan: &Plan, up: &Rc<Update>) {
    r.append(&super::home::heading(tr("rev.before")));
    let root = plan.needs_root();
    if st.mode.get() == Mode::Wizard {
        first(ctx, r, root);
    }
    if packages(plan) {
        // (there only when something is in the way; asked again when the button is pressed)
        let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
        r.append(&room);
        st.spawn(async move {
            if let Some((t, d)) = super::unlock::line_for(engine::bg(super::unlock::now).await) {
                room.append(&line("studio-status-attention-symbolic", "level-warn", &t, &d));
            }
        });
    }
    if root && !ctx.helper {
        let msg = if st.fake.is_some() { tr("rev.no_helper_fake") } else { tr("rev.no_helper") };
        r.append(&line("studio-status-attention-symbolic", "level-warn", msg, ""));
    }
    // the Andalus Studio parts of the desktop are left out: say why, and where to get it
    if plan.tweaks_skipped.iter().any(|(_, why)| why.key == "cond_no_studio") {
        r.append(&line("studio-status-attention-symbolic", "level-warn", tr("desk.no_studio"), tr("desk.no_studio_d")));
    }
    // paru asks again (sudo, in its terminal) for the AUR builds
    let pw = line("studio-system-lock-screen-symbolic", "", "", "");
    let pw_text = pw.last_child().and_then(|v| v.first_child()).and_downcast::<gtk::Label>();
    let (twice, w, text, up2) = (plan.paru_asks_password(), Rc::downgrade(st), pw_text.map(|l| l.downgrade()), up.clone());
    let say: Rc<dyn Fn()> = Rc::new(move || {
        let (Some(st), Some(l)) = (w.upgrade(), text.as_ref().and_then(|l| l.upgrade())) else { return };
        l.set_label(if twice && !st.skip_aur.get() {
            tr("rev.know_pw_aur")
        } else if root || up2.goes(&st) {
            tr("rev.know_pw")
        } else {
            tr("rev.know_no_pw")
        });
    });
    say();
    up.changed.borrow_mut().push(say.clone());
    r.append(&pw);
    if !plan.tweaks.is_empty() || !plan.defaults.is_empty() {
        r.append(&line("studio-edit-undo-symbolic", "", tr("a6.c_body"), ""));
    }
    if !plan.aur.is_empty() {
        let term = crate::runner::terminal();
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        h.add_css_class("know-switch");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.append(&label(tr("rev.aur_switch"), &["need-title"]));
        v.append(&label(&match &term {
            Some(t) => trf("rev.aur_term", &[t]),
            None => tr("rev.aur_noterm").to_string(),
        }, &["know-d"]));
        h.append(&v);
        let sw = gtk::Switch::builder().valign(gtk::Align::Center).active(!st.skip_aur.get() && term.is_some()).sensitive(term.is_some()).build();
        sw.update_property(&[gtk::accessible::Property::Label(tr("rev.aur_switch"))]);
        if term.is_none() {
            st.skip_aur.set(true);
        }
        let w = Rc::downgrade(st);
        sw.connect_active_notify(move |s| {
            if let Some(st) = w.upgrade() {
                st.skip_aur.set(!s.is_active());
                say();
            }
        });
        h.append(&sw);
        r.append(&h);
        let l = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        l.add_css_class("bare-list");
        l.append(&crate::apply_view::aur_guide(&plan.aur, false));
        r.append(&l);
    }
    if let Some(b) = st.next_button() {
        r.append(&b);
    }
}

fn render(st: &Rc<Studio>, ctx: &Rc<Ctx>, page: &crate::court::Areas, head: &gtk::Box, c: &gtk::Box, r: &gtk::Box, plan: &Plan) {
    if plan.is_empty() {
        nothing(st, page, c, r, plan);
        if st.mode.get() == Mode::Wizard {
            return;
        }
        notes(ctx, c, plan);
        c.append(&as_text(plan));
        return;
    }
    if st.mode.get() == Mode::Wizard {
        c.append(&label(&trf("tr.said", &[&sentence(ctx, plan, true)]), &["review-said"]));
    } else if let Some(h) = head.first_child().and_downcast::<gtk::Label>() {
        // (what it comes to is the answer to "What will change?")
        h.set_label(&sentence(ctx, plan, false));
        if let (true, Some(l)) = (plan.remove.is_empty(), h.next_sibling().and_downcast::<gtk::Label>()) {
            l.set_label(&format!("{} · {}", tr("ut.none_gone"), l.label()));
        }
    }
    let place = what(st, ctx, c, plan);
    notes(ctx, c, plan);
    let up: Rc<Update> = Rc::default();
    // (without the helper nothing of the system can be done, the update neither)
    if ctx.helper || st.fake.is_some() {
        c.append(&update_row(st, ctx, plan, &up));
    }
    c.append(&technical(ctx, plan));
    let restart = restarts(ctx, plan);
    before(st, ctx, r, plan, &up);
    page.put("r", r);

    let gone = changes::removed(ctx, plan).len();
    // (the button says what it does, where something goes)
    st.set_next(&if gone > 0 { crate::i18n::trn("ut.go_gone", gone, &[]) } else { tr("rev.apply").to_string() }, "suggested");
    // like `andalus apply`: no system part without the installed helper (a simulation may run)
    let blocked = plan.needs_root() && !ctx.helper && st.fake.is_none();
    st.next_sensitive(!blocked);
    // what goes besides, under what goes and in the question; the button waits for it
    let besides: Rc<RefCell<String>> = Rc::default();
    let wants_pacman = packages(plan);
    let packages: Vec<String> = plan.remove.iter().filter(|r| !r.flatpak).map(|r| r.package.clone()).collect();
    if !packages.is_empty() {
        st.next_sensitive(false);
        let keep: Vec<String> = plan.pacman.iter().chain(&plan.aur).cloned().collect();
        let (w, place, ctx, besides) = (Rc::downgrade(st), place.downgrade(), ctx.clone(), besides.clone());
        st.spawn(async move {
            let said = crate::removal::in_review(&ctx, packages, keep, gone).await;
            let (Some(st), Some(place)) = (w.upgrade(), place.upgrade().filter(|p| p.root().is_some())) else { return };
            match said {
                Ok(v) => {
                    v.iter().for_each(|t| place.append(&line("studio-package-x-generic-symbolic", "", t, "")));
                    besides.replace(v.join("\n\n"));
                }
                Err(why) => place.append(&line("studio-status-attention-symbolic", "level-warn", &why, "")),
            }
            st.next_sensitive(!blocked);
        });
    }
    let (now, later) = (ask_first(ctx, plan, false), ask_first(ctx, plan, true));
    let w = Rc::downgrade(st);
    let up2 = up.clone();
    let confirm: Rc<dyn Fn()> = Rc::new(move || {
        let Some(st) = w.upgrade() else { return };
        // (what the page shows now is what is done)
        let update = up2.goes(&st);
        if let Some(p) = st.plan.borrow_mut().as_mut() {
            p.update = update;
        }
        let restart = restart || update && up2.restart.get();
        let go = |st: &Rc<Studio>| {
            st.apply.replace(None);
            st.go("apply");
        };
        let Some((title, text)) = (if restart { &later } else { &now }) else { return go(&st) };
        let more = besides.borrow();
        let text = if more.is_empty() { text.clone() } else { format!("{more}\n\n{text}") };
        let d = adw::AlertDialog::new(Some(title), Some(&text));
        d.add_response("cancel", tr("common.cancel"));
        d.add_response("apply", &if gone > 0 { crate::i18n::trn("ut.go_gone", gone, &[]) } else { tr("rev.apply").to_string() });
        d.set_response_appearance("apply", if gone > 0 { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
        d.set_default_response(Some(if gone > 0 { "cancel" } else { "apply" }));
        d.set_close_response("cancel");
        let w = Rc::downgrade(&st);
        d.connect_response(Some("apply"), move |_, _| {
            if let Some(st) = w.upgrade() {
                go(&st);
            }
        });
        d.present(Some(&st.host));
    });
    let (c, w) = (confirm.clone(), Rc::downgrade(st));
    st.on_next(move || {
        let Some(st) = w.upgrade() else { return };
        let c = c.clone();
        if wants_pacman || up.goes(&st) { super::unlock::when_free(&st, move |_| c()) } else { c() }
    });
    // screenshots: `ANDALUS_CENTER_SHOT_CONFIRM=1` opens the confirm dialog once the plan is shown
    if st.fake.is_some() && std::env::var_os("ANDALUS_CENTER_SHOT_CONFIRM").is_some() {
        gtk::glib::idle_add_local_once(move || confirm());
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    // whose plan it is, where the heading does not say it: a whole setup's
    let of = match (st.mode.get(), st.pending.borrow().as_ref()) {
        (Mode::Center, Some(Pending::Profile { title, .. })) if *st.center_return.borrow() == "profiles" => format!("{} · {}", trf("rev.for", &[&crate::config::display_name(title)]), tr("rev.sub")),
        _ => tr("rev.sub").to_string(),
    };
    let head = super::title(tr("rev.ask"), &of);
    let (page, c, r) = super::court_and_room(&head);
    // a plan from an earlier visit is never applied: only the one this page shows
    *st.plan.borrow_mut() = None;
    st.set_next(tr("rev.apply"), "suggested");
    st.next_sensitive(false);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&body);
    let page2 = page.clone();
    st.fill_when_ready(&body, move |st, ctx, body| {
        if st.mode.get() == Mode::Wizard {
            let p = crate::choices::profile(&st.waiting.borrow(), ctx);
            *st.pending.borrow_mut() = Some(Pending::Profile { profile: p, setup: true, title: tr("rev.setup").into(), next: None });
        }
        let pending = st.pending.borrow().clone();
        let Some(Pending::Profile { profile, .. }) = pending else {
            body.append(&label(tr("rev.nothing"), &["dim"]));
            return;
        };
        let spin = widgets::spinner_box(tr("rev.working"));
        body.append(&spin);
        let (st2, ctx2, body2, page2, r2, head) = (st.clone(), ctx.clone(), body.clone(), page2.clone(), r.clone(), head.clone());
        st.spawn(async move {
            if st2.mode.get() == Mode::Wizard {
                // (what stands in the way is said here)
                ctx2.preflight().await;
            }
            let r = engine::plan(&ctx2, profile).await;
            body2.remove(&spin);
            // the user may have left the page meanwhile
            if *st2.page.borrow() != "review" {
                return;
            }
            match r {
                Ok(plan) => {
                    render(&st2, &ctx2, &page2, &head, &body2, &r2, &plan);
                    *st2.plan.borrow_mut() = Some(plan);
                }
                Err(e) => {
                    body2.append(&label(&trf("rev.error", &[&e]), &["level-fail"]));
                }
            }
        });
    });
    page.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn one_thing_can_be_left_out() {
        let p = Profile { apps: v(&["vlc", "gimp"]), tweaks: v(&["a", "look-x"]), remove: v(&["konsole"]), defaults: [("video-player".to_string(), "vlc".to_string())].into(), ..Default::default() };
        let n = without(&p, &Item::App("vlc".into()), &[]).unwrap();
        assert_eq!((n.apps, n.defaults.len()), (v(&["gimp"]), 0));
        assert_eq!(without(&p, &Item::Set("look-x".into()), &v(&["look-x"])).unwrap().tweaks, v(&["a"]));
        assert_eq!(without(&p, &Item::Gone(Some("konsole".into()), v(&["konsole"])), &[]).unwrap().remove, v(&[]));
        assert_eq!(without(&p, &Item::Default("video-player".into()), &[]).unwrap().apps, p.apps);
        // what comes with something else has no cross
        assert!(without(&p, &Item::Set("part-of-a".into()), &[]).is_none());
        assert!(without(&p, &Item::App("other".into()), &[]).is_none());
    }

    #[test]
    fn a_ready_look_or_a_set_is_taken_apart() {
        let p = Profile { look: Some("nord".into()), presets: v(&["basics"]), replace_defaults: true, ..Default::default() };
        let n = without(&p, &Item::Set("l2".into()), &v(&["l1", "l2", "l3"])).unwrap();
        assert_eq!((n.look, n.tweaks), (None, v(&["l1", "l3"])));
        assert_eq!(without(&p, &Item::App("vlc".into()), &[]).unwrap().exclude, v(&["vlc"]));
        assert_eq!(without(&p, &Item::Gone(Some("dolphin".into()), v(&["dolphin"])), &[]).unwrap().keep, v(&["dolphin"]));
    }
}
