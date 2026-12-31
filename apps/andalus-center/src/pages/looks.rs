//! The look of the desktop (control center). Every part has a heading that says how things are, a
//! desktop in small that shows at once what is looked at, and beside it the part's own settings
//! (`parts`). The first part, the overall look, has the ready looks under the desktop.
//!
//! What is a picture is only looked at when it is pressed: the one button under the desktop uses it,
//! at once where that is possible (`now`), else it adds it to what the review will carry out. After
//! that the desktop can be compared with how it was, and put back. A plain setting works by itself.
//!
//! The live values, installed themes and preview images are read off the UI thread
//! (`lookdata::load`).
use super::home::heading;
use crate::column::Cols;
use crate::engine::{self, Ctx, Level, TState};
use crate::i18n::{lang, tr, trf, trn};
use crate::lookdata::{LookCtx, LOGIN_MATCH};
use crate::desktop::Desk;
use crate::pic::Pic;
use crate::shelf::{Card, Shelf};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::kit;
use crate::now;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::Source;
use andalus_core::tweaks::Tweak;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

mod parts;

/// A desktop in small is this wide by high.
const SHAPE: f64 = 1.55;

type Currents = BTreeMap<String, andalus_core::look::Current>;
type Runs = BTreeMap<String, crate::lookdata::GroupRun>;

/// The same thing by night and by day. (Plasma's own panels follow the colours by day and by night: by
/// night they are left as they are.)
const PAIRS: [(&str, &str); 9] = [
    ("look-colors-materialyou", "look-colors-materialyou-light"),
    ("look-colors-andalus-dark", "look-colors-andalus-light"),
    ("look-colors-breeze-dark", "look-colors-breeze-light"),
    ("look-icons-andalus", "look-icons-andalus-light"),
    ("look-icons-papirus", "look-icons-papirus-light"),
    ("look-icons-breeze-dark", "look-icons-breeze"),
    ("look-gtk-adw-dark", "look-gtk-adw-light"),
    ("look-konsole-andalus", "look-konsole-andalus-light"),
    ("look-plasma-breeze-dark", "look-plasma-default"),
];

/// The half of an option for the day, or for the night; itself, where it has no halves.
fn side(id: &str, light: bool) -> &str {
    let p = PAIRS.iter().find(|p| p.0 == id || p.1 == id);
    p.map_or(id, |p| if light { p.1 } else if id == "look-plasma-default" { id } else { p.0 })
}

/// Is this the light/dark switch: the colours and more, each with a half for the day and one for the
/// night, all of the same side? Then: is it the light one?
pub fn side_of(ctx: &Ctx, ids: &[String]) -> Option<bool> {
    let all = |light: bool| ids.iter().all(|id| PAIRS.iter().any(|p| if light { p.1 == id } else { p.0 == id }));
    let colours = ids.iter().any(|id| ctx.tweak(id).is_some_and(|t| t.choice.as_deref() == Some("colors")));
    (ids.len() > 1 && colours).then(|| [true, false].into_iter().find(|l| all(*l))).flatten()
}

/// Are they the same but for day and night?
fn same(a: &str, b: &str) -> bool {
    side(a, true) == side(b, true)
}

/// The Andalus desktop: what its taskbar comes with.
const WHOLE: &str = "andalus-desktop";

type Picks = Vec<(String, String)>;

/// A picture that stands for one option, or for a few that belong together.
struct OptionCard {
    picks: Picks,
    card: Card,
    pic: Pic,
}

/// A look that is ready to be used.
struct ReadyCard {
    id: String,
    card: Card,
    pic: Pic,
}

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    /// what is so on the desktop, read anew after every change
    lc: RefCell<Rc<LookCtx>>,
    /// the groups that were changed at once from here, and which reading of `lc` is the newest
    used: RefCell<BTreeSet<String>>,
    turn: Cell<u32>,
    /// the heading
    status: Rc<kit::Status>,
    /// where the open part's own settings are
    rooms: Cols,
    open: Cell<&'static crate::order::Part>,
    cards: RefCell<Vec<OptionCard>>,
    /// the open part's rows: each shows again how it stands
    rows: RefCell<Vec<Rc<dyn Fn()>>>,
    ready: RefCell<Vec<ReadyCard>>,
    /// the pictures are drawn for the day
    day: Cell<bool>,
    /// where light or dark is chosen in the open part
    slot: RefCell<Option<gtk::Box>>,
    /// lays the page out anew
    lay: RefCell<Rc<dyn Fn()>>,
    preview: Pic,
    /// what the option that was pressed last is
    said: gtk::Label,
    /// how far the preview's window is on its way into the panel
    way: Rc<Cell<f64>>,
    /// the group whose option was pressed last: the preview shows what it needs to be seen
    near: RefCell<Option<String>>,
    /// what is only looked at: it is gone with the page, and never goes to the review by itself
    tried: RefCell<BTreeMap<String, String>>,
    /// the row under the words: a button to use what is looked at, or how it was before
    act: gtk::Stack,
    go: gtk::Button,
    out: gtk::Button,
    compare: kit::Choice,
    back: gtk::Button,
    /// the preview shows how it was
    past: Cell<bool>,
    tag: gtk::Label,
}

/// How the desktop was before the first change of its look since the app was opened, and the runs that
/// changed it, the newest first.
#[derive(Clone)]
struct Before {
    lc: Rc<LookCtx>,
    /// a run, and whether it was one of this page (nothing else is in it)
    runs: Vec<(String, bool)>,
}

thread_local! {
    static BEFORE: RefCell<Option<Before>> = const { RefCell::new(None) };
    /// what was read last, whichever page read it
    static LAST: RefCell<Option<Rc<LookCtx>>> = const { RefCell::new(None) };
}

/// The groups whose option or value is another one.
fn changed(a: &Currents, b: &Currents) -> Vec<String> {
    b.iter().filter(|(g, c)| a.get(*g).is_some_and(|x| x.option != c.option || x.value != c.value)).map(|(g, _)| g.clone()).collect()
}

