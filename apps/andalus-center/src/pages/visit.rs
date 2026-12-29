//! One trouble, step by step: what was looked at and found, then one thing to do with one button, then
//! "Does it work now?". No opens the next step in the same place. The visit never goes on by itself and
//! never runs two things. What was tried is kept until the app closes: one comes back to where one was,
//! and the report can say it.
use super::help::{self, glyph, Data, Help};
use super::trouble::{self as tools, level, lt, msg};
use crate::engine;
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::audio::{self as core, Set};
use andalus_core::listen;
use andalus_core::symptom::{Next, Step, Symptom};
use andalus_core::trouble::{Kind, Level as TLevel, Report, Status as Finding};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// These show only after a while whether something helped.
const LATER: [&str; 9] = ["no-wake", "freeze", "crackle", "game-slow", "battery", "slow-start", "shutdown", "hot-loud", "since-update"];
/// So long a visit waits for what only looks at this PC, and for what asks a server. A slow PC gets its
/// time, a device that hangs does not hold the page.
const PATIENCE: Duration = Duration::from_secs(8);
const PATIENCE_NET: Duration = Duration::from_secs(45);
/// A plain page of Arch's that NetworkManager asks too: a network that wants a sign-in puts its own in
/// its place.
const SIGN_IN: &str = "http://ping.archlinux.org/";

/// How a visit stands.
#[derive(Debug, Clone, Default)]
struct Memory {
    /// done without success, in order
    tried: Vec<String>,
    skipped: Vec<String>,
    /// of the skipped: done, and taken back
    undone: Vec<String>,
    /// done, and nobody has said yet whether it helped
    asking: Option<Asked>,
    /// this one next, whatever the order
    next: Option<String>,
    helped: Option<Asked>,
}

/// A step that was done.
#[derive(Debug, Clone, Default)]
struct Asked {
    step: String,
    /// what it said of itself
    said: Option<(String, Level)>,
    back: Option<Back>,
}

/// The way back from a step.
#[derive(Debug, Clone)]
enum Back {
    /// `tool.action`
    Action(String),
    /// the power mode before
    Mode(String),
    /// a sound card and the setting it had
    Card(String, String),
}

thread_local! {
    static VISITS: RefCell<BTreeMap<String, Memory>> = const { RefCell::new(BTreeMap::new()) };
}

fn memory(id: &str) -> Memory {
    VISITS.with(|v| v.borrow().get(id).cloned().unwrap_or_default())
}

fn change<R>(id: &str, f: impl FnOnce(&mut Memory) -> R) -> R {
    VISITS.with(|v| f(v.borrow_mut().entry(id.into()).or_default()))
}

/// What was tried for this trouble, for the report.
pub(super) fn tried(id: &str) -> Vec<String> {
    let m = memory(id);
    m.tried.into_iter().chain(m.asking.map(|a| a.step)).collect()
}

/// The trouble that answers this finding of a tool: one with a step for it, else one that looks at it.
pub(super) fn answers<'a>(d: &'a Data, key: &str, tool: &str) -> Option<&'a Symptom> {
    let own = |s: &&Symptom| d.possible(s) && s.looks().any(|(t, _)| t == tool);
    let step = |s: &&Symptom| s.all_steps().any(|(x, _)| d.s.step.get(x).is_some_and(|x| x.when.iter().any(|k| k == key)));
    d.s.symptom.iter().filter(own).find(step).or_else(|| d.s.symptom.iter().find(own))
}

/// What the step's place on the page shows.
enum Stage {
    Looking,
    Step(Next, Option<String>),
    Running(String),
    Ask(Asked),
    Good(Asked),
    End,
}

pub(super) struct Visit {
    h: Weak<Help>,
    id: String,
    turn: u32,
    room: gtk::Box,
    tried: Group,
    looked: Group,
    seen: RefCell<BTreeMap<String, Report>>,
    /// tools that did not answer
    silent: RefCell<Vec<String>>,
    plan: RefCell<Vec<Next>>,
    /// what the heading says, so that it is not said again below
    above: RefCell<Option<Finding>>,
    first: Cell<bool>,
}

pub(super) fn open(st: &Rc<Studio>, h: &Rc<Help>, id: &str) -> Option<Rc<Visit>> {
    let d = &h.data;
    let s = d.s.get(id)?;
    h.s.say(&lt(&s.name), tr("hp.looking"));
    if !d.possible(s) {
        h.s.say(&lt(&s.name), "");
        let w = Rc::downgrade(h);
        h.p.wide(&void(Void::NotHere, tr("hp.not_here"), tr("hp.not_here_d"), Some((tr("hp.home"), Box::new(move || {
            if let Some(h) = w.upgrade() {
                h.home();
            }
        })))));
        return None;
    }
    help::own_symptom(Some(id));
    // (it was well when one left: this is another time)
    change(id, |m| {
        if m.helped.is_some() {
            *m = Memory::default();
        }
    });
    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.add_css_class("h7-side");
    let step = group("", "");
    step.root.add_css_class("h7-step");
    let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
    step.add_free(&room);
    let done = group(tr("hp.tried"), "");
    done.root.set_visible(false);
    left.append(&step.root);
    left.append(&done.root);
    let right = gtk::Box::new(gtk::Orientation::Vertical, 0);
    right.add_css_class("h7-side");
    let looked = group(tr("hp.looked"), "");
    looked.root.set_visible(false);
    right.append(&looked.root);
    let near: Vec<&Symptom> = s.near.iter().filter_map(|n| d.s.get(n)).filter(|n| d.possible(n)).collect();
    if !near.is_empty() {
        let g = group(tr("hp.near"), "");
        for n in near {
            let r = Row::new(Sign::Glyph(glyph(n)), &lt(&n.name), "");
            let (w, from, to) = (Rc::downgrade(h), s.id.clone(), n.id.clone());
            r.leads(move || {
                if let Some(h) = w.upgrade() {
                    h.other(&from, &to);
                }
            });
            g.add(&r);
        }
        right.append(&g.root);
    }
    h.p.put(&left);
    h.p.put(&right);
    let v = Rc::new(Visit { h: Rc::downgrade(h), id: id.into(), turn: h.turn(), room, tried: done, looked, seen: RefCell::default(), silent: RefCell::default(), plan: RefCell::default(), above: RefCell::default(), first: Cell::new(true) });
    v.paint(st, Stage::Looking);
    v.look(st);
    Some(v)
}

