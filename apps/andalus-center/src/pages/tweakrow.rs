//! A tweak as a row of the setup wizard: name, description, state, risk badges and a switch. (The
//! control center shows them as cards: pages/tweaks.rs.)
use crate::engine::{Ctx, Level, TState};
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::tweaks::Tweak;
use std::rc::Rc;

/// The state of a tweak in words; nothing when it simply is not applied yet (the switch or the
/// Apply button says that).
pub fn state_label(s: &TState) -> Option<gtk::Label> {
    match s {
        TState::Applied => Some(widgets::status(tr("tw.applied"), Level::Ok)),
        TState::Needed(_) => None,
        TState::Unknown(_) => Some(widgets::status(tr("tw.unknown"), Level::Info)),
        TState::NotApplicable(p) => Some(widgets::status(&trf("tw.needs", &[&widgets::ltr(&p.join(", "))]), Level::Info)),
        TState::Unavailable(_) => Some(widgets::status(tr("tw.unavailable"), Level::Info)),
    }
}

/// All there is to know about a tweak: the whole description, what it changes (every risk in
/// words), what the check found and the notes.
pub fn about(ctx: &Ctx, t: &Tweak) -> gtk::Box {
    let lang = crate::i18n::lang();
    let s = ctx.state(&t.id);
    let d = gtk::Box::new(gtk::Orientation::Vertical, 6);
    d.add_css_class("tw-details");
    if let Some(why) = matches!(s, TState::Unavailable(_)).then(|| unavailable_reason(ctx, t)).flatten() {
        d.append(&label(&why, &["tw-details-head"]));
    }
    d.append(&label(t.description_in(lang), &["tw-details-text"]));
    if !t.risk.is_empty() {
        let w = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        w.append(&label(tr("tw6.what"), &["tw-details-head"]));
        w.append(&widgets::risk_line(&t.risk));
        d.append(&w);
    }
    let found: Vec<String> = match &s {
        TState::Needed(v) | TState::Unknown(v) | TState::Unavailable(v) => v.iter().map(crate::i18n::tx).collect(),
        _ => vec![],
    };
    let notes = t.notes_in(lang);
    use andalus_core::tweaks::TakesEffect;
    let when = match t.takes_effect() {
        TakesEffect::Now => None,
        TakesEffect::Reopen => Some(tr("tw.when_reopen")),
        TakesEffect::Login => Some(tr("tw.when_login")),
        TakesEffect::Restart => Some(tr("tw.when_restart")),
    };
    if !found.is_empty() || !notes.is_empty() || when.is_some() {
        d.append(&label(tr("tw6.notes"), &["tw-details-head"]));
        for x in when.into_iter().chain(found.iter().map(String::as_str)).chain((!notes.is_empty()).then_some(notes)) {
            d.append(&label(x, &["tw-details-text"]));
        }
    }
    d
}

/// "Details": a small button and what it opens below the row.
fn details(ctx: &Ctx, t: &Tweak) -> (gtk::Button, gtk::Revealer) {
    let b = gtk::Button::new();
    b.add_css_class("flat");
    b.add_css_class("tw-more");
    b.set_valign(gtk::Align::Center);
    let bl = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let bt = label(tr("tw6.details"), &[]);
    let arrow = gtk::Image::from_icon_name("pan-down-symbolic");
    arrow.set_pixel_size(12);
    bl.append(&bt);
    bl.append(&arrow);
    b.set_child(Some(&bl));
    let rev = gtk::Revealer::new();
    rev.set_transition_type(gtk::RevealerTransitionType::SlideDown);
    let d = about(ctx, t);
    d.set_margin_top(8);
    rev.set_child(Some(&d));
    b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("tw6.details"), t.name_in(crate::i18n::lang())))]);
    let (r2, bt2, a2) = (rev.clone(), bt.clone(), arrow.clone());
    b.connect_clicked(move |_| {
        let open = !r2.reveals_child();
        r2.set_reveal_child(open);
        bt2.set_label(if open { tr("tw6.less") } else { tr("tw6.details") });
        a2.set_icon_name(Some(if open { "pan-up-symbolic" } else { "pan-down-symbolic" }));
    });
    (b, rev)
}

