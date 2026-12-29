//! Where is what: every place with its parts on one page, and one field that dims what it is not.
use crate::column::Cols;
use crate::glyph::Glyph;
use crate::i18n::tr;
use crate::kit::*;
use crate::order;
use crate::studio::Studio;
use crate::widgets::label;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let s = status(st);
    s.say(tr("or.map"), tr("or.map_d"));
    let field = gtk::SearchEntry::builder().placeholder_text(tr("hp.map_find")).hexpand(true).build();
    field.add_css_class("h7-field");
    field.update_property(&[gtk::accessible::Property::Label(tr("hp.map_find"))]);
    let p = page(st, &s);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("h7-line");
    line.append(&field);
    p.wide(&line);
    let none = label(tr("hp.map_none"), &["h7-none"]);
    none.set_visible(false);
    p.wide(&none);
    let mut names = vec![];
    let mut rows: Vec<gtk::Button> = vec![];
    // (short words: more columns than other pages have, so that all of it is seen at once)
    let all = Cols::with(190, 6, 18);
    // (Help's own parts are the tabs over this page)
    for place in order::PLACES.iter().filter(|p| !p.parts.is_empty() && p.id != "troubleshoot") {
        let g = group(tr(place.name), "");
        g.beside(&Glyph::new(place.icon, 20));
        for x in place.parts {
            let b = gtk::Button::with_label(tr(x.name));
            b.add_css_class("k-link");
            b.add_css_class("h7-part");
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_xalign(0.0);
                l.set_wrap(true);
            }
            if !x.said().is_empty() {
                b.set_tooltip_text(Some(x.said()));
                b.update_property(&[gtk::accessible::Property::Description(x.said())]);
            }
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    st.go_part(x);
                }
            });
            g.add(&b);
            use crate::i18n::pair as both;
            names.push((both(x.name), format!("{}\n{}", both(&format!("{}_d", x.name)), both(place.name))));
            rows.push(b);
        }
        all.append(&g.root);
    }
    p.wide(&all);
    let last = Rc::new(RefCell::new(None::<gtk::Button>));
    let l2 = last.clone();
    field.connect_search_changed(move |e| {
        let q = e.text();
        let q = q.trim();
        let fits = if q.chars().count() < 2 { (0..rows.len()).collect() } else { crate::find::fitting(q, &names) };
        none.set_visible(fits.is_empty());
        l2.replace(fits.first().filter(|_| q.chars().count() > 1).map(|i| rows[*i].clone()));
        for (i, b) in rows.iter().enumerate() {
            if fits.contains(&i) { b.remove_css_class("h7-not") } else { b.add_css_class("h7-not") }
        }
    });
    field.connect_activate(move |_| {
        let b = last.borrow().clone();
        if let Some(b) = b {
            b.emit_clicked();
        }
    });
    st.search.replace(Some(field.clone()));
    if let Ok(q) = std::env::var("ANDALUS_CENTER_TYPED") {
        field.set_text(&q);
    }
    p.widget()
}
