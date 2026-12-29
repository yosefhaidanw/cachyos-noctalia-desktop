//! The parts every page is made of, one form for each kind of thing. What a form promises:
//!
//! - switch, segments, radio rows, list, slider: it works at once;
//! - tick box: it waits for the review;
//! - a button with a verb: it does that, once.
//!
//! Three things hold for all of them. `set` shows a state and never calls the page's own function.
//! A word that changes has the room of the longest one from the start, so nothing beside it moves.
//! Whatever needs a name for a screen reader has the row's. The page "kit" (ANDALUS_KIT=1) shows
//! each of them in every state.
//!
//! A page's function that needs the row itself holds it weakly (`row.downgrade()`), else neither
//! ever goes away.
// (the pages move over one after the other: what none uses yet is not a mistake)
#![allow(dead_code)]
mod choose;
mod look;
mod page;
mod row;
mod sheet;
pub mod setting;
pub mod show;
mod thing;

pub use choose::*;
pub use look::*;
pub use page::*;
pub use row::Row;
pub use sheet::*;
pub use setting::{setting_choice, setting_row};
pub use thing::*;

pub use crate::engine::Level;
/// "Restart now", after what needs it: every page asks the same.
#[allow(unused_imports)] // (until the pages that restart are rebuilt)
pub use crate::restart::ask as ask_restart;

/// The page "kit" is for whoever builds pages, never for people: only with ANDALUS_KIT.
pub fn on_show() -> bool {
    std::env::var_os("ANDALUS_KIT").is_some()
}
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What stands at a row's start.
pub enum Sign {
    None,
    /// one of our own line icons (glyph.rs), in a carved tile that is lit while the thing is on
    Glyph(&'static str),
    /// an app's icon, by name or file
    Icon(String),
    /// a picture of the page's own
    Pic(gtk::Widget),
}

pub fn load_css() {
    crate::theme::sheet(include_str!("kit.css"), 15);
}

/// The colour that goes with how something is; the words say it too.
fn tone(w: &impl IsA<gtk::Widget>, l: Level) {
    for (c, on) in [("ok", l == Level::Ok), ("warn", l == Level::Warn), ("fail", l == Level::Fail), ("calm", l == Level::Info)] {
        let c = format!("k-{c}");
        if on { w.add_css_class(&c) } else { w.remove_css_class(&c) }
    }
}

/// The name under which search finds a widget of a page (rows: `Row::at`).
pub fn at_name(id: &str) -> String {
    format!("at-{id}")
}

type Heard<T> = Rc<dyn Fn(&T)>;

/// A value that is shown and can be changed by the person; only the person's changes are told.
struct Told<T> {
    now: RefCell<T>,
    quiet: Cell<bool>,
    to: RefCell<Vec<Heard<T>>>,
}

impl<T: Clone + PartialEq> Told<T> {
    fn new(now: T) -> Rc<Told<T>> {
        Rc::new(Told { now: RefCell::new(now), quiet: Cell::new(false), to: RefCell::default() })
    }

    /// The control has this value now.
    fn has(&self, v: T) {
        if *self.now.borrow() == v {
            return;
        }
        self.now.replace(v.clone());
        if self.quiet.get() {
            return;
        }
        let to = self.to.borrow().clone();
        for f in to {
            f(&v);
        }
    }

    /// Move the control without telling anybody.
    fn quietly(&self, f: impl FnOnce()) {
        let was = self.quiet.replace(true);
        f();
        self.quiet.set(was);
    }

    fn hear(&self, f: impl Fn(&T) + 'static) {
        self.to.borrow_mut().push(Rc::new(f));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_person_is_heard() {
        let t = Told::new(1);
        let n = Rc::new(Cell::new(0));
        let n2 = n.clone();
        t.hear(move |v| n2.set(n2.get() + v));
        t.quietly(|| t.has(5));
        assert_eq!((n.get(), *t.now.borrow()), (0, 5));
        t.has(5);
        assert_eq!(n.get(), 0, "the same again is no change");
        t.has(7);
        assert_eq!(n.get(), 7);
    }
}
