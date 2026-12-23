//! The setup's two questions that choose many things at once: "Do you play games on this PC?" and
//! "Do you want the Andalus desktop?". Yes or no, and under it what a yes brings; the single things
//! can be changed in the steps that follow.
use crate::changes::{self, Mark};
use crate::choices::{self, Ask, Brings};
use crate::engine::{Ctx, Level};
use crate::glyph::Glyph;
use crate::i18n::{tr, trn};
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::rc::Rc;

/// An answer: a sign, the answer, and what it means. The chosen one has a ring.
pub fn answer(group: Option<&gtk::ToggleButton>, sign: &str, text: &str, sub: &str) -> gtk::ToggleButton {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.append(&Glyph::new(sign, 26));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_valign(gtk::Align::Center);
    v.set_hexpand(true);
    v.append(&label(text, &["need-title"]));
    if !sub.is_empty() {
        v.append(&label(sub, &["need-sub"]));
    }
    b.append(&v);
    let t = gtk::ToggleButton::builder().child(&b).build();
    t.add_css_class("answer");
    t.set_group(group);
    t.update_property(&[gtk::accessible::Property::Label(text), gtk::accessible::Property::Description(sub)]);
    t
}

/// The two answers side by side; on a very wide window they do not grow without end.
fn columns(two: &Shelf, least: f64) {
    let w = two.downgrade();
    crate::theme::follow(two, move |x| {
        if let Some(two) = w.upgrade() {
            two.set_columns(24.0, least, Some(if x == crate::theme::Width::Widest { 3 } else { 2 }));
        }
    });
}

/// The app's languages, each in its own, for whoever cannot read the other (`sub`: with a line
/// about it). A choice builds the window anew.
pub fn languages(sub: bool, set: impl Fn(&'static str) + Clone + 'static) -> Shelf {
    let two = Shelf::new(24.0, 9.0);
    if sub { columns(&two, 16.0) } else { two.set_columns(24.0, 9.0, Some(2)) }
    two.add_css_class("answers");
    if !sub {
        two.add_css_class("low");
    }
    let mut first: Option<gtk::ToggleButton> = None;
    for (id, name, d) in [("ar", "العربية", "كل شيء بالعربية، من اليمين إلى اليسار"), ("en", "English", "Everything in English")] {
        let t = answer(first.as_ref(), "globe", name, if sub { d } else { "" });
        t.set_active((id == "ar") == crate::i18n::is_arabic());
        let set = set.clone();
        t.connect_toggled(move |t| {
            if t.is_active() && (id == "ar") != crate::i18n::is_arabic() {
                // not from inside the button that is being pressed: it goes with the window
                let set = set.clone();
                gtk::glib::idle_add_local_once(move || set(id));
            }
        });
        two.put(&t);
        first.get_or_insert(t);
    }
    two
}

/// What a yes brings, as cards.
fn list(ctx: &Ctx, b: &Brings) -> Shelf {
    let g = changes::grid();
    for id in &b.apps {
        let name = ctx.cat.app(id).map(crate::i18n::app_name).unwrap_or_else(|| id.clone());
        let c = changes::Card::new(changes::app_icon(ctx, Some(id), &name, 32), &name, &changes::app_tooltip(ctx, id).unwrap_or_default(), Mark::None);
        g.put(&c.child);
    }
    for id in &b.tweaks {
        let name = ctx.tweak(id).map(|t| t.name_in(crate::i18n::lang()).to_string()).unwrap_or_else(|| id.clone());
        g.put(&changes::Card::new(changes::tweak_icon(ctx, id, 32), &name, &changes::tweak_caption(ctx, id), Mark::None).child);
    }
    g
}

pub fn build(st: &Rc<Studio>, ask: Ask) -> gtk::Widget {
    let (title, sub, yes, yes_d, no, no_d, sign) = match ask {
        Ask::Games => ("ask.games", "ask.games_d", "ask.games_yes", "ask.games_yes_d", "ask.games_no", "ask.games_no_d", "game"),
        Ask::Desktop => ("ask.desk", "ask.desk_d", "ask.desk_yes", "ask.desk_yes_d", "ask.desk_no", "ask.desk_no_d", "look"),
    };
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&super::title(tr(title), tr(sub)));
    st.fill_when_ready(&c, move |st, ctx, c| {
        let b = choices::brings(ctx, ask);
        // not in any repository: say so before anything is chosen, not when Apply fails
        if ask == Ask::Desktop && !ctx.studio {
            c.append(&widgets::notice(Level::Warn, tr("desk.no_studio"), tr("desk.no_studio_d")));
        }
        let two = Shelf::new(24.0, 16.0);
        columns(&two, 16.0);
        let on = st.waiting.borrow().said.get(&(ask as u8)).copied().unwrap_or(false);
        let y = answer(None, sign, tr(yes), tr(yes_d));
        let n = answer(Some(&y), "win-close", tr(no), tr(no_d));
        if on { y.set_active(true) } else { n.set_active(true) }
        two.put(&y);
        two.put(&n);
        two.add_css_class("answers");
        c.append(&two);
        let what = b.apps.len() + b.tweaks.len();
        let here = if b.here > 0 { trn("ask.here", b.here, &[]) } else { String::new() };
        let part = if what == 0 {
            changes::section(tr("ask.all_here"), 0, "", &gtk::Box::new(gtk::Orientation::Vertical, 0))
        } else {
            changes::section(tr("ask.brings"), what, &here, &list(ctx, &b))
        };
        part.add_css_class("brings");
        let p = part.clone();
        let dim = move |on: bool| if on { p.remove_css_class("off") } else { p.add_css_class("off") };
        dim(on);
        c.append(&part);
        let (w, ctx) = (Rc::downgrade(st), ctx.clone());
        y.connect_toggled(move |y| {
            if let Some(st) = w.upgrade() {
                choices::answer(&mut st.waiting.borrow_mut(), &ctx, ask, y.is_active());
                dim(y.is_active());
            }
        });
    });
    super::scrolls(&c)
}
