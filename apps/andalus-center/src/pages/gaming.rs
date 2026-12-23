//! 5. Gaming (optional): the Andalus choice, the Gamer preset, the gaming tweaks, the
//!    recommended Steam launch option and the way to Game launch options.
use super::tweakrow::{self, RowMode};
use crate::choices::{Choices, Section};
use crate::engine::Ctx;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::rc::Rc;

/// What runs after a gaming tweak switch changed (set once the Andalus card exists).
type AfterTweak = Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>>;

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
        // app names: always the UI face (a one-word name in the mono face looked like a package)
        into.append(&widgets::chips(&missing, "names"));
    }
}

/// "Good to know": the recommended launch line (only the tools this PC has), the way to Game
/// launch options, anti-cheat.
fn tips(st: &Rc<Studio>, body: &gtk::Box) {
    let tips = widgets::group(tr("game.tips"), "");
    let line = super::launch::recommended(&super::launch::tools_here());
    if line != "%command%" {
        let r = widgets::action_row(tr("game.launch"), tr("launch.how"));
        let copy = gtk::Button::from_icon_name("studio-edit-copy-symbolic");
        copy.add_css_class("flat");
        copy.set_valign(gtk::Align::Center);
        copy.set_tooltip_text(Some(tr("common.copy")));
        copy.update_property(&[gtk::accessible::Property::Label(tr("common.copy"))]);
        let (w, l2) = (Rc::downgrade(st), line.clone());
        copy.connect_clicked(move |b| {
            b.clipboard().set_text(&l2);
            if let Some(st) = w.upgrade() {
                st.toast(tr("common.copied"));
            }
        });
        r.add_suffix(&copy);
        tips.add(&r);
        // the line itself: monospace, left-to-right in Arabic too, selectable
        let cmd = label(&line, &["mono", "chip"]);
        cmd.set_selectable(true);
        cmd.set_wrap(true);
        cmd.set_wrap_mode(gtk::pango::WrapMode::Char);
        cmd.set_direction(gtk::TextDirection::Ltr);
        cmd.set_halign(if crate::i18n::is_arabic() { gtk::Align::End } else { gtk::Align::Start });
        cmd.set_margin_top(10);
        cmd.set_margin_bottom(10);
        cmd.set_margin_start(14);
        cmd.set_margin_end(14);
        let cr = gtk::ListBoxRow::new();
        cr.set_activatable(false);
        cr.set_child(Some(&cmd));
        tips.add(&cr);
    }
    // more lines (HDR, frame limit), the overlay's keys: pages/launch.rs
    let lo = widgets::action_row(tr("page.launch"), tr("launch.more"));
    lo.add_prefix(&widgets::sym("studio-utilities-terminal-symbolic"));
    let lb = widgets::row_button(tr("launch.open"));
    let w = Rc::downgrade(st);
    lb.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("launch");
        }
    });
    lo.add_suffix(&lb);
    lo.set_activatable_widget(Some(&lb));
    tips.add(&lo);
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
    body.append(&crate::column::Cols::of(&tips));
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("game.title"), tr("game.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let card_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.append(&card_slot);
        let g = widgets::group(tr("game.preset"), "");
        let desc = ctx.cat.preset("gamer").map(|p| p.description_in(crate::i18n::lang()).to_string()).unwrap_or_default();
        let r = widgets::switch_row(tr("game.switch"), &desc, st.ch.borrow().presets.contains("gamer"));
        g.add(&r);
        let cols = crate::column::Cols::new();
        cols.append(&g);
        body.append(&cols);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
        list.add_css_class("card");
        list.add_css_class("inset");
        adds(st, ctx, &list);
        cols.append(&list);

        let tws = ctx.gaming_tweaks();
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // a single setting switched by hand: the Andalus card follows (set once the card exists)
        let after_tweak: AfterTweak = Rc::new(std::cell::RefCell::new(None));
        let fill = {
            let (w, c, h, at) = (Rc::downgrade(st), ctx.clone(), holder.clone(), after_tweak.clone());
            move || {
                let Some(st) = w.upgrade() else { return };
                widgets::clear(&h);
                let at = at.clone();
                let cb: Rc<dyn Fn()> = Rc::new(move || {
                    let f = at.borrow().clone();
                    if let Some(f) = f {
                        f();
                    }
                });
                h.append(&crate::column::split(&tweakrow::list(&st, &c, &c.gaming_tweaks(), RowMode::Choose, cb)));
            }
        };
        if !tws.is_empty() {
            let g = widgets::group(tr("game.tweaks"), tr("game.tweaks_d"));
            fill();
            g.add(&holder);
            body.append(&g);
        }
        let fill = Rc::new(fill);
        // the Andalus choice: the reference PC's gaming apps and settings
        let syncing = Rc::new(std::cell::Cell::new(false));
        let card = {
            let (w, c, l2, f, r2, sy) = (Rc::downgrade(st), ctx.clone(), list.clone(), fill.clone(), r.clone(), syncing.clone());
            super::andalus::card(
                st,
                ctx,
                Section::Gaming,
                Rc::new(move || {
                    let Some(st) = w.upgrade() else { return };
                    sy.set(true);
                    r2.set_active(st.ch.borrow().presets.contains("gamer"));
                    sy.set(false);
                    adds(&st, &c, &l2);
                    f();
                }),
            )
        };
        card_slot.append(&card.widget);
        card_slot.set_margin_bottom(8);
        let c3 = Rc::downgrade(&card);
        *after_tweak.borrow_mut() = Some(Rc::new(move || {
            if let Some(c) = c3.upgrade() {
                c.sync();
            }
        }));
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        let l2 = list.clone();
        let (f2, cd) = (fill.clone(), Rc::downgrade(&card));
        r.connect_active_notify(move |r| {
            if syncing.get() {
                return;
            }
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
                f2();
                if let Some(cd) = cd.upgrade() {
                    cd.sync();
                }
            }
        });
        if ctx.cat.preset("gamer").is_none() {
            r.set_sensitive(false);
        }
        st.keep(card);

        tips(st, body);
    });
    sc.upcast()
}
