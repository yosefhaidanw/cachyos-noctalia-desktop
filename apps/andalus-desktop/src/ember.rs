//! Andalus Center has two black looks (its Settings: "Ember", with red for what is active, and "Peridot",
//! with green). Our windows follow them: the picker, its cards, "Arrange" and the menu of an app. In every other case
//! they stay as they are: the colours of the desktop. What stands on the desktop itself (widgets,
//! layouts) never changes with it. The colours are those of Center's theme.rs (`EMBER`, `PERIDOT`).
use gtk::gdk;
use std::cell::RefCell;

/// The colours of one black look.
struct Black {
    /// its name in Center's settings
    name: &'static str,
    floor: &'static str,
    room: &'static str,
    card: &'static str,
    pop: &'static str,
    ledge: &'static str,
    ink: &'static str,
    ink2: &'static str,
    ink3: &'static str,
    act: &'static str,
    /// the field of what is active, and the letters on it
    fill: &'static str,
    on: &'static str,
    wrong: &'static str,
}

const LOOKS: [Black; 2] = [
    Black { name: "ember", floor: "#0a0a0c", room: "#131316", card: "#1b1b1e", pop: "#1d1d21", ledge: "#222226", ink: "#f4f2f1", ink2: "#c2bebe", ink3: "#a5a1a2", act: "#ff5a52", fill: "#d8222a", on: "#ffffff", wrong: "#ffc9bf" },
    Black { name: "peridot", floor: "#090a09", room: "#121411", card: "#1a1c19", pop: "#1d201c", ledge: "#20231f", ink: "#f2f4ef", ink2: "#bfc4ba", ink3: "#a2a89c", act: "#76b900", fill: "#76b900", on: "#0b0f04", wrong: "#ff9d94" },
];

/// Said twice: GTK's own widgets and our CSS read the old names, libadwaita's sheets (and Noctalia's
/// file for the desktop) the variables. With only the first, letters kept the colour of a light desktop.
const CSS: &str = r#"
@define-color window_bg_color {ROOM};
@define-color window_fg_color {INK};
@define-color view_bg_color {FLOOR};
@define-color view_fg_color {INK};
@define-color headerbar_bg_color {ROOM};
@define-color headerbar_fg_color {INK};
@define-color popover_bg_color {POP};
@define-color popover_fg_color {INK};
@define-color card_bg_color {CARD};
@define-color card_fg_color {INK};
@define-color dialog_bg_color {POP};
@define-color dialog_fg_color {INK};
@define-color sidebar_bg_color {ROOM};
@define-color sidebar_fg_color {INK};
@define-color accent_color {ACT};
@define-color accent_bg_color {FILL};
@define-color accent_fg_color {ON};
:root {
  --window-bg-color: {ROOM}; --window-fg-color: {INK};
  --view-bg-color: {FLOOR}; --view-fg-color: {INK};
  --headerbar-bg-color: {ROOM}; --headerbar-fg-color: {INK};
  --popover-bg-color: {POP}; --popover-fg-color: {INK};
  --card-bg-color: {CARD}; --card-fg-color: {INK};
  --dialog-bg-color: {POP}; --dialog-fg-color: {INK};
  --sidebar-bg-color: {ROOM}; --sidebar-fg-color: {INK};
  --accent-color: {ACT}; --accent-bg-color: {FILL}; --accent-fg-color: {ON};
}

/* letters said outright: a theme may colour each of these by itself, and it is made for the desktop's ground */
window.andalus, window.andalus-arrange, window.andalus-app-menu, .andalus-bar, .andalus-screens, .arrange-panel, .app-menu { color: {INK}; }
.andalus-bar button, .andalus-bar button label, .andalus-bar button image, .andalus-bar entry, .andalus-bar entry text, .andalus-bar entry image,
.andalus-bar dropdown > button, .andalus-bar dropdown > button label, .andalus-bar dropdown > button arrow, .andalus-screens button { color: {INK}; caret-color: {INK}; }
.andalus-bar button:checked, .andalus-bar button:checked label, .andalus-bar button:checked image, .andalus-screens button.all:checked, .andalus-screens button.all:checked label,
.andalus-screens button.screen:checked, .andalus-screens.every button.screen { color: {ON}; }
.andalus-bar entry text > placeholder { color: {INK3}; }
.andalus popover > contents, .andalus-bar popover > contents { background-color: {POP}; color: {INK}; border: 1px solid alpha(white, 0.14); }
.andalus-bar popover > arrow { background-color: {POP}; }
.andalus-bar popover contents label, .andalus-bar popover contents row { color: {INK}; }
.andalus-bar popover contents button:checked, .andalus-bar popover contents button:checked label { color: {ON}; }
/* sharper corners and thin lines, as in Center */
.andalus-bar, .andalus-card, .arrange-panel, .app-menu { border-radius: 10px; border-color: alpha(white, 0.14); }
.andalus-screens { border-radius: 8px; border-color: alpha(white, 0.14); }
.andalus-bar button, .andalus-bar entry, .andalus-screens button.all, .andalus-empty button, .app-menu button.act, .app-menu .letter,
.arrange-panel button.wide, .arrange-panel menubutton.copy > button, .arrange-panel .foot button, .arrange-panel button.page, .arrange-panel button.flat,
.arrange-panel button.choice, .arrange-panel button.tile, .arrange-panel entry, .arrange-panel textview, .arrange-panel calendar, .arrange-panel .quote,
.arrange-panel .sight { border-radius: 6px; }
.arrange-panel button.page .small, .andalus-bar .swatch { border-radius: 4px; }
.andalus-bar button:checked, .andalus-screens button.all:checked, .arrange-panel button.choice:checked { background-color: {FILL}; color: {ON}; }

