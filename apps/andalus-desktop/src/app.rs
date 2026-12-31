//! The overlay window: toolbar (mode, filters, folders, view, search, settings), the carousel,
//! a caption, key/mouse handling. Single instance; stays resident while hidden for instant reopen,
//! and runs the automatic changes (auto.rs) and wallpaper transitions (transition.rs).
use crate::arrange;
use crate::carousel::{Carousel, Item, View};
use crate::library::{self, Wallpaper, COLORS};
use crate::i18n::t;
use crate::noctalia::Change;
use crate::screenpick::{self, ScreenPick};
use crate::screens::{self, Scope, Screen, What};
use crate::{auto, bars, layouts, noctalia, pace, panels, paths, preview, settings, stage, transition, visual};
use gtk::{gdk, gio, glib, graphene, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Mode {
    #[default]
    Wallpapers,
    Layouts,
    Bars,
}

impl Mode {
    fn what(self) -> What {
        match self {
            Mode::Wallpapers => What::Wall,
            Mode::Layouts => What::Layout,
            Mode::Bars => What::Bar,
        }
    }
}

/// Persisted between runs (and read by the slideshow to pick from the same filter).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UiState {
    pub view: String,           // "slices" | "grid"
    pub filter: String,         // "all" | "favorites" | colour name
    pub category: String,       // "" = all folders
    pub last: Option<PathBuf>,  // last focused wallpaper
}

impl Default for UiState {
    fn default() -> Self {
        UiState { view: "slices".into(), filter: "all".into(), category: String::new(), last: None }
    }
}

pub fn load_ui_state() -> UiState {
    std::fs::read(paths::ui_state_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_ui_state(s: &UiState) {
    // (where the picker was left: no word about it)
    let _ = andalus_core::keep::write(&paths::ui_state_file(), &serde_json::to_vec_pretty(s).unwrap_or_default());
}

/// A random wallpaper (not the current one); with `use_filter`, from the picker's last filter/folder.
pub fn random_wallpaper(use_filter: bool) -> Result<PathBuf, String> {
    let (ready, todo) = library::load();
    let all = if todo.is_empty() { ready } else { library::build(ready, todo, None) };
    let ui = if use_filter { load_ui_state() } else { UiState::default() };
    let favs = library::favorites();
    let cur = noctalia::current_wallpaper().unwrap_or_default();
    let mut pool: Vec<_> = filtered(&all, &ui, &favs, "");
    if pool.is_empty() && use_filter {
        pool = all.iter().collect(); // filter emptied (e.g. no favourites yet): use everything
    }
    if pool.len() > 1 {
        pool.retain(|w| w.path.to_string_lossy() != cur);
    }
    if pool.is_empty() {
        return Err(format!("no wallpapers in {}", paths::wallpapers_root().display()));
    }
    Ok(pool[glib::random_int_range(0, pool.len() as i32) as usize].path.clone())
}

/// Wallpapers matching filter/category/search, in library order.
pub fn filtered<'a>(all: &'a [Wallpaper], ui: &UiState, favs: &[String], query: &str) -> Vec<&'a Wallpaper> {
    let q = query.to_lowercase();
    all.iter()
        .filter(|w| ui.category.is_empty() || w.category == ui.category)
        .filter(|w| match ui.filter.as_str() {
            "all" => true,
            "favorites" => favs.iter().any(|f| *f == w.path.to_string_lossy()),
            c => w.colors.iter().any(|x| x == c),
        })
        .filter(|w| q.is_empty() || w.name.to_lowercase().contains(&q) || w.category.to_lowercase().contains(&q))
        .collect()
}

struct Ui {
    window: gtk::ApplicationWindow,
    carousel: Carousel,
    title: gtk::Label,
    subtitle: gtk::Label,
    search: gtk::SearchEntry,
    wall_tools: gtk::Box,
    mode_wall: gtk::ToggleButton,
    mode_lay: gtk::ToggleButton,
    mode_bars: gtk::ToggleButton,
    hint_wall: gtk::Box,
    hint_lay: gtk::Box,
    /// key hints left out on narrow screens
    hint_extras: Vec<gtk::Widget>,
    bar: gtk::Box,
    brand_word: gtk::Label,
    brand_studio: gtk::Label,
    /// the colour swatches: in the toolbar, or in `colors_btn`'s popover on narrow screens
    swatch_box: gtk::Box,
    colors_btn: gtk::MenuButton,
    colors_pop: gtk::Popover,
    colors_dot: gtk::CssProvider,
    colors_palette: gtk::Grid,
    colors_dot_w: gtk::Box,
    /// the empty state's buttons (Open folder, Choose another folder)
    empty_actions: gtk::Box,
    widgets_btn: gtk::Button,
    /// under the card of one's own pages: their names (with more than one), and the way to
    /// arrange them
    edit_page: gtk::Box,
    page_names: gtk::Box,
    page_scroll: gtk::ScrolledWindow,
    page_hint: gtk::Widget,
    /// the own page whose card is shown; the others wait behind its name
    own_page: RefCell<String>,
    /// the Layouts tab's cards, those of all own pages too
    all_layouts: RefCell<Vec<Item>>,
    open_folder: gtk::Button,
    other_folder: gtk::Button,
    /// how compact the toolbar is (see `fit`): 0 full, 1 medium, 2 narrow
    fit_level: std::cell::Cell<u8>,
    filter_buttons: Vec<(String, gtk::ToggleButton)>,
    folders: gtk::DropDown,
    folder_names: RefCell<Vec<String>>,
    view_btn: gtk::ToggleButton,
    settings_btn: gtk::MenuButton,
    /// the settings popover's pages: "general", "taskbar"
    settings_stack: gtk::Stack,
    help_btn: gtk::Button,
    /// the keyboard shortcuts card, over the picker while shown
    card_layer: gtk::Box,
    card_open: std::cell::Cell<bool>,
    /// the last open request (page, time): a shortcut that arrives twice opens once
    last_request: std::cell::Cell<Option<(Mode, std::time::Instant)>>,
    count: gtk::Label,
    mode: RefCell<Mode>,
    ui: RefCell<UiState>,
    favs: RefCell<Vec<String>>,
    walls: RefCell<Vec<Wallpaper>>,
    shown: RefCell<Vec<Wallpaper>>,
    layouts: RefCell<Option<layouts::Doc>>,
    indexing: RefCell<usize>,
    backdrop: stage::Backdrop,
    /// picture behind the Wallpapers tab (the desktop's wallpaper), looked up when the tab opens
    bg_wall: RefCell<Option<PathBuf>>,
    /// the newest live-preview request (see `preview_backdrop`)
    preview_gen: std::cell::Cell<u32>,
    hero: stage::Hero,
    me: RefCell<std::rc::Weak<Ui>>,
    /// screen-size texture of the focused wallpaper (+ decode ms), prefetched while browsing
    full: RefCell<Option<(PathBuf, gdk::Texture, f64)>>,
    full_want: RefCell<Option<PathBuf>>,
    /// card-grow in progress: bit 1 = animation done, bit 2 = full image ready
    grow: std::cell::Cell<u8>,
    growing: std::cell::Cell<bool>,
    /// the fade-out after a grow-apply is running (the window is still mapped but going away)
    fading: std::cell::Cell<bool>,
    /// which screen the choices go to (shown with two screens or more)
    screens: Rc<ScreenPick>,
    /// the user chose there since the picker opened
    scope_picked: std::cell::Cell<bool>,
    /// the connector the picker is on (known once it is on screen)
    on: RefCell<Option<String>>,
    /// the change the growing card is about to make, and the other screens' pictures for it
    pending: RefCell<Option<Change>>,
    others: RefCell<transition::Others>,
    /// counts the grow-applies (for their time limit)
    grow_gen: std::cell::Cell<u32>,
    /// the newest request for composed cards (see `fill_cards`)
    cards_gen: std::cell::Cell<u32>,
    /// the settings popover's scroller (its height follows the picker's screen)
    settings_scroll: gtk::ScrolledWindow,
}

const GROW_MS: f64 = 680.0;

const CSS: &str = r#"
window.andalus { background-color: transparent; font-family: "Inter Display", "Inter", sans-serif; font-size: 15px; }
.andalus-root { background: none; }
.andalus-bar { background-color: alpha(@window_bg_color, 0.94); border-radius: 22px; padding: 8px 12px;
               border: 1px solid alpha(@window_fg_color, 0.10); box-shadow: 0 12px 36px alpha(black, 0.5); }
.andalus-bar button { min-height: 38px; min-width: 38px; padding: 2px 12px; border-radius: 13px; background: none;
                      box-shadow: none; font-weight: 600; }
.andalus-bar button:hover { background-color: alpha(@window_fg_color, 0.08); }
.andalus-bar button:checked { background-color: alpha(@accent_bg_color, 0.9); color: @accent_fg_color; }
.andalus-bar .swatch { min-width: 28px; min-height: 28px; padding: 0; margin: 0 3px; border-radius: 9px;
                       border: 2px solid transparent; }
.andalus-bar .swatch:checked { border-color: @window_fg_color; box-shadow: 0 0 0 2px alpha(black, 0.4); }
.andalus-bar .sep { background-color: alpha(@window_fg_color, 0.14); min-width: 1px; margin: 8px 8px; }
.andalus-bar entry { min-height: 38px; border-radius: 13px; background-color: alpha(@window_fg_color, 0.07); }
.andalus-bar dropdown > button { padding: 2px 10px; }
.andalus-title { font-size: 34px; font-weight: 800; color: white; text-shadow: 0 2px 10px alpha(black, 0.7); }
.andalus-sub { font-size: 15px; color: alpha(white, 0.78); margin-top: 4px; }
.andalus-empty { margin-top: 18px; }
.andalus-empty button { background-image: none; min-height: 36px; padding: 0 16px; border-radius: 12px; font-weight: 600; color: white;
                        background-color: alpha(white, 0.12); border: 1px solid alpha(white, 0.16); box-shadow: none; }
.andalus-empty button:hover { background-color: alpha(white, 0.20); }
.andalus-empty button.suggested { background-image: none; background-color: alpha(white, 0.92); color: black; border-color: transparent; }
.andalus-empty button:checked { background-color: alpha(white, 0.30); border-color: alpha(white, 0.55); }
.andalus-empty button.suggested:hover { background-color: white; }
.andalus-bar .search-key { font-size: 11px; font-weight: 700; color: alpha(currentColor, 0.6);
                           background-color: alpha(currentColor, 0.07); border: 1px solid alpha(currentColor, 0.16);
                           border-bottom-width: 2px; border-radius: 6px; padding: 0 6px; min-width: 8px; margin: 0 10px; }
.andalus-hints { font-size: 12.5px; color: alpha(white, 0.55); }
.andalus-hints .kbd { font-size: 11.5px; font-weight: 700; color: alpha(white, 0.88); background-color: alpha(white, 0.10);
                      border: 1px solid alpha(white, 0.16); border-bottom-width: 2px; border-radius: 7px;
                      padding: 1px 7px; min-width: 12px; }
.andalus-brand { margin: 0 6px 0 2px; }
.andalus-brand label { font-family: "Noto Serif Display", "Noto Serif", serif; font-size: 17px; font-weight: 600;
                       letter-spacing: 0.5px; color: @window_fg_color; }
.andalus-brand label.studio { font-family: "Inter Display", "Inter", sans-serif; font-size: 10px; font-weight: 700;
                              letter-spacing: 3px; color: alpha(@window_fg_color, 0.55); margin-left: 6px; margin-top: 3px; }
.andalus-bar.compact button:not(.swatch) { padding: 2px 9px; }
.andalus-bar .colors-dot { min-width: 18px; min-height: 18px; border-radius: 6px; }
.andalus-bar .mini-swatch { min-width: 7px; min-height: 7px; border-radius: 4px; }
.andalus-swatches { padding: 6px; }
.andalus-card-layer { background-color: alpha(black, 0.45); }
.andalus-count { font-size: 13px; color: alpha(@window_fg_color, 0.65); margin: 0 6px; font-feature-settings: "tnum"; }
"#;

/// A colour of Noctalia's GTK theme (`@define-color <name> …` in gtk-4.0/noctalia.css).
pub fn theme_color(name: &str) -> Option<gdk::RGBA> {
    let css = std::fs::read_to_string(dirs_gtk4().join("noctalia.css")).ok()?;
    let pre = format!("@define-color {name} ");
    css.lines()
        .find_map(|l| l.strip_prefix(pre.as_str()).map(|v| v.trim_end_matches(';').trim().to_string()))
        .and_then(|v| gdk::RGBA::parse(&v).ok())
}

pub fn accent_from_theme() -> gdk::RGBA {
    let css = std::fs::read_to_string(dirs_gtk4().join("noctalia.css")).unwrap_or_default();
    css.lines()
        .find_map(|l| l.strip_prefix("@define-color accent_color ").map(|v| v.trim_end_matches(';').trim().to_string()))
        .and_then(|v| gdk::RGBA::parse(&v).ok())
        .unwrap_or(gdk::RGBA::new(0.64, 0.6, 0.7, 1.0))
}

pub(crate) fn dirs_gtk4() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("gtk-4.0")
}

fn icon_button(icon: &str, tip: &str) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::new();
    b.set_icon_name(icon);
    b.set_tooltip_text(Some(tip));
    b.set_focusable(false);
    b
}

/// A row of key chips and what they do; also the items for the keys in `extra` (left out on
/// narrow screens).
fn hints(keys: &[(&str, &str)], extra: &[&str]) -> (gtk::Box, Vec<gtk::Widget>) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 22);
    row.add_css_class("andalus-hints");
    row.set_halign(gtk::Align::Center);
    row.set_direction(crate::i18n::direction());
    let mut extras = vec![];
    for (k, what) in keys {
        let item = gtk::Box::new(gtk::Orientation::Horizontal, 6); // (spacing, not a margin: mirrors in Arabic)
        item.set_direction(crate::i18n::direction());
        let kb = gtk::Label::new(Some(k));
        kb.add_css_class("kbd");
        item.append(&kb);
        item.append(&gtk::Label::new(Some(what)));
        row.append(&item);
        if extra.contains(k) {
            extras.push(item.upcast());
        }
    }
    (row, extras)
}

