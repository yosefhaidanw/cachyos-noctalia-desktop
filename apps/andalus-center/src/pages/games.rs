//! Games: the ways to everything that has to do with them.
use crate::glyph::Glyph;
use crate::i18n::tr;
use crate::studio::{page_title, Studio};
use crate::widgets;
use adw::prelude::*;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("games.title"), tr("games.sub"));
    let list = widgets::boxed_list();
    for (icon, title, sub, page, at) in [
        ("game", page_title("launch"), tr("games.launch_d"), "launch", None),
        ("shield", page_title("eac"), tr("games.eac_d"), "eac", None),
        ("tool", tr("games.fix"), tr("games.fix_d"), "troubleshoot", Some("games")),
        ("apps", tr("games.apps"), tr("games.apps_d"), "center-apps", Some("gaming")),
    ] {
        let r = widgets::action_row(title, sub);
        r.add_prefix(&Glyph::new(icon, 24));
        r.add_suffix(&Glyph::new("chev", 18));
        r.set_activatable(true);
        r.add_css_class("way");
        let w = Rc::downgrade(st);
        r.connect_activated(move |_| {
            if let Some(st) = w.upgrade() {
                st.go_at(page, at.map(str::to_string));
            }
        });
        list.append(&r);
    }
    body.append(&list);
    sc.upcast()
}