impl Visit {
    /// The page, while this visit is still what it shows.
    fn page(&self) -> Option<Rc<Help>> {
        self.h.upgrade().filter(|h| h.turn() == self.turn)
    }

    /// Look at everything that belongs to it, all at the same time, then go on.
    fn look(self: &Rc<Self>, st: &Rc<Studio>) {
        let Some(h) = self.page() else { return };
        let d = h.data.clone();
        let Some(s) = d.s.get(&self.id) else { return };
        let had = help::fresh();
        let ask: Vec<String> = d.s.asks(s, &d.m).into_iter().map(|x| x.0).filter(|t| d.fits(t)).map(String::from).collect();
        let (known, left): (Vec<String>, Vec<String>) = ask.into_iter().partition(|t| had.contains_key(t));
        self.silent.borrow_mut().clear();
        self.seen.replace(had.into_iter().filter(|(t, _)| known.contains(t)).collect());
        let w = Rc::downgrade(self);
        let st2 = st.clone();
        st.spawn(async move {
            // (what does not answer is not waited for: it is named, with "Again")
            let net = left.iter().any(|t| d.m.tool(t).is_some_and(|t| t.net));
            let end = Instant::now() + if net { PATIENCE_NET } else { PATIENCE };
            let got = engine::bg(move || {
                let (tx, rx) = std::sync::mpsc::channel();
                for t in left.clone() {
                    let tx = tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send((tools::run_user(&t, "check").map(|x| x.1), t));
                    });
                }
                let mut got: Vec<(Result<Report, String>, String)> = vec![];
                while got.len() < left.len() {
                    let Ok(x) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) else { break };
                    got.push(x);
                }
                let late: Vec<String> = left.into_iter().filter(|t| !got.iter().any(|g| g.1 == *t)).collect();
                got.extend(late.into_iter().map(|t| (Err(String::new()), t)));
                got
            })
            .await;
            let Some(v) = w.upgrade().filter(|v| v.page().is_some()) else { return };
            for (r, t) in got {
                match r {
                    Ok(r) => {
                        help::remember(&t, r.clone());
                        v.seen.borrow_mut().insert(t, r);
                    }
                    Err(_) => v.silent.borrow_mut().push(t),
                }
            }
            v.looked_at(&st2);
        });
    }

    /// Everything was looked at: say what was found, and show the step.
    fn looked_at(self: &Rc<Self>, st: &Rc<Studio>) {
        let Some(h) = self.page() else { return };
        let d = h.data.clone();
        let Some(s) = d.s.get(&self.id) else { return };
        let plan = d.s.plan(s, &d.m, &|t| d.fits(t), &self.seen.borrow());
        let worst = d.s.finding(s, &plan, &self.seen.borrow());
        let sub = match &worst {
            // (the step that answers it says it itself, large)
            Some(f) if plan.iter().any(|n| n.found.as_ref() == Some(f)) => tr("hp.found_one").to_string(),
            Some(f) => msg(&d.m, &f.key, &f.args),
            None => tr("hp.nothing").to_string(),
        };
        h.s.say(&lt(&s.name), &sub);
        self.above.replace(worst.clone().filter(|f| !plan.iter().any(|n| n.found.as_ref() == Some(f))));
        h.s.level(worst.map(|f| level(f.level)));
        self.plan.replace(plan);
        self.go_on(st);
        // (pictures and tests: what is pressed one after the other)
        if self.first.replace(false) {
            if let Ok(p) = std::env::var("ANDALUS_CENTER_HELP") {
                let (w, st, mut left) = (Rc::downgrade(self), Rc::downgrade(st), p.split(',').map(String::from).collect::<std::collections::VecDeque<_>>());
                glib::timeout_add_local(Duration::from_millis(400), move || {
                    let (Some(v), Some(_), Some(p)) = (w.upgrade(), st.upgrade(), left.pop_front()) else { return glib::ControlFlow::Break };
                    if let Some(b) = named(v.room.upcast_ref(), &format!("h7-{p}")).and_downcast::<gtk::Button>() {
                        b.emit_clicked();
                    }
                    glib::ControlFlow::Continue
                });
            }
        }
    }

    /// The question that is open, the next step, or the end.
    fn go_on(self: &Rc<Self>, st: &Rc<Studio>) {
        let m = memory(&self.id);
        self.show_tried();
        let Some(h) = self.page() else { return };
        // (what a done step was about is no longer so)
        let mut said: Vec<String> = m.tried.iter().cloned().chain(m.asking.iter().chain(&m.helped).map(|a| a.step.clone())).collect();
        if let Some(a) = m.helped {
            self.show_looked(&h, &said);
            return self.paint(st, Stage::Good(a));
        }
        if let Some(a) = m.asking {
            self.show_looked(&h, &said);
            return self.paint(st, Stage::Ask(a));
        }
        let free = |id: &str| !m.tried.iter().chain(&m.skipped).any(|t| t == id);
        let next = {
            let p = self.plan.borrow();
            // (what a test pointed to may not be in the order at all)
            let named = m.next.as_ref().filter(|n| free(n)).map(|n| p.iter().find(|x| x.step == **n).cloned().unwrap_or(Next { step: n.clone(), found: None }));
            named.or_else(|| p.iter().find(|n| free(&n.step)).cloned())
        };
        // (and what the step itself says large is not said a second time)
        said.extend(next.iter().filter(|n| n.found.is_some()).map(|n| n.step.clone()));
        self.show_looked(&h, &said);
        self.paint(st, next.map_or(Stage::End, |n| Stage::Step(n, None)));
    }

    fn step_name(&self, d: &Data, id: &str) -> String {
        d.s.step.get(id).map(|s| lt(&s.name())).unwrap_or_default().trim_end_matches('…').to_string()
    }

    fn show_tried(self: &Rc<Self>) {
        let Some(h) = self.page() else { return };
        let m = memory(&self.id);
        self.tried.clear();
        self.tried.root.set_visible(!m.tried.is_empty() || !m.skipped.is_empty());
        for (id, word) in m.tried.iter().map(|t| (t, "hp.no_help")).chain(m.skipped.iter().map(|t| (t, if m.undone.contains(t) { "hp.taken_back" } else { "hp.skipped" }))) {
            let r = Row::new(Sign::None, &self.step_name(&h.data, id), "");
            r.state(tr(word), Level::Info);
            // (once more, or after all)
            let (w, id) = (Rc::downgrade(self), id.clone());
            r.leads(move || {
                let Some((v, st)) = w.upgrade().and_then(|v| Some((v.clone(), v.page()?.st.upgrade()?))) else { return };
                change(&v.id, |m| {
                    m.tried.retain(|x| *x != id);
                    m.skipped.retain(|x| *x != id);
                    m.undone.retain(|x| *x != id);
                    m.asking = None;
                    m.next = Some(id.clone());
                });
                v.go_on(&st);
            });
            self.tried.add(&r);
        }
    }

    fn show_looked(self: &Rc<Self>, h: &Rc<Help>, said: &[String]) {
        let (d, g) = (&h.data, &self.looked);
        g.clear();
        let seen = self.seen.borrow();
        let gone = |f: &&Finding| !said.iter().filter_map(|s| d.s.step.get(s)).any(|x| x.when.contains(&f.key));
        let mut all: Vec<&Finding> = seen.values().flat_map(|r| &r.statuses).filter(gone).filter(|f| self.above.borrow().as_ref() != Some(*f)).collect();
        all.sort_by_key(|s| std::cmp::Reverse(match s.level {
            TLevel::Fail => 3,
            TLevel::Warn => 2,
            TLevel::Ok | TLevel::Done => 1,
            TLevel::Info => 0,
        }));
        let all_none = all.is_empty();
        for s in all {
            let l = level(s.level);
            let sign = Sign::Glyph(match l {
                Level::Ok => "check",
                Level::Info => "info",
                _ => "warn",
            });
            let r = Row::new(sign, &msg(&d.m, &s.key, &s.args), "");
            r.add_css_class("h7-fact");
            if l != Level::Ok && l != Level::Info {
                r.add_css_class("h7-wrong");
            }
            g.add(&r);
        }
        for t in self.silent.borrow().iter() {
            let r = do_row(Sign::Glyph("info"), tr("hp.not_looked"), &d.m.tool(t).map(|t| lt(&t.name)).unwrap_or_default(), tr("kit.again"));
            let w = Rc::downgrade(self);
            r.on_press(move || {
                if let Some((v, st)) = w.upgrade().and_then(|v| Some((v.clone(), v.page()?.st.upgrade()?))) {
                    v.paint(&st, Stage::Looking);
                    v.look(&st);
                }
            });
            g.add(&r.row);
        }
        let facts: Vec<(&String, &String)> = seen.values().flat_map(|r| &r.facts).map(|(k, v)| (k, v)).collect();
        let raw: Vec<&str> = seen.values().flat_map(|r| &r.raw).map(String::as_str).collect();
        g.root.set_visible(!all_none || !facts.is_empty() || !raw.is_empty() || !self.silent.borrow().is_empty());
        if facts.is_empty() && raw.is_empty() {
            return;
        }
        let f = g.fold(tr("hp.details"), "");
        for (k, v) in facts {
            f.add(&fact_row(&msg(&d.m, k, &[]), v).row);
        }
        if !raw.is_empty() {
            // (the last lines: a long log would make the page heavy)
            f.add(&log(&raw[raw.len().saturating_sub(120)..].join("\n")));
        }
    }

    /// A button of the step's place. Its name is for tests ("h7-main").
    fn on(self: &Rc<Self>, b: &gtk::Button, name: &str, f: impl Fn(&Rc<Visit>, &Rc<Studio>) + 'static) {
        b.set_widget_name(&format!("h7-{name}"));
        let w = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some((v, st)) = w.upgrade().and_then(|v| Some((v.clone(), v.page()?.st.upgrade()?))) {
                f(&v, &st);
            }
        });
    }

    /// Put this in the step's place. The focus goes with it when it was in there.
    fn paint(self: &Rc<Self>, st: &Rc<Studio>, stage: Stage) {
        let Some(h) = self.page() else { return };
        let had = self.room.root().and_then(|r| r.focus()).is_some_and(|f| f.is_ancestor(&self.room));
        h.hold(None);
        widgets::clear(&self.room);
        let d = &h.data;
        let words = |over: &str, title: &str, why: &str| {
            if !over.is_empty() {
                self.room.append(&label(over, &["h7-over"]));
            }
            let t = label(title, &["h7-step-t"]);
            t.set_accessible_role(gtk::AccessibleRole::Heading);
            self.room.append(&t);
            if !why.is_empty() {
                self.room.append(&label(why, &["h7-why"]));
            }
        };
        let buttons = |all: &[&gtk::Button]| {
            let b = adw::WrapBox::builder().child_spacing(10).line_spacing(10).build();
            b.add_css_class("h7-go");
            all.iter().for_each(|x| b.append(*x));
            self.room.append(&b);
        };
        let wait = |title: &str, why: &str| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            b.add_css_class("h7-wait");
            let s = adw::Spinner::new();
            s.set_valign(gtk::Align::Center);
            b.append(&s);
            let t = label(title, &["h7-step-t"]);
            b.append(&t);
            self.room.append(&b);
            self.room.append(&label(why, &["h7-why"]));
        };
        let mut say = String::new();
        match stage {
            Stage::Looking => {
                let net = d.s.get(&self.id).is_some_and(|s| d.s.asks(s, &d.m).iter().any(|x| x.1));
                wait(tr("hp.looking"), tr(if net { "hp.looking_net" } else { "hp.looking_d" }));
            }
            Stage::Step(n, note) => {
                let Some(x) = d.s.step.get(&n.step) else { return };
                self.paint_step(st, &h, &n, x, note, &words, &buttons);
                say = self.step_name(d, &n.step);
            }
            Stage::Running(id) => {
                let long = d.s.step.get(&id).and_then(|s| s.run.as_deref()).and_then(|r| r.split_once('.')).and_then(|(t, a)| d.m.tool(t)?.action(a)).is_some_and(|a| a.root || a.kind != Kind::Script);
                wait(&format!("{}…", self.step_name(d, &id)), tr(if long { "hp.working_pw" } else { "hp.working" }));
            }
            Stage::Ask(a) => {
                let later = LATER.contains(&self.id.as_str());
                words(&self.step_name(d, &a.step), tr("hp.works"), if later { tr("hp.later") } else { "" });
                if let Some((t, l)) = &a.said {
                    let r = said(t, *l);
                    self.room.insert_child_after(&r, self.room.first_child().as_ref());
                }
                let (yes, no) = (main_button(tr("hp.yes")), button(tr("hp.no")));
                let a2 = a.clone();
                self.on(&yes, "yes", move |v, st| {
                    change(&v.id, |m| {
                        m.asking = None;
                        m.helped = Some(a2.clone());
                    });
                    v.go_on(st);
                });
                self.on(&no, "no", |v, st| {
                    change(&v.id, |m| {
                        if let Some(a) = m.asking.take() {
                            m.tried.push(a.step);
                        }
                    });
                    v.go_on(st);
                });
                match self.undo(&a) {
                    Some(u) => buttons(&[&yes, &no, &u]),
                    None => buttons(&[&yes, &no]),
                }
                say = a.said.map(|s| s.0 + " ").unwrap_or_default() + tr("hp.works");
            }
            Stage::Good(a) => {
                let helped = trf("hp.helped", &[&self.step_name(d, &a.step)]);
                words("", tr("hp.good"), &helped);
                if let Some(s) = d.s.get(&self.id) {
                    h.s.say(&lt(&s.name), tr("hp.solved"));
                }
                h.s.level(Some(Level::Ok));
                let home = main_button(tr("hp.home"));
                self.on(&home, "home", |v, _| {
                    if let Some(h) = v.page() {
                        h.home();
                    }
                });
                match self.undo(&a) {
                    Some(u) => buttons(&[&home, &u]),
                    None => buttons(&[&home]),
                }
                say = format!("{}. {helped}", tr("hp.good"));
            }
            Stage::End => {
                words("", tr("hp.end"), tr("hp.end_d"));
                if d.s.get(&self.id).is_some_and(|s| s.fleeting) {
                    self.room.append(&label(tr("hp.fleeting"), &["h7-why"]));
                }
                let (go, over) = (main_button(tr("hp.end_go")), quiet_button(tr("hp.over")));
                self.on(&go, "main", |v, st| {
                    if let Some(h) = v.page() {
                        h.leave(&v.id);
                    }
                    st.go_at("report", None);
                });
                self.on(&over, "over", |v, st| {
                    change(&v.id, |m| *m = Memory::default());
                    v.go_on(st);
                });
                buttons(&[&go, &over]);
                say = tr("hp.end").into();
            }
        }
        if had {
            // (the first button of what came in its place; the page stays where it is)
            if let Some(b) = ["main", "yes", "home"].iter().find_map(|n| named(self.room.upcast_ref(), &format!("h7-{n}"))) {
                b.grab_focus();
            }
        }
        if !say.is_empty() {
            crate::widgets::announce(&self.room, &say);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_step(self: &Rc<Self>, st: &Rc<Studio>, h: &Rc<Help>, n: &Next, x: &Step, note: Option<String>, words: &dyn Fn(&str, &str, &str), buttons: &dyn Fn(&[&gtk::Button])) {
        let d = &h.data;
        let (name, why) = (lt(&x.name()), x.why.as_ref().map(lt).unwrap_or_default());
        let plain = name.trim_end_matches('…');
        let first = memory(&self.id).tried.is_empty() && memory(&self.id).skipped.is_empty();
        let found = n.found.as_ref().filter(|f| f.level >= TLevel::Warn).map(|f| msg(&d.m, &f.key, &f.args));
        let over = tr(if first { "hp.first" } else { "hp.next" });
        // (with a finding: that is what is said, and the button says what it does about it)
        let act = found.is_some() && !x.tell && x.test.is_none();
        match &found {
            Some(f) if act => words("", f, &why),
            Some(f) => words("", f, &[plain, &why].iter().filter(|t| !t.is_empty()).map(|t| if t.ends_with(['.', '؟', '?', '”', '»']) { t.to_string() } else { format!("{t}.") }).collect::<Vec<_>>().join(" ")),
            None => words(over, plain, &why),
        }
        if let Some(t) = note {
            self.room.append(&said(&t, Level::Info));
        }
        let skip = quiet_button(tr("hp.skip"));
        let id = n.step.clone();
        self.on(&skip, "skip", move |v, st| {
            change(&v.id, |m| m.skipped.push(id.clone()));
            v.go_on(st);
        });
        let id = n.step.clone();
        if let Some(t) = &x.test {
            if d.tests.contains(t.as_str()) {
                let (w, tests) = super::ttests::list(st, |i| i == t);
                w.add_css_class("h7-test");
                self.room.append(&w);
                h.hold(Some(tests));
            }
            let Some(yes) = x.yes.clone() else {
                let on = main_button(tr("hp.go_on"));
                self.on(&on, "main", move |v, st| v.did(st, &id));
                return buttons(&[&on]);
            };
            let (good, bad) = (main_button(tr("hp.test_yes")), button(tr("hp.test_no")));
            let i2 = id.clone();
            self.on(&good, "main", move |v, st| {
                change(&v.id, |m| m.next = Some(yes.clone()));
                v.did(st, &i2);
            });
            self.on(&bad, "bad", move |v, st| v.did(st, &id));
            return buttons(&[&good, &bad]);
        }
        if x.run.as_deref() == Some("undo.start-sheet") {
            return self.paint_sheet(st, &id, &skip, buttons);
        }
        if x.run.as_deref() == Some("sound.output") {
            return self.paint_outputs(st, &id, &skip, buttons);
        }
        if x.run.as_deref() == Some("app.start") {
            return self.paint_program(&id, &skip, buttons);
        }
        let verb = if act {
            name.as_str()
        } else if x.tell {
            tr("hp.i_did")
        } else if x.go.is_some() {
            tr("hp.open")
        } else if name.ends_with('…') {
            tr("hp.try_ask")
        } else {
            tr("hp.try")
        };
        let go = main_button(verb);
        if !act {
            go.update_property(&[gtk::accessible::Property::Label(&format!("{verb}: {plain}"))]);
        }
        self.on(&go, "main", move |v, st| v.press(st, &id));
        buttons(&[&go, &skip]);
    }

    /// Done without a question of its own (a test, a sheet): on to the next.
    fn did(self: &Rc<Self>, st: &Rc<Studio>, id: &str) {
        change(&self.id, |m| m.tried.push(id.into()));
        self.go_on(st);
    }

    /// It was done: does it work now?
    fn ask(self: &Rc<Self>, st: &Rc<Studio>, a: Asked) {
        change(&self.id, |m| m.asking = Some(a));
        self.go_on(st);
    }

    fn press(self: &Rc<Self>, st: &Rc<Studio>, id: &str) {
        let Some(h) = self.page() else { return };
        let d = h.data.clone();
        let Some(x) = d.s.step.get(id) else { return };
        let asked = Asked { step: id.into(), ..Default::default() };
        if x.tell {
            return self.ask(st, asked);
        }
        if let Some(to) = x.go.as_deref() {
            // (one comes back to the question)
            change(&self.id, |m| m.asking = Some(asked));
            if let Some(kcm) = kde(to) {
                crate::kdepages::open(st, kcm);
                return self.go_on(st);
            }
            h.leave(&self.id);
            if let Some((page, at)) = place(to) {
                st.go_at(page, Some(at.into()).filter(|a: &String| !a.is_empty()));
            }
            return;
        }
        match x.run.as_deref().unwrap_or_default() {
            "restart" => {
                crate::restart::ask(st);
                self.ask(st, asked);
            }
            "update.everything" => {
                super::updates::everything(st);
                self.ask(st, asked);
            }
            "undo.before-update" => {
                super::backups::before_update_sheet(st);
                self.ask(st, asked);
            }
            "games.does-not-start" => {
                super::gameready::does_not_start(st, None);
                self.ask(st, asked);
            }
            "sound.bt-best" => self.best_sound(st, id),
            "network.portal" => {
                if let Err(e) = gio::AppInfo::launch_default_for_uri(SIGN_IN, gio::AppLaunchContext::NONE) {
                    st.toast(e.message());
                }
                self.ask(st, asked);
            }
            "speed.mode" => {
                let to = match id {
                    "full-power" => "performance",
                    "power-saver" => "power-saver",
                    _ => "balanced",
                };
                let was = st.power.active();
                crate::mode::set(st, to);
                help::forget();
                self.ask(st, Asked { back: (!was.is_empty() && was != to).then_some(Back::Mode(was)), ..asked });
            }
            run => {
                let Some((t, a)) = run.split_once('.').and_then(|(t, a)| Some((t.to_string(), d.m.tool(t)?.action(a)?.clone()))) else { return };
                let items: Vec<_> = self.seen.borrow().get(&t).map(|r| r.items_for(&a.id).into_iter().cloned().collect()).unwrap_or_default();
                let back = x.back.clone().map(Back::Action);
                if a.confirm.is_none() && !a.destructive && a.kind == Kind::Script {
                    return self.run(st, id, t, a, vec![], back);
                }
                let packages = a.kind != Kind::Script || super::unlock::fix_needs(&t, &a.id);
                let (w, id) = (Rc::downgrade(self), id.to_string());
                let go = move |st: &Rc<Studio>| {
                    let (w, id, t, a2, back) = (w.clone(), id.clone(), t.clone(), a.clone(), back.clone());
                    tools::question(st, &a, items.clone(), move |picked| {
                        if let Some((v, st)) = w.upgrade().and_then(|v| Some((v.clone(), v.page()?.st.upgrade()?))) {
                            v.run(&st, &id, t.clone(), a2.clone(), picked, back.clone());
                        }
                    });
                };
                if packages { super::unlock::when_free(st, go) } else { go(st) }
            }
        }
    }

    fn run(self: &Rc<Self>, st: &Rc<Studio>, id: &str, tool: String, a: andalus_core::trouble::Action, items: Vec<String>, back: Option<Back>) {
        self.paint(st, Stage::Running(id.into()));
        let (w, id, visit, name) = (Rc::downgrade(self), id.to_string(), self.id.clone(), lt(&a.name));
        let (st2, d) = (st.clone(), self.page().map(|h| h.data.clone()));
        st.spawn(async move {
            let (rep, error, nothing) = engine::bg(move || tools::perform(tool, &a, items)).await;
            help::forget();
            let Some(d) = d else { return };
            let words = |f: &dyn Fn(TLevel) -> bool| rep.statuses.iter().filter(|s| f(s.level)).take(2).map(|s| msg(&d.m, &s.key, &s.args)).collect::<Vec<_>>().join(" ");
            let v = w.upgrade().filter(|v| v.page().is_some());
            let cancelled = error.as_deref() == Some(tr("ts.cancelled"));
            let bad = words(&|l| l == TLevel::Fail);
            if cancelled || error.is_some() || !bad.is_empty() {
                let note = if cancelled { tr("hp.no_change").to_string() } else { format!("{} {bad}", tr("hp.failed")).trim().to_string() };
                match v {
                    Some(v) => {
                        let n = v.plan.borrow().iter().find(|n| n.step == id).cloned().unwrap_or(Next { step: id, found: None });
                        v.paint(&st2, Stage::Step(n, Some(note)));
                    }
                    None => st2.toast(&note),
                }
                return;
            }
            let good = words(&|_| true);
            let said = if nothing { tr("hp.nothing_to_do").to_string() } else if good.is_empty() { tr("hp.done").into() } else { good };
            change(&visit, |m| m.asking = Some(Asked { step: id, said: Some((said, if nothing { Level::Info } else { Level::Ok })), back: back.filter(|_| !nothing) }));
            match v {
                // (what was found before may be gone now)
                Some(v) => v.look(&st2),
                None => st2.toast(&trf("hp.ended", &[&name])),
            }
        });
    }

    fn undo(self: &Rc<Self>, a: &Asked) -> Option<gtk::Button> {
        let back = a.back.clone()?;
        let b = quiet_button(tr("hp.undo"));
        let step = a.step.clone();
        self.on(&b, "undo", move |v, st| {
            let step2 = step.clone();
            let gone = move |v: &Rc<Visit>, st: &Rc<Studio>| {
                change(&v.id, |m| {
                    m.asking = None;
                    m.helped = None;
                    m.next = None;
                    m.skipped.push(step2.clone());
                    m.undone.push(step2.clone());
                });
                help::forget();
                st.toast(tr("hp.undone"));
                v.look(st);
            };
            match &back {
                Back::Card(card, was) => {
                    let (w, st2) = (Rc::downgrade(v), st.clone());
                    let s = Set::Card { card: card.clone(), profile: was.clone() };
                    st.spawn(async move {
                        let taken = say_sound(s).await;
                        match w.upgrade() {
                            Some(v) if taken => gone(&v, &st2),
                            _ if taken => {}
                            _ => st2.toast(tr("hp.failed")),
                        }
                    });
                }
                Back::Mode(was) => {
                    crate::mode::set(st, was);
                    gone(v, st);
                }
                Back::Action(run) => {
                    let Some((t, a)) = v.page().and_then(|h| run.split_once('.').and_then(|(t, a)| Some((t.to_string(), h.data.m.tool(t)?.action(a)?.clone())))) else { return };
                    v.paint(st, Stage::Running(step.clone()));
                    let (w, st2) = (Rc::downgrade(v), st.clone());
                    st.spawn(async move {
                        let (rep, error, _) = engine::bg(move || tools::perform(t, &a, vec![])).await;
                        let Some(v) = w.upgrade() else { return };
                        if error.is_some() || rep.worst() == TLevel::Fail {
                            st2.toast(&error.unwrap_or_else(|| tr("hp.failed").into()));
                            return v.go_on(&st2);
                        }
                        gone(&v, &st2);
                    });
                }
            }
        });
        Some(b)
    }

    /// Where the sound goes: chosen right here, and it works at once.
    fn paint_outputs(self: &Rc<Self>, st: &Rc<Studio>, id: &str, skip: &gtk::Button, buttons: &dyn Fn(&[&gtk::Button])) {
        let w = crate::audio::outputs_room(st);
        w.add_css_class("h7-program");
        self.room.append(&w);
        let (yes, no) = (main_button(tr("hp.hear")), button(tr("hp.hear_not")));
        let (i, i2) = (id.to_string(), id.to_string());
        self.on(&yes, "yes", move |v, st| {
            change(&v.id, |m| m.helped = Some(Asked { step: i.clone(), ..Default::default() }));
            v.go_on(st);
        });
        self.on(&no, "no", move |v, st| v.did(st, &i2));
        buttons(&[&yes, &no, skip]);
    }

    /// A Bluetooth headset from calls to its best sound; the way back is the setting it had.
    fn best_sound(self: &Rc<Self>, st: &Rc<Studio>, id: &str) {
        self.paint(st, Stage::Running(id.into()));
        let (w, st2, id) = (Rc::downgrade(self), st.clone(), id.to_string());
        st.spawn(async move {
            let head = engine::bg(|| core::read().ok().and_then(|a| a.headsets.into_iter().find(|h| h.in_call))).await;
            let done = match &head {
                Some(h) => say_sound(Set::Card { card: h.card.clone(), profile: h.best.clone() }).await,
                None => false,
            };
            help::forget();
            let Some(v) = w.upgrade() else { return };
            match head {
                Some(h) if done => v.ask(&st2, Asked { step: id, said: Some((tr("hp.done").into(), Level::Ok)), back: Some(Back::Card(h.card, h.calls)) }),
                None => v.ask(&st2, Asked { step: id, said: Some((tr("hp.nothing_to_do").into(), Level::Info)), back: None }),
                _ => v.paint(&st2, Stage::Step(Next { step: id, found: None }, Some(tr("hp.failed").into()))),
            }
        });
    }

    /// What to do when the PC does not start: to be read while it does.
    fn paint_sheet(self: &Rc<Self>, st: &Rc<Studio>, id: &str, skip: &gtk::Button, buttons: &dyn Fn(&[&gtk::Button])) {
        self.room.append(&label(tr("hp.sheet_d"), &["h7-why"]));
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.add_css_class("h7-sheet");
        let all = sheet();
        for (i, t) in all.iter().enumerate() {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let n = label(&(i + 1).to_string(), &["h7-n"]);
            n.set_wrap(false);
            n.set_valign(gtk::Align::Start);
            b.append(&n);
            b.append(&label(t, &[]));
            list.append(&b);
        }
        self.room.append(&list);
        let text = all.iter().enumerate().map(|(i, t)| format!("{}. {}\n", i + 1, widgets::plain(t))).collect::<String>();
        let (copy, save) = (main_button(tr("hp.sheet_copy")), button(tr("hp.sheet_save")));
        let t2 = text.clone();
        self.on(&copy, "main", move |v, st| {
            v.room.clipboard().set_text(&t2);
            st.toast(tr("rep.copied"));
        });
        self.on(&save, "save", move |_, st| super::report::save_text(st, tr("hp.sheet_file"), "pc-does-not-start.txt", text.clone()));
        let on = quiet_button(tr("hp.go_on"));
        let id = id.to_string();
        self.on(&on, "next", move |v, st| v.did(st, &id));
        let _ = (st, skip);
        buttons(&[&copy, &save, &on]);
    }

    /// Open a program and show what it says.
    fn paint_program(self: &Rc<Self>, id: &str, skip: &gtk::Button, buttons: &dyn Fn(&[&gtk::Button])) {
        let mut all: Vec<(String, String, String)> = gio::AppInfo::all().into_iter().filter(|a| a.should_show()).filter_map(|a| {
            let file = gio::DesktopAppInfo::new(&a.id()?)?.filename()?;
            Some((file.to_string_lossy().into_owned(), a.display_name().to_string(), a.executable().file_name()?.to_string_lossy().into_owned()))
        }).collect();
        all.sort_by_key(|a| a.1.to_lowercase());
        let crashed: Vec<String> = self.seen.borrow().values().flat_map(|r| &r.statuses).filter(|s| matches!(s.key.as_str(), "crashes_found" | "crashes_once")).filter_map(|s| s.args.first().cloned()).collect();
        // (one that crashed; else nobody guesses which one is meant)
        let now = all.iter().find(|a| crashed.contains(&a.2)).map(|a| a.0.clone()).unwrap_or_default();
        if now.is_empty() {
            all.insert(0, (String::new(), tr("hp.choose").into(), String::new()));
        }
        let c = list_row(tr("hp.program"), "", all.into_iter().map(|a| (a.0, a.1)).collect(), &now);
        c.widget().add_css_class("h7-program");
        self.room.append(c.widget());
        let go = main_button(tr("hp.listen"));
        go.set_sensitive(!now.is_empty());
        let g2 = go.downgrade();
        c.on_change(move |id| {
            if let Some(g) = g2.upgrade() {
                g.set_sensitive(!id.is_empty());
            }
        });
        let id = id.to_string();
        self.on(&go, "main", move |v, st| v.listen(st, &id, c.now().into()));
        buttons(&[&go, skip]);
    }

    fn listen(self: &Rc<Self>, st: &Rc<Studio>, id: &str, entry: PathBuf) {
        self.paint(st, Stage::Running(id.into()));
        let (w, st2, id) = (Rc::downgrade(self), st.clone(), id.to_string());
        st.spawn(async move {
            let heard = engine::bg(move || listen::start(&entry)).await;
            let Some(v) = w.upgrade() else { return };
            let heard = match heard {
                Ok(h) => h,
                Err(e) => {
                    v.paint(&st2, Stage::Step(Next { step: id, found: None }, Some(e)));
                    return;
                }
            };
            v.set_wait(tr("hp.opening"));
            let mut said = listen::Said::default();
            for _ in 0..10 {
                glib::timeout_future(Duration::from_secs(1)).await;
                let h = heard.clone();
                said = engine::bg(move || h.said()).await;
                if !said.runs {
                    break;
                }
            }
            let (t, l) = if said.runs { ("hp.runs", Level::Ok) } else if said.failed { ("hp.closed_bad", Level::Fail) } else { ("hp.closed", Level::Warn) };
            v.ask(&st2, Asked { step: id, said: Some((tr(t).into(), l)), back: None });
            if !said.lines.is_empty() && v.page().is_some() {
                let f = fold(tr("hp.it_said"), "");
                f.add(&log(&said.lines.join("\n")));
                v.room.append(&f.row);
            }
        });
    }

    fn set_wait(&self, t: &str) {
        if let Some(l) = self.room.last_child().and_downcast::<gtk::Label>() {
            l.set_text(t);
        }
    }
}

