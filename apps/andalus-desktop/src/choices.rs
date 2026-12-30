//! The controls of a widget's options on the arranging screen (arrange.rs) that GTK has no ready ones for:
//! colours with one's own among them, backgrounds as small pictures, sliders, and one's apps. Each is told
//! what is chosen (`Say`) and says what was picked (`Set`); none of them moves when something is picked.
use crate::i18n::t;
use crate::look;
use crate::more::{self, App};
use crate::visual::{hex_rgb, hsl_to_rgb};
use crate::widgets::{Item, Opt};
use gtk::{gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What was picked (None: the widget's own).
pub type Set = Rc<dyn Fn(Option<String>)>;
/// A list that is made again after a choice in it, by its own rows.
type Again = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
/// Show what the widget has now.
pub type Say = Box<dyn Fn(&Item)>;

pub const CSS: &str = r#"
.arrange-panel .tabs { padding: 0 16px 10px 16px; }
.arrange-panel .tabs button { min-height: 36px; padding: 0 5px; border-radius: 12px; font-size: 13.5px; font-weight: 600; background: alpha(@window_fg_color, 0.06); }
.arrange-panel .tabs button:hover { background: alpha(@window_fg_color, 0.12); }
.arrange-panel .tabs button:checked { background: alpha(@accent_bg_color, 0.92); color: @accent_fg_color; }
.arrange-panel .acts { padding: 8px 16px 10px 16px; border-top: 1px solid alpha(@window_fg_color, 0.09); }
.arrange-panel .acts button.choice { min-height: 36px; min-width: 36px; padding: 0 8px; }
.arrange-panel button.card { min-height: 0; padding: 4px 4px 5px 4px; border-radius: 13px; background: alpha(@window_fg_color, 0.05); border: 2px solid transparent; font-weight: 550; font-size: 12.5px; }
.arrange-panel button.card:hover { background: alpha(@window_fg_color, 0.11); }
.arrange-panel button.card:checked, .arrange-panel button.card.on { border-color: @accent_color; background: alpha(@accent_bg_color, 0.16); }
.arrange-panel button.card .swatch { min-height: 34px; border-radius: 9px; }
.arrange-panel button.colour.on { border-color: @window_fg_color; box-shadow: 0 0 0 2px @window_bg_color inset; }
.arrange-panel .value { font-size: 13px; color: alpha(@window_fg_color, 0.70); }
.arrange-panel scale, popover.arrange-pop scale { padding: 6px 4px; min-height: 22px; }
.arrange-panel scale trough, popover.arrange-pop scale trough { min-height: 6px; border-radius: 6px; background: alpha(@window_fg_color, 0.16); border: none; }
.arrange-panel scale highlight { min-height: 6px; min-width: 0; margin: 0; border-radius: 6px; background: @accent_bg_color; border: none; }
.arrange-panel scale:disabled, .arrange-panel button.colour:disabled { opacity: 0.35; }
.arrange-panel scale slider, popover.arrange-pop scale slider { min-width: 18px; min-height: 18px; margin: -7px; border-radius: 99px; background: white; border: 1px solid alpha(black, 0.35); box-shadow: none; }
.arrange-panel scale:focus-visible slider, popover.arrange-pop scale:focus-visible slider { outline: 2px solid @accent_color; outline-offset: 1px; }
popover.arrange-pop scale trough { min-height: 12px; }
popover.arrange-pop scale highlight { min-width: 0; margin: 0; background: none; border: none; }
popover.arrange-pop entry { min-height: 36px; border-radius: 10px; background-color: alpha(@window_fg_color, 0.07); color: @window_fg_color; caret-color: @window_fg_color; border: 1px solid transparent; box-shadow: none; }
popover.arrange-pop entry.error { border-color: #C6393F; }
popover.arrange-pop .shown { min-width: 44px; border-radius: 10px; border: 1px solid alpha(@window_fg_color, 0.2); }
.arrange-panel .app { padding: 3px 4px 3px 8px; border-radius: 12px; background: alpha(@window_fg_color, 0.05); }
.arrange-panel button.found { min-height: 40px; padding: 0 10px; border-radius: 12px; background: transparent; font-weight: 550; }
"#;

/// CSS of one widget alone.
fn paint(w: &impl IsA<gtk::Widget>, css: &str) -> gtk::CssProvider {
    let p = gtk::CssProvider::new();
    p.load_from_string(css);
    #[allow(deprecated)]
    w.style_context().add_provider(&p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    p
}

fn named(b: &(impl IsA<gtk::Widget> + IsA<gtk::Accessible>), name: &str) {
    b.set_tooltip_text(Some(name));
    b.update_property(&[gtk::accessible::Property::Label(name)]);
}

fn flow(per_line: u32) -> gtk::FlowBox {
    let row = gtk::FlowBox::new();
    row.set_selection_mode(gtk::SelectionMode::None);
    row.set_row_spacing(6);
    row.set_column_spacing(6);
    row.set_max_children_per_line(per_line);
    row
}

/// One of several is on; a press on it leaves it on.
fn one_of(all: &[(gtk::ToggleButton, String)], now: &str) {
    all.iter().for_each(|(b, v)| b.set_active(v == now));
}

/// Words to pick from.
pub fn picks(of: &'static [(&'static str, &'static str, &'static str)], key: &'static str, set: Set) -> (gtk::Widget, Say) {
    let row = flow(4);
    let mut all = vec![];
    for (n, (v, en, ar)) in of.iter().enumerate() {
        let b = gtk::ToggleButton::with_label(t(en, ar));
        b.add_css_class("choice");
        named(&b, t(en, ar));
        let set = set.clone();
        b.connect_clicked(move |b| {
            b.set_active(true);
            // (the first is the default: nothing to keep)
            set((n > 0).then(|| v.to_string()));
        });
        row.insert(&b, -1);
        all.push((b, v.to_string()));
    }
    (row.upcast(), Box::new(move |i| one_of(&all, i.get(key))))
}

/// Colours to pick from, the last of them one's own.
pub fn colours(of: &'static [(&'static str, &'static str, &'static str)], key: &'static str, set: Set) -> (gtk::Widget, Say) {
    let row = flow(7);
    let mut all = vec![];
    for (n, (v, en, ar)) in of.iter().enumerate() {
        let b = gtk::ToggleButton::new();
        b.add_css_class("colour");
        let by_itself = n == 0 && en.starts_with("By itself");
        let css = match *v {
            // (half light, half dark: it goes by the ground)
            _ if by_itself => "linear-gradient(135deg, #F7F7FA 50%, #15171B 50%)".to_string(),
            "" if n == 0 && key == "color" => "linear-gradient(135deg, #F08F7A, #F2C46D, #8FD3A8, #9DB8FF, #D5A6F2)".into(),
            "" => "#F5F2EB".into(),
            "white" => "#F7F7FA".into(),
            "accent" => crate::app::accent_from_theme().to_str().to_string(),
            h => h.into(),
        };
        paint(&b, &format!("button.colour, button.colour:hover {{ background: {css}; }}"));
        b.set_halign(gtk::Align::Start);
        named(&b, t(en, ar));
        let set = set.clone();
        b.connect_clicked(move |b| {
            b.set_active(true);
            set((n > 0).then(|| v.to_string()));
        });
        row.insert(&b, -1);
        all.push((b, v.to_string()));
    }
    let (own, see) = own_colour("colour", set);
    own.set_halign(gtk::Align::Start);
    row.insert(&own, -1);
    (
        row.upcast(),
        Box::new(move |i| {
            let now = i.get(key);
            one_of(&all, now);
            see(Some(now).filter(|n| look::is_hex(n) && !all.iter().any(|a| a.1 == *n)));
        }),
    )
}

