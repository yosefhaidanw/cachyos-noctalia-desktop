//! The machine beside the home page, the performance overview and the pages of its parts.
use crate::column::Duo;
use crate::i18n::tr;
use crate::studio::Studio;
use crate::theme::Palette;
use adw::prelude::*;
use andalus_core::shape::Shape;
use std::rc::Rc;

pub struct Found { pub shape: Shape }
pub fn found() -> Found { Found { shape: Shape::Tower } }
pub fn is_stage(page: &str) -> bool {
    matches!(page, "dashboard" | "perf") || page.starts_with("part-")
}
pub fn palette_picture(_: Palette) -> gtk::Widget { let b = gtk::Box::new(gtk::Orientation::Horizontal, 0); b.set_size_request(200, 190); b.upcast() }
pub fn shape_picture(_: Shape) -> gtk::Widget { palette_picture(Palette::Glass) }
pub fn reshape(_: &Rc<Studio>) {}
pub fn build(st: &Rc<Studio>, _page: &str) -> gtk::Widget {
    let side = super::home::column(st, Rc::new(|_| {}));
    let o = gtk::Overlay::new();
    let sw = st.power.switch(st);
    sw.set_halign(gtk::Align::Center);
    sw.set_valign(gtk::Align::End);
    sw.set_margin_bottom(26);
    o.add_overlay(&sw);
    let l = gtk::Button::builder().label(tr("home.not_mine")).halign(gtk::Align::Start).valign(gtk::Align::End).build();
    l.add_css_class("flat");
    l.set_direction(gtk::TextDirection::Ltr);
    o.add_overlay(&l);
    Duo::new(&side, &o).upcast()
}
