//! Taking one program out, with one question: what goes, what goes along, how much room it gives.
//! pacman and Flatpak are asked first (they only look), and what is done is exactly what was named:
//! the helper refuses more (andalus_core::installed). A Flatpak of this account and a web page need
//! no password and go at once; everything else is the usual run on its usual page.
use crate::engine::{self, Ctx};
use crate::i18n::{is_arabic, lang, tr, trf, trn};
use crate::pages::updates::amount;
use crate::studio::{Pending, Studio};
use crate::widgets::ltr;
use adw::prelude::*;
use andalus_core::installed::{self, Program, Question, Remove, Why};
use andalus_core::plan::Plan;
use andalus_core::profile::Profile;
use std::rc::Rc;

/// So many names are said; the rest is a number.
const NAMES: usize = 5;

/// Called when it is gone, where that happens on the page that asked.
pub type After = Rc<dyn Fn(&Rc<Studio>)>;

/// Offered beside the answer: to take out several at once.
pub type Several = Option<Rc<dyn Fn()>>;

/// Is the catalog app `id` here by something that can take it out again? (Why it may stay all the
/// same is said when it is asked for.)
pub fn can_go(ctx: &Ctx, id: &str) -> bool {
    ctx.installed.get(id).is_some_and(|by| ["repo", "aur", "flatpak", "webapp"].contains(by))
}

/// Ask about removing an app of the catalogue.
pub fn ask_app(st: &Rc<Studio>, id: &str) {
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let (st, id, page) = (st.clone(), id.to_string(), st.page.borrow().clone());
    st.clone().spawn(async move {
        let all = crate::pages::apps::programs(&ctx).await;
        if *st.page.borrow() != page {
            return;
        }
        let of = |own: bool| all.iter().find(|p| p.catalog.as_deref() == Some(id.as_str()) && (!own || p.group == installed::Group::App));
        match of(true).or_else(|| of(false)) {
            Some(p) => ask(&st, p.clone(), all.clone(), Rc::new(|_| {}), None),
            None => {
                let name = ctx.cat.app(&id).map(crate::i18n::app_name).unwrap_or_default();
                cannot(&st, &name, tr("a7.why_unknown"));
            }
        }
    });
}

/// Ask about `p`, one of `all`.
pub fn ask(st: &Rc<Studio>, p: Program, all: Vec<Program>, after: After, several: Several) {
    if st.running.get() {
        return st.toast(tr("toast.busy"));
    }
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let packages = match &p.remove {
        Remove::No(w) => return cannot(st, &p.name, &why(&ctx, w)),
        Remove::Packages(_) | Remove::WithSet { .. } => together(&p.remove).unwrap_or_default(),
        Remove::Flatpak(_) | Remove::OwnFlatpak(_) | Remove::WebApp(_) => {
            let (st, page) = (st.clone(), st.page.borrow().clone());
            return st.clone().spawn(async move {
                let mut t: Vec<String> = p.size.map(|n| trf("un.gone_size", &[&amount(n)])).into_iter().collect();
                t.extend(opens_then(&st, vec![p.id.clone()], &all).await);
                t.push(tr(if matches!(p.remove, Remove::WebApp(_)) { "a7.web_stay" } else { "a7.stay" }).into());
                if *st.page.borrow() != page || st.running.get() {
                    return;
                }
                let name = p.name.clone();
                question(&st, &name, &t, tr("sh.remove"), several, move |st| light(st, &p, after));
            });
        }
    };
    let (st, page) = (st.clone(), st.page.borrow().clone());
    st.clone().spawn(async move {
        let asked = packages.clone();
        let q = engine::bg(move || installed::question(&installed::Places::now(), &asked)).await;
        let then = match &q {
            Ok(q) => opens_then(&st, goes(q, &p, &all), &all).await,
            Err(_) => None,
        };
        // (asked for on a page that was left meanwhile)
        if *st.page.borrow() != page || st.running.get() {
            return;
        }
        match q {
            Err(e) => cannot(&st, &p.name, &stays(&e)),
            Ok(q) => {
                let set = matches!(p.remove, Remove::WithSet { .. });
                let mut t = said(&ctx, &p, &q, &all);
                t.splice(t.len() - 1..t.len() - 1, then);
                let name = p.name.clone();
                question(&st, &p.name, &t, tr(if set { "a7.set_do" } else { "sh.remove" }), several, move |st| start(st, &name, q.packages, Some(q.along)));
            }
        }
    });
}

