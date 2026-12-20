//! The "Andalus" choice at the top of the Apps, Gaming, System and Desktop pages: one switch that
//! sets that part up exactly like the Andalus reference PC (choices.rs `andalus_items`).
//!
//! ```ignore
//! let card = super::andalus::card(st, ctx, Section::System, Rc::new(|| { /* refresh the page */ }));
//! body.append(&card.widget);
//! // after another control changed the choices:
//! card.sync();
//! ```
use crate::choices::{Choices, Section};
use crate::engine::Ctx;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::cell::Cell;
use std::rc::{Rc, Weak};

pub struct Card {
    pub widget: gtk::Box,
    sw: gtk::Switch,
    syncing: Rc<Cell<bool>>,
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    section: Section,
}

impl Card {
    /// Show the current state again (another control changed the choices).
    pub fn sync(&self) {
        let Some(st) = self.st.upgrade() else { return };
        let on = st.ch.borrow().andalus_on(&self.ctx, self.section);
        self.syncing.set(true);
        self.sw.set_active(on);
        self.syncing.set(false);
    }
}

fn describe(ctx: &Ctx, s: Section) -> String {
    let it = Choices::andalus_items(ctx, s);
    match s {
        Section::Apps => trf("andalus.apps_d", &[&it.apps.len().saturating_sub(1)]),
        Section::Gaming => trf("andalus.gaming_d", &[&it.apps.len(), &it.tweaks.len()]),
        Section::System => trf("andalus.system_d", &[&it.tweaks.len()]),
        Section::Desktop => trf("andalus.desktop_d", &[&it.tweaks.len()]),
    }
}

/// The card; `on_change` runs after its switch changed the choices.
pub fn card(st: &Rc<Studio>, ctx: &Rc<Ctx>, section: Section, on_change: Rc<dyn Fn()>) -> Rc<Card> {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    b.add_css_class("card");
    b.add_css_class("inset");
    b.append(&super::welcome::logo(40));
    let tx = gtk::Box::new(gtk::Orientation::Vertical, 4);
    tx.set_hexpand(true);
    tx.set_valign(gtk::Align::Center);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    top.append(&label(tr("andalus.title"), &["heading"]));
    top.append(&widgets::badge(tr("andalus.badge"), ""));
    tx.append(&top);
    tx.append(&label(&describe(ctx, section), &["callout-text"]));
    b.append(&tx);
    let sw = gtk::Switch::new();
    sw.set_valign(gtk::Align::Center);
    sw.update_property(&[gtk::accessible::Property::Label(tr("andalus.title"))]);
    b.append(&sw);
    let card = Rc::new(Card { widget: b, sw: sw.clone(), syncing: Rc::new(Cell::new(false)), st: Rc::downgrade(st), ctx: ctx.clone(), section });
    card.sync();
    let w = Rc::downgrade(&card);
    sw.connect_active_notify(move |s| {
        let Some(c) = w.upgrade() else { return };
        if c.syncing.get() {
            return;
        }
        if let Some(st) = c.st.upgrade() {
            st.ch.borrow_mut().set_andalus(&c.ctx, c.section, s.is_active());
            on_change();
            // what is already done here cannot be switched off: show what the choice now is
            c.sync();
        }
    });
    // the whole card toggles the switch
    let click = gtk::GestureClick::new();
    let s2 = sw.clone();
    click.connect_released(move |g, _, x, y| {
        // a click on the switch itself is the switch's own
        if let Some(w) = g.widget() {
            if w.pick(x, y, gtk::PickFlags::DEFAULT).is_some_and(|p| p == s2 || p.is_ancestor(&s2)) {
                return;
            }
        }
        s2.set_active(!s2.is_active());
    });
    card.widget.add_controller(click);
    card
}
