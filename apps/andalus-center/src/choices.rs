//! What the user picked in the wizard, turned into a Profile for plan::build.
use crate::engine::{Ctx, TState};
use andalus_core::profile::Profile;
use std::collections::{BTreeMap, BTreeSet};

/// The wizard sections that offer the "Andalus" choice: set this part up like the reference PC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Apps,
    Gaming,
    System,
    Desktop,
}

/// What "Andalus" means in one section.
#[derive(Debug, Clone, Default)]
pub struct AndalusItems {
    pub apps: BTreeSet<String>,
    pub tweaks: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Choices {
    pub init: bool,
    pub presets: BTreeSet<String>,
    pub apps: BTreeSet<String>,
    /// installed apps of a chosen role that stay installed (unchecked in the Apps page)
    pub keep: BTreeSet<String>,
    /// role -> the chosen app that becomes its default (first chosen; the user may pick another)
    pub defaults: BTreeMap<String, String>,
    pub tweaks: BTreeSet<String>,
    pub skip_aur: bool,
    /// the Look step's preset ("keep" = change nothing; docs/14 §5.1)
    pub look_preset: String,
    /// look choice group -> the option picked by hand (beats the preset's)
    pub look_picks: BTreeMap<String, String>,
}

impl Choices {
    /// Defaults: the Essentials preset, the reference machine's system settings, drivers when
    /// chwd has something to add. The Andalus desktop stays off until the user turns it on, and
    /// the gaming tweaks until the Gamer preset is chosen. `--preset andalus` picks Andalus in
    /// every section.
    pub fn init_from(&mut self, ctx: &Ctx, presets: &[String]) {
        if self.init {
            return;
        }
        self.init = true;
        let wanted: Vec<String> = if presets.is_empty() { vec!["essentials".into()] } else { presets.to_vec() };
        let andalus = wanted.iter().any(|p| ctx.cat.preset(p).is_some_and(|x| x.id == "andalus"));
        for p in wanted {
            if let Some(pr) = ctx.cat.preset(&p) {
                let id = pr.id.clone();
                self.set_preset(ctx, &id, true);
            }
        }
        // gaming (LACT, ntsync, MangoHud…) is optional: its tweaks come with the Gamer preset
        let gamer = self.presets.contains("gamer");
        for t in &ctx.reference_tweaks {
            if let Some(tw) = ctx.tweak(t) {
                // never a tweak this hardware cannot do (no "performance" power profile in a VM)
                if !Ctx::is_desktop(tw) && (gamer || !Ctx::is_gaming(tw)) && !matches!(ctx.state(t), TState::Unavailable(_)) {
                    self.tweaks.insert(t.clone());
                }
            }
        }
        if let Some(d) = ctx.driver_tweak() {
            if matches!(ctx.state(&d.id), TState::Needed(_)) {
                self.tweaks.insert(d.id.clone());
            }
        }
        self.look_preset = if andalus { "andalus".into() } else { "keep".into() };
        // screenshots and UI tests: ANDALUS_CENTER_LOOK=<preset>[,<option>…] chooses on the Look step
        if let Ok(v) = std::env::var("ANDALUS_CENTER_LOOK") {
            for (i, x) in v.split(',').map(str::trim).filter(|x| !x.is_empty()).enumerate() {
                match ctx.tweak(x).and_then(|t| t.choice.clone()) {
                    Some(g) => {
                        self.look_picks.insert(g, x.to_string());
                    }
                    None if i == 0 && ctx.look.preset(x).is_some() => self.look_preset = x.to_string(),
                    None => {}
                }
            }
        }
        if andalus {
            for s in [Section::Apps, Section::Gaming, Section::System, Section::Desktop] {
                self.set_andalus(ctx, s, true);
            }
        }
    }