/// The runs that made `new` out of `old`: one that changed a group and was not known there before.
fn new_runs(old: (&Currents, &Runs), new: (&Currents, &Runs)) -> Vec<String> {
    let v: BTreeSet<String> = changed(old.0, new.0).iter().filter_map(|g| new.1.get(g).map(|r| r.run.clone())).filter(|r| !old.1.values().any(|x| x.run == *r)).collect();
    v.into_iter().rev().collect()
}

/// The desktop was read anew: is there a before to compare it with?
fn remember(new: &Rc<LookCtx>, ours: bool) {
    let Some(old) = LAST.replace(Some(new.clone())) else { return };
    BEFORE.with_borrow_mut(|b| {
        let runs = new_runs((&old.currents, &old.runs), (&new.currents, &new.runs));
        if !runs.is_empty() {
            let b = b.get_or_insert_with(|| Before { lc: old.clone(), runs: vec![] });
            for r in runs.into_iter().rev().filter(|r| !b.runs.iter().any(|x| x.0 == *r)).collect::<Vec<_>>() {
                b.runs.insert(0, (r, ours));
            }
        }
        // (all is as it was: nothing to compare)
        if b.as_ref().is_some_and(|b| changed(&b.lc.currents, &new.currents).is_empty()) {
            *b = None;
        }
    });
}

/// An option's name; a brand stays left to right inside Arabic.
fn name_of(t: &Tweak) -> String {
    // (what one sees, where the data has a theme's name)
    if let Some(n) = t.id.strip_prefix("look-").and_then(|id| crate::i18n::try_tr(&format!("lk7.o.{id}"))) {
        return n.into();
    }
    let n = t.name_in(lang());
    if crate::i18n::is_arabic() && !n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) { widgets::ltr(&n) } else { n.to_string() }
}

/// The option in effect: the one whose value is set, or, when nothing is set at all (a fresh
/// desktop: the key is unset), the group's stock option.
fn current(ctx: &Ctx, lc: &LookCtx, group: &str) -> Option<String> {
    let c = lc.currents.get(group)?;
    c.option.clone().or_else(|| if c.value.as_deref().is_none_or(str::is_empty) { lc.look.default_option(group, &ctx.tweaks).map(|t| t.id.clone()) } else { None })
}

impl Ui {
    fn lc(&self) -> Rc<LookCtx> {
        self.lc.borrow().clone()
    }

    fn now(&self, group: &str) -> Option<String> {
        let lc = self.lc();
        // (while it is being changed: what the person wants)
        let st = self.st.upgrade().filter(|_| self.used.borrow().contains(group));
        let wanted = st.and_then(|st| lc.look.options(group, &self.ctx.tweaks).into_iter().find(|t| now::busy(&st, &t.id) && now::shown(&st, &t.id)).map(|t| t.id.clone()));
        wanted.or_else(|| current(&self.ctx, &lc, group))
    }

    fn busy(&self, st: &Studio) -> bool {
        let lc = self.lc();
        self.used.borrow().iter().any(|g| lc.look.options(g, &self.ctx.tweaks).iter().any(|t| now::busy(st, &t.id)))
    }

    /// The login screen copies the look, and the look changed since.
    fn again(&self, group: &str) -> bool {
        self.lc().login_outdated && self.now(group).as_deref() == Some(LOGIN_MATCH)
    }

    /// What the page shows for a group: what is looked at, what was chosen, else what is.
    fn shown(&self, st: &Studio, group: &str) -> Option<&Tweak> {
        let tried = self.tried.borrow().get(group).cloned();
        tried.map_or_else(|| self.kept(st, group), |id| self.ctx.tweak(&id))
    }

    /// What will be so after the review.
    fn kept(&self, st: &Studio, group: &str) -> Option<&Tweak> {
        let id = st.waiting.borrow().look.get(group).cloned().or_else(|| self.now(group))?;
        self.ctx.tweak(&id)
    }

    /// What a ready look sets here, for the day or the night as it is now: its options for the parts
    /// this desktop has.
    fn options(&self, st: &Studio, preset: &str) -> Picks {
        let (lc, light) = (self.lc(), self.light(st));
        let Some(p) = lc.look.preset(preset) else { return vec![] };
        let here = |g: &String| lc.look.choices.iter().any(|c| c.id == *g && andalus_core::look::shown(&c.desktops, lc.plasma));
        p.picks
            .iter()
            .filter_map(|id| self.ctx.tweak(side(id, light)))
            .filter(|t| t.choice.as_ref().is_some_and(here) && andalus_core::look::shown(&t.desktops, lc.plasma) && !matches!(self.ctx.state(&t.id), TState::Unavailable(_)))
            .filter_map(|t| t.choice.clone().map(|g| (g, t.id.clone())))
            .collect()
    }

    /// Is this ready look the one in use?
    fn is_used(&self, own: &Picks) -> bool {
        !own.is_empty() && own.iter().all(|(g, id)| self.now(g).is_some_and(|n| same(&n, id)))
    }

    /// Is what the page shows light?
    fn light(&self, st: &Studio) -> bool {
        let scheme = self.shown(st, "colors").and_then(|t| crate::mock::value(Some(t), "scheme")).or_else(|| self.lc().currents.get("colors").and_then(|c| c.value.clone()));
        scheme.is_some_and(|s| crate::desktop::is_bright(&self.lc(), &s))
    }

    /// The other half of everything that has one. None: the colours in use have only this one.
    fn turned(&self, st: &Studio, light: bool) -> Option<Picks> {
        let half = |g: &str| self.shown(st, g).map(|t| t.id.clone()).filter(|id| side(id, light) != id).map(|id| (g.to_string(), side(&id, light).to_string()));
        let colors = half("colors")?;
        Some(["icons", "gtk-theme", "konsole-profile", "plasma-style"].iter().filter_map(|g| half(g)).filter(|(_, id)| !matches!(self.ctx.state(id), TState::Unavailable(_))).chain([colors]).collect())
    }

