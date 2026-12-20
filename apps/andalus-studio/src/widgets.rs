//! Small building blocks shared by the pages.
use crate::engine::Level;
use adw::prelude::*;
use gtk::{gdk, glib};

pub fn load_css() {
    let p = gtk::CssProvider::new();
    p.load_from_string(include_str!("style.css"));
    if let Some(d) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 10);
    }
}

pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_max_width_chars(110);
    l.set_xalign(0.0);
    for c in classes {
        l.add_css_class(c);
    }
    l
}

pub fn badge(text: &str, kind: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("badge");
    if !kind.is_empty() {
        l.add_css_class(kind);
    }
    l.set_valign(gtk::Align::Center);
    l
}

/// Risk badge of a tweak (root, package, removal, service, file, firewall, desktop, kernel, boot).
pub fn risk_badge(risk: &str) -> gtk::Label {
    let kind = match risk {
        "removal" | "kernel" | "boot" => "danger",
        "root" | "firewall" => "warn",
        "desktop" => "accent",
        "package" | "service" | "file" => "info",
        _ => "",
    };
    let key = format!("risk.{risk}");
    let t = crate::i18n::try_tr(&key).unwrap_or(risk);
    let b = badge(t, kind);
    if let Some(tip) = crate::i18n::try_tr(&format!("risk.{risk}.tip")) {
        b.set_tooltip_text(Some(tip));
    }
    b
}

pub fn level_icon(l: Level) -> gtk::Image {
    let (name, class) = match l {
        Level::Ok => ("emblem-ok-symbolic", "level-ok"),
        Level::Warn => ("dialog-warning-symbolic", "level-warn"),
        Level::Fail => ("dialog-error-symbolic", "level-fail"),
        Level::Info => ("dialog-information-symbolic", "level-info"),
    };
    let i = gtk::Image::from_icon_name(name);
    i.add_css_class(class);
    i.set_pixel_size(20);
    i
}

pub fn icon_tile(icon: &str, size: i32) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("icon-tile");
    b.set_valign(gtk::Align::Center);
    let i = gtk::Image::from_icon_name(icon);
    i.set_pixel_size(size);
    i.set_valign(gtk::Align::Center);
    i.set_halign(gtk::Align::Center);
    b.set_valign(gtk::Align::Center);
    b.set_size_request(56, 56);
    b.set_homogeneous(true);
    b.append(&i);
    b
}

/// A page: scrolled, clamped column with a big header. Returns (page widget, body box).
pub fn page(icon: &str, title: &str, subtitle: &str) -> (gtk::ScrolledWindow, gtk::Box) {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 24);
    body.set_margin_top(36);
    body.set_margin_bottom(36);
    body.set_margin_start(28);
    body.set_margin_end(28);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    head.append(&icon_tile(icon, 28));
    let txt = gtk::Box::new(gtk::Orientation::Vertical, 4);
    txt.set_valign(gtk::Align::Center);
    txt.set_hexpand(true);
    let t = label(title, &["page-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    txt.append(&t);
    if !subtitle.is_empty() {
        txt.append(&label(subtitle, &["page-sub"]));
    }
    head.append(&txt);
    body.append(&head);
    let clamp = adw::Clamp::builder().maximum_size(900).tightening_threshold(640).child(&body).build();
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).vexpand(true).build();
    (sc, body)
}

pub fn group(title: &str, desc: &str) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    g.set_title(&glib::markup_escape_text(title));
    if !desc.is_empty() {
        g.set_description(Some(&glib::markup_escape_text(desc)));
    }
    g
}

/// A boxed list (keyboard-navigable rows) for custom rows.
pub fn boxed_list() -> gtk::ListBox {
    let l = gtk::ListBox::new();
    l.add_css_class("boxed-list");
    l.set_selection_mode(gtk::SelectionMode::None);
    l
}

pub fn spinner_box(text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 14);
    b.set_margin_top(60);
    b.set_margin_bottom(60);
    b.set_halign(gtk::Align::Center);
    let s = adw::Spinner::new();
    s.set_size_request(40, 40);
    b.append(&s);
    let l = label(text, &["dim"]);
    l.set_halign(gtk::Align::Center);
    b.append(&l);
    b
}

pub fn action_row(title: &str, subtitle: &str) -> adw::ActionRow {
    let r = adw::ActionRow::new();
    r.set_use_markup(false);
    r.set_title(title);
    if !subtitle.is_empty() {
        r.set_subtitle(subtitle);
    }
    r.set_subtitle_lines(3);
    r
}

