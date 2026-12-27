//! What the two answers of the setup bring that choose many things at once, games and the Andalus
//! desktop, and what `--preset` chooses in advance. Everything chosen waits in `studio::Waiting`,
//! the same as in the control center.
use crate::engine::{Ctx, TState};
use crate::studio::Waiting;
use andalus_core::profile::Profile;
use andalus_core::roles;
use andalus_core::tweaks::Tweak;
use std::collections::BTreeSet;

/// Never chosen for anybody (docs/15): what is set there can crash the card.
const LACT: &str = "gpu-control-lact";

/// A question of the setup, answered with yes or no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Games,
    Desktop,
}

/// What a yes brings: the apps that are missing and the settings that are not on yet.
#[derive(Debug, Clone, Default)]
pub struct Brings {
    pub apps: Vec<String>,
    pub tweaks: Vec<String>,
}

/// The packages the chosen apps bring.
fn coming(w: &Waiting, ctx: &Ctx) -> BTreeSet<String> {
    w.apps.iter().filter_map(|id| ctx.cat.app(id)).flat_map(|a| a.packages.pacman.iter().chain(&a.packages.aur)).cloned().collect()
}

/// Can the setting be chosen: this PC can do it, and what it needs is here or comes with a chosen
/// app.
pub fn possible(w: &Waiting, ctx: &Ctx, id: &str) -> bool {
    match ctx.state(id) {
        TState::Applied | TState::Unavailable(_) => false,
        TState::NotApplicable(_) => ctx.tweak(id).is_some_and(|t| t.precheck(&ctx.sys).is_none() && t.applicable(&ctx.sys, &coming(w, ctx))),
        _ => true,
    }
}

/// The settings of the reference PC and of the Andalus profile that `pick` takes, as far as this
/// PC can do them.
fn wanted(ctx: &Ctx, pick: impl Fn(&Tweak) -> bool) -> Vec<String> {
    ctx.tweaks
        .iter()
        .filter(|t| (ctx.reference_tweaks.contains(&t.id) || ctx.andalus_tweaks.contains(&t.id)) && pick(t) && !matches!(ctx.state(&t.id), TState::Unavailable(_)))
        .map(|t| t.id.clone())
        .collect()
}

pub fn brings(ctx: &Ctx, ask: Ask) -> Brings {
    let (apps, tweaks): (Vec<String>, Vec<String>) = match ask {
        Ask::Games => {
            let base = ctx.cat.preset_apps("essentials").unwrap_or_default();
            let apps = ctx.cat.preset_apps("gamer").unwrap_or_default();
            // in the catalog's order
            let apps: Vec<String> = ctx.cat.apps.iter().filter(|a| apps.contains(&a.id) && !base.contains(&a.id)).map(|a| a.id.clone()).collect();
            // (only what the review would list: this PC can do it once the apps are there)
            let with = Waiting { apps: apps.iter().cloned().collect(), ..Default::default() };
            let tweaks = ctx.gaming_tweaks().into_iter().filter(|t| t.id != LACT && possible(&with, ctx, &t.id)).map(|t| t.id.clone()).collect();
            (apps, tweaks)
        }
        Ask::Desktop => {
            let all = wanted(ctx, Ctx::is_desktop);
            // (a step that a chosen bundle does is part of the bundle)
            let own = all.iter().filter(|id| !ctx.included_in(id).is_some_and(|b| all.contains(&b.id))).cloned().collect();
            (vec![], own)
        }
    };
    let apps: Vec<String> = apps.into_iter().filter(|a| !ctx.installed.contains_key(a)).collect();
    let tweaks: Vec<String> = tweaks.into_iter().filter(|t| ctx.state(t) != TState::Applied).collect();
    Brings { apps, tweaks }
}

/// A yes chooses all it brings.
fn yes(w: &mut Waiting, ctx: &Ctx, ask: Ask) {
    let b = brings(ctx, ask);
    w.apps.extend(b.apps);
    w.tweaks.extend(b.tweaks);
    defaults(w, ctx, None);
}

/// Every kind of app that is chosen gets its default, where none was picked (`only`: for this app's
/// kind alone).
pub fn defaults(w: &mut Waiting, ctx: &Ctx, only: Option<&str>) {
    let kind = only.map(|id| ctx.cat.app(id).and_then(|a| a.role.clone()));
    w.defaults.retain(|_, a| w.apps.contains(a));
    for s in roles::role_sets(&ctx.cat, &ctx.sys, &w.apps, &w.defaults) {
        if ctx.cat.role(&s.role).is_some_and(|r| r.default_app) && kind.as_ref().is_none_or(|k| k.as_ref() == Some(&s.role)) {
            w.defaults.entry(s.role).or_insert(s.default);
        }
    }
}

/// What `--preset` chooses in advance: the apps of the sets, the reference PC's system settings, the
/// drivers when something is missing; `andalus` chooses everything as on the Andalus PC. Without
/// it nothing is chosen: the setup asks.
pub fn start(ctx: &Ctx, presets: &[String]) -> Waiting {
    let mut w = Waiting::default();
    if presets.is_empty() {
        return w;
    }
    let sets: Vec<&str> = presets.iter().filter_map(|p| ctx.cat.preset(p)).map(|p| p.id.as_str()).collect();
    for s in &sets {
        w.apps.extend(ctx.cat.preset_apps(s).unwrap_or_default().into_iter().filter(|a| !ctx.installed.contains_key(a)));
    }
    let andalus = sets.contains(&"andalus");
    let system = |t: &Tweak| !Ctx::is_desktop(t) && !Ctx::is_look(t) && !Ctx::is_gaming(t) && !Ctx::is_driver(t);
    let list = if andalus { wanted(ctx, system) } else { wanted(ctx, |t| system(t) && ctx.reference_tweaks.contains(&t.id)) };
    w.tweaks.extend(list.into_iter().filter(|t| ctx.state(t) != TState::Applied));
    if let Some(d) = ctx.driver_tweak().filter(|d| matches!(ctx.state(&d.id), TState::Needed(_))) {
        w.tweaks.insert(d.id.clone());
    }
    if andalus {
        yes(&mut w, ctx, Ask::Desktop);
        for id in ctx.look.picks("andalus").unwrap_or_default() {
            if let Some(g) = ctx.tweak(&id).filter(|t| !matches!(ctx.state(&t.id), TState::Unavailable(_) | TState::Applied)).and_then(|t| t.choice.clone()) {
                w.look.insert(g, id);
            }
        }
    }
    if andalus || sets.contains(&"gamer") {
        yes(&mut w, ctx, Ask::Games);
    }
    defaults(&mut w, ctx, None);
    w
}

/// All of it as the profile the review plans.
pub fn profile(w: &Waiting, ctx: &Ctx) -> Profile {
    Profile { name: "Andalus Center setup".into(), description: "Made with the Andalus Center setup".into(), ..w.profile(ctx).0 }
}
