//! What a run did, in the words of the pages: the names of the settings, apps and look options,
//! from the run's record. A change made at once (the keyboard, the night light) is named by its
//! page; what has no name anywhere by its kind.
use crate::i18n::{tr, trf, trn};
use andalus_core::apply;
use andalus_core::catalog::Catalog;
use andalus_core::data::current_id;
use andalus_core::journal::Entry;
use andalus_core::part::Refusal;
use andalus_core::tweaks::Tweak;
use std::collections::BTreeMap;

/// One thing a run did.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub name: String,
    /// the setting (tweak) behind it, as the record names it
    pub setting: Option<String>,
}

fn thing(name: String) -> Thing {
    Thing { name, setting: None }
}

/// The names and the records, read once. Not on the UI thread.
#[derive(Default)]
pub struct Names {
    cat: Option<Catalog>,
    tweaks: Vec<Tweak>,
    /// look groups: id → name
    groups: BTreeMap<String, String>,
    records: BTreeMap<String, serde_json::Value>,
    /// the run of an undo → what it undid (a run, and the setting if only that)
    undid: BTreeMap<String, (String, Option<String>)>,
}

impl Names {
    pub fn read() -> Names {
        let l = crate::i18n::lang();
        let (mut records, mut undid) = (BTreeMap::new(), BTreeMap::new());
        for e in std::fs::read_dir(andalus_core::state::dir().join("runs")).into_iter().flatten().flatten() {
            let Some(v) = std::fs::read(e.path()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
            let text = |k: &str| v.pointer(k).and_then(|x| x.as_str()).map(String::from);
            let Some(run) = text("/run") else { continue };
            if let Some(of) = text("/undo_of") {
                undid.insert(run, (of, None));
            } else if let Some(of) = text("/undo_of_part/run") {
                undid.insert(run, (of, text("/undo_of_part/tweak")));
            } else {
                records.insert(run, v);
            }
        }
        Names {
            cat: Catalog::load().ok(),
            tweaks: andalus_core::tweaks::load().unwrap_or_default(),
            groups: andalus_core::look::load().map(|k| k.choices.iter().map(|c| (c.id.clone(), c.name_in(l).to_string())).collect()).unwrap_or_default(),
            records,
            undid,
        }
    }

    fn app(&self, id: &str, else_: &str) -> String {
        match self.cat.as_ref().and_then(|c| c.app(current_id("app", id))) {
            Some(a) => crate::i18n::app_name(a),
            None => crate::widgets::ltr(else_),
        }
    }

    /// A setting's name; a look option says of what it is one ("Icons: Papirus").
    pub fn setting(&self, id: &str, else_: &str) -> String {
        if let Some(app) = id.strip_prefix("app:") {
            return trf("fx.setup_of", &[&self.app(app, else_.trim_end_matches(": setup"))]);
        }
        let Some(t) = self.tweaks.iter().find(|t| t.id == current_id("tweak", id)) else { return else_.to_string() };
        let n = t.name_in(crate::i18n::lang()).to_string();
        match t.choice.as_ref().and_then(|c| self.groups.get(c)) {
            Some(g) if !n.starts_with(g.as_str()) => format!("{g}: {n}"),
            _ => n,
        }
    }

    /// What `run` did, the settings first.
    pub fn of(&self, run: &str, entries: &[Entry]) -> Vec<Thing> {
        if let Some((of, one)) = self.undid.get(run) {
            let names = match one {
                Some(id) => self.setting(id, id),
                None => line(&self.recorded(of, &[])),
            };
            return vec![thing(if names.is_empty() { tr("fx.an_undo").into() } else { trf("fx.undo_of", &[&names]) })];
        }
        self.recorded(run, entries)
    }

    fn recorded(&self, run: &str, entries: &[Entry]) -> Vec<Thing> {
        let mut v = vec![];
        if let Some(r) = self.records.get(run) {
            let list = |k: &str| r.pointer(k).and_then(|x| x.as_array()).cloned().unwrap_or_default();
            let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            for t in list("/plan/tweaks") {
                let id = text(&t, "id");
                v.push(Thing { name: self.setting(&id, &text(&t, "name")), setting: Some(id) });
            }
            v.extend(list("/plan/apps").iter().map(|a| thing(trf("fx.app_in", &[&self.app(&text(a, "id"), &text(a, "name"))]))));
            v.extend(list("/plan/remove").iter().map(|p| thing(trf("fx.app_out", &[&crate::widgets::ltr(&text(p, "package"))]))));
            v.extend(list("/plan/defaults").iter().map(|d| thing(trf("fx.app_default", &[&self.app(&text(d, "app"), &text(d, "name"))]))));
            // (turned off by itself: not a setting that this run turned on)
            if let Some(id) = r.get("off").and_then(|x| x.as_str()) {
                v.push(thing(trf("un.turned_off", &[&self.setting(id, id)])));
            }
            if let Some(page) = by(r.get("by").and_then(|b| b.as_str()).unwrap_or("")).filter(|_| v.is_empty()) {
                v.push(thing(page.into()));
            }
        }
        if v.is_empty() {
            for e in entries {
                let n = match e.kind.as_str() {
                    // (which program it is says more than where)
                    "autostart" | "autostart_unit" => format!("{}: {}", tr("page.startup"), crate::widgets::ltr(&program(&e.key))),
                    k @ ("file" | "user_file") => format!("{}: {}", super::center::kind_name(k), crate::widgets::ltr(e.key.rsplit('/').next().unwrap_or(&e.key))),
                    k => super::center::kind_name(k).to_string(),
                };
                if !v.iter().any(|t| t.name == n) {
                    v.push(thing(n));
                }
            }
        }
        v
    }
}

/// The program of an autostart entry, by the name in its file if that is there.
fn program(key: &str) -> String {
    let text = std::fs::read_to_string(andalus_core::data::expand(key)).unwrap_or_default();
    let line = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).map(str::trim).filter(|n| !n.is_empty()).map(String::from);
    let own = if crate::i18n::is_arabic() { line("Name[ar]=") } else { None };
    own.or_else(|| line("Name=")).unwrap_or_else(|| andalus_core::startup::short_name(key).to_string())
}