.andalus-card { background-color: alpha({ROOM}, 0.98); color: {INK}; }
.andalus-card label { color: {INK}; }
.andalus-card .card-head { color: {INK3}; }
.andalus-card .card-note, .andalus-card .tb-note { color: {INK2}; }
.andalus-card .card-warn { border-radius: 6px; }
.andalus-card .key, .andalus-tb .key { border-radius: 4px; }
.andalus-card button.suggested-action { border-radius: 6px; background: {FILL}; color: {ON}; }
.andalus-card button.suggested-action label { color: {ON}; }

.arrange-panel button.page .small, .arrange-panel .sight { background-color: {LEDGE}; }
/* taking away is not active: a light plate with dark letters, as in Center */
.arrange-panel button.destructive-action { background-color: {WRONG}; color: {FLOOR}; }
.arrange-panel button.destructive-action label { color: {FLOOR}; }
.arrange-panel button:focus-visible, .arrange-panel button.tile:focus-visible, .app-menu button:focus-visible { outline: 2px solid {INK}; outline-offset: 1px; }
"#;

impl Black {
    fn css(&self) -> String {
        [("{FLOOR}", self.floor), ("{ROOM}", self.room), ("{CARD}", self.card), ("{POP}", self.pop), ("{LEDGE}", self.ledge), ("{INK}", self.ink), ("{INK2}", self.ink2), ("{INK3}", self.ink3), ("{ACT}", self.act), ("{FILL}", self.fill), ("{ON}", self.on), ("{WRONG}", self.wrong)]
            .iter()
            .fold(CSS.to_string(), |s, (k, v)| s.replace(k, v))
    }
}

/// The black look Center has, if it has one (its settings, as it writes them).
fn wanted(settings: &[u8]) -> Option<&'static Black> {
    let v = serde_json::from_slice::<serde_json::Value>(settings).ok()?;
    LOOKS.iter().find(|l| v["appearance"] == l.name)
}

type Stamp = Option<(std::time::SystemTime, u64)>;

thread_local! {
    static ON: RefCell<Option<(&'static str, gtk::CssProvider)>> = const { RefCell::new(None) };
    /// the desktop's own colours: the file as GTK read it when we began, and what was read since
    static DESK: RefCell<Option<(Stamp, Option<gtk::CssProvider>)>> = const { RefCell::new(None) };
}

/// Take the look Center has now: called whenever one of our windows opens (one small file is read).
pub fn follow() {
    let Some(d) = gdk::Display::default() else { return };
    desk(&d);
    let want = std::fs::read(crate::paths::center_settings()).ok().and_then(|b| wanted(&b));
    ON.with_borrow_mut(|on| {
        if on.as_ref().map(|o| o.0) == want.map(|w| w.name) {
            return;
        }
        if let Some((_, p)) = on.take() {
            gtk::style_context_remove_provider_for_display(&d, &p);
        }
        if let Some(w) = want {
            let p = gtk::CssProvider::new();
            p.load_from_string(&w.css());
            // above the desktop's own colours (gtk.css of the person, with those of Noctalia)
            gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 10);
            *on = Some((w.name, p));
        }
    });
}

/// GTK reads the desktop's colours once, when a program begins, and we stay: when the desktop went from
/// light to dark since, they are read again.
fn desk(d: &gdk::Display) {
    let file = crate::app::dirs_gtk4().join("noctalia.css");
    let now: Stamp = std::fs::metadata(&file).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    DESK.with_borrow_mut(|had| match had {
        None => *had = Some((now, None)),
        Some((was, p)) if *was != now && now.is_some() => {
            let new = gtk::CssProvider::new();
            new.load_from_path(&file);
            gtk::style_context_add_provider_for_display(d, &new, gtk::STYLE_PROVIDER_PRIORITY_USER + 5);
            if let Some(old) = p.replace(new) {
                gtk::style_context_remove_provider_for_display(d, &old);
            }
            *was = now;
        }
        _ => {}
    });
}

/// Every window of `app` that comes asks again. (The picker is only hidden and shown: it asks itself.)
pub fn watch(app: &gtk::Application) {
    use gtk::prelude::*;
    app.connect_startup(|_| follow());
    app.connect_window_added(|_, _| follow());
}

/// The colour of what is chosen, while we follow.
pub fn accent() -> Option<gdk::RGBA> {
    let on = ON.with_borrow(|o| o.as_ref().map(|o| o.0))?;
    LOOKS.iter().find(|l| l.name == on).and_then(|l| gdk::RGBA::parse(l.act).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_black_looks_are_followed() {
        for n in ["ember", "peridot"] {
            assert_eq!(wanted(format!(r#"{{"language":"ar","appearance":"{n}"}}"#).as_bytes()).map(|l| l.name), Some(n));
        }
        for s in [&br#"{"appearance":"dark"}"#[..], b"{}", b"", br#"{"appearance":1}"#] {
            assert!(wanted(s).is_none());
        }
    }

    #[test]
    fn every_colour_is_said_and_said_both_ways() {
        for l in &LOOKS {
            let css = l.css();
            for k in ["FLOOR", "ROOM", "CARD", "POP", "LEDGE", "INK", "ACT", "FILL", "ON", "WRONG"] {
                assert!(!css.contains(&format!("{{{k}")), "{k} in {}", l.name);
            }
            for n in ["window", "view", "headerbar", "popover", "card", "dialog", "sidebar"] {
                assert!(css.contains(&format!("@define-color {n}_fg_color {};", l.ink)) && css.contains(&format!("--{n}-fg-color: {};", l.ink)), "{n}");
            }
        }
    }
}
