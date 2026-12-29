//! "What should be easier?": a few settings good for anybody, each off until it is turned on; the
//! drivers first when some are missing.
use super::column;
use crate::choices;
use crate::engine::{Ctx, TState};
use crate::i18n::{lang, tr, trf};
use crate::pages::home::room;
use crate::studio::Studio;
use crate::widgets::label;
use adw::prelude::*;
use std::rc::Rc;

/// The settings to offer here, and the names of those that are so already.
fn offered(st: &Studio, ctx: &Ctx) -> (Vec<String>, Vec<String>) {
    let q = st.questions();
    let w = st.setup_slot().borrow();
    let drivers = ctx.driver_tweak().filter(|d| matches!(ctx.state(&d.id), TState::Needed(_))).map(|d| d.id.clone());
    let new = q.settings.iter().filter(|s| choices::possible(&w, ctx, s)).cloned();
    let so = q.settings.iter().filter(|s| ctx.state(s) == TState::Applied).filter_map(|s| ctx.tweak(s)).map(|t| t.name_in(lang()).to_string());
    (drivers.into_iter().chain(new).collect(), so.collect())
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let c = column();
    c.add_css_class("tour");
    c.append(&crate::pages::title(tr("tc.ask"), tr("tc.ask_d")));
    st.fill_when_ready(&c, |st, ctx, c| {
        let (new, so) = offered(st, ctx);
        let r = room();
        r.add_css_class("comfort");
        let mut all: Vec<gtk::CheckButton> = vec![];
        for id in &new {
            let Some(t) = ctx.tweak(id) else { continue };
            let drv = Ctx::is_driver(t);
            let (name, say) = if drv { (tr("tc.drivers").to_string(), tr("pre.drivers_d").to_string()) } else { (t.name_in(lang()), crate::visual::short(t)) };
            let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            h.add_css_class("opt");
            let pic = crate::changes::tweak_picture(ctx, id).sized(5.2, 3.25);
            pic.set_valign(gtk::Align::Center);
            h.append(&pic);
            let v = column();
            v.set_hexpand(true);
            v.set_valign(gtk::Align::Center);
            v.add_css_class("opt-words");
            v.append(&label(&name, &["opt-name"]));
            v.append(&label(&say, &["opt-what"]));
            h.append(&v);
            // (a box, not a switch: nothing happens before the review)
            let s = gtk::CheckButton::builder().valign(gtk::Align::Center).active(st.tour().settings.contains(id)).build();
            s.add_css_class("k-tick");
            s.update_property(&[gtk::accessible::Property::Label(&name), gtk::accessible::Property::Description(&say)]);
            // (the whole row is the box's)
            let g = gtk::GestureClick::new();
            let s2 = s.downgrade();
            g.connect_released(move |_, _, _, _| {
                if let Some(s) = s2.upgrade() {
                    s.set_active(!s.is_active());
                }
            });
            h.add_controller(g);
            let (w, id) = (Rc::downgrade(st), id.clone());
            s.connect_active_notify(move |s| {
                if let Some(st) = w.upgrade() {
                    st.answer(|t| t.set_setting(&id, s.is_active()));
                }
            });
            h.append(&s);
            r.append(&h);
            all.push(s);
        }
        if all.is_empty() {
            r.append(&label(tr("tc.nothing"), &["know-t"]));
        } else if all.len() > 1 {
            let b = gtk::Button::with_label(tr("tc.all"));
            b.add_css_class("flat");
            b.add_css_class("more-link");
            b.set_halign(gtk::Align::End);
            b.connect_clicked(move |_| all.iter().for_each(|s| s.set_active(true)));
            r.append(&b);
        }
        c.append(&r);
        if !so.is_empty() && !new.is_empty() {
            c.append(&label(&trf("tc.so", &[&so.join(if crate::i18n::is_arabic() { "، " } else { ", " })]), &["know-d", "so-already"]));
        }
    });
    crate::pages::scrolls(&c)
}