/// Screen widths (logical pixels) below which the toolbar gets more compact: the brand shows
/// its icon only and the search field is shorter; then the colour swatches go into one button
/// and the less used key hints are left out. Measured with `render-ui` at 1280, 1366 and 1920.
const FIT_MEDIUM: i32 = 1760;
const FIT_NARROW: i32 = 1500;

pub fn fit_level(width: i32) -> u8 {
    if width >= FIT_MEDIUM {
        0
    } else if width >= FIT_NARROW {
        1
    } else {
        2
    }
}

fn sep() -> gtk::Separator {
    let s = gtk::Separator::new(gtk::Orientation::Vertical);
    s.add_css_class("sep");
    s
}

impl Ui {
    /// `layer`: the real overlay (layer shell); false = a plain window (`render-ui`).
    fn build(app: &gtk::Application, layer: bool) -> Rc<Ui> {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(&format!("{CSS}{}{}", panels::CSS, screenpick::CSS));
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().expect("no display"),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let window = gtk::ApplicationWindow::new(app);
        window.add_css_class("andalus");
        window.set_title(Some(crate::i18n::app_name()));
        if layer {
            window.init_layer_shell();
            window.set_layer(Layer::Overlay);
            window.set_namespace(Some("andalus-desktop"));
            for e in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
                window.set_anchor(e, true);
            }
            window.set_exclusive_zone(-1);
            window.set_keyboard_mode(KeyboardMode::Exclusive);
        }

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("andalus-root");

        // ── toolbar
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        bar.add_css_class("andalus-bar");
        bar.set_halign(gtk::Align::Center);
        bar.set_margin_top(80);

        // brand: icon + name
        let brand = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        brand.add_css_class("andalus-brand");
        let logo = gtk::Image::from_icon_name("andalus-desktop");
        logo.set_pixel_size(32); // the pendant is narrower than a tile: 32 uses its hand-drawn 32 px file
        let word = gtk::Label::new(Some("Andalus"));
        let studio = gtk::Label::new(Some("STUDIO"));
        studio.add_css_class("studio");
        brand.append(&logo);
        brand.append(&word);
        brand.append(&studio);
        brand.set_tooltip_text(Some(crate::i18n::app_name()));
        bar.append(&brand);
        bar.append(&sep());

        let mode_wall = gtk::ToggleButton::with_label(t("Wallpapers", "الخلفيات"));
        let mode_lay = gtk::ToggleButton::with_label(t("Layouts", "التخطيطات"));
        let mode_bars = gtk::ToggleButton::with_label(t("Taskbars", "أشرطة المهام"));
        mode_lay.set_group(Some(&mode_wall));
        mode_bars.set_group(Some(&mode_wall));
        for b in [&mode_wall, &mode_lay, &mode_bars] {
            b.set_focusable(false);
            bar.append(b);
        }
        // not a tab of cards: it opens the arranging screen (arrange.rs)
        let widgets_btn = gtk::Button::with_label(t("Widgets", "الودجتس"));
        widgets_btn.set_tooltip_text(Some(t("Choose widgets, change them and put them where you like  ( 4 )", "اختر الودجتس وغيّرها وضعها حيث تحب  ( 4 )")));
        widgets_btn.set_focusable(false);
        bar.append(&widgets_btn);
        bar.append(&sep());

