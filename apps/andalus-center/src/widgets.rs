//! Small building blocks shared by the pages.
use crate::engine::Level;
use adw::prelude::*;
use gtk::{gdk, glib};

pub fn load_css() {
    let Some(d) = gdk::Display::default() else { return };
    // the app's own symbolic icons (studio-*-symbolic): the same under any icon theme
    gtk::IconTheme::for_display(&d).add_resource_path("/org/andalus/Center/icons");
    crate::theme::sheet(include_str!("style.css"), 10);
    // the dark tokens follow libadwaita's dark state (forced, or the system's when "system")
    let dark = gtk::CssProvider::new();
    dark.load_from_string(include_str!("style-dark.css"));
    let sync = move |sm: &adw::StyleManager| {
        if sm.is_dark() {
            gtk::style_context_add_provider_for_display(&d, &dark, gtk::STYLE_PROVIDER_PRIORITY_USER + 11);
        } else {
            gtk::style_context_remove_provider_for_display(&d, &dark);
        }
    };
    let sm = adw::StyleManager::default();
    sync(&sm);
    sm.connect_dark_notify(sync);
    // the courtyard over all of them
    crate::theme::sheet(include_str!("frame.css"), 14);
    crate::theme::sheet(include_str!("computer7.css"), 14);
    crate::theme::sheet(include_str!("games7.css"), 14);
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

/// The ways out that every dialog over the window has, whatever is in it: Esc, also while one types
/// in a search field (which keeps that key for itself), and a press beside it. For a question this is
/// its "Cancel". Called for each dialog that opens (studio.rs), so no page has to think of it; what
/// can be seen, the button, is [`close_button`] or [`header`].
pub fn ways_out(d: &adw::Dialog) {
    const DONE: &str = "has-ways-out";
    if d.has_css_class(DONE) {
        return;
    }
    d.add_css_class(DONE);
    let k = gtk::EventControllerKey::new();
    k.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = d.downgrade();
    k.connect_key_pressed(move |_, key, _, m| {
        let Some(d) = w.upgrade().filter(|_| key == gtk::gdk::Key::Escape && m.is_empty()) else { return glib::Propagation::Proceed };
        // (an open menu in it closes first)
        if d.root().and_then(|r| r.focus()).is_some_and(|f| f.ancestor(gtk::Popover::static_type()).is_some()) {
            return glib::Propagation::Proceed;
        }
        d.close();
        glib::Propagation::Stop
    });
    d.add_controller(k);
    let g = gtk::GestureClick::new();
    g.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = d.downgrade();
    g.connect_pressed(move |g, _, x, y| {
        let Some(d) = w.upgrade().filter(|d| !d.has_css_class(TYPED)) else { return };
        if d.child().and_then(|c| c.compute_bounds(&d)).is_some_and(|b| !b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32))) {
            g.set_state(gtk::EventSequenceState::Claimed);
            d.close();
        }
    });
    d.add_controller(g);
}

/// The class of a dialog that holds something typed or chosen: a press beside it does not lose that.
pub const TYPED: &str = "holds-work";

/// The button that closes a dialog without choosing anything.
pub fn close_button(d: &adw::Dialog) -> gtk::Button {
    let b = gtk::Button::from_icon_name("window-close-symbolic");
    b.add_css_class("flat");
    b.add_css_class("circular");
    b.add_css_class("dialog-close");
    b.set_valign(gtk::Align::Center);
    b.set_tooltip_text(Some(&format!("{} (Esc)", crate::i18n::tr("common.close"))));
    b.update_property(&[gtk::accessible::Property::Label(crate::i18n::tr("common.close"))]);
    let w = d.downgrade();
    b.connect_clicked(move |_| {
        if let Some(d) = w.upgrade() {
            d.close();
        }
    });
    b
}

/// A dialog's first line: its search field, and the button that closes it.
pub fn search_line(d: &adw::Dialog, e: &gtk::SearchEntry) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    e.set_hexpand(true);
    b.append(e);
    b.append(&close_button(d));
    b
}

/// A dialog's title bar, with a button to close it whatever buttons the desktop's windows have.
pub fn header(d: &adw::Dialog) -> adw::HeaderBar {
    let h = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    h.pack_end(&close_button(d));
    h
}

/// Say `text` to a screen reader. Where the desktop has none to talk to (no accessibility bus) GTK
/// stands in with a context that cannot announce, and calling it there ends the program.
pub fn announce(w: &impl IsA<gtk::Accessible>, text: &str) {
    use gtk::glib::translate::{from_glib_full, ToGlibPtr};
    // (asked for by hand: there may be none at all, which the binding does not know)
    let c: Option<gtk::ATContext> = unsafe { from_glib_full(gtk::ffi::gtk_accessible_get_at_context(w.as_ref().to_glib_none().0)) };
    if c.is_some_and(|c| c.type_().name() != "GtkTestATContext") {
        w.announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }
}

/// "Back", with the key that does the same.
pub fn up_button() -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let g = crate::glyph::Glyph::new("chev-back", 18);
    b.append(&g);
    b.append(&gtk::Label::new(Some(crate::i18n::tr("nav.back"))));
    let k = gtk::Label::new(Some("Esc"));
    k.add_css_class("keycap");
    k.set_valign(gtk::Align::Center);
    b.append(&k);
    let r = gtk::Button::builder().child(&b).halign(gtk::Align::Start).build();
    r.add_css_class("flat");
    r.add_css_class("up-button");
    r.update_property(&[gtk::accessible::Property::Label(crate::i18n::tr("nav.back"))]);
    r
}

/// The words of an [`up_button`], and what a reader says.
pub fn up_word(b: &gtk::Button, word: &str, said: &str) {
    if let Some(l) = b.child().and_then(|c| c.first_child()).and_then(|g| g.next_sibling()).and_downcast::<gtk::Label>() {
        l.set_label(word);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        l.set_max_width_chars(26);
    }
    b.update_property(&[gtk::accessible::Property::Label(said)]);
}

