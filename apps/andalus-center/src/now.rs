//! Settings that work at once. Which may is computed (`andalus_core::now`), never declared:
//! [`can_be_now`]. [`do_now`] carries a wish out off the window's thread, one after another, offers
//! Undo, and refreshes what the pages know. Where it does not work the control goes back
//! ([`listen`], [`shown`]) and the message says why.
use crate::engine::{self, Ctx, TState};
use crate::i18n::{lang, tr, trf, trn, tx};
use crate::pages::did;
use crate::studio::{Mode, Studio};
use crate::widgets::ltr;
use adw::prelude::*;
use andalus_core::now::{self as core, No, Wait};
use andalus_core::part::Refusal;
use andalus_core::profile::Profile;
use andalus_core::tweaks::{TakesEffect, Tweak, TweakState};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Presses of one control that follow each other within this time are one change.
const TOGETHER: Duration = Duration::from_secs(5);

/// How to take a change back.
#[derive(Debug, Clone, Default, PartialEq)]
struct Back {
    /// runs to undo
    runs: Vec<String>,
    /// settings to turn on again
    on: Vec<String>,
}

enum Do {
    Set(bool),
    Undo(Back),
    /// only its setting, out of this run
    Part(String),
}

struct Wish {
    /// the control: a choice, or a setting
    key: String,
    ids: Vec<String>,
    what: Do,
}

type Ear = (glib::WeakRef<gtk::Widget>, Rc<dyn Fn()>);

#[derive(Default)]
pub struct Now {
    next: RefCell<Vec<Wish>>,
    busy: Cell<bool>,
    /// what is wanted while it is under way: setting -> on
    want: RefCell<BTreeMap<String, bool>>,
    /// the last change of a control: its run, and when it was done
    last: RefCell<Option<(String, String, Instant)>>,
    ears: RefCell<Vec<Ear>>,
}

impl Now {
    /// The wish to carry out next, with only the newest of each control kept.
    fn push(&self, w: Wish) {
        let mut n = self.next.borrow_mut();
        n.retain(|x| x.key != w.key);
        n.push(w);
    }

    fn pop(&self) -> Option<Wish> {
        let mut n = self.next.borrow_mut();
        (!n.is_empty()).then(|| n.remove(0))
    }
}

/// May this setting be turned on or off at once: no password, nothing to fetch, nothing removed,
/// every step plain and undoable? (The setup only chooses: there all of them wait.)
pub fn can_be_now(st: &Studio, id: &str) -> bool {
    st.mode.get() == Mode::Center && st.ctx.borrow().as_ref().is_some_and(|c| wait(c, id).is_none())
}

fn wait(ctx: &Ctx, id: &str) -> Option<Wait> {
    let Some(t) = ctx.tweak(id) else { return Some(Wait::Unsure) };
    // (to turn it off, what it needs may be gone)
    if ctx.state(id) == TState::Applied {
        return core::by_kind(t);
    }
    ctx.waits.borrow().get(id).cloned().unwrap_or(Some(Wait::Unsure))
}

/// Why it waits for the review, in one sentence.
pub fn why_waits(st: &Studio, id: &str) -> Option<String> {
    st.ctx.borrow().as_ref().and_then(|c| wait(c, id)).map(|w| words(&w))
}

/// The same for several at a time. What has to be installed comes first: it says the most.
pub fn why_wait(st: &Studio, ids: &[&String]) -> Option<String> {
    let ctx = st.ctx.borrow().clone()?;
    let all: Vec<Wait> = ids.iter().filter_map(|id| wait(&ctx, id)).collect();
    all.iter().find(|w| matches!(w, Wait::Missing(_))).or(all.first()).map(words)
}

fn words(w: &Wait) -> String {
    match w {
        Wait::Missing(p) => trf("un.w_missing", &[&ltr(p)]),
        Wait::Root => tr("un.w_root").into(),
        Wait::Removes => tr("un.w_removes").into(),
        Wait::Bundle => tr("un.w_bundle").into(),
        Wait::Script => tr("un.w_script").into(),
        Wait::Service => tr("un.w_service").into(),
        Wait::Slow => tr("un.w_slow").into(),
        Wait::Unsure => tr("un.w_look").into(),
    }
}

