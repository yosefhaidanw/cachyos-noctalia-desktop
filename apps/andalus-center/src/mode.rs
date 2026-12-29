//! The power mode as one widget for every page that has it (Home, Speed): quiet, balanced or
//! performance side by side, and one sentence that says what the chosen one means, or who holds it.
//! It works at once and is no entry in the history: the service keeps the choice, the desktop's
//! battery menu shows the same. Hidden while there is nothing to choose from.
use crate::i18n::tr;
use crate::power::{Hold, Power, MODES};
use crate::studio::Studio;
use crate::widgets::label;
use adw::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The sentence under it.
fn says(p: &Power) -> String {
    let now = match (p.hold(), p.active().as_str()) {
        (Some(Hold::Game), _) => tr("mode.by_game"),
        (Some(Hold::App), _) => tr("mode.by_app"),
        (_, "power-saver") => tr("mode.quiet_d"),
        (_, "performance") if p.on_battery() => tr("mode.fast_battery"),
        (_, "performance") => tr("mode.fast_d"),
        _ => tr("mode.balanced_d"),
    };
    // (a program that holds it says enough)
    match p.next().filter(|_| p.hold().is_none()) {
        Some(_) => format!("{now}. {}", tr(if p.on_battery() { "mode.plug" } else { "mode.unplug" })),
        None => now.to_string(),
    }
}

/// Ask for a mode by the service's name ("performance"): for a button elsewhere.
pub fn set(st: &Rc<Studio>, mode: &str) {
    if let Some((id, _)) = MODES.iter().find(|m| m.0 == mode) {
        st.power.clone().set(st, id);
    }
}

/// The same with its heading, as a room of a page.
pub fn room(st: &Rc<Studio>) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.add_css_class("room");
    let h = label(tr("mode.title"), &["room-h"]);
    h.set_accessible_role(gtk::AccessibleRole::Heading);
    r.append(&h);
    let w = widget(st);
    r.append(&w);
    w.bind_property("visible", &r, "visible").sync_create().build();
    r
}

/// The switch and its sentence, for a room the page makes itself.
pub fn widget(st: &Rc<Studio>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("mode");
    let g = adw::ToggleGroup::builder().homogeneous(true).can_shrink(false).build();
    g.add_css_class("mode-seg");
    g.update_property(&[gtk::accessible::Property::Label(tr("mode.title"))]);
    b.append(&g);
    let line = label("", &["mode-says"]);
    b.append(&line);
    let shown: RefCell<Vec<&'static str>> = RefCell::default();
    // set by us, not by a press
    let quiet = Rc::new(Cell::new(false));
    let (w, q) = (Rc::downgrade(st), quiet.clone());
    g.connect_active_name_notify(move |g| {
        let (false, Some(st), Some(n)) = (q.get(), w.upgrade(), g.active_name()) else { return };
        set(&st, &n);
    });
    let (wb, wg, wl) = (b.downgrade(), g.downgrade(), line.downgrade());
    st.power.watch(move |p| {
        let (Some(b), Some(g), Some(l)) = (wb.upgrade(), wg.upgrade(), wl.upgrade()) else { return false };
        let have: Vec<&'static str> = MODES.iter().map(|m| m.0).filter(|m| p.offers(m)).collect();
        quiet.set(true);
        if *shown.borrow() != have {
            g.remove_all();
            for (id, key) in MODES.iter().filter(|m| have.contains(&m.0)) {
                g.add(adw::Toggle::builder().name(*id).label(tr(key)).build());
            }
            shown.replace(have.clone());
        }
        // (a mode the service has and we do not know: none is lit)
        if have.contains(&p.active().as_str()) {
            g.set_active_name(Some(&p.active()));
        } else {
            g.set_active(gtk::INVALID_LIST_POSITION);
        }
        quiet.set(false);
        let says = says(p);
        l.set_text(&says);
        g.update_property(&[gtk::accessible::Property::Description(&says)]);
        b.set_visible(have.len() > 1);
        true
    });
    b
}
