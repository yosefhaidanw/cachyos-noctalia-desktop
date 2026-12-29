//! The desktop look (docs/14): sections, choice groups and presets from `data/appearance/*.toml`.
//!
//! Every option of a choice group is an ordinary [`Tweak`] (loaded by [`crate::tweaks::load`] from
//! the same files) with `choice = "<group>"`, so plan, check, journal, undo and the CLI work
//! unchanged. This module adds what the Look page needs around them:
//!
//! ```toml
//! [[section]]                 # a page section (Fonts, Window buttons, …)
//! id = "fonts"
//! name = "Fonts"
//! order = 1
//!
//! [[choice]]                  # a radio group inside a section
//! id = "ui-font"
//! section = "fonts"
//! name = "Interface font"
//! desktops = ["any"]          # kde | gtk | any
//!
//! [[preset]]                  # a card: one option per group (any group may be left out)
//! id = "andalus"
//! name = "Andalus"
//! picks = ["look-font-inter", …]
//! repo_only = false           # true: no AUR app may be needed (checked)
//! ```
use crate::catalog::{Catalog, Source};
use crate::l10n::{field, Lang};
use crate::system::System;
use crate::tweaks::{Action, Tweak};
use crate::{data, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub order: i32,
    /// a symbolic icon name for the UI
    #[serde(default)]
    pub icon: String,
    /// a section that is a tool, not choice groups: "export-import" = save the current picks to
    /// a file and load them again ([`Look::export`], [`Look::import`])
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tool: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub section: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// where the group works (kde, gtk, any; empty = any): the UI hides "kde" groups outside
    /// Plasma 6, the options themselves say `only_if = ["plasma6"]` for the engine
    #[serde(default)]
    pub desktops: Vec<String>,
    #[serde(default)]
    pub order: i32,
    /// presets leave this group alone (`false`: the boot splash, the Kvantum theme, …): none picks
    /// from it, and "KDE defaults" does not reset it
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub presets: bool,
    /// changing it needs the administrator password (the login screen, the boot splash)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub system: bool,
    /// changing it is slow (the boot splash rebuilds the boot image)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slow: bool,
    /// a font group whose value is what fontconfig picks for this pattern (`sans-serif:lang=ar`),
    /// not one file: older rules (the old dotfiles' `60-arabic-naskh.conf`) count too. The
    /// options are told apart by their preview `family`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fontconfig: String,
    /// live values the desktop no longer knows and replaces by its stock behaviour (a window
    /// switcher removed in Plasma 6: KWin shows its default grid): they read as the stock option
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stale: Vec<String>,
    /// a part only the Andalus desktop has (its taskbar): a stock Plasma has none, so there may be
    /// no stock option, "KDE defaults" leaves it alone, and a look is complete without it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shell: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// one option id per choice group it sets (groups left out keep their current value)
    #[serde(default)]
    pub picks: Vec<String>,
    /// no option may need an AUR app (checked by [`Look::problems`])
    #[serde(default)]
    pub repo_only: bool,
    #[serde(default)]
    pub order: i32,
    /// the same look by day or by night: the other preset's id ("" = there is none). Both set the
    /// same groups (checked)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pair: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub light: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    section: Vec<Section>,
    #[serde(default)]
    choice: Vec<Choice>,
    #[serde(default)]
    preset: Vec<Preset>,
    /// (the options: read by [`crate::tweaks::load`])
    #[serde(default, rename = "tweak")]
    _tweak: serde::de::IgnoredAny,
}

#[derive(Debug, Clone, Default)]
pub struct Look {
    /// in display order
    pub sections: Vec<Section>,
    /// in display order (section, then group order)
    pub choices: Vec<Choice>,
    pub presets: Vec<Preset>,
}

/// The live value of a choice group ([`Look::current`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Current {
    /// the option whose value is set now (None: a value no option sets, or nothing readable)
    pub option: Option<String>,
    /// the raw live value of the group's main setting (for "Custom: …"), when it is short text
    pub value: Option<String>,
}

/// A look option that is not in effect ([`Look::unmet`]).
#[derive(Debug, Clone)]
pub struct Unmet {
    pub id: String,
    pub name: crate::l10n::Arg,
    pub why: crate::l10n::Text,
    /// `why` is the setting that differs (a key, a file, a task), for the log: a page says in plain
    /// words that the setting was not taken over, and has this in its tooltip
    pub technical: bool,
}

const LAST: &str = "look-last.json";

/// Remember which look options a run set ([`last_set`]).
pub fn note_set(run: &str, ids: &[String]) {
    let _ = std::fs::write(crate::state::dir().join(LAST), serde_json::json!({ "run": run, "options": ids }).to_string());
}

/// The options the newest run with look options set (none once that run was undone).
pub fn last_set() -> Vec<String> {
    let Some(v) = std::fs::read(crate::state::dir().join(LAST)).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { return vec![] };
    if v["run"].as_str().is_none_or(|r| crate::apply::undo_records().1.contains(r)) {
        return vec![];
    }
    v["options"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|id| data::current_id("tweak", id).to_string())).collect()).unwrap_or_default()
}