/// The page of a change that works at once.
fn by(who: &str) -> Option<&'static str> {
    Some(tr(match who {
        "keyboard" => "dev.keyboard",
        "pointer" => "ev.mouse_tab",
        "night-light" => "ev.night",
        "power" => "or.power",
        _ => return None,
    }))
}

/// "Less motion, Numlock, Icons: Papirus and 4 more".
pub fn line(v: &[Thing]) -> String {
    // (one more takes no more room than "and 1 more")
    let n = if v.len() <= 4 { v.len() } else { 3 };
    let names = v[..n].iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(if crate::i18n::is_arabic() { "، " } else { ", " });
    if v.len() > n { trn("fx.more", v.len() - n, &[&names]) } else { names }
}

/// Why a setting cannot be taken back alone, in a sentence.
pub fn why(r: &Refusal, names: &Names) -> String {
    match r {
        Refusal::Old => tr("fx.no_old").into(),
        Refusal::Packages => tr("fx.no_packages").into(),
        Refusal::Steps => tr("fx.no_steps").into(),
        Refusal::Shared(Some(id)) => trf("fx.no_shared", &[&names.setting(id, id)]),
        Refusal::Shared(None) => tr("fx.no_shared_some").into(),
        Refusal::Later => tr("fx.no_later").into(),
        Refusal::Changed => tr("fx.no_changed").into(),
        Refusal::Undone => tr("hist.undone").into(),
    }
}

/// The entries of a run, each thing once (the first has the value from before it).
pub fn entries(journal: &[Entry], run: &str) -> Vec<Entry> {
    let mut once = std::collections::HashSet::new();
    journal.iter().filter(|e| e.run == run && once.insert((e.kind.as_str(), e.key.as_str()))).cloned().collect()
}

/// The runs in effect, newest first, with what they did: for Home.
pub fn latest(most: usize) -> Vec<(String, Vec<Thing>)> {
    let (runs, journal, (undos, undone)) = (apply::runs(), apply::read_journal(), apply::undo_records());
    let names = Names::read();
    let gone = andalus_core::part::undone();
    // (a setting taken back alone is no change any more)
    let still = |r: &str| names.of(r, &entries(&journal, r)).into_iter().filter(|t| !t.setting.as_ref().is_some_and(|s| gone.contains(&(r.to_string(), s.clone())))).collect::<Vec<_>>();
    runs.into_iter().filter(|r| !undos.contains(r) && !undone.contains(r)).map(|r| (still(&r), r)).filter(|(v, _)| !v.is_empty()).take(most).map(|(v, r)| (r, v)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_are_named_by_what_they_did() {
        andalus_core::data::force_dir(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")));
        let rec = serde_json::json!({"run": "5", "plan": {"tweaks": [{"id": "less-motion", "name": "x"}, {"id": "gone-since", "name": "An old one"}], "apps": [{"id": "vlc", "name": "VLC"}], "remove": [{"package": "firefox"}]}});
        let n = Names {
            cat: Catalog::load().ok(),
            tweaks: andalus_core::tweaks::load().unwrap(),
            groups: BTreeMap::new(),
            records: [("5".to_string(), rec), ("6".into(), serde_json::json!({"run": "6", "plan": {}, "by": "night-light"}))].into(),
            undid: [("7".to_string(), ("5".to_string(), Some("less-motion".to_string())))].into(),
        };
        let v = n.of("5", &[]);
        assert_eq!(v.len(), 4);
        assert_eq!((v[0].setting.as_deref(), v[1].name.as_str(), v[2].setting.is_none()), (Some("less-motion"), "An old one", true));
        assert_ne!(v[0].name, "x", "the name the page has now");
        assert_eq!(n.of("6", &[])[0].name, tr("ev.night"));
        assert!(n.of("7", &[])[0].name.contains(&v[0].name));
        // nothing recorded: the kind, once
        let e = |k: &str| Entry::new("8", "kconfig", k, None);
        assert_eq!(n.of("8", &[e("a|b|c"), e("a|b|d")]).len(), 1);
        // four are all named, five are three and the rest
        let many = |k: usize| line(&(0..k).map(|i| thing(format!("n{i}"))).collect::<Vec<_>>());
        assert!(many(4).contains("n3"));
        assert!(many(5).contains("n2") && !many(5).contains("n3") && many(5).contains('2'), "{}", many(5));
    }
}
