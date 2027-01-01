//! The tools of data/troubleshoot as the app runs them: which fit this PC, a check, the question before
//! a fix that takes something away or installs, and the fix itself, as the person or through the root
//! helper. The page that shows them is help.rs, one trouble step by step visit.rs; Storage has one of
//! them as rows of its own.
use crate::engine;
use crate::i18n::{is_arabic, lang, tr, trf};
use crate::studio::Studio;
use gtk::glib;
use crate::widgets;
use adw::prelude::*;
use andalus_core::job::{Event, Job, RootOp};
use andalus_core::trouble::{self, Kind, Level as TLevel, Manifest, Report};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// The styles of this page and of Game launch options (kept out of style.css).
pub fn load_css() {
    crate::theme::sheet(include_str!("../trouble.css"), 13);
    crate::theme::sheet(include_str!("../help7.css"), 16);
}

/// A manifest text in the UI's language; an Arabic one that starts with a Latin word keeps
/// its paragraph right to left.
pub(super) fn lt(l: &trouble::L) -> String {
    let s = l.get(lang()).to_string();
    if is_arabic() {
        andalus_core::l10n::rtl_start(s)
    } else {
        s
    }
}

/// A finding in words: the arguments (names, paths, sizes) stay left to right in Arabic.
pub(super) fn msg(m: &Manifest, key: &str, args: &[String]) -> String {
    // (a script says a time in figures; here it is told as people say it)
    let told = |a: &String| moment(a).map_or_else(|| widgets::ltr(a), |t| widgets::date_in(&t));
    let args: Vec<String> = args.iter().map(told).collect();
    let s = m.text(key, &args, lang());
    if is_arabic() {
        andalus_core::l10n::rtl_start(s)
    } else {
        s
    }
}

/// "2026-12-27 23:10" (local time) in Unix seconds.
fn moment(a: &str) -> Option<String> {
    let (day, time) = a.split_once(' ')?;
    if day.len() != 10 || time.len() != 5 {
        return None;
    }
    let zone = glib::TimeZone::local();
    Some(glib::DateTime::from_iso8601(&format!("{day}T{time}:00"), Some(&zone)).ok()?.to_unix().to_string())
}

pub(super) fn level(l: TLevel) -> engine::Level {
    match l {
        TLevel::Ok | TLevel::Done => engine::Level::Ok,
        TLevel::Info => engine::Level::Info,
        TLevel::Warn => engine::Level::Warn,
        TLevel::Fail => engine::Level::Fail,
    }
}

/// Screenshots and tests: ANDALUS_CENTER_TS_FAKE=<dir> runs no script. Every tool fits, a
/// check prints `<dir>/<tool>.txt` (the scripts' protocol; missing = nothing found), a fix
/// prints `<dir>/<tool>.<action>.txt`; ANDALUS_CENTER_TS_FAKE_SLOW=<ms> makes each run take that
/// long (the running state).
fn fake() -> Option<std::path::PathBuf> {
    std::env::var_os("ANDALUS_CENTER_TS_FAKE").filter(|v| !v.is_empty()).map(Into::into)
}

/// No script is run: samples stand in for them.
pub(super) fn faked() -> bool {
    fake().is_some()
}