/// The format version of [`Look::export`] files (`andalus_look = 1`).
pub const EXPORT_VERSION: u32 = 1;

pub fn load() -> Result<Look> {
    let mut l = Look::default();
    for p in data::tomls(&data::dir().join("appearance")) {
        let f: File = data::read_toml(&p)?;
        l.sections.extend(f.section);
        l.choices.extend(f.choice);
        l.presets.extend(f.preset);
    }
    l.sections.sort_by_key(|s| s.order);
    let sec_order = |id: &str| l.sections.iter().position(|s| s.id == id).unwrap_or(usize::MAX);
    let mut choices = std::mem::take(&mut l.choices);
    choices.sort_by_key(|c| (sec_order(&c.section), c.order));
    l.choices = choices;
    l.presets.sort_by_key(|p| p.order);
    Ok(l)
}

impl Section {
    pub fn name_in(&self, l: Lang) -> &str {
        field(l, "look_section", &self.id, "name", &self.name)
    }
    pub fn description_in(&self, l: Lang) -> &str {
        field(l, "look_section", &self.id, "description", &self.description)
    }
}

impl Choice {
    pub fn name_in(&self, l: Lang) -> &str {
        field(l, "look_choice", &self.id, "name", &self.name)
    }
    pub fn description_in(&self, l: Lang) -> &str {
        field(l, "look_choice", &self.id, "description", &self.description)
    }
    /// Only for KDE Plasma 6.
    pub fn kde_only(&self) -> bool {
        self.desktops.iter().all(|d| d == "kde") && !self.desktops.is_empty()
    }
}

impl Preset {
    pub fn name_in(&self, l: Lang) -> &str {
        field(l, "look_preset", &self.id, "name", &self.name)
    }
    pub fn description_in(&self, l: Lang) -> &str {
        field(l, "look_preset", &self.id, "description", &self.description)
    }
}

/// The option of a `fontconfig` group in effect: the family `fc-match` gives for the pattern,
/// matched against the options' preview `family`.
fn fontconfig_current(pattern: &str, opts: &[&Tweak]) -> Current {
    let fam = crate::system::output("fc-match", &["-f", "%{family[0]}", pattern], 5).map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
    let Some(fam) = fam else { return Current { option: None, value: None } };
    Current { option: option_for_family(&fam, opts), value: Some(fam) }
}

fn option_for_family(fam: &str, opts: &[&Tweak]) -> Option<String> {
    opts.iter().find(|o| o.preview.as_ref().and_then(|p| p.values.get("family")).is_some_and(|f| f.eq_ignore_ascii_case(fam))).map(|o| o.id.clone())
}

/// Is a look option (or group) shown on this desktop? `plasma` = [`crate::tweaks::plasma6`].
pub fn shown(desktops: &[String], plasma: bool) -> bool {
    plasma || desktops.is_empty() || desktops.iter().any(|d| d != "kde")
}

