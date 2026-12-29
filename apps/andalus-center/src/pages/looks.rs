//! The look of the desktop (control center): a desktop in small that shows at once what is chosen,
//! ready looks under it, and beside it the parts of the look as tabs, every option as a card. A
//! press on a card only shows it there, and ends the look at the one before. The one button under
//! the desktop uses it: at once where that is possible (`now`), else it adds it to what the review
//! will carry out. After that the desktop can be compared with how it was, and put back.
//!
//! The live values, installed themes and preview images are read off the UI thread
//! (`lookdata::load`).
use super::home::{heading, short};
use crate::engine::{self, Ctx, Level, TState};
use crate::i18n::{lang, tr, trf};
use crate::lookdata::{LookCtx, LOGIN_MATCH};
use crate::desktop::Desk;
use crate::mock;
use crate::pic::Pic;
use crate::shelf::{self, Card, Head, Shelf};
use crate::studio::{Mode, Studio};
use crate::theme::{self, Width};
use crate::kit;
use crate::now;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::Source;
use andalus_core::look::Choice;
use andalus_core::tweaks::Tweak;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

/// The sections as tabs: what one changes first, first (unknown ones come after these).
const TABS: [&str; 13] = ["colors", "taskbar", "icons", "files", "fonts", "buttons", "cursor", "style", "gtk", "effects", "terminal", "switcher", "login"];

/// A desktop in small is this wide by high.
const SHAPE: f64 = 1.55;

type Currents = BTreeMap<String, andalus_core::look::Current>;
type Runs = BTreeMap<String, crate::lookdata::GroupRun>;

struct Section {
    id: String,
    groups: Vec<Choice>,
    /// the part of the place it is (in the control center), with the settings that belong to it
    part: Option<&'static crate::order::Part>,
}

