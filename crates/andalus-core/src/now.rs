//! A setting that works at once, without the review: no password, no package, nothing removed,
//! every step a plain value with its old one in the journal. Whether a setting is such a one is
//! read from its actions, from what is installed and from what is left to do ([`waits`]), never
//! declared in the data. Everything else, and whatever is in doubt, waits for the review.
//!
//! Each change is a run like those of the review (journal, record, History, Undo).
use crate::apply::{self, UserStep};
use crate::catalog::Catalog;
use crate::journal::{self, Entry, Standing};
use crate::part::{self, Refusal};
use crate::plan::{self, Plan};
use crate::profile::Profile;
use crate::system::System;
use crate::tweaks::{self, Action, Check, TakesEffect, Tweak, TweakState};
use crate::{state, Result as Res};
use std::collections::{BTreeMap, BTreeSet};

/// Why a setting waits for the review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    /// it changes the system: a password
    Root,
    /// this program, theme or font is not here yet
    Missing(String),
    /// a package or a file goes
    Removes,
    /// it brings other settings along
    Bundle,
    /// a script has something to do for it, and it is not one of [`QUICK`]
    Script,
    /// a program starts or stops running in the background
    Service,
    /// it takes long (Klassy makes its icons anew)
    Slow,
    /// what it writes is not known beforehand
    Unsure,
}

/// The scripts that may run at once. Each writes a few small files of the person's own, is done in
/// a moment, starts and stops nothing, asks nothing, and puts back exactly the files from before.
/// A list and not a word in the data: a script is let in by somebody who has read it, and
/// `tests/now_run.rs` and `tests/turns_run.rs` carry each of them out and back, byte for byte.
pub const QUICK: &[&str] = &["gtk-buttons-height.sh", "gtk-theme.sh", "hello-autostart-off.sh", "icon-overrides-light.sh", "icon-overrides.sh", "launcher-entries.sh", "mangohud-config.sh"];

/// The colours made from the wallpaper are there, so `material-you.sh` only has to start the program
/// that keeps them, which the person's look has already: a moment, not the wait of the first time.
fn colours_are_made(script: &str) -> bool {
    let d = std::env::var_os("XDG_DATA_HOME").map_or_else(|| crate::data::home().join(".local/share"), std::path::PathBuf::from).join("color-schemes");
    script == "material-you.sh" && ["Dark", "Light"].iter().all(|s| d.join(format!("MaterialYou{s}.colors")).is_file())
}

/// Nothing is left to do for it, or only what a moment does.
fn no_matter(a: &Action, sys: &System) -> bool {
    match a {
        Action::Task { script } => colours_are_made(script) || a.check(sys) == Check::Ok,
        Action::Kconfig { .. } => a.check(sys) == Check::Ok,
        _ => false,
    }
}

/// [`by_kind`], without the scripts and keys that have nothing left to do: Klassy's icon themes are
/// both made the first time, and turning to the other side then only names the other one.
fn by_need(t: &Tweak, sys: &System) -> Option<Wait> {
    let w = by_kind(t)?;
    if !matches!(w, Wait::Script | Wait::Slow) {
        return Some(w);
    }
    let mut left = t.clone();
    left.actions.retain(|a| !no_matter(a, sys));
    if left.actions.is_empty() { None } else { by_kind(&left) }
}