/// A status in words: a small caption in the status colour ("Installed", "Needs attention").
pub fn status(text: &str, l: Level) -> gtk::Label {
    let s = gtk::Label::new(Some(text));
    s.add_css_class("status");
    s.add_css_class(match l {
        Level::Ok => "level-ok",
        Level::Warn => "level-warn",
        Level::Fail => "level-fail",
        Level::Info => "level-info",
    });
    s.set_valign(gtk::Align::Center);
    s
}

/// What a tweak touches, in words, as one caption ("System · Packages · File"); the destructive
/// kinds (removal, kernel, boot) in the error colour. The tooltip explains each word.
pub fn risk_line(risks: &[String]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let word = |r: &str| crate::i18n::try_tr(&format!("risk.{r}")).unwrap_or(r).to_string();
    let (bad, rest): (Vec<&String>, Vec<&String>) = risks.iter().partition(|r| matches!(r.as_str(), "removal" | "kernel" | "boot"));
    if risks.iter().any(|r| r == "root") {
        let i = gtk::Image::from_icon_name("studio-system-lock-screen-symbolic");
        i.set_pixel_size(12);
        i.add_css_class("risk");
        b.append(&i);
    }
    if !rest.is_empty() {
        b.append(&label(&rest.iter().map(|r| word(r)).collect::<Vec<_>>().join(" · "), &["risk"]));
    }
    if !bad.is_empty() {
        if !rest.is_empty() {
            b.append(&label("·", &["risk"]));
        }
        b.append(&label(&bad.iter().map(|r| word(r)).collect::<Vec<_>>().join(" · "), &["risk", "level-fail"]));
    }
    let tips: Vec<&str> = risks.iter().filter_map(|r| crate::i18n::try_tr(&format!("risk.{r}.tip"))).collect();
    if !tips.is_empty() {
        b.set_tooltip_text(Some(&tips.join("\n")));
    }
    b
}

pub fn level_icon(l: Level) -> gtk::Image {
    let (name, class) = match l {
        Level::Ok => ("studio-status-ok-symbolic", "level-ok"),
        Level::Warn => ("studio-status-attention-symbolic", "level-warn"),
        Level::Fail => ("studio-status-problem-symbolic", "level-fail"),
        Level::Info => ("studio-status-info-symbolic", "level-info"),
    };
    let i = gtk::Image::from_icon_name(name);
    i.add_css_class(class);
    i.set_pixel_size(16);
    i.set_valign(gtk::Align::Center);
    i
}

/// A symbolic icon for a row's prefix.
pub fn sym(name: &str) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.add_css_class("row-icon");
    i
}

/// A notice: a plain card with a status icon, a title and a sentence.
pub fn notice(l: Level, title: &str, text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.add_css_class("card");
    b.add_css_class("callout");
    let i = level_icon(l);
    i.set_valign(gtk::Align::Start);
    i.set_margin_top(2);
    b.append(&i);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 2);
    t.set_hexpand(true);
    if !title.is_empty() {
        t.append(&label(title, &["callout-title"]));
    }
    if !text.is_empty() {
        t.append(&label(text, &["callout-text"]));
    }
    b.append(&t);
    b
}

/// A persistent notice across the top of a page (libadwaita's banner), e.g. "Simulation".
pub fn banner(text: &str) -> adw::Banner {
    let b = adw::Banner::new(text);
    b.set_revealed(true);
    b
}

pub fn group(title: &str, desc: &str) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    g.set_title(&glib::markup_escape_text(title));
    if !desc.is_empty() {
        g.set_description(Some(&glib::markup_escape_text(desc)));
    }
    g
}

/// A list that is longer than `most` ends in the middle of a line, not between two: so one sees that
/// it goes on.
pub fn show_there_is_more(sw: &gtk::ScrolledWindow, list: &impl IsA<gtk::Widget>, most: i32) {
    let l = list.downgrade();
    sw.connect_map(move |sw| {
        let Some(l) = l.upgrade() else { return };
        let l = l.upcast_ref::<gtk::Widget>();
        let mut heights = vec![];
        let mut row = l.first_child();
        // (a box: the space below a line belongs to it)
        let space = l.downcast_ref::<gtk::Box>().map_or(0, |b| b.spacing());
        while let Some(r) = row {
            heights.push(r.measure(gtk::Orientation::Vertical, -1).1 + space);
            row = r.next_sibling();
        }
        sw.set_max_content_height(l.margin_top() + cut(&heights, most - l.margin_top()));
    });
}