/// What the review can take out together with others, and by which names. (The rest needs no
/// password and goes at once.)
pub fn together(r: &Remove) -> Option<Vec<String>> {
    match r {
        Remove::Packages(v) => Some(v.clone()),
        Remove::WithSet { packages, sets } => Some(packages.iter().chain(sets).cloned().collect()),
        Remove::Flatpak(id) => Some(vec![id.clone()]),
        Remove::OwnFlatpak(_) | Remove::WebApp(_) | Remove::No(_) => None,
    }
}

/// The menu entries that go with this answer.
fn goes(q: &Question, p: &Program, all: &[Program]) -> Vec<String> {
    let too = |x: &&Program| x.package.as_ref().is_some_and(|k| q.packages.contains(k) || q.along.contains(k));
    Some(p.id.clone()).into_iter().chain(all.iter().filter(too).map(|x| x.id.clone())).collect()
}

/// For what these programs open now: what does it afterwards.
async fn opens_then(st: &Rc<Studio>, gone: Vec<String>, all: &[Program]) -> Option<String> {
    use andalus_core::opens::World;
    let ctx = st.ctx.borrow().clone()?;
    let q = st.questions();
    // (the terminal is not asked by a kind of file)
    let jobs: Vec<(String, String)> = q.jobs.iter().chain(&q.more).filter_map(|j| Some((j, ctx.cat.role(&j.role)?))).filter(|(_, r)| r.kde != "terminal" && !r.probe.is_empty()).map(|(j, r)| (j.name.get(lang()).to_string(), r.probe.clone())).collect();
    // (a program that is in no menu is known by its file alone)
    let own = |id: &str| -> Option<String> {
        let t = std::fs::read_to_string(andalus_core::roles::find_desktop(id)?).ok()?;
        t.lines().find_map(|l| l.strip_prefix("Name=")).map(String::from)
    };
    // the job, and who takes it over: id and own name
    type Then = (String, Option<(String, Option<String>)>);
    let then: Vec<Then> = engine::bg(move || {
        let now = World::now();
        let mine: Vec<_> = jobs.into_iter().filter(|(_, m)| now.opens(m).is_some_and(|o| gone.contains(&o.id))).collect();
        let then = now.without(&gone);
        mine.into_iter().map(|(n, m)| (n, then.opens(&m).map(|o| (own(&o.id), o.id)).map(|(n, id)| (id, n)))).collect()
    })
    .await;
    let name = |id: &str, own: Option<String>| all.iter().find(|p| p.id == id).map(|p| p.name.clone()).or(own).unwrap_or_else(|| id.trim_end_matches(".desktop").to_string());
    let v: Vec<String> = then.into_iter().map(|(job, x)| x.map_or_else(|| trf("a7.then_none", &[&job]), |(id, own)| trf("a7.then", &[&job, &ltr(&name(&id, own))]))).collect();
    (!v.is_empty()).then(|| v.join("\n"))
}

/// What goes with these `n` programs besides, in the question's sentences. `ids`: their entries in the menu.
fn besides(q: &Question, all: &[Program], ids: &[String], n: usize) -> Vec<String> {
    let mut t = vec![];
    let too: Vec<String> = all.iter().filter(|x| x.group == installed::Group::App && !ids.contains(&x.id) && x.from != installed::From::Flathub && x.package.as_ref().is_some_and(|k| q.packages.contains(k) || q.along.contains(k))).map(|x| x.name.clone()).collect();
    if !too.is_empty() {
        t.push(format!("{} {}", tr("a7.out_too"), names(&too, usize::MAX)));
    }
    if !q.along.is_empty() {
        t.push(trf(if n == 1 { "un.gone_along" } else { "a7.out_along" }, &[&names(&q.along, NAMES)]));
    }
    t
}

