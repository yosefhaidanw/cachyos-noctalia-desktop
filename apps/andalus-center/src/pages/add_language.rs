//! "Add a language": first the language, then which keyboard one has for it, shown by its keys to
//! compare with one's own, and the keys to switch, when there are none yet. All of it is one change
//! with one Undo. The second half alone gives a language another kind of keyboard.
use super::home::short;
use super::keyboard::Page;
use super::key_row;
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::kit::{self, button, fold, main_button, Sign};
use crate::theme::rem;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::keyboard::{self as kb, Keyboard, Known, Layout, SWITCH};
use andalus_core::langkeys::Pair;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// At most so many answers to a search.
const MOST_SHOWN: usize = 60;

/// The kinds of Arabic keyboard people have, and what we call them.
const ARABIC: [(&str, &str); 4] = [("", "in.ar_usual"), ("azerty", "in.ar_azerty"), ("mac", "in.ar_mac"), ("mac-phonetic", "in.ar_sound")];

/// Nothing switches the language yet.
fn no_keys(k: &Keyboard) -> bool {
    !SWITCH.iter().any(|o| k.switches(o))
}

/// Add it, and with `keys` the pairs that switch, where they are free.
pub fn add(p: &Rc<Page>, l: Layout, keys: bool) {
    let free: Vec<&'static str> = Pair::ALL.into_iter().zip(&p.taken).filter(|(_, t)| t.is_none()).map(|(p, _)| p.option()).collect();
    p.live.say_next(trf("in.ready", &[&p.language(&l.code)]));
    p.live.change(|k| {
        let set = keys && no_keys(k);
        if k.add(l) && set {
            free.iter().for_each(|o| k.set_switch(o, true));
        }
    });
    // (once the dialog has given the focus back)
    let w = Rc::downgrade(p);
    glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
        if let Some(p) = w.upgrade() {
            p.try_it();
        }
    });
}

/// `kind_of`: only another keyboard for the language at this place.
pub fn open(p: &Rc<Page>, kind_of: Option<usize>) {
    let Some(st) = p.st.upgrade() else { return };
    let title = tr(if kind_of.is_some() { "in.which_keyboard" } else { "kb.add" });
    let d = adw::Dialog::builder().title(title).content_width(rem(31.0)).content_height(rem(37.0)).build();
    let views = gtk::Stack::builder().hhomogeneous(true).vhomogeneous(true).build();
    d.set_child(Some(&views));
    if let Some(i) = kind_of {
        let Some(l) = p.live.want.borrow().layouts.get(i).cloned() else { return };
        views.add_child(&kinds(p, &d, &l.code, Some((i, l.variant.clone())), None));
        d.present(Some(&st.host));
        return;
    }
    let (first, e) = search(p, &d, {
        let (p, d, views) = (Rc::downgrade(p), d.downgrade(), views.downgrade());
        move |k: Known| {
            let (Some(p), Some(d), Some(views)) = (p.upgrade(), d.upgrade(), views.upgrade()) else { return };
            // (found by its own name, or the only one there is: nothing to ask)
            let one = !k.variant.is_empty() || p.known.iter().filter(|x| x.code == k.code).count() < 2;
            if one && !no_keys(&p.live.want.borrow()) {
                d.close();
                return add(&p, Layout::new(&k.code, &k.variant), false);
            }
            if let Some(old) = views.child_by_name("kinds") {
                views.remove(&old);
            }
            views.add_named(&kinds(&p, &d, &k.code, None, one.then_some(k.variant)), Some("kinds"));
            views.set_visible_child_name("kinds");
        }
    });
    views.add_named(&first, Some("languages"));
    d.set_focus(Some(&e));
    d.present(Some(&st.host));
}

