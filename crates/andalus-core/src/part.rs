//! One setting out of a run that did several, taken back alone. Only where the run's record proves
//! that nothing else hangs on it; everywhere else there is a [`Refusal`], and the whole run can be
//! undone as ever.
//!
//! What a run writes down for this (`parts` in `runs/*-apply.json`, made by
//! [`crate::apply::prepare`]): for each setting the places it writes to, named as the journal names
//! them. A run of an older Andalus has none and is refused.
use crate::apply::{self, Undo};
use crate::journal::{self, Entry, Standing};
use crate::plan::{Plan, TweakChange};
use crate::tweaks::{Action, Tweak};
use crate::{data, state};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A place as the journal names it: (kind, key).
pub type Place = (String, String);

/// What one setting did in a run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub places: Vec<Place>,
    /// programs were installed or removed for it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub packages: bool,
    /// a step of it writes to places that are not known beforehand (a script, a theme, a font)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
}

/// Why a setting cannot be taken back alone.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    /// the run's record does not say which change belongs to which setting
    Old,
    /// programs came or went with it
    Packages,
    /// a step has no old value of its own
    Steps,
    /// something else of the same run touched the same place, or may have (the setting, if known)
    Shared(Option<String>),
    /// a later run touched the same place, or may have: this one (the newest) goes first
    Later(String),
    /// it is not any more what the run set
    Changed,
    /// taken back already
    Undone,
}

/// The places an action writes to; None: they cannot be told.
fn places(a: &Action) -> Option<Vec<Place>> {
    let one = |k: &str, key: String| Some(vec![(k.to_string(), key)]);
    match a {
        Action::Kconfig { file, group, key, .. } | Action::KconfigUnset { file, group, key } => one("kconfig", journal::kconfig_key(file, &group.list(), key)),
        Action::Gsettings { schema, key, .. } => one("gsettings", format!("{schema}|{key}")),
        Action::Keyfile { path, section, key, .. } => one("keyfile", format!("{path}|{section}|{key}")),
        Action::Service { unit, user, .. } => one(if *user { "user_service" } else { "service" }, unit.clone()),
        Action::File { path, .. } => one(if a.needs_root() { "file" } else { "user_file" }, path.clone()),
        Action::Template { path, .. } | Action::RemoveFile { path } => one("user_file", path.clone()),
        Action::DefaultApp { mime, .. } => one("default_app", mime.clone()),
        Action::PowerProfile { .. } => one("power_profile", String::new()),
        Action::PrinterNames => one(crate::hosts::KIND, crate::hosts::FILE.into()),
        Action::UfwEnable => one("ufw_state", "ufw".into()),
        // (as the helper writes them: ufw takes a range of ports only with a protocol)
        Action::UfwAllow { ports, proto, .. } => {
            let protos = if proto == "any" && ports.contains(':') { vec!["tcp", "udp"] } else { vec![proto.as_str()] };
            Some(protos.into_iter().map(|p| ("ufw".into(), format!("{ports}|{p}"))).collect())
        }
        _ => None,
    }
}

/// The parts of a run, for its record.
pub fn of_plan(plan: &Plan, all: &[Tweak]) -> BTreeMap<String, Part> {
    plan.tweaks.iter().filter_map(|tc| all.iter().find(|t| t.id == tc.id).map(|t| (t.id.clone(), part(plan, tc, t)))).collect()
}

fn part(plan: &Plan, tc: &TweakChange, t: &Tweak) -> Part {
    let mut p = Part::default();
    for a in tc.actions.iter().filter_map(|&i| t.actions.get(i)) {
        match (places(a), a) {
            // a new file: which of its lines are whose is not kept
            (_, Action::Keyfile { path, .. }) if !crate::settings::user_path(path).is_some_and(|p| p.exists()) => p.open = true,
            (Some(v), _) => p.places.extend(v),
            (None, _) => p.open = true,
        }
    }
    // (the plan merges packages into the run's own transactions)
    let comes = |x: &String| plan.pacman.contains(x) || plan.aur.contains(x) || plan.flatpak.contains(x);
    let goes = |x: &String| plan.remove.iter().any(|r| r.package == *x);
    p.packages = plan.apps.iter().any(|a| t.requires_apps.contains(&a.id))
        || t.actions.iter().any(|a| match a {
            Action::Packages { install, remove } => install.iter().any(comes) || remove.iter().any(goes),
            Action::RemoveOrphans => !plan.remove.is_empty(),
            _ => false,
        });
    p
}