/// The backgrounds, each as a small picture of itself.
pub fn cards(set: Set) -> (gtk::Widget, Say) {
    let row = flow(4);
    row.set_min_children_per_line(4);
    row.set_homogeneous(true);
    let mut all = vec![];
    // (over a picture's worth of colours, so that it shows what is seen through it)
    let under = "linear-gradient(120deg, #39607A, #C98A5E 60%, #E9D9B8)";
    for (v, en, ar) in look::CARDS {
        let css = match *v {
            "none" => format!("background: {under};"),
            "faint" => format!("background: linear-gradient(alpha(@window_bg_color, 0.30), alpha(@window_bg_color, 0.30)), {under};"),
            "glass" => format!("background: linear-gradient(alpha(@window_bg_color, 0.62), alpha(@window_bg_color, 0.62)), {under};"),
            "light" => format!("background: linear-gradient(alpha(#EDEEF2, 0.74), alpha(#EDEEF2, 0.74)), {under};"),
            "white" => "background: #FFFFFF;".into(),
            "dark" => format!("background: linear-gradient(alpha(#08080A, 0.66), alpha(#08080A, 0.66)), {under};"),
            _ => "background: #050506;".into(),
        };
        let b = gtk::ToggleButton::new();
        b.add_css_class("card");
        b.set_child(Some(&swatch(&css, t(en, ar)).0));
        named(&b, t(en, ar));
        let set = set.clone();
        b.connect_clicked(move |b| {
            b.set_active(true);
            set(Some(v.to_string()));
        });
        row.insert(&b, -1);
        all.push((b, v.to_string()));
    }
    let (own, see) = own_colour("card", set);
    row.insert(&own, -1);
    (
        row.upcast(),
        Box::new(move |i| {
            let now = i.get("card");
            one_of(&all, now);
            see(Some(now).filter(|n| look::is_hex(n)));
        }),
    )
}

