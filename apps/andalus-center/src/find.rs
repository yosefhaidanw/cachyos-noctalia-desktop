//! Search over everything (Ctrl+K): pages, settings, tweaks, checks and apps, in the language of
//! the window or in English. It only opens the place; nothing is changed from here.
use crate::glyph::Glyph;
use crate::i18n::{lang, tr};
use crate::studio::Studio;
use crate::widgets;
use adw::prelude::*;
use crate::pages::machine;
use andalus_core::shape::Part;
use andalus_core::trouble::Manifest;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

const SHOWN: usize = 30;

#[derive(Debug, Clone)]
struct Hit {
    title: String,
    /// what it is, shown behind the title
    kind: &'static str,
    /// further words it is found by (the other language, the description)
    words: String,
    icon: &'static str,
    page: String,
    /// where on that page
    at: Option<String>,
}

/// Lower case; Arabic letters that people type either way made one; no vowel marks.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => Some('ا'),
            'ى' => Some('ي'),
            'ة' => Some('ه'),
            'ؤ' => Some('و'),
            'ئ' => Some('ي'),
            '\u{064B}'..='\u{0652}' | '\u{0640}' | '\u{0670}' => None,
            '\u{200E}' | '\u{200F}' | '\u{2066}'..='\u{2069}' => None,
            c => Some(c),
        })
        .collect()
}

/// How well a hit fits (lower is better); None = not at all. Every typed word has to be found.
fn score(q: &str, title: &str, words: &str) -> Option<u32> {
    let (q, t, w) = (plain(q), plain(title), plain(words));
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    let starts = |hay: &str, x: &str| hay.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(x) || p.strip_prefix("ال").is_some_and(|p| p.starts_with(x)));
    let mut sum = if t == q { 0 } else if t.starts_with(q) { 1 } else { 2 };
    for x in q.split_whitespace() {
        sum += if starts(&t, x) {
            0
        } else if t.contains(x) {
            4
        } else if starts(&w, x) {
            8
        } else if w.contains(x) && x.chars().count() > 2 {
            16
        } else {
            return None;
        };
    }
    Some(sum)
}

fn best<'a>(q: &str, all: &'a [Hit]) -> Vec<&'a Hit> {
    let typed = plain(q);
    // a place of this app found by one of its own words ("gpu") comes before programs with the
    // word in their name
    let own = |h: &Hit| h.icon != "apps" && h.at.is_none() && plain(&h.words).split_whitespace().any(|w| w == typed.trim());
    // (only the very name typed comes before that)
    let mut v: Vec<(u32, usize, &Hit)> = all.iter().enumerate().filter_map(|(i, h)| score(q, &h.title, &h.words).map(|s| (if own(h) { s.min(1) } else { s }, i, h))).collect();
    v.sort_by_key(|(s, i, _)| (*s, *i));
    v.into_iter().take(SHOWN).map(|(_, _, h)| h).collect()
}