        let wall_tools = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let mut filter_buttons = vec![];
        // "All" is a word: the grid icon belongs to the view toggle further along
        let all_b = gtk::ToggleButton::with_label(t("All", "الكل"));
        all_b.set_tooltip_text(Some(t("All wallpapers", "كل الخلفيات")));
        all_b.set_focusable(false);
        let fav_b = icon_button("starred-symbolic", t("Favourites  (F, or right-click a card)", "المفضلة  (F، أو انقر بالزر الأيمن على البطاقة)"));
        fav_b.set_group(Some(&all_b));
        wall_tools.append(&all_b);
        wall_tools.append(&fav_b);
        filter_buttons.push(("all".to_string(), all_b.clone()));
        filter_buttons.push(("favorites".to_string(), fav_b));
        let swatch_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        for (name, hex) in COLORS {
            let b = gtk::ToggleButton::new();
            b.add_css_class("swatch");
            b.set_tooltip_text(Some(colour_name(name)));
            b.set_focusable(false);
            b.set_group(Some(&all_b));
            let p = gtk::CssProvider::new();
            p.load_from_string(&format!("button.swatch {{ background-color: {hex}; }}"));
            #[allow(deprecated)]
            b.style_context().add_provider(&p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
            swatch_box.append(&b);
            filter_buttons.push((name.to_string(), b));
        }
        wall_tools.append(&swatch_box);
        // narrow screens: the swatches in a popover behind one button showing the colour filter
        let colors_pop = gtk::Popover::new();
        colors_pop.add_css_class("andalus-swatches");
        let colors_btn = gtk::MenuButton::new();
        // a palette while no colour is picked, the picked colour's dot after
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("colors-dot");
        dot.set_valign(gtk::Align::Center);
        let colors_dot = gtk::CssProvider::new();
        #[allow(deprecated)]
        dot.style_context().add_provider(&colors_dot, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        // (drawn, not a theme icon: icon themes disagree on what "palette" looks like)
        let palette = gtk::Grid::new();
        palette.set_row_spacing(3);
        palette.set_column_spacing(3);
        palette.set_valign(gtk::Align::Center);
        for (i, hex) in ["#FF4500", "#FFD700", "#32CD32", "#1E90FF"].iter().enumerate() {
            let d = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            d.add_css_class("mini-swatch");
            let p = gtk::CssProvider::new();
            p.load_from_string(&format!(".mini-swatch {{ background-color: {hex}; }}"));
            #[allow(deprecated)]
            d.style_context().add_provider(&p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
            palette.attach(&d, (i % 2) as i32, (i / 2) as i32, 1, 1);
        }
        let colors_face = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        colors_face.append(&palette);
        colors_face.append(&dot);
        colors_btn.set_child(Some(&colors_face));
        colors_btn.set_popover(Some(&colors_pop));
        colors_btn.set_tooltip_text(Some(t("Filter by colour  (Tab)", "تصفية حسب اللون  (Tab)")));
        colors_btn.set_focusable(false);
        colors_btn.set_visible(false);
        wall_tools.append(&colors_btn);
        wall_tools.append(&sep());
        let folders = gtk::DropDown::from_strings(&[t("All folders", "كل المجلدات")]);
        folders.set_focusable(false);
        wall_tools.append(&folders);
        let view_btn = icon_button("view-grid-symbolic", t("Grid view  (G)", "عرض شبكي  (G)"));
        wall_tools.append(&view_btn);
        wall_tools.append(&sep());
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some(t("Search", "بحث")));
        search.set_width_chars(16);
        // its key as a small chip at the far end, while the field is empty
        let search_box = gtk::Overlay::new();
        search_box.set_child(Some(&search));
        let search_key = gtk::Label::new(Some("/"));
        search_key.add_css_class("search-key");
        search_key.set_halign(gtk::Align::End);
        search_key.set_valign(gtk::Align::Center);
        search_key.set_can_target(false);
        search_box.add_overlay(&search_key);
        {
            let k = search_key.clone();
            search.connect_search_changed(move |s| k.set_visible(s.text().is_empty()));
        }
        wall_tools.append(&search_box);
        bar.append(&wall_tools);
        let count = gtk::Label::new(None);
        count.add_css_class("andalus-count");
        bar.append(&count);
        bar.append(&sep());
        let help_btn = gtk::Button::from_icon_name("input-keyboard-symbolic");
        help_btn.set_tooltip_text(Some(crate::i18n::t("Keyboard shortcuts  ( ? )", "اختصارات لوحة المفاتيح  ( ? )")));
        help_btn.set_focusable(false);
        bar.append(&help_btn);
        let (settings_btn, settings_stack, settings_help, settings_scroll) = settings_button();
        bar.append(&settings_btn);
        root.append(&bar);
        let screens = ScreenPick::new();
        root.append(&screens.root);

        // ── carousel + caption
        let carousel = Carousel::default();
        carousel.set_margin_top(24);
        root.append(&carousel);
        let title = gtk::Label::new(None);
        title.add_css_class("andalus-title");
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let subtitle = gtk::Label::new(None);
        subtitle.add_css_class("andalus-sub");
        // one line (captions are kept short; a long one ends in …)
        subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);
        subtitle.set_max_width_chars(90);
        let (hint_wall, mut hint_extras) = hints(
            &[
                ("← →", t("browse", "التنقل")),
                ("Enter", t("apply", "تطبيق")),
                ("Space", t("apply, stay open", "تطبيق مع البقاء")),
                ("P", t("peek", "معاينة")),
                ("Tab", t("colour", "اللون")),
                ("G", t("grid", "الشبكة")),
                ("F", t("favourite", "مفضلة")),
                ("R", t("random", "عشوائي")),
                ("/", t("search", "بحث")),
                ("M", t("screen", "الشاشة")),
                ("S", t("settings", "الإعدادات")),
                ("Esc", t("close", "إغلاق")),
            ],
            &["Tab", "G", "R", "/", "M"],
        );
        let (hint_lay, mut hint_m) = hints(
            &[
                ("← →", t("browse", "التنقل")),
                ("↑ ↓", t("your pages", "صفحاتك")),
                ("Enter", t("apply", "تطبيق")),
                ("Space", t("apply and stay", "تطبيق مع البقاء")),
                ("M", t("screen", "الشاشة")),
                ("S", t("settings", "الإعدادات")),
                ("Esc", t("close", "إغلاق")),
            ],
            &["↑ ↓", "M"],
        );
        let page_hint = hint_m.remove(0);
        page_hint.set_visible(false);
        // the screen key only while there is a choice of screens
        for h in hint_extras.pop().into_iter().chain(hint_m) {
            screens.root.bind_property("visible", &h, "visible").sync_create().build();
        }
        hint_lay.set_visible(false);
        let hint = gtk::Box::new(gtk::Orientation::Vertical, 0);
        hint.append(&hint_wall);
        hint.append(&hint_lay);
        hint.set_margin_top(14);
        hint.set_margin_bottom(70);
        // nothing to browse yet: open the folder, or pick another one in the settings
        let empty_actions = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        empty_actions.add_css_class("andalus-empty");
        empty_actions.set_halign(gtk::Align::Center);
        empty_actions.set_direction(crate::i18n::direction());
        let open_folder = gtk::Button::with_label(t("Open folder", "فتح المجلد"));
        open_folder.add_css_class("suggested");
        open_folder.set_focusable(false);
        let other_folder = gtk::Button::with_label(t("Choose another folder", "اختيار مجلد آخر"));
        other_folder.set_focusable(false);
        empty_actions.append(&open_folder);
        empty_actions.append(&other_folder);
        empty_actions.set_visible(false);
        root.append(&title);
        root.append(&subtitle);
        root.append(&empty_actions);
        let edit_page = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        edit_page.set_direction(crate::i18n::direction());
        let page_names = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        page_names.set_direction(crate::i18n::direction());
        // (many pages: the row is scrolled, it never pushes the button off the screen)
        let page_scroll = gtk::ScrolledWindow::new();
        page_scroll.set_direction(crate::i18n::direction());
        page_scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        page_scroll.set_propagate_natural_width(true);
        page_scroll.set_max_content_width(620);
        page_scroll.set_child(Some(&page_names));
        page_scroll.set_visible(false);
        edit_page.append(&page_scroll);
        edit_page.add_css_class("andalus-empty");
        edit_page.set_halign(gtk::Align::Center);
        let edit_btn = gtk::Button::with_label(t("Choose and arrange widgets  ( E )", "اختر الودجتس ورتّبها  ( E )"));
        edit_btn.add_css_class("suggested");
        edit_btn.set_focusable(false);
        edit_page.append(&edit_btn);
        edit_page.set_visible(false);
        root.append(&edit_page);
        root.append(&hint);
        // blurred focused wallpaper under the UI, the growing card / peek above it
        let backdrop = stage::Backdrop::default();
        let hero = stage::Hero::default();
        hero.link(&root);
        let stage_box = gtk::Overlay::new();
        stage_box.set_child(Some(&backdrop));
        stage_box.add_overlay(&root);
        // the shortcuts card: a dim layer with the card in the middle
        let card_layer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card_layer.add_css_class("andalus-card-layer");
        card_layer.set_visible(false);
        stage_box.add_overlay(&card_layer);
        stage_box.add_overlay(&hero);
        window.set_child(Some(&stage_box));

        let ui = Rc::new(Ui {
            window,
            carousel,
            title,
            subtitle,
            search,
            wall_tools,
            mode_wall,
            mode_lay,
            mode_bars,
            hint_wall,
            hint_lay,
            hint_extras,
            bar,
            brand_word: word,
            brand_studio: studio,
            swatch_box,
            colors_btn,
            colors_pop,
            colors_dot,
            colors_palette: palette,
            colors_dot_w: dot,
            empty_actions,
            widgets_btn,
            edit_page,
            page_names,
            page_scroll,
            page_hint,
            own_page: RefCell::default(),
            all_layouts: RefCell::default(),
            open_folder,
            other_folder,
            fit_level: std::cell::Cell::new(0),
            filter_buttons,
            folders,
            folder_names: RefCell::new(vec![]),
            view_btn,
            settings_btn,
            settings_stack,
            help_btn,
            card_layer,
            card_open: std::cell::Cell::new(false),
            last_request: std::cell::Cell::new(None),
            count,
            mode: RefCell::new(Mode::Wallpapers),
            ui: RefCell::new(load_ui_state()),
            favs: RefCell::new(library::favorites()),
            walls: RefCell::new(vec![]),
            shown: RefCell::new(vec![]),
            layouts: RefCell::new(None),
            indexing: RefCell::new(0),
            backdrop,
            bg_wall: RefCell::new(None),
            preview_gen: std::cell::Cell::new(0),
            hero,
            me: RefCell::new(std::rc::Weak::new()),
            full: RefCell::new(None),
            full_want: RefCell::new(None),
            grow: std::cell::Cell::new(0),
            growing: std::cell::Cell::new(false),
            fading: std::cell::Cell::new(false),
            screens,
            scope_picked: std::cell::Cell::new(false),
            on: RefCell::new(None),
            pending: RefCell::new(None),
            others: RefCell::default(),
            grow_gen: std::cell::Cell::new(0),
            cards_gen: std::cell::Cell::new(0),
            settings_scroll,
        });
        *ui.me.borrow_mut() = Rc::downgrade(&ui);
        Ui::connect(&ui);
        let u = ui.clone();
        ui.help_btn.connect_clicked(move |_| u.show_card());
        let u = ui.clone();
        settings_help.connect_clicked(move |_| {
            u.settings_btn.popdown();
            u.show_card();
        });
        // the empty state: open the wallpaper folder (made if missing) in the file manager and
        // step aside so it is seen; or the settings, where the folder is typed
        let u = ui.clone();
        ui.open_folder.connect_clicked(move |_| {
            let dir = crate::paths::wallpapers_root();
            let _ = std::fs::create_dir_all(&dir);
            let uri = gio::File::for_path(&dir).uri();
            match gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>) {
                Ok(()) => u.hide(),
                Err(e) => eprintln!("andalus-desktop: open {}: {e}", dir.display()),
            }
        });
        let u = ui.clone();
        ui.other_folder.connect_clicked(move |_| u.settings_btn.popup());
        ui
    }

    fn connect(ui: &Rc<Ui>) {
        // the compositor closes the picker when its screen is unplugged: hidden, not destroyed
        // (the default), and a wallpaper already on its way is still set
        let w = Rc::downgrade(ui);
        ui.window.connect_close_request(move |_| {
            if let Some(u) = w.upgrade() {
                let left = u.pending.borrow_mut().take();
                u.hide();
                if let (Some(c), Some(app)) = (left, u.window.application()) {
                    transition::play(&app, c, None, || {});
                }
            }
            glib::Propagation::Stop
        });
        // which screen it is on: only known once it is there
        let w = Rc::downgrade(ui);
        ui.window.connect_realize(move |win| {
            let Some(s) = win.surface() else { return };
            let w = w.clone();
            s.connect_enter_monitor(move |_, m| {
                // (afterwards: it may hide the picker, which destroys the surface that tells us)
                let (w, c) = (w.clone(), m.connector().map(|c| c.to_string()));
                glib::idle_add_local_once(move || {
                    if let Some(u) = w.upgrade().filter(|u| u.window.is_visible()) {
                        u.entered(c);
                    }
                });
            });
        });
        let w = Rc::downgrade(ui);
        ui.screens.connect_picked(move || {
            if let Some(u) = w.upgrade() {
                u.scope_picked.set(true);
                u.refresh_cards();
            }
        });
        // mode switch
        let u = ui.clone();
        ui.mode_wall.connect_toggled(move |b| {
            if b.is_active() {
                u.set_mode(Mode::Wallpapers);
            }
        });
        let u = ui.clone();
        ui.mode_lay.connect_toggled(move |b| {
            if b.is_active() {
                u.set_mode(Mode::Layouts);
            }
        });
        let u = ui.clone();
        ui.mode_bars.connect_toggled(move |b| {
            if b.is_active() {
                u.set_mode(Mode::Bars);
            }
        });
        for b in [Some(ui.widgets_btn.clone()), ui.edit_page.last_child().and_downcast::<gtk::Button>()].into_iter().flatten() {
            let w = Rc::downgrade(ui);
            b.connect_clicked(move |_| {
                if let Some(u) = w.upgrade() {
                    u.arrange();
                }
            });
        }
        // filters
        for (name, b) in &ui.filter_buttons {
            let u = ui.clone();
            let name = name.clone();
            b.connect_toggled(move |b| {
                if b.is_active() {
                    u.show_filter_colour(&name);
                    u.colors_pop.popdown();
                }
                if b.is_active() && u.ui.borrow().filter != name {
                    u.ui.borrow_mut().filter = name.clone();
                    u.refilter(true);
                }
            });
        }
        // a simpler picture on a machine that does not keep up (or the full one again)
        let (b, c) = (ui.backdrop.downgrade(), ui.carousel.downgrade());
        pace::on_change(move || {
            if let (Some(b), Some(c)) = (b.upgrade(), c.upgrade()) {
                b.queue_draw();
                c.queue_draw();
            }
        });
        // the toolbar fits the screen it is on
        let w = Rc::downgrade(ui);
        ui.backdrop.connect_width(move |width| {
            if let Some(u) = w.upgrade() {
                u.fit(width);
            }
        });
        let u = ui.clone();
        ui.folders.connect_selected_notify(move |d| {
            let names = u.folder_names.borrow().clone();
            let cat = names.get(d.selected() as usize).cloned().unwrap_or_default();
            if u.ui.borrow().category != cat {
                u.ui.borrow_mut().category = cat;
                u.refilter(true);
            }
        });
        let u = ui.clone();
        ui.view_btn.connect_toggled(move |b| {
            let v = if b.is_active() { View::Grid } else { View::Slices };
            u.carousel.set_view(v);
            u.ui.borrow_mut().view = if b.is_active() { "grid".into() } else { "slices".into() };
            u.carousel.animate();
        });
        let u = ui.clone();
        ui.search.connect_search_changed(move |_| u.refilter(true));
        let u = ui.clone();
        ui.search.connect_activate(move |_| {
            u.carousel.grab_focus();
        });
        let u = ui.clone();
        ui.search.connect_stop_search(move |s| {
            s.set_text("");
            u.carousel.grab_focus();
        });

        // keys
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let u = ui.clone();
        keys.connect_key_pressed(move |c, key, code, mods| u.on_key(latin_key(c, key, code, mods), mods));
        let u = ui.clone();
        keys.connect_key_released(move |c, key, code, mods| {
            if latin_key(c, key, code, mods) == gdk::Key::p {
                u.peek(false);
            }
        });
        ui.window.add_controller(keys);

        // mouse
        let click = gtk::GestureClick::new();
        click.set_button(0);
        let u = ui.clone();
        click.connect_pressed(move |g, _n, x, y| {
            let btn = g.current_button();
            match u.carousel.hit(x, y) {
                Some(i) if btn == 3 => {
                    u.carousel.set_focus(i);
                    u.toggle_favorite();
                }
                Some(i) if i == u.carousel.focus_index() => u.apply(true),
                Some(i) => {
                    u.carousel.set_focus(i);
                    u.update_caption();
                }
                None if btn == 1 => u.hide(), // click on the dim background closes
                None => {}
            }
        });
        ui.carousel.add_controller(click);
        let scroll = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::BOTH_AXES | gtk::EventControllerScrollFlags::KINETIC,
        );
        let u = ui.clone();
        scroll.connect_scroll(move |_, dx, dy| {
            let d = if dy.abs() >= dx.abs() { dy } else { dx };
            if u.carousel.view() == View::Grid {
                u.carousel.wheel(d * u.grid_cols_hint() as f64);
            } else {
                u.carousel.wheel(d);
            }
            u.update_caption();
            glib::Propagation::Stop
        });
        ui.carousel.add_controller(scroll);
        let motion = gtk::EventControllerMotion::new();
        let u = ui.clone();
        motion.connect_motion(move |_, x, y| u.carousel.set_hover(u.carousel.hit(x, y)));
        ui.carousel.add_controller(motion);
    }

    fn grid_cols_hint(&self) -> usize {
        1
    }

    fn on_key(&self, key: gdk::Key, mods: gdk::ModifierType) -> glib::Propagation {
        use gdk::Key;
        if self.growing.get() {
            return glib::Propagation::Stop;
        }
        if self.card_open.get() {
            // the card's own button and check box take Tab / Space; Esc and Enter close it
            return match key {
                Key::Escape | Key::Return | Key::KP_Enter | Key::question | Key::F1 => {
                    self.close_card();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            };
        }
        // the settings popover (folder field, dropdowns) or any other text field keeps its keys
        let popover_open = self.settings_btn.popover().is_some_and(|p| p.is_visible());
        let in_search = self.search.has_focus() || self.search.focus_child().is_some();
        let in_text = gtk::prelude::GtkWindowExt::focus(&self.window)
            .is_some_and(|f| f.is::<gtk::Text>() || f.is::<gtk::Editable>() || f.ancestor(gtk::Popover::static_type()).is_some());
        if popover_open || (in_text && !in_search) {
            if key == Key::Escape && popover_open {
                self.settings_btn.popdown();
                self.carousel.grab_focus();
                return glib::Propagation::Stop;
            }
            return glib::Propagation::Proceed;
        }
        if in_search {
            return match key {
                Key::Escape => {
                    if self.search.text().is_empty() {
                        self.hide();
                    } else {
                        self.search.set_text("");
                    }
                    self.carousel.grab_focus();
                    glib::Propagation::Stop
                }
                Key::Down | Key::Return | Key::KP_Enter => {
                    self.carousel.grab_focus();
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            };
        }
        let grid = self.carousel.view() == View::Grid;
        match key {
            Key::Escape | Key::q => self.hide(),
            Key::Left | Key::h => self.carousel.move_by(-1),
            Key::Right | Key::l => self.carousel.move_by(1),
            Key::Up | Key::k if grid => self.carousel.move_rows(-1),
            Key::Down | Key::j if grid => self.carousel.move_rows(1),
            Key::Up if self.on_own_page() => self.next_page(true),
            Key::Down if self.on_own_page() => self.next_page(false),
            Key::Page_Up => self.carousel.move_by(-5),
            Key::Page_Down => self.carousel.move_by(5),
            Key::Home => self.carousel.set_focus(0),
            Key::End => {
                let n = self.item_count();
                self.carousel.set_focus(n.saturating_sub(1))
            }
            Key::Return | Key::KP_Enter => self.apply(true),
            Key::space => self.apply(false),
            Key::Tab | Key::ISO_Left_Tab if *self.mode.borrow() == Mode::Wallpapers => {
                let back = key == Key::ISO_Left_Tab || mods.contains(gdk::ModifierType::SHIFT_MASK);
                self.cycle_filter(back)
            }
            Key::g => self.view_btn.set_active(!self.view_btn.is_active()),
            Key::p => self.peek(true),
            Key::f => self.toggle_favorite(),
            Key::s => self.settings_btn.popup(),
            Key::r => {
                let n = self.item_count();
                if n > 1 {
                    let i = (glib::random_int_range(0, n as i32)) as usize;
                    self.carousel.set_focus(i);
                }
            }
            Key::slash => {
                if *self.mode.borrow() == Mode::Wallpapers {
                    self.search.grab_focus();
                }
            }
            Key::question | Key::F1 => self.show_card(),
            Key::m => self.screens.next(),
            Key::_1 => self.mode_wall.set_active(true),
            Key::_2 => self.mode_lay.set_active(true),
            Key::_3 => self.mode_bars.set_active(true),
            Key::_4 | Key::e if self.widgets_btn.is_visible() => {
                self.arrange();
                return glib::Propagation::Stop;
            }
            _ => return glib::Propagation::Proceed,
        }
        self.update_caption();
        glib::Propagation::Stop
    }

    /// Close, and arrange one's own page, or change the layout in front, on the screen the picker is for (or on).
    fn arrange(&self) {
        let on = self.selected().map(|s| s.connector).or_else(|| self.on.borrow().clone());
        let Some(app) = self.window.application() else { return };
        let page = if self.on_own_page() { Some(self.own_page.borrow().clone()) } else { self.on_preset() };
        self.hide();
        arrange::toggle(&app, on, page);
    }

    /// The keyboard shortcuts card (panels.rs) over the picker.
    fn show_card(&self) {
        if self.card_open.replace(true) {
            return;
        }
        while let Some(c) = self.card_layer.first_child() {
            self.card_layer.remove(&c);
        }
        let me = self.me.borrow().clone();
        let card = panels::shortcuts_card(move || {
            if let Some(u) = me.upgrade() {
                u.close_card();
            }
        });
        card.set_vexpand(true);
        self.card_layer.append(&card);
        self.card_layer.set_visible(true);
        self.carousel.set_can_target(false);
    }

    fn close_card(&self) {
        self.card_open.set(false);
        self.card_layer.set_visible(false);
        while let Some(c) = self.card_layer.first_child() {
            self.card_layer.remove(&c);
        }
        self.carousel.set_can_target(true);
        self.carousel.grab_focus();
    }

    fn mode_button(&self, m: Mode) -> &gtk::ToggleButton {
        match m {
            Mode::Wallpapers => &self.mode_wall,
            Mode::Layouts => &self.mode_lay,
            Mode::Bars => &self.mode_bars,
        }
    }

    fn item_count(&self) -> usize {
        match *self.mode.borrow() {
            Mode::Wallpapers => self.shown.borrow().len(),
            Mode::Layouts => self.layout_items().len(),
            Mode::Bars => self.bar_presets().count(),
        }
    }

    /// The taskbars to choose from; for one screen of several also none at all.
    fn bar_presets(&self) -> impl Iterator<Item = &'static bars::Preset> {
        bars::PRESETS.iter().chain((self.screens.scope() != Scope::All).then_some(&bars::NONE))
    }

    /// The screen the picker is on (the main one until it is known).
    fn here(&self) -> Option<Screen> {
        let l = screens::list();
        let on = self.on.borrow().clone();
        l.iter().find(|s| Some(&s.connector) == on.as_ref()).or(screens::main_of(&l)).cloned()
    }

    /// The selected screen, when it is one of several.
    fn selected(&self) -> Option<Screen> {
        let scope = self.screens.scope();
        (scope != Scope::All).then(|| screens::of_scope(&scope, &screens::list()).into_iter().next()).flatten()
    }

    /// The wallpaper on the selected screen (all: the main one's).
    fn wall_now(&self) -> Option<PathBuf> {
        self.selected()
            .and_then(|s| noctalia::wallpapers(&screens::list()).remove(&s.connector))
            .or_else(noctalia::current_wallpaper)
            .map(PathBuf::from)
    }

    /// The picker appeared on a screen.
    fn entered(&self, connector: Option<String>) {
        if connector.is_none() || self.on.replace(connector.clone()) == connector {
            return;
        }
        if self.growing.get() {
            // its screen was unplugged and the compositor moved it to another one while the card
            // was growing (KWin does, instead of closing it): the size, the picture and the plan
            // are those of the old screen
            self.grow_abort();
            return;
        }
        if let Some(h) = self.here() {
            self.settings_scroll.set_max_content_height((h.h - 180).max(360));
        }
        self.full.replace(None); // decoded for another size
        self.full_want.replace(None);
        if self.default_scope() {
            self.refresh_cards();
        } else {
            self.update_caption();
        }
    }

    /// Until the user selects: all screens, so that nothing is left behind by a quick change; but
    /// where the screens already differ in what this tab chooses, the one the picker is on, so
    /// that a quick change does not wipe out what was chosen for the others. True when it changed.
    fn default_scope(&self) -> bool {
        if self.scope_picked.get() {
            return false;
        }
        let l = screens::list();
        let mode = *self.mode.borrow();
        let differs = l.len() > 1
            && (screens::load().choice(mode.what()).differs(&l)
                || mode == Mode::Wallpapers && {
                    let w = noctalia::wallpapers(&l);
                    l.iter().any(|s| w.get(&s.connector) != w.get(&l[0].connector))
                });
        let want = match self.here() {
            Some(s) if differs => Scope::One(s.id),
            _ => Scope::All,
        };
        let new = self.screens.scope() != want;
        if new {
            self.screens.select(want);
        }
        new
    }

    /// The selected screen changed: what is in use there, and the cards over its wallpaper.
    fn refresh_cards(&self) {
        if self.window.is_visible() {
            let m = *self.mode.borrow();
            self.fill(m);
        }
    }

    /// Screens came, went or changed.
    fn on_screens(&self) {
        let l = screens::list();
        self.screens.set_screens(&l);
        if !self.window.is_visible() {
            return;
        }
        let gone = self.on.borrow().as_ref().is_some_and(|c| !l.iter().any(|s| s.connector == *c));
        if gone {
            // (its surface was closed with the screen; this is for compositors that move it)
            self.window.close();
            return;
        }
        if !self.growing.get() {
            self.full.replace(None);
            self.full_want.replace(None);
            self.default_scope();
            self.refresh_cards();
        }
    }

    /// Make the toolbar fit `width` (see `fit_level`): everything at full width; the brand's
    /// words and some search width go first, then the swatches move into one button and the less
    /// used key hints are left out.
    fn fit(&self, width: i32) {
        let level = fit_level(width);
        if self.fit_level.replace(level) == level && self.bar.has_css_class("fitted") {
            return;
        }
        self.bar.add_css_class("fitted");
        self.brand_word.set_visible(level == 0);
        self.brand_studio.set_visible(level == 0);
        self.search.set_width_chars(if level == 0 { 16 } else { 10 });
        if level >= 1 {
            self.bar.add_css_class("compact");
        } else {
            self.bar.remove_css_class("compact");
        }
        let in_pop = self.swatch_box.parent().is_some_and(|p| p.is::<gtk::Popover>() || p.ancestor(gtk::Popover::static_type()).is_some());
        if level == 2 && !in_pop {
            self.wall_tools.remove(&self.swatch_box);
            self.colors_pop.set_child(Some(&self.swatch_box));
        } else if level < 2 && in_pop {
            self.colors_pop.set_child(None::<&gtk::Widget>);
            // back in its place: after All and Favorites
            let after = self.filter_buttons.get(1).map(|(_, b)| b.clone().upcast::<gtk::Widget>());
            self.wall_tools.insert_child_after(&self.swatch_box, after.as_ref());
        }
        self.colors_btn.set_visible(level == 2);
        for h in &self.hint_extras {
            h.set_visible(level < 2);
        }
        let f = self.ui.borrow().filter.clone();
        self.show_filter_colour(&f);
    }

    /// The colour button (narrow screens) shows the colour filter: a palette while none is
    /// picked, else the picked colour.
    fn show_filter_colour(&self, filter: &str) {
        let hex = COLORS.iter().find(|(n, _)| *n == filter).map(|(_, h)| *h);
        self.colors_palette.set_visible(hex.is_none());
        self.colors_dot_w.set_visible(hex.is_some());
        if let Some(hex) = hex {
            self.colors_dot.load_from_string(&format!(".colors-dot {{ background: {hex}; }}"));
        }
    }

    fn cycle_filter(&self, back: bool) {
        let names: Vec<String> = self.filter_buttons.iter().map(|(n, _)| n.clone()).collect();
        let cur = self.ui.borrow().filter.clone();
        let i = names.iter().position(|n| *n == cur).unwrap_or(0);
        let j = if back { (i + names.len() - 1) % names.len() } else { (i + 1) % names.len() };
        self.filter_buttons[j].1.set_active(true);
    }

    fn toggle_favorite(&self) {
        if *self.mode.borrow() != Mode::Wallpapers {
            return;
        }
        let Some(it) = self.carousel.focused() else { return };
        {
            let mut f = self.favs.borrow_mut();
            if let Some(p) = f.iter().position(|x| *x == it.key) {
                f.remove(p);
            } else {
                f.push(it.key.clone());
            }
            library::set_favorites(&f);
        }
        if self.ui.borrow().filter == "favorites" {
            self.refilter(false);
        }
        self.update_caption();
    }

    fn set_mode(&self, m: Mode) {
        *self.mode.borrow_mut() = m;
        SHOWN_MODE.with(|c| c.set(m));
        self.backdrop.set_persist(m == Mode::Wallpapers);
        self.carousel.set_straight(m == Mode::Bars);
        self.carousel.set_what(match m {
            Mode::Wallpapers => "wallpapers moving",
            Mode::Layouts => "layouts moving",
            Mode::Bars => "taskbars moving",
        });
        self.settings_stack.set_visible_child_name(if m == Mode::Bars { "taskbar" } else { "general" });
        self.wall_tools.set_visible(m == Mode::Wallpapers);
        self.hint_wall.set_visible(m == Mode::Wallpapers);
        self.hint_lay.set_visible(m != Mode::Wallpapers);
        self.default_scope();
        self.fill(m);
    }

    /// The tab's cards. Behind them: the desktop's wallpaper (Wallpapers) or the focused card
    /// (Layouts, Taskbars), softly blurred; see update_caption.
    fn fill(&self, m: Mode) {
        self.cards_gen.set(self.cards_gen.get().wrapping_add(1));
        match m {
            Mode::Wallpapers => {
                // first the desktop's own wallpaper (kept as the last backdrop for the next
                // open); the live preview takes over from the focused card
                let bg = self.backdrop_wall(None);
                self.bg_wall.replace(bg.clone());
                self.backdrop.show_image(bg);
                let grid = self.ui.borrow().view == "grid";
                self.carousel.set_view(if grid { View::Grid } else { View::Slices });
                self.refilter(false);
            }
            Mode::Layouts => {
                let doc = layouts::load().ok();
                let mut cur = layouts::current();
                if let Some(s) = self.selected().or_else(screens::main) {
                    cur = layouts::shown_on(&screens::load(), &s, &cur);
                }
                let items: Vec<Item> = doc
                    .iter()
                    .flat_map(|d| &d.layouts)
                    .map(|l| Item {
                        key: l.id.clone(),
                        title: l.name.clone(),
                        subtitle: if crate::i18n::is_arabic() && !l.description_ar.is_empty() { l.description_ar.clone() } else { l.description.clone() },
                        thumb: None,
                    })
                    .collect();
                *self.layouts.borrow_mut() = doc;
                // one card for the own pages: the one in use, else the one looked at or made last
                let own: Vec<&Item> = items.iter().filter(|i| crate::page::is_own(&i.key)).collect();
                let there = |id: &str| own.iter().any(|i| i.key == id);
                if there(&cur) {
                    self.own_page.replace(cur.clone());
                } else if !there(&self.own_page.borrow().clone()) {
                    self.own_page.replace(crate::page::shelf().latest());
                }
                self.fill_page_names(&own);
                self.fill_cards(m, items, &cur);
            }
            Mode::Bars => {
                let l = screens::list();
                let cur = self.selected().or_else(screens::main).and_then(|s| bars::shown_on(&screens::load(), &s, &l)).unwrap_or_else(bars::current);
                let items: Vec<Item> = self
                    .bar_presets()
                    .map(|p| {
                        let name = if p.id == bars::NONE.id { t("No taskbar", "بلا شريط مهام") } else { p.name };
                        Item {
                            key: p.id.to_string(),
                            title: if p.id == cur { format!("{name}  ·  {}", t("in use", "مستخدم")) } else { name.to_string() },
                            subtitle: t(p.blurb, p.blurb_ar).to_string(),
                            thumb: None,
                        }
                    })
                    .collect();
                self.fill_cards(m, items, &cur);
            }
        }
        self.update_caption();
    }

    /// Cards of layouts or taskbars, each drawn over the wallpaper that is on the selected screen
    /// now. Those made before show at once; the missing ones are composed on a worker.
    fn fill_cards(&self, m: Mode, mut items: Vec<Item>, cur: &str) {
        let ids: Vec<String> = items.iter().map(|i| i.key.clone()).collect();
        let wall = self.wall_now();
        let (thumbs, all) = preview::ready(m.what(), &ids, wall.as_deref(), &self.walls.borrow());
        for (i, thumb) in items.iter_mut().zip(thumbs) {
            i.thumb = thumb;
        }
        let shown = self.shown_of(m, &items);
        let focus = shown.iter().position(|i| i.key == cur).unwrap_or(0);
        self.carousel.set_view(View::Slices);
        self.carousel.set_items(shown, focus);
        let Some(me) = self.me.borrow().upgrade().filter(|_| !all) else { return };
        let gen = self.cards_gen.get();
        let walls = self.walls.borrow().clone();
        glib::spawn_future_local(async move {
            let made = gio::spawn_blocking(move || match m {
                Mode::Bars => preview::bar_cards(&ids, wall.as_deref(), &walls),
                _ => preview::cards(&ids, wall.as_deref(), &walls),
            });
            let Ok(thumbs) = made.await else { return };
            if me.cards_gen.get() != gen || !me.window.is_visible() {
                return; // another tab, screen or opening by now
            }
            for (i, thumb) in items.iter_mut().zip(thumbs) {
                i.thumb = thumb;
            }
            let shown = me.shown_of(m, &items);
            me.carousel.update_items(shown);
            me.update_caption();
        });
    }

    /// The cards that are shown of all of them (kept, for the Layouts tab).
    fn shown_of(&self, m: Mode, all: &[Item]) -> Vec<Item> {
        if m != Mode::Layouts {
            return all.to_vec();
        }
        self.all_layouts.replace(all.to_vec());
        self.layout_items()
    }

    /// The cards of the Layouts tab: one for the own pages, then the presets.
    fn layout_items(&self) -> Vec<Item> {
        let own = self.own_page.borrow();
        self.all_layouts.borrow().iter().filter(|i| !crate::page::is_own(&i.key) || i.key == *own).cloned().collect()
    }

    fn on_own_page(&self) -> bool {
        *self.mode.borrow() == Mode::Layouts && self.carousel.focused().is_some_and(|i| crate::page::is_own(&i.key))
    }

    /// The ready-made layout whose card is in front, when it can be changed.
    fn on_preset(&self) -> Option<String> {
        self.carousel.focused().map(|i| i.key).filter(|k| *self.mode.borrow() == Mode::Layouts && crate::edits::can(k))
    }

    /// The names of the own pages under their card; one alone needs none.
    fn fill_page_names(&self, own: &[&Item]) {
        while let Some(c) = self.page_names.first_child() {
            self.page_names.remove(&c);
        }
        self.page_scroll.set_visible(own.len() > 1);
        self.page_hint.set_visible(own.len() > 1);
        if own.len() < 2 {
            return;
        }
        for i in own {
            let b = gtk::ToggleButton::with_label(&i.title);
            b.set_widget_name(&i.key);
            b.set_focusable(false);
            b.set_active(i.key == *self.own_page.borrow());
            let (me, id) = (self.me.borrow().clone(), i.key.clone());
            b.connect_clicked(move |_| {
                if let Some(u) = me.upgrade() {
                    u.show_page(&id);
                }
            });
            self.page_names.append(&b);
        }
        self.see_page_name();
    }

    /// Mark the shown page's name, and bring it into view.
    fn see_page_name(&self) {
        let own = self.own_page.borrow().clone();
        let mut c = self.page_names.first_child();
        while let Some(w) = c {
            c = w.next_sibling();
            let on = w.widget_name() == own;
            if let Some(b) = w.downcast_ref::<gtk::ToggleButton>() {
                b.set_active(on);
            }
            if on {
                let (row, scroll) = (self.page_names.downgrade(), self.page_scroll.downgrade());
                // (once it has its place)
                glib::timeout_add_local_once(std::time::Duration::from_millis(30), move || {
                    let (Some(row), Some(scroll)) = (row.upgrade(), scroll.upgrade()) else { return };
                    let Some(r) = w.compute_bounds(&row) else { return };
                    let a = scroll.hadjustment();
                    a.clamp_page(r.x() as f64 - 40.0, (r.x() + r.width()) as f64 + 40.0);
                });
            }
        }
    }

    /// Another of the own pages in their card.
    fn show_page(&self, id: &str) {
        self.own_page.replace(id.into());
        self.see_page_name();
        self.carousel.update_items(self.layout_items());
        self.update_caption();
        self.carousel.grab_focus();
    }

    fn next_page(&self, back: bool) {
        let ids: Vec<String> = self.all_layouts.borrow().iter().filter(|i| crate::page::is_own(&i.key)).map(|i| i.key.clone()).collect();
        let at = ids.iter().position(|i| *i == *self.own_page.borrow());
        let Some(at) = at.filter(|_| ids.len() > 1) else { return };
        self.show_page(&ids[(at + if back { ids.len() - 1 } else { 1 }) % ids.len()]);
    }

    /// Rebuild the visible wallpaper list; keep the focused wallpaper when it survives the filter.
    fn refilter(&self, keep_focus: bool) {
        if *self.mode.borrow() != Mode::Wallpapers {
            return;
        }
        let keep = if keep_focus { self.carousel.focused().map(|i| i.key) } else { None };
        let want = keep
            .or_else(|| self.wall_now().map(|p| p.to_string_lossy().to_string()))
            .or_else(|| self.ui.borrow().last.as_ref().map(|p| p.to_string_lossy().to_string()));
        let walls = self.walls.borrow();
        let shown: Vec<Wallpaper> =
            filtered(&walls, &self.ui.borrow(), &self.favs.borrow(), &self.search.text()).into_iter().cloned().collect();
        let items: Vec<Item> = shown.iter().map(wall_item).collect();
        let focus = want.and_then(|k| items.iter().position(|i| i.key == k)).unwrap_or(0);
        *self.shown.borrow_mut() = shown;
        drop(walls);
        self.carousel.set_items(items, focus);
        self.update_caption();
    }

    fn update_caption(&self) {
        let n = self.item_count();
        let i = self.carousel.focus_index();
        self.count.set_text(&if n == 0 { "0".into() } else { format!("{} / {}", i + 1, n) });
        let empty = *self.mode.borrow() == Mode::Wallpapers && self.walls.borrow().is_empty() && *self.indexing.borrow() == 0;
        self.empty_actions.set_visible(empty);
        self.hint_wall.set_visible(*self.mode.borrow() == Mode::Wallpapers && !empty);
        // (its room stays while another layout is looked at: the cards do not jump)
        let mine = self.on_own_page();
        self.edit_page.set_visible(*self.mode.borrow() == Mode::Layouts);
        let there = mine || self.on_preset().is_some();
        self.edit_page.set_opacity(if there { 1.0 } else { 0.0 });
        self.edit_page.set_can_target(there);
        self.page_scroll.set_visible(mine && self.page_names.first_child().is_some());
        if let Some(b) = self.edit_page.last_child().and_downcast::<gtk::Button>() {
            b.set_label(if mine { t("Choose and arrange widgets  ( E )", "اختر الودجتس ورتّبها  ( E )") } else { t("Change this layout  ( E )", "عدّل هذا التخطيط  ( E )") });
        }
        let Some(it) = self.carousel.focused() else {
            let wall_mode = *self.mode.borrow() == Mode::Wallpapers;
            if wall_mode {
                // nothing to browse: still the desktop's own wallpaper behind (or the calm
                // gradient when there is none), never a black screen
                self.backdrop.show_image(self.bg_wall.borrow().clone());
            }
            if empty {
                // first run, or an empty folder: a short hint (the folder as the user knows it,
                // never a long absolute path) and the two ways on, as buttons
                self.title.set_text(t("No wallpapers yet", "لا توجد خلفيات بعد"));
                let folder = short_folder(&crate::paths::wallpapers_root());
                self.subtitle.set_text(&t("Add images to {}", "أضف صورًا إلى {}").replace("{}", &folder));
            } else {
                self.title.set_text(if wall_mode { t("Nothing matches", "لا شيء يطابق") } else { "" });
                self.subtitle.set_text("");
            }
            return;
        };
        let star = if self.favs.borrow().contains(&it.key) { "★  " } else { "" };
        self.title.set_text(&format!("{star}{}", it.title));
        let idx = *self.indexing.borrow();
        let extra = if idx > 0 { format!("    ·    {}", t("indexing {} new wallpapers…", "فهرسة {} خلفية جديدة…").replace("{}", &idx.to_string())) } else { String::new() };
        // (a wallpaper's caption carries its category as tracked caps: markup, see wall_item)
        let extra = glib::markup_escape_text(&extra);
        if *self.mode.borrow() == Mode::Wallpapers {
            self.subtitle.set_markup(&format!("{}{}", it.subtitle, extra));
        } else {
            self.subtitle.set_text(&format!("{}{}", it.subtitle, extra));
        }
        if *self.mode.borrow() == Mode::Wallpapers {
            self.ui.borrow_mut().last = Some(PathBuf::from(&it.key));
        }
        if *self.mode.borrow() == Mode::Wallpapers {
            self.preview_backdrop(&it);
            self.prefetch(PathBuf::from(&it.key));
        } else {
            self.backdrop.show_image(it.thumb.clone());
        }
    }

    /// Live preview: the backdrop follows the focused wallpaper once browsing pauses (150 ms), so
    /// fast scrolling does not cross-fade through every card. Its neighbours are decoded ahead.
    /// Only the picker's own backdrop changes: the real wallpaper (and with it Noctalia's colour
    /// theme, the lock screen and the history) changes on Enter/Space only, so Esc, a click
    /// outside or a crash leave the desktop exactly as it was.
    fn preview_backdrop(&self, it: &Item) {
        let i = self.carousel.focus_index();
        let near: Vec<PathBuf> = {
            let shown = self.shown.borrow();
            [i + 1, i.wrapping_sub(1), i + 2, i.wrapping_sub(2)]
                .iter()
                .filter_map(|j| shown.get(*j))
                .map(|w| w.thumb.clone())
                .filter(|t| t.exists())
                .collect()
        };
        let pic = it.thumb.clone().filter(|t| t.exists()).or_else(|| Some(PathBuf::from(&it.key)));
        let gen = self.preview_gen.get().wrapping_add(1);
        self.preview_gen.set(gen);
        let Some(me) = self.me.borrow().upgrade() else { return };
        // the first card on open is the desktop's own wallpaper: no wait
        let wait = match (self.backdrop.has_picture(), pace::level()) {
            (false, _) => 0,
            (true, 0) => 150,
            _ => 450,
        };
        glib::timeout_add_local_once(std::time::Duration::from_millis(wait), move || {
            if me.preview_gen.get() != gen || *me.mode.borrow() != Mode::Wallpapers || !me.window.is_visible() {
                return;
            }
            me.backdrop.show_preview(pic);
            me.backdrop.prefetch(near);
        });
    }

    /// Picture for the Wallpapers tab's backdrop: the wallpaper on the desktop now (or `applied`),
    /// as its cached thumbnail when indexed (fast), else the file itself.
    /// Whoever set it: Noctalia (asked over IPC, else its saved settings), Andalus Studio, or
    /// Plasma (noctalia::current_wallpaper). A path that no longer exists is skipped.
    fn backdrop_wall(&self, applied: Option<&Path>) -> Option<PathBuf> {
        let candidates = applied
            .map(Path::to_path_buf)
            .into_iter()
            .chain(self.wall_now())
            .chain(noctalia::noctalia_saved_wallpaper());
        for cur in candidates {
            let thumb = self.walls.borrow().iter().find(|w| w.path == cur).map(|w| w.thumb.clone());
            if let Some(p) = thumb.filter(|t| t.exists()).or_else(|| cur.is_file().then_some(cur)) {
                return Some(p);
            }
        }
        None
    }

    /// Decode the focused wallpaper at screen size once browsing pauses (for grow and peek).
    fn prefetch(&self, p: PathBuf) {
        if self.full.borrow().as_ref().is_some_and(|f| f.0 == p) || self.full_want.borrow().as_ref() == Some(&p) {
            return;
        }
        self.full_want.replace(Some(p.clone()));
        let Some(me) = self.me.borrow().upgrade() else { return };
        glib::timeout_add_local_once(std::time::Duration::from_millis(if pace::level() == 0 { 200 } else { 700 }), move || {
            if me.full_want.borrow().as_ref() != Some(&p) {
                return; // already browsing elsewhere
            }
            me.load_full(p, |_| {});
        });
    }

    fn load_full(self: &Rc<Self>, p: PathBuf, then: impl FnOnce(bool) + 'static) {
        let me = self.clone();
        let size = self.here().map_or((1920, 1080), |s| s.px());
        glib::spawn_future_local(async move {
            let q = p.clone();
            let res = gio::spawn_blocking(move || transition::screen_texture(&q, size)).await;
            let Ok(Some(px)) = res else {
                then(false);
                return;
            };
            // (closed meanwhile, or its screen changed size: of no use)
            if !me.window.is_visible() && !me.growing.get() || me.here().is_some_and(|s| s.px() != size) && !me.growing.get() {
                return;
            }
            let ms = px.ms;
            let tex = px.texture();
            me.full.replace(Some((p.clone(), tex.clone(), ms)));
            if me.hero.mode() == stage::HeroMode::Peek && me.focused_path().as_ref() == Some(&p) {
                me.hero.set_texture(tex);
            }
            then(true);
        });
    }

    fn focused_path(&self) -> Option<PathBuf> {
        (*self.mode.borrow() == Mode::Wallpapers).then(|| self.carousel.focused().map(|i| PathBuf::from(i.key))).flatten()
    }

    /// The best texture for the focused wallpaper available right now: full size, else the card's.
    fn best_texture(&self) -> Option<gdk::Texture> {
        let p = self.focused_path()?;
        if let Some((fp, t, _)) = self.full.borrow().as_ref() {
            if *fp == p {
                return Some(t.clone());
            }
        }
        let thumb = self.carousel.focused()?.thumb?;
        self.carousel.cached_texture(&thumb)
    }

    /// Hold P: the focused wallpaper full screen, without applying it.
    fn peek(&self, on: bool) {
        use stage::HeroMode;
        if self.growing.get() {
            return;
        }
        if on {
            if self.hero.mode() == HeroMode::Peek {
                return; // key repeat
            }
            let Some(t) = self.best_texture() else { return };
            self.hero.run(HeroMode::Peek, Some(t), 220.0, false, || {});
        } else if self.hero.mode() == HeroMode::Peek {
            let h = self.hero.clone();
            self.hero.run(HeroMode::Peek, None, 220.0, true, move || h.reset());
        }
    }

    /// Enter on a wallpaper: the card grows into the full-screen wallpaper, then hands over to
    /// the bottom-layer surface (transition::cover), which switches the real wallpaper under it.
    fn grow_apply(self: &Rc<Self>, it: &Item) -> bool {
        let path = PathBuf::from(&it.key);
        let change = Change::one(&path, &self.screens.scope());
        // the card grows into the wallpaper of the screen it is on: only when that one changes
        let Some(here) = self.here().filter(|h| change.walls.iter().any(|(s, _)| s.connector == h.connector)) else { return false };
        let Some(mut shape) = self.carousel.focused_shape() else { return false };
        let Some(start) = self.best_texture() else { return false };
        let Some(off) = self.carousel.compute_point(&self.hero, &graphene::Point::new(0.0, 0.0)) else { return false };
        shape[0] += off.x() as f64;
        shape[1] += off.y() as f64;
        self.growing.set(true);
        self.grow.set(0);
        self.pending.replace(Some(change.clone()));
        self.others.take();
        // (keys do nothing while it grows: it must never last)
        let gen = self.grow_gen.get().wrapping_add(1);
        self.grow_gen.set(gen);
        let me = self.clone();
        glib::timeout_add_local_once(std::time::Duration::from_secs(8), move || {
            if me.grow_gen.get() == gen && me.growing.get() {
                me.grow_abort();
            }
        });
        if change.walls.len() > 1 {
            // the other screens' pictures are decoded meanwhile; one that takes far too long is
            // not waited for (its screen then changes without a fade)
            let me = self.clone();
            let p = path.clone();
            let c = change.clone();
            glib::spawn_future_local(async move {
                let o = gio::spawn_blocking(move || transition::others(&c, &here.connector, here.px())).await;
                if let (Ok(o), true) = (o, me.pending.borrow().is_some()) {
                    me.others.replace(o);
                }
                me.grow_step(&p, 4);
            });
            let me = self.clone();
            let p = path.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(GROW_MS as u64 + 900), move || me.grow_step(&p, 4));
        } else {
            self.grow.set(4);
        }
        let me = self.clone();
        let p = path.clone();
        self.hero.run(stage::HeroMode::Grow(shape), Some(start), GROW_MS, false, move || me.grow_step(&p, 1));
        let have_full = self.full.borrow().as_ref().is_some_and(|f| f.0 == path);
        if have_full {
            self.grow_step(&path, 2);
        } else {
            let me = self.clone();
            let p = path.clone();
            self.load_full(path, move |ok| {
                if !ok {
                    // undecodable: plain change
                    me.grow_abort();
                    return;
                }
                if let Some((_, t, _)) = me.full.borrow().as_ref() {
                    me.hero.set_texture(t.clone());
                }
                me.grow_step(&p, 2);
            });
        }
        true
    }

    /// The growing card cannot go on: away with the picker, the wallpaper changes all the same.
    fn grow_abort(&self) {
        let Some(c) = self.pending.borrow_mut().take() else { return }; // handed over already
        self.hide();
        if let Some(app) = self.window.application() {
            transition::play(&app, c, None, || {});
        }
    }

    fn grow_step(self: &Rc<Self>, path: &std::path::Path, bit: u8) {
        if !self.growing.get() {
            return;
        }
        self.grow.set(self.grow.get() | bit);
        if self.grow.get() != 7 {
            return;
        }
        let Some((_, tex, ms)) = self.full.borrow().clone().filter(|f| f.0 == path) else { return };
        let (Some(app), Some(here)) = (self.window.application(), self.here()) else { return };
        let Some(change) = self.pending.borrow_mut().take() else { return }; // handed over already
        let me = self.clone();
        transition::cover(&app, change, here.connector, tex, ms, self.others.take(), move || me.fade_out_hide());
    }

    /// The bottom-layer copy is on screen: fade the picker away, revealing the windows over it.
    fn fade_out_hide(self: &Rc<Self>) {
        if !self.growing.get() {
            return; // hidden meanwhile (its screen was unplugged)
        }
        self.fading.set(true);
        let me = self.clone();
        let start = std::cell::Cell::new(0i64);
        self.window.add_tick_callback(move |w, clock| {
            if !me.fading.get() {
                return glib::ControlFlow::Break; // hidden or reopened meanwhile
            }
            let now = clock.frame_time();
            if start.get() == 0 {
                start.set(now);
            }
            let t = ((now - start.get()) as f64 / 260_000.0).min(1.0);
            w.set_opacity(1.0 - t * t * (3.0 - 2.0 * t));
            if t >= 1.0 {
                me.hide();
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
        // the compositor may stop sending frames to an (almost) transparent surface: never leave
        // an invisible but "open" picker behind, or the next shortcut press only closes it
        let me = self.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(700), move || {
            if me.fading.get() {
                me.hide();
            }
        });
    }

    /// Open on screen for the user (not hidden, not fading away after an apply).
    fn is_open(&self) -> bool {
        self.window.is_visible() && !self.fading.get() && !self.growing.get()
    }

    fn apply(&self, close: bool) {
        let Some(it) = self.carousel.focused() else { return };
        match *self.mode.borrow() {
            Mode::Wallpapers => {
                let p = PathBuf::from(&it.key);
                save_ui_state(&self.ui.borrow());
                if close && settings::load().transition != "off" {
                    if let Some(me) = self.me.borrow().upgrade() {
                        if me.grow_apply(&it) {
                            return;
                        }
                    }
                }
                // staying open: the backdrop follows the desktop to the new wallpaper
                let bg = self.backdrop_wall(Some(&p));
                self.bg_wall.replace(bg.clone());
                self.backdrop.show_image(bg);
                if let Some(app) = self.window.application() {
                    let on = self.here().map(|s| s.connector);
                    transition::play(&app, Change::one(&p, &self.screens.scope()), on, || {});
                }
            }
            Mode::Layouts => {
                let id = it.key.clone();
                settings::touch("layout");
                layouts::apply_async(id, self.screens.scope());
            }
            Mode::Bars => bars::apply_async(it.key.clone(), self.screens.scope()),
        }
        if close {
            self.hide();
        } else {
            let (applying, applied) = (t("Applying…", "جارٍ التطبيق…"), t("Applied", "طُبِّق"));
            self.subtitle.set_text(if *self.mode.borrow() != Mode::Wallpapers { applying } else { applied });
            // the layout switch runs in the background (Noctalia reloads its widgets in ~1 s)
            let sub = self.subtitle.downgrade();
            glib::timeout_add_local_once(std::time::Duration::from_millis(1600), move || {
                if let Some(s) = sub.upgrade().filter(|s| s.text() == applying) {
                    s.set_text(applied);
                }
            });
        }
    }

    fn hide(&self) {
        save_ui_state(&self.ui.borrow());
        if self.card_open.get() {
            self.close_card();
        }
        self.fading.set(false);
        self.window.set_visible(false);
        self.carousel.drop_textures();
        // reset the stage for the next open and free the big textures
        self.growing.set(false);
        self.hero.reset();
        self.backdrop.clear();
        self.window.set_opacity(1.0);
        self.pending.replace(None);
        self.others.take();
        self.on.replace(None);
        visual::pause(false);
        self.full.replace(None);
        self.full_want.replace(None);
        // the hidden picker keeps its widgets (reopening stays instant) but not its surface and
        // GPU renderer: -9 MB while hidden, ~3 ms more on the next open
        WidgetExt::unrealize(&self.window);
        // decoded full-size images leave the heap at its high-water mark: give it back once the
        // textures are gone (glibc)
        glib::timeout_add_local_once(std::time::Duration::from_millis(1500), crate::pace::give_back);
    }

    fn show(self: &Rc<Self>, mode: Mode) {
        settings::say_damaged();
        visual::pause(true);
        self.scope_picked.set(false);
        self.screens.select(Scope::All);
        self.screens.set_screens(&screens::list());
        crate::ember::follow();
        self.carousel.set_accent(crate::ember::accent().unwrap_or_else(accent_from_theme));
        // desktop layouts are Noctalia desktop widgets: without Noctalia only wallpapers
        let lay_ok = noctalia::available();
        self.mode_lay.set_visible(lay_ok);
        self.mode_bars.set_visible(lay_ok);
        self.widgets_btn.set_visible(lay_ok);
        let mode = if lay_ok { mode } else { Mode::Wallpapers };
        // (re)load the library: cached entries now, new files in the background
        let (ready, todo) = library::load();
        let mut cats: Vec<String> = ready.iter().chain(std::iter::empty()).map(|w| w.category.clone()).collect();
        cats.extend(todo.iter().map(|t| t.1.clone()));
        cats.sort();
        cats.dedup();
        cats.retain(|c| !c.is_empty());
        let mut names = vec![String::new()];
        names.extend(cats.iter().cloned());
        let labels: Vec<&str> =
            std::iter::once(t("All folders", "كل المجلدات")).chain(cats.iter().map(|s| s.as_str())).collect();
        *self.folder_names.borrow_mut() = names.clone();
        self.folders.set_model(Some(&gtk::StringList::new(&labels)));
        let cat = self.ui.borrow().category.clone();
        self.folders.set_selected(names.iter().position(|n| *n == cat).unwrap_or(0) as u32);
        let mut sorted = ready.clone();
        sorted.sort_by(|a, b| (&a.category, &a.path).cmp(&(&b.category, &b.path)));
        *self.walls.borrow_mut() = sorted;
        let filt = self.ui.borrow().filter.clone();
        if let Some((_, b)) = self.filter_buttons.iter().find(|(n, _)| *n == filt) {
            b.set_active(true);
        }
        let grid = self.ui.borrow().view == "grid";
        self.view_btn.set_active(grid);
        if !todo.is_empty() {
            *self.indexing.borrow_mut() = todo.len();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                library::build(ready, todo, Some(tx));
            });
            let u = self.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
                let mut got = vec![];
                let mut closed = false;
                loop {
                    match rx.try_recv() {
                        Ok(w) => got.push(w),
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(_) => {
                            closed = true;
                            break;
                        }
                    }
                }
                if !got.is_empty() {
                    let n = got.len();
                    {
                        let mut ws = u.walls.borrow_mut();
                        ws.extend(got);
                        ws.sort_by(|a, b| (&a.category, &a.path).cmp(&(&b.category, &b.path)));
                    }
                    let left = u.indexing.borrow().saturating_sub(n);
                    *u.indexing.borrow_mut() = left;
                    u.refilter(true);
                }
                if closed {
                    *u.indexing.borrow_mut() = 0;
                    u.update_caption();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }
        // (activating the tab's button runs set_mode through its toggled handler: not twice)
        let b = self.mode_button(mode);
        if b.is_active() {
            self.set_mode(mode);
        } else {
            b.set_active(true);
        }
        self.window.present();
        self.carousel.grab_focus();
        if panels::card_due() {
            self.show_card();
        }
        // test hook (screenshots of the animations): ANDALUS_DEMO=grow|peek on the resident instance
        if let Ok(demo) = std::env::var("ANDALUS_DEMO") {
            let me = self.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || match demo.as_str() {
                "grow" => me.apply(true),
                "peek" => {
                    me.peek(true);
                    let me2 = me.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(1400), move || me2.peek(false));
                }
                _ => {}
            });
        }
    }
}