/// Is it on? While a change is under way: what the person wants.
pub fn shown(st: &Studio, id: &str) -> bool {
    if let Some(on) = st.now.want.borrow().get(id) {
        return *on;
    }
    st.ctx.borrow().as_ref().is_some_and(|c| c.state(id) == TState::Applied)
}

/// A change of it is under way.
pub fn busy(st: &Studio, id: &str) -> bool {
    st.now.want.borrow().contains_key(id)
}

/// Call `f` when what [`shown`] says may be another, for as long as the widget is there.
pub fn listen(st: &Studio, w: &impl IsA<gtk::Widget>, f: impl Fn() + 'static) {
    st.now.ears.borrow_mut().push((w.upcast_ref::<gtk::Widget>().downgrade(), Rc::new(f)));
}

/// (Not from inside a control's own signal.)
pub(crate) fn ring(st: &Rc<Studio>) {
    let w = Rc::downgrade(st);
    glib::idle_add_local_once(move || {
        let Some(st) = w.upgrade() else { return };
        st.now.ears.borrow_mut().retain(|e| e.0.upgrade().is_some());
        let fs: Vec<Rc<dyn Fn()>> = st.now.ears.borrow().iter().map(|e| e.1.clone()).collect();
        fs.iter().for_each(|f| f());
    });
}

/// Turn these on or off now, with an Undo. (For options of a choice: the new option, on.)
pub fn do_now(st: &Rc<Studio>, ids: &[String], on: bool) {
    let Some(ctx) = st.ctx.borrow().clone().filter(|_| !ids.is_empty()) else { return ring(st) };
    ask(st, Wish { key: key(&ctx.tweaks, ids), ids: ids.to_vec(), what: Do::Set(on) });
}

/// Something is being changed or taken back.
pub fn working(st: &Studio) -> bool {
    st.now.busy.get()
}

/// Put back what one setting did in a run that did more (no password: [`andalus_core::part`]).
pub fn put_back_one(st: &Rc<Studio>, run: String, id: String) {
    ask(st, Wish { key: format!("{run} {id}"), ids: vec![id], what: Do::Part(run) });
}

/// Put back what these runs changed, in this order. No password, no question.
/// `ids`: the settings that are other ones after it.
pub fn put_back(st: &Rc<Studio>, runs: Vec<String>, ids: Vec<String>) {
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let key = if ids.is_empty() { runs.join(" ") } else { key(&ctx.tweaks, &ids) };
    ask(st, Wish { key, ids, what: Do::Undo(Back { runs, on: vec![] }) });
}

fn key(all: &[Tweak], ids: &[String]) -> String {
    let mut v: Vec<&str> = ids.iter().map(|id| all.iter().find(|t| t.id == *id).and_then(|t| t.choice.as_deref()).unwrap_or(id)).collect();
    v.sort_unstable();
    v.dedup();
    v.join(" ")
}

fn ask(st: &Rc<Studio>, w: Wish) {
    // (a run of the engine is one at a time)
    if st.running.get() {
        st.toast(tr("toast.busy"));
        return ring(st);
    }
    if let Do::Set(on) = w.what {
        let ctx = st.ctx.borrow().clone();
        let mut want = st.now.want.borrow_mut();
        for id in &w.ids {
            // the other options of its choice go out
            let choice = ctx.as_ref().and_then(|c| c.tweak(id)).and_then(|t| t.choice.clone()).filter(|_| on);
            if let (Some(c), Some(ctx)) = (choice, &ctx) {
                want.extend(ctx.tweaks.iter().filter(|t| t.choice.as_deref() == Some(c.as_str())).map(|t| (t.id.clone(), false)));
            }
            want.insert(id.clone(), on);
        }
    }
    st.now.push(w);
    ring(st);
    if st.now.busy.replace(true) {
        return;
    }
    // (the window may be closed meanwhile: the change is finished first)
    let (st, open) = (st.clone(), st.app.hold());
    st.clone().spawn(async move {
        // a message that waits for the last press of the same control
        let mut held: Option<(String, String, Back)> = None;
        while let Some(w) = st.now.pop() {
            let more = |st: &Studio| st.now.next.borrow().iter().any(|x| x.key == w.key);
            match carry_out(&st, &w).await {
                Said::Good(text, back) => held = Some((w.key.clone(), text, back)),
                Said::Same => {}
                Said::Bad => held = None,
            }
            if more(&st) {
                continue;
            }
            // what is really there, from here on
            if !st.now.next.borrow().is_empty() {
                let left: Vec<String> = st.now.next.borrow().iter().flat_map(|x| x.ids.clone()).collect();
                st.now.want.borrow_mut().retain(|id, _| left.contains(id));
            } else {
                st.now.want.borrow_mut().clear();
            }
            ring(&st);
            if let Some((key, text, back)) = held.take() {
                let ids = w.ids.clone();
                if back == Back::default() {
                    // (its own "on", with an Undo, may still stand there)
                    st.toast_instead(&text);
                } else {
                    st.toast_with(&text, tr("kb.undo"), move |st| ask(st, Wish { key: key.clone(), ids: ids.clone(), what: Do::Undo(back.clone()) }));
                }
            }
        }
        st.now.busy.set(false);
        drop(open);
    });
}

