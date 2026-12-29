//! Removing one program with one small question instead of the review: what goes, what goes along,
//! how much room it gives. pacman is asked first (it only looks), and what was named is all that the
//! helper takes; then the run is the usual one. What is of this account alone goes without a password.
use crate::engine::{self, Ctx};
use crate::i18n::{is_arabic, lang, tr, trf, trn};
use crate::studio::{Pending, Studio};
use crate::widgets::ltr;
use adw::prelude::*;
use andalus_core::catalog::Catalog;
use andalus_core::installed::{self, Places, Question, Remove};
use andalus_core::plan::Plan;
use andalus_core::profile::Profile;
use andalus_core::system::System;
use std::rc::Rc;

/// So many names are said; the rest is a number.
const NAMES: usize = 5;

/// How the catalog app `id` goes from here, if it is here and can.
fn how(ctx: &Ctx, id: &str) -> Option<Remove> {
    let app = ctx.cat.app(id)?;
    let flat = &app.packages.flatpak;
    Some(match *ctx.installed.get(id)? {
        "repo" | "aur" => Remove::Packages(here(ctx, id)),
        "flatpak" if ctx.sys.flatpaks_own.contains(flat) => Remove::OwnFlatpak(flat.clone()),
        "flatpak" => Remove::Flatpak(flat.clone()),
        "webapp" => Remove::WebApp(id.into()),
        _ => return None,
    })
}

/// Can it be removed here?
pub fn can_go(ctx: &Ctx, id: &str) -> bool {
    how(ctx, id).is_some()
}

/// Ask about removing the catalog app `id`; yes starts it.
pub fn ask(st: &Rc<Studio>, id: &str) {
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let (Some(app), Some(how)) = (ctx.cat.app(id), how(&ctx, id)) else { return };
    ask_how(st, &crate::i18n::app_name(app), "", how);
}

/// Ask about removing a program of [`installed::list`]. `entry`: its id there (what else goes is
/// then said without it), or "".
pub fn ask_how(st: &Rc<Studio>, name: &str, entry: &str, how: Remove) {
    if st.running.get() {
        return st.toast(tr("toast.busy"));
    }
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let (st, name, entry) = (st.clone(), name.to_string(), entry.to_string());
    let page = st.page.borrow().clone();
    st.clone().spawn(async move {
        let (h, sys, cat) = (how.clone(), ctx.sys.clone(), ctx.cat.clone());
        let asked = engine::bg(move || look(&sys, &cat, &h, &entry)).await;
        // (asked for on a page that was left meanwhile)
        if *st.page.borrow() != page || st.running.get() {
            return;
        }
        let (q, also) = match asked {
            Ok(x) => x,
            Err(why) => return cannot(&st, &name, &stays(&why)),
        };
        let password = matches!(how, Remove::Packages(_) | Remove::WithSet { .. } | Remove::Flatpak(_));
        let mut said = said(&q, &also);
        if password {
            said.push(tr("rev.confirm_pw").into());
        }
        let d = adw::AlertDialog::new(Some(&trf("un.gone_t", &[&name])), Some(&said.join("\n\n")));
        d.add_response("cancel", tr("un.gone_keep"));
        d.add_response("remove", tr("sh.remove"));
        d.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        d.set_default_response(Some("cancel"));
        d.set_close_response("cancel");
        let w = Rc::downgrade(&st);
        d.connect_response(Some("remove"), move |_, _| {
            let Some(st) = w.upgrade() else { return };
            match &how {
                Remove::OwnFlatpak(_) | Remove::WebApp(_) => at_once(&st, &name, how.clone()),
                Remove::Flatpak(id) => go(&st, &name, std::slice::from_ref(id), None),
                _ => go(&st, &name, &q.packages, Some(q.along.clone())),
            }
        });
        d.present(Some(&st.host));
    });
}