/// With a non-Latin keyboard layout active (e.g. Arabic), letter keys arrive as non-Latin keysyms;
/// translate the physical key in the first (Latin) layout so h/j/k/l/g/f/r/s/q and / still work.
pub fn latin_key(c: &gtk::EventControllerKey, key: gdk::Key, code: u32, mods: gdk::ModifierType) -> gdk::Key {
    if key.to_unicode().is_none_or(|ch| ch.is_ascii()) {
        return key;
    }
    c.widget()
        .map(|w| w.display())
        .and_then(|d| d.translate_key(code, mods & gdk::ModifierType::SHIFT_MASK, 0))
        .map(|(k, ..)| k)
        .filter(|k| k.to_unicode().is_some_and(|ch| ch.is_ascii()))
        .unwrap_or(key)
}

/// A colour filter's name in the UI language.
fn colour_name(c: &str) -> &str {
    match c {
        "red" => t("red", "أحمر"),
        "orange" => t("orange", "برتقالي"),
        "yellow" => t("yellow", "أصفر"),
        "green" => t("green", "أخضر"),
        "blue" => t("blue", "أزرق"),
        "purple" => t("purple", "بنفسجي"),
        "pink" => t("pink", "وردي"),
        "mono" => t("mono", "أحادي"),
        other => other,
    }
}