struct OptionCard {
    group: String,
    id: String,
    card: Card,
}

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    /// what is so on the desktop, read anew after every change
    lc: RefCell<Rc<LookCtx>>,
    /// the groups that were changed at once from here, and which reading of `lc` is the newest
    used: RefCell<BTreeSet<String>>,
    turn: Cell<u32>,
    sections: Vec<Section>,
    head: Rc<Head>,
    shelf: Shelf,
    open: Cell<usize>,
    cards: RefCell<Vec<OptionCard>>,
    /// the settings of the open part
    guests: RefCell<Option<super::tweaks::Guests>>,
    /// the ready looks
    ready: RefCell<Vec<(String, Card)>>,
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

    /// The same as (group, option).
    fn options(&self, preset: &str) -> Vec<(String, String)> {
        self.picks(preset).iter().filter_map(|t| t.choice.clone().map(|g| (g, t.id.clone()))).collect()
    }

    /// What a ready look sets here: its options for the parts this desktop has.
    fn picks(&self, preset: &str) -> Vec<&Tweak> {
        let lc = self.lc();
        let Some(p) = lc.look.preset(preset) else { return vec![] };
        p.picks
            .iter()
            .filter_map(|id| self.ctx.tweak(id))
            .filter(|t| t.choice.as_ref().is_some_and(|g| self.sections.iter().any(|s| s.groups.iter().any(|c| c.id == *g))) && andalus_core::look::shown(&t.desktops, lc.plasma) && !matches!(self.ctx.state(&t.id), TState::Unavailable(_)))
            .collect()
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

    /// The one button: use what is looked at.
    fn use_it(&self) {
        let Some(st) = self.st.upgrade() else { return };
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
    fn press(&self, group: &str, id: &str) {
        self.near.replace(Some(group.to_string()));
        self.look_at(&[(group.to_string(), id.to_string())]);
        self.way.set(0.0);
        if group == "minimize-animation" {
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
            self.words("", tr(if self.past.get() { "lk7.was" } else if waits { "lk7.rest_w" } else { "lk7.rest" }));
            if let Some(runs) = &before {
                let one = runs.len() == 1 || runs.iter().all(|r| r.1);
                self.back.set_label(tr(if one { "lk7.back" } else { "lk7.history" }));
                self.compare.set(if self.past.get() { "before" } else { "now" });
            }
            self.act.set_visible_child_name(if before.is_some() { "after" } else { "none" });
            return;
        }
        let lc = self.lc();
        let ready = lc.look.presets.iter().find(|p| !p.picks.is_empty() && self.options(&p.id).into_iter().collect::<BTreeMap<_, _>>() == tried);
        let (name, about) = match (ready, own.first().and_then(|(_, id)| self.ctx.tweak(id))) {
            (Some(p), _) => (p.name_in(lang()).to_string(), p.description_in(lang()).to_string()),
            (None, Some(t)) => (name_of(t), self.about(t)),
            _ => Default::default(),
        };
        let new: Vec<&String> = own.iter().filter(|(g, id)| self.now(g).as_ref() != Some(id)).map(|(_, id)| id).collect();
        let waits = own.iter().any(|(g, _)| st.waiting.borrow().look.contains_key(g));
        let (how, button, row) = if self.added(st, &own) {
            (tr("lk7.waits").to_string(), "lk7.out", "out")
        } else if new.is_empty() {
            (tr(if waits { "lk7.other" } else { "lk7.in_use" }).to_string(), "lk7.keep", if waits { "use" } else { "none" })
        } else {
            match new.iter().find_map(|id| now::why_waits(st, id).or_else(|| (!now::can_be_now(st, id)).then(String::new))) {
                Some(why) => (why, "lk7.add", "use"),
                None => (String::new(), "lk7.use", "use"),
            }
        };
        self.words(&name, format!("{how} {about}").trim());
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
        for c in self.cards.borrow().iter() {
            c.card.stands(self.now(&c.group).as_deref() == Some(c.id.as_str()), look.get(&c.group).is_some_and(|x| *x == c.id), self.tried.borrow().get(&c.group) == Some(&c.id));
        }
        let in_use = lc.look.current_preset(&lc.currents, &self.ctx.tweaks).map(|p| p.id.clone());
        for (id, card) in self.ready.borrow().iter() {
            let own = self.options(id);
            card.stands(in_use.as_ref() == Some(id), self.added(&st, &own), *self.tried.borrow() == own.iter().cloned().collect());
        }
        self.say(&st);
        for (i, s) in self.sections.iter().enumerate() {
            let n = s.groups.iter().filter(|g| look.contains_key(&g.id)).count();
            match s.part {
                Some(p) => st.part_count(p.id, n + p.tweaks.iter().filter(|t| st.waiting.borrow().tweaks.contains(**t)).count()),
                None => self.head.count(i, n),
            }
        }
        // what the open section is about is in sight: the switcher, the login screen, the fonts
        let s = &self.sections[self.open.get()];
        let near = self.near.borrow().clone().filter(|n| s.groups.iter().any(|g| g.id == *n)).or_else(|| s.groups.first().map(|g| g.id.clone())).unwrap_or_default();
        let before = BEFORE.with_borrow(Clone::clone).filter(|_| self.past.get());
        self.tag.set_visible(before.is_some());
        let desk = match &before {
            Some(b) => self.desk_before(b, &near),
            None => self.desk(|g| self.shown(&st, g).map(|t| t.id.clone()), &near),
        };
        self.preview.show(desk.on_way(&self.way).pic());
        if let Some(g) = self.guests.borrow().as_ref() {
            g.sync();
        }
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

/// The heading of a group: its name, what is known of it, and the way back from its last change.
fn group_line(ui: &Rc<Ui>, st: &Rc<Studio>, c: &Choice) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("group-line");
    let name = heading(c.name_in(lang()));
    name.set_tooltip_text(Some(&c.description_in(lang())).filter(|d| !d.is_empty()).map(|x| x.as_ref()));
    b.append(&name);
    let mut notes: Vec<String> = vec![];
    if let (None, Some(v)) = (ui.now(&c.id), ui.lc().currents.get(&c.id).and_then(|x| x.value.clone()).filter(|v| !v.is_empty())) {
        notes.push(trf("look.set_by_hand", &[&widgets::value_name(&v)]));
    }
    if c.system {
        notes.push(tr("look.b_system").into());
    }
    if c.slow {
        notes.push(tr("look.b_slow").into());
    }
    if ui.again(&c.id) {
        notes.push(tr("lk.login_old").into());
    }
    let n = short(&notes.join(" · "), "group-note");
    n.set_hexpand(true);
    b.append(&n);
    let link = |text: &str| {
        let l = gtk::Button::with_label(text);
        l.add_css_class("flat");
        l.add_css_class("more-link");
        l.set_valign(gtk::Align::Center);
        b.append(&l);
        l
    };
    if ui.again(&c.id) {
        let (u, g) = (Rc::downgrade(ui), c.id.clone());
        link(tr("look.apply_again")).connect_clicked(move |_| {
            let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
            st.waiting.borrow_mut().look.insert(g.clone(), LOGIN_MATCH.into());
            u.sync();
        });
    }
    // a change of this part alone can be taken back here
    if let Some(r) = ui.lc().runs.get(&c.id).filter(|r| r.alone && st.mode.get() == Mode::Center) {
        let l = link(tr("lk.undo"));
        l.set_tooltip_text(Some(&trf("look.undo_tip", &[&widgets::date_in(&r.run)])));
        let (w, run) = (Rc::downgrade(st), r.run.clone());
        l.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                super::center::confirm_undo(&st, run.clone());
            }
        });
    }
    b
}

