//! A tweak as a row: name, description, state, risk badges, and a switch (wizard) or an Apply
//! button (control center).
use crate::engine::{Ctx, Level, TState};
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::profile::Profile;
use andalus_core::tweaks::Tweak;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RowMode {
    /// a switch bound to the wizard's choices
    Choose,
    /// an Apply button that opens the Review page for this one tweak
    Apply,
}

/// The state of a tweak in words; nothing when it simply is not applied yet (the switch or the
/// Apply button says that).
pub fn state_label(s: &TState) -> Option<gtk::Label> {
    match s {
        TState::Applied => Some(widgets::status(tr("tw.applied"), Level::Ok)),
        TState::Needed(_) => None,
        TState::Unknown(_) => Some(widgets::status(tr("tw.unknown"), Level::Warn)),
        TState::NotApplicable(p) => Some(widgets::status(&trf("tw.needs", &[&widgets::ltr(&p.join(", "))]), Level::Info)),
        TState::Unavailable(_) => Some(widgets::status(tr("tw.unavailable"), Level::Info)),
    }
}

fn tooltip(s: &TState) -> Option<String> {
    match s {
        TState::Needed(v) | TState::Unknown(v) | TState::Unavailable(v) if !v.is_empty() => Some(v.iter().map(crate::i18n::tx).collect::<Vec<_>>().join("\n")),
        _ => None,
    }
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
pub fn list(st: &Rc<Studio>, ctx: &Rc<Ctx>, tweaks: &[&Tweak], mode: RowMode, on_change: Rc<dyn Fn()>) -> gtk::ListBox {
    let lb = widgets::boxed_list();
    let mut switches: Vec<(gtk::ListBoxRow, gtk::Switch)> = vec![];
    let mut bundles: Vec<(String, gtk::Switch)> = vec![];
    let mut included: Vec<Included> = vec![];
    // set while a bundle switch moves the rows it includes: not a choice of the user
    let syncing = Rc::new(std::cell::Cell::new(false));
    for t in tweaks {
        let state = ctx.state(&t.id);
        let row = gtk::ListBoxRow::new();
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        h.set_margin_top(12);
        h.set_margin_bottom(12);
        h.set_margin_start(14);
        h.set_margin_end(14);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 3);
        v.set_hexpand(true);
        let lang = crate::i18n::lang();
        let name = t.name_in(lang);
        let title = label(&name, &["tweak-title"]);
        v.append(&title);
        v.append(&label(t.description_in(lang), &["tweak-desc"]));
        let meta = adw::WrapBox::new();
        meta.set_child_spacing(10);
        meta.set_line_spacing(4);
        meta.set_margin_top(2);
        if let Some(l) = state_label(&state) {
            meta.append(&l);
        }
        if !t.risk.is_empty() {
            meta.append(&widgets::risk_line(&t.risk));
        }
        v.append(&meta);
        let bundle = if mode == RowMode::Choose { ctx.included_in(&t.id).filter(|b| tweaks.iter().any(|x| x.id == b.id)) } else { None };
        let note = label(&trf("tw.included", &[&bundle.map(|b| b.name_in(lang)).unwrap_or_default()]), &["dim", "caption"]);
        note.set_visible(false);
        v.append(&note);
        h.append(&v);
        if let Some(tip) = tooltip(&state) {
            row.set_tooltip_text(Some(&tip));
        }
        let applied = state == TState::Applied;
        // nothing to switch on: done already, or this hardware cannot do it
        let fixed = applied || matches!(state, TState::Unavailable(_));
        match mode {
            RowMode::Choose => {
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
                h.append(&sw);
                row.set_activatable(!fixed);
                if tweaks.iter().any(|x| ctx.included_in(&x.id).is_some_and(|b| b.id == t.id)) {
                    bundles.push((t.id.clone(), sw.clone()));
                }
                if let Some(b) = bundle {
                    included.push(Included { id: t.id.clone(), bundle: b.id.clone(), applied: fixed, row: row.clone(), sw: sw.clone(), note: note.clone() });
                }
                switches.push((row.clone(), sw));
            }
            RowMode::Apply => {
                if !applied {
                    let b = widgets::row_button(tr("tw.apply"));
                    let id = t.id.clone();
                    let en_name = t.name.clone();
                    let name = name.clone();
                    let w = Rc::downgrade(st);
                    b.connect_clicked(move |_| {
                        if let Some(st) = w.upgrade() {
                            // the profile keeps the English name (it names the snapshot)
                            let p = Profile { name: en_name.clone(), tweaks: vec![id.clone()], ..Default::default() };
                            st.review(p, name.clone());
                        }
                    });
                    h.append(&b);
                }
                row.set_activatable(false);
            }
        }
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

/// Tweaks grouped by category, one boxed list each.
pub fn grouped(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box, tweaks: &[&Tweak], mode: RowMode, on_change: Rc<dyn Fn()>) {
    let mut cats: Vec<&str> = vec![];
    for t in tweaks {
        if !cats.contains(&t.category.as_str()) {
            cats.push(&t.category);
        }
    }
    for c in cats {
        let ts: Vec<&Tweak> = tweaks.iter().copied().filter(|t| t.category == c).collect();
        let name = crate::i18n::try_tr(&format!("tcat.{c}")).map(str::to_string).unwrap_or_else(|| c.to_string());
        let g = widgets::group(&name, "");
        g.add(&list(st, ctx, &ts, mode, on_change.clone()));
        body.append(&g);
    }
}