fn fake_run(dir: &std::path::Path, tool: &str, arg: &str) -> Result<(i32, Report), String> {
    if let Some(ms) = std::env::var("ANDALUS_CENTER_TS_FAKE_SLOW").ok().and_then(|v| v.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    let f = if arg == "check" { format!("{tool}.txt") } else { format!("{tool}.{arg}.txt") };
    Ok((0, trouble::parse(&std::fs::read_to_string(dir.join(f)).unwrap_or_default())))
}

pub(super) fn run_user(tool: &str, arg: &str) -> Result<(i32, Report), String> {
    match fake() {
        Some(d) => fake_run(&d, tool, arg),
        None => trouble::run_user(tool, arg),
    }
}

/// The tools of this PC: every tool whose `detect` exits 0 (in parallel; each is quick).
pub fn detect(m: &Manifest) -> Vec<bool> {
    if fake().is_some() {
        return vec![true; m.tool.len()];
    }
    let handles: Vec<_> = m.tool.iter().map(|t| {
        let id = t.id.clone();
        std::thread::spawn(move || trouble::applies(&id))
    }).collect();
    handles.into_iter().map(|h| h.join().unwrap_or(false)).collect()
}

/// The question itself; `yes` gets the items that were left ticked. (Also for a page that has such a
/// fix as a row of its own.)
pub(super) fn question(st: &Rc<Studio>, a: &trouble::Action, items: Vec<trouble::Item>, yes: impl Fn(Vec<String>) + 'static) {
    let needs_items = a.kind != Kind::Script;
    let mut body = a.confirm.as_ref().map(lt).unwrap_or_default();
    if a.kind == Kind::InstallPackages {
        body.push_str(&format!("\n\n{}", tr("ts.install_note")));
    }
    if a.root {
        body.push_str(&format!("\n\n{}", tr("ts.pw_note")));
    }
    let d = adw::AlertDialog::new(Some(&lt(&a.name)), Some(&body));
    let chosen: Rc<RefCell<BTreeSet<String>>> = Rc::new(RefCell::new(items.iter().map(|i| i.text.clone()).collect()));
    // how many go stands in the button: the list may be longer than what is seen of it
    let count = |d: &adw::AlertDialog, n: usize| {
        d.set_response_label("go", &trf("ts.remove_n", &[&n]));
        d.set_response_enabled("go", n > 0);
    };
    if !items.is_empty() {
        let lb = widgets::boxed_list();
        for it in &items {
            let r = widgets::action_row(&widgets::ltr(&it.text), &it.detail);
            r.set_title_lines(2);
            if a.kind == Kind::RemovePackages {
                // every package can be kept
                let cb = gtk::CheckButton::new();
                cb.set_active(true);
                cb.set_valign(gtk::Align::Center);
                let (c, name, d2) = (chosen.clone(), it.text.clone(), d.downgrade());
                cb.connect_toggled(move |b| {
                    if b.is_active() {
                        c.borrow_mut().insert(name.clone());
                    } else {
                        c.borrow_mut().remove(&name);
                    }
                    if let Some(d) = d2.upgrade() {
                        count(&d, c.borrow().len());
                    }
                });
                r.add_prefix(&cb);
                r.set_activatable_widget(Some(&cb));
            }
            lb.append(&r);
        }
        let sw = gtk::ScrolledWindow::new();
        sw.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        sw.set_propagate_natural_height(true);
        sw.set_max_content_height(260);
        sw.set_child(Some(&lb));
        widgets::show_there_is_more(&sw, &lb, 260);
        d.set_extra_child(Some(&sw));
    }
    d.add_response("cancel", tr("common.cancel"));
    let go = if a.destructive { tr("ts.confirm_remove") } else { tr("ts.confirm_go") };
    d.add_response("go", go);
    if a.kind == Kind::RemovePackages {
        count(&d, chosen.borrow().len());
    }
    d.set_response_appearance("go", if a.destructive { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    let w = Rc::downgrade(st);
    d.connect_response(None, move |_, resp| {
        if resp != "go" {
            return;
        }
        let Some(st) = w.upgrade() else { return };
        let picked: Vec<String> = chosen.borrow().iter().cloned().collect();
        if needs_items && picked.is_empty() {
            st.toast(tr("ts.confirm_none"));
            return;
        }
        yes(picked);
    });
    d.present(Some(&st.host));
}

/// What a fix did: (report, error in words, nothing to do).
pub(super) type FixOut = (Report, Option<String>, bool);

fn root_job(ops: Vec<RootOp>) -> FixOut {
    if !andalus_core::apply::helper_available() {
        return (Report::default(), Some(tr("ts.no_helper").to_string()), false);
    }
    let run = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).to_string();
    let job = Job { run, ops };
    let mut text = String::new();
    let (mut failed, mut skipped, mut total) = (vec![], 0, 0);
    let r = andalus_core::apply::run_root(&job, |e| match e {
        Event::Log { line, .. } => {
            text.push_str(line);
            text.push('\n');
        }
        Event::Done { ok, skipped: sk, error, .. } => {
            total += 1;
            if *sk {
                skipped += 1;
            }
            if !ok {
                failed.push(error.clone().unwrap_or_default());
            }
        }
        _ => {}
    });
    let mut rep = trouble::parse(&text);
    match r {
        Err(e) if e.contains("cancelled") => (rep, Some(tr("ts.cancelled").to_string()), false),
        Err(e) => {
            rep.raw.push(e);
            (rep, Some(tr("ts.failed").to_string()), false)
        }
        Ok(_) if !failed.is_empty() => {
            rep.raw.extend(failed);
            // the script's own words when it said what failed
            let said = rep.statuses.iter().any(|s| s.level == TLevel::Fail);
            (rep, if said { None } else { Some(tr("ts.failed").to_string()) }, false)
        }
        Ok(_) => (rep, None, total > 0 && skipped == total),
    }
}

/// Run a fix, off the window's thread; `items`: the packages it is about.
pub(super) fn perform(tool: String, a: &trouble::Action, items: Vec<String>) -> FixOut {
    let action = a.id.clone();
    match (a.kind, a.root) {
        _ if fake().is_some() => match fake().map(|d| fake_run(&d, &tool, &action)) {
            Some(Ok((_, rep))) => (rep, None, false),
            _ => (Report::default(), None, true),
        },
        (Kind::Script, false) => match run_user(&tool, &action) {
            Ok((0, rep)) => (rep, None, false),
            Ok((3, rep)) => (rep, None, true),
            Ok((_, rep)) => {
                let said = rep.statuses.iter().any(|s| s.level == TLevel::Fail);
                (rep, if said { None } else { Some(tr("ts.failed").to_string()) }, false)
            }
            Err(e) => (Report { raw: vec![e.clone()], ..Default::default() }, Some(e), false),
        },
        (Kind::Script, true) => root_job(vec![RootOp::Troubleshoot { tool, action }]),
        // the full update only where it does not go without it (a partial upgrade, lists too old)
        (Kind::InstallPackages, _) => {
            let plan = andalus_core::plan::Plan { pacman: items.clone(), ..Default::default() };
            let mut ops = vec![RootOp::Install { packages: items }];
            if andalus_core::instep::needed(&plan).is_some() {
                ops.insert(0, RootOp::Upgrade);
            }
            root_job(ops)
        }
        (Kind::RemovePackages, _) => root_job(vec![RootOp::Remove { packages: items }]),
    }
}


#[cfg(test)]
mod tests {
    #[test]
    fn only_a_time_is_a_time() {
        let t = super::moment("2026-12-27 23:10").unwrap();
        assert_eq!(crate::widgets::date_exact(&t).trim_matches(['\u{2066}', '\u{2069}']), "2026-12-27 23:10");
        for a in ["18 GiB", "Falcon Headset", "example-player", "2026-99-99 10:00", "0123456789 12345"] {
            assert_eq!(super::moment(a), None, "{a}");
        }
    }
}