/// One action, as far as its kind says. No `_` here: a new kind of action has to be judged.
fn kind(a: &Action) -> Option<Wait> {
    match a {
        Action::Kconfig { .. } | Action::KconfigUnset { .. } | Action::Gsettings { .. } | Action::Keyfile { .. } | Action::Template { .. } => None,
        Action::Font { .. } | Action::Theme { .. } | Action::Shell { .. } | Action::DefaultApp { .. } => None,
        Action::Task { script } => (!(QUICK.contains(&script.as_str()) && tweaks::task_can_undo(script))).then_some(Wait::Script),
        Action::RemoveFile { .. } | Action::RemoveOrphans => Some(Wait::Removes),
        Action::Service { user: true, .. } => Some(Wait::Service),
        Action::Service { .. } | Action::PowerProfile { .. } | Action::GroupAdd { .. } | Action::PrinterNames | Action::UfwEnable | Action::UfwAllow { .. } => Some(Wait::Root),
        Action::Drivers | Action::LoginScreen { .. } | Action::Plymouth { .. } => Some(Wait::Root),
        Action::File { .. } if a.needs_root() => Some(Wait::Root),
        // (packages: [`waits`] looks at what is installed)
        Action::Packages { .. } => None,
        Action::File { .. } | Action::KeyboardLayout { .. } | Action::RoleDefault { .. } => Some(Wait::Unsure),
    }
}

/// What the actions alone say, on a PC that has everything: for the list that a test pins.
pub fn by_kind(t: &Tweak) -> Option<Wait> {
    if t.actions.is_empty() || !t.included.is_empty() {
        return Some(Wait::Bundle);
    }
    // the hardest reason first: a password says more than a script
    let all: Vec<Wait> = t.actions.iter().filter_map(kind).collect();
    if let Some(w) = [Wait::Root, Wait::Removes, Wait::Service, Wait::Script, Wait::Unsure].into_iter().find(|w| all.contains(w)) {
        return Some(w);
    }
    if t.actions.iter().any(|a| matches!(a, Action::Packages { remove, .. } if !remove.is_empty())) {
        return Some(Wait::Removes);
    }
    if steps(t).is_empty() {
        return Some(Wait::Root);
    }
    // (the list of fonts, after an Arabic font, takes two seconds: that is still at once)
    apply::notify_kinds(&steps(t)).contains("klassy").then_some(Wait::Slow)
}

fn steps(t: &Tweak) -> Vec<UserStep> {
    t.actions.iter().filter(|a| !a.needs_root()).map(|a| UserStep { tweak: t.id.clone(), action: a.clone(), notify: t.notify.clone() }).collect()
}

/// Why this setting waits for the review on this PC; None: it can work at once.
pub fn waits(t: &Tweak, cat: &Catalog, sys: &System) -> Option<Wait> {
    match by_need(t, sys) {
        // (what has to be installed says more than "several steps")
        Some(w @ (Wait::Script | Wait::Slow)) => missing(t, cat, sys).or(Some(w)),
        Some(w) => Some(w),
        None => missing(t, cat, sys),
    }
}

/// What it needs and is not installed.
fn missing(t: &Tweak, cat: &Catalog, sys: &System) -> Option<Wait> {
    for a in &t.actions {
        if let Action::Packages { install, .. } = a {
            if let Some(p) = install.iter().find(|p| !sys.installed(p)) {
                return Some(Wait::Missing(p.clone()));
            }
        }
    }
    if let Some(a) = t.requires_apps.iter().find(|id| cat.app(id).is_none_or(|a| plan::installed_via(a, sys).is_none())) {
        return Some(Wait::Missing(cat.app(a).map_or(a.clone(), |a| a.name.clone())));
    }
    if let Some(p) = t.when_installed.iter().find(|p| !sys.installed(p)) {
        return Some(Wait::Missing(p.clone()));
    }
    if let Some(p) = t.missing_part() {
        return Some(Wait::Missing(p.split_once(':').map_or(p, |x| x.1).to_string()));
    }
    None
}

/// Why nothing was changed.
#[derive(Debug, Clone, PartialEq)]
pub enum No {
    /// this setting has to go through the review
    Waits(String, Wait),
    /// it does not apply on this PC
    NotHere(crate::l10n::Text),
    /// how it was before is not known: it was not Andalus that turned it on
    NotKnown,
    /// it cannot be taken back alone
    Kept(Refusal),
    /// a step failed. `back`: everything is as it was before
    Failed { why: String, back: bool },
}

/// A change that worked.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    /// its run, for [`undo`]
    pub run: String,
    pub shows: TakesEffect,
    /// the run was taken back: the way back from here is to turn the setting on again
    pub undid: bool,
}