/// What it would take, and the programs people know by name that would go too. (Not on the window's
/// thread.)
fn look(sys: &System, cat: &Catalog, how: &Remove, entry: &str) -> Result<(Question, Vec<String>), String> {
    let nothing = |p: Vec<String>| (Question { packages: p, along: vec![], frees: 0 }, vec![]);
    let packages = match how {
        Remove::Packages(p) => p.clone(),
        Remove::WithSet { packages, sets } => packages.iter().chain(sets).cloned().collect(),
        Remove::Flatpak(id) | Remove::OwnFlatpak(id) | Remove::WebApp(id) => return Ok(nothing(vec![id.clone()])),
        Remove::No(_) => return Err(String::new()),
    };
    let places = Places::now();
    let q = installed::question(&places, &packages)?;
    // (the names cost a look at every program: only where another one can be among them)
    let also = if entry.is_empty() && q.along.is_empty() { vec![] } else { q.programs(&installed::list(&places, sys, cat, lang()), entry) };
    Ok((q, also))
}

/// The packages of an app that are on this PC, by their real names.
fn here(ctx: &Ctx, id: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for real in ctx.cat.app(id).into_iter().flat_map(|a| a.packages.pacman.iter().chain(&a.packages.aur).chain(&a.packages.aur_fallback)).flat_map(|p| ctx.sys.satisfied_by(p)) {
        if !v.contains(&real) {
            v.push(real);
        }
    }
    v
}

fn names(v: &[String]) -> String {
    let (sep, mark) = if is_arabic() { ("، ", "\u{200f}") } else { (", ", "") };
    let few: Vec<String> = v.iter().take(if v.len() > NAMES { NAMES - 1 } else { NAMES }).map(|n| ltr(n)).collect();
    let rest = v.len() - few.len();
    let list = few.join(sep);
    if rest > 0 { format!("{mark}{list} {}", trn("dash6.more", rest, &[])) } else { format!("{mark}{list}") }
}

fn said(q: &Question, also: &[String]) -> Vec<String> {
    let mut v = vec![];
    if q.frees > 0 {
        v.push(trf("un.gone_size", &[&crate::pages::updates::amount(q.frees)]));
    }
    if !also.is_empty() {
        v.push(trf("un.gone_also", &[&names(also)]));
    }
    if !q.along.is_empty() {
        v.push(trf("un.gone_along", &[&names(&q.along)]));
    }
    v.push(tr("un.gone_yours").into());
    v
}

/// Why it stays, in our words where the core's are known ([`andalus_core::job::removal_ok`]).
fn stays(why: &str) -> String {
    if let Some(by) = why.strip_prefix("still needed by ").and_then(|w| w.strip_suffix(": refused")) {
        return trf("un.gone_needed", &[&names(&by.split(", ").map(String::from).collect::<Vec<_>>())]);
    }
    if let Some(p) = why.contains("protected package").then(|| why.split('\'').nth(1)).flatten() {
        return trf("un.gone_system", &[&ltr(p)]);
    }
    if why.contains("was not found") || why.contains("target not found") || why == "not a package" {
        return tr("un.gone_nothere").into();
    }
    ltr(why)
}

fn cannot(st: &Rc<Studio>, name: &str, why: &str) {
    let d = adw::AlertDialog::new(Some(&trf("un.gone_cannot", &[&name])), Some(why));
    d.add_response("close", tr("common.close"));
    d.set_close_response("close");
    d.present(Some(&st.host));
}

/// Is this plan the removal of these packages and nothing else?
fn only(p: &Plan, packages: &[String]) -> bool {
    let out: std::collections::BTreeSet<&String> = p.remove.iter().map(|r| &r.package).collect();
    let nothing_else = p.apps.is_empty() && p.pacman.is_empty() && p.aur.is_empty() && p.flatpak.is_empty() && p.webapps.is_empty() && p.defaults.is_empty() && p.tweaks.is_empty() && !p.drivers;
    nothing_else && out == packages.iter().collect()
}

