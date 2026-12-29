//! A part of a place that has no page of its own making (sound, Bluetooth, the network, the default
//! apps): what order.rs lists for it. Its settings and the doors to KDE's own pages.
use super::home::{heading, room};
use super::part::way;
use super::tweaks::Guests;
use crate::i18n::tr;
use crate::order::{self, Part};
use crate::shelf;
use crate::studio::Studio;
use crate::widgets::label;
use adw::prelude::*;
use std::rc::Rc;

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
        "sound" => return super::sound::build(st),
        "bluetooth" => return super::blue::build(st),
        "printers" => return super::printers::build(st),
        _ => {}
    }
    if p.id == "drivers" {
        return super::drivers::build(st);
    }
    let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    top.append(&doors(st, p));
    if p.id == "defaults" {
        return super::apps::defaults::build(st, &at);
    }
    if !p.tweaks.is_empty() {
        Guests::shelf(st, &top, p.tweaks);
    }
    let head = super::title(tr(p.name), p.said());
    let page = shelf::page(&head, &top);
    page.set_vexpand(true);
    page.upcast()
}
