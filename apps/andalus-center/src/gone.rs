//! Removing one program with one small question instead of the review: what goes, what goes along,
//! how much room it gives. pacman is asked first (it only looks); then the run is the usual one.
use crate::engine::{self, Ctx};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::studio::{Pending, Studio};
use crate::widgets::ltr;
use adw::prelude::*;
use andalus_core::goes::{self, Goes, Stays};
use andalus_core::plan::Plan;
use andalus_core::profile::Profile;
use std::rc::Rc;

/// So many names are said; the rest is a number.
const NAMES: usize = 5;

/// Can it be removed here? (A Flatpak or a web app has its own place.)
pub fn can_go(ctx: &Ctx, id: &str) -> bool {
    matches!(ctx.installed.get(id), Some(&"repo" | &"aur"))
}

/// Ask about removing the catalog app `id`; yes starts it (one password, the usual run and page).
pub fn ask(st: &Rc<Studio>, id: &str) {
    if st.running.get() {
        return st.toast(tr("toast.busy"));
    }
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let Some(app) = ctx.cat.app(id).filter(|_| can_go(&ctx, id)) else { return };
    let (name, packages) = (crate::i18n::app_name(app), here(&ctx, id));
    let st = st.clone();
    let page = st.page.borrow().clone();
    st.clone().spawn(async move {
        let p = packages.clone();
        let g = engine::bg(move || goes::look(&p)).await;
        // (asked for on a page that was left meanwhile)
        if *st.page.borrow() != page || st.running.get() {
            return;
        }
        let g = match g {
            Ok(g) => g,
            Err(why) => return cannot(&st, &name, &stays(&why)),
        };
        let mut said = said(&g);
        said.push(tr("rev.confirm_pw").into());
        let d = adw::AlertDialog::new(Some(&trf("un.gone_t", &[&name])), Some(&said.join("\n\n")));
        d.add_response("cancel", tr("common.cancel"));
        d.add_response("remove", tr("sh.remove"));
        d.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        d.set_default_response(Some("cancel"));
        d.set_close_response("cancel");
        let w = Rc::downgrade(&st);
        d.connect_response(Some("remove"), move |_, _| {
            if let Some(st) = w.upgrade() {
                go(&st, &name, &g.packages);
            }
        });
        d.present(Some(&st.host));
    });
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

fn said(g: &Goes) -> Vec<String> {
    let mut v = vec![];
    if g.size > 0 {
        v.push(trf("un.gone_size", &[&crate::pages::updates::amount(g.size)]));
    }
    if !g.along.is_empty() {
        v.push(trf("un.gone_along", &[&names(&g.along)]));
    }
    v.push(tr("un.gone_yours").into());
    v
}

fn stays(why: &Stays) -> String {
    match why {
        Stays::NotHere => tr("un.gone_nothere").into(),
        Stays::Needed(by) => trf("un.gone_needed", &[&names(by)]),
        Stays::System(p) => trf("un.gone_system", &[&ltr(p)]),
        Stays::Other(e) => ltr(e),
    }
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

fn go(st: &Rc<Studio>, name: &str, packages: &[String]) {
    let Some(ctx) = st.ctx.borrow().clone().filter(|_| !st.running.get()) else { return st.toast(tr("toast.busy")) };
    let profile = Profile { name: "Apps".into(), remove: packages.to_vec(), ..Default::default() };
    let title = trf("un.gone_title", &[&name]);
    let (st, name, packages) = (st.clone(), name.to_string(), packages.to_vec());
    st.clone().spawn(async move {
        let plan = match engine::plan(&ctx, profile.clone()).await {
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
        st.pending.replace(Some(Pending::Profile { profile, setup: false, title, next: None }));
        st.plan.replace(Some(plan));
        st.apply.replace(None);
        st.go("apply");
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
        let g = Goes { packages: v(&["a"]), along: v(&["b", "c", "d", "e", "f", "g"]), size: 24_000_000 };
        let t = said(&g).join("\n");
        assert!(t.contains("24") && t.contains('b') && t.contains('2') && !t.contains(", f"), "{t}");
        assert_eq!(said(&Goes { packages: v(&["a"]), ..Default::default() }).len(), 1);
        assert!(can_go(&engine::bare(&["kate"]), "kate") && !can_go(&engine::bare(&[]), "kate"));
    }
}
