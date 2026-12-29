//! Devices: what is plugged into the PC and can be set up, one tab for each kind.
use super::screens;
use crate::i18n::tr;
use crate::shelf::Head;
use crate::studio::Studio;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

pub fn load_css() {
    crate::theme::sheet(include_str!("../devices.css"), 14);
    crate::theme::sheet(include_str!("../input7.css"), 14);
}

/// How wide the court is in a window of this width: the light falls on it.
pub fn court(window: i32) -> i32 {
    screens::court(window)
}

/// A tab: the word it is opened with ([`Studio::go_at`]; also `<word>-<place on it>`), its name, the
/// sentence under it, its page.
struct Tab {
    at: &'static str,
    name: &'static str,
    sub: &'static str,
    build: fn(&Rc<Studio>, &Rc<Head>, Option<&str>) -> gtk::Widget,
}

const TABS: [Tab; 5] = [
    Tab { at: "screens", name: "dev.screens", sub: "scr.sub", build: |st, _, at| screens::build(st, at) },
    Tab { at: "keyboard", name: "dev.keyboard", sub: "kb.now", build: super::keyboard::build },
    Tab { at: "mouse", name: "ev.mouse_tab", sub: "kb.now", build: super::pointer::build },
    Tab { at: "rest", name: "ev.rest_tab", sub: "kb.now", build: super::night::build },
    Tab { at: "mine", name: "dev.mine", sub: "gr.sub", build: |st, _, _| super::gear::build(st) },
];

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let at = st.take_at().unwrap_or_default();
    // (the computer's page about its power: with a heading of its own)
    if super::sleep::PLACES.iter().any(|p| p.0 == at) {
        return super::sleep::build(st, &at);
    }
    let of = |t: &Tab| at.strip_prefix(t.at).filter(|r| r.is_empty() || r.starts_with('-'));
    let first = TABS.iter().position(|t| of(t).is_some()).unwrap_or(0);
    let place = of(&TABS[first]).map(|r| r.trim_start_matches('-').to_string()).filter(|r| !r.is_empty());

    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_vexpand(true);
    // (the strip over the page has the tabs)
    let names: Vec<(String, Option<usize>)> = vec![];
    let part = crate::order::find("devices", Some(&at).filter(|a| !a.is_empty()).map(|a| a.as_str()), None).map(|(_, p)| p.name);
    // (the head opens tabs and is spoken to when one opens)
    let me: Rc<RefCell<Weak<Head>>> = Rc::default();
    let open = {
        let (w, body, me) = (Rc::downgrade(st), body.downgrade(), me.clone());
        move |i: usize, at: Option<&str>| {
            let (Some(st), Some(body), Some(head)) = (w.upgrade(), body.upgrade(), me.borrow().upgrade()) else { return };
            let t = &TABS[i];
            head.say(tr(part.unwrap_or(t.name)), if t.sub.is_empty() { "" } else { tr(t.sub) });
            crate::widgets::clear(&body);
            // (a tab where choices wait asks for the bar itself)
            st.set_sill(false);
            let p = (t.build)(&st, &head, at);
            p.set_vexpand(true);
            body.append(&p);
        }
    };
    let head = {
        let open = open.clone();
        Head::new(&names, move |i| open(i, None))
    };
    me.replace(Rc::downgrade(&head));
    head.light(first);
    open(first, place.as_deref());
    head.root.add_css_class("dev-head");
    page.append(&head.root);
    page.append(&body);
    st.keep(head);
    page.upcast()
}
