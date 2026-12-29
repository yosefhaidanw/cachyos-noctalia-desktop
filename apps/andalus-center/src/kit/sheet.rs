//! A window over the page, and the link that opens one.
use super::*;
use crate::glyph::Glyph;
use crate::{theme, widgets};
use adw::prelude::*;

/// A window in the page's middle with a title and a way out. What is put in `body` scrolls; the
/// page shows it with `dialog.present(Some(&st.host))`.
pub struct Sheet {
    pub dialog: adw::Dialog,
    pub body: gtk::Box,
}

/// `wide`: in rem.
pub fn sheet(title: &str, wide: f64) -> Sheet {
    let d = adw::Dialog::builder().title(title).content_width(theme::rem(wide)).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&widgets::header(&d));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.add_css_class("k-sheet");
    tv.set_content(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&body).build()));
    d.set_child(Some(&tv));
    Sheet { dialog: d, body }
}

/// Looks like `link_row` and stands among them, but opens a window of this page. The row is for
/// words that change (`set_what`).
pub fn link_open(sign: Sign, name: &str, what: &str, f: impl Fn() + 'static) -> (gtk::Button, Row) {
    let row = Row::new(sign, name, what);
    let go = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    go.add_css_class("k-go");
    let g = Glyph::new("chev", 16);
    g.set_hexpand(true);
    go.append(&g);
    row.end_named(&go, None);
    let b = gtk::Button::builder().child(&row).build();
    b.add_css_class("k-link");
    b.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::HasPopup(true)]);
    b.connect_clicked(move |_| f());
    (b, row)
}