    /// Light or dark was pressed: like a picture it is only looked at, and the button under the desktop
    /// uses it. (It once changed at once where that was possible, and else went to the review: nobody
    /// could know which.)
    fn turn_to(&self, light: bool) {
        let Some(st) = self.st.upgrade() else { return };
        if self.light(&st) == light {
            return self.sync();
        }
        let Some(new) = self.turned(&st, light) else { return self.sync() };
        self.near.replace(None);
        self.past.set(false);
        // (it is so already: only what was looked at, or waits, is the other half)
        if new.iter().all(|(g, id)| self.now(g).as_ref() == Some(id)) {
            return self.choose(new.iter().map(|(g, id)| (g.as_str(), id.as_str())));
        }
        self.tried.replace(new.iter().cloned().collect());
        self.sync();
    }

    /// Choose options; one that is in effect already needs no change.
    fn choose<'a>(&self, options: impl IntoIterator<Item = (&'a str, &'a str)>) {
        let Some(st) = self.st.upgrade() else { return };
        for (group, id) in options {
            let same = self.now(group).as_deref() == Some(id);
            let mut w = st.waiting.borrow_mut();
            if same {
                w.look.remove(group);
            } else {
                w.look.insert(group.to_string(), id.to_string());
            }
        }
        self.tried.borrow_mut().clear();
        self.sync();
    }

    /// Take options back out of what waits.
    fn take_out<'a>(&self, groups: impl IntoIterator<Item = &'a str>) {
        let Some(st) = self.st.upgrade() else { return };
        for g in groups {
            st.waiting.borrow_mut().look.remove(g);
        }
        self.tried.borrow_mut().clear();
        self.sync();
    }

    /// Only look at these; the same once more: back to what there was.
    fn look_at(&self, options: &[(String, String)]) {
        let new: BTreeMap<String, String> = options.iter().cloned().collect();
        let same = *self.tried.borrow() == new;
        self.tried.replace(if same { BTreeMap::new() } else { new });
        self.past.set(false);
        self.sync();
    }

    /// Does some of this wait, and is all the rest chosen or so already?
    fn added(&self, st: &Studio, options: &[(String, String)]) -> bool {
        options.iter().any(|(g, id)| st.waiting.borrow().look.get(g) == Some(id)) && options.iter().all(|(g, id)| self.kept(st, g).is_some_and(|t| t.id == *id))
    }

    /// Andalus' taskbar is looked at where there is none: it comes with the whole desktop.
    fn whole(&self, own: &[(String, String)]) -> bool {
        matches!(own, [(g, _)] if g == "taskbar-style") && !parts::has_bar(self)
    }

    /// The one button: use what is looked at.
    fn use_it(&self) {
        let Some(st) = self.st.upgrade() else { return };
        if self.whole(&self.tried.borrow().clone().into_iter().collect::<Vec<_>>()) {
            st.waiting.borrow_mut().tweaks.insert(WHOLE.into());
            return self.sync();
        }
        let own: Vec<(String, String)> = self.tried.borrow().clone().into_iter().collect();
        let new: Vec<String> = own.iter().filter(|(g, id)| self.now(g).as_ref() != Some(id)).map(|(_, id)| id.clone()).collect();
        if new.is_empty() || new.iter().any(|id| !now::can_be_now(&st, id)) {
            self.choose(own.iter().map(|(g, id)| (g.as_str(), id.as_str())));
            // (still in view: the button now takes it out again)
            return self.look_at(&own);
        }
        self.used.borrow_mut().extend(own.iter().map(|(g, _)| g.clone()));
        self.tried.borrow_mut().clear();
        now::do_now(&st, &new, true);
    }

    /// Put back what was changed since the app was opened.
    fn put_back(&self) {
        let (Some(st), Some(b)) = (self.st.upgrade(), BEFORE.with_borrow(Clone::clone)) else { return };
        self.past.set(false);
        match b.runs.as_slice() {
            // (the review's run may hold other things, too: it is asked, with all that is in it)
            [(run, false)] => super::center::confirm_undo(&st, run.clone()),
            r if r.iter().all(|x| x.1) => {
                let now = self.lc();
                let groups = changed(&b.lc.currents, &now.currents);
                let ids = groups.iter().flat_map(|g| [current(&self.ctx, &b.lc, g), current(&self.ctx, &now, g)]).flatten().collect();
                self.used.borrow_mut().extend(groups);
                now::put_back(&st, r.iter().map(|x| x.0.clone()).collect(), ids);
            }
            _ => st.go("history"),
        }
        self.sync();
    }

    /// Escape: back to how it is.
    fn end_look(&self) -> bool {
        let some = !self.tried.borrow().is_empty() || self.past.get();
        if some {
            self.tried.borrow_mut().clear();
            self.past.set(false);
            self.sync();
        }
        some
    }

    /// A card was pressed: it is shown in the preview.
    fn press(&self, picks: &Picks) {
        self.near.replace(picks.last().map(|p| p.0.clone()));
        self.way.set(0.0);
        self.look_at(picks);
    }

    /// A plain setting is being chosen: the desktop shows what it is about.
    fn about_group(&self, group: &str, id: &str) {
        self.near.replace(Some(group.to_string()));
        self.tried.borrow_mut().clear();
        self.past.set(false);
        self.way.set(0.0);
        if id == "look-minimize-magiclamp" || id == "look-minimize-squash" {
            Desk::play(&self.preview, &self.way);
        }
    }

    /// What an option is.
    fn about(&self, t: &Tweak) -> String {
        let mut s = t.description_in(lang()).to_string();
        if t.requires_apps.iter().any(|a| self.ctx.cat.app(a).is_some_and(|x| x.source == Source::Aur) && !self.ctx.installed.contains_key(a.as_str())) {
            s = format!("{s} {}", tr("lk.from_aur"));
        }
        if t.community {
            s = format!("{s} {}", tr("p6.community_tip"));
        }
        s.trim().to_string()
    }

    /// The words under the preview, and the button for it. The room is the same in every case.
    fn say(&self, st: &Studio) {
        let tried = self.tried.borrow().clone();
        let own: Vec<(String, String)> = tried.iter().map(|(g, i)| (g.clone(), i.clone())).collect();
        let before = BEFORE.with_borrow(|b| b.as_ref().map(|b| b.runs.clone()));
        self.go.set_sensitive(true);
        if self.busy(st) {
            self.words("", tr("lk7.changing"));
            self.go.set_sensitive(false);
            self.act.set_visible_child_name("none");
            return;
        }
        if own.is_empty() {
            let waits = !st.waiting.borrow().look.is_empty();
            self.words("", tr(if self.past.get() { "lk7.was" } else if waits { "lk7.rest_w" } else if self.cards.borrow().is_empty() && self.open.get().id != "colors" && (self.open.get().id != "taskbar" || !self.lc().plasma) { "lk7.rest_only" } else { "lk7.rest" }));
            if let Some(runs) = &before {
                let one = runs.len() == 1 || runs.iter().all(|r| r.1);
                self.back.set_label(tr(if one { "lk7.back" } else { "lk7.history" }));
                self.compare.set(if self.past.get() { "before" } else { "now" });
            }
            self.act.set_visible_child_name(if before.is_some() { "after" } else { "none" });
            return;
        }
        let ready = self.looks().into_iter().find(|p| self.options(st, &p.id).into_iter().collect::<BTreeMap<_, _>>() == tried);
        let near = self.near.borrow().clone();
        let asked = own.iter().find(|(g, _)| near.as_ref() == Some(g));
        let (name, about) = match (ready, asked.or(own.first()).and_then(|(_, id)| self.ctx.tweak(id))) {
            // (its icons are for the night only: said, not hidden)
            (Some(p), _) if p.id == "macos" && self.light(st) => (look_name(p), format!("{} {}", look_said(p), tr("lk7.mac_light"))),
            (Some(p), _) => (look_name(p), look_said(p)),
            (None, _) if tried.len() > 1 && tried.contains_key("colors") => (tr(if self.light(st) { "lk7.light" } else { "lk7.dark" }).to_string(), tr("lk7.turned").to_string()),
            (None, Some(t)) => (name_of(t), self.about(t)),
            _ => Default::default(),
        };
        let new: Vec<&String> = own.iter().filter(|(g, id)| self.now(g).as_ref() != Some(id)).map(|(_, id)| id).collect();
        let waits = own.iter().any(|(g, _)| st.waiting.borrow().look.contains_key(g));
        let whole = self.whole(&own);
        let (name, about) = if whole { (tr("lk7.bar_andalus").to_string(), tr("lk7.bar_andalus_d").to_string()) } else { (name, about) };
        let (how, button, row) = if self.added(st, &own) || (whole && st.waiting.borrow().tweaks.contains(WHOLE)) {
            (tr("lk7.waits").to_string(), "lk7.out", "out")
        } else if whole {
            (now::why_waits(st, WHOLE).unwrap_or_default(), "lk7.add", "use")
        } else if new.is_empty() {
            (tr(if waits { "lk7.other" } else { "lk7.in_use" }).to_string(), "lk7.keep", if waits { "use" } else { "none" })
        } else {
            match now::why_wait(st, &new).or_else(|| new.iter().any(|id| !now::can_be_now(st, id)).then(String::new)) {
                Some(why) => (why, "lk7.add", "use"),
                None => (String::new(), "lk7.use", "use"),
            }
        };
        let many = if ready.is_some() && new.len() > 1 { trn("lk7.n_changes", new.len(), &[]) } else { String::new() };
        self.words(&name, [about.as_str(), &many, &how].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ").trim());
        if row == "use" {
            self.go.set_label(tr(button));
        }
        self.act.set_visible_child_name(row);
    }

    fn words(&self, name: &str, what: &str) {
        // (a line that begins with a brand still reads from the right in Arabic)
        let mark = if crate::i18n::is_arabic() { "\u{200f}" } else { "" };
        let e = gtk::glib::markup_escape_text;
        self.said.set_markup(&if name.is_empty() { format!("{mark}{}", e(what)) } else { format!("{mark}<b>{}</b>  {}", e(name), e(what)) });
        self.said.set_tooltip_text(Some(what));
    }

    /// The Andalus desktop was chosen and waits: it brings a look and a taskbar of its own.
    fn brings(&self) -> bool {
        let own = |t: &String| self.ctx.tweak(t).is_some_and(|x| x.included.iter().any(|i| self.ctx.tweak(i).is_some_and(|y| y.choice.is_some())));
        self.st.upgrade().is_some_and(|st| st.waiting.borrow().tweaks.iter().any(own))
    }

    fn desk(&self, pick: impl Fn(&str) -> Option<String>, near: &str) -> Desk {
        let coming = self.brings();
        let pick = |g: &str| pick(g).or_else(|| (coming && g == "taskbar-style").then(|| "look-bar-glass-pill".to_string()));
        let lc = self.lc();
        // (a taskbar arranged by hand has no style of ours: the first stands for it, not Plasma's)
        let own = parts::has_bar(self);
        let pick = |g: &str| pick(g).or_else(|| (own && g == "taskbar-style").then(|| "look-bar-glass-pill".to_string()));
        Desk::new(&lc, |g| pick(g).and_then(|id| self.ctx.tweak(&id)), |g| lc.currents.get(g).and_then(|c| c.value.clone()).filter(|v| !v.is_empty() && pick(g).is_none()), near)
    }

    /// How it was.
    fn desk_before(&self, b: &Before, near: &str) -> Desk {
        let pick = |g: &str| current(&self.ctx, &b.lc, g);
        Desk::new(&b.lc, |g| pick(g).and_then(|id| self.ctx.tweak(&id)), |g| b.lc.currents.get(g).and_then(|c| c.value.clone()).filter(|v| !v.is_empty() && pick(g).is_none()), near)
    }

    /// Show the choices again.
    fn sync(&self) {
        let Some(st) = self.st.upgrade() else { return };
        let lc = self.lc();
        let look = st.waiting.borrow().look.clone();
        // (day or night: every picture is that half)
        let light = self.light(&st);
        let turned = self.day.replace(light) != light;
        for c in self.cards.borrow().iter() {
            let all = |f: &dyn Fn(&str, &str) -> bool| c.picks.iter().all(|(g, id)| f(g, id));
            let waits = c.picks.iter().any(|(g, _)| look.contains_key(g)) && all(&|g, id| self.kept(&st, g).is_some_and(|t| same(&t.id, id)));
            let tried = self.tried.borrow();
            let seen = tried.len() == c.picks.len() && all(&|g, id| tried.get(g).is_some_and(|x| same(x, id)));
            c.card.stands(all(&|g, id| self.now(g).is_some_and(|n| same(&n, id))), waits, seen);
            if turned && c.picks.iter().any(|(_, id)| side(id, light) != side(id, !light)) {
                if let Some(t) = c.picks.last().and_then(|(_, id)| self.ctx.tweak(side(id, light))) {
                    c.pic.show(crate::mock::option(&lc, t, &self.ctx.tweaks));
                }
            }
        }
        for r in self.ready.borrow().iter() {
            let own = self.options(&st, &r.id);
            r.card.stands(self.is_used(&own), self.added(&st, &own), *self.tried.borrow() == own.iter().cloned().collect());
            if turned {
                r.pic.show(self.small(&own));
            }
        }
        self.say(&st);
        let (title, sub) = parts::heading(self, &st);
        self.status.say(&title, &sub);
        for (_, p) in crate::order::all().filter(|(_, p)| p.page == "center-look") {
            let n = look.keys().filter(|g| lc.look.choice(g).is_some_and(|c| p.sections.contains(&c.section.as_str()))).count();
            st.part_count(p.id, n + p.tweaks.iter().filter(|t| st.waiting.borrow().tweaks.contains(**t)).count());
        }
        // what the open section is about is in sight: the switcher, the login screen, the fonts
        let p = self.open.get();
        let mine = |g: &str| lc.look.choice(g).is_some_and(|c| p.sections.contains(&c.section.as_str()));
        let near = self.near.borrow().clone().filter(|n| mine(n)).unwrap_or_else(|| parts::first(p.id).into());
        let before = BEFORE.with_borrow(Clone::clone).filter(|_| self.past.get());
        self.tag.set_visible(before.is_some());
        let desk = match &before {
            Some(b) => self.desk_before(b, &near),
            None => self.desk(|g| self.shown(&st, g).map(|t| t.id.clone()), &near),
        };
        self.preview.show(desk.on_way(&self.way).pic());
        let rows = self.rows.borrow().clone();
        rows.iter().for_each(|f| f());
        st.show_waiting();
    }
}