/// The largest height up to `most` that ends in the middle of a line; `most` when all fits.
fn cut(heights: &[i32], most: i32) -> i32 {
    if heights.iter().sum::<i32>() <= most {
        return most;
    }
    let mut top = 0;
    let mut best = most;
    for h in heights {
        if top + h / 2 > most {
            break;
        }
        best = top + h / 2;
        top += h;
    }
    best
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

/// Package names as wrapping chips.
pub fn chips(items: &[String], kind: &str) -> adw::WrapBox {
    let w = adw::WrapBox::new();
    w.set_child_spacing(6);
    w.set_line_spacing(6);
    for it in items {
        let l = gtk::Label::new(Some(it));
        l.add_css_class("chip");
        // package names stay in the mono face; names in words (spaces, Arabic, or a list of names:
        // kind "names") use the UI face
        if kind == "names" || it.contains(' ') || has_arabic(it) {
            l.add_css_class("chip-text");
        }
        if !kind.is_empty() && kind != "names" {
            l.add_css_class(kind);
        }
        l.set_selectable(true);
        w.append(&l);
    }
    w
}

thread_local! {
    /// desktop-file name and Name= (lowercase) to its Icon=, read once
    /// app id -> the icon found for it (the apps page asks for hundreds, again on every filter)
    static APP_ICONS: std::cell::RefCell<std::collections::HashMap<String, Option<String>>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

type IconMap = std::sync::Arc<std::collections::HashMap<String, String>>;
static DESKTOP_ICONS: std::sync::OnceLock<IconMap> = std::sync::OnceLock::new();

/// After an apply: icons of newly installed apps are looked up again.
pub fn forget_app_icons() {
    APP_ICONS.with(|c| c.borrow_mut().clear());
}

/// Shared, not copied: this map has an entry per installed desktop file.
fn desktop_icons() -> IconMap {
    DESKTOP_ICONS
        .get_or_init(|| {
            let mut m = std::collections::HashMap::new();
            let home = andalus_core::data::home();
            let mut dirs = vec![
                home.join(".local/share/applications"),
                home.join(".local/share/flatpak/exports/share/applications"),
                "/var/lib/flatpak/exports/share/applications".into(),
            ];
            let data = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
            dirs.extend(data.split(':').filter(|d| !d.is_empty()).map(|d| std::path::Path::new(d).join("applications")));
            for d in dirs {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().is_none_or(|x| x != "desktop") {
                        continue;
                    }
                    let Ok(t) = std::fs::read_to_string(&p) else { continue };
                    let (mut icon, mut name) = (None, None);
                    for l in t.lines() {
                        if l.starts_with('[') && l != "[Desktop Entry]" {
                            break;
                        }
                        if let Some(v) = l.strip_prefix("Icon=") {
                            icon.get_or_insert(v.trim().to_string());
                        } else if let Some(v) = l.strip_prefix("Name=") {
                            name.get_or_insert(v.trim().to_lowercase());
                        }
                    }
                    let Some(icon) = icon.filter(|i| !i.is_empty()) else { continue };
                    if let Some(stem) = p.file_stem() {
                        m.entry(stem.to_string_lossy().to_lowercase()).or_insert_with(|| icon.clone());
                    }
                    if let Some(n) = name {
                        m.entry(n).or_insert(icon);
                    }
                }
            }
            IconMap::new(m)
        })
        .clone()
}

/// The real icon of a catalog app: its `icon` name, then the Icon= of its installed desktop file,
/// then common variants of its id and packages. None when nothing on this PC has one.
pub fn resolve_app_icon(app: &andalus_core::catalog::App) -> Option<String> {
    if let Some(hit) = APP_ICONS.with(|c| c.borrow().get(&app.id).cloned()) {
        return hit;
    }
    let found = find_app_icon(app);
    APP_ICONS.with(|c| c.borrow_mut().insert(app.id.clone(), found.clone()));
    found
}

/// The names an app's icon may have: its own, then variants of them.
fn icon_names(app: &andalus_core::catalog::App) -> (Vec<String>, Vec<String>) {
    let strip = |p: &str| p.trim_end_matches("-bin").trim_end_matches("-git").to_string();
    let mut keys: Vec<String> = vec![app.icon.clone(), app.id.clone(), app.name.to_lowercase(), app.name.to_lowercase().replace(' ', "-")];
    for p in app.packages.pacman.iter().chain(&app.packages.aur) {
        keys.push(p.clone());
        keys.push(strip(p));
    }
    if !app.packages.flatpak.is_empty() {
        keys.push(app.packages.flatpak.clone());
    }
    keys.retain(|k| !k.is_empty());
    let mut variants: Vec<String> = vec![];
    for k in &keys {
        let k = k.to_lowercase();
        variants.extend([k.clone(), format!("{k}-browser"), format!("{k}-desktop"), format!("org.{k}.{k}")]);
    }
    (keys, variants)
}

fn find_app_icon(app: &andalus_core::catalog::App) -> Option<String> {
    let theme = gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d))?;
    let has = |n: &str| !n.is_empty() && (theme.has_icon(n) || (n.starts_with('/') && std::path::Path::new(n).is_file()));
    if has(&app.icon) {
        return Some(app.icon.clone());
    }
    let (keys, variants) = icon_names(app);
    let map = desktop_icons();
    for k in keys.iter().chain(&variants) {
        if let Some(icon) = map.get(&k.to_lowercase()) {
            if has(icon) {
                return Some(icon.clone());
            }
        }
    }
    if let Some(v) = variants.iter().find(|v| has(v)) {
        return Some(v.clone());
    }
    // not installed yet, so its own icon is not on this PC: the software catalogs' copies
    // (Flathub's appstream, Arch's appstream data), then other icon themes installed here
    if let Some(f) = appstream_icon(app) {
        return Some(f);
    }
    let names: Vec<&String> = keys.iter().chain(&variants).collect();
    other_theme_icon(&names)
}

/// Icon folders of the Flathub appstream data (system and user installation), and of
/// archlinux-appstream-data (Discover's catalog), largest size first.
fn appstream_dirs() -> Vec<std::path::PathBuf> {
    let home = andalus_core::data::home();
    let mut out = vec![];
    for base in [std::path::PathBuf::from("/var/lib/flatpak/appstream"), home.join(".local/share/flatpak/appstream")] {
        let Ok(remotes) = std::fs::read_dir(&base) else { continue };
        for r in remotes.flatten() {
            let Ok(arches) = std::fs::read_dir(r.path()) else { continue };
            for a in arches.flatten() {
                for size in ["128x128", "64x64"] {
                    let d = a.path().join("active/icons").join(size);
                    if d.is_dir() {
                        out.push(d);
                    }
                }
            }
        }
    }
    for base in ["/usr/share/swcatalog/icons", "/usr/share/app-info/icons"] {
        let Ok(rd) = std::fs::read_dir(base) else { continue };
        for r in rd.flatten() {
            for size in ["128x128", "64x64"] {
                let d = r.path().join(size);
                if d.is_dir() {
                    out.push(d);
                }
            }
        }
    }
    out
}

