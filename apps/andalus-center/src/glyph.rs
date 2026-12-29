//! The app's own line icons (24 × 24, drawn with the text's colour): the rail, the settings, the
//! parts. Paths in the code instead of symbolic SVG files, because icon loaders differ in how they
//! recolour strokes.
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, graphene, gsk};
use std::cell::{Cell, RefCell};

/// Is there an icon of this name?
#[cfg(test)]
pub fn has(name: &str) -> bool {
    PATHS.iter().any(|(n, _)| *n == name)
}

const PATHS: &[(&str, &str)] = &[
    ("apps", "M5.6 4h3.3a1.6 1.6 0 0 1 1.6 1.6v3.3a1.6 1.6 0 0 1 -1.6 1.6h-3.3a1.6 1.6 0 0 1 -1.6 -1.6v-3.3a1.6 1.6 0 0 1 1.6 -1.6zM15.1 4h3.3a1.6 1.6 0 0 1 1.6 1.6v3.3a1.6 1.6 0 0 1 -1.6 1.6h-3.3a1.6 1.6 0 0 1 -1.6 -1.6v-3.3a1.6 1.6 0 0 1 1.6 -1.6zM5.6 13.5h3.3a1.6 1.6 0 0 1 1.6 1.6v3.3a1.6 1.6 0 0 1 -1.6 1.6h-3.3a1.6 1.6 0 0 1 -1.6 -1.6v-3.3a1.6 1.6 0 0 1 1.6 -1.6zM16.750 13.500v6.500M13.500 16.750h6.500"),
    ("arrow", "M5 12h14M13.500 6.500 19 12l-5.500 5.500"),
    ("bat", "M5 8h12a2 2 0 0 1 2 2v5a2 2 0 0 1 -2 2h-12a2 2 0 0 1 -2 -2v-5a2 2 0 0 1 2 -2zM21.500 11v3M6 11v3M9 11v3M12 11v3"),
    ("broom", "M14 4 11 12M7 12.500l8.500 2.500-1.500 5.500H5z"),
    // My devices
    ("mouse", "M12 3.5a5.5 5.5 0 0 1 5.5 5.5v6a5.5 5.5 0 0 1 -11 0v-6a5.5 5.5 0 0 1 5.5 -5.5zM12 7v3"),
    ("keys", "M4.500 6.500h15a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-15a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2zM6 10h.01M9 10h.01M12 10h.01M15 10h.01M18 10h.01M8 14h8"),
    ("bolt", "M13 3.500 6 13.500h5l-1 7 7.500-10.500h-5.200z"),
    ("both", "M3.500 9.500h9.500a1.500 1.500 0 0 1 1.500 1.500v5a1.500 1.500 0 0 1 -1.500 1.500h-9.500a1.500 1.500 0 0 1 -1.500 -1.500v-5a1.500 1.500 0 0 1 1.500 -1.500zM5 12.500h.01M8.200 12.500h.01M11.500 12.500h.01M19.500 8a2.500 2.500 0 0 1 2.500 2.500v4.500a2.500 2.500 0 0 1 -5 0v-4.500a2.500 2.500 0 0 1 2.500 -2.500zM19.500 10.500v1.500"),
    ("headset", "M4.500 14v-2.500a7.500 7.500 0 0 1 15 0v2.500M4.500 13.500h1.500a1.500 1.500 0 0 1 1.500 1.500v3a1.500 1.500 0 0 1 -3 0zM19.500 13.500h-1.500a1.500 1.500 0 0 0 -1.500 1.500v3a1.500 1.500 0 0 0 3 0z"),
    ("speaker", "M8 3.500h8a2 2 0 0 1 2 2v13a2 2 0 0 1 -2 2h-8a2 2 0 0 1 -2 -2v-13a2 2 0 0 1 2 -2zM9 14.500a3 3 0 1 0 6 0a3 3 0 1 0 -6 0zM12 7.500h.01"),
    // Sound
    ("sound", "M4.500 9.500h3.500l5 -4.200v13.400l-5 -4.200h-3.500zM16 9.300a4 4 0 0 1 0 5.400M18.600 6.800a7.500 7.500 0 0 1 0 10.400"),
    ("sound-off", "M4.500 9.500h3.500l5 -4.200v13.400l-5 -4.200h-3.500zM16.500 9.700l4.600 4.600M21.100 9.700l-4.600 4.600"),
    ("mic", "M12 3.500a2.800 2.800 0 0 1 2.800 2.800v5a2.800 2.800 0 0 1 -5.600 0v-5a2.800 2.800 0 0 1 2.800 -2.800zM6 11a6 6 0 0 0 12 0M12 17v3.500M9 20.500h6"),
    ("mic-off", "M9.200 9v2.300a2.800 2.800 0 0 0 4.300 2.360M14.800 10.500v-4.200a2.800 2.800 0 0 0 -5.200 -1.440M6 11a6 6 0 0 0 9.500 4.870M17.600 13.100a6 6 0 0 0 .4 -2.100M12 17v3.500M9 20.500h6M4.500 4l15 16"),
    ("pen", "M13.500 5.500h-8.500a2 2 0 0 0 -2 2v9a2 2 0 0 0 2 2h13a2 2 0 0 0 2 -2v-5M10 14.500l.8 -3 8.200 -8.200 2.200 2.200 -8.200 8.200z"),
    ("touch", "M5.500 5h13a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2h-13a2 2 0 0 1 -2 -2v-10a2 2 0 0 1 2 -2zM3.500 14.500h17M12 14.500v4.500"),
    ("stick", "M8 9.500h8v9a2 2 0 0 1 -2 2h-4a2 2 0 0 1 -2 -2zM9.500 9.500v-5.500h5v5.500M12 13.500v3"),
    ("plus", "M12 5.500v13M5.500 12h13"),
    ("check", "M0 0m5.500 12.500 4.300 4.300 8.700-9.300"),
    ("chev", "m10 7 5 5-5 5"),
    ("chev-back", "M19 12H5M11 6l-6 6 6 6"),
    ("win-close", "M7.5 7.5l9 9M16.5 7.5l-9 9"),
    ("clock", "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0zM12 7v5.200l3.300 2"),
    ("copy", "M10 8.500h8a1.500 1.500 0 0 1 1.500 1.500v8.500a1.500 1.500 0 0 1 -1.500 1.500h-8a1.500 1.500 0 0 1 -1.500 -1.500v-8.500a1.500 1.500 0 0 1 1.500 -1.500zM5.500 15.500A1.500 1.500 0 0 1 4 14V5.500A1.500 1.500 0 0 1 5.500 4H14A1.500 1.500 0 0 1 15.500 5.500"),
    ("info", "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0zM12 11.300v4.700M12 8v.1"),
    ("cpu", "M8.5 6.5h7a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-7a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2zM10 10h4v4h-4zM9 3.500v3M15 3.500v3M9 17.500v3M15 17.500v3M3.500 9h3M3.500 15h3M17.500 9h3M17.500 15h3"),
    ("dev", "M5 5h9a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1 -1.5 1.5h-9a1.5 1.5 0 0 1 -1.5 -1.5v-6a1.5 1.5 0 0 1 1.5 -1.5zM7 18h5M9.500 14v4M18.8 9h1.4a1.3 1.3 0 0 1 1.3 1.3v7.4a1.3 1.3 0 0 1 -1.3 1.3h-1.4a1.3 1.3 0 0 1 -1.3 -1.3v-7.4a1.3 1.3 0 0 1 1.3 -1.3z"),
    ("ext", "M13 5h6v6M19 5l-8 8M17 14v4a1.500 1.500 0 0 1-1.500 1.500h-9A1.500 1.500 0 0 1 5 18V9a1.500 1.500 0 0 1 1.500-1.500h4"),
    ("fan", "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0zM10.3 12a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0 -3.4 0zM12 10.300c-.5-2.500.5-4.500 2.600-5M13.500 12.900c2.400.9 3.600 2.700 3 4.800M10.500 12.900c-1.900 1.600-4.100 1.700-5.600.1"),
    ("find", "M5 11a6 6 0 1 0 12 0a6 6 0 1 0 -12 0zM0 0m15.500 15.500 4 4"),
    ("game", "M7.500 7.500h9a4.500 4.500 0 0 1 4.400 5.400l-.6 3a2.200 2.200 0 0 1-3.900.9L14.800 15H9.200l-1.600 1.800a2.200 2.200 0 0 1-3.900-.9l-.6-3a4.500 4.500 0 0 1 4.400-5.400zM8 10v3M6.500 11.500h3M15.3 11.5a0.7 0.7 0 1 0 1.4 0a0.7 0.7 0 1 0 -1.4 0z"),
    ("gear", "M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0zM12 3.500v2.200M12 18.300v2.200M3.500 12h2.200M18.300 12h2.200M6 6l1.500 1.500M16.500 16.500 18 18M18 6l-1.500 1.500M7.500 16.500 6 18M5.7 12a6.3 6.3 0 1 0 12.6 0a6.3 6.3 0 1 0 -12.6 0z"),
    ("globe", "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0zM3.500 12h17M12 3.500c5 5 5 12 0 17-5-5-5-12 0-17z"),
    ("gpu", "M5 7h14a2 2 0 0 1 2 2v6a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-6a2 2 0 0 1 2 -2zM5.9 12a2.6 2.6 0 1 0 5.2 0a2.6 2.6 0 1 0 -5.2 0zM12.9 12a2.6 2.6 0 1 0 5.2 0a2.6 2.6 0 1 0 -5.2 0zM5 17v2.500M9 17v2.500"),
    ("help", "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0 -17 0zM9.800 9.700a2.300 2.300 0 1 1 3.300 2.100c-.8.4-1.100.9-1.100 1.700M12 16.300v.1"),
    ("home", "M4 11 12 4l8 7v8.5a.5.5 0 0 1-.5.5H15v-6H9v6H4.500a.5.5 0 0 1-.5-.5z"),
    ("lock", "M12 3.800 5 6.500V12c0 4.200 3 7 7 8.500 4-1.500 7-4.300 7-8.500V6.500z"),
    ("log", "M5 5v5h5M5.500 10a7.500 7.500 0 1 1-1 4M12 8.500V13l3 1.800"),
    ("look", "M5.5 4.5h13a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-13a2 2 0 0 1 -2 -2v-8a2 2 0 0 1 2 -2zM9 20h6M12 16.500V20M3.500 13l4.500-4 4 3.500 3-2.500 5.500 4"),
    ("down", "M12 4v11M7.500 10.800L12 15.300l4.500-4.500M5 19.500h14"),
    ("moon", "M18.500 14.500A7.500 7.500 0 0 1 9.500 5.500a7.500 7.500 0 1 0 9 9z"),
    ("more", "M4.3 12a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0 -2.4 0zM10.8 12a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0 -2.4 0zM17.3 12a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0 -2.4 0z"),
    ("net", "M3.500 9.500a12.500 12.500 0 0 1 17 0M6.500 13a8.200 8.200 0 0 1 11 0M9.500 16.300a4 4 0 0 1 5 0M11.4 19.3a0.6 0.6 0 1 0 1.2 0a0.6 0.6 0 1 0 -1.2 0z"),
    ("page", "M7 3.500h7l4 4v13h-11zM14 3.500v4h4M9.500 12h6M9.500 15.500h6"),
    ("perf", "M4.500 17a8.500 8.500 0 1 1 15 0M0 0m12 13 3.800-4.600M10.7 13.5a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0 -2.6 0z"),
    ("phone", "M8.600 3h6.800a1.600 1.600 0 0 1 1.600 1.600v14.800a1.600 1.600 0 0 1 -1.600 1.600h-6.800a1.600 1.600 0 0 1 -1.600 -1.600v-14.800a1.600 1.600 0 0 1 1.600 -1.600zM10.800 18h2.400"),
    ("print", "M7 9V4.500h10V9M7 17H5.500A1.500 1.500 0 0 1 4 15.500v-5A1.500 1.500 0 0 1 5.500 9h13a1.500 1.500 0 0 1 1.500 1.500v5a1.500 1.500 0 0 1-1.500 1.500H17M7 14h10v5.500H7z"),
    ("prof", "M12 4 4 8l8 4 8-4zM4.500 12 12 15.800 19.500 12M4.500 16 12 19.800 19.500 16"),
    ("ram", "M3.500 8h17v7h-17zM6 15v2.500M10 15v2.500M14 15v2.500M18 15v2.500M7 10.500v2M11 10.500v2M15 10.500v2"),
    ("shape", "M5.6 5h12.8a1.6 1.6 0 0 1 1.6 1.6v7.3a1.6 1.6 0 0 1 -1.6 1.6h-12.8a1.6 1.6 0 0 1 -1.6 -1.6v-7.3a1.6 1.6 0 0 1 1.6 -1.6zM2.500 18.500h19"),
    ("shield", "M12 3.800 5 6.500V12c0 4.200 3 7 7 8.500 4-1.500 7-4.300 7-8.500V6.500z"),
    ("snap", "M4 8a2 2 0 0 1 2-2h2l1.500-2h5L16 6h2a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zM8.8 12.5a3.2 3.2 0 1 0 6.4 0a3.2 3.2 0 1 0 -6.4 0z"),
    ("ssd", "M6.5 5h11a2.5 2.5 0 0 1 2.5 2.5v9a2.5 2.5 0 0 1 -2.5 2.5h-11a2.5 2.5 0 0 1 -2.5 -2.5v-9a2.5 2.5 0 0 1 2.5 -2.5zM4 14h16M15.9 16.5a0.6 0.6 0 1 0 1.2 0a0.6 0.6 0 1 0 -1.2 0z"),
    ("sun", "M8.4 12a3.6 3.6 0 1 0 7.2 0a3.6 3.6 0 1 0 -7.2 0zM12 4v1.800M12 18.200V20M4 12h1.800M18.200 12H20M6.500 6.500l1.200 1.200M16.300 16.300l1.200 1.200M17.500 6.500l-1.200 1.200M7.700 16.300l-1.200 1.200"),
    ("tool", "M14.500 6.500a4 4 0 0 1 5-1L17 8l1 2 2.500-.5a4 4 0 0 1-5.500 4L8.500 20 5 16.500 11 10a4 4 0 0 1 3.500-3.500z"),
    ("tune", "M4 7h8.500M17.500 7H20M4 12h2.500M11.500 12H20M4 17h9.500M18.500 17H20M12.7 7a2.3 2.3 0 1 0 4.6 0a2.3 2.3 0 1 0 -4.6 0zM6.7 12a2.3 2.3 0 1 0 4.6 0a2.3 2.3 0 1 0 -4.6 0zM13.7 17a2.3 2.3 0 1 0 4.6 0a2.3 2.3 0 1 0 -4.6 0z"),
    ("up", "M12 19V5M6.500 10.500 12 5l5.500 5.500"),
    ("undo", "M8 5 4.500 8.500 8 12M4.500 8.500H14a5 5 0 0 1 0 10H9"),
    ("window", "M5.500 5h13a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2zM3.500 9.500h17M6.500 7.300h.1M9 7.300h.1"),
    ("warn", "M12 4.500 20.500 19h-17zM12 10v4.500M12 16.800v.1"),
];

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Glyph {
        pub path: RefCell<Option<gsk::Path>>,
        pub size: Cell<i32>,
        /// the same size at every scale (the window's buttons)
        pub fixed: Cell<bool>,
        /// mirrored in right-to-left windows (arrows)
        pub mirror: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Glyph {
        const NAME: &'static str = "AndalusGlyph";
        type Type = super::Glyph;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("glyph");
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Glyph {}

    impl Glyph {
        fn side(&self) -> i32 {
            if self.fixed.get() { self.size.get() } else { crate::theme::px(self.size.get()) }
        }
    }

    impl WidgetImpl for Glyph {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let v = self.side();
            (v, v, -1, -1)
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let w = self.obj();
            let path = self.path.borrow();
            let Some(p) = path.as_ref() else { return };
            let k = self.side() as f32 / 24.0;
            sn.save();
            sn.translate(&graphene::Point::new((w.width() as f32 - 24.0 * k) / 2.0, (w.height() as f32 - 24.0 * k) / 2.0));
            sn.scale(k, k);
            if self.mirror.get() && w.direction() == gtk::TextDirection::Rtl {
                sn.translate(&graphene::Point::new(24.0, 0.0));
                sn.scale(-1.0, 1.0);
            }
            let st = gsk::Stroke::new(if self.fixed.get() { 1.25 } else { 1.65 });
            st.set_line_cap(gsk::LineCap::Round);
            st.set_line_join(gsk::LineJoin::Round);
            sn.append_stroke(p, &st, &w.color());
            sn.restore();
        }
    }
}

glib::wrapper! {
    pub struct Glyph(ObjectSubclass<imp::Glyph>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Glyph {
    /// One that does not follow the app's scale.
    pub fn fixed(name: &str, size: i32) -> Glyph {
        let g = Glyph::new(name, size);
        g.imp().fixed.set(true);
        g
    }

    /// The icon `name` at `size` pixels (at scale 1); an unknown name draws nothing.
    pub fn new(name: &str, size: i32) -> Glyph {
        let g: Glyph = glib::Object::new();
        let d = PATHS.iter().find(|(n, _)| *n == name).map(|(_, d)| *d);
        debug_assert!(d.is_some(), "no icon '{name}'");
        g.imp().path.replace(d.and_then(|d| gsk::Path::parse(d).ok()));
        g.imp().size.set(size);
        g.imp().mirror.set(matches!(name, "arrow" | "chev" | "chev-back" | "sound" | "sound-off"));
        g.set_valign(gtk::Align::Center);
        g.set_halign(gtk::Align::Center);
        g
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_icon_parses() {
        for (n, d) in super::PATHS {
            assert!(gtk::gsk::Path::parse(d).is_ok(), "{n}");
        }
    }
}