/// A folder as the user knows it: relative to the home folder ("Pictures/Wallpapers"), else
/// its last two parts ("…/media/Wallpapers"); never a long absolute path.
fn short_folder(p: &Path) -> String {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if let Ok(rel) = p.strip_prefix(&home) {
        if !rel.as_os_str().is_empty() && !home.as_os_str().is_empty() {
            return rel.display().to_string();
        }
    }
    let parts: Vec<String> = p.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    match parts.as_slice() {
        [last, parent] => format!("…/{parent}/{last}"),
        _ => p.display().to_string(),
    }
}

fn wall_item(w: &Wallpaper) -> Item {
    let cat = if w.category.is_empty() { t("Wallpapers", "الخلفيات").to_string() } else { w.category.clone() };
    Item {
        key: w.path.to_string_lossy().to_string(),
        title: w.name.clone(),
        // Pango markup: the category is a short caps label (tracked), the rest plain text
        subtitle: format!(
            "<span letter_spacing=\"{}\">{}</span>    ·    {}    ·    {}",
            // (Arabic letters are joined: spacing would tear them apart)
            if crate::i18n::is_arabic() { 0 } else { 1600 },
            glib::markup_escape_text(&cat.to_uppercase()),
            crate::i18n::size(w.width, w.height),
            glib::markup_escape_text(&w.colors.iter().map(|c| colour_name(c)).collect::<Vec<_>>().join(" + "))
        ),
        thumb: Some(w.thumb.clone()),
    }
}