/// file stem (lowercase; Arch's `<package>_<desktop id>` also under its package) -> path
static APPSTREAM_ICONS: std::sync::Mutex<Option<IconMap>> = std::sync::Mutex::new(None);

/// Drop the lookups behind [`resolve_app_icon`] that only the apps lists need: the other icon
/// themes (their indexes are ~13 MB) and the software catalogs' icon lists. The answers already
/// found stay. At exit they may be gone already.
pub fn release_icon_lookups() {
    let _ = THEMES.try_with(|c| c.borrow_mut().take());
    // (being filled on another thread right now: then it is wanted)
    if let Ok(mut m) = APPSTREAM_ICONS.try_lock() {
        m.take();
    }
}

fn appstream_icons() -> IconMap {
    APPSTREAM_ICONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(|| {
            let mut m = std::collections::HashMap::new();
            for d in appstream_dirs() {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for e in rd.flatten() {
                    let p = e.path();
                    // (Arch's are JPEG XL since 2026, and GTK draws nothing for those: the next source has it)
                    if !p.extension().is_some_and(|x| ["png", "svg"].iter().any(|k| x.eq_ignore_ascii_case(k))) {
                        continue;
                    }
                    let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()) else { continue };
                    let path = p.to_string_lossy().to_string();
                    if let Some((pkg, id)) = stem.split_once('_') {
                        m.entry(pkg.to_string()).or_insert_with(|| path.clone());
                        m.entry(id.to_string()).or_insert_with(|| path.clone());
                    }
                    m.entry(stem).or_insert(path);
                }
            }
            IconMap::new(m)
        })
        .clone()
}

fn appstream_icon(app: &andalus_core::catalog::App) -> Option<String> {
    let map = appstream_icons();
    let mut keys: Vec<String> = vec![app.packages.flatpak.clone(), app.icon.clone(), app.desktop.clone()];
    keys.extend(app.packages.pacman.iter().cloned());
    keys.extend(app.packages.aur.iter().map(|p| p.trim_end_matches("-bin").trim_end_matches("-git").to_string()));
    keys.iter().filter(|k| !k.is_empty()).find_map(|k| map.get(&k.to_lowercase()).cloned())
}

/// Full-colour icon themes that carry app icons for apps that are not installed, tried in order
/// when they are installed here (the current theme was asked first).
const OTHER_THEMES: &[&str] = &["Papirus", "Papirus-Dark", "breeze", "Fluent", "WhiteSur", "Win11", "Adwaita", "hicolor"];

thread_local! {
    static THEMES: std::cell::RefCell<Option<std::rc::Rc<Vec<gtk::IconTheme>>>> = const { std::cell::RefCell::new(None) };
}

