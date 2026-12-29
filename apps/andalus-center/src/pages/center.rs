//! Taking back: what an entry of the journal was, in words, and the question before an undo. (The
//! page with all of them is `history`.)
use super::did;
use crate::engine;
use crate::i18n::{tr, trf};
use crate::studio::{Pending, Studio};
use crate::widgets;
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::journal::Entry;
use andalus_core::told;
use std::rc::Rc;

pub(crate) fn kind_name(k: &str) -> &'static str {
    match k {
        "service" | "user_service" => tr("hist.k_service"),
        "file" | "user_file" => tr("hist.k_file"),
        "power_profile" => tr("hist.k_power"),
        "ufw" => tr("hist.k_firewall"),
        "kconfig" => tr("hist.k_kconfig"),
        "default_app" => tr("hist.k_default"),
        "group" => tr("hist.k_group"),
        "packages" => tr("hist.k_packages"),
        "task" => tr("hist.k_task"),
        "removed" | "removed_flatpak" => tr("hist.k_removed"),
        "drivers" => tr("hist.k_drivers"),
        "ufw_state" => tr("hist.k_firewall"),
        "gsettings" => tr("hist.k_gsettings"),
        "keyfile" => tr("hist.k_keyfile"),
        "theme" | "cursor" => tr("hist.k_theme"),
        "plymouth" => tr("hist.k_plymouth"),
        "webapp" => tr("hist.k_webapp"),
        "screens" => tr("dev.screens"),
        "kshortcut" => tr("in.k_langkeys"),
        "autostart" | "autostart_unit" => tr("page.startup"),
        _ => tr("hist.k_other"),
    }
}

/// A journal key in words: `kwinrc [Plugins] blurEnabled` (like the apply view), a file's
/// `path [section] key`, a theme's kind; the rest as journalled.
pub(crate) fn key_text(kind: &str, key: &str) -> String {
    let f: Vec<&str> = key.splitn(3, '|').collect();
    match (kind, f.as_slice()) {
        ("kconfig", [file, group, k]) => format!("{file} [{}] {k}", andalus_core::journal::groups_of(group).join("][")),
        ("keyfile", [path, "", k]) => format!("{path}: {k}"),
        ("keyfile", [path, sec, k]) => format!("{path} [{sec}] {k}"),
        ("gsettings", [schema, k]) => format!("{schema} {k}"),
        // (the set of screens as a hash, and their names)
        ("screens", [_, names]) => names.to_string(),
        ("kshortcut", [k]) => k.replace("Meta", "Win"),
        ("autostart" | "autostart_unit", [k]) => andalus_core::startup::short_name(k).to_string(),
        ("task", [t]) => {
            let id = t.strip_suffix(".sh").unwrap_or(t);
            let lang = if crate::i18n::is_arabic() { andalus_core::l10n::Lang::Ar } else { andalus_core::l10n::Lang::En };
            andalus_core::tweaks::task_info(id).map_or(t.to_string(), |i| andalus_core::l10n::field(lang, "task", id, "name", &i.name).to_string())
        }
        _ => key.to_string(),
    }
}

/// What Undo puts back, in words (files: their copy from before, or removed; keys: the old value
/// or "unset").
pub(crate) fn undo_to(kind: &str, before: Option<&str>) -> String {
    match (kind, before) {
        ("file" | "user_file", Some(_)) => tr("hist.u_restore").to_string(),
        ("file" | "user_file", None) => tr("hist.u_remove").to_string(),
        ("screens", Some(v)) => super::screens::words(v),
        ("autostart" | "autostart_unit", _) => tr("su.before").to_string(),
        ("task", _) => tr("hist.u_task").to_string(),
        ("kshortcut", b) => tr(if b.is_some() { "in.on" } else { "in.off" }).to_string(),
        (_, Some(v)) => widgets::ltr(&short(v)),
        (_, None) => tr("hist.u_unset").to_string(),
    }
}

/// A journalled value for one line of the undo dialog: the first line, at most 60 characters.
pub(super) fn short(v: &str) -> String {
    let first = v.lines().next().unwrap_or("");
    let mut out: String = first.chars().take(60).collect();
    if out.len() < first.len() || v.lines().nth(1).is_some() {
        out.push('…');
    }
    out
}

/// An undo to ask about.
pub(crate) struct Asked {
    run: String,
    /// only this setting: its id and name
    one: Option<(String, String)>,
    undo: apply::Undo,
    /// what goes back, by the names people know
    names: Vec<String>,
    /// what was changed since and stays, by name
    stays: Vec<String>,
    /// only settings, and no password: they go back at once, without a page of their own
    now: Vec<String>,
}

/// These say more by where they go back to than by a name.
fn by_value(kind: &str) -> bool {
    matches!(kind, "screens" | "autostart" | "autostart_unit" | "kshortcut")
}

fn named(names: &did::Names, of: &[Entry]) -> Vec<String> {
    // (an undo goes backwards; here they stand as on the page)
    let plain: Vec<_> = of.iter().rev().filter(|e| !by_value(&e.kind)).cloned().collect();
    // (no run of that name: the names come from the entries that go back, not from all of the run)
    if plain.is_empty() { vec![] } else { names.of("", &plain).into_iter().map(|t| t.name).collect() }
}

/// Only `id` out of `run`, or why not. Not on the UI thread.
pub(crate) fn one_undo(run: &str, id: &str) -> Result<Asked, String> {
    let names = did::Names::read();
    let undo = andalus_core::part::plan_undo(run, id).map_err(|r| did::why(&r, &names))?;
    Ok(Asked { run: run.into(), one: Some((id.into(), names.setting(id, id))), names: named(&names, &undo.user), stays: named(&names, &undo.changed), now: vec![], undo })
}