    /// The look option the wizard will set for a group: picked by hand, else the preset's
    /// (None: the group is left as it is).
    pub fn look_choice(&self, ctx: &Ctx, group: &str) -> Option<String> {
        if let Some(o) = self.look_picks.get(group) {
            return Some(o.clone());
        }
        let picks = ctx.look.picks(&self.look_preset).unwrap_or_default();
        picks.into_iter().find(|id| ctx.tweak(id).and_then(|t| t.choice.as_deref()) == Some(group))
    }

    /// Choose a look preset: the hand-picked options go.
    pub fn set_look_preset(&mut self, id: &str) {
        self.look_preset = id.to_string();
        self.look_picks.clear();
    }

    pub fn preset_apps(ctx: &Ctx, id: &str) -> BTreeSet<String> {
        ctx.cat.preset_apps(id).unwrap_or_default()
    }

    /// Choose an app or take it out; the first chosen app of a role becomes its default.
    pub fn set_app(&mut self, ctx: &Ctx, id: &str, on: bool) {
        let role = ctx.cat.app(id).and_then(|a| a.role.clone());
        if on {
            self.apps.insert(id.to_string());
            if let Some(r) = role {
                let cur_ok = self.defaults.get(&r).is_some_and(|d| self.apps.contains(d));
                if !cur_ok {
                    self.defaults.insert(r, id.to_string());
                }
            }
        } else {
            self.apps.remove(id);
            if let Some(r) = role {
                if self.defaults.get(&r).is_some_and(|d| d == id) {
                    self.defaults.remove(&r);
                }
            }
        }
    }

    /// Turn a preset on (its apps are added) or off (its apps that no other chosen preset has
    /// are taken out). A preset's apps come all at once: their defaults are the engine's choice
    /// (the reference PC's, a recommended one, the first in the catalog).
    pub fn set_preset(&mut self, ctx: &Ctx, id: &str, on: bool) {
        let apps = Self::preset_apps(ctx, id);
        if on {
            self.presets.insert(id.to_string());
            self.apps.extend(apps);
        } else {
            self.presets.remove(id);
            let keep: BTreeSet<String> = self.presets.iter().flat_map(|p| Self::preset_apps(ctx, p)).collect();
            for a in apps {
                if !keep.contains(&a) {
                    self.set_app(ctx, &a, false);
                }
            }
        }
    }

    pub fn set_tweak(&mut self, id: &str, on: bool) {
        if on {
            self.tweaks.insert(id.to_string());
        } else {
            self.tweaks.remove(id);
        }
    }

    /// The apps and settings that make a section like the Andalus reference PC: the Andalus
    /// preset's apps (the reference PC's plus Free Download Manager), and the tweaks of the
    /// reference and Andalus profiles that the section shows.
    pub fn andalus_items(ctx: &Ctx, s: Section) -> AndalusItems {
        let preset = Self::preset_apps(ctx, "andalus");
        let mut wanted: Vec<&String> = ctx.reference_tweaks.iter().collect();
        for t in &ctx.andalus_tweaks {
            if !wanted.contains(&t) {
                wanted.push(t);
            }
        }
        let tweaks = |pick: &dyn Fn(&andalus_core::tweaks::Tweak) -> bool| -> Vec<String> {
            ctx.tweaks
                .iter()
                .filter(|t| wanted.contains(&&t.id) && pick(t) && !matches!(ctx.state(&t.id), TState::Unavailable(_)))
                .map(|t| t.id.clone())
                .collect()
        };
        match s {
            // Brave's hardening is shown with the browser on the Apps page
            Section::Apps => AndalusItems { apps: preset, tweaks: tweaks(&Ctx::is_browser) },
            Section::Gaming => {
                let tw = tweaks(&|t| Ctx::is_gaming(t) && !Ctx::is_driver(t));
                let mut apps: BTreeSet<String> =
                    preset.iter().filter(|a| ctx.cat.app(a).is_some_and(|x| matches!(x.category.as_str(), "gaming" | "gaming-tools" | "emulators"))).cloned().collect();
                // what the gaming settings need (LACT for its daemon)
                for t in &tw {
                    if let Some(tweak) = ctx.tweak(t) {
                        for p in &tweak.when_installed {
                            if let Some(a) = preset.iter().find(|a| ctx.cat.app(a).is_some_and(|x| x.packages.pacman.contains(p))) {
                                apps.insert(a.clone());
                            }
                        }
                    }
                }
                AndalusItems { apps, tweaks: tw }
            }
            // the same filter as the System page (Ctx::system_tweaks)
            Section::System => AndalusItems { apps: BTreeSet::new(), tweaks: tweaks(&|t| !Ctx::is_desktop(t) && !Ctx::is_gaming(t) && !Ctx::is_driver(t) && !Ctx::is_browser(t)) },
            Section::Desktop => AndalusItems { apps: BTreeSet::new(), tweaks: tweaks(&Ctx::is_desktop) },
        }
    }