pub fn switch_row(title: &str, subtitle: &str, active: bool) -> adw::SwitchRow {
    let r = adw::SwitchRow::new();
    r.set_use_markup(false);
    r.set_title(title);
    if !subtitle.is_empty() {
        r.set_subtitle(subtitle);
    }
    r.set_active(active);
    r
}

/// Package names as wrapping chips.
pub fn chips(items: &[String], kind: &str) -> adw::WrapBox {
    let w = adw::WrapBox::new();
    w.set_child_spacing(6);
    w.set_line_spacing(6);
    for it in items {
        let l = gtk::Label::new(Some(it));
        l.add_css_class("chip");
        if !kind.is_empty() {
            l.add_css_class(kind);
        }
        l.set_selectable(true);
        w.append(&l);
    }
    w
}

pub fn app_icon(name: &str, fallback: &str, size: i32) -> gtk::Image {
    let theme = gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d));
    let has = |n: &str| !n.is_empty() && theme.as_ref().is_some_and(|t| t.has_icon(n));
    let n = if has(name) {
        name
    } else if has(fallback) {
        fallback
    } else {
        "application-x-executable"
    };
    let i = gtk::Image::from_icon_name(n);
    i.set_pixel_size(size);
    i
}

pub fn stat(value: &str, label_text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.add_css_class("tile");
    b.set_hexpand(true);
    // figures such as "+24 −0" or "50 / 185" read left to right in Arabic too (the label's
    // direction, and a left-to-right isolate U+2066 … U+2069 around the text)
    let v = label(&format!("\u{2066}{value}\u{2069}"), &["stat-value"]);
    v.set_direction(gtk::TextDirection::Ltr);
    v.set_xalign(if crate::i18n::is_arabic() { 1.0 } else { 0.0 });
    // never cut a figure: a narrow window puts the tiles on two lines instead (see `stats`)
    v.set_wrap(false);
    b.append(&v);
    b.append(&label(label_text, &["stat-label"]));
    b
}

/// A row of `stat` tiles of equal width; a narrow window shows them two by two instead of cutting
/// the figures (the tiles go in pairs, and the pairs wrap).
pub fn stats(items: &[(String, &str)]) -> gtk::FlowBox {
    let f = gtk::FlowBox::new();
    f.set_homogeneous(true);
    f.set_selection_mode(gtk::SelectionMode::None);
    f.set_min_children_per_line(1);
    f.set_max_children_per_line(2);
    f.set_column_spacing(12);
    f.set_row_spacing(12);
    for pair in items.chunks(2) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        b.set_homogeneous(true);
        for (v, l) in pair {
            b.append(&stat(v, l));
        }
        let child = gtk::FlowBoxChild::new();
        child.set_focusable(false);
        child.set_child(Some(&b));
        f.append(&child);
    }
    f
}

/// A compact button for the end of a row.
pub fn row_button(text: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.set_valign(gtk::Align::Center);
    b
}

pub fn pill_button(text: &str, suggested: bool) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class("pill");
    if suggested {
        b.add_css_class("suggested-action");
    }
    b
}

/// A run id (Unix seconds) as a local date; computed here, not by running `date` on the UI thread.
pub fn date(secs: &str) -> String {
    secs.parse::<i64>()
        .ok()
        .and_then(|t| glib::DateTime::from_unix_local(t).ok())
        .and_then(|d| d.format("%Y-%m-%d %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| secs.to_string())
}

pub fn clear(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

/// The text of a category: translated when the string table knows it, else the data's name.
pub fn cat_name(id: &str, fallback: &str) -> String {
    crate::i18n::try_tr(&format!("cat.{id}")).map(str::to_string).unwrap_or_else(|| fallback.to_string())
}

/// Start another program (the kernel manager, Andalus Desktop) without waiting for it; a failure
/// is shown as a toast. The child is reaped on a thread so it does not linger as a zombie.
pub fn launch(st: &crate::studio::Studio, prog: &str) {
    match std::process::Command::new(prog).spawn() {
        Ok(mut c) => {
            std::thread::spawn(move || {
                let _ = c.wait();
            });
        }
        Err(e) => st.toast(&format!("{prog}: {e}")),
    }
}

/// Technical text (a path, a unit, "53317|tcp|192.168.1.0/24") kept left to right inside Arabic
/// sentences: a left-to-right isolate (U+2066 … U+2069). Unchanged in English.
pub fn ltr(text: &str) -> String {
    if crate::i18n::is_arabic() {
        format!("\u{2066}{text}\u{2069}")
    } else {
        text.to_string()
    }
}
