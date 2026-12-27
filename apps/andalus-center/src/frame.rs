//! The window's title bar belongs to the system: where the desktop draws title bars (KDE), it draws
//! this one like every other, with its own buttons, theme and order; elsewhere (GNOME) GTK's plain
//! header bar follows the desktop's button layout. The app draws no window buttons.
//!
//! libadwaita's windows always draw their own, so the window is GTK's. Dialogs inside a window need
//! libadwaita's place for them, which its own windows have; it is put into this one. (Should a later
//! libadwaita not have it under this name, dialogs open as windows of their own.)
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;

/// The window's content, with room for dialogs over it: what dialogs are presented on.
pub fn host(win: &gtk::ApplicationWindow) -> gtk::Widget {
    // (its type is there once a window of libadwaita was made)
    adw::Window::new().destroy();
    let h = glib::Type::from_name("AdwDialogHost").filter(|t| t.is_a(gtk::Widget::static_type())).map(|t| glib::Object::with_type(t).downcast::<gtk::Widget>());
    let h = match h {
        Some(Ok(h)) if h.has_property_with_type("child", gtk::Widget::static_type()) => h,
        _ => adw::Bin::new().upcast(),
    };
    win.set_child(Some(&h));
    h
}

/// `f` for each dialog that opens over the window.
pub fn each_dialog(host: &gtk::Widget, f: impl Fn(&adw::Dialog) + 'static) {
    const NOW: &str = "visible-dialog";
    if host.has_property(NOW) {
        host.connect_notify_local(Some(NOW), move |h, _| {
            if let Some(d) = h.property_value(NOW).get::<Option<adw::Dialog>>().ok().flatten() {
                f(&d);
            }
        });
    }
}

pub fn set_content(host: &gtk::Widget, child: &impl IsA<gtk::Widget>) {
    host.set_property("child", child.as_ref());
}

pub fn content(host: &gtk::Widget) -> Option<gtk::Widget> {
    host.property("child")
}

/// GTK turns the desktop's order of buttons round in Arabic; the desktop's own windows do not.
/// Turned round once more, they are where they are in every other window. Only this process.
pub fn follow_buttons() {
    let Some(s) = gtk::Settings::default() else { return };
    let rtl = gtk::Widget::default_direction() == gtk::TextDirection::Rtl;
    SYSTEM.with(|c| {
        let now = s.gtk_decoration_layout().map(|g| g.to_string()).unwrap_or_default();
        let mut c = c.borrow_mut();
        // (not what was set here)
        if c.as_ref().is_none_or(|(_, set)| *set != now) {
            *c = Some((now.clone(), now.clone()));
        }
        let Some((own, set)) = c.as_mut() else { return };
        let want = if rtl { turned(own) } else { own.clone() };
        *set = want.clone();
        if now != want {
            s.set_gtk_decoration_layout(Some(&want));
        }
    });
}

thread_local! {
    /// the desktop's layout, and what was made of it
    static SYSTEM: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

/// Follow the desktop when it changes the order while the app is open.
pub fn watch_buttons(s: &gtk::Settings) {
    s.connect_gtk_decoration_layout_notify(|_| {
        // (this very call set it: nothing to do)
        if SYSTEM.with(|c| c.try_borrow_mut().is_ok()) {
            follow_buttons();
        }
    });
}

/// "a,b:c" seen in a mirror: "c:b,a".
fn turned(layout: &str) -> String {
    let half = |s: &str| s.split(',').rev().map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(",");
    let (l, r) = layout.split_once(':').unwrap_or((layout, ""));
    format!("{}:{}", half(r), half(l))
}

#[cfg(test)]
mod tests {
    use super::turned;

    #[test]
    fn the_buttons_stay_where_the_desktop_has_them() {
        for (a, b) in [("icon:minimize,maximize,close", "close,maximize,minimize:icon"), ("close,minimize,maximize:", ":maximize,minimize,close"), ("appmenu:close", "close:appmenu"), (":", ":")] {
            assert_eq!(turned(a), b);
            assert_eq!(turned(b), a);
        }
    }
}