    fn tweak_chosen(&self, ctx: &Ctx, id: &str) -> bool {
        ctx.state(id) == TState::Applied || self.tweaks.contains(id) || ctx.included_in(id).is_some_and(|b| self.tweaks.contains(&b.id))
    }

    /// Is the section set up like the Andalus PC (everything of it chosen or already done)?
    pub fn andalus_on(&self, ctx: &Ctx, s: Section) -> bool {
        let it = Self::andalus_items(ctx, s);
        if it.apps.is_empty() && it.tweaks.is_empty() {
            return false;
        }
        it.apps.iter().all(|a| self.apps.contains(a)) && it.tweaks.iter().all(|t| self.tweak_chosen(ctx, t))
    }

    /// Choose the section's Andalus items, or take them out again (apps another chosen preset
    /// has stay).
    pub fn set_andalus(&mut self, ctx: &Ctx, s: Section, on: bool) {
        let it = Self::andalus_items(ctx, s);
        if s == Section::Apps {
            self.set_preset(ctx, "andalus", on);
        } else {
            let others: BTreeSet<String> = self.presets.iter().filter(|p| p.as_str() != "andalus").flat_map(|p| Self::preset_apps(ctx, p)).collect();
            for a in &it.apps {
                if on || !others.contains(a) {
                    self.set_app(ctx, a, on);
                }
            }
        }
        for t in &it.tweaks {
            if ctx.state(t) != TState::Applied {
                self.set_tweak(t, on);
            }
        }
    }

    pub fn profile(&self, ctx: &Ctx) -> Profile {
        let in_presets: BTreeSet<String> = self.presets.iter().flat_map(|p| Self::preset_apps(ctx, p)).collect();
        Profile {
            name: "Andalus Center setup".into(),
            description: "Made with the Andalus Center setup wizard".into(),
            presets: self.presets.iter().cloned().collect(),
            apps: self.apps.difference(&in_presets).cloned().collect(),
            exclude: in_presets.difference(&self.apps).cloned().collect(),
            // each chosen app is the default for its job; the other installed apps of the job go,
            // except the ones the user unchecked
            replace_defaults: true,
            set_defaults: true,
            keep: self.keep.iter().cloned().collect(),
            defaults: self.defaults.iter().filter(|(_, a)| self.apps.contains(*a)).map(|(r, a)| (r.clone(), a.clone())).collect(),
            remove: vec![],
            // the Look step: its preset, and the options picked by hand (they beat the preset's)
            look: (!self.look_preset.is_empty() && self.look_preset != "keep").then(|| self.look_preset.clone()),
            // in the order of the tweak files; a single step that a chosen bundle already does is
            // left to the bundle (the plan would do it once anyway)
            tweaks: ctx
                .tweaks
                .iter()
                .filter(|t| self.tweaks.contains(&t.id) && !ctx.included_in(&t.id).is_some_and(|b| self.tweaks.contains(&b.id)))
                .map(|t| t.id.clone())
                .chain(self.look_picks.values().cloned())
                .collect(),
        }
    }
}