/// The same for a review that removes `packages` among other things: what goes besides, or why
/// something stays (`Err`). `keep`: what the same run installs, which is needed again.
pub async fn in_review(ctx: &Rc<Ctx>, packages: Vec<String>, keep: Vec<String>, n: usize) -> Result<Vec<String>, String> {
    let all = crate::pages::apps::programs(ctx).await;
    let ids: Vec<String> = all.iter().filter(|x| x.package.as_ref().is_some_and(|k| packages.contains(k))).map(|x| x.id.clone()).collect();
    let mut q = engine::bg(move || installed::question(&installed::Places::now(), &packages)).await.map_err(|e| stays(&e))?;
    q.along.retain(|p| !keep.contains(p));
    Ok(besides(&q, &all, &ids, n))
}

/// Ask about all that was ticked on "On this PC", with one answer.
pub fn ask_waiting(st: &Rc<Studio>) {
    if st.running.get() {
        return st.toast(tr("toast.busy"));
    }
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let out = st.waiting.borrow().out.clone();
    let (st, page) = (st.clone(), st.page.borrow().clone());
    st.clone().spawn(async move {
        let all = crate::pages::apps::programs(&ctx).await;
        let (ids, flat): (Vec<String>, Vec<String>) = (out.keys().cloned().collect(), out.values().flat_map(|o| &o.1).filter(|p| ctx.sys.flatpaks.contains(*p)).cloned().collect());
        let mut packages: Vec<String> = out.values().flat_map(|o| &o.1).filter(|p| !flat.contains(p)).cloned().collect();
        packages.sort();
        packages.dedup();
        let title = trn("a7.out_n", out.len(), &[]);
        let asked = packages.clone();
        let q = engine::bg(move || if asked.is_empty() { Ok(Question { packages: vec![], along: vec![], frees: 0 }) } else { installed::question(&installed::Places::now(), &asked) }).await;
        let q = match q {
            Ok(q) => q,
            Err(e) => return cannot_say(&st, &title, &stays(&e)),
        };
        let gone: Vec<String> = ids.iter().cloned().chain(all.iter().filter(|x| x.package.as_ref().is_some_and(|k| q.packages.contains(k) || q.along.contains(k))).map(|x| x.id.clone())).collect();
        let then = opens_then(&st, gone, &all).await;
        if *st.page.borrow() != page || st.running.get() {
            return;
        }
        let mut t = vec![names(&out.values().map(|o| o.0.clone()).collect::<Vec<_>>(), usize::MAX)];
        let frees = q.frees + all.iter().filter(|p| p.package.as_ref().is_some_and(|k| flat.contains(k))).filter_map(|p| p.size).sum::<u64>();
        if frees > 0 {
            t.push(trf("un.gone_size", &[&amount(frees)]));
        }
        t.extend(besides(&q, &all, &ids, out.len()));
        t.extend(then);
        t.push(tr(if out.len() == 1 { "a7.stay" } else { "a7.out_stay" }).into());
        let along = (!q.packages.is_empty()).then_some(q.along);
        let goes: Vec<String> = q.packages.into_iter().chain(flat).collect();
        ask_with(&st, &trn("a7.out_ask", out.len(), &[]), &t, tr(if out.len() == 1 { "a7.keep" } else { "a7.out_keep" }), tr("sh.remove"), None, move |st| run(st, title, goes, along));
    });
}