/// Something was changed at once, or put back: read the desktop anew, off the UI thread.
fn read_again(ui: &Rc<Ui>, st: &Rc<Studio>) {
    ui.sync();
    if ui.busy(st) {
        return;
    }
    let turn = ui.turn.get() + 1;
    ui.turn.set(turn);
    let (tw, sys, look, u) = (ui.ctx.tweaks.clone(), ui.ctx.sys.clone(), ui.ctx.look.clone(), Rc::downgrade(ui));
    st.spawn(async move {
        let r = engine::bg(move || crate::lookdata::load(look, tw, sys)).await;
        let Some(u) = u.upgrade().filter(|u| u.turn.get() == turn) else { return };
        if let Ok(lc) = r {
            let lc = Rc::new(lc);
            remember(&lc, true);
            u.lc.replace(lc);
            u.past.set(false);
            u.sync();
        }
    });
}

/// Why an option cannot be used here, as a sentence.
fn why_not(ctx: &Ctx, t: &Tweak) -> Option<String> {
    let TState::Unavailable(v) = ctx.state(&t.id) else { return None };
    let s = v.first().map(|x| x.render(lang())).unwrap_or_default();
    let mut c = s.chars();
    Some(c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_else(|| tr("look.unavailable").into()))
}

/// The parts of the look set last that are not in effect, each with its reason.
fn unmet(ui: &Rc<Ui>) -> Option<gtk::Box> {
    let all: Vec<String> = ui.lc().unmet.iter().filter_map(|u| ui.ctx.tweak(&u.id).map(|t| format!("{}: {}", name_of(t), crate::lookdata::plain_reason(u)))).collect();
    if all.is_empty() {
        return None;
    }
    let b = widgets::notice(Level::Info, tr("look.unmet"), &all.join("\n"));
    let exact: Vec<String> = ui.lc().unmet.iter().map(|u| u.why.render(lang())).collect();
    b.set_tooltip_text(Some(&exact.join("\n")));
    Some(b)
}

