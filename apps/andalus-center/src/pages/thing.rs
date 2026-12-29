//! A part of a place that has no page of its own making (sound, Bluetooth, the network, the default
//! apps): what order.rs lists for it. Its settings, the doors to KDE's own pages, and its repairs,
//! the same cards the Fixes page has. And the map: every place with its parts, on one page.
use super::home::{heading, room};
use super::part::way;
use super::tweaks::Guests;
use crate::i18n::tr;
use crate::order::{self, Part};
use crate::shelf::{self, Shelf};
use crate::studio::Studio;
use crate::widgets::label;
use adw::prelude::*;
use std::rc::Rc;

/// The parts whose repairs are shown on their own page, not only linked.
pub fn repairs_here(p: &Part) -> bool {
    p.page == order::THING && matches!(p.id, "sound" | "bluetooth" | "printers")
}

/// The doors to KDE's pages, those that are there on this PC.
fn doors(st: &Rc<Studio>, p: &'static Part) -> gtk::Box {
    let b = room();
    b.add_css_class("ways");
    b.set_visible(false);
    b.append(&heading(tr("or.kde")));
    b.append(&label(tr("or.kde_d"), &["know-d"]));
    if p.kde.is_empty() {
        return b;
    }
    let (w, b2) = (Rc::downgrade(st), b.clone());
    st.spawn(async move {
        let here = crate::engine::bg(crate::kdepages::here).await;
        let Some(st) = w.upgrade() else { return };
        for (k, _) in here.into_iter().filter(|(k, _)| p.kde.contains(&k.id)) {
            b2.append(&way(&st, k.title(), "", "ext", move |st| crate::kdepages::open(st, k.id)));
            b2.set_visible(true);
        }
    });
    b
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let at = st.take_at().unwrap_or_default();
    let Some((_, p)) = order::find(order::THING, Some(&at), None) else { return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast() };
    // (those that have a page of their own; it takes the place on it)
    let own = |at: String| Some(at).filter(|a| !a.is_empty());
    match p.id {
        "net" => return super::net::build(st, own(at)),
        "firewall" => return super::firewall::build(st, own(at)),
        "speed" => return super::speed::build(st, at == "speed-more"),
        _ => {}
    }
    let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    top.append(&doors(st, p));
    if p.id == "defaults" {
        return super::tour::jobs::part(st, super::title(tr(p.name), p.said()), &top);
    }
    if !p.tweaks.is_empty() {
        Guests::shelf(st, &top, p.tweaks);
    }
    if repairs_here(p) {
        top.set_margin_bottom(crate::theme::rem(1.2));
        return super::trouble::part(st, p, &top);
    }
    let head = super::title(tr(p.name), p.said());
    let page = shelf::page(&head, &top);
    page.set_vexpand(true);
    page.upcast()
}

/// Every place and its parts.
pub fn map(st: &Rc<Studio>) -> gtk::Widget {
    let head = super::title(tr("or.map"), tr("or.map_d"));
    let shelf = Shelf::new(15.0, 11.0);
    for p in order::PLACES.iter().filter(|p| !p.parts.is_empty()) {
        let r = room();
        r.add_css_class("map-room");
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.append(&crate::glyph::Glyph::new(p.icon, 20));
        line.append(&heading(tr(p.name)));
        r.append(&line);
        for x in p.parts {
            let b = gtk::Button::with_label(tr(x.name));
            b.add_css_class("flat");
            b.add_css_class("map-row");
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_xalign(0.0);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            }
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    st.go_part(x);
                }
            });
            r.append(&b);
        }
        shelf.put(&r);
    }
    let page = shelf::page(&head, &shelf);
    page.set_vexpand(true);
    page.upcast()
}
