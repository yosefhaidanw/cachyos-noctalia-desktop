//! What the Studio remembers between runs: `~/.config/andalus/studio.json` (language, appearance,
//! whether the first-run setup finished) and `~/.config/andalus/last-profile.toml` (the profile last applied,
//! which the dashboard compares the machine against).
use andalus_core::keep;
use andalus_core::profile::Profile;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    /// "en" or "ar"
    #[serde(default)]
    pub language: String,
    /// the setup wizard ran through Apply at least once
    #[serde(default)]
    pub setup_done: bool,
    /// "light", "dark", "ember" (black and red), "peridot" (black and green) or "system" (the default, also when empty)
    #[serde(default)]
    pub appearance: String,
    /// the kind of PC the user picked (shape::Shape); empty = found by itself
    #[serde(default)]
    pub shape: String,
    /// the card for people from Windows on the home page was put away
    #[serde(default)]
    pub windows_hidden: bool,
    /// where things are since 0.18: the card on the home page was read (a new one never sees it)
    #[serde(default)]
    pub order_known: bool,
    /// what is at hand on the home page (none: the first six there are)
    #[serde(default)]
    pub hand: Vec<String>,
    /// "Begin here" on the home page: the lines that were pressed; "all": it has ended
    #[serde(default)]
    pub begun: Vec<String>,
    /// failed services the person does not want to hear of
    #[serde(default)]
    pub hushed: Vec<String>,
    /// how full the system's disk was: day since 1970 -> bytes in use, of the last two weeks
    #[serde(default)]
    pub disk_days: std::collections::BTreeMap<i64, u64>,
    /// the suggestions on the home page
    #[serde(default)]
    pub suggest: crate::suggest::Suggest,
    /// Get apps: the cards that were put away, for good
    #[serde(default)]
    pub wishes_away: Vec<String>,
    /// the answers in the first setup, until it was carried out
    #[serde(default)]
    pub tour: crate::tour::Tour,
    /// Games → Will my game run? may ask Steam and ProtonDB (off until the person turns it on)
    #[serde(default)]
    pub games_online: bool,
    /// Games: where the line goes was shown once after Copy
    #[serde(default)]
    pub paste_shown: bool,
    /// the parts that were opened last, the newest first (order.rs: their ids, nothing else)
    #[serde(default)]
    pub last: Vec<String>,
    /// Games: "see which games run" was put away
    #[serde(default)]
    pub games_look_gone: bool,
    /// Games: what was chosen for the line of one game
    #[serde(default)]
    pub game_line: crate::pages::launch::Opts,
    /// the lab in Games (pages/lab.rs)
    #[serde(default)]
    pub lab: Lab,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lab {
    /// it is shown; nobody hears of it before
    #[serde(default)]
    pub on: bool,
    /// where Cheat Engine is
    #[serde(default)]
    pub engine: String,
    /// each game's table, by the game's number
    #[serde(default)]
    pub tables: std::collections::BTreeMap<String, Table>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub path: String,
    /// what the file was when it was chosen (andalus_core::lab::mark)
    #[serde(default)]
    pub mark: String,
    /// the game's version it is used with although it was made for another one
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub despite: String,
}

pub fn dir() -> PathBuf {
    match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v).join("andalus"),
        None => andalus_core::data::home().join(".config/andalus"),
    }
}

/// So many are remembered (the search shows five, without the open one).
const LAST: usize = 6;

impl Settings {
    pub fn opened(&mut self, part: &str) {
        self.last.retain(|p| p != part);
        self.last.insert(0, part.into());
        self.last.truncate(LAST);
    }

    /// A file that cannot be read is kept aside, and said ([`listen`]).
    pub fn load() -> Settings {
        let (s, bad) = Settings::from(&dir());
        if let Some(bad) = bad {
            // (the next start must not take an old user for a new one, who has no file)
            if bad.kept.is_some() {
                s.save();
            }
            tell(Trouble::Damaged(bad));
        }
        s
    }

    fn from(dir: &std::path::Path) -> (Settings, Option<keep::Damaged>) {
        let file = dir.join("studio.json");
        if !file.exists() {
            // (who starts now has not known another order)
            return (Settings { order_known: true, ..Settings::default() }, None);
        }
        let (mut s, bad) = keep::read_json::<Settings>(&file);
        // (somebody who used the app before is not sent through the setup again)
        s.setup_done |= bad.is_some();
        (s, bad)
    }