fn other_theme_icon(names: &[&String]) -> Option<String> {
    let themes = THEMES.with(|c| {
        c.borrow_mut()
            .get_or_insert_with(|| {
            let current = gtk::Settings::default().and_then(|s| s.gtk_icon_theme_name()).map(|s| s.to_string()).unwrap_or_default();
            let dirs = [std::path::PathBuf::from("/usr/share/icons"), andalus_core::data::home().join(".local/share/icons")];
            OTHER_THEMES
                .iter()
                .filter(|t| **t != current && dirs.iter().any(|d| d.join(t).join("index.theme").is_file()))
                .map(|t| {
                    let th = gtk::IconTheme::new();
                    th.set_theme_name(Some(t));
                    th
                })
                .collect::<Vec<_>>()
                .into()
            })
            .clone()
    });
    for th in themes.iter() {
        for n in names.iter().filter(|n| !n.is_empty() && !n.starts_with('/')) {
            if !th.has_icon(n) {
                continue;
            }
            let p = th.lookup_icon(n, &[], 128, 1, gtk::TextDirection::None, gtk::IconLookupFlags::empty());
            if let Some(f) = p.file().and_then(|f| f.path()) {
                return Some(f.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// A catalog app's icon at `size`: the real one, else its category's icon, else a neutral
/// monogram tile (its first letter).
pub fn app_icon(app: &andalus_core::catalog::App, size: i32) -> gtk::Widget {
    app_icon_or(app, "", size)
}

/// [`app_icon`] with the category icon to fall back on (the catalog's `[[category]] icon`).
pub fn app_icon_or(app: &andalus_core::catalog::App, fallback: &str, size: i32) -> gtk::Widget {
    // font packages share one theme icon ("Aa Aa" side by side read like a bug): each gets a
    // specimen of what it adds instead
    if let Some(glyph) = font_glyph(app) {
        return font_bubble(glyph, size);
    }
    let fb = (!fallback.is_empty() && gdk::Display::default().is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(fallback))).then(|| fallback.to_string());
    match resolve_app_icon(app).or(fb) {
        Some(n) if n.starts_with('/') => {
            let i = gtk::Image::from_file(&n);
            i.set_pixel_size(size);
            i.upcast()
        }
        Some(n) => {
            let i = gtk::Image::from_icon_name(&n);
            i.set_pixel_size(size);
            i.upcast()
        }
        None => monogram(&app.name, size).upcast(),
    }
}

/// [`app_icon_or`] in the size the stylesheet gives `.app-pic`, which follows the window.
pub fn app_pic(app: &andalus_core::catalog::App, fallback: &str) -> gtk::Widget {
    let w = app_icon_or(app, fallback, 16);
    if let Some(i) = w.downcast_ref::<gtk::Image>() {
        i.set_pixel_size(-1);
    }
    if let Some(l) = w.downcast_ref::<gtk::Label>() {
        l.set_size_request(-1, -1);
        l.set_attributes(None);
    }
    w.set_valign(gtk::Align::Center);
    w.add_css_class("app-pic");
    w
}

/// A copy of an app's icon in another icon theme installed here, by its files alone (any thread).
fn other_theme_file(names: &[&String], current: &str) -> Option<String> {
    let dirs = [std::path::PathBuf::from("/usr/share/icons"), andalus_core::data::home().join(".local/share/icons")];
    for t in OTHER_THEMES.iter().filter(|t| **t != current) {
        for d in dirs.iter().map(|d| d.join(t)).filter(|d| d.join("index.theme").is_file()) {
            let sub: Vec<_> = ["64x64/apps", "apps/64", "48x48/apps", "apps/48", "scalable/apps", "apps/scalable", "128x128/apps", "apps/128"].iter().map(|s| d.join(s)).filter(|s| s.is_dir()).collect();
            for n in names.iter().filter(|n| !n.is_empty() && !n.contains('/')) {
                for f in sub.iter().flat_map(|s| ["svg", "png"].map(|e| s.join(format!("{n}.{e}")))) {
                    if f.is_file() {
                        return Some(f.to_string_lossy().to_string());
                    }
                }
            }
        }
    }
    None
}

/// An app's icon in a small slot, for a list that must not wait: what is known at once is there at
/// once, else its first letter until the files were looked through on another thread.
pub fn app_icon_soon(app: &andalus_core::catalog::App, fallback: &str, size: i32) -> gtk::Widget {
    let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    slot.set_size_request(size, size);
    slot.set_valign(gtk::Align::Center);
    let theme = gdk::Display::default().map(|d| gtk::IconTheme::for_display(&d));
    let image = move |n: &str| {
        let i = if n.starts_with('/') { gtk::Image::from_file(n) } else { gtk::Image::from_icon_name(n) };
        i.set_pixel_size(size);
        i
    };
    if let Some(g) = font_glyph(app) {
        slot.append(&font_bubble(g, size));
        return slot.upcast();
    }
    let known = APP_ICONS.with(|c| c.borrow().get(&app.id).cloned().flatten());
    let quick = known.filter(|n| !n.starts_with('/')).or_else(|| theme.as_ref().filter(|t| !app.icon.is_empty() && t.has_icon(&app.icon)).map(|_| app.icon.clone()));
    if let Some(n) = quick {
        slot.append(&image(&n));
        return slot.upcast();
    }
    slot.append(&monogram(&app.name, size));
    let (a, fallback, w) = (app.clone(), fallback.to_string(), slot.downgrade());
    let current = gtk::Settings::default().and_then(|s| s.gtk_icon_theme_name()).map(|s| s.to_string()).unwrap_or_default();
    glib::spawn_future_local(async move {
        let id = a.id.clone();
        let (names, copy) = crate::engine::bg(move || {
            let (keys, variants) = icon_names(&a);
            let map = desktop_icons();
            let mut names: Vec<String> = keys.iter().chain(&variants).filter_map(|k| map.get(&k.to_lowercase()).cloned()).collect();
            names.extend(variants.iter().cloned());
            let copy = appstream_icon(&a).or_else(|| other_theme_file(&keys.iter().chain(&variants).collect::<Vec<_>>(), &current));
            // (decoded here, not where one types)
            let copy = copy.map(|f| (gdk::Texture::from_filename(&f).ok(), f));
            (names, copy)
        })
        .await;
        let has = |n: &str| theme.as_ref().is_some_and(|t| t.has_icon(n)) || n.starts_with('/') && std::path::Path::new(n).is_file();
        let (n, texture) = match (names.into_iter().find(|n| has(n)), copy) {
            (Some(n), _) => (n, None),
            (None, Some((t, f))) => (f, t),
            _ if has(&fallback) => (fallback.clone(), None),
            _ => return,
        };
        if n != fallback {
            APP_ICONS.with(|c| {
                c.borrow_mut().entry(id).or_insert_with(|| Some(n.clone()));
            });
        }
        let Some(slot) = w.upgrade() else { return };
        while let Some(c) = slot.first_child() {
            slot.remove(&c);
        }
        match texture {
            Some(t) => {
                let i = gtk::Image::from_paintable(Some(&t));
                i.set_pixel_size(size);
                slot.append(&i);
            }
            None => slot.append(&image(&n)),
        }
    });
    slot.upcast()
}

/// What a font package's bubble shows: its script or its kind (None: not a font package).
fn font_glyph(app: &andalus_core::catalog::App) -> Option<&'static str> {
    let font = app.icon == "preferences-desktop-font" || app.id.starts_with("fonts-") || app.id.starts_with("font-") && app.id != "font-manager";
    if !font {
        return None;
    }
    Some(match app.id.as_str() {
        "fonts-core" => "文",
        "fonts-arabic" | "font-vazirmatn" | "font-amiri" | "font-cairo" | "font-tajawal" => "أب",
        "fonts-nerd" => "{ }",
        "fonts-ui" => "Ag",
        "fonts-ms" => "Wi",
        _ => "Aa",
    })
}

fn font_bubble(glyph: &str, size: i32) -> gtk::Widget {
    let l = gtk::Label::new(Some(glyph));
    l.add_css_class("font-bubble");
    l.set_size_request(size, size);
    l.set_valign(gtk::Align::Center);
    l.set_halign(gtk::Align::Center);
    // the glyph scales with the bubble (32 px card icons, 48 px Done grid)
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrSize::new_size_absolute(size * gtk::pango::SCALE * 2 / 5));
    l.set_attributes(Some(&attrs));
    l.upcast()
}

pub fn monogram(name: &str, size: i32) -> gtk::Label {
    let c: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "·".into());
    let l = gtk::Label::new(Some(&c));
    l.add_css_class("monogram");
    l.set_size_request(size, size);
    l.set_valign(gtk::Align::Center);
    l.set_halign(gtk::Align::Center);
    l
}

fn has_arabic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c) || ('\u{0750}'..='\u{077f}').contains(&c))
}