/// One change or undo at a time: what a run finds before it is kept in one place for the process.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Held while something is changed: the review's run holds it too.
pub fn alone() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The steps of a run, up to the first that fails.
fn carry_out(run: &str, steps: &[UserStep]) -> Res<()> {
    apply::record_before(run, steps);
    apply::capture_before(run, steps);
    let bad = steps.iter().find_map(|s| apply::run_user_step(run, s).err());
    apply::notify_after(run, steps, &[]);
    apply::settle(run);
    bad.map_or(Ok(()), Err)
}

/// Put back everything `run` changed and still stands. False: nothing was left to put back.
fn put_back(run: &str) -> Res<bool> {
    let u = apply::plan_undo(run);
    if u.user.is_empty() {
        return Ok(false);
    }
    let errors: Vec<String> = u.user.iter().filter_map(|e: &Entry| apply::undo_user(run, e).err()).collect();
    apply::notify_after_undo(&u.user);
    apply::record_undo(run, &u.job.run, errors.len());
    match errors.into_iter().next() {
        None => Ok(true),
        Some(e) => Err(e),
    }
}

/// After a failure: put back what was set before it. Were all of it put back?
fn give_up(run: &str) -> bool {
    match put_back(run) {
        Ok(true) => true,
        // (the step that failed had been noted, but changed nothing: no change for the history)
        Ok(false) => {
            let clean = stands(run).iter().all(|s| *s == Standing::Back);
            if clean && journal::read().iter().any(|e| e.run == run) {
                apply::record_undo(run, &apply::new_run_id(), 0);
            }
            clean
        }
        Err(_) => false,
    }
}

fn stands(run: &str) -> Vec<Standing> {
    let left = journal::left(run);
    apply::run_entries(journal::read(), run).iter().map(|e| journal::standing(e, &left)).collect()
}

/// Set these values now, as a run of its own that the history knows by `by` (a page's change).
/// `more` is done after the steps, in the same run. When anything fails, what was set is put back.
pub fn change(by: &str, steps: &[UserStep], more: impl FnOnce(&str) -> Res<()>) -> Res<String> {
    let _one = alone();
    let run = apply::new_run_id();
    let r = carry_out(&run, steps).and_then(|()| more(&run));
    let _ = state::record_run("apply", &serde_json::json!({ "run": run, "plan": {}, "failures": r.is_err() as u8, "by": by }));
    match r {
        Ok(()) => Ok(run),
        Err(e) => {
            give_up(&run);
            Err(e)
        }
    }
}

/// Put back what a run of this module set. What was changed since stays; false: nothing was left.
pub fn undo(run: &str) -> Res<bool> {
    let _one = alone();
    put_back(run)
}