    /// Kept at once; when it cannot be, that is said ([`listen`]).
    pub fn save(&self) {
        write("studio.json", serde_json::to_vec_pretty(self).map_err(|e| e.to_string()));
    }
}

/// What went wrong with one of the files here.
#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    Damaged(keep::Damaged),
    NotSaved(String),
}

/// What was not said yet: a file is read before there is a window, and saved by any thread.
static UNSAID: std::sync::Mutex<Vec<Trouble>> = std::sync::Mutex::new(vec![]);

type Listener = Box<dyn Fn(&Trouble) -> bool>;
thread_local! {
    static LISTENER: std::cell::RefCell<Option<Listener>> = const { std::cell::RefCell::new(None) };
}

fn tell(t: Trouble) {
    if let Ok(mut u) = UNSAID.lock() {
        // (three choices in a row on a full disk are one message)
        if !u.contains(&t) {
            u.push(t);
        }
    }
    // (not from inside a click that may still build the window anew)
    gtk::glib::idle_add_once(say);
}

/// Say what is unsaid; what the listener could not show (there is no window yet) waits.
pub fn say() {
    LISTENER.with_borrow(|l| {
        let Some(l) = l else { return };
        let all = UNSAID.lock().map(|mut u| std::mem::take(&mut *u)).unwrap_or_default();
        let rest: Vec<Trouble> = all.into_iter().filter(|t| !l(t)).collect();
        if let Ok(mut u) = UNSAID.lock() {
            u.splice(0..0, rest);
        }
    });
}

/// `f` shows a trouble in the window; false: there is none yet, it is asked again ([`say`]).
pub fn listen(f: impl Fn(&Trouble) -> bool + 'static) {
    LISTENER.replace(Some(Box::new(f)));
}

/// Write one of the files here.
pub fn write(name: &str, body: Result<Vec<u8>, String>) {
    if let Err(e) = body.and_then(|b| keep::write(&dir().join(name), &b)) {
        eprintln!("andalus-center: not saved: {e}");
        tell(Trouble::NotSaved(e));
    }
}

pub fn last_profile() -> Option<Profile> {
    let p = dir().join("last-profile.toml");
    if !p.exists() {
        return None;
    }
    let mut prof = Profile::find(&p.to_string_lossy()).ok()?;
    if let Ok(cat) = andalus_core::catalog::Catalog::load() {
        tidy(&mut prof, &cat);
    }
    rename_legacy(&mut prof);
    Some(prof)
}

/// Merge `p` into the remembered profile (apps, presets and tweaks accumulate; a full setup run
/// replaces it).
pub fn remember_profile(p: &Profile, replace: bool) {
    let cat = andalus_core::catalog::Catalog::load().unwrap_or_default();
    let file = dir().join("last-profile.toml");
    let last = last_profile();
    if last.is_none() && file.exists() {
        // (it cannot be read, and is written anew here)
        tell(Trouble::Damaged(keep::aside(&file)));
    }
    let mut cur = merge(if replace { None } else { last }, p, replace, &cat);
    if let (Ok(tw), Ok(look)) = (andalus_core::tweaks::load(), andalus_core::look::load()) {
        merge_look(&mut cur, p, &tw, &look);
    }
    write("last-profile.toml", Ok(cur.to_toml().into_bytes()));
}

/// One option per look group in the remembered profile (docs/14): a newer look preset replaces the
/// older one and the options it sets; a newer option replaces the older one of its group. Without
/// this the dashboard would plan two icon themes after the user tried two.
pub fn merge_look(cur: &mut Profile, p: &Profile, tw: &[andalus_core::tweaks::Tweak], look: &andalus_core::look::Look) {
    let group_of = |id: &str| tw.iter().find(|t| t.id == id).and_then(|t| t.choice.clone());
    if let Some(pre) = p.look.as_deref().filter(|x| *x != "keep") {
        cur.look = Some(pre.to_string());
        let groups: Vec<String> = look.picks(pre).unwrap_or_default().iter().filter_map(|id| group_of(id)).collect();
        cur.tweaks.retain(|y| p.tweaks.contains(y) || group_of(y).is_none_or(|g| !groups.contains(&g)));
    }
    for x in &p.tweaks {
        if let Some(g) = group_of(x) {
            cur.tweaks.retain(|y| y == x || group_of(y).as_deref() != Some(g.as_str()));
        }
    }
}

/// The catalog apps whose main package (the first repo or AUR one) is `pkg`.
fn apps_of_package<'a>(cat: &'a andalus_core::catalog::Catalog, pkg: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    cat.apps.iter().filter(move |a| a.packages.pacman.first().or(a.packages.aur.first()).is_some_and(|m| m == pkg)).map(|a| a.id.as_str())
}