fn open(ui: &Rc<Ui>, st: &Rc<Studio>, i: usize) {
    ui.open.set(i);
    // (another part: what was looked at in the last one is over)
    ui.tried.borrow_mut().clear();
    ui.past.set(false);
    ui.shelf.clear();
    let lc = ui.lc();
    let s = &ui.sections[i];
    st.waiting.borrow_mut().look_tab = Some(s.id.clone());
    let sec = lc.look.sections.iter().find(|x| x.id == s.id);
    let (title, sub) = (sec.map(|x| x.name_in(lang())).unwrap_or(&s.id), sec.map(|x| x.description_in(lang())).unwrap_or(""));
    match s.part {
        // (made of several sections: what each is about stands over its cards)
        Some(p) if p.sections.len() > 1 => ui.head.say(tr(p.name), p.said()),
        Some(p) => ui.head.say(tr(p.name), sub),
        None => ui.head.say(title, sub),
    }
    let mut cards = vec![];
    // a whole section this desktop has nothing for says so once, above its pictures
    let mut reasons: Vec<Option<String>> = s.groups.iter().flat_map(|c| lc.look.options(&c.id, &ui.ctx.tweaks)).map(|t| why_not(&ui.ctx, t)).collect();
    reasons.dedup();
    if let [Some(why)] = reasons.as_slice() {
        ui.shelf.put_line(&widgets::notice(Level::Info, tr("look.not_here"), if s.id == "taskbar" && ui.brings() { tr("look.bar_later") } else { why }));
    }
    for c in &s.groups {
        // one group whose name is the page's needs no heading, unless there is something to say
        let line = group_line(ui, st, c);
        let bare = s.groups.len() == 1 && !ui.again(&c.id) && !ui.lc().runs.get(&c.id).is_some_and(|r| r.alone) && ui.now(&c.id).is_some();
        if !bare {
            ui.shelf.put_line(&line);
        }
        for t in lc.look.options(&c.id, &ui.ctx.tweaks) {
            if !andalus_core::look::shown(&t.desktops, lc.plasma) {
                continue;
            }
            let face = gtk::Button::new();
            let card = Card::new(&face, &mock::option(&lc, t, &ui.ctx.tweaks), &name_of(t), None);
            face.set_tooltip_text(Some(&t.description_in(lang())).filter(|d| !d.is_empty()).map(|x| x.as_ref()));
            if let Some(why) = why_not(&ui.ctx, t) {
                card.set_sensitive(false);
                face.set_tooltip_text(Some(&why));
            }
            let (u, g, id) = (Rc::downgrade(ui), c.id.clone(), t.id.clone());
            face.connect_clicked(move |_| {
                if let Some(u) = u.upgrade() {
                    u.press(&g, &id);
                }
            });
            card.in_words(false, "kit.waiting");
            ui.shelf.put(&card);
            cards.push(OptionCard { group: c.id.clone(), id: t.id.clone(), card });
        }
    }
    // many fonts: each a line of text with its name in one line
    let fonts = s.id == "fonts";
    // (a font's name is long)
    // (a taskbar is a thin line in its picture, and a window is full of small things)
    let wide = matches!(s.id.as_str(), "taskbar" | "files" | "inside");
    ui.shelf.set_columns(if wide { 15.0 } else { 13.0 }, if fonts { 8.6 } else if wide { 12.0 } else { 7.0 }, None);
    ui.shelf.set_flat(if fonts { 1.45 } else { 1.0 });
    if fonts {
        cards.iter().for_each(|c| c.card.one_line());
    }
    ui.cards.replace(cards);
    ui.guests.take();
    if let Some(p) = s.part.filter(|p| p.tweaks.iter().any(|t| ui.ctx.tweak(t).is_some())) {
        ui.shelf.put_line(&heading(tr("or.more")));
        ui.guests.replace(super::tweaks::Guests::put(st, &ui.ctx, p.tweaks, &ui.shelf, false));
    }
    // (wallpapers are Andalus Studio's: whoever looks for them looks here)
    if s.id == "colors" && ui.ctx.studio && st.mode.get() == Mode::Center {
        let b = super::home::room();
        b.add_css_class("ways");
        b.append(&super::part::way(st, tr("or.walls"), tr("or.walls_d"), "ext", |st| crate::widgets::launch(st, "andalus-desktop")));
        ui.shelf.put_line(&b);
    }
    ui.sync();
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
        let l = gtk::Button::with_label(tr(text));
        l.add_css_class("flat");
        l.add_css_class("more-link");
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
                    let got: Vec<(String, String)> = ids.into_iter().filter_map(|id| u.ctx.tweak(&id).and_then(|t| t.choice.clone()).map(|g| (g, id))).filter(|(g, id)| u.now(g).as_ref() != Some(id)).collect();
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
    let lc = ui.lc();
    for p in lc.look.presets.iter().filter(|p| !p.picks.is_empty()) {
        let own = ui.options(&p.id);
        let pic = ui.desk(|g| own.iter().find(|(x, _)| x == g).map(|(_, id)| id.clone()).or_else(|| ui.now(g)), "").near_pic();
        let face = gtk::Button::new();
        let card = Card::new(&face, &pic, p.name_in(lang()), None);
        card.in_words(true, "kit.waiting");
        face.set_tooltip_text(Some(p.description_in(lang())));
        let u = Rc::downgrade(ui);
        face.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                u.look_at(&own);
            }
        });
        sh.put(&card);
        all.push((p.id.clone(), card));
    }
    let n = all.len();
    ui.ready.replace(all);
    let s2 = sh.downgrade();
    theme::follow(&sh, move |w| {
        if let Some(s) = s2.upgrade() {
            // all in one line under the desktop, so that they are seen without scrolling; in a small
            // window, which scrolls as a whole, large enough to know each by its picture
            s.set_columns(9.0, 4.0, Some(if w == Width::Small { 2 } else { n.max(1) }));
        }
    });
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
            // the user may have left the page meanwhile
            if *st2.page.borrow() != page {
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

fn show(st: &Rc<Studio>, ctx: &Rc<Ctx>, holder: &gtk::Box, lc: Rc<LookCtx>, at: Option<String>) {
    let mut ids: Vec<String> = TABS.iter().map(|s| s.to_string()).collect();
    ids.extend(lc.look.sections.iter().map(|s| s.id.clone()).filter(|s| !TABS.contains(&s.as_str())));
    let groups = |id: &str| lc.groups(id, crate::i18n::is_arabic()).into_iter().cloned().collect::<Vec<Choice>>();
    let center = st.mode.get() == Mode::Center;
    let sections: Vec<Section> = if center {
        crate::order::all().filter(|(_, p)| p.page == "center-look").map(|(_, p)| Section { groups: p.sections.iter().flat_map(|s| groups(s)).collect(), id: p.id.into(), part: Some(p) }).collect()
    } else {
        ids.into_iter().map(|id| Section { groups: groups(&id), id, part: None }).filter(|s| !s.groups.is_empty()).collect()
    };
    if sections.is_empty() {
        return;
    }
    st.waiting_from_env(ctx);
    // what was carried out meanwhile waits no longer
    st.waiting.borrow_mut().look.retain(|g, id| current(ctx, &lc, g).as_ref() != Some(id) || (lc.login_outdated && id == LOGIN_MATCH));
    let name = |s: &Section| crate::i18n::try_tr(&format!("lk.t_{}", s.id)).map(str::to_string).unwrap_or_else(|| lc.look.sections.iter().find(|x| x.id == s.id).map(|x| x.name_in(lang()).to_string()).unwrap_or_default());
    // (in the control center the strip has them)
    let tabs: Vec<(String, Option<usize>)> = if center { vec![] } else { sections.iter().map(|s| (name(s), Some(0))).collect() };
    // opened at a section, a group or an option; else where one was
    let last = st.waiting.borrow().look_tab.clone();
    let has = |s: &Section, w: &String| s.id == *w || s.part.is_some_and(|p| p.sections.contains(&w.as_str()) || p.tweaks.contains(&w.as_str())) || s.groups.iter().any(|g| g.id == *w || lc.look.options(&g.id, &ctx.tweaks).iter().any(|t| t.id == *w));
    let first = at.as_ref().and_then(|w| sections.iter().position(|s| has(s, w))).or_else(|| last.and_then(|w| sections.iter().position(|s| has(s, &w)))).unwrap_or(0);
    let slot: Rc<RefCell<Weak<Ui>>> = Rc::default();
    let s2 = slot.clone();
    let head = Head::new(&tabs, move |i| {
        let u = s2.borrow().upgrade();
        if let Some((u, st)) = u.and_then(|u| u.st.upgrade().map(|st| (u, st))) {
            open(&u, &st, i);
        }
    });
    let said = label("", &["look-said"]);
    said.set_lines(2);
    said.set_ellipsize(gtk::pango::EllipsizeMode::End);
    said.set_valign(gtk::Align::Start);
    said.set_yalign(0.0);
    let preview = Pic::free(Box::new(|_, _, _, _| {}), 300.0);
    preview.add_css_class("look-preview");
    let (p, l) = (preview.downgrade(), said.downgrade());
    theme::follow(&preview, move |w| {
        let (Some(p), Some(l)) = (p.upgrade(), l.upgrade()) else { return };
        // the ready looks are to be seen, too: in a small window, and in a very wide one, which is
        // low for its width
        p.set_shape(match w {
            Width::Small => SHAPE * 1.33,
            Width::Widest => SHAPE * 1.25,
            _ => SHAPE * 1.16,
        });
        l.set_lines(if w == Width::Small { 1 } else { 2 });
    });
    let act = gtk::Stack::builder().hhomogeneous(false).vhomogeneous(true).build();
    act.add_css_class("look-use");
    let line = |id: &str, w: &[&gtk::Widget]| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        b.set_valign(gtk::Align::Center);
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
        sections,
        head,
        shelf: Shelf::new(13.0, 7.0),
        open: Cell::new(first),
        cards: RefCell::default(),
        guests: RefCell::default(),
        ready: RefCell::default(),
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
    let u = Rc::downgrade(&ui);
    ui.go.connect_clicked(move |_| {
        if let Some(u) = u.upgrade() {
            u.use_it();
        }
    });
    let u = Rc::downgrade(&ui);
    ui.out.connect_clicked(move |_| {
        if let Some(u) = u.upgrade() {
            let own: Vec<(String, String)> = u.tried.borrow().clone().into_iter().collect();
            u.take_out(own.iter().map(|x| x.0.as_str()));
            u.look_at(&own);
        }
    });
    let u = Rc::downgrade(&ui);
    ui.back.connect_clicked(move |_| {
        if let Some(u) = u.upgrade() {
            u.put_back();
        }
    });
    let u = Rc::downgrade(&ui);
    ui.compare.on_change(move |id| {
        if let Some(u) = u.upgrade() {
            u.past.set(id == "before");
            u.sync();
        }
    });
    slot.replace(Rc::downgrade(&ui));
    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.add_css_class("look-court");
    let over = gtk::Overlay::new();
    over.set_child(Some(&ui.preview));
    over.add_overlay(&ui.tag);
    left.append(&over);
    left.append(&ui.said);
    left.append(&ui.act);
    left.append(&ready(&ui, st));
    if let Some(b) = unmet(&ui) {
        left.append(&b);
    }
    if ui.brings() {
        left.append(&label(tr("look.bundle_d"), &["group-note"]));
    }
    if !ui.lc().plasma && ui.lc().hidden_groups() > 0 {
        left.append(&label(&trf("look.kde_hidden_d", &[&ui.lc().hidden_groups()]), &["group-note"]));
    }
    // each half scrolls for itself; in a small window they scroll together, as one page
    let scroll = |w: &gtk::Widget, whole: bool| {
        let s = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(w).vexpand(true).hexpand(true).build();
        s.add_css_class("shelf-in");
        let s2 = s.downgrade();
        theme::follow(&s, move |w| {
            if let Some(s) = s2.upgrade() {
                s.set_vscrollbar_policy(if (w == Width::Small) == whole { gtk::PolicyType::Automatic } else { gtk::PolicyType::Never });
            }
        });
        s
    };
    let g = gtk::Grid::new();
    g.set_column_homogeneous(true);
    g.add_css_class("look-grid");
    g.attach(&scroll(left.upcast_ref(), false), 0, 0, 2, 1);
    g.attach(&scroll(ui.shelf.upcast_ref(), false), 2, 0, 3, 1);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.add_css_class("pg");
    page.set_vexpand(true);
    page.append(&ui.head.root);
    page.append(&scroll(g.upcast_ref(), true));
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
    crate::desktop::wall::look(ctx.studio, move || {
        if let Some(p) = p.upgrade() {
            crate::pic::draw_again(p.upcast_ref());
        }
    });
    ui.head.light(first);
    ui.near.replace(at.as_ref().and_then(|w| ui.sections[first].groups.iter().find(|g| g.id == *w || ui.lc().look.options(&g.id, &ctx.tweaks).iter().any(|t| t.id == *w))).map(|g| g.id.clone()));
    open(&ui, st, first);
    // another part: only the cards are others, the desktop beside them stays
    let u = Rc::downgrade(&ui);
    st.on_part(move |part| {
        let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return false };
        let i = u.sections.iter().position(|s| s.id == part);
        if let Some(i) = i {
            open(&u, &st, i);
        }
        i.is_some()
    });
    // the one that was looked for (a whole part is nothing to point at)
    if let Some(id) = at.filter(|a| crate::order::by_id(a).is_none()) {
        if ui.guests.borrow().as_ref().is_some_and(|g| g.find(&id)) {
            st.keep(ui.clone());
            return;
        }
        let c = ui.cards.borrow().iter().find(|c| c.id == id || c.group == id).map(|c| c.card.clone());
        if let Some(c) = c {
            c.mark("found", ctx.tweak(&id).is_some());
            c.grab();
            shelf::show(&c);
        }
    }
    st.keep(ui);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookdata::GroupRun;
    use andalus_core::look::Current;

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