/// Turn these settings on (or choose these options) now. None: they are on already.
///
/// `again`: the run of the same control from a moment ago. The change then becomes a part of it, so
/// that three quick presses are one line in the history and one Undo; only where nothing else
/// happened since.
pub fn turn_on(ids: &[String], all: &[Tweak], cat: &Catalog, sys: &System, again: Option<&str>) -> Result<Option<Done>, No> {
    let _one = alone();
    let chosen: Vec<&Tweak> = ids.iter().filter_map(|id| all.iter().find(|t| t.id == *id)).collect();
    if chosen.len() != ids.len() || ids.is_empty() {
        return Err(No::Waits(ids.first().cloned().unwrap_or_default(), Wait::Unsure));
    }
    if let Some((t, w)) = chosen.iter().find_map(|t| waits(t, cat, sys).map(|w| (t, w))) {
        return Err(No::Waits(t.id.clone(), w));
    }
    let failed = |why: String| No::Failed { why, back: true };
    // the planner has the last word, about this very moment
    let p = plan::build(&Profile { name: "now".into(), tweaks: ids.to_vec(), ..Default::default() }, cat, all, sys).map_err(failed)?;
    if let Some((_, why)) = p.tweaks_skipped.first().filter(|_| p.tweaks.is_empty()) {
        return Err(No::NotHere(why.clone()));
    }
    if let Some((id, _)) = p.unknown.first() {
        return Err(No::Waits(id.clone(), Wait::Unsure));
    }
    let w = apply::prepare(&p, all, cat);
    if !p.is_empty() && (w.user.is_empty() || !w.job.ops.is_empty() || !w.aur.is_empty() || !w.webapps.is_empty() || !w.late.is_empty() || !p.apps.is_empty() || !p.defaults.is_empty()) {
        return Err(No::Waits(ids[0].clone(), Wait::Unsure));
    }
    if w.user.is_empty() {
        return Ok(None);
    }
    // (looked at a moment ago, and there is more to do now)
    if let Some(s) = w.user.iter().find(|s| kind(&s.action).is_some() && !no_matter(&s.action, sys)) {
        return Err(No::Waits(s.tweak.clone(), Wait::Script));
    }
    // (a script keeps one record for each run)
    let scripts = w.user.iter().any(|s| matches!(s.action, Action::Task { .. }));
    let again = again.filter(|r| !scripts && newest(r));
    let run = again.map_or(w.run.clone(), String::from);
    let mut why = carry_out(&run, &w.user).err();
    if why.is_none() {
        // it can be written and yet not be there: another program put its own value back
        why = chosen.iter().find_map(|t| match t.state(sys) {
            TweakState::Needed(v) => Some(v.first().map(|x| x.render(crate::l10n::session_lang())).unwrap_or_default()),
            _ => None,
        });
    }
    note(&run, &p, w.parts, why.is_some(), again.is_some());
    if let Some(why) = why {
        return Err(No::Failed { why, back: give_up(&run) });
    }
    if again.is_some() && stands(&run).iter().all(|s| *s == Standing::Back) {
        // back where the first press began: nothing is left of the run
        apply::record_undo(&run, &apply::new_run_id(), 0);
    }
    Ok(Some(Done { run, undid: false, shows: chosen.iter().map(|t| t.takes_effect()).max().unwrap_or(TakesEffect::Now) }))
}

/// Nothing was done or undone after this run.
fn newest(run: &str) -> bool {
    let (undos, undone) = apply::undo_records();
    let n = |r: &str| r.parse::<u64>().unwrap_or(u64::MAX);
    apply::runs().first().is_some_and(|r| r == run) && !undone.contains(run) && undos.iter().all(|u| n(u) < n(run)) && !part::undone().iter().any(|(r, _)| r == run)
}

/// Write the run's record; one that went on (`joined`) keeps its places and gets the new names.
fn note(run: &str, p: &Plan, mut parts: BTreeMap<String, part::Part>, failed: bool, joined: bool) {
    let rec = |parts: &BTreeMap<String, part::Part>| serde_json::json!({ "run": run, "plan": p, "failures": failed as u8, "by": "now", "parts": parts });
    if joined {
        state::amend_run("apply", run, |old| {
            let before: BTreeMap<String, part::Part> = old.get("parts").and_then(|x| serde_json::from_value(x.clone()).ok()).unwrap_or_default();
            if let Some(mine) = parts.values_mut().next() {
                for o in before.into_values() {
                    mine.open |= o.open;
                    mine.places.extend(o.places);
                }
                mine.places.sort();
                mine.places.dedup();
            }
            *old = rec(&parts);
        });
        return;
    }
    let _ = state::record_run("apply", &rec(&parts));
}