enum Said {
    /// the message, and the way back
    Good(String, Back),
    /// it is so already
    Same,
    /// it did not work, and that was said
    Bad,
}

/// Every setting of a wish, tried; the first that would not go ends it.
struct Tried {
    back: Back,
    shows: Option<TakesEffect>,
    no: Option<No>,
}

async fn carry_out(st: &Rc<Studio>, w: &Wish) -> Said {
    let Some(ctx) = st.ctx.borrow().clone() else { return Said::Bad };
    if st.fake.is_some() {
        return pretend(st, &ctx, w);
    }
    let again = st.now.last.borrow().as_ref().filter(|(k, _, at)| *k == w.key && at.elapsed() < TOGETHER).map(|(_, r, _)| r.clone());
    let (all, cat, sys, ids) = (ctx.tweaks.clone(), ctx.cat.clone(), ctx.sys.clone(), w.ids.clone());
    let said = match &w.what {
        Do::Set(on) => {
            let on = *on;
            let t = engine::bg(move || try_it(&ids, on, &all, &cat, &sys, again.as_deref())).await;
            let Tried { back, shows, no } = t;
            // (only turning on goes on in the same run)
            st.now.last.replace(back.runs.last().filter(|_| on).map(|r| (w.key.clone(), r.clone(), Instant::now())));
            match (no, shows) {
                (Some(no), _) => {
                    refuse(st, &ctx, w, no, on);
                    Said::Bad
                }
                (None, Some(shows)) => {
                    waits_no_more(st, &ctx, &w.ids);
                    Said::Good(message(&ctx, &w.ids, on, shows), back)
                }
                (None, None) => Said::Same,
            }
        }
        Do::Part(run) => {
            st.now.last.replace(None);
            let run = run.clone();
            let id = ids.first().cloned().unwrap_or_default();
            match engine::bg(move || core::undo_part(&run, &id)).await {
                Ok(()) => {
                    waits_no_more(st, &ctx, &w.ids);
                    Said::Good(undone(&ctx, &w.ids), Back::default())
                }
                Err(no) => {
                    refuse(st, &ctx, w, no, false);
                    Said::Bad
                }
            }
        }
        Do::Undo(b) => {
            st.now.last.replace(None);
            let b = b.clone();
            let r = engine::bg(move || {
                let mut some = false;
                for r in &b.runs {
                    some |= core::undo(r)?;
                }
                if !b.on.is_empty() {
                    match core::turn_on(&b.on, &all, &cat, &sys, None) {
                        Ok(d) => some |= d.is_some(),
                        Err(No::Failed { why, .. }) => return Err(why),
                        Err(_) => {}
                    }
                }
                Ok::<bool, String>(some)
            })
            .await;
            match r {
                Ok(true) => Said::Good(undone(&ctx, &w.ids), Back::default()),
                Ok(false) => Said::Good(tr("kb.undo_none").into(), Back::default()),
                Err(e) => Said::Good(trf("kb.failed", &[&ltr(&e)]), Back::default()),
            }
        }
    };
    if !matches!(said, Said::Same) {
        look_again(st, &w.ids).await;
    }
    said
}

