//! "What should your desktop look like?": as it is, the Andalus desktop, or a ready look. A press on
//! a small picture only shows it large; it is chosen with the button under that, or its plus.
use super::{column, halves};
use crate::desktop::Desk;
use crate::engine::{self, Ctx, Level};
use crate::i18n::{lang, tr};
use crate::lookdata::LookCtx;
use crate::pages::home::room;
use crate::pic::Pic;
use crate::shelf::{Card, Shelf};
use crate::studio::Studio;
use crate::tour::{self, DESKTOP};
use crate::widgets::{self, label};
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

struct Ui {
    ctx: Rc<Ctx>,
    lc: Rc<LookCtx>,
    /// "" as it is, the ready looks, and the Andalus desktop
    cards: RefCell<Vec<(String, Card)>>,
    seen: RefCell<String>,
    large: Pic,
    name: gtk::Label,
    say: gtk::Label,
    take: gtk::Button,
    /// the Andalus desktop without the package it needs
    lacks: gtk::Box,
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = column();
    holder.set_vexpand(true);
    let title = crate::pages::title(tr("tl.ask"), tr("tl.ask_d"));
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let spin = widgets::spinner_box(tr("common.looking"));
        holder.append(&spin);
        let (look, tweaks, sys) = (ctx.look.clone(), ctx.tweaks.clone(), ctx.sys.clone());
        let (st2, ctx, holder) = (st.clone(), ctx.clone(), holder.clone());
        st.spawn(async move {
            let lc = engine::bg(move || crate::lookdata::load(look, tweaks, sys)).await;
            holder.remove(&spin);
            match lc {
                Ok(lc) => show(&st2, &ctx, &holder, &title, Rc::new(lc)),
                // (one can go on: it stays as it is)
                Err(e) => {
                    holder.append(&title);
                    holder.append(&widgets::notice(Level::Warn, tr("err.load"), &e));
                }
            }
        });
    });
    holder.upcast()
}

/// The desktop with this look, over what is so now.
fn desk(ctx: &Ctx, lc: &LookCtx, id: &str) -> Desk {
    let from = if id == DESKTOP { "andalus" } else { id };
    let picks: std::collections::BTreeMap<String, String> = lc.look.picks(from).unwrap_or_default().iter().filter_map(|p| ctx.tweak(p)).filter_map(|t| t.choice.clone().map(|g| (g, t.id.clone()))).collect();
    let now = |g: &str| {
        let c = lc.currents.get(g)?;
        c.option.clone().or_else(|| if c.value.as_deref().is_none_or(str::is_empty) { lc.look.default_option(g, &ctx.tweaks).map(|t| t.id.clone()) } else { None })
    };
    let bar = |g: &str| (id == DESKTOP && g == "taskbar-style").then(|| "look-bar-glass-pill".to_string());
    let pick = |g: &str| picks.get(g).cloned().or_else(|| bar(g)).or_else(|| now(g));
    Desk::new(lc, |g| pick(g).and_then(|id| ctx.tweak(&id)), |g| lc.currents.get(g).and_then(|c| c.value.clone()).filter(|v| !v.is_empty() && pick(g).is_none()), "")
}