/// All languages with a field to find one; `pick` gets the one that was pressed.
fn search(p: &Rc<Page>, d: &adw::Dialog, pick: impl Fn(Known) + 'static) -> (gtk::Box, gtk::SearchEntry) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("find-box");
    let e = gtk::SearchEntry::builder().placeholder_text(tr("kb.add_find")).build();
    e.add_css_class("find-entry");
    e.update_property(&[gtk::accessible::Property::Label(tr("kb.add"))]);
    b.append(&widgets::search_line(d, &e));
    let list = gtk::ListBox::new();
    list.add_css_class("find-list");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    let note = label("", &["find-place"]);
    b.append(&note);
    b.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build());
    let shown: Rc<RefCell<Vec<Known>>> = Rc::default();
    let have = p.live.want.borrow().layouts.clone();
    let own = kb::suggested(&have, kb::locales().iter().map(String::as_str), super::keyboard::latin).map(|l| l.code);
    let fill = {
        let (p, list, note, shown) = (Rc::downgrade(p), list.clone(), note.clone(), shown.clone());
        move |text: &str| {
            let Some(p) = p.upgrade() else { return };
            let free = |k: &&Known| !have.iter().any(|l| l.code == k.code && (l.variant == k.variant || k.variant.is_empty()));
            let mut v = matching(&p.known, text).into_iter().filter(free).take(if text.trim().is_empty() { usize::MAX } else { MOST_SHOWN }).cloned().collect::<Vec<_>>();
            // (the language of the system first)
            if text.trim().is_empty() {
                v.sort_by_key(|k| Some(&k.code) != own.as_ref());
            }
            list.remove_all();
            for k in &v {
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                let n = short(&k.name, "find-title");
                n.set_hexpand(true);
                r.append(&n);
                let c = label(&ltr(&if k.variant.is_empty() { k.code.clone() } else { format!("{} {}", k.code, k.variant) }), &["find-kind"]);
                c.set_wrap(false);
                r.append(&c);
                let row = gtk::ListBoxRow::builder().child(&r).build();
                row.update_property(&[gtk::accessible::Property::Label(&k.name)]);
                list.append(&row);
            }
            list.select_row(list.row_at_index(0).as_ref());
            note.set_label(tr(if v.is_empty() { "kb.add_none" } else { "in.which_language" }));
            shown.replace(v);
        }
    };
    fill("");
    // GTK tells of a new text a moment later: Enter after quick typing must not take the first of the
    // list from before
    let made = Rc::new(RefCell::new(glib::GString::new()));
    let catch_up = Rc::new(move |e: &gtk::SearchEntry| {
        if *made.borrow() != e.text() {
            made.replace(e.text());
            fill(&e.text());
        }
    });
    let f = catch_up.clone();
    e.connect_search_changed(move |e| f(e));
    let pick = Rc::new(move |i: i32| {
        let k = usize::try_from(i).ok().and_then(|i| shown.borrow().get(i).cloned());
        if let Some(k) = k {
            pick(k);
        }
    });
    let f = pick.clone();
    list.connect_row_activated(move |_, r| f(r.index()));
    let l = list.downgrade();
    e.connect_activate(move |e| {
        catch_up(e);
        if let Some(r) = l.upgrade().and_then(|l| l.selected_row()) {
            pick(r.index());
        }
    });
    (b, e)
}

