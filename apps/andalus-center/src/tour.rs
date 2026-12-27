//! What was answered in the first setup, and what follows from it. The answers alone are kept
//! (studio.json): one can leave in the middle and go on later. What they bring is worked out from
//! them each time, for the PC as it is then, into the same `Waiting` as everything else that is
//! chosen; the review and the engine know nothing of the setup.
use crate::choices::{self, Ask};
use crate::engine::{Ctx, TState};
use crate::studio::{Mode, Studio, Waiting, REVIEW, STEPS};
use andalus_core::tour::{Now, Questions};
use serde::{Deserialize, Serialize};
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The answer to "What should it look like?" that is more than a ready look.
pub const DESKTOP: &str = "desktop";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tour {
    /// the step one was at
    pub step: String,
    /// role -> the app that is to do it
    pub jobs: BTreeMap<String, String>,
    /// role -> the app that does it now and is to go
    pub away: BTreeMap<String, String>,
    pub uses: BTreeSet<String>,
    /// a ready look, or [`DESKTOP`]; empty: as it is
    pub look: String,
    pub settings: BTreeSet<String>,
    /// what an answer would bring and was left out: apps and settings
    pub out: BTreeSet<String>,
}

/// Something of the review that is left out there.
pub enum Leave<'a> {
    App(&'a str),
    Gone(&'a str),
    Default(&'a str),
    Set(&'a str),
}

impl Tour {
    /// How many questions have another answer than "as it is".
    pub fn len(&self) -> usize {
        self.jobs.len() + self.uses.len() + usize::from(!self.look.is_empty()) + self.settings.len()
    }

    /// Was something answered, or was one further than the first page?
    pub fn begun(&self) -> bool {
        self.len() > 0 || STEPS.iter().position(|s| *s == self.step).is_some_and(|i| i > 0)
    }

    /// The app for a job; `None`: the one that does it now.
    pub fn pick(&mut self, role: &str, app: Option<&str>) {
        match app {
            Some(a) => {
                self.jobs.insert(role.into(), a.into());
                self.out.remove(a);
            }
            None => {
                self.jobs.remove(role);
                self.away.remove(role);
            }
        }
    }

    pub fn set_use(&mut self, id: &str, brings: &[String], on: bool) {
        if on { self.uses.insert(id.into()) } else { self.uses.remove(id) };
        // (chosen anew, all of it comes)
        self.out.retain(|x| !brings.contains(x));
    }

    pub fn set_out(&mut self, id: &str, out: bool) {
        if out { self.out.insert(id.into()) } else { self.out.remove(id) };
    }

    pub fn set_setting(&mut self, id: &str, on: bool) {
        if on { self.settings.insert(id.into()) } else { self.settings.remove(id) };
        self.out.remove(id);
    }

    pub fn set_look(&mut self, id: &str, brings: &[String]) {
        self.look = id.into();
        self.out.retain(|x| !brings.contains(x));
    }

    /// The review's cross: the answer is taken back, or this one thing of it.
    pub fn leave(&mut self, l: Leave) {
        match l {
            Leave::App(a) => {
                let roles: Vec<String> = self.jobs.iter().filter(|(_, x)| *x == a).map(|(r, _)| r.clone()).collect();
                roles.iter().for_each(|r| self.pick(r, None));
                self.out.insert(a.into());
            }
            Leave::Gone(a) => self.away.retain(|_, x| x != a),
            Leave::Default(r) => self.pick(r, None),
            Leave::Set(s) => {
                self.settings.remove(s);
                self.out.insert(s.into());
            }
        }
    }

    /// The answers as what waits for the review, on top of `w`.
    pub fn waiting(&self, ctx: &Ctx, q: &Questions, mut w: Waiting) -> Waiting {
        for (role, app) in self.jobs.iter().filter(|(_, a)| ctx.cat.app(a).is_some()) {
            w.apps.insert(app.clone());
            w.defaults.insert(role.clone(), app.clone());
            w.replace.extend(self.away.get(role).cloned());
        }
        for u in q.uses.iter().filter(|u| self.uses.contains(&u.id)) {
            w.apps.extend(u.apps.iter().filter(|a| !ctx.installed.contains_key(*a)).cloned());
            if u.games {
                w.tweaks.extend(games(ctx));
            }
        }
        if self.look == DESKTOP {
            w.tweaks.extend(choices::brings(ctx, Ask::Desktop).tweaks);
        }
        for (group, id) in look(ctx, &self.look) {
            w.look.insert(group, id);
        }
        w.tweaks.extend(self.settings.iter().cloned());
        w.apps.retain(|a| !self.out.contains(a));
        w.tweaks.retain(|t| !self.out.contains(t));
        w.look.retain(|_, t| !self.out.contains(t));
        // (what needs an app that does not come is not possible)
        let no: Vec<String> = w.tweaks.iter().filter(|t| !choices::possible(&w, ctx, t)).cloned().collect();
        w.tweaks.retain(|t| !no.contains(t));
        w
    }
}

/// The settings for games that are not so yet.
pub fn games(ctx: &Ctx) -> Vec<String> {
    choices::brings(ctx, Ask::Games).tweaks
}

/// What a look sets on this PC, as (part, option); the Andalus desktop has the Andalus look.
pub fn look(ctx: &Ctx, id: &str) -> Vec<(String, String)> {
    if id.is_empty() {
        return vec![];
    }
    let plasma = andalus_core::tweaks::plasma6();
    let id = if id == DESKTOP { "andalus" } else { id };
    let picks = ctx.look.picks(id).unwrap_or_default();
    picks.iter().filter_map(|p| ctx.tweak(p)).filter(|t| andalus_core::look::shown(&t.desktops, plasma) && !matches!(ctx.state(&t.id), TState::Unavailable(_) | TState::Applied)).filter_map(|t| t.choice.clone().map(|g| (g, t.id.clone()))).collect()
}

/// Everything a look brings, for [`Tour::set_look`].
pub fn look_brings(ctx: &Ctx, id: &str) -> Vec<String> {
    let mut v: Vec<String> = look(ctx, id).into_iter().map(|x| x.1).collect();
    if id == DESKTOP {
        v.extend(choices::brings(ctx, Ask::Desktop).tweaks);
    }
    v
}

/// What the setup's pages know, read once.
#[derive(Default)]
pub struct Known {
    questions: OnceCell<Rc<Questions>>,
    /// what does each job now, in the questions' order
    pub now: RefCell<Option<Rc<Vec<Option<Now>>>>>,
}

impl Studio {
    pub fn questions(&self) -> Rc<Questions> {
        self.known.questions.get_or_init(|| Rc::new(Questions::load().unwrap_or_else(|e| {
            eprintln!("andalus-center: {e}");
            Questions::default()
        }))).clone()
    }

    pub fn tour(&self) -> Tour {
        self.settings.borrow().tour.clone()
    }

    /// Change an answer: what it brings waits, and it is kept.
    pub fn answer(&self, f: impl FnOnce(&mut Tour)) {
        {
            let mut s = self.settings.borrow_mut();
            f(&mut s.tour);
            s.save();
        }
        self.settle();
        self.count_answers();
    }

    /// Work out anew what the answers bring.
    pub fn settle(&self) {
        let Some(ctx) = self.ctx.borrow().clone() else { return };
        let w = self.tour().waiting(&ctx, &self.questions(), choices::start(&ctx, &self.args.presets));
        self.setup_slot().replace(w);
    }

    /// The first setup, where one left it.
    pub fn open_tour(self: &Rc<Self>) {
        let step = self.first_step();
        self.set_mode(Mode::Wizard, step);
    }

    pub fn first_step(&self) -> &'static str {
        let at = self.tour().step;
        STEPS[..=REVIEW].iter().find(|s| **s == at).copied().unwrap_or(STEPS[0])
    }

    /// Leave the setup for now: every answer stays.
    pub fn later(self: &Rc<Self>) {
        self.setup_over(false);
        self.set_mode(Mode::Center, "dashboard");
        self.toast_with(crate::i18n::tr("tour.kept"), crate::i18n::tr("tour.go_on"), |st| st.open_tour());
    }

    /// The app chosen for a job: an answer of the setup, or what waits in the control center.
    pub fn job(&self, role: &str) -> Option<String> {
        if self.mode.get() == Mode::Wizard { self.tour().jobs.get(role).cloned() } else { self.waiting.borrow().defaults.get(role).cloned() }
    }

    /// Choose an app for a job; None: it stays as it is (`now` does it).
    pub fn pick_job(self: &Rc<Self>, role: &str, app: Option<&str>, now: &str) {
        if self.mode.get() == Mode::Wizard {
            return self.answer(|t| t.pick(role, app));
        }
        self.waiting.borrow_mut().pick(role, app, now);
        self.show_waiting();
    }

    /// Is the app that does it now to go, once another one does it?
    pub fn job_away(&self, role: &str, now: &str) -> bool {
        if self.mode.get() == Mode::Wizard { self.tour().away.contains_key(role) } else { self.waiting.borrow().replace.contains(now) }
    }

    pub fn set_job_away(self: &Rc<Self>, role: &str, now: &str, away: bool) {
        if self.mode.get() == Mode::Wizard {
            return self.answer(|t| {
                if away { t.away.insert(role.into(), now.into()) } else { t.away.remove(role) };
            });
        }
        {
            let mut w = self.waiting.borrow_mut();
            if away { w.replace.insert(now.into()) } else { w.replace.remove(now) };
        }
        self.show_waiting();
    }

    /// It does not open by itself again; `clear`: it was carried out, and starts afresh next time.
    pub fn setup_over(&self, clear: bool) {
        let mut s = self.settings.borrow_mut();
        s.setup_done = true;
        if clear {
            s.tour = Tour::default();
            // (its end leads to the map: no second card about where things are)
            s.order_known = true;
        }
        s.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        crate::engine::bare(&["konsole", "dolphin", "firefox", "okular"])
    }

    fn plan(t: &Tour, ctx: &Ctx) -> andalus_core::plan::Plan {
        let p = choices::profile(&t.waiting(ctx, &Questions::load().unwrap(), Waiting::default()), ctx);
        andalus_core::plan::build(&p, &ctx.cat, &ctx.tweaks, &ctx.sys).unwrap()
    }

    /// Nautilus becomes the file manager, or it is that on this PC already (the plan reads that from it).
    fn takes_the_files(p: &andalus_core::plan::Plan) -> bool {
        use gtk::prelude::AppInfoExt;
        let is = || gtk::gio::AppInfo::default_for_type("inode/directory", false).and_then(|a| a.id()).is_some_and(|i| i.contains("Nautilus"));
        match p.defaults.as_slice() {
            [d] => d.role == "file-manager" && d.app == "nautilus",
            [] => is(),
            _ => false,
        }
    }

    #[test]
    fn no_answer_changes_nothing() {
        let c = ctx();
        let p = plan(&Tour { step: "review".into(), ..Default::default() }, &c);
        assert!(p.is_empty(), "{p}");
    }

    #[test]
    fn a_chosen_app_becomes_the_default_and_nothing_goes_unasked() {
        let c = ctx();
        let mut t = Tour::default();
        t.pick("file-manager", Some("nautilus"));
        let p = plan(&t, &c);
        assert_eq!(p.apps.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["nautilus"]);
        assert!(takes_the_files(&p), "{p}");
        assert!(p.remove.is_empty());
        // ticked: the one before goes, and only that one
        t.away.insert("file-manager".into(), "dolphin".into());
        assert_eq!(plan(&t, &c).remove.iter().map(|r| r.package.as_str()).collect::<Vec<_>>(), ["dolphin"]);
        // kept after all: nothing is left of it, the tick neither
        t.pick("file-manager", None);
        assert_eq!(t, Tour::default());
        assert!(plan(&t, &c).is_empty());
    }

    #[test]
    fn an_installed_app_only_becomes_the_default() {
        let c = ctx();
        let mut t = Tour::default();
        t.pick("document-viewer", Some("okular"));
        let p = plan(&t, &c);
        assert!(p.apps.is_empty() && p.remove.is_empty());
        assert!(p.defaults.iter().all(|d| d.role == "document-viewer"));
    }

    /// The control center's part "Default apps" keeps the same answers in what waits.
    #[test]
    fn a_job_in_the_control_center() {
        let c = ctx();
        let plan = |w: &Waiting| andalus_core::plan::build(&w.profile(&c).0, &c.cat, &c.tweaks, &c.sys).unwrap();
        let mut w = Waiting::default();
        w.pick("file-manager", Some("thunar"), "dolphin");
        w.pick("file-manager", Some("nautilus"), "dolphin");
        assert_eq!((w.apps.len(), w.len()), (1, 1), "the one chosen before is out again");
        let p = plan(&w);
        assert!(takes_the_files(&p), "{p}");
        assert!(p.remove.is_empty());
        w.replace.insert("dolphin".into());
        assert_eq!(plan(&w).remove.iter().map(|r| r.package.as_str()).collect::<Vec<_>>(), ["dolphin"]);
        w.pick("file-manager", None, "dolphin");
        assert_eq!(w.len() + w.defaults.len(), 0);
        // one that is here already: nothing is installed, and it takes the job
        let c = crate::engine::bare(&["dolphin", "gwenview", "loupe"]);
        // (the plan asks this PC what is the default: one of the two is not)
        let n: usize = [("loupe", "gwenview"), ("gwenview", "loupe")]
            .into_iter()
            .map(|(a, now)| {
                let mut w = Waiting::default();
                w.pick("image-viewer", Some(a), now);
                let p = andalus_core::plan::build(&w.profile(&c).0, &c.cat, &c.tweaks, &c.sys).unwrap();
                assert!(p.apps.is_empty() && p.remove.is_empty());
                assert!(p.defaults.iter().all(|d| d.role == "image-viewer" && d.app == a));
                p.defaults.len()
            })
            .sum();
        assert!(n > 0);
    }

    #[test]
    fn a_use_brings_its_apps_but_changes_no_default() {
        let c = ctx();
        let q = Questions::load().unwrap();
        let mut t = Tour::default();
        let office = q.uses.iter().find(|u| u.id == "office").unwrap();
        t.set_use("office", &office.apps, true);
        let p = plan(&t, &c);
        assert_eq!(p.apps.len(), office.apps.len());
        assert!(p.defaults.is_empty() && p.remove.is_empty());
        // one of them is left out in the review; chosen anew, all come
        t.leave(Leave::App("onlyoffice"));
        assert_eq!(plan(&t, &c).apps.len(), office.apps.len() - 1);
        t.set_use("office", &office.apps, false);
        t.set_use("office", &office.apps, true);
        assert_eq!(plan(&t, &c).apps.len(), office.apps.len());
    }

    #[test]
    fn what_the_review_leaves_out_is_answered_no() {
        let mut t = Tour::default();
        t.pick("browser", Some("brave"));
        t.away.insert("browser".into(), "firefox".into());
        t.leave(Leave::Gone("firefox"));
        assert_eq!((t.jobs.len(), t.away.len()), (1, 0));
        t.leave(Leave::App("brave"));
        assert_eq!(t.len(), 0);
        // and it can be chosen again
        t.pick("browser", Some("brave"));
        assert!(t.out.is_empty());
        t.leave(Leave::Default("browser"));
        assert_eq!(t.len(), 0);
        t.set_setting("bluetooth", true);
        t.leave(Leave::Set("bluetooth"));
        assert_eq!(t.len(), 0);
    }

    #[test]
    fn answers_survive_the_file() {
        let mut t = Tour { step: "look".into(), look: "windows".into(), ..Default::default() };
        t.pick("browser", Some("brave"));
        let back: Tour = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(back, t);
        assert!(back.begun() && !Tour::default().begun());
        // a file from before it was there
        assert_eq!(serde_json::from_str::<crate::config::Settings>("{\"language\":\"ar\"}").unwrap().tour, Tour::default());
    }

    #[test]
    fn the_steps_in_order() {
        assert_eq!(STEPS, ["welcome", "everyday", "uses", "look", "comfort", "review", "apply", "done"]);
        assert_eq!(STEPS[REVIEW], "review");
        // back: only to what is done, never out of a run or its result
        let open = |cur: usize| (0..STEPS.len()).filter(|i| crate::steps::opens(*i, cur)).collect::<Vec<_>>();
        assert_eq!(open(0), Vec::<usize>::new());
        assert_eq!(open(3), [0, 1, 2]);
        assert_eq!(open(REVIEW), [0, 1, 2, 3, 4]);
        assert!(open(REVIEW + 1).is_empty() && open(REVIEW + 2).is_empty());
    }
}