/// A sentence on how something is, with its sign.
fn said(t: &str, l: Level) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("h7-said");
    b.add_css_class(match l {
        Level::Ok => "k-ok",
        Level::Info => "k-calm",
        Level::Warn => "k-warn",
        Level::Fail => "k-fail",
    });
    let g = crate::glyph::Glyph::new(match l {
        Level::Ok => "check",
        Level::Info => "info",
        _ => "warn",
    }, 18);
    g.set_valign(gtk::Align::Start);
    b.append(&g);
    b.append(&label(t, &[]));
    b
}

fn log(text: &str) -> gtk::Label {
    let t = widgets::tech(text, &["k-log"]);
    t.set_selectable(true);
    t
}

fn named(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if w.widget_name() == name {
        return Some(w.clone());
    }
    std::iter::successors(w.first_child(), |c| c.next_sibling()).find_map(|c| named(&c, name))
}

/// The steps for the sheet, for this PC's boot menu.
fn sheet() -> Vec<String> {
    let there = |p: &str| std::path::Path::new(p).exists();
    let menu = if there("/etc/default/limine") || there("/boot/limine.conf") { "Limine" } else if there("/etc/default/grub") { "GRUB" } else { "Linux Boot Manager" };
    vec![tr("hp.sheet_1").into(), tr("hp.sheet_2").into(), tr("hp.sheet_3").into(), trf("hp.sheet_4", &[&widgets::ltr(menu)]), tr("hp.sheet_5").into()]
}