/// Take a run back. One setting that needs no password goes back at once, without a question and
/// with an Undo in the message; everything else is asked about first.
pub(crate) fn confirm_undo(st: &Rc<Studio>, run: String) {
    undo_then(st, run, |_| ());
}

/// The same; `known` hears, as soon as the run was read, whether it goes back at once (true) or is
/// asked about: the button that was pressed shows until then that it was.
pub(crate) fn undo_then(st: &Rc<Studio>, run: String, known: impl FnOnce(bool) + 'static) {
    let st2 = st.clone();
    st.spawn(async move {
        let u = engine::bg(move || {
            let undo = apply::plan_undo(&run);
            let names = did::Names::read();
            let entries = told::entries(&apply::read_journal(), &run);
            let did = names.of(&run, &entries);
            let now: Vec<String> = did.iter().filter_map(|t| t.setting()).map(String::from).collect();
            let now = if now.len() == did.len() && super::history::simple(&undo) { now } else { vec![] };
            Asked { now, names: named(&names, &undo.user), stays: named(&names, &undo.changed), undo, run, one: None }
        })
        .await;
        if u.now.len() == 1 {
            crate::now::undo_run(&st2, &u.run, &u.now);
            known(true);
        } else {
            known(false);
            ask_undo(&st2, u);
        }
    });
}

pub(crate) fn ask_undo(st: &Rc<Studio>, asked: Asked) {
    let Asked { run, one, undo: u, names, stays, now } = asked;
    // one paragraph per line, each in the UI's direction: in Arabic a line starts with a
    // right-to-left mark (else a line whose first letter is Latin turns left to right), the
    // arrow points the reading way and keys / values are isolated left-to-right fragments
    let (start, arrow) = if crate::i18n::is_arabic() { ("\u{200f}• ", "←") } else { ("• ", "→") };
    let mut lines: Vec<String> = u.job.ops.iter().map(|o| format!("{start}{}", crate::i18n::tx(&o.text()))).collect();
    // (the only thing in it: the question itself names it)
    let single = names.len() == 1 && u.job.ops.is_empty() && !u.user.iter().any(|e| by_value(&e.kind));
    if one.is_none() && !names.is_empty() && !single {
        lines.insert(0, widgets::rtl(&trf("ut.back_to", &[&names.join(tr("dash7.sep"))])));
    }
    lines.extend(u.user.iter().filter(|e| by_value(&e.kind)).map(|e| format!("{start}{} {} {arrow} {}", kind_name(&e.kind), widgets::ltr(&key_text(&e.kind, &e.key)), undo_to(&e.kind, e.before.as_deref()))));
    let nothing = u.job.ops.is_empty() && u.user.is_empty();
    let mut body = if nothing { tr("hist.undo_nothing").to_string() } else { lines.join("\n") };
    if !stays.is_empty() {
        body.push_str(&format!("\n\n{}", widgets::rtl(&trf("ut.stay_since", &[&stays.join(tr("dash7.sep"))]))));
    }
    let not: Vec<_> = u.not_undone.iter().filter(|n| stays.is_empty() || n.key != "undo_changed").collect();
    if !not.is_empty() {
        let dot = if crate::i18n::is_arabic() { "\u{200f}· " } else { "· " };
        body.push_str(&format!("\n\n{}\n{}", tr("hist.undo_stays"), not.iter().map(|n| format!("{dot}{}", crate::i18n::tx(n))).collect::<Vec<_>>().join("\n")));
    }
    if !u.job.ops.is_empty() {
        body.push_str(&format!("\n\n{}", tr("rev.confirm_pw")));
    }
    let title = match &one {
        Some((_, name)) => {
            body.push_str(&format!("\n\n{}", tr("fx.undo_one_d")));
            trf("fx.undo_one", &[name])
        }
        None if single => trf("ut.undo_q", &[&names[0]]),
        None => trf("hist.undo_title", &[&widgets::date_in(&run)]),
    };
    let d = adw::AlertDialog::new(Some(&title), Some(body.trim_start()));
    d.add_response("cancel", tr("common.cancel"));
    if !nothing {
        d.add_response("undo", tr("hist.undo"));
        d.set_response_appearance("undo", adw::ResponseAppearance::Destructive);
    }
    d.set_close_response("cancel");
    let screens = match (u.job.ops.is_empty(), u.user.as_slice()) {
        (true, [e]) if e.kind == "screens" => e.before.as_deref().and_then(|b| andalus_core::screens::Setup::parse(b).ok()),
        _ => None,
    };
    let w = Rc::downgrade(st);
    d.connect_response(None, move |_, resp| {
        if resp != "undo" {
            return;
        }
        if let Some(st) = w.upgrade() {
            // (the screens go back with the question on them, like every change of theirs)
            if let Some(to) = &screens {
                let run = run.clone();
                super::screens_ask::run(&st, super::screens_ask::Job { after: to.clone(), undoes: Some(run), game: None }, |st| st.go("history"));
                return;
            }
            if !now.is_empty() {
                return crate::now::undo_run(&st, &run, &now);
            }
            *st.pending.borrow_mut() = Some(Pending::Undo { run: run.clone(), one: one.as_ref().map(|o| o.0.clone()) });
            st.apply.replace(None);
            st.result.replace(None);
            st.go("apply");
        }
    });
    d.present(Some(&st.host));
}