fn swatch(css: &str, name: &str) -> (gtk::Box, gtk::CssProvider) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 3);
    let s = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    s.add_css_class("swatch");
    let p = paint(&s, &format!(".swatch {{ {css} }}"));
    b.append(&s);
    let l = gtk::Label::new(Some(name));
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    b.append(&l);
    (b, p)
}

type See = Rc<dyn Fn(Option<&str>)>;

/// The button for a colour of one's own: three sliders and its number, in a panel that is made when it is
/// opened first. `class`: a round "colour", or a "card" with its name.
fn own_colour(class: &'static str, set: Set) -> (gtk::MenuButton, See) {
    let rainbow = "conic-gradient(#E66, #EC6, #6D8, #6CE, #88F, #E7D, #E66)";
    let name = t("Your own colour", "لون من اختيارك");
    let b = gtk::MenuButton::new();
    named(&b, name);
    b.set_always_show_arrow(false);
    let look = if class == "card" {
        let (c, p) = swatch(&format!("background: {rainbow};"), t("Yours", "لونك"));
        b.set_child(Some(&c));
        p
    } else {
        b.set_child(Some(&gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        gtk::CssProvider::new()
    };
    let round = b.first_child().unwrap_or_else(|| b.clone().upcast());
    round.add_css_class(class);
    if class != "card" {
        #[allow(deprecated)]
        round.style_context().add_provider(&look, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        look.load_from_string(&format!("button.colour, button.colour:hover {{ background: {rainbow}; }}"));
    }
    let now: Rc<RefCell<String>> = Rc::default();
    let pop = gtk::Popover::new();
    pop.add_css_class("arrange-pop");
    let (n, p2) = (now.clone(), pop.downgrade());
    let first = Cell::new(true);
    // (what the panel shows follows the choice, also when it was undone)
    let show: Rc<RefCell<Option<See>>> = Rc::default();
    let sh = show.clone();
    pop.connect_show(move |_| {
        if let Some(p) = p2.upgrade().filter(|_| first.replace(false)) {
            let (body, see) = mixer(set.clone());
            crate::panels::set_direction_deep(body.upcast_ref());
            p.set_child(Some(&body));
            see(Some(n.borrow().as_str()).filter(|n| !n.is_empty()));
            sh.replace(Some(see));
        }
    });
    b.set_popover(Some(&pop));
    let see: See = Rc::new(move |hex: Option<&str>| {
        now.replace(hex.unwrap_or("").into());
        let back = hex.unwrap_or(rainbow);
        look.load_from_string(&if class == "card" { format!(".swatch {{ background: {back}; }}") } else { format!("button.colour, button.colour:hover {{ background: {back}; }}") });
        if hex.is_some() {
            round.add_css_class("on");
        } else {
            round.remove_css_class("on");
        }
        if let Some(s) = show.borrow().as_ref() {
            s(hex);
        }
    });
    (b, see)
}

/// Hue, strength and lightness, and the number (#RRGGBB) to type or copy.
fn mixer(set: Set) -> (gtk::Box, See) {
    let o = gtk::Box::new(gtk::Orientation::Vertical, 2);
    o.set_size_request(268, -1);
    let quiet = Rc::new(Cell::new(false));
    let mut sliders = vec![];
    for (name, max) in [(t("Colour", "اللون"), 359.0), (t("Strength", "التشبع"), 100.0), (t("Lightness", "السطوع"), 100.0)] {
        let l = gtk::Label::new(Some(name));
        l.add_css_class("note");
        l.set_xalign(0.0);
        o.append(&l);
        let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, max, 1.0);
        s.set_draw_value(false);
        s.add_css_class("ltr");
        s.set_direction(gtk::TextDirection::Ltr);
        s.update_property(&[gtk::accessible::Property::Label(name)]);
        o.append(&s);
        let p = paint(&s, "");
        // (the trough is a node of its own)
        if let Some(tr) = s.first_child() {
            #[allow(deprecated)]
            tr.style_context().add_provider(&p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2);
        }
        sliders.push((s, p));
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_margin_top(8);
    let e = gtk::Entry::new();
    e.set_max_length(7);
    e.set_hexpand(true);
    e.set_width_chars(9);
    e.add_css_class("ltr");
    e.set_direction(gtk::TextDirection::Ltr);
    named(&e, t("The colour's number, like #7FD0E0", "رقم اللون، مثل ‎#7FD0E0"));
    let shown = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    shown.add_css_class("shown");
    let sp = paint(&shown, "");
    row.append(&e);
    row.append(&shown);
    o.append(&row);
    let sliders = Rc::new(sliders);
    let hsl = {
        let s = sliders.clone();
        move || (s[0].0.value(), s[1].0.value() / 100.0, s[2].0.value() / 100.0)
    };
    // the troughs show what each slider would make of the colour
    let tint = {
        let (s, hsl) = (sliders.clone(), hsl.clone());
        Rc::new(move |c: &str| {
            let (h, sa, l) = hsl();
            let row = |f: &dyn Fn(f64) -> [f64; 3]| (0..=6).map(|k| look::hex(f(k as f64 / 6.0))).collect::<Vec<_>>().join(", ");
            let all = [row(&|t| hsl_to_rgb(t * 359.0, sa.max(0.35), l.clamp(0.4, 0.75))), row(&|t| hsl_to_rgb(h, t, l.clamp(0.15, 0.85))), row(&|t| hsl_to_rgb(h, sa, t))];
            for ((_, p), g) in s.iter().zip(all) {
                p.load_from_string(&format!("trough {{ background: linear-gradient(to right, {g}); }}"));
            }
            sp.load_from_string(&format!(".shown {{ background: {c}; }}"));
        })
    };
    let put = {
        let (s, q, e, tint) = (sliders.clone(), quiet.clone(), e.clone(), tint.clone());
        move |hex: &str, text: bool| {
            let Some(c) = hex_rgb(hex) else { return };
            q.set(true);
            let (h, sa, l) = look::hsl(c);
            // (a grey has no hue: the slider stays where it is)
            if sa > 0.004 {
                s[0].0.set_value(h);
            }
            s[1].0.set_value(sa * 100.0);
            s[2].0.set_value(l * 100.0);
            if text {
                e.set_text(hex);
                e.remove_css_class("error");
            }
            q.set(false);
            tint(hex);
        }
    };
    for (s, _) in sliders.iter() {
        let (q, hsl, e, set, tint) = (quiet.clone(), hsl.clone(), e.clone(), set.clone(), tint.clone());
        s.connect_value_changed(move |_| {
            if q.get() {
                return;
            }
            let (h, s, l) = hsl();
            let c = look::hex(hsl_to_rgb(h, s, l));
            q.set(true);
            e.set_text(&c);
            e.remove_css_class("error");
            q.set(false);
            tint(&c);
            set(Some(c));
        });
    }
    let (q, p2) = (quiet.clone(), put.clone());
    e.connect_changed(move |e| {
        if q.get() {
            return;
        }
        let mut c = e.text().trim().to_uppercase();
        if !c.starts_with('#') {
            c.insert(0, '#');
        }
        if look::is_hex(&c) {
            e.remove_css_class("error");
            p2(&c, false);
            set(Some(c));
        } else {
            e.add_css_class("error");
        }
    });
    let see: See = Rc::new(move |hex: Option<&str>| {
        let hex = hex.unwrap_or("#5B8DB8");
        // (not while it is being typed or slid: it is there already)
        if !e.text().eq_ignore_ascii_case(hex) {
            put(hex, !e.has_focus() && !e.first_child().is_some_and(|t| t.has_focus()));
        }
    });
    (o, see)
}

/// A slider with its value beside the name.
pub fn scale(opt: &'static Opt, (from, to, step): (i32, i32, i32), set: Set) -> (gtk::Widget, Say) {
    let key = opt.key;
    let o = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let l = gtk::Label::new(Some(t(opt.en, opt.ar)));
    l.add_css_class("option");
    l.set_xalign(0.0);
    l.set_hexpand(true);
    let v = gtk::Label::new(None);
    v.add_css_class("value");
    v.add_css_class("option");
    row.append(&l);
    row.append(&v);
    o.append(&row);
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, from as f64, to as f64, step as f64);
    s.set_draw_value(false);
    s.update_property(&[gtk::accessible::Property::Label(t(opt.en, opt.ar))]);
    o.append(&s);
    let (quiet, usual) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(0)));
    let words = move |n: i32| if key == "strength" { format!("\u{2066}{n}%\u{2069}") } else { n.to_string() };
    let (q, u, v2) = (quiet.clone(), usual.clone(), v.clone());
    s.connect_value_changed(move |s| {
        if q.get() {
            return;
        }
        let n = ((s.value() / step as f64).round() as i32 * step).clamp(from, to);
        v2.set_text(&words(n));
        set((n != u.get()).then(|| n.to_string()));
    });
    (
        o.upcast(),
        Box::new(move |i| {
            usual.set(look::usual(i, key));
            let n = i.settings.get(key).and_then(|v| v.as_str()).and_then(|v| v.parse::<i32>().ok()).unwrap_or(usual.get());
            // (nor is it pulled to a step while it is held)
            if (s.value() - n as f64).abs() >= step as f64 / 2.0 {
                quiet.set(true);
                s.set_value(n as f64);
                quiet.set(false);
            }
            v.set_text(&words(n));
        }),
    )
}

