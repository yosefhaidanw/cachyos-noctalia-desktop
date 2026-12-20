//! 5. Gaming (optional): the Gamer preset and the gaming tweaks.
use super::tweakrow::{self, RowMode};
use crate::choices::Choices;
use crate::engine::Ctx;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::rc::Rc;

fn adds(st: &Rc<Studio>, ctx: &Ctx, into: &gtk::Box) {
    widgets::clear(into);
    let gamer = Choices::preset_apps(ctx, "gamer");
    let base = Choices::preset_apps(ctx, "essentials");
    let extra: Vec<&String> = gamer.iter().filter(|a| !base.contains(*a)).collect();
    let missing: Vec<String> = extra.iter().filter(|a| !ctx.installed.contains_key(a.as_str())).filter_map(|a| ctx.cat.app(a)).map(crate::i18n::app_name).collect();
    let present = extra.len() - missing.len();
    let on = st.ch.borrow().presets.contains("gamer");
    let head = if on { trf("game.adds_on", &[&missing.len(), &present]) } else { trf("game.adds_off", &[&extra.len(), &missing.len()]) };
    into.append(&label(&head, &["callout-text"]));
    if !missing.is_empty() {
        into.append(&widgets::chips(&missing, if on { "add" } else { "" }));
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("game.title"), tr("game.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let g = widgets::group(tr("game.preset"), "");
        let desc = ctx.cat.preset("gamer").map(|p| p.description_in(crate::i18n::lang()).to_string()).unwrap_or_default();
        let r = widgets::switch_row(tr("game.switch"), &desc, st.ch.borrow().presets.contains("gamer"));
        g.add(&r);
        body.append(&g);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
        list.add_css_class("card");
        list.add_css_class("inset");
        adds(st, ctx, &list);
        body.append(&list);

        let tws = ctx.gaming_tweaks();
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let fill = {
            let (w, c, h) = (Rc::downgrade(st), ctx.clone(), holder.clone());
            move || {
                let Some(st) = w.upgrade() else { return };
                widgets::clear(&h);
                h.append(&tweakrow::list(&st, &c, &c.gaming_tweaks(), RowMode::Choose, Rc::new(|| {})));
            }
        };
        if !tws.is_empty() {
            let g = widgets::group(tr("game.tweaks"), tr("game.tweaks_d"));
            fill();
            g.add(&holder);
            body.append(&g);
        }
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        let l2 = list.clone();
        r.connect_active_notify(move |r| {
            if let Some(st) = w.upgrade() {
                let on = r.is_active();
                st.ch.borrow_mut().set_preset(&c, "gamer", on);
                // the gaming tweaks follow the preset (each can still be switched on its own)
                for t in c.gaming_tweaks() {
                    if c.state(&t.id) != crate::engine::TState::Applied {
                        st.ch.borrow_mut().set_tweak(&t.id, on);
                    }
                }
                adds(&st, &c, &l2);
                fill();
            }
        });
        if ctx.cat.preset("gamer").is_none() {
            r.set_sensitive(false);
        }

        let tips = widgets::group(tr("game.tips"), "");
        let r = widgets::action_row(tr("game.launch"), tr("game.launch_d"));
        let cmd = "game-performance mangohud %command%";
        let l = gtk::Label::new(Some(cmd));
        l.add_css_class("chip");
        l.set_selectable(true);
        l.set_valign(gtk::Align::Center);
        r.add_suffix(&l);
        let copy = gtk::Button::from_icon_name("studio-edit-copy-symbolic");
        copy.add_css_class("flat");
        copy.set_valign(gtk::Align::Center);
        copy.set_tooltip_text(Some(tr("common.copy")));
        let w = Rc::downgrade(st);
        copy.connect_clicked(move |b| {
            b.clipboard().set_text(cmd);
            if let Some(st) = w.upgrade() {
                st.toast(tr("common.copied"));
            }
        });
        r.add_suffix(&copy);
        tips.add(&r);
        let r2 = widgets::action_row(tr("game.eac"), tr("game.eac_d"));
        tips.add(&r2);
        // Fortnite / Easy Anti-Cheat: the step-by-step guide (pages/eac.rs)
        let fn_row = widgets::action_row(tr("eac.link"), tr("eac.link_d"));
        fn_row.add_prefix(&widgets::sym("studio-input-gaming-symbolic"));
        let fb = widgets::row_button(tr("eac.link_btn"));
        let w = Rc::downgrade(st);
        fb.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go("eac");
            }
        });
        fn_row.add_suffix(&fb);
        fn_row.set_activatable_widget(Some(&fb));
        tips.add(&fn_row);
        body.append(&tips);
    });
    sc.upcast()
}