/// Why a tweak is unavailable here, in the UI language: the first of its conditions that fails.
fn unavailable_reason(ctx: &Ctx, t: &Tweak) -> Option<String> {
    t.only_if
        .iter()
        .find(|c| andalus_core::tweaks::condition(c, &ctx.sys).is_err())
        .and_then(|c| crate::i18n::try_tr(&format!("cond.{c}")))
        .map(str::to_string)
}

/// A row whose tweak a bundle in the same list already does: while the bundle is on, the row
/// shows "included" (switch on, insensitive, a note) instead of being extra work.
struct Included {
    id: String,
    bundle: String,
    applied: bool,
    row: gtk::ListBoxRow,
    sw: gtk::Switch,
    note: gtk::Label,
}

/// Moves the rows a bundle includes: (bundle id, bundle on).
type SyncFn = Rc<dyn Fn(&str, bool)>;

/// A boxed list of tweak rows. `on_change` runs after a switch changed the choices.
pub fn list(st: &Rc<Studio>, ctx: &Rc<Ctx>, tweaks: &[&Tweak], on_change: Rc<dyn Fn()>) -> gtk::ListBox {
    let lb = widgets::boxed_list();
    let mut switches: Vec<(gtk::ListBoxRow, gtk::Switch)> = vec![];
    let mut bundles: Vec<(String, gtk::Switch)> = vec![];
    let mut included: Vec<Included> = vec![];
    // set while a bundle switch moves the rows it includes: not a choice of the user
    let syncing = Rc::new(std::cell::Cell::new(false));
    for t in tweaks {
        let state = ctx.state(&t.id);
        let row = gtk::ListBoxRow::new();
        row.add_css_class("tw-row");
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        h.set_margin_top(12);
        h.set_margin_bottom(12);
        h.set_margin_start(12);
        h.set_margin_end(14);
        // a picture of what it gives (or its icon), the name, one short line; the rest in Details
        h.append(&crate::visual::thumb(t));
        let v = gtk::Box::new(gtk::Orientation::Vertical, 3);
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        let lang = crate::i18n::lang();
        let name = t.name_in(lang);
        v.append(&label(&name, &["tw-title"]));
        v.append(&label(&crate::visual::short(t), &["tw-short"]));
        let meta = adw::WrapBox::new();
        meta.set_child_spacing(10);
        meta.set_line_spacing(4);
        meta.set_margin_top(3);
        // one meta line: the status pill first, then "Recommended", then the neutral facts
        // "not available here" + the reason below, when the tweak's own condition says why
        let reason = if matches!(state, TState::Unavailable(_)) { unavailable_reason(ctx, t) } else { None };
        if reason.is_some() {
            meta.append(&widgets::status(tr("tw.unavailable_here"), Level::Info));
        } else if let Some(l) = state_label(&state) {
            meta.append(&l);
        }
        if let Some(f) = crate::visual::facts(t) {
            meta.append(&f);
        }
        let (more, more_rev) = details(ctx, t);
        meta.append(&more);
        v.append(&meta);
        if let Some(why) = &reason {
            v.append(&label(why, &["dim", "caption"]));
        }
        let bundle = ctx.included_in(&t.id).filter(|b| tweaks.iter().any(|x| x.id == b.id));
        let note = label(&trf("tw.included", &[&bundle.map(|b| b.name_in(lang)).unwrap_or_default()]), &["dim", "caption"]);
        note.set_visible(false);
        v.append(&note);
        v.append(&more_rev);
        h.append(&v);
        let applied = state == TState::Applied;
        // nothing to switch on: done already, or this hardware cannot do it
        let fixed = applied || matches!(state, TState::Unavailable(_));
        let sw = gtk::Switch::new();
        sw.set_valign(gtk::Align::Center);
        sw.set_active(applied || (!fixed && st.ch.borrow().tweaks.contains(&t.id)));
        sw.set_sensitive(!fixed);
        sw.update_property(&[gtk::accessible::Property::Label(&name)]);
        let id = t.id.clone();
        let w = Rc::downgrade(st);
        let cb = on_change.clone();
        let sy = syncing.clone();
        sw.connect_active_notify(move |s| {
            if sy.get() {
                return;
            }
            if let Some(st) = w.upgrade() {
                st.ch.borrow_mut().set_tweak(&id, s.is_active());
                cb();
            }
        });
        if fixed {
            // done already (or impossible here): no switch that looks "off" — a check for
            // applied, nothing when it cannot be done (the meta line says why)
            sw.set_visible(false);
            if applied {
                let ok = gtk::Image::from_icon_name("studio-object-select-symbolic");
                ok.add_css_class("tw-applied-check");
                ok.set_valign(gtk::Align::Center);
                ok.set_tooltip_text(Some(tr("p6.applied_tip")));
                h.append(&ok);
            }
        }
        h.append(&sw);
        row.set_activatable(!fixed);
        if tweaks.iter().any(|x| ctx.included_in(&x.id).is_some_and(|b| b.id == t.id)) {
            bundles.push((t.id.clone(), sw.clone()));
        }
        if let Some(b) = bundle {
            included.push(Included { id: t.id.clone(), bundle: b.id.clone(), applied: fixed, row: row.clone(), sw: sw.clone(), note: note.clone() });
        }
        switches.push((row.clone(), sw));
        row.set_child(Some(&h));
        lb.append(&row);
    }
    lb.connect_row_activated(move |_, row| {
        if let Some((_, sw)) = switches.iter().find(|(r, _)| r == row) {
            if sw.is_sensitive() {
                sw.set_active(!sw.is_active());
            }
        }
    });
    // a bundle that is on shows the single steps it already contains as included
    let included = Rc::new(included);
    let sync: SyncFn = {
        let included = included.clone();
        let syncing = syncing.clone();
        let w = Rc::downgrade(st);
        Rc::new(move |bundle: &str, on: bool| {
            let Some(st) = w.upgrade() else { return };
            syncing.set(true);
            for r in included.iter().filter(|r| r.bundle == bundle && !r.applied) {
                r.sw.set_active(on || st.ch.borrow().tweaks.contains(&r.id));
                r.sw.set_sensitive(!on);
                r.row.set_activatable(!on);
                r.note.set_visible(on);
            }
            syncing.set(false);
        })
    };
    for (id, sw) in &bundles {
        sync(id, sw.is_active());
        let (id, sync) = (id.clone(), sync.clone());
        sw.connect_active_notify(move |s| sync(&id, s.is_active()));
    }
    lb
}