/// The file behind a place, and whether the place is the whole of it.
fn file_of((kind, key): &Place) -> Option<(std::path::PathBuf, bool)> {
    let first = key.split('|').next().unwrap_or("");
    match kind.as_str() {
        "kconfig" => Some((data::expand(&if first.starts_with(['/', '~']) { first.to_string() } else { format!("~/.config/{first}") }), false)),
        "keyfile" => Some((data::expand(first), false)),
        "default_app" => Some((data::expand("~/.config/mimeapps.list"), false)),
        "user_file" | "file" => Some((data::expand(key), true)),
        _ => None,
    }
}

/// Do two changes meet?
fn meet(a: &Place, b: &Place) -> bool {
    let services = |k: &str| matches!(k, "service" | "user_service");
    if a.0 == b.0 && (a.1 == b.1 || a.0 == "power_profile") {
        return true;
    }
    // the power profile is kept by a service
    if (a.0 == "power_profile" && services(&b.0)) || (b.0 == "power_profile" && services(&a.0)) {
        return true;
    }
    match (file_of(a), file_of(b)) {
        // two lines of one file are two things, unless two ways of writing it name them
        (Some((f, whole)), Some((g, all))) => f == g && (whole || all || a.0 != b.0),
        _ => false,
    }
}

/// Changes that may reach places they do not name.
fn reaches(e: &Entry, to: &Place) -> bool {
    let root = matches!(to.0.as_str(), "service" | "file" | "power_profile" | "ufw" | "ufw_state");
    if to.0 == crate::hosts::KIND {
        return false;
    }
    match e.kind.as_str() {
        "task" | "theme" | "shell" => !root,
        "drivers" | "plymouth" => root,
        _ => false,
    }
}

/// What a run's record says about its settings.
#[derive(Debug, Default)]
struct Noted {
    /// None: the record is an older Andalus's
    parts: Option<BTreeMap<String, Part>>,
    /// settings that had nothing left to do, or whose work another one did
    leaning: Vec<String>,
}

fn noted() -> BTreeMap<String, Noted> {
    let mut out = BTreeMap::new();
    for v in state::records("apply") {
        let Some(run) = v.get("run").and_then(|r| r.as_str()) else { continue };
        let ids = |k: &str| v.pointer(k).and_then(|a| a.as_array()).into_iter().flatten().filter_map(|x| x.as_str().or_else(|| x.get(0)?.as_str())).map(String::from).collect::<Vec<_>>();
        let mut leaning = ids("/plan/tweaks_covered");
        leaning.extend(ids("/plan/tweaks_ok"));
        out.insert(run.to_string(), Noted { parts: v.get("parts").and_then(|p| serde_json::from_value(p.clone()).ok()), leaning });
    }
    out
}

/// (run, setting) taken back alone, without a failure.
pub fn undone() -> BTreeSet<(String, String)> {
    let text = |v: &serde_json::Value, k: &str| v.pointer(k).and_then(|x| x.as_str()).map(String::from);
    let ok = |v: &serde_json::Value| v.get("failures").and_then(|f| f.as_u64()) == Some(0);
    state::records("undo").iter().filter(|v| ok(v)).filter_map(|v| Some((text(v, "/undo_of_part/run")?, text(v, "/undo_of_part/tweak")?))).collect()
}

/// The places of `run` whose settings were taken back alone: the undo of the whole run leaves them.
pub(crate) fn undone_places(run: &str) -> BTreeSet<Place> {
    let gone: Vec<String> = undone().into_iter().filter(|(r, _)| r == run).map(|(_, t)| t).collect();
    if gone.is_empty() {
        return BTreeSet::new();
    }
    let parts = noted().remove(run).and_then(|n| n.parts).unwrap_or_default();
    gone.iter().filter_map(|t| parts.get(t)).flat_map(|p| p.places.clone()).map(named).collect()
}

