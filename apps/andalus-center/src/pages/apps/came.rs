//! "I installed it, now what?": on the page after an installation, a row for each app that came. One
//! with a window can be opened there; one that needs a step first says which; one without a window
//! says why there is nothing to open. What it has is looked for on the PC, not declared.
use super::{about, open_program, pic, title};
use crate::engine;
use crate::i18n::{lang, tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use adw::prelude::*;
use andalus_core::catalog::App;
use andalus_core::firststep;
use andalus_core::installed::{self, Group};
use andalus_core::system::System;
use std::rc::Rc;

/// So many are shown; the rest is folded.
const FEW: usize = 5;

/// What there is to do first: a step, then a window; what works by itself stands last.
fn order(step: bool, window: bool) -> u8 {
    if step { 0 } else if window { 1 } else { 2 }
}

/// The apps that came just now (ids of the catalogue).
pub fn section(st: &Rc<Studio>, apps: &[String]) -> Option<gtk::Box> {
    let ctx = st.ctx.borrow().clone()?;
    let mine: Vec<App> = apps.iter().filter_map(|id| ctx.cat.app(id).cloned()).collect();
    if mine.is_empty() {
        return None;
    }
    // (one app needs no heading: its row says it)
    let one = mine.len() == 1;
    let g = group(&if one { String::new() } else { trn("a7.came_n", mine.len(), &[]) }, "");
    g.root.add_css_class("ap-came");
    let (root, cat) = (g.root.clone(), ctx.cat.clone());
    let wait = loading(mine.len().min(FEW));
    g.add_free(&wait);
    let st2 = st.clone();
    st.spawn(async move {
        // (what the app knew of this PC is from before the installation)
        let l = lang();
        let menu: Vec<(String, String)> = engine::bg(move || {
            let sys = System::probe();
            installed::list(&installed::Places::now(), &sys, &cat, l).into_iter().filter(|p| p.group == Group::App).filter_map(|p| Some((p.catalog?, p.id))).collect()
        })
        .await;
        if wait.root().is_none() {
            return;
        }
        g.clear();
        let mut all: Vec<(App, Option<firststep::First>, Option<String>)> = mine
            .into_iter()
            .map(|a| {
                let window = menu.iter().find(|m| m.0 == a.id).map(|m| m.1.clone());
                (firststep::of(&a.id), window, a)
            })
            .map(|(f, w, a)| (a, f, w))
            .collect();
        all.sort_by_key(|(_, f, w)| order(f.is_some(), w.is_some()));
        let more = (all.len() > FEW).then(|| g.fold(&trn("a7.came_more", all.len() - FEW, &[]), ""));
        for (i, (a, first, window)) in all.iter().enumerate() {
            let r = row(&st2, &ctx, a, first.as_ref(), window.as_deref());
            if one {
                r.set_name(&trf("a7.came_1", &[&title(a)]));
            }
            match &more {
                Some(m) if i >= FEW => m.add(&r),
                _ => g.add(&r),
            }
        }
    });
    Some(root)
}

fn row(st: &Rc<Studio>, ctx: &engine::Ctx, a: &App, first: Option<&firststep::First>, window: Option<&str>) -> Row {
    let name = title(a);
    let say = match (first, window) {
        (Some(f), _) => f.say.get(lang()).to_string(),
        (None, Some(_)) => tr("a7.came_menu").to_string(),
        // (a simulation installed nothing: there is nothing to look at)
        (None, None) if st.result.borrow().as_ref().is_some_and(|r| r.simulated) => super::what(a).to_string(),
        (None, None) => trf("a7.came_none", &[&about::no_window(a)]),
    };
    let r = Row::new(Sign::Pic(pic(ctx, a)), &name, &say);
    if let Some(d) = window {
        let b = small_button(tr("a7.open"));
        b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr("a7.open")))]);
        let (w, d) = (Rc::downgrade(st), d.to_string());
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                open_program(&st, &d);
            }
        });
        r.end_named(&b, None);
    } else if let Some(f) = first {
        let w = Rc::downgrade(st);
        about::step_into(st, &r, f, move || {
            if let Some(st) = w.upgrade() {
                st.apply.replace(None);
                st.pending.replace(None);
            }
        });
    }
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_needs_a_step_stands_first() {
        assert!(super::order(true, false) < super::order(false, true) && super::order(false, true) < super::order(false, false));
    }
}
