//! 8. Desktop (optional): the Andalus desktop experience — whatever data/tweaks offers for it.
//!    The Andalus card chooses all of it (like the reference PC); each item can be switched on its
//!    own.
use super::tweakrow::{self, RowMode};
use crate::choices::Section;
use crate::i18n::tr;
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("desk.title"), tr("desk.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let tws = ctx.desktop_tweaks();
        // what it is: the Andalus Studio icon, a sentence, what it brings (neutral tags)
        let intro = gtk::Box::new(gtk::Orientation::Horizontal, 20);
        intro.add_css_class("card");
        intro.add_css_class("inset");
        intro.append(&super::welcome::svg_logo(include_bytes!(concat!(env!("OUT_DIR"), "/andalus-desktop-128.png")), include_bytes!("../../../andalus-desktop/data/andalus-desktop.svg"), "andalus-desktop", 64));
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
        // not in any repository: say so before anything is chosen, not when Apply fails
        if !ctx.studio {
            body.append(&widgets::notice(crate::engine::Level::Warn, tr("desk.no_studio"), tr("desk.no_studio_d")));
        }
        if tws.is_empty() {
            body.append(&label(tr("desk.none"), &["dim"]));
            return;
        }
        let items = widgets::group(tr("desk.items"), tr("desk.items_d"));
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        items.add(&holder);
        // the card refills the items; an item switched by hand moves the card (weak: no cycle)
        let card_w: Rc<std::cell::RefCell<std::rc::Weak<super::andalus::Card>>> = Rc::new(std::cell::RefCell::new(std::rc::Weak::new()));
        let fill = {
            let (w, ctx, holder, cw) = (Rc::downgrade(st), ctx.clone(), holder.clone(), card_w.clone());
            Rc::new(move || {
                let Some(st) = w.upgrade() else { return };
                widgets::clear(&holder);
                let cw = cw.clone();
                let on_change: Rc<dyn Fn()> = Rc::new(move || {
                    if let Some(c) = cw.borrow().upgrade() {
                        c.sync();
                    }
                });
                holder.append(&crate::column::split(&tweakrow::list(&st, &ctx, &ctx.desktop_tweaks(), RowMode::Choose, on_change)));
            })
        };
        let f2 = fill.clone();
        let card = super::andalus::card(st, ctx, Section::Desktop, Rc::new(move || f2()));
        *card_w.borrow_mut() = Rc::downgrade(&card);
        let g = widgets::group(tr("desk.choose"), "");
        g.add(&card.widget);
        body.append(&g);
        fill();
        body.append(&items);
        st.keep(card);
    });
    sc.upcast()
}