/// (the power profile has one place; the journal's key for it is the profile's. A firewall rule is
/// one opening, whichever network it was made for: that is only known when it is made)
fn named(p: Place) -> Place {
    match p.0.as_str() {
        "power_profile" => (p.0, String::new()),
        "ufw" => {
            let opening = p.1.splitn(3, '|').take(2).collect::<Vec<_>>().join("|");
            (p.0, opening)
        }
        _ => p,
    }
}

pub(crate) fn place_of(e: &Entry) -> Place {
    named((e.kind.clone(), e.key.clone()))
}

/// Note that `undo_run` took `tweak` back out of `run`. The run itself stays in effect.
pub fn record_undo(run: &str, tweak: &str, undo_run: &str, failures: usize) {
    let _ = state::record_run("undo", &serde_json::json!({ "run": undo_run, "undo_of_part": { "run": run, "tweak": tweak }, "failures": failures }));
}

/// What all the answers need, read once.
pub struct Known {
    all: Vec<Tweak>,
    journal: Vec<Entry>,
    noted: BTreeMap<String, Noted>,
    undos: BTreeSet<String>,
    undone_runs: BTreeSet<String>,
    gone: BTreeSet<(String, String)>,
}

impl Known {
    pub fn read() -> Known {
        let (undos, undone_runs) = apply::undo_records();
        Known { all: crate::tweaks::load().unwrap_or_default(), journal: apply::read_journal(), noted: noted(), undos, undone_runs, gone: undone() }
    }

    /// What taking `tweak` back out of `run` means, or why it cannot be done alone.
    pub fn plan_undo(&self, run: &str, tweak: &str) -> Result<Undo, Refusal> {
        if self.undone_runs.contains(run) || self.gone.contains(&(run.to_string(), tweak.to_string())) {
            return Err(Refusal::Undone);
        }
        let over = |r: &str| self.undos.contains(r) || self.undone_runs.contains(r);
        let mine = decide(run, tweak, &self.journal, &self.noted, &self.all, &over, &self.gone)?;
        let left = journal::left(run);
        // (how a firewall rule stands is not kept. Taking back one that is gone already does nothing)
        let ours = |e: &Entry| match journal::standing(e, &left) {
            Standing::Ours => true,
            Standing::Unknown => matches!(e.kind.as_str(), "ufw" | "ufw_state"),
            _ => false,
        };
        if !mine.iter().all(ours) {
            return Err(Refusal::Changed);
        }
        let u = apply::plan_undo_of(run, mine);
        if !u.not_undone.is_empty() || (u.user.is_empty() && u.job.ops.is_empty()) {
            return Err(Refusal::Steps);
        }
        Ok(u)
    }
}

/// [`Known::plan_undo`], on the PC as it is now: ask again right before doing it.
pub fn plan_undo(run: &str, tweak: &str) -> Result<Undo, Refusal> {
    Known::read().plan_undo(run, tweak)
}