/// Turn a setting off now: back to how it was before Andalus turned it on. One that Andalus did not
/// turn on goes back to KDE's own value, where it is a single one of the person's own.
pub fn turn_off(id: &str, all: &[Tweak], cat: &Catalog, sys: &System) -> Result<Done, No> {
    let _one = alone();
    let t = all.iter().find(|t| t.id == id).ok_or(No::NotKnown)?;
    let shows = t.takes_effect();
    // (what it needs may be gone since; only what it does counts here)
    if let Some(w) = by_kind(t) {
        return Err(No::Waits(id.into(), w));
    }
    let Some(r) = run_of(id) else { return own_value(t, cat, sys, shows) };
    let failed = |why: String| No::Failed { why, back: false };
    let one = part::plan_undo(&r.run, id);
    if r.alone {
        // (by its own record, or because the run did nothing else)
        if let Err(no @ (Refusal::Shared(_) | Refusal::Later(_) | Refusal::Changed | Refusal::Undone)) = one {
            return Err(No::Kept(no));
        }
        let u = apply::plan_undo(&r.run);
        if !u.job.ops.is_empty() || stands(&r.run).contains(&Standing::Changed) {
            return Err(No::Kept(if u.job.ops.is_empty() { Refusal::Changed } else { Refusal::Steps }));
        }
        return match put_back(&r.run) {
            Ok(true) => Ok(Done { run: r.run, shows, undid: true }),
            Ok(false) => Err(No::Kept(Refusal::Steps)),
            Err(e) => Err(failed(e)),
        };
    }
    take_out(&r.run, id, one.map_err(No::Kept)?).map(|()| Done { run: r.run, shows, undid: true })
}

/// Put back what one setting did in `run`, which did more; not where that needs a password.
pub fn undo_part(run: &str, id: &str) -> Result<(), No> {
    let _one = alone();
    take_out(run, id, part::plan_undo(run, id).map_err(No::Kept)?)
}

fn take_out(run: &str, id: &str, u: apply::Undo) -> Result<(), No> {
    if !u.job.ops.is_empty() {
        return Err(No::Kept(Refusal::Steps));
    }
    let errors: Vec<String> = u.user.iter().filter_map(|e| apply::undo_user(run, e).err()).collect();
    apply::notify_after_undo(&u.user);
    part::record_undo(run, id, &u.job.run, errors.len());
    match errors.into_iter().next() {
        None => Ok(()),
        Some(why) => Err(No::Failed { why, back: false }),
    }
}

/// Take a single KDE key that somebody else set out of the person's own file.
fn own_value(t: &Tweak, cat: &Catalog, sys: &System, shows: TakesEffect) -> Result<Done, No> {
    let [Action::Kconfig { file, group, key, .. }] = &t.actions[..] else { return Err(No::NotKnown) };
    if t.choice.is_some() || waits(t, cat, sys).is_some() || crate::settings::kinherited(file, &group.list(), key) {
        return Err(No::NotKnown);
    }
    let run = apply::new_run_id();
    let step = UserStep { tweak: t.id.clone(), action: Action::KconfigUnset { file: file.clone(), group: group.clone(), key: key.clone() }, notify: t.notify.clone() };
    let r = carry_out(&run, &[step]);
    let stays = r.is_ok() && t.state(sys) == TweakState::Applied;
    let _ = state::record_run("apply", &serde_json::json!({ "run": run, "plan": {}, "failures": (r.is_err() || stays) as u8, "by": "now", "off": t.id }));
    match r {
        Ok(()) if !stays => Ok(Done { run, shows, undid: false }),
        // (the system's own value is the same)
        Ok(()) => {
            give_up(&run);
            Err(No::NotKnown)
        }
        Err(why) => Err(No::Failed { why, back: give_up(&run) }),
    }
}

/// Everything an action writes to, as names that can be compared: a theme and a font are KDE keys
/// too, which other settings write by themselves.
fn spots(a: &Action) -> Vec<String> {
    use crate::settings as st;
    let mut v: Vec<String> = a.target().into_iter().collect();
    match a {
        Action::Theme { kind, .. } => v.extend(st::theme_kind(kind).map(|(f, g, k, _)| format!("kconfig|{f}|{g}|{k}"))),
        Action::Font { role, .. } => v.extend(st::font_role(role).into_iter().flat_map(|(keys, ..)| keys).map(|k| format!("kconfig|kdeglobals|{}|{}", k.group, k.key))),
        _ => {}
    }
    v
}

