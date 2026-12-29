//! What there is to know about a setting, in words (the windows of pages/tweaks.rs).
use crate::engine::{Ctx, TState};
use crate::i18n::tr;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::tweaks::Tweak;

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

/// Why a tweak is unavailable here, in the UI language: the first of its conditions that fails.
pub fn unavailable_reason(ctx: &Ctx, t: &Tweak) -> Option<String> {
    t.only_if
        .iter()
        .find(|c| andalus_core::tweaks::condition(c, &ctx.sys).is_err())
        .and_then(|c| crate::i18n::try_tr(&format!("cond.{c}")))
        .map(str::to_string)
}

/// A section's title and one-line subtitle: `tsec.<id>` / `tsec.<id>.d`, else the category name.
pub fn section_text(c: &str) -> (String, String) {
    let title = crate::i18n::try_tr(&format!("tsec.{c}")).or_else(|| crate::i18n::try_tr(&format!("tcat.{c}"))).map(str::to_string).unwrap_or_else(|| c.to_string());
    let desc = crate::i18n::try_tr(&format!("tsec.{c}.d")).unwrap_or("").to_string();
    (title, desc)
}