/// Which keyboard one has for this language. `now`: it is there, at this place and of this kind.
/// `only`: the kind is known already (only the keys to switch are asked).
fn kinds(p: &Rc<Page>, d: &adw::Dialog, code: &str, now: Option<(usize, String)>, only: Option<String>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("find-box");
    b.add_css_class("in-kinds");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    head.add_css_class("in-kinds-head");
    let round = |glyph: &str, says: &str| {
        let x = gtk::Button::builder().child(&Glyph::new(glyph, 18)).tooltip_text(says).valign(gtk::Align::Center).build();
        x.add_css_class("flat");
        x.update_property(&[gtk::accessible::Property::Label(says)]);
        x
    };
    let language = p.language(code);
    if now.is_none() {
        let back = round("chev-back", tr("nav.back"));
        back.connect_clicked(|x| {
            if let Some(s) = x.ancestor(gtk::Stack::static_type()).and_downcast::<gtk::Stack>() {
                s.set_visible_child_name("languages");
            }
        });
        head.append(&back);
    }
    let t = label(&language, &["k-h"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    t.set_hexpand(true);
    head.append(&t);
    let out = round("win-close", tr("common.close"));
    let d2 = d.downgrade();
    out.connect_clicked(move |_| {
        if let Some(d) = d2.upgrade() {
            d.close();
        }
    });
    head.append(&out);
    b.append(&head);

    let have = p.live.want.borrow().clone();
    let there = |v: &str| have.layouts.iter().any(|l| l.code == code && l.variant == v) && now.as_ref().is_none_or(|n| n.1 != v);
    let first = match (&now, &only) {
        (Some((_, v)), _) => v.clone(),
        (_, Some(v)) => v.clone(),
        _ => kb::arabic_kind(code, &have.layouts).to_string(),
    };
    let chosen = Rc::new(RefCell::new(first.clone()));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if only.is_none() {
        let q = label(tr("in.which_keyboard"), &["find-place"]);
        body.append(&q);
        let group: Cell<Option<gtk::CheckButton>> = Cell::new(None);
        let kind = |variant: &str, name: &str, keys: bool| {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.append(&label(name, &["k-name"]));
            if keys {
                let k = key_row::build(code, variant);
                k.add_css_class("in-keys");
                v.append(&k);
            }
            let c = gtk::CheckButton::builder().child(&v).build();
            c.add_css_class("k-radio");
            c.update_property(&[gtk::accessible::Property::Label(name)]);
            let one = group.take();
            c.set_group(one.as_ref());
            group.set(Some(one.unwrap_or_else(|| c.clone())));
            c.set_active(variant == first);
            c.set_sensitive(!there(variant));
            let (chosen, variant) = (chosen.clone(), variant.to_string());
            c.connect_toggled(move |c| {
                if c.is_active() {
                    chosen.replace(variant.clone());
                }
            });
            c
        };
        let known: Vec<&Known> = p.known.iter().filter(|k| k.code == code).collect();
        let mut seen: Vec<&str> = vec![];
        if code == "ara" {
            for (v, name) in ARABIC.iter().filter(|(v, _)| known.iter().any(|k| k.variant == *v)) {
                body.append(&kind(v, tr(name), true));
                seen.push(v);
            }
        } else {
            body.append(&kind("", &trf("in.usual_kind", &[&language]), true));
            seen.push("");
        }
        // (the kind in use stands there, too)
        if let Some(k) = known.iter().find(|k| k.variant == first && !seen.contains(&first.as_str())) {
            body.append(&kind(&k.variant, &k.name, true));
            seen.push(&k.variant);
        }
        let rest: Vec<_> = known.iter().filter(|k| !seen.contains(&k.variant.as_str())).collect();
        if !rest.is_empty() {
            let f = fold(tr("in.all_kinds"), "");
            for k in rest {
                f.add(&kind(&k.variant, &k.name, false));
            }
            body.append(&f.row);
        }
    }
    let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&body).build();
    b.append(&scroll);

    let keys = Rc::new(Cell::new(true));
    if now.is_none() && no_keys(&have) && p.taken.iter().any(Option::is_none) {
        let names: Vec<String> = ["kb.sw_alt_shift", "kb.sw_win_space"].into_iter().zip(&p.taken).filter(|(_, t)| t.is_none()).map(|(n, _)| ltr(tr(n))).collect();
        let r = kit::switch_row(Sign::None, &trf("in.switch_with", &[&names.join(tr("in.or"))]), "", true);
        let k2 = keys.clone();
        r.on_change(move |on| k2.set(on));
        b.append(&r.row);
    }
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    foot.add_css_class("in-kinds-foot");
    foot.set_halign(gtk::Align::End);
    let no = button(tr("common.cancel"));
    let d2 = d.downgrade();
    no.connect_clicked(move |_| {
        if let Some(d) = d2.upgrade() {
            d.close();
        }
    });
    let yes = main_button(&if now.is_some() { tr("in.use_this").to_string() } else { trf("in.add_it", &[&language]) });
    let (w, d2, code) = (Rc::downgrade(p), d.downgrade(), code.to_string());
    yes.connect_clicked(move |_| {
        let (Some(p), Some(d)) = (w.upgrade(), d2.upgrade()) else { return };
        d.close();
        let variant = chosen.borrow().clone();
        match &now {
            Some((i, was)) => {
                let i = *i;
                if *was != variant {
                    p.may_lose_latin(move |k| {
                        k.set_variant(i, &variant);
                    });
                }
            }
            None => add(&p, Layout::new(&code, &variant), keys.get()),
        }
    });
    foot.append(&no);
    foot.append(&yes);
    b.append(&foot);
    // (what is chosen is most often right: Enter takes it)
    yes.connect_map(|y| {
        let y = y.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(y) = y.upgrade() {
                y.grab_focus();
            }
        });
    });
    b
}

/// The keyboards for these words: without any, one for each language; else every variant, the ones
/// whose name begins so first.
fn matching<'a>(all: &'a [Known], text: &str) -> Vec<&'a Known> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return all.iter().filter(|k| k.variant.is_empty()).collect();
    }
    let mut v: Vec<(u8, &Known)> = all
        .iter()
        .filter_map(|k| {
            let n = k.name.to_lowercase();
            // (Arabic names with their article, too: "عربية" finds "العربية")
            let begins = n.starts_with(&t) || n.strip_prefix("ال").is_some_and(|n| n.starts_with(&t));
            let rank = if k.code == t && k.variant.is_empty() || begins && k.variant.is_empty() { 0 } else if begins { 1 } else if n.contains(&t) { 2 } else { return None };
            Some((rank, k))
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_found_by_name_and_code() {
        let k = |c: &str, v: &str, n: &str| Known { code: c.into(), variant: v.into(), name: n.into() };
        let all = [k("us", "", "English (US)"), k("us", "ara", "Arabic letters on US"), k("ara", "", "العربية"), k("fr", "", "French")];
        let names = |t: &str| matching(&all, t).iter().map(|k| k.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(""), ["English (US)", "العربية", "French"]);
        assert_eq!(names("عربية"), ["العربية"]);
        assert_eq!(names("ara")[0], "العربية", "its code before a name that begins so");
        assert!(names("zzz").is_empty());
    }
}
