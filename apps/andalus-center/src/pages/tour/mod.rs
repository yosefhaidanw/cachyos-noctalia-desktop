//! The pages of the first setup that ask something: which app does which job (jobs.rs), what the PC
//! is for (uses.rs), the look (facade.rs), a few settings (comfort.rs). The first answer is always
//! "as it is now". What is asked is in data/guides/tour.toml, what is answered in tour.rs.
pub mod comfort;
pub mod facade;
pub mod jobs;
pub mod uses;

use crate::court::{Areas, Plan, Track};
use crate::theme::Width;
use adw::prelude::*;

pub fn load_css() {
    crate::theme::sheet(include_str!("../../tour.css"), 15);
}

/// t: the question over both, c: what is asked about, r: the room with the answers (or what an
/// answer brings).
fn two(_: Width) -> &'static Plan {
    const P: Plan = Plan { cols: &[Track::Fr(1.0), Track::Fr(1.15)], rows: &[Track::Auto, Track::Fr(1.0)], map: &[&["t", "t"], &["c", "r"]] };
    &P
}

/// Such a page: both parts scroll for themselves, and fill the height when there is more of it.
fn halves(title: &gtk::Box, left: &gtk::Box, right: &gtk::Box) -> Areas {
    let page = Areas::new(crate::court::GAP, two);
    page.add_css_class("pg");
    page.add_css_class("tour");
    page.put("t", title);
    let scroll = |w: &gtk::Box| {
        let s = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(w).build();
        s.add_css_class("shelf-in");
        s
    };
    let c = scroll(left);
    c.add_css_class("tour-left");
    page.put("c", &c);
    right.set_valign(gtk::Align::Start);
    page.put("r", &scroll(right));
    page
}

fn column() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, 0)
}

/// An app's name; a brand stays left to right inside Arabic.
fn brand(n: &str) -> String {
    if crate::i18n::is_arabic() && !n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) { crate::widgets::ltr(n) } else { n.to_string() }
}