fn names(v: &[String], most: usize) -> String {
    let (sep, mark) = if is_arabic() { ("، ", "\u{200f}") } else { (", ", "") };
    let few: Vec<String> = v.iter().take(if v.len() > most { most - 1 } else { most }).map(|n| ltr(n)).collect();
    let rest = v.len() - few.len();
    let list = few.join(sep);
    if rest > 0 { format!("{mark}{list} {}", trn("dash6.more", rest, &[])) } else { format!("{mark}{list}") }
}

/// The question's sentences.
fn said(ctx: &Ctx, p: &Program, q: &Question, all: &[Program]) -> Vec<String> {
    let mut v = vec![];
    if q.frees > 0 {
        v.push(trf("un.gone_size", &[&amount(q.frees)]));
    }
    let too = q.programs(all, &p.id);
    if let Remove::WithSet { sets, .. } = &p.remove {
        let set = sets.last().map(|s| installed::set_name(&ctx.cat, s, lang())).unwrap_or_default();
        v.insert(0, trf("a7.set", &[&p.name, &set]));
    }
    if !too.is_empty() {
        // (each of them is a program somebody may use: all are named)
        v.push(format!("{} {}", tr("a7.set_programs"), names(&too, usize::MAX)));
    }
    if !q.along.is_empty() {
        v.push(trf("un.gone_along", &[&names(&q.along, NAMES)]));
    }
    v.push(tr("a7.stay").into());
    v
}

/// Why it stays, in our words where the core's are known ([`andalus_core::job::removal_ok`]).
fn stays(why: &str) -> String {
    if let Some(by) = why.strip_prefix("still needed by ").and_then(|w| w.strip_suffix(": refused")) {
        return trf("un.gone_needed", &[&names(&by.split(", ").map(String::from).collect::<Vec<_>>(), NAMES)]);
    }
    if let Some(p) = why.contains("protected package").then(|| why.split('\'').nth(1)).flatten() {
        return trf("un.gone_system", &[&ltr(p)]);
    }
    if why.contains("was not found") || why.contains("target not found") || why == "not a package" {
        return tr("un.gone_nothere").into();
    }
    ltr(why)
}

/// Why it stays.
pub fn why(ctx: &Ctx, w: &Why) -> String {
    match w {
        Why::Needed(by) => {
            // (by the name a person knows, where there is one)
            let by: Vec<String> = by.iter().map(|p| ctx.cat.apps.iter().find(|a| a.packages.pacman.first() == Some(p)).map_or_else(|| p.clone(), crate::i18n::app_name)).collect();
            trf("a7.why_needed", &[&names(&by, 3)])
        }
        Why::System => tr("a7.why_system").into(),
        Why::Steam(_) => tr("a7.why_steam").into(),
        Why::Brave => tr("a7.why_brave").into(),
        Why::ByHand => tr("a7.why_hand").into(),
    }
}

fn question(st: &Rc<Studio>, name: &str, text: &[String], verb: &str, several: Several, yes: impl FnOnce(&Rc<Studio>) + 'static) {
    ask_with(st, &trf("a7.ask", &[&name]), text, tr("a7.keep"), verb, several, yes);
}

fn ask_with(st: &Rc<Studio>, title: &str, text: &[String], keep: &str, verb: &str, several: Several, yes: impl FnOnce(&Rc<Studio>) + 'static) {
    let d = adw::AlertDialog::new(Some(title), Some(&text.join("\n\n")));
    d.set_prefer_wide_layout(true);
    d.add_response("keep", keep);
    if let Some(f) = several {
        d.add_response("several", tr("a7.several_ask"));
        d.connect_response(Some("several"), move |_, _| f());
    }
    d.add_response("remove", verb);
    d.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    d.set_default_response(Some("keep"));
    d.set_close_response("keep");
    let (w, yes) = (Rc::downgrade(st), std::cell::Cell::new(Some(yes)));
    d.connect_response(Some("remove"), move |_, _| {
        if let (Some(st), Some(f)) = (w.upgrade(), yes.take()) {
            f(&st);
        }
    });
    d.present(Some(&st.host));
}