/// The settings button and its popover: General (transitions, automatic changes, folder) and
/// Taskbar pages (the open tab picks the page); also the General page's shortcuts button.
fn settings_button() -> (gtk::MenuButton, gtk::Stack, gtk::Button, gtk::ScrolledWindow) {
    let st = Rc::new(RefCell::new(settings::load()));
    let grid = gtk::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(14);
    grid.set_margin_top(14);
    grid.set_margin_bottom(14);
    grid.set_margin_start(16);
    grid.set_margin_end(16);
    let head = |text: &str| {
        let l = gtk::Label::new(Some(text));
        l.add_css_class("heading");
        l.set_xalign(0.0);
        l
    };
    // the General page's fields over the file as it is now (the Taskbar page saves its own part)
    let save = {
        let st = st.clone();
        move || {
            let g = st.borrow();
            let r = settings::edit(|all| {
                all.transition = g.transition.clone();
                all.transition_ms = g.transition_ms;
                all.wall = g.wall.clone();
                all.layout = g.layout.clone();
                all.lockscreen_follows = g.lockscreen_follows;
                all.wallpapers = g.wallpapers.clone();
                all.side_card = g.side_card.clone();
                all.second_card = g.second_card.clone();
            });
            settings::say_not_saved(r.map_err(|e| e.to_string()));
        }
    };

    // transition
    grid.attach(&head(t("Wallpaper transition", "انتقال الخلفية")), 0, 0, 2, 1);
    let mut names = vec![t("Random (different each time)", "عشوائي (مختلف في كل مرة)").to_string()];
    names.extend(transition::KINDS.iter().map(|k| t(k.1, k.2).to_string()));
    names.push(t("Off (Plasma fade)", "متوقف (تلاشي Plasma)").to_string());
    let keys: Vec<String> = std::iter::once("random".to_string())
        .chain(transition::KINDS.iter().map(|k| k.0.to_string()))
        .chain(std::iter::once("off".to_string()))
        .collect();
    let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    let tr = gtk::DropDown::from_strings(&refs);
    tr.set_selected(keys.iter().position(|k| *k == st.borrow().transition).unwrap_or(0) as u32);
    {
        let (st, save) = (st.clone(), save.clone());
        tr.connect_selected_notify(move |d| {
            st.borrow_mut().transition = keys[d.selected() as usize].clone();
            save();
        });
    }
    grid.attach(&tr, 0, 1, 1, 1);
    let speeds = [(t("Quick", "سريع"), 800u32), (t("Normal", "عادي"), 1200), (t("Slow", "بطيء"), 1800), (t("Very slow", "بطيء جدًا"), 2600)];
    let sp = gtk::DropDown::from_strings(&speeds.iter().map(|s| s.0).collect::<Vec<_>>());
    let cur_ms = st.borrow().transition_ms;
    sp.set_selected(speeds.iter().position(|s| s.1 >= cur_ms).unwrap_or(1) as u32);
    {
        let (st, save) = (st.clone(), save.clone());
        sp.connect_selected_notify(move |d| {
            st.borrow_mut().transition_ms = speeds[d.selected() as usize].1;
            save();
        });
    }
    grid.attach(&sp, 1, 1, 1, 1);

    // automatic changes
    let intervals = [
        (t("Never on a timer", "بلا مؤقت"), 0u32),
        (t("Every 15 minutes", "كل 15 دقيقة"), 15),
        (t("Every 20 minutes", "كل 20 دقيقة"), 20),
        (t("Every 30 minutes", "كل 30 دقيقة"), 30),
        (t("Every hour", "كل ساعة"), 60),
        (t("Every 3 hours", "كل 3 ساعات"), 180),
        (t("Every 6 hours", "كل 6 ساعات"), 360),
        (t("Every day", "كل يوم"), 1440),
    ];
    let mut row = 2;
    for (what, title) in [
        ("wall", t("Change the wallpaper automatically", "تغيير الخلفية تلقائيًا")),
        ("layout", t("Change the desktop layout automatically", "تغيير تخطيط سطح المكتب تلقائيًا")),
    ] {
        let h = head(title);
        h.set_margin_top(10);
        grid.attach(&h, 0, row, 2, 1);
        row += 1;
        let get = |s: &settings::Settings| if what == "wall" { s.wall.clone() } else { s.layout.clone() };
        let a = get(&st.borrow());
        let dd = gtk::DropDown::from_strings(&intervals.iter().map(|s| s.0).collect::<Vec<_>>());
        dd.set_selected(intervals.iter().position(|s| s.1 == a.every_min).unwrap_or(0) as u32);
        {
            let (st, save) = (st.clone(), save.clone());
            dd.connect_selected_notify(move |d| {
                let v = intervals[d.selected() as usize].1;
                if what == "wall" { st.borrow_mut().wall.every_min = v } else { st.borrow_mut().layout.every_min = v }
                save();
            });
        }
        grid.attach(&dd, 0, row, 2, 1);
        row += 1;
        let checks = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        for (key, label, on) in [
            ("login", t("At login", "عند تسجيل الدخول"), a.on_login),
            ("wake", t("After sleep", "بعد السكون"), a.on_wake),
            ("lock", t("After the screen was locked", "بعد قفل الشاشة"), a.on_lock),
        ] {
            let c = gtk::CheckButton::with_label(label);
            c.set_active(on);
            let (st, save) = (st.clone(), save.clone());
            c.connect_toggled(move |c| {
                {
                    let mut s = st.borrow_mut();
                    let a = if what == "wall" { &mut s.wall } else { &mut s.layout };
                    match key {
                        "login" => a.on_login = c.is_active(),
                        "wake" => a.on_wake = c.is_active(),
                        _ => a.on_lock = c.is_active(),
                    }
                }
                save();
            });
            checks.append(&c);
        }
        grid.attach(&checks, 0, row, 2, 1);
        row += 1;
    }
    // the side card of Horizon and Resonance (card.rs)
    let h = head(crate::i18n::t("Side card on Horizon and Resonance", "البطاقة الجانبية في Horizon وResonance"));
    h.set_margin_top(10);
    grid.attach(&h, 0, row, 2, 1);
    row += 1;
    let cards: [(&str, &str, &str); 4] = [
        ("", "As the layout does (the system; the song while music plays)", "كما في التخطيط (النظام، والأغنية أثناء تشغيل الموسيقى)"),
        ("music", "The system; the song while music plays", "النظام، والأغنية أثناء تشغيل الموسيقى"),
        ("system", "The system only", "النظام فقط"),
        ("none", "Nothing", "لا شيء"),
    ];
    let names: Vec<&str> = cards.iter().map(|c| crate::i18n::t(c.1, c.2)).collect();
    let sc = gtk::DropDown::from_strings(&names);
    sc.set_selected(cards.iter().position(|c| c.0 == st.borrow().side_card).unwrap_or(0) as u32);
    sc.set_tooltip_text(Some(crate::i18n::t(
        "Videos (a YouTube tab) never take the card: only music does",
        "الفيديو (مثل يوتيوب) لا يظهر في البطاقة: الموسيقى فقط",
    )));
    {
        let (st, save) = (st.clone(), save.clone());
        sc.connect_selected_notify(move |d| {
            st.borrow_mut().side_card = cards[d.selected() as usize].0.to_string();
            save();
        });
    }
    grid.attach(&sc, 0, row, 2, 1);
    row += 1;
    // the second card of Resonance, Vantage and Script (card.rs draw2)
    let h = head(crate::i18n::t("Second card on Resonance, Vantage and Script", "البطاقة الثانية في Resonance وVantage وScript"));
    h.set_margin_top(10);
    grid.attach(&h, 0, row, 2, 1);
    row += 1;
    let seconds: [(&str, &str, &str); 2] = [
        ("", "As the layout does (sound · storage and network · the day)", "كما في التخطيط (الصوت · التخزين والشبكة · اليوم)"),
        ("none", "Nothing", "لا شيء"),
    ];
    let names: Vec<&str> = seconds.iter().map(|c| crate::i18n::t(c.1, c.2)).collect();
    let sc2 = gtk::DropDown::from_strings(&names);
    sc2.set_selected(seconds.iter().position(|c| c.0 == st.borrow().second_card).unwrap_or(0) as u32);
    sc2.set_tooltip_text(Some(crate::i18n::t(
        "Resonance: where the sound goes and how loud. Vantage: the drives and the network. Script: the weekday, hand-written, and the day as a line",
        "Resonance: إلى أين يذهب الصوت ومستواه. Vantage: الأقراص والشبكة. Script: يوم الأسبوع بخط اليد واليوم كخط زمني",
    )));
    {
        let (st, save) = (st.clone(), save.clone());
        sc2.connect_selected_notify(move |d| {
            st.borrow_mut().second_card = seconds[d.selected() as usize].0.to_string();
            save();
        });
    }
    grid.attach(&sc2, 0, row, 2, 1);
    row += 1;
    let lock = gtk::CheckButton::with_label(t("Use the same wallpaper on the lock screen", "الخلفية نفسها على شاشة القفل"));
    lock.set_active(st.borrow().lockscreen_follows);
    lock.set_margin_top(10);
    {
        let (st, save) = (st.clone(), save.clone());
        lock.connect_toggled(move |c| {
            st.borrow_mut().lockscreen_follows = c.is_active();
            save();
            if c.is_active() {
                if let Some(w) = noctalia::current_wallpaper() {
                    noctalia::set_lockscreen_wallpaper(std::path::Path::new(&w));
                }
            }
        });
    }
    grid.attach(&lock, 0, row, 2, 1);
    row += 1;
    // wallpaper folder (typed: a file chooser would open under this full-screen overlay)
    let h = head(t("Wallpaper folder", "مجلد الخلفيات"));
    h.set_margin_top(10);
    grid.attach(&h, 0, row, 2, 1);
    row += 1;
    let folder = gtk::Entry::new();
    folder.set_placeholder_text(Some("~/Pictures/Wallpapers"));
    folder.set_text(&st.borrow().wallpapers);
    folder.add_css_class("ltr"); // a path reads left to right in both languages
    folder.set_tooltip_text(Some(t(
        "Enter to use it. Subfolders become categories. Empty = ~/Pictures/Wallpapers",
        "اضغط Enter لاستخدامه. المجلدات الفرعية تصبح فئات. فارغ = ~/Pictures/Wallpapers",
    )));
    {
        let (st, save) = (st.clone(), save.clone());
        folder.connect_activate(move |e| {
            let t = e.text().trim().to_string();
            if t.is_empty() || crate::paths::expand_home(&t).is_dir() {
                e.remove_css_class("error");
                st.borrow_mut().wallpapers = t;
                save();
                noctalia::notify(
                    "folder-pictures",
                    crate::i18n::t("Wallpaper folder saved", "حُفظ مجلد الخلفيات"),
                    &crate::i18n::tn("Close and reopen {} to browse it", "أغلق {} وافتحه مجددًا لتصفّحه"),
                );
            } else {
                e.add_css_class("error");
            }
        });
    }
    grid.attach(&folder, 0, row, 2, 1);
    row += 1;
    let note = gtk::Label::new(Some(t(
        "Wallpapers are picked from the filter and folder last used here.",
        "تُختار الخلفيات من آخر تصفية ومجلد استُخدما هنا.",
    )));
    note.add_css_class("dim-label");
    note.set_xalign(0.0);
    note.set_margin_top(6);
    grid.attach(&note, 0, row, 2, 1);
    row += 1;
    let help = gtk::Button::with_label(crate::i18n::t("Keyboard shortcuts…", "اختصارات لوحة المفاتيح…"));
    help.set_halign(gtk::Align::Start);
    help.set_margin_top(10);
    grid.attach(&help, 0, row, 2, 1);
    // the language, one small line at the top (seen without scrolling on a short screen): the
    // system's (English unless the session is Arabic) or a fixed one
    let lang_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    lang_row.add_css_class("andalus-lang");
    lang_row.set_margin_bottom(4);
    let ll = gtk::Label::new(Some(t("Language", "اللغة")));
    ll.add_css_class("dim-label");
    lang_row.append(&ll);
    let sys = if crate::i18n::session_is_arabic(|k| std::env::var(k).ok()) { "العربية" } else { "English" };
    let sys_label = format!("{} ({sys})", t("System", "النظام"));
    const LANGS: [&str; 3] = ["", "en", "ar"];
    let lang = gtk::DropDown::from_strings(&[sys_label.as_str(), "English", "العربية"]);
    lang.set_selected(LANGS.iter().position(|l| *l == st.borrow().language).unwrap_or(0) as u32);
    lang.set_tooltip_text(Some(&crate::i18n::tn("{} reopens in the chosen language", "يُعاد فتح {} باللغة المختارة")));
    lang_row.append(&lang);
    let lnote = gtk::Label::new(Some(t("Reopens at once", "يُعاد فتحه فورًا")));
    lnote.add_css_class("dim-label");
    lnote.add_css_class("andalus-lang-note");
    lang_row.append(&lnote);
    {
        let st = st.clone();
        lang.connect_selected_notify(move |d| {
            let choice = LANGS[(d.selected() as usize).min(2)];
            st.borrow_mut().language = choice.to_string();
            settings::say_not_saved(settings::edit(|all| all.language = choice.to_string()).map_err(|e| e.to_string()));
            if crate::i18n::decide(choice, |k| std::env::var(k).ok()) != crate::i18n::is_arabic() {
                relaunch();
            }
        });
    }
    grid.insert_row(0);
    grid.attach(&lang_row, 0, 0, 2, 1);

    let stack = gtk::Stack::new();
    stack.set_vhomogeneous(false);
    stack.set_hhomogeneous(false);
    stack.add_titled(&grid, Some("general"), crate::i18n::t("General", "عام"));
    let tb = panels::taskbar_page();
    tb.set_margin_top(14);
    tb.set_margin_bottom(14);
    tb.set_margin_start(16);
    tb.set_margin_end(16);
    stack.add_titled(&tb, Some("taskbar"), crate::i18n::t("Taskbar", "شريط المهام"));
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.set_halign(gtk::Align::Center);
    switcher.set_margin_top(10);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.append(&switcher);
    // on short screens (768 px) the General page is taller than the room under the toolbar:
    // it scrolls there instead of being cut off at the screen's edge
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_propagate_natural_height(true);
    scroll.set_propagate_natural_width(true);
    // (set again for the screen the picker opens on, see `entered`)
    let screen_h = screens::main().map_or(1080, |s| s.h);
    scroll.set_max_content_height((screen_h - 180).max(360));
    scroll.set_child(Some(&stack));
    body.append(&scroll);
    if crate::i18n::is_arabic() {
        panels::set_direction_deep(body.upcast_ref());
    }
    let pop = gtk::Popover::new();
    pop.set_child(Some(&body));
    let b = gtk::MenuButton::new();
    b.set_icon_name("emblem-system-symbolic");
    b.set_tooltip_text(Some(t("Settings: transitions, automatic changes, taskbar  ( S )", "الإعدادات: الانتقالات والتغيير التلقائي وشريط المهام  ( S )")));
    b.set_focusable(false);
    b.set_popover(Some(&pop));
    (b, stack, help, scroll)
}

