//! 8. Desktop (optional): the Andalus desktop experience — whatever data/tweaks offers for it.
use super::tweakrow::{self, RowMode};
use crate::engine::TState;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("desk.title"), tr("desk.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let tws = ctx.desktop_tweaks();
        // what it is: the Andalus Desktop icon, a sentence, what it brings (neutral tags)
        let intro = gtk::Box::new(gtk::Orientation::Horizontal, 20);
        intro.add_css_class("card");
        intro.add_css_class("inset");
        intro.append(&super::welcome::svg_logo(include_bytes!("../../../andalus-desktop/data/andalus-desktop.svg"), "andalus-desktop", 64));
        let tx = gtk::Box::new(gtk::Orientation::Vertical, 6);
        tx.set_hexpand(true);
        tx.set_valign(gtk::Align::Center);
        tx.append(&label(tr("desk.hero"), &["heading"]));
        tx.append(&label(tr("desk.hero_d"), &["callout-text"]));
        let feats = adw::WrapBox::new();
        feats.set_child_spacing(6);
        feats.set_line_spacing(6);
        for k in [tr("desk.f1"), tr("desk.f2"), tr("desk.f3"), tr("desk.f4"), tr("desk.f5")] {
            feats.append(&widgets::badge(k, ""));
        }
        feats.set_margin_top(4);
        tx.append(&feats);
        intro.append(&tx);
        body.append(&intro);
        if tws.is_empty() {
            body.append(&label(tr("desk.none"), &["dim"]));
            return;
        }
        let open: Vec<String> = tws.iter().filter(|t| ctx.state(&t.id) != TState::Applied).map(|t| t.id.clone()).collect();
        let applied = tws.len() - open.len();
        // on = chosen, or included in a chosen bundle (the Andalus desktop experience)
        let chosen = |st: &Studio, ctx: &crate::engine::Ctx, id: &str| {
            let ch = st.ch.borrow();
            ch.tweaks.contains(id) || ctx.included_in(id).is_some_and(|b| ch.tweaks.contains(&b.id))
        };
        let all_on = !open.is_empty() && open.iter().all(|id| chosen(st, ctx, id));
        let g = widgets::group(tr("desk.choose"), "");
        let master = widgets::switch_row(tr("desk.switch"), &trf("desk.switch_d", &[&tws.len(), &applied]), all_on || open.is_empty());
        master.set_sensitive(!open.is_empty());
        g.add(&master);
        body.append(&g);
        let items = widgets::group(tr("desk.items"), tr("desk.items_d"));
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        items.add(&holder);
        body.append(&items);
        let syncing = Rc::new(Cell::new(false));
        let fill = {
            let st = Rc::downgrade(st);
            let ctx = ctx.clone();
            let holder = holder.clone();
            let master = master.clone();
            let syncing = syncing.clone();
            let open = open.clone();
            Rc::new(move || {
                let Some(st) = st.upgrade() else { return };
                widgets::clear(&holder);
                let tws = ctx.desktop_tweaks();
                let m = master.clone();
                let sy = syncing.clone();
                let o = open.clone();
                let w = Rc::downgrade(&st);
                let c = ctx.clone();
                let on_change: Rc<dyn Fn()> = Rc::new(move || {
                    let Some(st) = w.upgrade() else { return };
                    let all = o.iter().all(|id| chosen(&st, &c, id));
                    sy.set(true);
                    m.set_active(all);
                    sy.set(false);
                });
                holder.append(&tweakrow::list(&st, &ctx, &tws, RowMode::Choose, on_change));
            })
        };
        fill();
        let w = Rc::downgrade(st);
        let f2 = fill.clone();
        master.connect_active_notify(move |m| {
            if syncing.get() {
                return;
            }
            if let Some(st) = w.upgrade() {
                for id in &open {
                    st.ch.borrow_mut().set_tweak(id, m.is_active());
                }
                f2();
            }
        });
    });
    sc.upcast()
}
