//! What stands on a page of Devices when there is nothing to set: why, the one thing to do about it as
//! the page's filled button, and beside it what helps or what comes of it.
use crate::court::{Areas, Plan, Track, GAP};
use crate::glyph::Glyph;
use crate::kit::*;
use crate::theme::Width;
use crate::widgets::label;
use adw::prelude::*;
use gtk::glib;
use std::future::Future;

/// Two rooms beside each other, under each other in a small window.
pub(super) fn two(first: &impl IsA<gtk::Widget>, second: &impl IsA<gtk::Widget>) -> gtk::Box {
    use Track::{Auto, Fr, Rem};
    const ONE: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto], map: &[&["a"], &["b"]] };
    const TWO: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto], map: &[&["a", "b"]] };
    const WIDE: Plan = Plan { cols: &[Rem(42.0), Rem(42.0), Fr(1.0)], rows: &[Auto], map: &[&["a", "b", "."]] };
    let a = Areas::new(GAP, |w| match w {
        Width::Small => &ONE,
        Width::Normal => &TWO,
        Width::Wide | Width::Widest => &WIDE,
    });
    a.put("a", first);
    a.put("b", second);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(&a);
    b
}

/// One calm column.
pub(super) fn narrow(w: &impl IsA<gtk::Widget>) -> gtk::Box {
    use Track::{Auto, Fr, Rem};
    const ALL: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto], map: &[&["c"]] };
    const PART: Plan = Plan { cols: &[Rem(46.0), Fr(1.0)], rows: &[Auto], map: &[&["c", "."]] };
    let a = Areas::new(GAP, |w| if w == Width::Small { &ALL } else { &PART });
    a.put("c", w);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(&a);
    b
}

pub(super) struct Bare {
    pub root: gtk::Box,
    pub go: gtk::Button,
    said: gtk::Box,
}

/// `sign` large, a sentence, more about it, and the button.
pub(super) fn bare(sign: &str, title: &str, what: &str, verb: &str) -> Bare {
    let g = group("", "");
    g.root.set_valign(gtk::Align::Fill);
    g.root.add_css_class("ba-room");
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_valign(gtk::Align::Center);
    b.set_vexpand(true);
    let tile = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tile.add_css_class("k-tile");
    tile.set_halign(gtk::Align::Start);
    let pic = Glyph::new(sign, 38);
    pic.set_hexpand(true);
    tile.append(&pic);
    b.append(&tile);
    b.append(&label(title, &["ba-title"]));
    b.append(&label(what, &["ba-what"]));
    let go = main_button(verb);
    go.set_valign(gtk::Align::Center);
    // (what comes of it stands beside the button: nothing moves)
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("ba-line");
    line.append(&go);
    b.append(&line);
    let said = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    said.add_css_class("ba-said");
    said.set_visible(false);
    said.set_valign(gtk::Align::Center);
    line.append(&said);
    g.root.append(&b);
    Bare { root: g.root, go, said }
}

/// The room beside it.
pub(super) fn beside(title: &str, rows: &[Row]) -> gtk::Box {
    let g = group(title, "");
    g.root.set_valign(gtk::Align::Fill);
    rows.iter().for_each(|r| g.add(r));
    g.root
}

impl Bare {
    pub fn on_press(&self, f: impl Fn() + 'static) {
        self.go.connect_clicked(move |_| f());
    }

    /// Work that takes a while: `doing` stands there meanwhile, then what came of it. Where it worked
    /// (Ok) the page usually shows something else by then; else `again` is the button's word.
    pub fn run<F: Future<Output = Result<String, String>> + 'static>(&self, doing: &'static str, again: &'static str, f: impl Fn() -> F + 'static) {
        let said = self.said.downgrade();
        self.go.connect_clicked(move |go| {
            let Some(b) = said.upgrade() else { return };
            // (not greyed out: the keyboard stays where it is; a second press does nothing)
            if go.has_css_class("ba-busy") {
                return;
            }
            go.add_css_class("ba-busy");
            go.update_state(&[gtk::accessible::State::Busy(true)]);
            say(&b, doing, None);
            let (work, go, b) = (f(), go.downgrade(), b.downgrade());
            glib::spawn_future_local(async move {
                let r = work.await;
                let (Some(go), Some(b)) = (go.upgrade(), b.upgrade()) else { return };
                go.remove_css_class("ba-busy");
                go.update_state(&[gtk::accessible::State::Busy(false)]);
                match r {
                    Ok(t) => say(&b, &t, Some(Level::Ok)),
                    Err(t) => {
                        go.set_label(again);
                        say(&b, &t, Some(Level::Fail));
                    }
                }
            });
        });
    }
}

/// None: it is being done.
fn say(b: &gtk::Box, text: &str, l: Option<Level>) {
    crate::widgets::clear(b);
    match l {
        None => {
            let s = gtk::Spinner::new();
            s.start();
            b.append(&s);
        }
        Some(l) => {
            let g = Glyph::new(if l == Level::Ok { "check" } else { "warn" }, 18);
            g.add_css_class(if l == Level::Ok { "k-ok" } else { "k-fail" });
            b.append(&g);
        }
    }
    b.append(&label(text, &["k-what"]));
    b.set_visible(true);
    b.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
}