thread_local! {
    /// the page the picker shows (or showed last), for reopening it after a language change
    static SHOWN_MODE: std::cell::Cell<Mode> = const { std::cell::Cell::new(Mode::Wallpapers) };
    /// this process is the resident instance (not a render-ui run): it may restart itself
    static RESIDENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A new language: the texts are built once per process, so the resident instance starts again
/// in its place (same process id, like after an update) and reopens the picker on the same page
/// with the settings open. Waits for a running wallpaper transition.
fn relaunch() {
    if !RESIDENT.with(|r| r.get()) {
        return;
    }
    let mode = SHOWN_MODE.with(|m| m.get());
    glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
        if crate::transition::busy() {
            return glib::ControlFlow::Continue;
        }
        let exe = std::fs::read_link("/proc/self/exe").map(|p| PathBuf::from(p.to_string_lossy().trim_end_matches(" (deleted)")));
        let Ok(exe) = exe else { return glib::ControlFlow::Break };
        let page = match mode {
            Mode::Wallpapers => "wallpapers",
            Mode::Layouts => "layouts",
            Mode::Bars => "bars",
        };
        eprintln!("andalus-desktop: language changed; restarting the resident instance");
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(&exe).args([page, "--settings"]).exec();
        eprintln!("andalus-desktop: restart failed: {err}");
        glib::ControlFlow::Break
    });
}

pub fn run(initial: Mode) -> glib::ExitCode {
    run_argv(initial, std::env::args().collect())
}