impl Look {
    pub fn section(&self, id: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.id == id)
    }

    pub fn choice(&self, id: &str) -> Option<&Choice> {
        self.choices.iter().find(|c| c.id == id)
    }

    pub fn preset(&self, id: &str) -> Option<&Preset> {
        let id = data::current_id("look_preset", id);
        self.presets.iter().find(|p| p.id == id)
    }

    /// The groups of a section, in display order.
    pub fn choices_in(&self, section: &str) -> Vec<&Choice> {
        self.choices.iter().filter(|c| c.section == section).collect()
    }

    /// The options of a group, in data order.
    pub fn options<'a>(&self, choice: &str, tweaks: &'a [Tweak]) -> Vec<&'a Tweak> {
        tweaks.iter().filter(|t| t.choice.as_deref() == Some(choice)).collect()
    }

    /// The stock option of a group (`default = true`).
    pub fn default_option<'a>(&self, choice: &str, tweaks: &'a [Tweak]) -> Option<&'a Tweak> {
        self.options(choice, tweaks).into_iter().find(|t| t.default)
    }

    /// A preset's option ids ("keep" style presets have none).
    pub fn picks(&self, preset: &str) -> Result<Vec<String>> {
        self.preset(preset).map(|p| p.picks.clone()).ok_or_else(|| format!("unknown look preset '{preset}'"))
    }

    /// Display position of a group (for ordering a run: GTK theme before icons, …).
    pub fn choice_rank(&self, choice: &str) -> usize {
        self.choices.iter().position(|c| c.id == choice).unwrap_or(usize::MAX)
    }

    /// Which option of a group is in effect now, read live. The group's *main setting* is the first
    /// action of its first option that names one ([`Action::target`]); every option is compared on
    /// the action with that same target. An option whose every check passes wins over a match on
    /// the main setting alone (two options may share it).
    pub fn current(&self, choice: &str, tweaks: &[Tweak], sys: &System) -> Current {
        let opts = self.options(choice, tweaks);
        if let Some(pattern) = self.choice(choice).map(|c| c.fontconfig.as_str()).filter(|p| !p.is_empty()) {
            return fontconfig_current(pattern, &opts);
        }
        // the group's main setting: the first action of the strongest kind (the colours option
        // "from the wallpaper" starts with a template, its colour scheme is what tells them apart)
        let rank = |a: &Action| match a {
            Action::Theme { .. } | Action::LoginScreen { .. } | Action::Plymouth { .. } => 0,
            Action::Font { .. } => 1,
            Action::Kconfig { .. } => 2,
            Action::Gsettings { .. } => 3,
            Action::KconfigUnset { .. } => 4,
            Action::Keyfile { .. } => 5,
            Action::Template { .. } | Action::RemoveFile { .. } => 6,
            Action::Shell { .. } => 7,
            Action::DefaultApp { .. } => 8,
            _ => 9,
        };
        let main = opts.first().and_then(|o| o.actions.iter().filter(|a| a.target().is_some() && rank(a) < 9).min_by_key(|a| rank(a)));
        let Some(main) = main else {
            return Current { option: None, value: None };
        };
        let target = main.target();
        let live = main.live_value();
        let value = live.clone().filter(|v| v.len() <= 80 && !v.contains('\n'));
        let matching: Vec<&Tweak> = opts
            .iter()
            .copied()
            .filter(|o| o.actions.iter().any(|a| a.target() == target && a.wanted_value().is_some() && a.wanted_value() == live))
            .collect();
        // the name of a theme that is not here: what an installation that failed has left
        let matching: Vec<&Tweak> = matching.into_iter().filter(|o| o.missing_part().is_none()).collect();
        let option = match matching.len() {
            0 => live.as_deref().and_then(|l| self.stale_option(choice, l, tweaks)),
            1 => Some(matching[0].id.clone()),
            _ => matching.iter().find(|o| o.state(sys) == crate::tweaks::TweakState::Applied).or(matching.first()).map(|o| o.id.clone()),
        };
        Current { option, value }
    }

    /// A live value the desktop no longer knows (the group's `stale` list) means its stock option.
    pub fn stale_option(&self, choice: &str, live: &str, tweaks: &[Tweak]) -> Option<String> {
        self.choice(choice).filter(|c| c.stale.iter().any(|s| s == live))?;
        self.default_option(choice, tweaks).map(|o| o.id.clone())
    }

    /// The preset whose every pick is in effect now (None: custom). `current` = the result of
    /// [`Look::current`] per group (pass what the UI already read).
    pub fn current_preset(&self, current: &BTreeMap<String, Current>, tweaks: &[Tweak]) -> Option<&Preset> {
        self.presets.iter().filter(|p| !p.picks.is_empty()).find(|p| {
            p.picks.iter().all(|id| {
                let Some(t) = tweaks.iter().find(|t| &t.id == id) else { return false };
                let Some(c) = &t.choice else { return false };
                if self.choice(c).is_some_and(|g| g.shell) && current.get(c).is_none_or(|x| x.option.is_none() && x.value.is_none()) {
                    return true; // no such taskbar here
                }
                current.get(c).and_then(|x| x.option.as_deref()) == Some(id.as_str())
            })
        })
    }

    /// What of these options is not in effect, and why: after a run every part is looked at again,
    /// as the desktop has it now. Options that cannot apply here say that instead. `sys` must be
    /// probed after the changes.
    pub fn unmet(&self, ids: &[String], tweaks: &[Tweak], sys: &System) -> Vec<Unmet> {
        use crate::tweaks::TweakState;
        let one = |id: &String| -> Option<Unmet> {
            let t = tweaks.iter().find(|t| &t.id == id && t.choice.is_some())?;
            let mut technical = false;
            let why = match t.missing_part() {
                Some(p) => t!("unmet_missing", "{} is not installed", p.split_once(':').map_or(p, |x| x.1)),
                None => match t.state(sys) {
                    TweakState::Applied | TweakState::Unknown(_) => return None,
                    TweakState::Needed(v) => {
                        technical = true;
                        v.into_iter().next()?
                    }
                    TweakState::Unavailable(v) => v.into_iter().next()?,
                    TweakState::NotApplicable(p) => t!("needs_pkgs", "needs {}", p.join(", ")),
                },
            };
            Some(Unmet { id: t.id.clone(), name: crate::l10n::Arg::data("tweak", &t.id, "name", &t.name), why, technical })
        };
        // (each option starts a few small programs: side by side)
        std::thread::scope(|s| {
            let hs: Vec<_> = ids.iter().map(|id| s.spawn(move || one(id))).collect();
            hs.into_iter().filter_map(|h| h.join().ok().flatten()).collect()
        })
    }

    /// "Export my look" (konsave-like, but only Andalus's own choices): a TOML file with the
    /// option in effect in every group, read live. Groups set by hand to a value no option sets
    /// are listed under `[custom]` for information (an import skips them).
    pub fn export(&self, tweaks: &[Tweak], sys: &System) -> String {
        let mut picks = vec![];
        let mut custom = vec![];
        // (what helps a person's eyes is not a look to pass on)
        for c in self.choices.iter().filter(|c| c.section != "access") {
            let now = self.current(&c.id, tweaks, sys);
            match (now.option, now.value) {
                (Some(o), _) => picks.push((o, c.name.replace('\n', " "))),
                (None, Some(v)) if !v.is_empty() => custom.push((c.id.clone(), v)),
                _ => {}
            }
        }
        let mut out = String::from("# Andalus desktop look (andalus look export).\n# Put it back, on this PC or another: andalus look import <this file>\n\n");
        out.push_str(&format!("andalus_look = {EXPORT_VERSION}\npicks = [\n"));
        for (o, name) in &picks {
            out.push_str(&format!("  {},  # {name}\n", toml::Value::String(o.clone())));
        }
        out.push_str("]\n");
        if !custom.is_empty() {
            out.push_str("\n# set by hand to a value no option sets (not imported)\n[custom]\n");
            for (g, v) in custom {
                out.push_str(&format!("{g} = {}\n", toml::Value::String(v)));
            }
        }
        out
    }

    /// Read an exported look: the option ids to apply (one per group, data order), and warnings
    /// for ids this version does not know (skipped). A file that is not an export, or names two
    /// options of one group, is an error.
    pub fn import(&self, text: &str, tweaks: &[Tweak]) -> Result<(Vec<String>, Vec<String>)> {
        #[derive(Deserialize)]
        struct Export {
            andalus_look: u32,
            #[serde(default)]
            picks: Vec<String>,
        }
        let e: Export = toml::from_str(text).map_err(|e| format!("not an Andalus look file: {e}"))?;
        if e.andalus_look != EXPORT_VERSION {
            return Err(format!("look file version {} (this Andalus reads {EXPORT_VERSION})", e.andalus_look));
        }
        let mut ids: Vec<String> = vec![];
        let mut groups = BTreeSet::new();
        let mut warnings = vec![];
        for id in e.picks {
            // (a look saved by an older Andalus)
            let id = data::current_id("tweak", &id).to_string();
            match tweaks.iter().find(|t| t.id == id).and_then(|t| t.choice.clone()) {
                Some(c) if self.choice(&c).is_some() => {
                    if !groups.insert(c.clone()) {
                        return Err(format!("the look file picks two options of the group '{c}'"));
                    }
                    ids.push(id);
                }
                _ => warnings.push(format!("unknown look option '{id}' (skipped)")),
            }
        }
        if ids.is_empty() {
            return Err("the look file picks nothing".into());
        }
        ids.sort_by_key(|id| tweaks.iter().find(|t| &t.id == id).and_then(|t| t.choice.as_deref()).map_or(usize::MAX, |c| self.choice_rank(c)));
        Ok((ids, warnings))
    }

    /// Consistency problems (empty = fine): unknown sections and groups, groups without exactly
    /// one default or with fewer than two options, presets with unknown or two options of one
    /// group, `repo_only` presets that need the AUR, look options outside a group.
    pub fn problems(&self, tweaks: &[Tweak], cat: &Catalog) -> Vec<String> {
        let mut v = vec![];
        let mut ids = BTreeSet::new();
        for s in &self.sections {
            if !ids.insert(format!("s:{}", s.id)) {
                v.push(format!("duplicate look section '{}'", s.id));
            }
            let groups = self.choices_in(&s.id).len();
            match s.tool.as_str() {
                "" if groups == 0 => v.push(format!("section {}: no choice groups", s.id)),
                "" => {}
                "export-import" if groups == 0 => {}
                "export-import" => v.push(format!("section {}: a tool section has no choice groups", s.id)),
                t => v.push(format!("section {}: unknown tool '{t}'", s.id)),
            }
        }
        for c in &self.choices {
            if !ids.insert(format!("c:{}", c.id)) {
                v.push(format!("duplicate choice group '{}'", c.id));
            }
            if self.section(&c.section).is_none() {
                v.push(format!("choice {}: unknown section '{}'", c.id, c.section));
            }
            let opts = self.options(&c.id, tweaks);
            if opts.len() < 2 {
                v.push(format!("choice {}: {} option(s), needs at least 2", c.id, opts.len()));
            }
            let defaults = opts.iter().filter(|t| t.default).count();
            if defaults != 1 && !(c.shell && defaults == 0) {
                v.push(format!("choice {}: {defaults} default options, needs exactly 1", c.id));
            }
            for o in &opts {
                for f in &o.fallback {
                    if o.parts.is_empty() || !opts.iter().any(|x| x.id == *f && x.id != o.id) {
                        v.push(format!("{}: '{f}' cannot stand in for it", o.id));
                    }
                }
                if !c.fontconfig.is_empty() && o.preview.as_ref().and_then(|p| p.values.get("family")).is_none() {
                    v.push(format!("{}: an option of the fontconfig group {} needs a preview family", o.id, c.id));
                }
                if c.kde_only() && !o.only_if.iter().any(|x| x == "plasma6") {
                    v.push(format!("{}: a KDE-only group's option needs only_if = [\"plasma6\"]", o.id));
                }
                let sys_opt = o.actions.iter().any(|a| matches!(a, Action::LoginScreen { .. } | Action::Plymouth { .. }));
                if c.system != sys_opt {
                    v.push(format!("{}: group {} says system = {}, but the option {} the login screen or boot splash", o.id, c.id, c.system, if sys_opt { "changes" } else { "does not change" }));
                }
            }
        }
        for t in tweaks {
            if let Some(c) = &t.choice {
                if self.choice(c).is_none() {
                    v.push(format!("{}: unknown choice group '{c}'", t.id));
                }
                if t.category != "look" {
                    v.push(format!("{}: a look option needs category = \"look\"", t.id));
                }
            } else if t.default {
                v.push(format!("{}: `default` outside a choice group", t.id));
            }
        }
        for p in &self.presets {
            if !ids.insert(format!("p:{}", p.id)) {
                v.push(format!("duplicate look preset '{}'", p.id));
            }
            let mut groups = BTreeSet::new();
            if !p.pair.is_empty() {
                let groups = |p: &Preset| -> BTreeSet<String> { p.picks.iter().filter_map(|id| tweaks.iter().find(|t| &t.id == id)?.choice.clone()).collect() };
                match self.preset(&p.pair) {
                    None => v.push(format!("preset {}: unknown pair '{}'", p.id, p.pair)),
                    Some(o) if o.pair != p.id || o.light == p.light => v.push(format!("preset {}: '{}' is not its other half", p.id, o.id)),
                    Some(o) => {
                        let (a, b) = (groups(p), groups(o));
                        v.extend(a.symmetric_difference(&b).map(|g| format!("presets {} and {}: only one sets '{g}'", p.id, o.id)));
                    }
                }
            }
            for id in &p.picks {
                let Some(t) = tweaks.iter().find(|t| &t.id == id) else {
                    v.push(format!("preset {}: unknown option '{id}'", p.id));
                    continue;
                };
                let Some(c) = &t.choice else {
                    v.push(format!("preset {}: '{id}' is not a look option", p.id));
                    continue;
                };
                if !groups.insert(c.clone()) {
                    v.push(format!("preset {}: two options of group '{c}'", p.id));
                }
                if self.choice(c).is_some_and(|g| !g.presets) {
                    v.push(format!("preset {}: group '{c}' is left out of presets", p.id));
                }
                if p.repo_only {
                    for a in &t.requires_apps {
                        if cat.app(a).is_some_and(|x| x.source == Source::Aur) {
                            v.push(format!("preset {} is repo_only, but {id} needs the AUR app '{a}'", p.id));
                        }
                    }
                }
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_look_is_consistent() {
        let l = load().expect("appearance loads");
        let t = crate::tweaks::load().expect("tweaks load");
        let cat = Catalog::load().expect("catalog");
        assert_eq!(l.problems(&t, &cat), Vec::<String>::new());
        assert!(l.sections.len() >= 8 && l.choices.len() >= 15, "{} sections, {} groups", l.sections.len(), l.choices.len());
        for id in ["andalus", "andalus-light", "windows", "macos", "kde", "keep"] {
            assert!(l.preset(id).is_some(), "preset {id}");
        }
        assert!(l.picks("keep").unwrap().is_empty(), "keep current changes nothing");
        // "KDE defaults" is exactly every group's stock option
        let kde: BTreeSet<String> = l.picks("kde").unwrap().into_iter().collect();
        let defaults: BTreeSet<String> = l.choices.iter().filter(|c| c.presets && !c.shell).filter_map(|c| l.default_option(&c.id, &t)).map(|o| o.id.clone()).collect();
        assert_eq!(kde, defaults);
        // the Andalus preset sets every group
        let andalus: BTreeSet<String> = l.picks("andalus").unwrap().iter().filter_map(|id| t.iter().find(|x| &x.id == id)?.choice.clone()).collect();
        let all: BTreeSet<String> = l.choices.iter().filter(|c| c.presets).map(|c| c.id.clone()).collect();
        assert_eq!(andalus, all, "the Andalus preset picks one option of every group presets may set");
    }

    /// relative luminance contrast (WCAG 2) of two "r,g,b" colours
    fn contrast(a: &str, b: &str) -> f64 {
        let l = |c: &str| {
            let v: Vec<f64> = c.split(',').map(|x| x.trim().parse::<f64>().unwrap() / 255.0).map(|x| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }).collect();
            0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]
        };
        let (a, b) = (l(a), l(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Our own colours: every text colour is readable on every background it is drawn on.
    #[test]
    fn our_colour_schemes_are_readable() {
        let d = crate::data::dir().join("appearance/templates");
        for f in ["AndalusDark.colors", "AndalusLight.colors", "konsole-andalus.colorscheme", "konsole-andalus-light.colorscheme"] {
            let text = std::fs::read_to_string(d.join(f)).unwrap();
            let mut m: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
            let mut sec = String::new();
            for l in text.lines() {
                if l.starts_with('[') {
                    sec = l.to_string();
                } else if let Some((k, v)) = l.split_once('=') {
                    m.entry(sec.clone()).or_default().insert(k.into(), v.into());
                }
            }
            let mut n = 0;
            for (name, s) in &m {
                if name.starts_with("[Colors:") {
                    for bg in ["BackgroundNormal", "BackgroundAlternate"] {
                        for (k, fg) in s.iter().filter(|(k, _)| k.starts_with("Foreground")) {
                            let want = if k == "ForegroundNormal" && !name.contains("Selection") { 7.0 } else { 4.5 };
                            let c = contrast(fg, &s[bg]);
                            assert!(c >= want, "{f} {name} {k} on {bg}: {c:.2}, wants {want}");
                            n += 1;
                        }
                    }
                } else if name.starts_with("[Color") && !name.contains("Color0") && !name.contains("ColorEffects") && f.contains("light") {
                    let c = contrast(&s["Color"], &m["[Background]"]["Color"]);
                    assert!(c >= 4.5, "{f} {name}: {c:.2}");
                    n += 1;
                }
            }
            if let Some(fg) = m.get("[Foreground]") {
                assert!(contrast(&fg["Color"], &m["[Background]"]["Color"]) >= 7.0, "{f}");
                n += 1;
            }
            if let Some(w) = m.get("[WM]") {
                assert!(contrast(&w["activeForeground"], &w["activeBackground"]) >= 7.0 && contrast(&w["inactiveForeground"], &w["inactiveBackground"]) >= 4.5, "{f}: title bars");
            }
            assert!(n > 0, "{f}: nothing was checked");
        }
    }

    /// Light and dark Andalus differ in exactly the groups that have a light side.
    #[test]
    fn the_light_half_is_light_everywhere() {
        let l = load().unwrap();
        let t = crate::tweaks::load().unwrap();
        let by = |p: &str| -> BTreeMap<String, String> { l.picks(p).unwrap().into_iter().map(|id| (t.iter().find(|x| x.id == id).unwrap().choice.clone().unwrap(), id)).collect() };
        let (dark, light) = (by("andalus"), by("andalus-light"));
        let differ: BTreeSet<&str> = dark.iter().filter(|(g, id)| light[*g] != **id).map(|(g, _)| g.as_str()).collect();
        assert_eq!(differ, BTreeSet::from(["colors", "gtk-theme", "icons", "konsole-profile"]));
        for (p, want) in [(&dark, "dark"), (&light, "light")] {
            let gtk = t.iter().find(|x| x.id == p["gtk-theme"]).unwrap();
            assert!(gtk.actions.iter().any(|a| matches!(a, Action::Shell { set, value } if set == "mode" && value == want)), "the GTK option carries Noctalia's mode");
        }
    }

    #[test]
    fn export_and_import_round_trip() {
        let l = load().unwrap();
        let t = crate::tweaks::load().unwrap();
        let mut text = String::from("andalus_look = 1\npicks = [\n");
        for id in l.picks("macos").unwrap() {
            text.push_str(&format!("  \"{id}\",  # x\n"));
        }
        text.push_str("  \"look-from-the-future\",\n]\n[custom]\nicons = \"Papirus-Dark\"\n");
        let (ids, w) = l.import(&text, &t).unwrap();
        let want: BTreeSet<String> = l.picks("macos").unwrap().into_iter().collect();
        assert_eq!(ids.iter().cloned().collect::<BTreeSet<_>>(), want);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(l.import("andalus_look = 2\npicks = [\"look-font-inter\"]\n", &t).is_err());
        assert!(l.import("picks = []\n", &t).is_err());
        assert!(l.import("andalus_look = 1\npicks = [\"look-font-inter\", \"look-font-noto\"]\n", &t).is_err(), "two of one group");
        assert!(l.import("andalus_look = 1\npicks = [\"kde-desktop-basics\"]\n", &t).is_err(), "not a look option");
        let (ids, w) = l.import("andalus_look = 1\npicks = [\"look-buttons-macos\"]\n", &t).unwrap();
        assert_eq!((ids, w.len()), (vec!["look-buttons-windows-plain".to_string()], 0), "the old left layout becomes the right one");
        // what export writes is what import reads (the live values here are whatever this PC has)
        let s = crate::system::System::default();
        let out = l.export(&t, &s);
        assert!(out.starts_with("# Andalus desktop look"));
        let parsed: toml::Value = toml::from_str(&out).unwrap();
        assert_eq!(parsed["andalus_look"].as_integer(), Some(1));
    }

    #[test]
    fn the_arabic_font_is_read_from_fontconfig() {
        let l = load().unwrap();
        let t = crate::tweaks::load().unwrap();
        assert_eq!(l.choice("arabic-font").unwrap().fontconfig, "sans-serif:lang=ar");
        let opts = l.options("arabic-font", &t);
        assert_eq!(option_for_family("Noto Naskh Arabic", &opts).as_deref(), Some("look-arabic-naskh"));
        assert_eq!(option_for_family("noto sans arabic", &opts).as_deref(), Some("look-arabic-noto-sans"));
        assert_eq!(option_for_family("DejaVu Sans", &opts), None);
    }

    /// Alt+Tab (data/appearance/switcher.toml): every layout Plasma 6.8 ships, once; the
    /// kdeplasma-addons ones install it; the presets pick what their names promise; a removed
    /// layout reads as KWin's fallback, the grid.
    #[test]
    fn window_switcher_wiring() {
        use crate::tweaks::Action;
        let l = load().unwrap();
        let t = crate::tweaks::load().unwrap();
        let opts = l.options("window-switcher", &t);
        let mut layouts = BTreeSet::new();
        for o in &opts {
            let mut value = None;
            for a in &o.actions {
                match a {
                    Action::Kconfig { file, group, key, value: v } if file == "kwinrc" && key == "LayoutName" => {
                        assert_eq!(group.list(), vec!["TabBox".to_string()], "{}", o.id);
                        value = Some(v.clone());
                    }
                    Action::Packages { install, .. } => assert_eq!(install, &vec!["kdeplasma-addons".to_string()], "{}", o.id),
                    _ => panic!("{}: unexpected action {a:?}", o.id),
                }
            }
            let v = value.unwrap_or_else(|| panic!("{} sets no LayoutName", o.id));
            // thumbnail_grid comes with KWin itself, the others with kdeplasma-addons
            let addons = o.actions.iter().any(|a| matches!(a, Action::Packages { .. }));
            assert_eq!(addons, v != "thumbnail_grid", "{}: kdeplasma-addons", o.id);
            assert!(layouts.insert(v.clone()), "{v} twice");
            assert_eq!(o.default, v == "thumbnail_grid", "{}: KWin's default is the grid", o.id);
        }
        let shipped: BTreeSet<String> = ["thumbnail_grid", "big_icons", "compact", "sidebar", "coverswitch", "flipswitch"].map(String::from).into();
        assert_eq!(layouts, shipped);
        for (g, key, values) in [("switcher-windows", "DesktopMode", ["1", "0"]), ("switcher-highlight", "HighlightWindows", ["true", "false"])] {
            let got: Vec<String> = l
                .options(g, &t)
                .iter()
                .flat_map(|o| o.actions.iter())
                .filter_map(|a| match a {
                    Action::Kconfig { file, key: k, value, .. } if file == "kwinrc" && k == key => Some(value.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(got, values.map(String::from).to_vec(), "{g}");
        }
        let pick = |preset: &str, group: &str| l.picks(preset).unwrap().into_iter().find(|id| t.iter().any(|x| &x.id == id && x.choice.as_deref() == Some(group)));
        assert_eq!(pick("windows", "window-switcher").as_deref(), Some("look-switcher-grid"));
        assert_eq!(pick("macos", "window-switcher").as_deref(), Some("look-switcher-icons"));
        assert_eq!(pick("andalus", "window-switcher").as_deref(), Some("look-switcher-cover"));
        assert_eq!(pick("kde", "window-switcher").as_deref(), Some("look-switcher-grid"));
        // CachyOS's kdedefaults still name the Breeze switcher removed in Plasma 6
        assert_eq!(l.stale_option("window-switcher", "org.kde.breeze.desktop", &t).as_deref(), Some("look-switcher-grid"));
        assert_eq!(l.stale_option("window-switcher", "some.store.switcher", &t), None, "an installed store layout stays itself");
        assert_eq!(l.stale_option("switcher-windows", "org.kde.breeze.desktop", &t), None);
        assert!(!l.choice("window-switcher").unwrap().stale.iter().any(|s| layouts.contains(s)), "a stale value is never a shipped layout");
    }

    #[test]
    fn a_kde_only_group_is_hidden_elsewhere() {
        assert!(shown(&[], false) && shown(&["any".into()], false) && shown(&["gtk".into()], false));
        assert!(!shown(&["kde".into()], false) && shown(&["kde".into()], true));
    }
}

#[cfg(test)]
mod data_tests {
    use super::*;
    use crate::tweaks::OneOrMany;
    use std::collections::BTreeMap;

    fn get<'a>(t: &'a [Tweak], id: &str) -> &'a Tweak {
        t.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("tweak {id}"))
    }

    #[test]
    fn the_desktop_page_tweaks_equal_their_look_options() {
        let t = crate::tweaks::load().unwrap();
        for (plain, opt) in [("arabic-font", "look-arabic-naskh"), ("gtk-apps-match", "look-gtk-adw-dark")] {
            let a: Vec<String> = get(&t, plain).actions.iter().map(Action::dedup_key).collect();
            let b: Vec<String> = get(&t, opt).actions.iter().map(Action::dedup_key).collect();
            assert_eq!(a, b, "{plain} and {opt} drifted apart");
        }
    }

    /// What the Andalus look (its preset + the KDE basics) writes: KDE keys and GSettings, with the
    /// `font` and `theme` actions expanded the way they apply.
    fn andalus_values(t: &[Tweak]) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
        let l = load().unwrap();
        let mut ids = l.picks("andalus").unwrap();
        ids.push("kde-desktop-basics".into());
        let (mut kde, mut gtk) = (BTreeMap::new(), BTreeMap::new());
        let size = 10;
        for id in &ids {
            for a in &get(t, id).actions {
                match a {
                    Action::Kconfig { file, group, key, value } => {
                        kde.insert(format!("{file}|{}|{key}", group.list().join("/")), value.clone());
                    }
                    Action::Gsettings { schema, key, value } => {
                        gtk.insert(format!("{schema}|{key}"), value.clone());
                    }
                    Action::Font { role, family, .. } if !family.is_empty() => {
                        let (keys, gkey, _, _) = crate::settings::font_role(role).unwrap();
                        for k in keys {
                            kde.insert(format!("kdeglobals|{}|{}", k.group, k.key), crate::settings::qt_font_string(family, (size + k.offset) as u32, k.weight));
                        }
                        gtk.insert(format!("org.gnome.desktop.interface|{gkey}"), crate::settings::gtk_font_string(family, size as u32));
                    }
                    Action::Theme { kind, name, size } => {
                        let (f, g, k, _) = crate::settings::theme_kind(kind).unwrap();
                        if !name.is_empty() {
                            kde.insert(format!("{f}|{g}|{k}"), name.clone());
                        }
                        if *size > 0 {
                            kde.insert("kcminputrc|Mouse|cursorSize".into(), size.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        let _ = OneOrMany::One(String::new());
        (kde, gtk)
    }

    #[test]
    fn the_andalus_preset_sets_every_key_of_kde_settings_sh() {
        let t = crate::tweaks::load().unwrap();
        let (kde, gtk) = andalus_values(&t);
        let sh = std::fs::read_to_string(crate::data::dir().join("tasks/kde-settings.sh")).unwrap();
        let font = "Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1";
        // a double-quoted shell string: up to the first unescaped quote, \" unescaped
        let block = |name: &str| -> Vec<String> {
            let start = sh.find(&format!("{name}=\"")).unwrap() + name.len() + 2;
            let b = sh.as_bytes();
            let mut end = start;
            while !(b[end] == b'"' && b[end - 1] != b'\\') {
                end += 1;
            }
            sh[start..end].replace("\\\"", "\"").lines().map(|l| l.replace("$FONT", font)).filter(|l| !l.trim().is_empty()).collect()
        };
        let mut missing = vec![];
        for l in block("KEYS") {
            let f: Vec<&str> = l.splitn(4, '|').collect();
            let k = format!("{}|{}|{}", f[0], f[1], f[2]);
            if kde.get(&k).map(String::as_str) != Some(f[3]) {
                missing.push(format!("{l}   (preset: {:?})", kde.get(&k)));
            }
        }
        // GSET: quoted values inside the shell double quotes
        let start = sh.find("GSET=\"").unwrap() + 6;
        let end = start + sh[start..].find("\"\n").unwrap();
        for l in sh[start..end].lines() {
            let f: Vec<&str> = l.splitn(3, '|').collect();
            let k = format!("{}|{}", f[0], f[1]);
            if gtk.get(&k).map(String::as_str) != Some(f[2]) {
                missing.push(format!("{l}   (preset: {:?})", gtk.get(&k)));
            }
        }
        assert!(missing.is_empty(), "kde-settings.sh writes keys the Andalus look does not:\n  {}", missing.join("\n  "));
    }

    #[test]
    fn a_profile_expands_its_look_and_named_picks_win() {
        let t = crate::tweaks::load().unwrap();
        let l = load().unwrap();
        let mut w = vec![];
        // the Andalus desktop includes the Andalus look; Papirus chosen by hand replaces its icons
        let p = crate::profile::Profile { name: "t".into(), tweaks: vec!["look-icons-papirus".into(), "andalus-desktop".into()], ..Default::default() };
        let ids = crate::plan::expand_tweaks(&p, &t, &mut w).unwrap();
        assert!(ids.contains(&"look-icons-papirus".to_string()) && !ids.contains(&"look-icons-andalus".to_string()), "{ids:?}");
        assert!(ids.contains(&"look-deco-klassy".to_string()) && ids.contains(&"kde-desktop-basics".to_string()));
        let pos = |id: &str| ids.iter().position(|x| x == id).unwrap();
        assert!(pos("look-gtk-adw-dark") < pos("andalus-desktop") && pos("kde-desktop-basics") < pos("andalus-desktop"), "includes before the bundle");
        assert!(pos("look-font-inter") < pos("look-icons-papirus"), "look options in group order");
        assert_eq!(ids.iter().filter(|i| t.iter().any(|x| &x.id == *i && x.choice.as_deref() == Some("icons"))).count(), 1);
        assert!(w.is_empty());
        // a look preset in the profile, and two named options of one group: the last wins, with a warning
        let p = crate::profile::Profile { name: "t".into(), look: Some("windows".into()), tweaks: vec!["look-icons-breeze".into(), "look-icons-fluent".into()], ..Default::default() };
        let ids = crate::plan::expand_tweaks(&p, &t, &mut w).unwrap();
        assert!(ids.contains(&"look-icons-fluent".to_string()) && !ids.contains(&"look-icons-breeze".to_string()) && !ids.contains(&"look-icons-papirus".to_string()));
        assert_eq!(w.len(), 1);
        assert_eq!(ids.len(), l.picks("windows").unwrap().len());
    }
}