fn cannot(st: &Rc<Studio>, name: &str, why: &str) {
    cannot_say(st, &trf("a7.cannot", &[&name]), why);
}

fn cannot_say(st: &Rc<Studio>, title: &str, why: &str) {
    let d = adw::AlertDialog::new(Some(title), Some(why));
    d.add_response("close", tr("common.close"));
    d.set_close_response("close");
    d.present(Some(&st.host));
}

/// What needs no password: done here and now.
fn light(st: &Rc<Studio>, p: &Program, after: After) {
    if let Remove::Flatpak(id) = &p.remove {
        return start(st, &p.name, vec![id.clone()], None);
    }
    if st.fake.is_some() {
        after(st);
        return st.toast(&trf("a7.gone", &[&p.name]));
    }
    let (st, p) = (st.clone(), p.clone());
    st.clone().spawn(async move {
        let what = p.remove.clone();
        let r = engine::bg(move || match what {
            Remove::WebApp(id) => andalus_core::now::change("apps", &[], |run| installed::remove_webapp(run, &id)).map(Some),
            Remove::OwnFlatpak(id) => installed::remove_own_flatpak(&installed::Places::now(), &id).map(|_| None),
            _ => Err("not here".into()),
        })
        .await;
        match r {
            Err(e) => cannot(&st, &p.name, &ltr(&e)),
            Ok(run) => {
                after(&st);
                let text = trf("a7.gone", &[&p.name]);
                match (run, p.catalog.clone()) {
                    (Some(run), _) => st.toast_with(&text, tr("su.undo"), move |st| {
                        let (st, run) = (st.clone(), run.clone());
                        st.clone().spawn(async move {
                            if let Err(e) = engine::bg(move || andalus_core::now::undo(&run)).await {
                                st.toast(&ltr(&e));
                            }
                            st.load_ctx_refresh();
                            st.rebuild();
                        });
                    }),
                    // (it is chosen for installing again: that is not an undo)
                    (None, Some(id)) => st.toast_with(&text, tr("a7.get_back"), move |st| {
                        st.waiting.borrow_mut().apps.insert(id.clone());
                        st.show_waiting();
                    }),
                    _ => st.toast(&text),
                }
                st.load_ctx_refresh();
            }
        }
    });
}

/// Is this plan the removal of these and nothing else?
fn only(p: &Plan, names: &[String]) -> bool {
    let out: std::collections::BTreeSet<&String> = p.remove.iter().map(|r| &r.package).collect();
    let nothing_else = p.apps.is_empty() && p.pacman.is_empty() && p.aur.is_empty() && p.flatpak.is_empty() && p.webapps.is_empty() && p.defaults.is_empty() && p.tweaks.is_empty() && !p.drivers;
    nothing_else && out == names.iter().collect()
}

/// The usual run and its page. `along`: what the question named besides (none: a Flatpak).
fn start(st: &Rc<Studio>, name: &str, goes: Vec<String>, along: Option<Vec<String>>) {
    run(st, trf("un.gone_title", &[&name]), goes, along);
}