fn show(st: &Rc<Studio>, ctx: &Rc<Ctx>, holder: &gtk::Box, title: &gtk::Box, lc: Rc<LookCtx>) {
    let (left, r) = (column(), room());
    let ui = Rc::new(Ui {
        ctx: ctx.clone(),
        lc: lc.clone(),
        cards: RefCell::default(),
        seen: RefCell::new(st.take_at().unwrap_or_else(|| st.tour().look)),
        large: desk(ctx, &lc, "").pic(),
        name: label("", &["need-title", "facade-name"]),
        say: label("", &["facade-say"]),
        take: gtk::Button::new(),
        lacks: widgets::notice(Level::Warn, tr("desk.no_studio"), tr("desk.no_studio_d")),
    });
    ui.large.add_css_class("look-preview");
    ui.large.set_shape(1.6);
    ui.take.add_css_class("ledge");
    ui.take.add_css_class("facade-take");
    ui.take.set_halign(gtk::Align::Start);
    left.append(&ui.large);
    left.append(&ui.name);
    left.append(&ui.say);
    left.append(&ui.take);
    left.append(&ui.lacks);
    let shelf = Shelf::new(13.0, 8.5);
    shelf.set_gaps(0.8, 0.8);
    let mut all: Vec<(String, String)> = vec![(String::new(), tr("tl.keep").into()), (DESKTOP.into(), tr("tl.desk").into())];
    all.extend(lc.look.presets.iter().filter(|p| !p.picks.is_empty()).map(|p| (p.id.clone(), p.name_in(lang()).to_string())));
    for (id, name) in all {
        let face = gtk::Button::new();
        let card = Card::new(&face, &desk(ctx, &lc, &id).small_pic(), &name, None);
        card.no_signs();
        let (u, w, i) = (Rc::downgrade(&ui), Rc::downgrade(st), id.clone());
        face.connect_clicked(move |_| {
            if let (Some(u), Some(st)) = (u.upgrade(), w.upgrade()) {
                u.seen.replace(i.clone());
                sync(&u, &st);
            }
        });
        if !id.is_empty() {
            let (u, w, i) = (Rc::downgrade(&ui), Rc::downgrade(st), id.clone());
            card.with_add(&name).connect_clicked(move |_| {
                if let (Some(u), Some(st)) = (u.upgrade(), w.upgrade()) {
                    u.seen.replace(i.clone());
                    take(&u, &st);
                }
            });
        }
        shelf.put(&card);
        ui.cards.borrow_mut().push((id, card));
    }
    r.append(&shelf);
    let (u, w) = (Rc::downgrade(&ui), Rc::downgrade(st));
    ui.take.connect_clicked(move |_| {
        if let (Some(u), Some(st)) = (u.upgrade(), w.upgrade()) {
            take(&u, &st);
        }
    });
    sync(&ui, st);
    let page = halves(title, &left, &r);
    page.set_vexpand(true);
    holder.append(&page);
    st.keep(ui);
}

/// Choose what is seen, or take it back.
fn take(ui: &Ui, st: &Studio) {
    let id = ui.seen.borrow().clone();
    let id = if st.tour().look == id { String::new() } else { id };
    let brings = tour::look_brings(&ui.ctx, &id);
    st.answer(|t| t.set_look(&id, &brings));
    sync(ui, st);
}

fn sync(ui: &Ui, st: &Studio) {
    let (seen, chosen) = (ui.seen.borrow().clone(), st.tour().look);
    for (id, card) in ui.cards.borrow().iter() {
        // (as it is: chosen as long as nothing else is)
        card.stands(id.is_empty() && chosen.is_empty(), !id.is_empty() && chosen == *id, seen == *id);
    }
    ui.large.show(desk(&ui.ctx, &ui.lc, &seen).pic());
    let preset = ui.lc.look.preset(&seen);
    let (name, say) = match (seen.as_str(), preset) {
        (DESKTOP, _) => (tr("tl.desk"), tr("tl.desk_d")),
        (_, Some(p)) => (p.name_in(lang()), p.description_in(lang())),
        _ => (tr("tl.keep"), tr("tl.keep_d")),
    };
    ui.name.set_label(name);
    ui.say.set_label(say);
    let is = chosen == seen;
    ui.take.set_label(match (seen.is_empty(), is) {
        (true, true) => tr("tl.stays"),
        (true, false) => tr("tl.is_kept"),
        (false, true) => tr("tl.chosen"),
        (false, false) => tr("tl.choose"),
    });
    ui.take.set_sensitive(!(seen.is_empty() && is));
    if is && !seen.is_empty() { ui.take.add_css_class("on") } else { ui.take.remove_css_class("on") }
    ui.lacks.set_visible(seen == DESKTOP && !ui.ctx.studio);
}