/// The settings whose state may be another after these were changed: they write to the same
/// places, are options of the same choice, follow the colours, or bring one of those along.
pub fn touched(ids: &[String], all: &[Tweak]) -> Vec<String> {
    let mine: Vec<&Tweak> = all.iter().filter(|t| ids.contains(&t.id)).collect();
    let to: BTreeSet<String> = mine.iter().flat_map(|t| &t.actions).flat_map(spots).collect();
    let colours = mine.iter().flat_map(|t| &t.actions).any(|a| matches!(a, Action::Theme { kind, .. } if kind == "colors"));
    let first: BTreeSet<&str> = all
        .iter()
        .filter(|t| {
            ids.contains(&t.id)
                || t.choice.is_some() && mine.iter().any(|m| m.choice == t.choice)
                || t.actions.iter().flat_map(spots).any(|s| to.contains(&s))
                || colours && t.actions.iter().any(|a| a.by_colours(Some(true)).is_some())
        })
        .map(|t| t.id.as_str())
        .collect();
    all.iter().filter(|t| first.contains(t.id.as_str()) || t.included.iter().any(|i| first.contains(i.as_str()))).map(|t| t.id.clone()).collect()
}

/// What the settings of [`touched`] are now, and why each would wait: side by side, for some ask a
/// program or a script of theirs, and what several ask for is asked once.
pub fn read_again(ids: &[String], all: &[Tweak], cat: &Catalog, sys: &System) -> Vec<(String, TweakState, Option<Wait>)> {
    let v = touched(ids, all);
    let sys = System { memo: Some(Default::default()), ..sys.clone() };
    std::thread::scope(|s| {
        let one = |t: &Tweak| (t.id.clone(), t.state_with(&sys, all), waits(t, cat, &sys));
        let hs: Vec<_> = all.iter().filter(|t| v.contains(&t.id)).map(|t| s.spawn(move || one(t))).collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

/// A run that turned a setting on.
#[derive(Debug, Clone, PartialEq)]
pub struct Setter {
    pub run: String,
    /// the run did nothing for another setting and nothing to the apps
    pub alone: bool,
}

/// What an applied run planned.
#[derive(Debug, Clone, Default)]
pub struct Planned {
    pub tweaks: Vec<String>,
    /// apps were installed, removed or made the default, too
    pub apps: bool,
}

/// What each applied run planned (`runs/*-apply.json`: `run`, `plan`).
pub fn planned() -> BTreeMap<String, Planned> {
    let mut out = BTreeMap::new();
    for v in state::records("apply") {
        let Some(run) = v.get("run").and_then(|r| r.as_str()) else { continue };
        let ids = v.pointer("/plan/tweaks").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|t| t.get("id").and_then(|i| i.as_str()).map(String::from)).collect()).unwrap_or_default();
        let some = |k: &str| v.pointer(&format!("/plan/{k}")).and_then(|x| x.as_array()).is_some_and(|x| !x.is_empty());
        out.insert(run.to_string(), Planned { tweaks: ids, apps: ["apps", "remove", "defaults"].iter().any(|k| some(k)) });
    }
    out
}

/// The newest run that turned setting `id` on and was not undone (none: it was like this before
/// Andalus, or the record is gone).
pub fn run_of(id: &str) -> Option<Setter> {
    let (undos, undone) = apply::undo_records();
    let runs: BTreeSet<String> = journal::read().into_iter().map(|e| e.run).collect();
    let gone = part::undone();
    let stands = |r: &str| !gone.contains(&(r.to_string(), id.to_string())) && !undos.contains(r) && !undone.contains(r) && runs.contains(r);
    let all = planned();
    let (run, p) = all.iter().rev().find(|(r, p)| p.tweaks.iter().any(|i| i == id) && stands(r))?;
    Some(Setter { run: run.clone(), alone: p.tweaks.len() == 1 && !p.apps })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings that may work at once where everything they need is installed. One that is new
    /// here has been looked at by a person: each of its steps, what Undo makes of it, and how long
    /// it takes. `tests/now_run.rs` carries every one of them out and back.
    const NOW: &[(&str, &str)] = &[
        ("", "less-motion sticky-keys slow-double-click find-pointer kde-look kde-fonts kwin-effects window-decoration arabic-font mangohud-config hello-autostart-off headset-sound gtk-apps-match icon-overrides launcher-cleanup"),
        ("buttons", "windows windows-plain gnome kde"),
        ("deco", "klassy breeze"),
        ("klassy", "win11 pills circles"),
        ("titlebar", "compact normal tall"),
        ("colors", "andalus-dark andalus-light breeze-dark breeze-light darkly klassy-dark nord"),
        ("cursor", "bibata-classic bibata-ice bibata-amber bibata-original breeze capitaine adwaita whitesur size-24 size-32 size-48"),
        ("effects", "off plasma andalus"),
        ("colour", "off red green blue grey"),
        ("minimize", "magiclamp squash"),
        ("files", "dolphin nautilus"),
        ("font", "inter noto ibm-plex fira adwaita size-9 size-10 size-11 size-12 size-14"),
        ("mono", "jetbrains cascadia fira-code geist hack"),
        ("arabic", "naskh noto-sans kufi ibm-plex vazirmatn amiri cairo tajawal"),
        ("gtk", "breeze adwaita adw-dark adw-light"),
        ("icons", "win11 fluent papirus papirus-light tela whitesur qogir colloid breeze breeze-dark"),
        ("splash", "breeze none"),
        ("style", "darkly breeze klassy kvantum"),
        ("plasma", "darkly breeze-dark default klassy-dark"),
        ("kvantum", "default arc-dark gnome-dark mojave materia-dark"),
        ("switcher", "grid icons compact sidebar cover flip this-desktop all-desktops highlight-on highlight-off"),
        ("bar", "glass-pill islands centered cupertino minimal side-rail position-style position-bottom position-top position-left position-right visibility-style visibility-always visibility-smart visibility-auto size-style size-compact size-large"),
        ("term", "solid glass clear tight comfortable"),
        ("ghostty", "default noctalia auto adwaita catppuccin nord tokyonight"),
        ("konsole", "default andalus andalus-light"),
        ("fastfetch", "andalus minimal"),
    ];

    /// The others, by the first reason. The scripts among them stay for the review because they
    /// download or build (brave-user, wallpapers, win11-icons, brand-icons, noctalia, andalus-desktop,
    /// klassy-icons the first time), start or stop something (desktop-menu, alt-f4, material-you the
    /// first time), write into programs that must be closed (window-buttons), or change so much at a
    /// time that it is worth a look first (dotfiles, shortcuts, default-apps; thunar-explorer, whose
    /// Undo also takes what the person set in Thunar since).
    const WAIT: &[(Wait, &str)] = &[
        (Wait::Root, "brave-debloat keyd-win-search numlock-on ntsync gamemode-group gpu-control-lact performance-power cachyos-services scx-loader firewall-lan-sharing firewall-on firewall-kdeconnect firewall-localsend firewall-steam firewall-minecraft firewall-sunshine bluetooth drivers printing printer-names dual-gpu-games look-login-stock look-login-match look-login-breeze look-boot-bgrt look-boot-cachyos look-boot-cachyos-anim look-boot-spinner"),
        (Wait::Removes, "remove-orphans look-fastfetch-stock"),
        (Wait::Bundle, "andalus-desktop kde-settings"),
        (Wait::Service, "shortcut-guard desktop-refresh game-power"),
        (Wait::Unsure, "kde-desktop-basics"),
        (Wait::Script, "brave-user andalus-wallpapers noctalia-shell desktop-dotfiles unified-window-buttons win11-icons brand-app-icons thunar-explorer windows-shortcuts alt-f4-power desktop-menu default-apps andalus-desktop-app look-colors-materialyou look-colors-materialyou-light look-files-thunar look-icons-andalus look-icons-andalus-light"),
    ];

    fn data() {
        crate::data::force_dir(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")));
    }

    #[test]
    fn what_may_work_at_once_is_known_by_name() {
        data();
        let mut want: BTreeMap<String, Option<Wait>> = BTreeMap::new();
        for (group, ids) in NOW {
            want.extend(ids.split(' ').map(|i| (if group.is_empty() { i.to_string() } else { format!("look-{group}-{i}") }, None)));
        }
        for (w, ids) in WAIT {
            want.extend(ids.split(' ').map(|i| (i.to_string(), Some(w.clone()))));
        }
        let have: BTreeMap<String, Option<Wait>> = tweaks::load().unwrap().iter().map(|t| (t.id.clone(), by_kind(t))).collect();
        for (id, w) in &have {
            println!("{} {id}", w.as_ref().map_or("at once".into(), |w| format!("waits ({w:?})")));
        }
        let differ: Vec<_> = have.iter().filter(|(id, w)| want.get(*id) != Some(w)).collect();
        assert!(differ.is_empty(), "not in the list, or judged differently now: look at each step of it before adding it: {differ:?}");
        let gone: Vec<_> = want.keys().filter(|id| !have.contains_key(*id)).collect();
        assert!(gone.is_empty(), "no longer a setting: {gone:?}");
    }

    #[test]
    fn nothing_at_once_needs_root_or_a_strange_script() {
        data();
        for t in tweaks::load().unwrap().iter().filter(|t| by_kind(t).is_none()) {
            assert!(!t.risk.iter().any(|r| ["root", "service", "kernel", "boot", "firewall", "removal"].contains(&r.as_str())), "{}: its own badges say {:?}", t.id, t.risk);
            assert!(t.actions.iter().all(|a| !a.needs_root() || matches!(a, Action::Packages { .. })), "{}", t.id);
        }
        for s in QUICK {
            let text = std::fs::read_to_string(crate::data::dir().join("tasks").join(s)).unwrap();
            for word in ["sudo", "pkexec", "systemctl", "pacman", "paru", "curl", "wget", "git ", "pkill", "kill ", "plasmashell", "rm -r"] {
                assert!(!text.lines().filter(|l| !l.trim_start().starts_with('#') && !l.contains("rm -rf \"$STATE/")).any(|l| l.contains(word)), "{s} uses {word}");
            }
        }
    }

    #[test]
    fn what_a_change_touches() {
        data();
        let all = tweaks::load().unwrap();
        let of = |id: &str| touched(&[id.to_string()], &all);
        let has = |v: &[String], id: &str| v.iter().any(|x| x == id);
        let v = of("look-colors-breeze-light");
        assert!(["look-colors-breeze-dark", "look-colors-nord", "look-gtk-breeze", "andalus-desktop"].iter().all(|i| has(&v, i)), "{v:?}");
        assert!(!has(&v, "sticky-keys"));
        assert_eq!(of("sticky-keys"), ["sticky-keys"]);
        assert!(has(&of("look-font-size-10"), "kde-fonts"));
    }

    #[test]
    fn what_is_missing_makes_it_wait() {
        data();
        let (all, cat) = (tweaks::load().unwrap(), Catalog::load().unwrap());
        let of = |id: &str, sys: &System| waits(all.iter().find(|t| t.id == id).unwrap(), &cat, sys);
        let bare = System::default();
        assert_eq!(of("less-motion", &bare), None);
        assert_eq!(of("look-font-inter", &bare), Some(Wait::Missing("inter-font".into())));
        assert!(matches!(of("look-icons-tela", &bare), Some(Wait::Missing(_))));
        assert_eq!(of("hello-autostart-off", &bare), Some(Wait::Missing("cachyos-hello".into())));
        assert_eq!(of("bluetooth", &bare), Some(Wait::Root));
        // a script that waits, and a package: the package is the reason
        for id in ["look-gtk-adw-dark", "look-gtk-adw-light", "look-icons-andalus", "look-icons-andalus-light"] {
            assert!(matches!(of(id, &bare), Some(Wait::Missing(_))), "{id}: {:?}", of(id, &bare));
        }
    }
}