/// The remembered profile after a run of `p`. A removed app leaves `apps` and goes to `exclude`
/// (so a preset no longer brings it back); an app chosen again leaves `exclude` and its packages
/// leave `remove`. In the end nothing the profile selects is also in its `remove` list, so the
/// dashboard never plans to remove a chosen app.
pub fn merge(cur: Option<Profile>, p: &Profile, replace: bool, cat: &andalus_core::catalog::Catalog) -> Profile {
    let mut cur = cur.unwrap_or_default();
    if replace || cur.name.is_empty() {
        cur = p.clone();
    } else {
        for x in &p.presets {
            if !cur.presets.contains(x) {
                cur.presets.push(x.clone());
            }
        }
        for x in &p.apps {
            if !cur.apps.contains(x) {
                cur.apps.push(x.clone());
            }
            cur.exclude.retain(|e| e != x);
        }
        for x in &p.tweaks {
            if !cur.tweaks.contains(x) {
                cur.tweaks.push(x.clone());
            }
        }
        for x in &p.remove {
            if !cur.remove.contains(x) {
                cur.remove.push(x.clone());
            }
            // the app it was: out of the selection for good
            for id in apps_of_package(cat, x) {
                if p.apps.iter().any(|a| a == id) {
                    continue;
                }
                cur.apps.retain(|a| a != id);
                if !cur.exclude.iter().any(|e| e == id) {
                    cur.exclude.push(id.to_string());
                }
            }
        }
        cur.replace_defaults |= p.replace_defaults;
        cur.set_defaults |= p.set_defaults;
        for x in &p.keep {
            if !cur.keep.contains(x) {
                cur.keep.push(x.clone());
            }
        }
        cur.defaults.extend(p.defaults.iter().map(|(r, a)| (r.clone(), a.clone())));
    }
    tidy(&mut cur, cat);
    rename_legacy(&mut cur);
    if cur.name.is_empty() {
        cur.name = "Andalus Center".into();
    }
    cur
}

/// A profile name as shown: the default names the app gives a remembered profile are shown in
/// the window's language; a name the user chose is shown as it is.
pub fn display_name(name: &str) -> String {
    match name {
        "Andalus Center setup" => crate::i18n::tr("prof.default_name").to_string(),
        "Andalus Center" => crate::i18n::own_name().to_string(),
        "My setup" => crate::i18n::tr("ut.mine").to_string(),
        _ => name.to_string(),
    }
}

/// The app was called Andalus Studio, then Andalus Hub: a remembered profile that still has an old
/// default name (or description) gets the current one. A name the user gave it stays.
fn rename_legacy(cur: &mut Profile) {
    for old in ["Andalus Studio", "Andalus Hub"] {
        if cur.name == format!("{old} setup") {
            cur.name = "Andalus Center setup".into();
        } else if cur.name == old {
            cur.name = "Andalus Center".into();
        }
        if cur.description == format!("Made with the {old} setup wizard") {
            cur.description = "Made with the Andalus Center setup wizard".into();
        }
    }
}