/// The record's side of [`plan_undo`]: the entries of `tweak`, if they are its alone. `over`: a run
/// that does not count any more (undone, or itself an undo).
fn decide(run: &str, tweak: &str, journal: &[Entry], noted: &BTreeMap<String, Noted>, all: &[Tweak], over: &dyn Fn(&str) -> bool, gone: &BTreeSet<(String, String)>) -> Result<Vec<Entry>, Refusal> {
    let parts = noted.get(run).and_then(|n| n.parts.as_ref()).ok_or(Refusal::Old)?;
    let part = parts.get(tweak).ok_or(Refusal::Old)?;
    if part.packages {
        return Err(Refusal::Packages);
    }
    if part.open || part.places.is_empty() {
        return Err(Refusal::Steps);
    }
    let hits = |p: &Place| part.places.iter().any(|m| meet(m, p));
    let touched = |e: &Entry| hits(&place_of(e)) || part.places.iter().any(|m| reaches(e, m));
    let was_undone = |r: &str, t: &str| gone.contains(&(r.to_string(), t.to_string()));

    // the rest of this run
    if let Some((id, _)) = parts.iter().find(|(id, p)| *id != tweak && p.places.iter().any(hits)) {
        return Err(Refusal::Shared(Some(id.clone())));
    }
    let here = apply::run_entries(journal.to_vec(), run);
    let mut mine = vec![];
    for e in here {
        if part.places.contains(&place_of(&e)) {
            mine.push(e);
        } else if touched(&e) {
            return Err(Refusal::Shared(None));
        }
    }
    // every step with its own old value
    if part.places.iter().any(|p| !mine.iter().any(|e| place_of(e) == *p)) {
        return Err(Refusal::Steps);
    }

    // what came later
    let later = |r: &str| number(r) > number(run) && !over(r);
    let alone = |e: &Entry| {
        // (a setting that was itself taken back alone)
        let p = place_of(e);
        noted.get(&e.run).and_then(|n| n.parts.as_ref()).is_some_and(|ps| ps.iter().any(|(t, x)| was_undone(&e.run, t) && x.places.contains(&p)))
    };
    if let Some(e) = journal.iter().filter(|e| later(&e.run) && touched(e) && !alone(e)).max_by_key(|e| number(&e.run)) {
        return Err(Refusal::Later(e.run.clone()));
    }
    // settings that found their place right, because this one had made it so
    for (r, n) in noted.iter().rev() {
        if r != run && !later(r) {
            continue;
        }
        for id in n.leaning.iter().filter(|id| *id != tweak) {
            let leans = all.iter().find(|t| t.id == *id).is_some_and(|t| t.actions.iter().filter_map(places).flatten().any(|p| hits(&p)));
            if leans {
                return Err(if r == run { Refusal::Shared(Some(id.clone())) } else { Refusal::Later(r.clone()) });
            }
        }
    }
    // (a later run does not list steps of its settings that were right already)
    let leans = |t: &Tweak| t.id != tweak && t.actions.iter().filter_map(places).flatten().any(|p| hits(&p));
    for (r, n) in noted.iter().rev().filter(|(r, _)| *r == run || later(r)) {
        for id in n.parts.iter().flatten().map(|(id, _)| id).filter(|id| !was_undone(r, id)) {
            if all.iter().any(|t| t.id == *id && leans(t)) {
                return Err(if r == run { Refusal::Shared(Some(id.clone())) } else { Refusal::Later(r.clone()) });
            }
        }
    }
    Ok(mine)
}

