//! Andalus Center can be lit by embers (its Settings, "Ember": black, with red for what is active). Our
//! windows follow it then: the picker, its cards, "Arrange" and the menu of an app. In every other case
//! they stay as they are: the colours of the desktop. What stands on the desktop itself (widgets,
//! layouts) never changes with it. The colours are those of Center's theme.rs (`EMBER`).
use gtk::gdk;
use std::cell::RefCell;

const CSS: &str = r#"
@define-color window_bg_color #131316;
@define-color window_fg_color #f4f2f1;
@define-color view_bg_color #0a0a0c;
@define-color view_fg_color #f4f2f1;
@define-color popover_bg_color #1d1d21;
@define-color popover_fg_color #f4f2f1;
@define-color card_bg_color #1b1b1e;
@define-color card_fg_color #f4f2f1;
@define-color dialog_bg_color #1d1d21;
@define-color dialog_fg_color #f4f2f1;
@define-color accent_color #ff5a52;
@define-color accent_bg_color #d8222a;
@define-color accent_fg_color #ffffff;

/* sharper corners and thin lines, as in Center */
.andalus-bar, .andalus-card, .arrange-panel, .app-menu { border-radius: 10px; border-color: alpha(white, 0.14); }
.andalus-screens { border-radius: 8px; border-color: alpha(white, 0.14); }
.andalus-bar button, .andalus-bar entry, .andalus-screens button.all, .andalus-empty button, .app-menu button.act, .app-menu .letter,
.arrange-panel button.wide, .arrange-panel menubutton.copy > button, .arrange-panel .foot button, .arrange-panel button.page, .arrange-panel button.flat,
.arrange-panel button.choice, .arrange-panel button.tile, .arrange-panel entry, .arrange-panel textview, .arrange-panel calendar, .arrange-panel .quote,
.arrange-panel .sight { border-radius: 6px; }
.arrange-panel button.page .small, .andalus-bar .swatch { border-radius: 4px; }
.andalus-bar button:checked, .andalus-screens button.all:checked, .arrange-panel button.choice:checked { background-color: #d8222a; color: white; }

.andalus-card { background-color: rgba(19, 19, 22, 0.98); color: #f4f2f1; }
.andalus-card label { color: #f4f2f1; }
.andalus-card .card-head { color: #a5a1a2; }
.andalus-card .card-note, .andalus-card .tb-note { color: #c2bebe; }
.andalus-card .card-warn { border-radius: 6px; }
.andalus-card .key, .andalus-tb .key { border-radius: 4px; }
.andalus-card button.suggested-action { border-radius: 6px; background: #d8222a; color: white; }
.andalus-card button.suggested-action label { color: white; }

.arrange-panel button.page .small, .arrange-panel .sight { background-color: #222226; }
/* taking away is not active: a light plate with dark letters, as in Center */
.arrange-panel button.destructive-action { background-color: #ffc9bf; color: #0a0a0c; }
.arrange-panel button.destructive-action label { color: #0a0a0c; }
.arrange-panel button:focus-visible, .arrange-panel button.tile:focus-visible, .app-menu button:focus-visible { outline: 2px solid #f4f2f1; outline-offset: 1px; }
"#;

/// Whether Center is lit by embers (its settings, as it writes them).
fn wanted(settings: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(settings).is_ok_and(|v| v["appearance"] == "ember")
}

thread_local! {
    static ON: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

/// Take the look Center has now: called whenever one of our windows opens (one small file is read).
pub fn follow() {
    let Some(d) = gdk::Display::default() else { return };
    let want = std::fs::read(crate::paths::center_settings()).is_ok_and(|b| wanted(&b));
    ON.with_borrow_mut(|on| match (want, on.is_some()) {
        (true, false) => {
            let p = gtk::CssProvider::new();
            p.load_from_string(CSS);
            // above the desktop's own colours (gtk.css of the person, with those of Noctalia)
            gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 10);
            *on = Some(p);
        }
        (false, true) => {
            if let Some(p) = on.take() {
                gtk::style_context_remove_provider_for_display(&d, &p);
            }
        }
        _ => {}
    });
}

/// Every window of `app` that comes asks again. (The picker is only hidden and shown: it asks itself.)
pub fn watch(app: &gtk::Application) {
    use gtk::prelude::*;
    app.connect_window_added(|_, _| follow());
}

/// The colour of what is chosen, while we follow.
pub fn accent() -> Option<gdk::RGBA> {
    ON.with_borrow(Option::is_some).then(|| gdk::RGBA::parse("#ff5a52").ok()).flatten()
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_embers_are_followed() {
        assert!(super::wanted(br#"{"language":"ar","appearance":"ember"}"#));
        for s in [&br#"{"appearance":"dark"}"#[..], b"{}", b"", br#"{"appearance":1}"#] {
            assert!(!super::wanted(s));
        }
    }
}
