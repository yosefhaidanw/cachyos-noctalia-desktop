//! What the user picked in the wizard, turned into a Profile for plan::build.
use crate::engine::{Ctx, TState};
use andalus_core::profile::Profile;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default)]
pub struct Choices {
    pub init: bool,
    pub presets: BTreeSet<String>,
    pub apps: BTreeSet<String>,
    pub replace_defaults: bool,
    pub tweaks: BTreeSet<String>,
    pub skip_aur: bool,
}

impl Choices {
    /// Defaults: the Essentials preset, the reference machine's system settings, drivers when
    /// chwd has something to add. The Andalus desktop stays off until the user turns it on, and
    /// the gaming tweaks until the Gamer preset is chosen.
    pub fn init_from(&mut self, ctx: &Ctx, presets: &[String]) {
        if self.init {
            return;
        }
        self.init = true;
        let wanted: Vec<String> = if presets.is_empty() { vec!["essentials".into()] } else { presets.to_vec() };
        for p in wanted {
            if ctx.cat.preset(&p).is_some() {
                self.set_preset(ctx, &p, true);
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
    }

    pub fn preset_apps(ctx: &Ctx, id: &str) -> BTreeSet<String> {
        ctx.cat.preset_apps(id).unwrap_or_default()
    }

    /// Turn a preset on (its apps are added) or off (its apps that no other chosen preset has
    /// are taken out).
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
                    self.apps.remove(&a);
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

    pub fn profile(&self, ctx: &Ctx) -> Profile {
        let in_presets: BTreeSet<String> = self.presets.iter().flat_map(|p| Self::preset_apps(ctx, p)).collect();
        Profile {
            name: "Andalus Studio setup".into(),
            description: "Made with the Andalus Studio setup wizard".into(),
            presets: self.presets.iter().cloned().collect(),
            apps: self.apps.difference(&in_presets).cloned().collect(),
            exclude: in_presets.difference(&self.apps).cloned().collect(),
            replace_defaults: self.replace_defaults,
            remove: vec![],
            // in the order of the tweak files; a single step that a chosen bundle already does is
            // left to the bundle (the plan would do it once anyway)
            tweaks: ctx
                .tweaks
                .iter()
                .filter(|t| self.tweaks.contains(&t.id) && !ctx.included_in(&t.id).is_some_and(|b| self.tweaks.contains(&b.id)))
                .map(|t| t.id.clone())
                .collect(),
        }
    }
}
