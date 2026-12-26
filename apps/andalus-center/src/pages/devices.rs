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
    build: fn(&Rc<Studio>, Option<&str>) -> gtk::Widget,
}

const TABS: [Tab; 2] = [
    Tab { at: "screens", name: "dev.screens", sub: "scr.sub", build: screens::build },
    Tab { at: "keyboard", name: "dev.keyboard", sub: "", build: keyboard },
];

/// MERGE(work/keyboard): replace the body with `super::keyboard::build(st)` and give the tab its
/// sentence above (`sub`).
fn keyboard(_st: &Rc<Studio>, _at: Option<&str>) -> gtk::Widget {
    gtk::Box::new(gtk::Orientation::Vertical, 0).upcast()
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let at = st.take_at().unwrap_or_default();
    let of = |t: &Tab| at.strip_prefix(t.at).filter(|r| r.is_empty() || r.starts_with('-'));
    let first = TABS.iter().position(|t| of(t).is_some()).unwrap_or(0);
    let place = of(&TABS[first]).map(|r| r.trim_start_matches('-').to_string()).filter(|r| !r.is_empty());

    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_vexpand(true);
    let names: Vec<(String, Option<usize>)> = TABS.iter().map(|t| (tr(t.name).to_string(), None)).collect();
    // (the head opens tabs and is spoken to when one opens)
    let me: Rc<RefCell<Weak<Head>>> = Rc::default();
    let open = {
        let (w, body, me) = (Rc::downgrade(st), body.downgrade(), me.clone());
        move |i: usize, at: Option<&str>| {
            let (Some(st), Some(body), Some(head)) = (w.upgrade(), body.upgrade(), me.borrow().upgrade()) else { return };
            let t = &TABS[i];
            head.say(tr(t.name), if t.sub.is_empty() { "" } else { tr(t.sub) });
            crate::widgets::clear(&body);
            let p = (t.build)(&st, at);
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