impl Ui {
    /// The ready looks: one that has a day and a night is one.
    fn looks(&self) -> Vec<&andalus_core::look::Preset> {
        self.ctx.look.presets.iter().filter(|p| !p.picks.is_empty() && (p.pair.is_empty() || !p.light)).collect()
    }

    /// The small picture of a ready look.
    fn small(&self, own: &Picks) -> Pic {
        self.desk(|g| own.iter().find(|(x, _)| x == g).map(|(_, id)| id.clone()).or_else(|| self.now(g)), "").near_pic()
    }
}

/// A ready look's name here ("Andalus": day and night are chosen beside it).
fn look_name(p: &andalus_core::look::Preset) -> String {
    if p.id == "andalus" { tr("lk7.andalus").into() } else { p.name_in(lang()).to_string() }
}

fn look_said(p: &andalus_core::look::Preset) -> String {
    if p.id == "andalus" { tr("lk7.andalus_d").into() } else { p.description_in(lang()).to_string() }
}

/// The ready looks, small, and the way to keep one's own.
fn ready(ui: &Rc<Ui>, st: &Rc<Studio>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("ready");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("group-line");
    let h = heading(tr("lk.ready"));
    h.set_hexpand(true);
    line.append(&h);
    for (text, tip, save) in [("lk.save", "look.save_d", true), ("lk.load", "look.load_d", false)] {
        let l = kit::quiet_button(tr(text));
        l.set_tooltip_text(Some(tr(tip)));
        let (u, w) = (Rc::downgrade(ui), Rc::downgrade(st));
        l.connect_clicked(move |_| {
            let (Some(u), Some(st)) = (u.upgrade(), w.upgrade()) else { return };
            if save {
                super::look::save_look(&st, &u.ctx, &u.lc());
            } else {
                let (ctx, lc, u) = (u.ctx.clone(), u.lc(), Rc::downgrade(&u));
                super::look::load_look(&st, &ctx, &lc, move |st, ids| {
                    let Some(u) = u.upgrade() else { return };
                    let got: Picks = ids.into_iter().filter_map(|id| u.ctx.tweak(&id).and_then(|t| t.choice.clone()).map(|g| (g, id))).filter(|(g, id)| u.now(g).as_ref() != Some(id)).collect();
                    if got.is_empty() {
                        st.toast(tr("look.same"));
                    }
                    u.choose(got.iter().map(|(g, id)| (g.as_str(), id.as_str())));
                });
            }
        });
        line.append(&l);
    }
    b.append(&line);
    let sh = Shelf::new(9.0, 4.0);
    sh.set_gaps(0.5, 0.6);
    let mut all = vec![];
    for p in ui.looks() {
        let pic = Pic::free(Box::new(|_, _, _, _| {}), 150.0);
        pic.show(ui.small(&ui.options(st, &p.id)));
        let face = gtk::Button::new();
        let card = Card::new(&face, &pic, &look_name(p), None);
        card.in_words(true, "kit.waiting");
        face.set_tooltip_text(Some(&look_said(p)));
        let (u, id) = (Rc::downgrade(ui), p.id.clone());
        face.connect_clicked(move |_| {
            if let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                let own = u.options(&st, &id);
                u.near.replace(None);
                u.look_at(&own);
            }
        });
        sh.put(&card);
        all.push(ReadyCard { id: p.id.clone(), card, pic });
    }
    // (all in one line under the desktop, so that they are seen without scrolling)
    sh.set_columns(9.0, 4.0, Some(all.len().max(1)));
    ui.ready.replace(all);
    b.append(&sh);
    b
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        if !ctx.sys.is_arch() {
            holder.append(&widgets::notice(Level::Info, tr("look.unsupported"), tr("look.unsupported_d")));
            return;
        }
        let spin = widgets::spinner_box(tr("look.reading"));
        holder.append(&spin);
        let (st2, ctx2, holder2) = (st.clone(), ctx.clone(), holder.clone());
        let page = st.page.borrow().clone();
        let (tw, sys, look) = (ctx.tweaks.clone(), ctx.sys.clone(), ctx.look.clone());
        st.spawn(async move {
            let r = engine::bg(move || crate::lookdata::load(look, tw, sys)).await;
            holder2.remove(&spin);
            // the user may have left the page meanwhile (or left it and come back: that is another one)
            if *st2.page.borrow() != page || holder2.root().is_none() {
                return;
            }
            match r {
                Ok(lc) => show(&st2, &ctx2, &holder2, Rc::new(lc), at),
                Err(e) => holder2.append(&label(&trf("look.error", &[&e]), &["level-fail"])),
            }
        });
    });
    holder.upcast()
}