fn go(st: &Rc<Studio>, name: &str, packages: &[String], along: Option<Vec<String>>) {
    let Some(ctx) = st.ctx.borrow().clone().filter(|_| !st.running.get()) else { return st.toast(tr("toast.busy")) };
    let profile = Profile { name: "Apps".into(), remove: packages.to_vec(), ..Default::default() };
    let title = trf("un.gone_title", &[&name]);
    let (st, name, packages) = (st.clone(), name.to_string(), packages.to_vec());
    st.clone().spawn(async move {
        let mut plan = match engine::plan(&ctx, profile.clone()).await {
            Ok(p) => p,
            Err(e) => return cannot(&st, &name, &ltr(&e)),
        };
        if st.running.get() {
            return st.toast(tr("toast.busy"));
        }
        // more than was asked about, or no helper to do it: then it is for the review to say
        if !only(&plan, &packages) || !(ctx.helper || st.fake.is_some()) {
            return st.review(profile, title);
        }
        plan.along = along;
        st.pending.replace(Some(Pending::Profile { profile, setup: false, title, next: None }));
        st.plan.replace(Some(plan));
        st.apply.replace(None);
        st.go("apply");
    });
}

/// What only this account has: no password, no page of its own, a message when it is gone.
fn at_once(st: &Rc<Studio>, name: &str, how: Remove) {
    let (st, name, open) = (st.clone(), name.to_string(), st.app.hold());
    st.clone().spawn(async move {
        let fake = st.fake;
        let r = engine::bg(move || match (&how, fake) {
            (_, Some(f)) => if f.fail { Err("simulated".to_string()) } else { Ok(None) },
            (Remove::OwnFlatpak(id), _) => installed::remove_own_flatpak(&Places::now(), id).map(|_| None),
            (Remove::WebApp(id), _) => {
                let run = andalus_core::apply::new_run_id();
                installed::remove_webapp(&run, id).map(|_| Some(run))
            }
            _ => Ok(None),
        })
        .await;
        match r {
            // (a web app's entry is in the history: it can come back)
            Ok(Some(run)) => st.toast_with(&trf("un.gone_done", &[&name]), tr("kb.undo"), move |st| crate::now::undo_run(st, &run, &[])),
            Ok(None) => st.toast(&trf("un.gone_done", &[&name])),
            Err(why) => return cannot(&st, &name, &ltr(&why)),
        }
        // the pages know it, too
        if let Ok(ctx) = engine::bg(engine::load).await {
            st.ctx.replace(Some(Rc::new(ctx)));
            st.known.now.replace(None);
            crate::now::ring(&st);
        }
        drop(open);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_what_was_asked_about_goes_without_the_review() {
        let ctx = engine::bare(&["vlc", "konsole"]);
        let plan = |p: Profile| andalus_core::plan::build(&p, &ctx.cat, &ctx.tweaks, &ctx.sys).unwrap();
        let p = plan(Profile { remove: v(&["vlc"]), ..Default::default() });
        assert!(only(&p, &v(&["vlc"])));
        assert!(!only(&p, &v(&["vlc", "konsole"])) && !only(&p, &[]));
        assert!(!only(&plan(Profile { remove: v(&["vlc", "konsole"]), ..Default::default() }), &v(&["vlc"])));
        assert!(!only(&plan(Profile { remove: v(&["vlc"]), apps: v(&["gimp"]), ..Default::default() }), &v(&["vlc"])));
    }

    #[test]
    fn the_question_names_what_goes_along() {
        let q = Question { packages: v(&["a"]), along: v(&["b", "c", "d", "e", "f", "g"]), frees: 24_000_000 };
        let t = said(&q, &v(&["Showtime"])).join("\n");
        assert!(t.contains("24") && t.contains('b') && t.contains('2') && t.contains("Showtime") && !t.contains(", f"), "{t}");
        assert_eq!(said(&Question { packages: v(&["a"]), along: vec![], frees: 0 }, &[]).len(), 1);
        assert!(can_go(&engine::bare(&["kate"]), "kate") && !can_go(&engine::bare(&[]), "kate"));
    }

    #[test]
    fn what_the_core_refuses_has_our_words() {
        use andalus_core::job::removal_ok;
        let needed = removal_ok(Err(":: removing x breaks dependency 'x' required by showtime"), None, None).unwrap_err();
        assert!(stays(&needed.to_string()).contains("showtime") && !stays(&needed.to_string()).contains("refused"));
        let system = removal_ok(Ok("x\nsystemd\n"), None, None).unwrap_err();
        assert!(stays(&system.to_string()).contains("systemd") && !stays(&system.to_string()).contains("refused"));
    }
}