fn try_it(ids: &[String], on: bool, all: &[Tweak], cat: &andalus_core::catalog::Catalog, sys: &andalus_core::system::System, again: Option<&str>) -> Tried {
    let mut t = Tried { back: Back::default(), shows: None, no: None };
    if let Err(e) = andalus_core::state::migrate() {
        t.no = Some(No::Failed { why: e, back: true });
        return t;
    }
    if on {
        match core::turn_on(ids, all, cat, sys, again) {
            Ok(Some(d)) => {
                t.back.runs.push(d.run);
                t.shows = Some(d.shows);
                crate::config::remember_profile(&Profile { name: "Andalus Center".into(), tweaks: ids.to_vec(), ..Default::default() }, false);
            }
            Ok(None) => {}
            Err(no) => t.no = Some(no),
        }
        return t;
    }
    for id in ids {
        match core::turn_off(id, all, cat, sys) {
            Ok(d) => {
                if d.undid { t.back.on.push(id.clone()) } else { t.back.runs.push(d.run) }
                t.shows = t.shows.max(Some(d.shows));
            }
            Err(no) => {
                t.no = Some(no);
                break;
            }
        }
    }
    t
}

/// `ANDALUS_CENTER_FAKE_APPLY`: the pages show it, nothing is written.
fn pretend(st: &Rc<Studio>, ctx: &Ctx, w: &Wish) -> Said {
    let Do::Set(on) = w.what else { return Said::Good(tr("kb.undone").into(), Back::default()) };
    if st.fake.is_some_and(|f| f.fail) {
        refuse(st, ctx, w, No::Failed { why: "simulated".into(), back: true }, on);
        return Said::Bad;
    }
    let mut s = ctx.states.borrow_mut();
    for id in &w.ids {
        let choice = ctx.tweak(id).and_then(|t| t.choice.as_deref());
        for t in ctx.tweaks.iter().filter(|t| on && choice.is_some() && t.choice.as_deref() == choice) {
            s.insert(t.id.clone(), TState::Needed(vec![]));
        }
        s.insert(id.clone(), if on { TState::Applied } else { TState::Needed(vec![]) });
    }
    drop(s);
    waits_no_more(st, ctx, &w.ids);
    Said::Good(message(ctx, &w.ids, on, TakesEffect::Now), Back::default())
}

/// What is done is no longer among what waits.
pub fn waits_no_more(st: &Studio, ctx: &Ctx, ids: &[String]) {
    {
        let mut w = st.waiting.borrow_mut();
        for id in ids {
            w.tweaks.remove(id);
            if let Some(c) = ctx.tweak(id).and_then(|t| t.choice.as_deref()) {
                w.look.remove(c);
            }
        }
    }
    // (there the bar's button is the page's own)
    if !["review", "apply", "done"].contains(&st.page.borrow().as_str()) {
        st.show_waiting();
    }
}

/// The states of the settings this may have changed, read anew.
async fn look_again(st: &Rc<Studio>, ids: &[String]) {
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let (all, cat, sys, ids) = (ctx.tweaks.clone(), ctx.cat.clone(), ctx.sys.clone(), ids.to_vec());
    let new: Vec<(String, TweakState, Option<Wait>)> = engine::bg(move || {
        let v = core::touched(&ids, &all);
        all.iter().filter(|t| v.contains(&t.id)).map(|t| (t.id.clone(), t.state_with(&sys, &all), core::waits(t, &cat, &sys))).collect()
    })
    .await;
    // (read anew as a whole meanwhile: these are not older than that)
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    for (id, s, w) in new {
        ctx.waits.borrow_mut().insert(id.clone(), w);
        ctx.states.borrow_mut().insert(id, s);
    }
}

fn name(ctx: &Ctx, id: &str) -> String {
    ctx.tweak(id).map_or_else(|| ltr(id), |t| crate::apply_view::tweak_title(t, &ctx.look))
}

/// Taken back; which one, where it is one.
fn undone(ctx: &Ctx, ids: &[String]) -> String {
    if let [id] = ids { trf("un.undone", &[&name(ctx, id)]) } else { tr("kb.undone").into() }
}