fn hits(st: &Rc<Studio>) -> Vec<Hit> {
    let mut v = vec![];
    for (page, icon, words) in [
        ("dashboard", "home", "home dashboard status updates power mode quiet balanced تحديث الحالة لوحة وضع هادئ متوازن أداء"),
        ("center-apps", "apps", "apps software install remove برامج تثبيت حذف"),
        ("perf", "perf", "performance parts processor graphics memory disk أجزاء المعالج كرت الشاشة الذاكرة القرص"),
        ("sensors", "perf", "temperature heat fans sensors rpm حرارة سخونة مراوح"),
        ("troubleshoot", "tool", "troubleshoot fix problem repair إصلاح مشكلة خلل"),
        ("tweaks", "tune", "tweaks optimise تحسين"),
        ("center-look", "look", "look theme icons wallpaper cursor ثيم أيقونات خلفية مؤشر شريط"),
        ("games", "game", "games gaming ألعاب"),
        ("launch", "game", "steam launch options mangohud gamemode proton ستيم خيارات التشغيل"),
        ("eac", "game", "easy anti-cheat eac مكافحة الغش"),
        ("profiles", "prof", "profiles export import ملف شخصي"),
        ("history", "log", "history undo changes تراجع سجل التغييرات"),
        ("settings", "gear", "settings preferences إعدادات"),
    ] {
        v.push(Hit { title: crate::studio::page_title(page).into(), kind: tr("find.page"), words: words.into(), icon, page: page.into(), at: None });
    }
    for (at, title, icon, words) in [
        ("colors", tr("set.colors"), "look", "theme colours dark light لون ثيم داكن فاتح"),
        ("language", tr("menu.language"), "globe", "language arabic english لغة عربي انجليزي"),
        ("shape", tr("set.shape"), "shape", "shape tower laptop mini handheld شكل لابتوب برج"),
        ("about", tr("set.about"), "help", "about version إصدار"),
    ] {
        v.push(Hit { title: title.into(), kind: tr("page.settings"), words: words.into(), icon, page: "settings".into(), at: Some(at.into()) });
    }
    // the parts' own pages (a battery only where there is one)
    for (p, words) in [
        (Part::Cpu, "cpu processor load clock mode معالج حمل تردد وضع"),
        (Part::Gpu, "gpu graphics card driver fan vram كرت الشاشة رسوميات تعريف"),
        (Part::Ram, "ram memory swap zram ذاكرة رام"),
        (Part::Disk, "disk ssd drive space storage trim قرص مساحة تخزين"),
        (Part::Fans, "fans rpm speed noise مراوح مروحة سرعة صوت"),
        (Part::Battery, "battery charge limit health بطارية شحن"),
    ] {
        if p != Part::Battery || machine::found().battery {
            v.push(Hit { title: machine::part_name(p).into(), kind: tr("page.perf"), words: words.into(), icon: machine::part_icon(p), page: format!("part-{}", p.id()), at: None });
        }
    }
    let ctx = st.ctx.borrow().clone();
    if let Some(ctx) = ctx {
        use andalus_core::l10n::Lang;
        for t in ctx.tweaks.iter() {
            let look = crate::engine::Ctx::is_look(t);
            v.push(Hit {
                title: t.name_in(lang()).to_string(),
                kind: if look { crate::studio::page_title("center-look") } else { tr("page.tweaks") },
                words: format!("{} {} {}", t.name_in(Lang::En), t.name_in(Lang::Ar), t.description),
                icon: if look { "look" } else { "tune" },
                page: if look { "center-look" } else { "tweaks" }.into(),
                at: Some(t.id.clone()),
            });
        }
        for a in &ctx.cat.apps {
            v.push(Hit {
                title: crate::i18n::app_name(a),
                kind: if ctx.installed.contains_key(&a.id) { tr("find.app_here") } else { tr("find.app") },
                words: format!("{} {}", a.name, a.description),
                icon: "apps",
                page: "center-apps".into(),
                at: Some(a.name.clone()),
            });
        }
    }
    v
}

/// The troubleshooting tools (their list is a file of its own).
fn tools(m: &Manifest) -> Vec<Hit> {
    let l = lang();
    m.tool
        .iter()
        .map(|t| Hit {
            title: t.name.get(l).to_string(),
            kind: tr("page.troubleshoot"),
            words: format!("{} {} {} {}", t.name.en, t.name.ar, t.desc.en, t.desc.ar),
            icon: "tool",
            page: "troubleshoot".into(),
            at: Some(t.id.clone()),
        })
        .collect()
}

fn row(h: &Hit) -> gtk::ListBoxRow {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    b.append(&Glyph::new(h.icon, 20));
    let l = gtk::Label::new(Some(&h.title));
    l.set_xalign(0.0);
    l.set_hexpand(true);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.add_css_class("find-title");
    b.append(&l);
    let k = gtk::Label::new(Some(h.kind));
    k.add_css_class("find-kind");
    b.append(&k);
    let r = gtk::ListBoxRow::new();
    r.set_child(Some(&b));
    r.update_property(&[gtk::accessible::Property::Label(&format!("{}, {}", h.title, h.kind))]);
    r
}