/// The part that has this group, option or setting.
fn part_of(ctx: &Ctx, at: Option<&str>) -> Option<&'static crate::order::Part> {
    crate::order::find("center-look", at, Some(ctx)).map(|f| f.1)
}

fn show(st: &Rc<Studio>, ctx: &Rc<Ctx>, holder: &gtk::Box, lc: Rc<LookCtx>, at: Option<String>) {
    // opened at a part, a group or an option; else where one was
    let last = st.waiting.borrow().look_tab.clone();
    let Some(first) = part_of(ctx, at.as_deref().or(last.as_deref())) else { return };
    st.waiting_from_env(ctx);
    // what was carried out meanwhile waits no longer
    st.waiting.borrow_mut().look.retain(|g, id| current(ctx, &lc, g).as_ref() != Some(id) || (lc.login_outdated && id == LOGIN_MATCH));
    let said = label("", &["look-said"]);
    said.set_ellipsize(gtk::pango::EllipsizeMode::End);
    said.set_valign(gtk::Align::Start);
    said.set_yalign(0.0);
    said.set_hexpand(true);
    let preview = Pic::free(Box::new(|_, _, _, _| {}), 300.0);
    preview.add_css_class("look-preview");
    preview.set_valign(gtk::Align::Start);
    let act = gtk::Stack::builder().hhomogeneous(false).vhomogeneous(true).build();
    act.add_css_class("look-use");
    let line = |id: &str, w: &[&gtk::Widget]| {
        let b = adw::WrapBox::builder().child_spacing(8).line_spacing(6).valign(gtk::Align::Center).build();
        w.iter().for_each(|w| b.append(*w));
        act.add_named(&b, Some(id));
    };
    let (go, out, back) = (kit::main_button(tr("lk7.add")), kit::button(tr("lk7.out")), kit::quiet_button(tr("lk7.back")));
    let compare = kit::seg(tr("lk7.compare"), &[("before", tr("lk7.before")), ("now", tr("lk7.now"))], "now");
    line("none", &[]);
    line("use", &[go.upcast_ref()]);
    line("out", &[out.upcast_ref()]);
    line("after", &[compare.widget().upcast_ref(), back.upcast_ref()]);
    let tag = label(tr("lk7.before"), &["look-tag"]);
    tag.set_wrap(false);
    tag.set_halign(gtk::Align::Start);
    tag.set_valign(gtk::Align::Start);
    tag.set_visible(false);
    remember(&lc, false);
    let ui = Rc::new(Ui {
        st: Rc::downgrade(st),
        ctx: ctx.clone(),
        lc: RefCell::new(lc),
        used: RefCell::default(),
        turn: Cell::new(0),
        status: kit::status(st),
        rooms: Cols::with(470, 3, 18),
        open: Cell::new(first),
        cards: RefCell::default(),
        rows: RefCell::default(),
        ready: RefCell::default(),
        day: Cell::new(false),
        slot: RefCell::default(),
        lay: RefCell::new(Rc::new(|| {})),
        preview,
        said,
        way: Rc::default(),
        near: RefCell::default(),
        tried: RefCell::default(),
        act,
        go,
        out,
        compare,
        back,
        past: Cell::new(false),
        tag,
    });
    ui.day.set(ui.light(st));
    let on = |b: &gtk::Button, f: fn(&Ui)| {
        let u = Rc::downgrade(&ui);
        b.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                f(&u);
            }
        });
    };
    on(&ui.go, Ui::use_it);
    on(&ui.back, Ui::put_back);
    on(&ui.out, |u| {
        let own: Picks = u.tried.borrow().clone().into_iter().collect();
        if let Some(st) = u.st.upgrade().filter(|_| u.whole(&own)) {
            st.waiting.borrow_mut().tweaks.remove(WHOLE);
            return u.sync();
        }
        u.take_out(own.iter().map(|x| x.0.as_str()));
        u.look_at(&own);
    });
    let u = Rc::downgrade(&ui);
    ui.compare.on_change(move |id| {
        if let Some(u) = u.upgrade() {
            u.past.set(id == "before");
            u.sync();
        }
    });
    let page = lay_out(&ui, st);
    holder.append(&page);
    let u = Rc::downgrade(&ui);
    st.waits(move || {
        if let Some(u) = u.upgrade() {
            u.sync();
        }
    });
    // what is changed at once, here or by an Undo in a message
    let (u, w) = (Rc::downgrade(&ui), Rc::downgrade(st));
    now::listen(st, &page, move || {
        if let (Some(u), Some(st)) = (u.upgrade(), w.upgrade()) {
            read_again(&u, &st);
        }
    });
    let keys = gtk::EventControllerKey::new();
    let u = Rc::downgrade(&ui);
    keys.connect_key_pressed(move |_, k, _, _| {
        let ended = k == gtk::gdk::Key::Escape && u.upgrade().is_some_and(|u| u.end_look());
        if ended { gtk::glib::Propagation::Stop } else { gtk::glib::Propagation::Proceed }
    });
    page.add_controller(keys);
    // the person's own wallpaper, once it is found: every desktop in small is drawn over it
    let p = page.downgrade();
    let studio = ctx.studio;
    let look = move || {
        let p = p.clone();
        crate::desktop::wall::look(studio, move || {
            if let Some(p) = p.upgrade() {
                crate::pic::draw_again(p.upcast_ref());
            }
        });
    };
    look();
    // (another may have been chosen in Studio meanwhile)
    let (p, id) = (page.downgrade(), Rc::new(Cell::new(None)));
    let id2 = id.clone();
    id.set(Some(st.win.connect_is_active_notify(move |win| {
        if p.upgrade().is_none() {
            if let Some(id) = id2.take() {
                win.disconnect(id);
            }
        } else if win.is_active() {
            look();
        }
    })));
    if let Some(g) = at.as_deref().and_then(|a| ctx.tweak(a).and_then(|t| t.choice.clone()).or_else(|| ctx.look.choice(a).map(|c| c.id.clone()))) {
        ui.near.replace(Some(g));
    }
    st.is_at(first);
    open(&ui, st, first, at.as_deref());
    let u = Rc::downgrade(&ui);
    st.on_part(move |part| {
        let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return false };
        let p = crate::order::by_id(part).map(|f| f.1).filter(|p| p.page == "center-look");
        if let Some(p) = p {
            open(&u, &st, p, None);
        }
        p.is_some()
    });
    st.keep(ui);
}