/// What the profile selects is never also in its `remove` list (an app installed again after a
/// removal, or a profile remembered before this rule).
fn tidy(cur: &mut Profile, cat: &andalus_core::catalog::Catalog) {
    if let Ok(sel) = cur.selected_apps(cat) {
        let chosen: std::collections::BTreeSet<&String> =
            sel.iter().filter_map(|id| cat.app(id)).flat_map(|a| a.packages.pacman.iter().chain(&a.packages.aur)).collect();
        cur.remove.retain(|r| !chosen.contains(r));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::catalog::Catalog;

    const CAT: &str = r#"
[[category]]
id = "x"
name = "X"
[[app]]
id = "ark"
name = "Ark"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["ark"]
recommended = true
[[app]]
id = "vlc"
name = "VLC"
description = "d"
category = "x"
source = "repo"
packages.pacman = ["vlc", "vlc-plugins-all"]
recommended = true
[[preset]]
id = "essentials"
name = "E"
apps = ["ark", "vlc"]
"#;

    #[test]
    fn the_last_opened_are_few_and_each_once() {
        let mut s = Settings::default();
        for p in ["sound", "net", "sound", "heat", "speed", "space", "power", "colors"] {
            s.opened(p);
        }
        assert_eq!(s.last, ["colors", "power", "space", "speed", "heat", "sound"]);
    }

    #[test]
    fn damaged_choices_are_kept_and_the_setup_is_not_asked_twice() {
        let d = andalus_core::scratch::Scratch::new("choices");
        let half = r#"{"language":"ar","setup_done":true,"suggest":{"off":true}"#;
        std::fs::write(d.join("studio.json"), half).unwrap();
        let (s, bad) = Settings::from(&d);
        assert_eq!((s.language.as_str(), s.setup_done, s.order_known), ("", true, false), "an old user");
        assert_eq!(std::fs::read_to_string(bad.unwrap().kept.unwrap()).unwrap(), half);
        let (s, bad) = Settings::from(&d);
        assert!(bad.is_none(), "said once");
        assert_eq!((s.setup_done, s.order_known), (false, true), "without a file: a new user");
    }

    fn base() -> Profile {
        Profile { name: "Andalus Center setup".into(), presets: vec!["essentials".into()], replace_defaults: true, ..Default::default() }
    }

    #[test]
    fn an_old_default_name_becomes_andalus_center_setup() {
        let cat = Catalog::parse(CAT).unwrap();
        let old = Profile { name: "Andalus Studio setup".into(), description: "Made with the Andalus Studio setup wizard".into(), ..base() };
        let m = merge(Some(old), &Profile { apps: vec!["ark".into()], ..Default::default() }, false, &cat);
        assert_eq!(m.name, "Andalus Center setup");
        assert_eq!(m.description, "Made with the Andalus Center setup wizard");
        let hub = Profile { name: "Andalus Hub setup".into(), ..base() };
        assert_eq!(merge(Some(hub), &Profile::default(), false, &cat).name, "Andalus Center setup");
        // a name of the user's own stays
        let mine = Profile { name: "My PC".into(), ..base() };
        assert_eq!(merge(Some(mine), &Profile::default(), false, &cat).name, "My PC");
    }

    #[test]
    fn a_removed_app_leaves_the_selection_and_comes_back_when_installed_again() {
        let cat = Catalog::parse(CAT).unwrap();
        // the control center removes Ark
        let rm = Profile { name: "Apps".into(), remove: vec!["ark".into()], ..Default::default() };
        let cur = merge(Some(base()), &rm, false, &cat);
        assert_eq!(cur.remove, ["ark"]);
        assert_eq!(cur.exclude, ["ark"]);
        let sel = cur.selected_apps(&cat).unwrap();
        assert!(!sel.contains("ark"), "no drift: the dashboard does not plan 'remove ark' while Ark is chosen");
        // ... and installs it again: chosen, not excluded, not removed
        let add = Profile { name: "Apps".into(), apps: vec!["ark".into()], ..Default::default() };
        let cur = merge(Some(cur), &add, false, &cat);
        assert!(cur.selected_apps(&cat).unwrap().contains("ark"));
        assert!(cur.exclude.is_empty() && cur.remove.is_empty(), "{cur:?}");
    }

    #[test]
    fn the_remembered_profile_keeps_one_option_per_look_group() {
        // this repository's data, not an installed (older) copy
        andalus_core::data::force_dir(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")));
        let tw = andalus_core::tweaks::load().unwrap();
        let look = andalus_core::look::load().unwrap();
        let mut cur = Profile { tweaks: vec!["look-icons-papirus".into(), "firewall".into()], ..base() };
        // later: Breeze icons from the Look page
        let p = Profile { tweaks: vec!["look-icons-breeze".into()], ..Default::default() };
        cur.tweaks.push("look-icons-breeze".into());
        merge_look(&mut cur, &p, &tw, &look);
        assert_eq!(cur.tweaks, ["firewall", "look-icons-breeze"]);
        // later still: the macOS preset replaces the icon pick (it sets icons too)
        let p = Profile { look: Some("macos".into()), ..Default::default() };
        merge_look(&mut cur, &p, &tw, &look);
        assert_eq!(cur.look.as_deref(), Some("macos"));
        assert_eq!(cur.tweaks, ["firewall"]);
    }

    #[test]
    fn an_old_profile_with_a_chosen_app_in_remove_is_repaired() {
        let cat = Catalog::parse(CAT).unwrap();
        let old = Profile { remove: vec!["ark".into(), "kate".into()], ..base() };
        let cur = merge(Some(old), &Profile { name: "x".into(), tweaks: vec!["t".into()], ..Default::default() }, false, &cat);
        assert_eq!(cur.remove, ["kate"], "a package of a chosen app is never in remove");
    }
}