pub fn open(st: &Rc<Studio>) {
    if st.mode.get() != crate::studio::Mode::Center || st.running.get() {
        return;
    }
    let entry = gtk::SearchEntry::builder().placeholder_text(tr("find.hint")).hexpand(true).build();
    entry.add_css_class("find-entry");
    let list = gtk::ListBox::new();
    list.add_css_class("find-list");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    let none = widgets::label(tr("find.none"), &["dim"]);
    none.set_halign(gtk::Align::Center);
    none.set_margin_top(36);
    none.set_margin_bottom(36);
    let start = widgets::label(tr("find.start"), &["dim"]);
    start.set_margin_top(28);
    start.set_margin_bottom(28);
    start.set_halign(gtk::Align::Center);
    start.set_justify(gtk::Justification::Center);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("find-box");
    b.append(&entry);
    b.append(&start);
    b.append(&none);
    b.append(&sc);
    let d = adw::Dialog::builder().title(tr("find.title")).content_width(620).content_height(520).child(&b).build();
    d.add_css_class("find-dialog");

    let all = Rc::new(RefCell::new(hits(st)));
    let shown: Rc<RefCell<Vec<Hit>>> = Rc::default();
    // the text the list was made for (the field tells about typing a moment later)
    let made: Rc<RefCell<Option<glib::GString>>> = Rc::default();
    let fill: Rc<dyn Fn()> = {
        let (all, shown, made, list, entry, none, start, sc) = (all.clone(), shown.clone(), made.clone(), list.clone(), entry.downgrade(), none.clone(), start.clone(), sc.clone());
        Rc::new(move || {
            let Some(entry) = entry.upgrade() else { return };
            let q = entry.text();
            made.replace(Some(q.clone()));
            let v: Vec<Hit> = best(&q, &all.borrow()).into_iter().cloned().collect();
            list.remove_all();
            for h in &v {
                list.append(&row(h));
            }
            list.select_row(list.row_at_index(0).as_ref());
            let empty = q.trim().is_empty();
            start.set_visible(empty);
            none.set_visible(!empty && v.is_empty());
            sc.set_visible(!v.is_empty());
            shown.replace(v);
        })
    };
    fill();
    // after quick typing the list may still be the one of the text before
    let catch_up = {
        let fill = fill.clone();
        move |e: &gtk::SearchEntry| {
            if made.borrow().as_ref() != Some(&e.text()) {
                fill();
            }
        }
    };
    entry.connect_search_changed(catch_up.clone());
    let catch = catch_up.clone();
    let go: Rc<dyn Fn(i32)> = {
        let (w, d, shown) = (Rc::downgrade(st), d.downgrade(), shown.clone());
        Rc::new(move |i| {
            let hit = usize::try_from(i).ok().and_then(|i| shown.borrow().get(i).cloned());
            let (Some(st), Some(d), Some(h)) = (w.upgrade(), d.upgrade(), hit) else { return };
            d.close();
            st.go_at(&h.page, h.at.clone());
        })
    };
    let g = go.clone();
    list.connect_row_activated(move |_, r| g(r.index()));
    let (g, l) = (go, list.clone());
    entry.connect_activate(move |e| {
        catch_up(e);
        if let Some(r) = l.selected_row() {
            g(r.index());
        }
    });
    // the arrows move in the list while the typing goes on
    let keys = gtk::EventControllerKey::new();
    let (l, e) = (list.clone(), entry.downgrade());
    keys.connect_key_pressed(move |_, k, _, _| {
        let step = match k {
            gtk::gdk::Key::Down => 1,
            gtk::gdk::Key::Up => -1,
            _ => return glib::Propagation::Proceed,
        };
        // the arrow is for the list of what is typed now
        if let Some(e) = e.upgrade() {
            catch(&e);
        }
        let at = l.selected_row().map_or(0, |r| r.index());
        if let Some(r) = l.row_at_index((at + step).max(0)) {
            l.select_row(Some(&r));
            // keep it in view without taking the keyboard from the field
            if let (Some(sc), Some(b)) = (l.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>(), r.compute_bounds(&l)) {
                let a = sc.vadjustment();
                a.clamp_page(f64::from(b.y()), f64::from(b.y() + b.height()));
            }
        }
        glib::Propagation::Stop
    });
    entry.add_controller(keys);
    let dc = d.downgrade();
    entry.connect_stop_search(move |_| {
        if let Some(d) = dc.upgrade() {
            d.close();
        }
    });
    // the tools' names come from a file: added when they are there
    st.spawn(async move {
        if let Ok(m) = crate::engine::bg(Manifest::load).await {
            all.borrow_mut().extend(tools(&m));
            fill();
        }
    });
    d.set_focus(Some(&entry));
    d.present(Some(&st.win));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_is_found_however_it_is_typed() {
        assert!(score("الالعاب", "الألعاب", "").is_some());
        assert!(score("العاب", "الألعاب", "").is_some(), "without the article");
        assert!(score("شاشه", "كرت الشاشة", "").is_some());
        assert!(score("الشاشة سوداء", "الشاشة سوداء بعد التحديث", "").is_some());
        assert!(score("طابعة", "الألعاب", "games").is_none());
        assert!(score("  ", "الألعاب", "").is_none());
    }

    #[test]
    fn the_name_comes_before_the_description() {
        let h = |t: &str, w: &str| Hit { title: t.into(), kind: "", words: w.into(), icon: "apps", page: String::new(), at: None };
        let all = [h("Discord", "chat for games on steam"), h("Steam", "games"), h("SteamTinkerLaunch", "")];
        let v: Vec<&str> = best("steam", &all).iter().map(|h| h.title.as_str()).collect();
        assert_eq!(v, ["Steam", "SteamTinkerLaunch", "Discord"]);
        // a place of the app found by its own word: after that very name, before longer names
        let mut all = Vec::from(all);
        all.insert(0, Hit { icon: "game", ..h("Game launch options", "steam proton") });
        let v: Vec<&str> = best("steam", &all).iter().map(|h| h.title.as_str()).collect();
        assert_eq!(v, ["Steam", "Game launch options", "SteamTinkerLaunch", "Discord"]);
    }
}