fn run_argv(initial: Mode, argv: Vec<String>) -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("org.andalus.Desktop")
        .flags(gtk::gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    crate::ember::watch(&app);
    let ui: Rc<RefCell<Option<Rc<Ui>>>> = Rc::new(RefCell::new(None));
    let first = Rc::new(std::cell::Cell::new(true));
    let u2 = ui.clone();
    app.connect_command_line(move |app, cl| {
        let args: Vec<String> = cl.arguments().iter().skip(1).map(|a| a.to_string_lossy().to_string()).collect();
        let mode = match args.first().map(String::as_str) {
            Some("layouts") => Mode::Layouts,
            Some("bars") => Mode::Bars,
            Some("wallpapers") => Mode::Wallpapers,
            _ => initial,
        };
        if args.iter().any(|a| a == "--quit") {
            app.quit();
            return glib::ExitCode::SUCCESS;
        }
        // `andalus-desktop wall set|random` forwards here so the change gets a transition
        if let Some(i) = args.iter().position(|a| a == "--apply-wall") {
            if let Some(p) = args.get(i + 1) {
                let hold = if first.get() { Some(app.hold()) } else { None }; // not resident: exit after
                let scope = args.iter().position(|a| a == "--on").and_then(|i| args.get(i + 1)).map_or(Scope::All, |id| Scope::One(id.clone()));
                transition::play(app, Change::one(Path::new(p), &scope), None, move || drop(hold));
            }
            return glib::ExitCode::SUCCESS;
        }
        if !gtk4_layer_shell::is_supported() {
            eprintln!("andalus-desktop: this compositor has no wlr-layer-shell (GNOME?); it needs KDE Plasma, Hyprland, Sway, niri…");
            crate::noctalia::notify(
                "dialog-error",
                crate::i18n::app_name(),
                t(
                    "This desktop has no layer-shell support (needed for the full-screen picker).",
                    "سطح المكتب هذا لا يدعم layer-shell (يحتاجه المنتقي بملء الشاشة).",
                ),
            );
            return glib::ExitCode::FAILURE;
        }
        if first.replace(false) {
            RESIDENT.with(|r| r.set(true));
            // the screens are followed here, on the GTK thread; what changes with them is put right
            {
                let (app, u) = (app.clone(), u2.clone());
                screens::watch(move |before, now| {
                    eprintln!("andalus-desktop: screens: {}", now.iter().map(|s| format!("{} {}x{}@{}", s.connector, s.w, s.h, s.scale)).collect::<Vec<_>>().join(", "));
                    screens::settle(before, now);
                    visual::sync(&app);
                    let u = u.borrow().clone();
                    if let Some(u) = u {
                        u.on_screens();
                    }
                });
                // and what changed while we were not running (a dock unplugged while logged out),
                // once the desktop has started
                glib::timeout_add_local_once(std::time::Duration::from_secs(6), || {
                    screens::settle(screens::list(), screens::list());
                    std::thread::spawn(|| {
                        if let Err(e) = layouts::retire() {
                            eprintln!("andalus-desktop: an old widget could not be taken off: {e}");
                        }
                    });
                });
            }
            // stay resident after the window hides: the next shortcut press opens instantly
            std::mem::forget(app.hold());
            auto::start(app, args.iter().any(|a| a == "--daemon"));
            crate::visual::watch(app);
            crate::editmode::serve(app);
            // the global shortcuts can be left broken by an update on a running session: mend them
            if std::env::var_os("ANDALUS_NO_SHORTCUT_REPAIR").is_none() {
                std::thread::spawn(crate::shortcuts::doctor);
            }
            restart_when_updated(u2.clone());
        }
        if args.iter().any(|a| a == "--daemon") {
            return glib::ExitCode::SUCCESS; // autostart: wait in the background, show nothing
        }
        if args.first().is_some_and(|a| a == "widgets") {
            let open = u2.borrow().clone().filter(|u| u.is_open());
            match open {
                Some(u) => u.arrange(),
                None if crate::noctalia::available() => arrange::toggle(app, None, None),
                None => {}
            }
            return glib::ExitCode::SUCCESS;
        }
        // (the picker does not open under the arranging screen)
        if arrange::is_open() {
            arrange::toggle(app, None, None);
            return glib::ExitCode::SUCCESS;
        }
        let existing = u2.borrow().clone();
        let ui = existing.unwrap_or_else(|| {
            let u = Ui::build(app, true);
            *u2.borrow_mut() = Some(u.clone());
            u
        });
        if std::env::var_os("ANDALUS_DEBUG").is_some() {
            eprintln!(
                "andalus-desktop: request {:?} visible={} mapped={} fading={} growing={} mode={:?}",
                args,
                ui.window.is_visible(),
                ui.window.is_mapped(),
                ui.fading.get(),
                ui.growing.get(),
                *ui.mode.borrow()
            );
        }
        // `andalus-desktop trace`: open, record, close; the caller waits until `cl` is dropped
        if let Some(i) = args.iter().position(|a| a == "--trace") {
            let secs = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(20);
            let Some(out) = args.get(i + 2) else { return glib::ExitCode::FAILURE };
            if !ui.is_open() {
                if ui.window.is_visible() {
                    ui.hide();
                }
                ui.show(Mode::Wallpapers);
            }
            let (u, app, cl) = (ui.clone(), app.clone(), cl.clone());
            crate::trace::record(&ui.window, secs, PathBuf::from(out), move || {
                if u.is_open() {
                    u.hide();
                }
                if !cl.is_remote() {
                    app.quit(); // no resident instance was running: this one was only for the report
                }
                drop(cl);
            });
            return glib::ExitCode::SUCCESS;
        }
        // a shortcut can arrive twice (KDE runs the launcher, and a key repeat): one open only
        let now = std::time::Instant::now();
        let twice = ui.last_request.get().is_some_and(|(m, t)| m == mode && now.duration_since(t).as_millis() < 400);
        ui.last_request.set(Some((mode, now)));
        if twice {
            if std::env::var_os("ANDALUS_DEBUG").is_some() {
                eprintln!("andalus-desktop: same request again within 400 ms: ignored");
            }
            return glib::ExitCode::SUCCESS;
        }
        // same shortcut again while open on the same tab closes it (toggle)
        if args.iter().any(|a| a == "--settings") {
            if !ui.is_open() {
                if ui.window.is_visible() {
                    ui.hide();
                }
                ui.show(mode);
            }
            ui.settings_btn.popup();
        } else if ui.is_open() && *ui.mode.borrow() == mode {
            ui.hide();
        } else if ui.is_open() {
            ui.mode_button(mode).set_active(true);
        } else {
            if ui.window.is_visible() {
                ui.hide(); // still fading out from the last apply: reset, then open fresh
            }
            ui.show(mode);
        }
        if std::env::var_os("ANDALUS_DEBUG").is_some() {
            eprintln!("andalus-desktop: now visible={} mode={:?}", ui.window.is_visible(), *ui.mode.borrow());
        }
        glib::ExitCode::SUCCESS
    });
    app.run_with_args(&argv)
}

/// The resident instance outlives package updates: once its program file was replaced (an
/// update of andalus-studio), start the new one in its place while the picker is closed, so
/// fixes arrive without logging out. (Same process id: the systemd unit keeps tracking it.)
fn restart_when_updated(ui: Rc<RefCell<Option<Rc<Ui>>>>) {
    let Ok(exe) = std::fs::read_link("/proc/self/exe") else { return };
    // the binary is watched (an update replaces it); checked every 20 s only without file
    // monitoring, and while the picker or a transition is in use
    let check: Rc<dyn Fn() -> glib::ControlFlow> = Rc::new(move || {
        let replaced = std::fs::read_link("/proc/self/exe").map(|p| p.to_string_lossy().ends_with(" (deleted)")).unwrap_or(false);
        if !replaced || !exe.exists() {
            return glib::ControlFlow::Continue;
        }
        if ui.borrow().as_ref().is_some_and(|u| u.window.is_visible()) || crate::transition::busy() {
            return glib::ControlFlow::Continue; // not while in use: try again in 20 s
        }
        eprintln!("andalus-desktop: updated on disk; restarting the resident instance");
        // (what we started would live on, unknown to the new one)
        crate::sound::stop();
        crate::audio::stop();
        // exec replaces the process: its windows and its bus name go with it
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(&exe).arg("--daemon").exec();
        eprintln!("andalus-desktop: restart failed: {err}");
        glib::ControlFlow::Break
    });
    let poll = {
        let check = check.clone();
        move || {
            let check = check.clone();
            glib::timeout_add_seconds_local(20, move || check())
        }
    };
    let watched = std::fs::read_link("/proc/self/exe").ok().and_then(|p| gio::File::for_path(p).monitor_file(gio::FileMonitorFlags::NONE, None::<&gio::Cancellable>).ok());
    let Some(mon) = watched else {
        poll();
        return;
    };
    // an update writes the new binary in several steps: look 3 s after the last event
    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let polling = Rc::new(std::cell::Cell::new(false));
    mon.connect_changed(move |_, _, _, _| {
        if polling.get() {
            return;
        }
        if let Some(id) = pending.borrow_mut().take() {
            id.remove();
        }
        let (check, pending2, polling, poll) = (check.clone(), pending.clone(), polling.clone(), poll.clone());
        let id = glib::timeout_add_seconds_local_once(3, move || {
            pending2.borrow_mut().take();
            if check() == glib::ControlFlow::Continue && std::fs::read_link("/proc/self/exe").is_ok_and(|p| p.to_string_lossy().ends_with(" (deleted)")) {
                // replaced but in use: the 20 s checks take over
                polling.set(true);
                poll();
            }
        });
        *pending.borrow_mut() = Some(id);
    });
    std::mem::forget(mon);
}

/// (not in --help) The picker drawn at `w`×`h` into a PNG, for checking its layout at different
/// screen sizes: a plain window instead of the layer-shell overlay, so it also runs on a headless
/// display (`GDK_BACKEND=broadway`), never over the desktop. Captured once the library is indexed.
pub fn render_ui(mode: Mode, w: i32, h: i32, out: PathBuf) -> Result<(), String> {
    let app = gtk::Application::builder().application_id("org.andalus.Desktop.Render").flags(gio::ApplicationFlags::NON_UNIQUE).build();
    crate::ember::watch(&app);
    let result: Rc<RefCell<Result<(), String>>> = Rc::new(RefCell::new(Err("not rendered".into())));
    let r2 = result.clone();
    app.connect_activate(move |app| {
        let ui = Ui::build(app, false);
        ui.window.set_decorated(false);
        ui.window.set_default_size(w, h);
        ui.window.set_resizable(false);
        ui.show(mode);
        // every tab, as with Noctalia running (the widest toolbar), unless ANDALUS_RENDER_TABS=0
        if std::env::var("ANDALUS_RENDER_TABS").as_deref() != Ok("0") {
            ui.mode_lay.set_visible(true);
            ui.mode_bars.set_visible(true);
            ui.widgets_btn.set_visible(true);
        }
        // ANDALUS_RENDER_MOVE=n: browse n cards on (the live preview behind follows)
        if let Some(n) = std::env::var("ANDALUS_RENDER_MOVE").ok().and_then(|v| v.parse::<i64>().ok()) {
            let u = ui.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                u.carousel.move_by(n);
                u.update_caption();
            });
        }
        // ANDALUS_RENDER_PANEL=taskbar: the settings popover's Taskbar page, drawn as a card
        // (a popover is a surface of its own, outside this capture)
        if std::env::var("ANDALUS_RENDER_PANEL").as_deref() == Ok("taskbar") {
            ui.close_card();
            let page = panels::taskbar_page();
            page.add_css_class("andalus-card");
            page.set_halign(gtk::Align::Center);
            page.set_valign(gtk::Align::Center);
            page.set_vexpand(true);
            page.set_width_request(560);
            ui.card_layer.append(&page);
            ui.card_layer.set_visible(true);
        }
        // ANDALUS_RENDER_PANEL=general: the settings popover's General page, the same way
        if std::env::var("ANDALUS_RENDER_PANEL").as_deref() == Ok("general") {
            ui.close_card();
            let (b, _, _, _) = settings_button();
            if let Some(body) = b.popover().and_then(|p| {
                let c = p.child();
                p.set_child(None::<&gtk::Widget>);
                c
            }) {
                body.add_css_class("andalus-card");
                body.set_halign(gtk::Align::Center);
                body.set_valign(gtk::Align::Center);
                body.set_vexpand(true);
                body.set_width_request(560);
                ui.card_layer.append(&body);
                ui.card_layer.set_visible(true);
            }
        }
        let (ui, app, out, r3) = (ui.clone(), app.clone(), out.clone(), r2.clone());
        let start = std::time::Instant::now();
        glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
            let t = start.elapsed().as_millis();
            if (*ui.indexing.borrow() > 0 || t < 2500) && t < 30_000 {
                return glib::ControlFlow::Continue;
            }
            if std::env::var_os("ANDALUS_DEBUG").is_some() {
                eprintln!("render-ui: {}x{} mapped={} visible={}", ui.window.width(), ui.window.height(), ui.window.is_mapped(), ui.window.is_visible());
            }
            *r3.borrow_mut() = capture(ui.window.upcast_ref(), &out);
            app.quit();
            glib::ControlFlow::Break
        });
    });
    app.run_with_args(&[std::env::args().next().unwrap_or_default()]);
    let r = result.borrow().clone();
    r
}

/// The window's own drawing (never the screen) to a PNG.
pub fn capture(win: &gtk::Widget, out: &Path) -> Result<(), String> {
    let (w, h) = (win.width(), win.height());
    if w <= 0 || h <= 0 {
        return Err("the window has no size".into());
    }
    let paint = gtk::WidgetPaintable::new(Some(win));
    let snap = gtk::Snapshot::new();
    paint.snapshot(&snap, w as f64, h as f64);
    let node = snap.to_node().ok_or("nothing was drawn")?;
    let r = gtk::gsk::CairoRenderer::new();
    r.realize_for_display(&win.display()).map_err(|e| e.to_string())?;
    let tex = r.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, w as f32, h as f32)));
    r.unrealize();
    tex.save_to_png(out).map_err(|e| e.to_string())
}

/// Run the application with explicit arguments (forwarded to the resident instance if any).
pub fn run_with(args: Vec<String>) -> glib::ExitCode {
    let mut argv = vec![std::env::args().next().unwrap_or_else(|| "andalus-desktop".into())];
    argv.extend(args);
    run_argv(Mode::Wallpapers, argv)
}
