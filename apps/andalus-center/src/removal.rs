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
            Some(p) => ask(&st, p.clone(), all.clone(), Rc::new(|_| {})),
            None => {
                let name = ctx.cat.app(&id).map(crate::i18n::app_name).unwrap_or_default();
                cannot(&st, &name, tr("a7.why_unknown"));
            }
        }
    });
}

/// Ask about `p`, one of `all`.
pub fn ask(st: &Rc<Studio>, p: Program, all: Vec<Program>, after: After) {
    if st.running.get() {
        return st.toast(tr("toast.busy"));
    }
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let packages = match &p.remove {
        Remove::No(w) => return cannot(st, &p.name, &why(&ctx, w)),
        Remove::Packages(v) => v.clone(),
        Remove::WithSet { packages, sets } => packages.iter().chain(sets).cloned().collect(),
        Remove::Flatpak(_) | Remove::OwnFlatpak(_) | Remove::WebApp(_) => {
            let mut t = vec![];
            if let Some(n) = p.size {
                t.push(trf("un.gone_size", &[&amount(n)]));
            }
            t.push(tr(if matches!(p.remove, Remove::WebApp(_)) { "a7.web_stay" } else { "a7.stay" }).into());
            return question(st, &p.name, &t, tr("sh.remove"), {
                let p = p.clone();
                move |st| light(st, &p, after)
            });
        }
    };
    let (st, page) = (st.clone(), st.page.borrow().clone());
    st.clone().spawn(async move {
        let asked = packages.clone();
        let q = engine::bg(move || installed::question(&installed::Places::now(), &asked)).await;
        // (asked for on a page that was left meanwhile)
        if *st.page.borrow() != page || st.running.get() {
            return;
        }
        match q {
            Err(e) => cannot(&st, &p.name, &stays(&e)),
            Ok(q) => {
                let set = matches!(p.remove, Remove::WithSet { .. });
                let t = said(&ctx, &p, &q, &all);
                let name = p.name.clone();
                question(&st, &p.name, &t, tr(if set { "a7.set_do" } else { "sh.remove" }), move |st| start(st, &name, q.packages, Some(q.along)));
            }
        }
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

fn question(st: &Rc<Studio>, name: &str, text: &[String], verb: &str, yes: impl FnOnce(&Rc<Studio>) + 'static) {
    let d = adw::AlertDialog::new(Some(&trf("a7.ask", &[&name])), Some(&text.join("\n\n")));
    d.add_response("keep", tr("a7.keep"));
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
    let d = adw::AlertDialog::new(Some(&trf("a7.cannot", &[&name])), Some(why));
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
    let Some(ctx) = st.ctx.borrow().clone().filter(|_| !st.running.get()) else { return st.toast(tr("toast.busy")) };
    let profile = Profile { name: "Apps".into(), remove: goes.clone(), ..Default::default() };
    let title = trf("un.gone_title", &[&name]);
    let (st, name) = (st.clone(), name.to_string());
    st.clone().spawn(async move {
        let mut plan = match engine::plan(&ctx, profile.clone()).await {
            Ok(p) => p,
            Err(e) => return cannot(&st, &name, &ltr(&e)),
        };
        if st.running.get() {
            return st.toast(tr("toast.busy"));
        }
        // more than was asked about, or no helper to do it: then it is for the review to say
        if !only(&plan, &goes) || !(ctx.helper || st.fake.is_some()) {
            return st.review(profile, title);
        }
        plan.along = along;
        st.pending.replace(Some(Pending::Profile { profile, setup: false, title, next: None }));
        st.plan.replace(Some(plan));
        st.apply.replace(None);
        st.go("apply");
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
    fn a_long_list_is_cut_and_programs_are_all_named() {
        let l = v(&["a", "b", "c", "d", "e", "f", "g"]);
        assert!(!names(&l, NAMES).contains("f") && names(&l, usize::MAX).contains('g'));
    }
}