/// Show a part, and in it the one that was looked for.
fn open(ui: &Rc<Ui>, st: &Rc<Studio>, p: &'static crate::order::Part, at: Option<&str>) {
    ui.open.set(p);
    // (another part: what was looked at in the last one is over)
    ui.tried.borrow_mut().clear();
    ui.past.set(false);
    ui.way.set(0.0);
    st.waiting.borrow_mut().look_tab = Some(p.id.into());
    ui.cards.take();
    ui.rows.take();
    ui.slot.take();
    while let Some(c) = ui.rooms.first_child() {
        c.unparent();
    }
    parts::fill(ui, st, p, at);
    let lay = ui.lay.borrow().clone();
    lay();
    ui.sync();
    if let Some(at) = at.filter(|a| crate::order::by_id(a).is_none()) {
        // (a picture may stand for several options: it has the name of the first)
        let first = ui.cards.borrow().iter().find(|c| c.picks.iter().any(|(g, id)| g == at || same(id, at))).and_then(|c| c.picks.first().map(|p| p.1.clone()));
        kit::arrive_at(&ui.rooms, first.as_deref().unwrap_or(at));
    }
}

/// The heading over two halves: the desktop in small with what belongs to it, and the settings. Each
/// scrolls for itself. In a small window all of it is one page, with the words beside the desktop.
fn lay_out(ui: &Rc<Ui>, st: &Rc<Studio>) -> gtk::Box {
    let over = gtk::Overlay::new();
    over.set_child(Some(&ui.preview));
    over.add_overlay(&ui.tag);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.append(&ui.said);
    words.append(&ui.act);
    let ready = ready(ui, st);
    let notes = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if let Some(b) = unmet(ui) {
        notes.append(&b);
    }
    if !ui.lc().plasma && ui.lc().hidden_groups() > 0 {
        notes.append(&label(&trf("look.kde_hidden_d", &[&ui.lc().hidden_groups()]), &["group-note"]));
    }
    notes.set_visible(notes.first_child().is_some());
    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.add_css_class("look-court");
    left.add_css_class("look-end");
    let scroll = |w: &gtk::Widget| {
        let s = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(w).vexpand(true).hexpand(true).build();
        s.add_css_class("shelf-in");
        // (its own height, also when the bar takes from the room: it scrolls, and no picture shrinks)
        if let Some(v) = s.child().and_downcast::<gtk::Viewport>() {
            v.set_vscroll_policy(gtk::ScrollablePolicy::Natural);
        }
        s
    };
    let half = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let g = gtk::Grid::new();
    g.set_column_homogeneous(true);
    g.add_css_class("look-grid");
    half.add_css_class("look-end");
    left.set_valign(gtk::Align::Start);
    half.set_valign(gtk::Align::Start);
    let (ls, rs, all) = (scroll(left.upcast_ref()), scroll(half.upcast_ref()), scroll(g.upcast_ref()));
    let (turn, show_turn) = parts::light_or_dark(ui);
    let u = Rc::downgrade(ui);
    let g2 = g.clone();
    let lay: Rc<dyn Fn()> = Rc::new(move || {
        let Some(u) = u.upgrade() else { return };
        let part = u.open.get().id;
        let (overall, words_only) = (part == "colors", part == "access");
        // (a small window: the overall look and the page of words are one column; elsewhere the
        // settings stand beside the desktop, so that the first of them are seen at once)
        let tight = theme::width() == Width::Small;
        let small = tight && (overall || words_only);
        if let Some(a) = g2.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() {
            a.set_vscrollbar_policy(if small { gtk::PolicyType::Automatic } else { gtk::PolicyType::Never });
        }
        for w in [over.upcast_ref::<gtk::Widget>(), words.upcast_ref(), ready.upcast_ref(), notes.upcast_ref()] {
            w.unparent();
        }
        ls.unparent();
        rs.unparent();
        u.rooms.unparent();
        turn.unparent();
        if let Some(s) = u.slot.borrow().clone() {
            if small { words.prepend(&turn) } else { s.append(&turn) }
            let mut rows = u.rows.borrow_mut();
            if !rows.iter().any(|r| Rc::ptr_eq(r, &show_turn)) {
                rows.push(show_turn.clone());
            }
        }
        let gap = if small { theme::rem(1.0) } else { 0 };
        if small { g2.add_css_class("look-end") } else { g2.remove_css_class("look-end") }
        g2.set_column_spacing(gap as u32);
        g2.set_row_spacing(gap as u32);
        ready.set_visible(overall);
        u.preview.set_shape(if small { 1.75 } else if overall { if theme::width() == Width::Widest { 2.1 } else { 2.25 } } else if tight { if part == "login" { 1.75 } else { 1.4 } } else { SHAPE });
        u.said.set_lines(if tight { 5 } else { 3 });
        // (the ready looks are to be seen, too: there the button is beside the words)
        let beside = overall && !small;
        words.set_orientation(if beside { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical });
        u.act.set_valign(if beside { gtk::Align::Start } else { gtk::Align::Fill });
        // (as wide as the widest row in it: the words beside it keep their lines)
        u.act.set_hhomogeneous(beside);
        for row in ["none", "use", "out", "after"].iter().filter_map(|n| u.act.child_by_name(n)) {
            row.set_halign(if beside { gtk::Align::End } else { gtk::Align::Fill });
        }
        let room = |w: &gtk::Widget, x, y, a| g2.attach(w, x, y, a, 1);
        match (words_only, small) {
            (true, true) => room(u.rooms.upcast_ref(), 0, 0, 5),
            (false, true) => {
                room(over.upcast_ref(), 0, 0, 3);
                room(words.upcast_ref(), 3, 0, 2);
                room(ready.upcast_ref(), 0, 1, 5);
                room(notes.upcast_ref(), 0, 2, 5);
                room(u.rooms.upcast_ref(), 0, 3, 5);
            }
            _ => {
                half.append(&u.rooms);
                if words_only {
                    room(rs.upcast_ref(), 0, 0, 5);
                } else {
                    for w in [over.upcast_ref::<gtk::Widget>(), words.upcast_ref(), ready.upcast_ref(), notes.upcast_ref()] {
                        left.append(w);
                    }
                    room(ls.upcast_ref(), 0, 0, if overall { 3 } else { 2 });
                    room(rs.upcast_ref(), if overall { 3 } else { 2 }, 0, if overall { 2 } else { 3 });
                }
            }
        }
    });
    ui.lay.replace(lay);
    let u = Rc::downgrade(ui);
    let before = Cell::new(None);
    theme::follow(&all, move |w| {
        let Some(u) = u.upgrade() else { return };
        let old: Option<Width> = before.replace(Some(w));
        let turns = |x: Width| (x == Width::Small) != (w == Width::Small);
        if let Some(st) = u.st.upgrade().filter(|_| old.is_some_and(turns)) {
            // (the cards have another size in a small window)
            open(&u, &st, u.open.get(), None);
        } else if old != Some(w) {
            let lay = u.lay.borrow().clone();
            lay();
        }
    });
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.add_css_class("pg");
    page.add_css_class("k-page");
    page.add_css_class("look-pg");
    page.set_vexpand(true);
    page.append(&ui.status.root);
    page.append(&all);
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookdata::GroupRun;
    use andalus_core::look::Current;

    #[test]
    fn day_and_night_are_the_same_thing() {
        let all = andalus_core::tweaks::load().unwrap();
        for (d, l) in PAIRS {
            let group = |id: &str| all.iter().find(|t| t.id == id).and_then(|t| t.choice.clone()).unwrap_or_else(|| panic!("{id}"));
            assert_eq!(group(d), group(l));
            assert!(same(d, l) && side(d, true) == l && side(d, false) == d && side(l, true) == l);
        }
        assert_eq!(side("look-colors-breeze-light", false), "look-colors-breeze-dark");
        assert_eq!(side("look-plasma-default", false), "look-plasma-default");
        assert_eq!(side("look-colors-nord", true), "look-colors-nord");
        assert!(!same("look-colors-nord", "look-colors-breeze-dark"));
    }

    #[test]
    fn a_before_is_only_what_andalus_changed() {
        let c = |v: &[(&str, &str)]| -> Currents { v.iter().map(|(g, o)| (g.to_string(), Current { option: Some(o.to_string()), value: None })).collect() };
        let r = |v: &[(&str, &str)]| -> Runs { v.iter().map(|(g, r)| (g.to_string(), GroupRun { run: r.to_string(), alone: true })).collect() };
        let (old, new) = (c(&[("icons", "a"), ("cursor", "x")]), c(&[("icons", "b"), ("cursor", "y")]));
        assert_eq!(changed(&old, &new), ["cursor", "icons"]);
        assert!(changed(&old, &old.clone()).is_empty());
        // changed elsewhere (no run of ours), or by a run that was there before
        assert!(new_runs((&old, &r(&[])), (&new, &r(&[]))).is_empty());
        assert!(new_runs((&old, &r(&[("icons", "1")])), (&new, &r(&[("icons", "1")]))).is_empty());
        // the newest first
        assert_eq!(new_runs((&old, &r(&[("icons", "1")])), (&new, &r(&[("icons", "2"), ("cursor", "3")]))), ["3", "2"]);
    }
}
