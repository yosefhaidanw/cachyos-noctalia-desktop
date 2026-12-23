//! Category tiles: a grid of boxes (icon, name, a short count) that open a category's own list.
//! The Apps page shows its catalog categories this way, the Tweaks page its setting groups; inside
//! a category a back bar returns to the grid. Keyboard: the tiles are FlowBox children (Tab and
//! the arrow keys move between them, Enter or Space opens one).
use crate::widgets::label;
use adw::prelude::*;
use gtk::gdk;

/// The grid's own styles (kept out of style.css so other work on it does not collide).
pub fn load_css() {
    let Some(d) = gdk::Display::default() else { return };
    let p = gtk::CssProvider::new();
    p.load_from_string(include_str!("tiles.css"));
    gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 12);
}

/// A tile's smallest width.
const TILE_MIN: i32 = 200;

/// How many of `n` go on a line where there is room: four to six, with the last line as full as
/// possible.
pub fn a_line(n: usize) -> u32 {
    if n <= 6 {
        return n.max(4) as u32;
    }
    [6, 5, 4].into_iter().min_by_key(|m| (m - n % m) % m).unwrap_or(4) as u32
}

/// The grid: tiles side by side as the page allows (each at least `TILE_MIN` wide); once they are
/// in it, [`settle`] says how many go on a line at most.
pub fn grid() -> gtk::FlowBox {
    let f = gtk::FlowBox::new();
    f.set_selection_mode(gtk::SelectionMode::None);
    f.set_homogeneous(true);
    f.set_min_children_per_line(2);
    f.set_max_children_per_line(4);
    f.set_column_spacing(8);
    f.set_row_spacing(8);
    f.set_valign(gtk::Align::Start);
    f.add_css_class("cat-grid");
    f
}

/// Up to so many tiles a line as they fill the lines best.
pub fn settle(f: &gtk::FlowBox) {
    let n = std::iter::successors(f.first_child(), |c| c.next_sibling()).count();
    f.set_max_children_per_line(a_line(n));
}

/// One tile. `sub` is the count line, `desc` an optional sentence under the name.
pub struct Tile {
    pub child: gtk::FlowBoxChild,
    pub sub: gtk::Label,
    pub name: String,
}

impl Tile {
    pub fn new(icon: &str, name: &str, desc: &str) -> Tile {
        Tile::with(&gtk::Image::from_icon_name(icon), name, desc)
    }

    pub fn with(img: &impl IsA<gtk::Widget>, name: &str, desc: &str) -> Tile {
        let child = gtk::FlowBoxChild::new();
        child.add_css_class("cat-tile");
        child.add_css_class("card");
        child.set_size_request(TILE_MIN, -1);
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let bubble = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bubble.add_css_class("cat-tile-icon");
        bubble.set_valign(gtk::Align::Start);
        bubble.set_size_request(36, 36);
        bubble.set_halign(gtk::Align::Start);
        img.set_vexpand(true);
        img.set_halign(gtk::Align::Center);
        img.set_valign(gtk::Align::Center);
        bubble.append(img);
        h.append(&bubble);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Start);
        let t = label(name, &["cat-tile-title"]);
        t.set_max_width_chars(16);
        if desc.is_empty() {
            // a name-only tile (Apps) stays one line, so every tile is short and all
            // the categories fit on one screen; the tooltip carries the full name
            t.set_wrap(false);
            t.set_lines(1);
            t.set_ellipsize(gtk::pango::EllipsizeMode::End);
        }
        v.append(&t);
        if !desc.is_empty() {
            let d = label(desc, &["cat-tile-desc"]);
            d.set_max_width_chars(16);
            v.append(&d);
        }
        let sub = label("", &["cat-tile-sub", "numeric"]);
        sub.set_max_width_chars(16);
        v.append(&sub);
        h.append(&v);
        child.set_child(Some(&h));
        child.set_tooltip_text(Some(name));
        Tile { child, sub, name: name.to_string() }
    }

    /// The count line; the tile's accessible name says it too.
    pub fn set_sub(&self, text: &str) {
        self.sub.set_label(text);
        self.sub.set_visible(!text.is_empty());
        self.child.update_property(&[gtk::accessible::Property::Label(&format!("{}, {}", self.name, text))]);
    }
}

/// The bar above an opened category: a back button to the grid, then the category's name and an
/// optional sentence. Returns (bar, back button, title, description).
pub fn crumb(back_text: &str) -> (gtk::Box, gtk::Button, gtk::Label, gtk::Label) {
    let bar = gtk::Box::new(gtk::Orientation::Vertical, 10);
    bar.add_css_class("cat-crumb");
    let back = gtk::Button::new();
    let bh = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bh.append(&gtk::Image::from_icon_name("studio-go-previous-symbolic"));
    bh.append(&gtk::Label::new(Some(back_text)));
    back.set_child(Some(&bh));
    back.add_css_class("flat");
    back.add_css_class("cat-back");
    back.set_halign(gtk::Align::Start);
    back.set_tooltip_text(Some(back_text));
    bar.append(&back);
    let title = label("", &["cat-crumb-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    bar.append(&title);
    let desc = label("", &["page-note"]);
    bar.append(&desc);
    (bar, back, title, desc)
}

/// Scroll the page that holds `w` back to its top (after a category opened or closed).
pub fn scroll_top(w: &impl IsA<gtk::Widget>) {
    if let Some(sc) = w.ancestor(gtk::ScrolledWindow::static_type()).and_then(|a| a.downcast::<gtk::ScrolledWindow>().ok()) {
        sc.vadjustment().set_value(0.0);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_last_line_of_tiles_is_as_full_as_possible() {
        let want = [(1, 4), (4, 4), (5, 5), (6, 6), (8, 4), (9, 5), (10, 5), (11, 6), (12, 6), (24, 6)];
        for (n, m) in want {
            assert_eq!(super::a_line(n), m, "{n} tiles");
        }
    }
}