/// Say it to the sound service; was it taken?
async fn say_sound(s: Set) -> bool {
    let (tx, rx) = async_channel::bounded(1);
    core::set(s, move |ok| {
        let _ = tx.send_blocking(ok);
    });
    rx.recv().await.unwrap_or(false)
}

fn kde(go: &str) -> Option<&'static str> {
    (go == "kde:clock").then_some("kcm_clock")
}

/// The page of a step's address: a part, and for some a place on it.
fn place(go: &str) -> Option<(&'static str, &'static str)> {
    let part = match go {
        "undo:updates" => "changed",
        _ => go.split(':').next()?,
    };
    let (_, p) = crate::order::by_id(part)?;
    Some((p.page, p.at))
}

/// "Restart sound, 2 steps": for the report.
pub(super) fn tried_in_words(d: &andalus_core::symptom::Symptoms, all: &[String]) -> String {
    let names: Vec<String> = all.iter().filter_map(|t| d.step.get(t)).map(|s| lt(&s.name()).trim_end_matches('…').to_string()).collect();
    if names.len() > 3 { format!("{} · …  ({})", names[..3].join(" · "), trn("hp.n_tried", names.len(), &[])) } else { names.join(" · ") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::symptom::Symptoms;

    #[test]
    fn every_step_can_be_done_here() {
        let s = Symptoms::load().unwrap();
        for (id, x) in &s.step {
            if let Some(go) = &x.go {
                assert!(kde(go).is_some() || place(go).is_some(), "{id}: {go} leads nowhere");
            }
            if let Some(t) = &x.test {
                assert!(super::super::ttests::all().any(|a| a == t), "{id}: no test {t}");
            }
            if let Some(r) = x.run.as_deref().filter(|r| andalus_core::symptom::OTHERS.contains(r)) {
                assert!(["app.start", "update.everything", "undo.before-update", "games.does-not-start", "sound.output", "sound.bt-best", "network.portal", "speed.mode", "undo.start-sheet", "restart"].contains(&r), "{id}: {r}");
            }
        }
        assert!(LATER.iter().all(|l| s.get(l).is_some()));
    }

    #[test]
    fn what_was_tried_is_kept() {
        change("no-sound", |m| {
            m.tried.push("cable".into());
            m.asking = Some(Asked { step: "restart-sound".into(), ..Default::default() });
        });
        assert_eq!(tried("no-sound"), ["cable", "restart-sound"]);
        assert!(tried("mic").is_empty());
    }
}