fn run(st: &Rc<Studio>, title: String, goes: Vec<String>, along: Option<Vec<String>>) {
    let Some(ctx) = st.ctx.borrow().clone().filter(|_| !st.running.get()) else { return st.toast(tr("toast.busy")) };
    let profile = Profile { name: "Apps".into(), remove: goes.clone(), ..Default::default() };
    let st = st.clone();
    st.clone().spawn(async move {
        let mut plan = match engine::plan(&ctx, profile.clone()).await {
            Ok(p) => p,
            Err(e) => return cannot_say(&st, &title, &ltr(&e)),
        };
        if st.running.get() {
            return st.toast(tr("toast.busy"));
        }
        // more than was asked about, or no helper to do it: then it is for the review to say
        if !only(&plan, &goes) || !(ctx.helper || st.fake.is_some()) {
            return st.review(profile, title);
        }
        plan.along = along;
        let packages = crate::pages::review::packages(&plan);
        let plan = std::cell::RefCell::new(Some(plan));
        let go = move |st: &Rc<Studio>| {
            let Some(plan) = plan.take() else { return };
            st.pending.replace(Some(Pending::Profile { profile: profile.clone(), setup: false, title: title.clone(), next: None }));
            st.plan.replace(Some(plan));
            st.apply.replace(None);
            st.go("apply");
        };
        if packages { crate::pages::unlock::when_free(&st, go) } else { go(&st) }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::job::RootOp;

    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn what_was_named_is_what_the_helper_is_told() {
        let ctx = engine::bare(&["vlc", "konsole"]);
        let plan = |p: Profile| andalus_core::plan::build(&p, &ctx.cat, &ctx.tweaks, &ctx.sys).unwrap();
        let mut p = plan(Profile { remove: v(&["vlc"]), ..Default::default() });
        assert!(only(&p, &v(&["vlc"])) && !only(&p, &v(&["vlc", "konsole"])) && !only(&p, &[]));
        assert!(!only(&plan(Profile { remove: v(&["vlc"]), apps: v(&["gimp"]), ..Default::default() }), &v(&["vlc"])));
        p.along = Some(v(&["libvlc"]));
        let w = andalus_core::apply::prepare(&p, &ctx.tweaks, &ctx.cat);
        assert!(w.job.ops.contains(&RootOp::RemoveNamed { packages: v(&["vlc"]), along: v(&["libvlc"]) }), "{:?}", w.job.ops);
        p.along = None;
        let w = andalus_core::apply::prepare(&p, &ctx.tweaks, &ctx.cat);
        assert!(w.job.ops.contains(&RootOp::Remove { packages: v(&["vlc"]) }));
    }

    #[test]
    fn what_the_core_refuses_has_our_words() {
        use andalus_core::job::removal_ok;
        let needed = removal_ok(Err(":: removing x breaks dependency 'x' required by showtime"), None, None).unwrap_err();
        assert!(stays(&needed.to_string()).contains("showtime") && !stays(&needed.to_string()).contains("refused"));
        let system = removal_ok(Ok("x\nsystemd\n"), None, None).unwrap_err();
        assert!(stays(&system.to_string()).contains("systemd") && !stays(&system.to_string()).contains("refused"));
        assert!(can_go(&engine::bare(&["kate"]), "kate") && !can_go(&engine::bare(&[]), "kate"));
    }

    #[test]
    fn several_wait_and_go_in_one_run() {
        let ctx = engine::bare(&["vlc", "konsole"]);
        let mut w = crate::studio::Waiting::default();
        w.out.insert("vlc.desktop".into(), ("VLC".into(), v(&["vlc"])));
        w.out.insert("org.x.desktop".into(), ("X".into(), v(&["x-not-here"])));
        assert!(w.only_out() && w.len() == 2);
        assert_eq!(w.profile(&ctx).0.remove, v(&["x-not-here", "vlc"]));
        // what is gone waits no longer
        w.carried_out(&ctx);
        assert_eq!(w.out.keys().collect::<Vec<_>>(), ["vlc.desktop"]);
        w.apps.insert("gimp".into());
        assert!(!w.only_out());
        w.drop();
        assert_eq!(w.len(), 0);
        // a page of the web and a Flatpak of this account go at once, on their own
        assert_eq!(together(&Remove::WebApp("a".into())), None);
        assert_eq!(together(&Remove::WithSet { packages: v(&["a"]), sets: v(&["b"]) }), Some(v(&["a", "b"])));
    }

    #[test]
    fn a_long_list_is_cut_and_programs_are_all_named() {
        let l = v(&["a", "b", "c", "d", "e", "f", "g"]);
        assert!(!names(&l, NAMES).contains("f") && names(&l, usize::MAX).contains('g'));
    }
}
