//! Games: the ways to everything that has to do with them.
use crate::glyph::Glyph;
use crate::i18n::tr;
use crate::studio::{page_title, Studio};
use crate::tiles::{self, Tile};
use crate::widgets;
use adw::prelude::*;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("games.title"), tr("games.sub"));
    let grid = tiles::grid();
    grid.update_property(&[gtk::accessible::Property::Label(tr("games.title"))]);
    let mut to = vec![];
    for (icon, title, sub, page, at) in [
        ("game", page_title("launch"), tr("games.launch_d"), "launch", None),
        ("shield", page_title("eac"), tr("games.eac_d"), "eac", None),
        ("tool", tr("games.fix"), tr("games.fix_d"), "troubleshoot", Some("games")),
        ("apps", tr("games.apps"), tr("games.apps_d"), "center-apps", Some("gaming")),
    ] {
        let t = Tile::with(&Glyph::new(icon, 24), title, sub);
        t.child.update_property(&[gtk::accessible::Property::Label(&format!("{title}, {sub}"))]);
        t.sub.set_visible(false);
        grid.append(&t.child);
        to.push((page, at));
    }
    tiles::settle(&grid);
    let w = Rc::downgrade(st);
    grid.connect_child_activated(move |_, c| {
        if let (Some(st), Some((page, at))) = (w.upgrade(), to.get(c.index() as usize)) {
            st.go_at(page, at.map(str::to_string));
        }
    });
    body.append(&grid);
    sc.upcast()
}