fn message(ctx: &Ctx, ids: &[String], on: bool, shows: TakesEffect) -> String {
    // light or dark: KDE's and GTK 3's programs turn while they are open (with KDE's GTK service);
    // GTK 4 reads its colours once, when a program starts
    if let Some(light) = crate::pages::looks::side_of(ctx, ids).filter(|_| on) {
        return tr(if light { "un.light" } else { "un.dark" }).into();
    }
    let text = match ids {
        // ("Icons: Papirus" says it all)
        [id] if on && ctx.tweak(id).is_some_and(|t| t.choice.is_some()) => name(ctx, id),
        [id] => trf(if on { "un.on" } else { "un.off" }, &[&name(ctx, id)]),
        _ => trn("un.several", ids.len(), &[]),
    };
    match shows {
        TakesEffect::Now => text,
        TakesEffect::Reopen => trf("un.reopen", &[&text]),
        TakesEffect::Login | TakesEffect::Restart => trf("un.login", &[&text]),
    }
}

/// It did not work: say so, and why on request.
fn refuse(st: &Rc<Studio>, ctx: &Ctx, w: &Wish, no: No, on: bool) {
    let n = match &no {
        No::Waits(id, _) => name(ctx, id),
        _ => w.ids.first().map(|id| name(ctx, id)).unwrap_or_default(),
    };
    let (title, why, history) = match no {
        // something is missing since the page was made: then it is a change for the review
        No::Waits(_, r) if on => {
            {
                let mut wait = st.waiting.borrow_mut();
                for id in &w.ids {
                    match ctx.tweak(id).and_then(|t| t.choice.clone()) {
                        Some(c) => drop(wait.look.insert(c, id.clone())),
                        None => drop(wait.tweaks.insert(id.clone())),
                    }
                }
            }
            st.show_waiting();
            (trf("un.waits", &[&n]), words(&r), false)
        }
        No::Waits(_, r) => (trf("un.stays", &[&n]), words(&r), true),
        No::NotHere(t) => (trf("un.not_here", &[&n]), tx(&t), false),
        No::NotKnown => (trf("un.stays", &[&n]), tr("tk.off_foreign_d").into(), false),
        No::Kept(r) => (trf("un.stays", &[&n]), kept(ctx, &r), true),
        No::Failed { why, back } => (trf("un.failed", &[&n]), format!("{}\n\n{}", ltr(&why), tr(if back { "un.failed_back" } else { "un.failed_open" })), !back),
    };
    let t = title.clone();
    st.toast_with(&title, tr("un.why"), move |st| because(st, &t, &why, history));
}

fn kept(ctx: &Ctx, r: &Refusal) -> String {
    match r {
        Refusal::Shared(Some(id)) => trf("fx.no_shared", &[&ctx.tweak(id).map_or_else(|| ltr(id), |t| t.name_in(lang()).to_string())]),
        r => did::why(r, &did::Names::default()),
    }
}

fn because(st: &Rc<Studio>, title: &str, why: &str, history: bool) {
    let d = adw::AlertDialog::new(Some(title), Some(why));
    d.add_response("close", tr("common.close"));
    // (no way to where the person is already)
    if history && *st.page.borrow() != "history" {
        d.add_response("history", tr("tk.history"));
    }
    d.set_close_response("close");
    let w = Rc::downgrade(st);
    d.connect_response(Some("history"), move |_, _| {
        if let Some(st) = w.upgrade() {
            st.go("history");
        }
    });
    d.present(Some(&st.host));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_wish_of_a_control_counts() {
        let n = Now::default();
        let w = |k: &str, on| Wish { key: k.into(), ids: vec![k.into()], what: Do::Set(on) };
        n.push(w("a", true));
        n.push(w("b", true));
        n.push(w("a", false));
        let v: Vec<(String, bool)> = n.next.take().into_iter().map(|w| (w.key, matches!(w.what, Do::Set(true)))).collect();
        assert_eq!(v, [("b".to_string(), true), ("a".to_string(), false)]);
    }

    #[test]
    fn options_of_a_choice_are_one_control() {
        let ctx = engine::bare(&[]);
        let k = |v: &[&str]| key(&ctx.tweaks, &v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(k(&["look-font-size-10"]), k(&["look-font-size-11"]));
        assert_ne!(k(&["less-motion"]), k(&["sticky-keys"]));
        assert_eq!(k(&["sticky-keys", "less-motion"]), k(&["less-motion", "sticky-keys"]));
    }

    #[test]
    fn every_reason_has_words() {
        for w in [Wait::Root, Wait::Missing("x".into()), Wait::Removes, Wait::Bundle, Wait::Script, Wait::Service, Wait::Slow, Wait::Unsure] {
            assert!(!words(&w).starts_with("un."), "{w:?}");
        }
    }
}