/// One's apps in their order, each with its way up and out, and a search among those installed.
pub fn apps(key: &'static str, set: Set) -> (gtk::Widget, Say) {
    let o = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let (mine, found) = (gtk::Box::new(gtk::Orientation::Vertical, 4), gtk::Box::new(gtk::Orientation::Vertical, 2));
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(t("Search for an app to add", "ابحث عن تطبيق لإضافته")));
    o.append(&mine);
    o.append(&search);
    o.append(&found);
    let all: Rc<RefCell<Vec<App>>> = Rc::default();
    let now: Rc<RefCell<Vec<String>>> = Rc::default();
    let keep = {
        let now = now.clone();
        move |l: Vec<String>| {
            now.replace(l.clone());
            set((!l.is_empty()).then(|| l.join("\n")));
        }
    };
    let again: Again = Rc::default();
    let redo = {
        let a = Rc::downgrade(&again);
        move || {
            let f = a.upgrade().and_then(|a| a.borrow().clone());
            if let Some(f) = f {
                f();
            }
        }
    };
    let fill = {
        // (the widget's own closures hold the boxes; the boxes do not hold them)
        let (all, now, mine, found, search, redo) = (all.clone(), now.clone(), mine.downgrade(), found.downgrade(), search.downgrade(), redo.clone());
        move || {
            let (Some(mine), Some(found), Some(search)) = (mine.upgrade(), found.upgrade(), search.upgrade()) else { return };
            for b in [&mine, &found] {
                while let Some(c) = b.first_child() {
                    b.remove(&c);
                }
            }
            let (all, list) = (all.borrow(), now.borrow().clone());
            let picture = |a: Option<&App>| {
                let i = gtk::Image::new();
                match a.and_then(|a| gio::Icon::for_string(&a.icon).ok()) {
                    Some(x) => i.set_from_gicon(&x),
                    None => i.set_icon_name(Some("application-x-executable-symbolic")),
                }
                i.set_pixel_size(24);
                i
            };
            for (n, id) in list.iter().enumerate() {
                let a = all.iter().find(|a| a.id == *id);
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                row.add_css_class("app");
                row.append(&picture(a));
                let l = gtk::Label::new(Some(a.map_or(id.trim_end_matches(".desktop"), |a| &a.name)));
                l.set_xalign(0.0);
                l.set_hexpand(true);
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                row.append(&l);
                let name = l.text().to_string();
                for (icon, tip, up) in [("go-up-symbolic", t("Move up", "إلى الأعلى"), true), ("list-remove-symbolic", t("Remove", "إزالة"), false)] {
                    let b = gtk::Button::from_icon_name(icon);
                    b.add_css_class("flat");
                    b.set_tooltip_text(Some(tip));
                    b.update_property(&[gtk::accessible::Property::Label(&format!("{tip}: {name}"))]);
                    b.set_sensitive(!up || n > 0);
                    let (keep, redo, mut l) = (keep.clone(), redo.clone(), list.clone());
                    if up && n > 0 {
                        l.swap(n, n - 1);
                    } else if !up {
                        l.remove(n);
                    }
                    b.connect_clicked(move |_| {
                        keep(l.clone());
                        let redo = redo.clone();
                        // (not while the button that goes is still being pressed)
                        glib::idle_add_local_once(redo);
                    });
                    row.append(&b);
                }
                mine.append(&row);
            }
            let words = search.text().trim().to_lowercase();
            if list.len() >= more::APPS {
                let l = gtk::Label::new(Some(t("There is no room for more", "لا مكان للمزيد")));
                l.add_css_class("note");
                found.append(&l);
            } else {
                for a in all.iter().filter(|a| more::is_app(&a.id) && !list.contains(&a.id) && a.name.to_lowercase().contains(&words)).take(if words.is_empty() { 5 } else { 8 }) {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                    row.append(&picture(Some(a)));
                    let l = gtk::Label::new(Some(&a.name));
                    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    l.set_xalign(0.0);
                    l.set_hexpand(true);
                    row.append(&l);
                    row.append(&gtk::Image::from_icon_name("list-add-symbolic"));
                    let b = gtk::Button::new();
                    b.add_css_class("found");
                    b.set_child(Some(&row));
                    b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", t("Add", "إضافة"), a.name))]);
                    let (keep, redo, mut l) = (keep.clone(), redo.clone(), list.clone());
                    l.push(a.id.clone());
                    b.connect_clicked(move |_| {
                        keep(l.clone());
                        let redo = redo.clone();
                        glib::idle_add_local_once(redo);
                    });
                    found.append(&b);
                }
            }
            crate::panels::set_direction_deep(mine.upcast_ref());
            crate::panels::set_direction_deep(found.upcast_ref());
        }
    };
    again.replace(Some(Rc::new(fill)));
    let r = redo.clone();
    search.connect_search_changed(move |_| r());
    let (r, to) = (redo.clone(), all);
    glib::spawn_future_local(async move {
        let got = gio::spawn_blocking(more::apps).await.unwrap_or_default();
        to.replace(got);
        r();
    });
    (
        o.upcast(),
        Box::new(move |i| {
            let l = more::chosen_apps(i);
            debug_assert_eq!(key, "apps");
            // (`again` lives as long as this)
            if *now.borrow() != l || again.borrow().is_none() {
                now.replace(l);
                redo();
            }
        }),
    )
}