/// A stat figure as shown: figures such as "+24 −0" or "50 / 185" read left to right in Arabic
/// too. Pango finds a line's direction from its first strong letter, and a figure has none (signs
/// and digits are weak), so in an Arabic window "+12 −0" came out as "0− 12+": a left-to-right
/// mark (U+200E, a strong letter) at both ends anchors it. A value in words (Arabic) is left as
/// it is.
pub fn stat_text(value: &str) -> String {
    if has_arabic(value) {
        value.to_string()
    } else {
        // (a figure and its unit stay on one line)
        let mut v = value.to_string();
        for unit in ["°C", "%", "GHz", "GB", "TB", "MT/s"] {
            v = v.replace(&format!(" {unit}"), &format!("\u{a0}{unit}"));
        }
        format!("\u{200e}{v}\u{200e}")
    }
}

/// A setting's value as people know it: an app's own name for its desktop file's.
pub fn value_name(v: &str) -> String {
    let app = v.ends_with(".desktop").then(|| gtk::gio::DesktopAppInfo::new(v)).flatten();
    ltr(&app.map_or_else(|| v.trim_end_matches(".desktop").to_string(), |a| a.display_name().to_string()))
}

/// A chwd driver profile in words: "amd" → "AMD (open source)", "nvidia-open-dkms" → "NVIDIA
/// (open kernel modules)"; unknown names as they are.
pub fn driver_set_name(id: &str) -> String {
    let l = id.to_lowercase();
    if l.starts_with("nvidia-open") {
        return crate::i18n::tr("p6.drv_nvidia_open").to_string();
    }
    if l.starts_with("nvidia") {
        return crate::i18n::tr("p6.drv_nvidia").to_string();
    }
    for (k, v) in [("amd", "AMD"), ("intel", "Intel"), ("radeon", "AMD"), ("vm", "VM")] {
        if l == k || l.starts_with(&format!("{k}-")) {
            return crate::i18n::trf("p6.drv_open", &[&v]);
        }
    }
    ltr(id)
}

/// The installed driver sets in words, joined.
pub fn driver_sets(ids: &[String]) -> String {
    let v: Vec<String> = ids.iter().map(|i| driver_set_name(i)).collect();
    v.join(if crate::i18n::is_arabic() { "، " } else { ", " })
}

/// A compact button for the end of a row.
pub fn row_button(text: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.set_valign(gtk::Align::Center);
    b
}

pub fn pill_button(text: &str, suggested: bool) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.set_valign(gtk::Align::Center);
    if suggested {
        b.add_css_class("suggested-action");
    }
    b
}

/// When that was (Unix seconds, as in a run's id), as people say it: "Today, 11:18", "Yesterday,
/// 09:02", "Friday, 20:15", "4 December, 11:18", "4 December 2025". On its own or at the start.
pub fn date(secs: &str) -> String {
    moment(secs).map(|(d, now)| said_date(&d, &now, false)).unwrap_or_else(|| secs.to_string())
}

/// [`date`] inside a sentence ("the changes of today, 11:18").
pub fn date_in(secs: &str) -> String {
    moment(secs).map(|(d, now)| said_date(&d, &now, true)).unwrap_or_else(|| secs.to_string())
}

/// To the minute and in figures, for a tooltip: "2026-12-21 11:43".
pub fn date_exact(secs: &str) -> String {
    // (left to right inside Arabic text, else it shows as "11:43 21-12-2026")
    moment(secs).and_then(|(d, _)| d.format("%Y-%m-%d %H:%M").ok()).map(|s| ltr(&s)).unwrap_or_else(|| secs.to_string())
}

/// The day alone, for a heading over what happened on it: "Today", "Friday", "4 December".
pub fn day(secs: &str) -> String {
    moment(secs).map(|(d, now)| day_word(&d, &now, false)).unwrap_or_else(|| secs.to_string())
}

/// (computed here, not by running `date` on the UI thread)
fn moment(secs: &str) -> Option<(glib::DateTime, glib::DateTime)> {
    let t = secs.parse::<i64>().ok()?;
    Some((glib::DateTime::from_unix_local(t).ok()?, glib::DateTime::now_local().ok()?))
}

fn day_word(d: &glib::DateTime, now: &glib::DateTime, inside: bool) -> String {
    use crate::i18n::tr;
    // (days are counted from midnight, not from 24 hours ago)
    let midnight = |x: &glib::DateTime| glib::DateTime::from_utc(x.year(), x.month(), x.day_of_month(), 0, 0, 0.0).map_or(0, |x| x.to_unix() / 86_400);
    let ago = midnight(now) - midnight(d);
    let list = |key: &'static str, i: i32| tr(key).split('|').nth(i as usize - 1).unwrap_or_default().to_string();
    match ago {
        0 => tr(if inside { "kit.today_in" } else { "kit.today" }).into(),
        1 => tr(if inside { "kit.yesterday_in" } else { "kit.yesterday" }).into(),
        2..=6 => list("kit.weekdays", d.day_of_week()),
        _ => {
            let day = format!("{} {}", d.day_of_month(), list("kit.months", d.month()));
            if d.year() == now.year() { day } else { format!("{day} {}", d.year()) }
        }
    }
}

