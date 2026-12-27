//! "What do you do on this PC?": several answers, and beside them everything they bring, each with
//! a tick that can be taken away.
use super::{brand, column, halves};
use crate::engine::Ctx;
use crate::glyph::Glyph;
use crate::i18n::{app_name, lang, tr};
use crate::pages::home::{heading, room};
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::tour;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::tour::Use;
use std::rc::Rc;

/// The apps that are missing, and the settings that are not so yet.
fn brings(ctx: &Ctx, u: &Use) -> (Vec<String>, Vec<String>) {
    (u.apps.iter().filter(|a| !ctx.installed.contains_key(*a)).cloned().collect(), if u.games { tour::games(ctx) } else { vec![] })
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = column();
    holder.set_vexpand(true);
    let title = crate::pages::title(tr("tu.ask"), tr("tu.ask_d"));
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let (left, r) = (column(), room());
        let list = column();
        let shelf = Shelf::new(19.0, 13.0);
        shelf.set_gaps(0.9, 0.9);
        shelf.add_css_class("tour-answers");
        for u in &st.questions().uses {
            let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            h.append(&Glyph::new(&u.glyph, 26));
            let v = column();
            v.set_valign(gtk::Align::Center);
            v.set_hexpand(true);
            v.append(&label(u.name.get(lang()), &["need-title"]));
            v.append(&label(u.say.get(lang()), &["need-sub"]));
            h.append(&v);
            let sign = Glyph::new("check", 18);
            sign.add_css_class("pick-sign");
            h.append(&sign);
            let b = gtk::ToggleButton::builder().child(&h).active(st.tour().uses.contains(&u.id)).build();
            b.add_css_class("answer");
            b.update_property(&[gtk::accessible::Property::Label(u.name.get(lang())), gtk::accessible::Property::Description(u.say.get(lang()))]);
            let (w, c2, l2, u) = (Rc::downgrade(st), ctx.clone(), list.clone(), u.clone());
            b.connect_toggled(move |b| {
                let Some(st) = w.upgrade() else { return };
                let (mut all, more) = brings(&c2, &u);
                all.extend(more);
                st.answer(|t| t.set_use(&u.id, &all, b.is_active()));
                fill(&st, &c2, &l2);
            });
            shelf.put(&b);
        }
        left.append(&shelf);
        r.append(&heading(tr("tu.brings")));
        r.append(&list);
        fill(st, ctx, &list);
        let page = halves(&title, &left, &r);
        page.set_vexpand(true);
        holder.append(&page);
    });
    holder.upcast()
}

fn fill(st: &Rc<Studio>, ctx: &Rc<Ctx>, list: &gtk::Box) {
    widgets::clear(list);
    let t = st.tour();
    if t.uses.is_empty() {
        list.append(&label(tr("tu.empty"), &["know-d"]));
        return;
    }
    list.append(&label(tr("tu.out_d"), &["know-d"]));
    let row = |pic: Option<gtk::Widget>, id: &str, name: &str, say: &str| {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        h.add_css_class("bring");
        if let Some(p) = pic {
            h.append(&p);
        }
        let v = column();
        v.set_valign(gtk::Align::Center);
        v.append(&label(name, &["bring-name"]));
        if !say.is_empty() {
            v.append(&label(say, &["know-d"]));
        }
        h.append(&v);
        let c = gtk::CheckButton::builder().child(&h).active(!t.out.contains(id)).build();
        c.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(say)]);
        let (w, id) = (Rc::downgrade(st), id.to_string());
        c.connect_toggled(move |c| {
            if let Some(st) = w.upgrade() {
                st.answer(|t| t.set_out(&id, !c.is_active()));
            }
        });
        list.append(&c);
    };
    for u in st.questions().uses.iter().filter(|u| t.uses.contains(&u.id)) {
        let h = heading(u.name.get(lang()));
        h.add_css_class("bring-h");
        list.append(&h);
        let (apps, tweaks) = brings(ctx, u);
        if apps.is_empty() && tweaks.is_empty() {
            list.append(&label(tr("tu.all"), &["know-d"]));
        }
        for a in apps.iter().filter_map(|a| ctx.cat.app(a)) {
            row(Some(widgets::app_icon_soon(a, "", 28)), &a.id, &brand(&app_name(a)), a.description_in(lang()));
        }
        if !tweaks.is_empty() {
            list.append(&label(tr("tu.games"), &["bring-sub"]));
        }
        for t in tweaks.iter().filter_map(|t| ctx.tweak(t)) {
            row(None, &t.id, &t.name_in(lang()), &crate::visual::short(t));
        }
    }
}