fn number(run: &str) -> u64 {
    run.parse().unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(k: &str, key: &str) -> Place {
        (k.into(), key.into())
    }
    fn part(p: &[(&str, &str)]) -> Part {
        Part { places: p.iter().map(|(k, v)| place(k, v)).collect(), ..Default::default() }
    }
    fn entry(run: &str, kind: &str, key: &str) -> Entry {
        Entry::new(run, kind, key, Some("old".into()))
    }
    fn run(parts: &[(&str, Part)]) -> Noted {
        Noted { parts: Some(parts.iter().map(|(t, p)| (t.to_string(), p.clone())).collect()), leaning: vec![] }
    }
    fn ask(tweak: &str, j: &[Entry], n: &BTreeMap<String, Noted>) -> Result<usize, Refusal> {
        decide("5", tweak, j, n, &[], &|_| false, &BTreeSet::new()).map(|v| v.len())
    }

    #[test]
    fn places_meet() {
        let m = |a: (&str, &str), b: (&str, &str)| meet(&place(a.0, a.1), &place(b.0, b.1)) && meet(&place(b.0, b.1), &place(a.0, a.1));
        assert!(m(("kconfig", "kwinrc|A|x"), ("kconfig", "kwinrc|A|x")));
        assert!(!m(("kconfig", "kwinrc|A|x"), ("kconfig", "kwinrc|A|y")));
        assert!(m(("kconfig", "kwinrc|A|x"), ("user_file", "~/.config/kwinrc")), "the whole file");
        assert!(m(("kconfig", "kwinrc|A|x"), ("keyfile", "~/.config/kwinrc|A|y")), "two ways to write one file");
        assert!(m(("power_profile", ""), ("service", "tuned.service")));
        assert!(!m(("service", "a.service"), ("user_service", "a.service")));
    }

    #[test]
    fn a_firewall_rule_goes_back_without_the_firewall() {
        let all = crate::tweaks::load().unwrap();
        let of = |id: &str| {
            let t = all.iter().find(|t| t.id == id).unwrap();
            Part { places: t.actions.iter().filter(|a| !matches!(a, Action::Packages { .. } | Action::Service { .. })).flat_map(|a| places(a).unwrap()).collect(), ..Default::default() }
        };
        let ids = ["firewall-on", "firewall-kdeconnect", "firewall-localsend"];
        let n = BTreeMap::from([("5".to_string(), run(&ids.map(|i| (i, of(i)))))]);
        let j = [("ufw_state", "ufw"), ("ufw", "1714:1764|tcp|10.0.5.0/24"), ("ufw", "1714:1764|udp|10.0.5.0/24"), ("ufw", "53317|any|10.0.5.0/24")].map(|(k, key)| entry("5", k, key));
        assert_eq!(ids.map(|i| ask(i, &j, &n)), [Ok(1), Ok(2), Ok(1)]);
        // the same opening made again later, for another network: that one goes first
        let later = [j.to_vec(), vec![entry("6", "ufw", "53317|any|192.168.1.0/24")]].concat();
        assert_eq!(ask("firewall-localsend", &later, &n), Err(Refusal::Later("6".into())));
        assert_eq!(ask("firewall-kdeconnect", &later, &n), Ok(2));
    }

    #[test]
    fn only_what_is_its_alone() {
        let (a, b) = (("kconfig", "kwinrc|A|x"), ("kconfig", "kwinrc|A|y"));
        let j = vec![entry("5", a.0, a.1), entry("5", b.0, b.1)];
        let mut n = BTreeMap::from([("5".to_string(), run(&[("one", part(&[a])), ("two", part(&[b]))]))]);
        assert_eq!(ask("one", &j, &n), Ok(1));
        assert_eq!(ask("three", &j, &n), Err(Refusal::Old));
        // a later run on the same key; on another one
        let with = |e: Entry| [j.clone(), vec![e]].concat();
        assert_eq!(ask("one", &with(entry("6", a.0, a.1)), &n), Err(Refusal::Later("6".into())));
        assert_eq!(ask("one", &with(entry("6", "kconfig", "kwinrc|B|x")), &n), Ok(1));
        assert_eq!(ask("one", &with(entry("4", a.0, a.1)), &n), Ok(1), "an earlier run");
        // scripts reach further than they say
        assert_eq!(ask("one", &with(entry("5", "task", "t.sh")), &n), Err(Refusal::Shared(None)));
        assert_eq!(ask("one", &with(entry("6", "theme", "colors")), &n), Err(Refusal::Later("6".into())));
        // a step without its old value
        assert_eq!(ask("one", &j[1..], &n), Err(Refusal::Steps));
        // the same key for both
        n.insert("5".into(), run(&[("one", part(&[a])), ("two", part(&[a, b]))]));
        assert_eq!(ask("one", &j, &n), Err(Refusal::Shared(Some("two".into()))));
        // packages, scripts, no record
        n.insert("5".into(), run(&[("one", Part { packages: true, ..part(&[a]) }), ("two", Part { open: true, ..part(&[b]) })]));
        assert_eq!(ask("one", &j, &n), Err(Refusal::Packages));
        assert_eq!(ask("two", &j, &n), Err(Refusal::Steps));
        n.insert("5".into(), Noted::default());
        assert_eq!(ask("one", &j, &n), Err(Refusal::Old));
    }

    #[test]
    fn a_setting_that_leans_on_it_keeps_it() {
        let a = ("kconfig", "kwinrc|A|x");
        let j = vec![entry("5", a.0, a.1)];
        let t: Tweak = serde_json::from_value(serde_json::json!({"id": "two", "name": "", "description": "", "category": "", "action": [{"type": "kconfig", "file": "kwinrc", "group": "A", "key": "x", "value": "1"}]})).unwrap();
        let mut n = BTreeMap::from([("5".to_string(), run(&[("one", part(&[a]))]))]);
        n.insert("6".into(), Noted { parts: Some(BTreeMap::new()), leaning: vec!["two".into()] });
        let go = |n: &BTreeMap<String, Noted>, over: bool| decide("5", "one", &j, n, std::slice::from_ref(&t), &|r| over && r == "6", &BTreeSet::new()).map(|v| v.len());
        assert_eq!(go(&n, false), Err(Refusal::Later("6".into())));
        assert_eq!(go(&n, true), Ok(1), "the later run was undone");
    }
}