fn said_date(d: &glib::DateTime, now: &glib::DateTime, inside: bool) -> String {
    let day = day_word(d, now, inside);
    // (the hour of a day of another year helps nobody)
    if d.year() != now.year() && now.to_unix() - d.to_unix() > 7 * 86_400 {
        return day;
    }
    crate::i18n::trf("kit.day_time", &[&day, &ltr(&format!("{:02}:{:02}", d.hour(), d.minute()))])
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

/// Start another program (the kernel manager, Andalus Studio) without waiting for it; a failure
/// is shown as a toast. The child is reaped on a thread so it does not linger as a zombie.
pub fn launch(st: &crate::studio::Studio, prog: &str) {
    launch_with(st, prog, &[]);
}

/// [`launch`] with arguments.
pub fn launch_with(st: &crate::studio::Studio, prog: &str, args: &[&str]) {
    match std::process::Command::new(prog).args(args).spawn() {
        Ok(mut c) => {
            std::thread::spawn(move || {
                let _ = c.wait();
            });
        }
        Err(e) => st.toast(&format!("{prog}: {e}")),
    }
}

/// Technical text (a path, a unit, "53317|tcp|192.168.1.0/24") kept left to right inside Arabic
/// sentences: a left-to-right isolate (U+2066 … U+2069), its names glued (`glue`) so a wrapped
/// line never cuts one in two. Unchanged in English. Where such text is long or the sentence
/// wraps, show it with `rich` (a label of its own) instead.
pub fn ltr(text: &str) -> String {
    if crate::i18n::is_arabic() {
        // the marks inside the isolate keep neutral ends ("(default=1)") left to right where the
        // isolate itself is not honoured
        format!("\u{2066}\u{200e}{}\u{200e}\u{2069}", glue(text))
    } else {
        text.to_string()
    }
}

const LRI: char = '\u{2066}';
const PDI: char = '\u{2069}';
/// Word joiner: no line break here.
const WJ: char = '\u{2060}';

/// A technical name in one piece: a word joiner next to every punctuation mark inside a name
/// ("/etc/sddm.conf", "linux-cachyos", "kwinrc[TabBox]"), so a line breaks only at the spaces
/// between names. A line cut inside a left-to-right name in a right-to-left sentence shows its
/// pieces in the wrong order ("sddm.conf.d/" over "/etc/").
pub fn glue(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    let mut prev: Option<char> = None;
    for c in text.chars() {
        if let Some(p) = prev {
            let inside = !p.is_whitespace() && !c.is_whitespace() && p != WJ && c != WJ;
            if inside && (!p.is_alphanumeric() || !c.is_alphanumeric()) {
                out.push(WJ);
            }
        }
        out.push(c);
        prev = Some(c);
    }
    out
}

/// The plain text of a string built with `ltr`: no isolates, marks or word joiners (tooltips,
/// accessible names, a label that is left to right itself).
pub fn plain(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{2060}')).collect()
}

/// Arabic lines that begin with a Latin name ("Snapper: آخرها أمس") still run from right to left.
/// Lines without Arabic in them stay as they are.
pub fn rtl(s: &str) -> String {
    if crate::i18n::is_arabic() { rtl_lines(s) } else { s.into() }
}

fn rtl_lines(s: &str) -> String {
    let arabic = |c: &char| ('\u{0600}'..='\u{06ff}').contains(c) || ('\u{0750}'..='\u{077f}').contains(c);
    s.split('\n').map(|l| if l.contains(|c| arabic(&c)) && !l.starts_with('\u{200f}') { format!("\u{200f}{l}") } else { l.to_string() }).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
#[test]
fn only_arabic_lines_are_turned() {
    assert_eq!(rtl_lines("Snapper: آخرها أمس\nRestart…"), "\u{200f}Snapper: آخرها أمس\nRestart…");
    assert_eq!(rtl_lines(&rtl_lines("مرحبا")), "\u{200f}مرحبا");
}

/// Technical text on its own: a label that is always left to right (a path, package names), on
/// the reading side of the line. Long text breaks between characters inside it, never with an
/// added hyphen.
pub fn tech(text: &str, classes: &[&str]) -> gtk::Label {
    let l = label(&plain(text), classes);
    l.add_css_class("tech");
    l.set_direction(gtk::TextDirection::Ltr);
    l.set_xalign(if crate::i18n::is_arabic() { 1.0 } else { 0.0 });
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrInt::new_insert_hyphens(false));
    l.set_attributes(Some(&attrs));
    l
}

/// A sentence that may wrap and holds technical text (`ltr`). In Arabic each technical part is a
/// label of its own, left to right, and the words flow right to left around it: a wrapped line
/// never cuts a path or a name, and never shows its pieces in the wrong order. A list ("a, b, c")
/// becomes one part per name. Without technical parts, and in English, a plain label.
pub fn rich(text: &str, classes: &[&str]) -> gtk::Widget {
    if !crate::i18n::is_arabic() || !text.contains(LRI) {
        return label(text, classes).upcast();
    }
    let wb = adw::WrapBox::new();
    wb.add_css_class("rich");
    wb.set_child_spacing(4);
    wb.set_line_spacing(2);
    wb.set_hexpand(true);
    wb.update_property(&[gtk::accessible::Property::Label(&plain(text))]);
    // pieces in reading order: (text, technical, joined to the piece before without a space)
    let mut pieces: Vec<(String, bool, bool)> = vec![];
    let mut rest = text;
    let mut spaced = true;
    while !rest.is_empty() {
        let (words, tech_part, after) = match rest.find(LRI) {
            Some(i) => {
                let t = &rest[i + LRI.len_utf8()..];
                let j = t.find(PDI).unwrap_or(t.len());
                (&rest[..i], Some(&t[..j]), t.get(j + PDI.len_utf8()..).unwrap_or(""))
            }
            None => (rest, None, ""),
        };
        let words = plain(words);
        let mut first = true;
        for w in words.split_whitespace() {
            let joined = first && !spaced && !words.starts_with(char::is_whitespace);
            pieces.push((w.to_string(), false, joined));
            first = false;
        }
        if !words.is_empty() {
            spaced = words.ends_with(char::is_whitespace);
        }
        if let Some(t) = tech_part {
            let t = plain(t);
            let items: Vec<&str> = t.split(", ").collect();
            let n = items.len();
            for (k, it) in items.into_iter().enumerate() {
                let it = if k + 1 < n { format!("{it},") } else { it.to_string() };
                pieces.push((it, true, k == 0 && !spaced && !pieces.is_empty()));
            }
            spaced = false;
        }
        rest = after;
    }
    // a piece joined to the one before ("و" + a name, a name + "،") shares its box: no gap
    let mut unit: Option<gtk::Box> = None;
    let mut last: Option<gtk::Widget> = None;
    for (t, is_tech, joined) in pieces {
        let w: gtk::Widget = if is_tech {
            // one line: whole where it fits, else cut in the middle. A wrap box gives a piece wider
            // than a line only its minimum width, so that is a short name's worth (a wrapping
            // label would get no room at all)
            let l = tech(&t, classes);
            l.set_wrap(false);
            l.set_max_width_chars(-1);
            if t.chars().count() > 24 {
                l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                l.set_width_chars(18);
                l.set_tooltip_text(Some(&t));
            }
            l.upcast()
        } else {
            let l = label(&t, classes);
            l.set_wrap(false);
            l.upcast()
        };
        match (joined, last.take()) {
            (true, Some(prev)) => {
                let u = match unit.take() {
                    Some(u) => u,
                    None => {
                        let u = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                        wb.remove(&prev);
                        u.append(&prev);
                        wb.append(&u);
                        u
                    }
                };
                u.append(&w);
                unit = Some(u);
            }
            _ => {
                unit = None;
                wb.append(&w);
            }
        }
        last = Some(w);
    }
    wb.upcast()
}

/// A list with something beside it: the arrows go through the list, Tab leaves it. (GTK 4.18 has
/// that; before, Tab went to the next row.)
pub fn tab_leaves(l: &gtk::ListBox) {
    if l.has_property("tab-behavior") {
        l.set_property("tab-behavior", gtk::ListTabBehavior::Item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_ends_in_the_middle_of_a_line() {
        assert_eq!(cut(&[60, 60], 260), 260, "all of it is seen");
        assert_eq!(cut(&[65; 6], 260), 65 * 3 + 32, "four lines would end at a line");
        assert_eq!(cut(&[60; 6], 260), 60 * 3 + 30);
        assert_eq!(cut(&[600, 60], 260), 260, "no line ends before it");
    }

    #[test]
    fn a_date_as_people_say_it() {
        let at = |y, m, d, h, min| glib::DateTime::from_utc(y, m, d, h, min, 0.0).unwrap();
        let now = at(2026, 1, 3, 0, 30);
        let say = |d: glib::DateTime| said_date(&d, &now, false);
        assert_eq!(say(at(2026, 1, 3, 0, 5)), "Today, 00:05");
        assert_eq!(say(at(2026, 1, 2, 23, 50)), "Yesterday, 23:50", "forty minutes ago, but another day");
        assert_eq!(say(at(2025, 12, 31, 9, 0)), "Wednesday, 09:00", "last year, this week");
        assert_eq!(say(at(2025, 12, 20, 9, 0)), "20 December 2025");
        assert_eq!(said_date(&at(2026, 5, 4, 11, 18), &at(2026, 12, 4, 0, 0), true), "4 May, 11:18");
        assert_eq!(said_date(&at(2026, 1, 3, 0, 5), &now, true), "today, 00:05");
    }


    #[test]
    fn figures_are_anchored_left_to_right_words_are_not() {
        assert_eq!(stat_text("+12  −0"), "\u{200e}+12  −0\u{200e}");
        assert_eq!(stat_text("50 / 185"), "\u{200e}50 / 185\u{200e}");
        assert_eq!(stat_text("مرة واحدة"), "مرة واحدة");
    }

    #[test]
    fn names_are_glued_spaces_still_break() {
        assert_eq!(glue("/etc/x.conf"), "/\u{2060}etc\u{2060}/\u{2060}x\u{2060}.\u{2060}conf");
        assert_eq!(glue("a-b, c"), "a\u{2060}-\u{2060}b\u{2060}, c");
        assert_eq!(glue("abc 12"), "abc 12");
        assert_eq!(plain(&format!("\u{2066}\u{200e}{}\u{200e}\u{2069}", glue("/etc/x"))), "/etc/x");
    }
}

#[cfg(test)]
mod dialogs {
    /// Every dialog of our own shows a button that closes it without choosing anything, and every
    /// question has an answer that changes nothing. (Esc and a press beside it: `ways_out`.)
    #[test]
    fn nobody_is_locked_in() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files: Vec<_> = std::fs::read_dir(&src).unwrap().chain(std::fs::read_dir(src.join("pages")).unwrap()).chain(std::fs::read_dir(src.join("pages/tour")).unwrap()).flatten().map(|e| e.path()).collect();
        files.retain(|p| p.extension().is_some_and(|x| x == "rs"));
        let mut n = 0;
        for p in files {
            let text = std::fs::read_to_string(&p).unwrap();
            for (new, needs) in [
                (concat!("adw::", "Dialog::"), &["close_button(", "search_line(", "::header(", "tr(\"common.close\")"][..]),
                (concat!("adw::", "AlertDialog::"), &["set_close_response("][..]),
            ] {
                for (i, _) in text.match_indices(new) {
                    if text[i + new.len()..].starts_with("static_type") {
                        continue;
                    }
                    let made = &text[i..];
                    let made = &made[..made.find("\n}\n").unwrap_or(made.len())];
                    assert!(needs.iter().any(|x| made.contains(x)), "{}: a dialog without a way out: {}", p.display(), &made[..made.find('\n').unwrap_or(0)]);
                    n += 1;
                }
            }
        }
        assert!(n > 25, "{n}");
    }
}