/// The order of the sections wherever tweaks are grouped by category (the System page, the
/// control center's Tweaks page); categories not listed follow in the order of the data.
pub const CATEGORY_ORDER: &[&str] = &["performance", "security", "devices", "maintenance", "drivers", "gaming", "browser", "desktop", "apps"];

/// A section's title and one-line subtitle: `tsec.<id>` / `tsec.<id>.d`, else the category name.
pub fn section_text(c: &str) -> (String, String) {
    let title = crate::i18n::try_tr(&format!("tsec.{c}")).or_else(|| crate::i18n::try_tr(&format!("tcat.{c}"))).map(str::to_string).unwrap_or_else(|| c.to_string());
    let desc = crate::i18n::try_tr(&format!("tsec.{c}.d")).unwrap_or("").to_string();
    (title, desc)
}

/// Categories of `tweaks` in section order.
pub fn categories<'a>(tweaks: &[&'a Tweak]) -> Vec<&'a str> {
    let mut cats: Vec<&str> = vec![];
    for t in tweaks {
        if !cats.contains(&t.category.as_str()) {
            cats.push(&t.category);
        }
    }
    cats.sort_by_key(|c| CATEGORY_ORDER.iter().position(|o| o == c).unwrap_or(CATEGORY_ORDER.len()));
    cats
}
