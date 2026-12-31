//! A picture of what a setting gives, at whatever size its card has: the drawings of visual.rs
//! (cairo), the keyboard ones here (a desk with keys on it), or a widget of the look previews.
//! They all lie on the same desk, which has a colour for the day and one for the night.
use crate::theme::rgba;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, pango};
use std::cell::{Cell, RefCell};

/// The colours of the desk, the windows and the keys on it.
pub struct Desk {
    pub desk: &'static str,
    pub hill: &'static str,
    pub win: &'static str,
    pub bar: &'static str,
    pub line: &'static str,
    pub acc: &'static str,
    pub soft: &'static str,
    pub case: &'static str,
    /// signs that lie on the desk itself
    pub on_desk: &'static str,
    pub arrow: &'static str,
    pub key: &'static str,
    pub key_side: &'static str,
    pub key_ink: &'static str,
    pub lit: &'static str,
    pub lit_side: &'static str,
    pub lit_ink: &'static str,
}

const DAY: Desk = Desk {
    desk: "#b9cfcb",
    hill: "#8fb3b0",
    win: "#fffaf1",
    bar: "#e6d8c5",
    line: "#b9a48b",
    acc: "#17707c",
    soft: "#eadcc9",
    case: "#cbb59b",
    on_desk: "#2b1d12",
    arrow: "#17707c",
    key: "#fffaf1",
    key_side: "#b59c80",
    key_ink: "#2b1d12",
    lit: "#17707c",
    lit_side: "#0c434d",
    lit_ink: "#ffffff",
};

const NIGHT: Desk = Desk {
    desk: "#274450",
    hill: "#1d343f",
    win: "#efe2cf",
    bar: "#d4c2a8",
    line: "#a48f74",
    acc: "#17707c",
    soft: "#dccbb3",
    case: "#5d4a36",
    on_desk: "#efe2cf",
    arrow: "#7fd0d3",
    key: "#efe2cf",
    key_side: "#8a7256",
    key_ink: "#2b1d12",
    lit: "#7fd0d3",
    lit_side: "#3b8a90",
    lit_ink: "#08262d",
};

const EMBER: Desk = Desk {
    desk: "#26262a",
    hill: "#19191c",
    win: "#dedada",
    bar: "#bdb9ba",
    line: "#8b888c",
    acc: "#c81e26",
    soft: "#c9c5c6",
    case: "#4e4c51",
    on_desk: "#f4f2f1",
    arrow: "#ff5a52",
    key: "#dedada",
    key_side: "#77757b",
    key_ink: "#131316",
    lit: "#d8222a",
    lit_side: "#7a1218",
    lit_ink: "#ffffff",
};

const PERIDOT: Desk = Desk {
    desk: "#252823",
    hill: "#181a17",
    win: "#dadfd6",
    bar: "#b8beb3",
    line: "#868c80",
    acc: "#4f7d00",
    soft: "#c4cabf",
    case: "#4b5047",
    on_desk: "#f2f4ef",
    arrow: "#76b900",
    key: "#dadfd6",
    key_side: "#74796f",
    key_ink: "#121411",
    lit: "#76b900",
    lit_side: "#3f6400",
    lit_ink: "#0b0f04",
};

/// Dark lines on a window.
const INK: [&str; 4] = ["#2b1d12", "#2b1d12", "#1d1d21", "#1d201c"];

pub fn desk() -> &'static Desk {
    crate::theme::look().of([&DAY, &NIGHT, &EMBER, &PERIDOT])
}

/// Where a drawing of 320 × 180 is painted.
pub struct Scene<'a> {
    pub sn: &'a gtk::Snapshot,
    of: gtk::Widget,
    pub k: &'static Desk,
}

fn pt(x: f64, y: f64) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

fn stroke(width: f64) -> gsk::Stroke {
    let s = gsk::Stroke::new(width as f32);
    s.set_line_cap(gsk::LineCap::Round);
    s.set_line_join(gsk::LineJoin::Round);
    s
}

impl Scene<'_> {
    /// For a drawing of a page's own ([`Pic::free`]).
    pub fn on<'a>(sn: &'a gtk::Snapshot, of: &gtk::Widget) -> Scene<'a> {
        Scene { sn, of: of.clone(), k: desk() }
    }

    pub fn rect(&self, x: f64, y: f64, w: f64, h: f64, r: f64, c: &str) {
        let b = gsk::PathBuilder::new();
        b.add_rounded_rect(&gsk::RoundedRect::from_rect(graphene::Rect::new(x as f32, y as f32, w as f32, h as f32), r as f32));
        self.sn.append_fill(&b.to_path(), gsk::FillRule::Winding, &rgba(c));
    }

    pub fn dot(&self, x: f64, y: f64, r: f64, c: &str) {
        let b = gsk::PathBuilder::new();
        b.add_circle(&pt(x, y), r as f32);
        self.sn.append_fill(&b.to_path(), gsk::FillRule::Winding, &rgba(c));
    }

    pub fn fill(&self, d: &str, c: &str) {
        if let Ok(p) = gsk::Path::parse(d) {
            self.sn.append_fill(&p, gsk::FillRule::Winding, &rgba(c));
        }
    }

    pub fn line(&self, d: &str, width: f64, c: &str) {
        if let Ok(p) = gsk::Path::parse(d) {
            self.sn.append_stroke(&p, &stroke(width), &rgba(c));
        }
    }

    fn layout(&self, t: &str, family: &str, size: f64) -> pango::Layout {
        let l = self.of.create_pango_layout(Some(t));
        let mut f = pango::FontDescription::new();
        f.set_family(family);
        f.set_weight(pango::Weight::Semibold);
        f.set_absolute_size(size * f64::from(pango::SCALE));
        l.set_font_description(Some(&f));
        l
    }

    /// How wide and high a text of [`Scene::text`] is.
    pub fn size_of(&self, t: &str, family: &str, size: f64) -> (f64, f64) {
        let (w, h) = self.layout(t, family, size).pixel_size();
        (f64::from(w), f64::from(h))
    }

    /// Text under a point, in lines no wider than `width`.
    #[allow(clippy::too_many_arguments)]
    pub fn lines(&self, x: f64, top: f64, width: f64, t: &str, family: &str, size: f64, c: &str) {
        let l = self.layout(t, family, size);
        l.set_width((width.ceil() * f64::from(pango::SCALE)) as i32);
        l.set_alignment(pango::Alignment::Center);
        self.sn.save();
        self.sn.translate(&pt(x - width.ceil() / 2.0, top));
        self.sn.append_layout(&l, &rgba(c));
        self.sn.restore();
    }

    /// Text around a middle.
    pub fn text(&self, x: f64, y: f64, t: &str, family: &str, size: f64, c: &str) {
        let l = self.layout(t, family, size);
        let (w, h) = l.pixel_size();
        self.sn.save();
        self.sn.translate(&pt(x - f64::from(w) / 2.0, y - f64::from(h) / 2.0));
        self.sn.append_layout(&l, &rgba(c));
        self.sn.restore();
    }

    pub fn key(&self, x: f64, y: f64, w: f64, h: f64, t: &str, lit: bool) {
        let k = self.k;
        let (top, side, ink) = if lit { (k.lit, k.lit_side, k.lit_ink) } else { (k.key, k.key_side, k.key_ink) };
        self.rect(x, y + 5.0, w, h, 8.0, side);
        self.rect(x, y, w, h, 8.0, top);
        self.rect(x + 4.0, y + 3.0, w - 8.0, h - 9.0, 6.0, if lit { "rgba(255,255,255,.12)" } else { "rgba(255,255,255,.28)" });
        let small = w < 40.0 && t.chars().count() > 2;
        self.text(x + w / 2.0, y + h / 2.0 - 1.0, t, "IBM Plex Sans", if small { 12.5 } else { 15.0 }, ink);
    }

    pub fn plus(&self, x: f64, y: f64) {
        self.line(&format!("M{} {y}h10M{x} {}v10", x - 5.0, y - 5.0), 2.2, self.k.on_desk);
    }

    pub fn window(&self, x: f64, y: f64, w: f64, h: f64, r: f64) {
        self.rect(x + 3.0, y + 5.0, w, h, r, "rgba(20,30,34,.2)");
        self.rect(x, y, w, h, r, self.k.win);
    }
}

/// Win+E, with the window of files it opens.
fn windows_keys(s: &Scene) {
    let k = s.k;
    s.window(126.0, 24.0, 150.0, 100.0, 8.0);
    s.fill("M126 32a8 8 0 0 1 8-8h134a8 8 0 0 1 8 8v10H126Z", k.bar);
    s.dot(266.0, 33.0, 3.0, k.line);
    s.dot(256.0, 33.0, 3.0, k.line);
    for x in [140, 184, 228] {
        s.fill(&format!("M{x} 58h12l4 5h17v20h-33Z"), k.acc);
    }
    s.line("M144 92h24M188 92h24M232 92h24M140 108h60", 4.0, k.line);
    s.key(40.0, 108.0, 58.0, 44.0, "Win", true);
    s.plus(110.0, 130.0);
    s.key(122.0, 108.0, 44.0, 44.0, "E", true);
}

/// A key that fell out of its row goes back to its place.
fn repaired_keys(s: &Scene) {
    let k = s.k;
    s.key(36.0, 72.0, 62.0, 48.0, "Ctrl", false);
    let b = gsk::PathBuilder::new();
    b.add_rounded_rect(&gsk::RoundedRect::from_rect(graphene::Rect::new(112.0, 74.0, 50.0, 48.0), 8.0));
    let dashes = stroke(2.0);
    dashes.set_dash(&[5.0, 5.0]);
    let mut c = rgba(k.on_desk);
    c.set_alpha(0.65);
    s.sn.append_stroke(&b.to_path(), &dashes, &c);
    s.key(176.0, 72.0, 50.0, 48.0, "V", false);
    s.key(240.0, 72.0, 50.0, 48.0, "S", false);
    s.sn.save();
    s.sn.translate(&pt(137.0, 58.0));
    s.sn.rotate(-10.0);
    s.sn.translate(&pt(-137.0, -58.0));
    s.key(112.0, 32.0, 50.0, 48.0, "C", true);
    s.sn.restore();
    s.line("M100 40C84 6 176 -4 184 48", 4.5, k.arrow);
    s.fill("M174 44l10 14 9-15Z", k.arrow);
    s.dot(268.0, 40.0, 15.0, k.acc);
    s.line("M261 40l5 6 10-11", 3.2, "#ffffff");
}

/// Alt+F4 under the menu it opens: sleep, restart, shut down.
fn power_keys(s: &Scene) {
    let k = s.k;
    s.window(88.0, 18.0, 144.0, 88.0, 12.0);
    s.dot(116.0, 54.0, 17.0, k.soft);
    s.line("M121 58a8 8 0 1 1-6-12 7 7 0 0 0 6 12Z", 2.2, crate::theme::look().of(INK));
    s.dot(160.0, 54.0, 17.0, k.soft);
    s.line("M167 50a8 8 0 1 0 1 6M168 44v7h-7", 2.2, crate::theme::look().of(INK));
    s.dot(204.0, 54.0, 17.0, crate::theme::look().of(["#9e3a1c", "#9e3a1c", "#d8222a", "#76b900"]));
    s.line("M199 49a8 8 0 1 0 10 0M204 44v9", 2.4, "#ffffff");
    s.line("M106 86h20M150 86h20M194 86h20", 4.0, k.line);
    s.key(86.0, 122.0, 58.0, 42.0, "Alt", true);
    s.plus(160.0, 143.0);
    s.key(176.0, 122.0, 58.0, 42.0, "F4", true);
}

/// The number pad with its light on, beside the password it types.
fn number_pad(s: &Scene) {
    let k = s.k;
    s.window(30.0, 44.0, 118.0, 76.0, 10.0);
    s.dot(89.0, 68.0, 11.0, k.soft);
    s.rect(46.0, 90.0, 86.0, 18.0, 9.0, k.soft);
    for x in [60.0, 71.0, 82.0] {
        s.dot(x, 99.0, 3.0, k.acc);
    }
    s.rect(172.0, 14.0, 126.0, 154.0, 13.0, k.case);
    let rows = [["Num", "/", "*"], ["7", "8", "9"], ["4", "5", "6"], ["1", "2", "3"]];
    for (r, row) in rows.iter().enumerate() {
        for (c, t) in row.iter().enumerate() {
            let (x, w) = [(181.0, 34.0), (219.0, 32.0), (256.0, 33.0)][c];
            s.key(x, 22.0 + 36.0 * r as f64, w, 28.0, t, (r, c) == (0, 0));
        }
    }
    s.dot(208.0, 26.5, 2.4, crate::theme::look().of(["#b6ffd9", "#b6ffd9", "#ffffff", "#ffffff"]));
}

/// The Win key under the search it opens.
fn search_key(s: &Scene) {
    let k = s.k;
    s.window(60.0, 24.0, 200.0, 84.0, 13.0);
    s.rect(72.0, 35.0, 176.0, 24.0, 12.0, k.soft);
    s.line("M92 46a5 5 0 1 1-10 0a5 5 0 1 1 10 0M91 50l4 4M104 40v13", 2.2, crate::theme::look().of(INK));
    s.rect(74.0, 69.0, 12.0, 12.0, 3.0, k.acc);
    s.rect(74.0, 87.0, 12.0, 12.0, 3.0, k.soft);
    s.line("M94 75h74M94 93h52", 4.0, k.line);
    s.key(131.0, 120.0, 58.0, 42.0, "Win", true);
}

/// The terminal and the two keyboard languages.
fn terminal_and_languages(s: &Scene) {
    s.rect(43.0, 41.0, 140.0, 98.0, 9.0, "rgba(20,30,34,.2)");
    s.rect(40.0, 36.0, 140.0, 98.0, 9.0, "#20242a");
    s.rect(40.0, 36.0, 140.0, 18.0, 9.0, "#2f353d");
    s.line("M58 74l12 11-12 11M80 97h30", 4.0, "#e9edf0");
    s.key(206.0, 34.0, 62.0, 46.0, "EN", false);
    s.key(206.0, 94.0, 62.0, 46.0, "ع", true);
}

fn fonts(s: &Scene) {
    s.window(36.0, 38.0, 118.0, 104.0, 10.0);
    s.text(95.0, 88.0, "Aa", "Inter", 54.0, crate::theme::look().of(INK));
    s.window(166.0, 38.0, 118.0, 104.0, 10.0);
    s.text(225.0, 88.0, "{ }", "JetBrainsMono Nerd Font", 42.0, crate::theme::look().of(INK));
}

fn arabic(s: &Scene) {
    s.window(56.0, 34.0, 208.0, 112.0, 10.0);
    s.text(160.0, 84.0, "أبجد هوز", "Noto Naskh Arabic", 44.0, crate::theme::look().of(INK));
}

/// This PC and a phone beside it.
fn pc_and_phone(s: &Scene) {
    let k = s.k;
    s.rect(33.0, 39.0, 152.0, 96.0, 9.0, "rgba(20,30,34,.2)");
    s.rect(30.0, 34.0, 152.0, 96.0, 9.0, k.case);
    s.rect(37.0, 41.0, 138.0, 82.0, 4.0, k.win);
    s.rect(98.0, 130.0, 16.0, 14.0, 0.0, k.case);
    s.rect(78.0, 143.0, 56.0, 6.0, 3.0, k.case);
    s.rect(233.0, 49.0, 56.0, 104.0, 10.0, "rgba(20,30,34,.2)");
    s.rect(230.0, 44.0, 56.0, 104.0, 10.0, k.case);
    s.rect(235.0, 51.0, 46.0, 86.0, 4.0, k.win);
    s.rect(250.0, 140.0, 16.0, 3.5, 1.7, k.line);
}

/// A photo goes from the phone to the PC.
fn phone_send(s: &Scene) {
    let k = s.k;
    pc_and_phone(s);
    let photo = |x: f64, y: f64, w: f64, h: f64| {
        s.rect(x, y, w, h, 4.0, k.soft);
        s.dot(x + w * 0.7, y + h * 0.3, h * 0.11, k.acc);
        s.fill(&format!("M{} {}l{} {}l{} {}l{} {}Z", x + w * 0.1, y + h * 0.88, w * 0.28, -h * 0.42, w * 0.24, h * 0.26, w * 0.28, h * 0.16), k.acc);
    };
    photo(241.0, 66.0, 34.0, 28.0);
    photo(66.0, 54.0, 80.0, 56.0);
    s.line("M243 32C222 4 164 2 146 20", 4.5, k.arrow);
    s.fill("M139 11l2 18 16-8Z", k.arrow);
}

/// The same message on both, the music's button, and the way both ways.
fn phone_link(s: &Scene) {
    let k = s.k;
    pc_and_phone(s);
    s.rect(82.0, 48.0, 86.0, 30.0, 6.0, k.soft);
    s.dot(96.0, 63.0, 7.0, k.acc);
    s.line("M110 58h46M110 68h30", 4.0, k.line);
    s.rect(239.0, 58.0, 38.0, 24.0, 5.0, k.soft);
    s.dot(247.0, 70.0, 4.5, k.acc);
    s.line("M256 66h15M256 74h9", 3.2, k.line);
    s.dot(62.0, 102.0, 11.0, k.acc);
    s.fill("M59 96l9 6-9 6Z", "#ffffff");
    s.line("M82 102h78", 4.0, k.soft);
    s.line("M82 102h34", 4.0, k.acc);
    s.dot(258.0, 112.0, 10.0, k.acc);
    s.fill("M255.500 107l8 5-8 5Z", "#ffffff");
    s.line("M192 80h28M220 100h-28", 4.0, k.arrow);
    s.fill("M216 72l10 8-10 8Z", k.arrow);
    s.fill("M196 92l-10 8 10 8Z", k.arrow);
}

/// The pictures drawn here, by the tweak.
fn scene_of(id: &str) -> Option<fn(&Scene)> {
    Some(match id {
        "windows-shortcuts" => windows_keys,
        "shortcut-guard" => repaired_keys,
        "alt-f4-power" => power_keys,
        "numlock-on" => number_pad,
        "keyd-win-search" => search_key,
        "kde-desktop-basics" => terminal_and_languages,
        "kde-fonts" => fonts,
        "arabic-font" => arabic,
        // (the two answers of the page "phone")
        "phone-send" => phone_send,
        "phone-link" => phone_link,
        _ => return None,
    })
}

/// A drawing in cairo, which is told how much room it has.
pub type Paint = Box<dyn Fn(&gtk::cairo::Context, f64, f64)>;

/// A drawing of anything (text, pictures), which is told how much room it has.
pub type Free = Box<dyn Fn(&gtk::Snapshot, &gtk::Widget, f64, f64)>;

/// The height the drawings of visual.rs were made for.
const DRAWN: f64 = 103.0;
/// The narrowest shape they are whole in.
const SHAPE: f64 = 1.5;

#[derive(Default)]
enum What {
    #[default]
    Nothing,
    Scene(fn(&Scene)),
    /// with the height it was made for
    Cairo(Paint, f64),
    /// anything, with the height it was made for
    Free(Free, f64),
    /// a sign that takes the desk's ink
    Icon(&'static str),
    /// a widget, laid out for this width and height and then scaled
    Widget(gtk::Widget, f64, f64),
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Pic {
        pub(super) what: RefCell<What>,
        /// a size of its own (rem), else it takes what it is given
        pub size: Cell<Option<(f64, f64)>>,
        /// as high as this shape (width by height) wants at its width
        /// no desk under it: it lies on the floor
        pub bare: Cell<bool>,
        pub shape: Cell<Option<f64>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Pic {
        const NAME: &'static str = "AndalusPic";
        type Type = super::Pic;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("pic");
            klass.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Pic {
        fn constructed(&self) {
            self.parent_constructed();
            let o = self.obj();
            o.set_overflow(gtk::Overflow::Hidden);
            // a picture of the desktop: never mirrored
            o.set_direction(gtk::TextDirection::Ltr);
        }

        fn dispose(&self) {
            self.what.take();
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Pic {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            if self.shape.get().is_some() { gtk::SizeRequestMode::HeightForWidth } else { gtk::SizeRequestMode::ConstantSize }
        }

        fn measure(&self, o: gtk::Orientation, w: i32) -> (i32, i32, i32, i32) {
            if let Some(s) = self.shape.get() {
                let v = if o == gtk::Orientation::Horizontal { 0 } else { (f64::from(w.max(1)) / s) as i32 };
                return (v, v, -1, -1);
            }
            let v = self.size.get().map_or(0, |(w, h)| crate::theme::rem(if o == gtk::Orientation::Horizontal { w } else { h }));
            (v, v, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let what = self.what.borrow();
            let What::Widget(c, cw, ch) = &*what else { return };
            // as large as the picture on one side, laid out anew for the other
            let k = (f64::from(w) / cw).min(f64::from(h) / ch).max(0.01);
            let least = (c.measure(gtk::Orientation::Horizontal, -1).0, c.measure(gtk::Orientation::Vertical, -1).0);
            let (iw, ih) = (((f64::from(w) / k).ceil() as i32).max(least.0), ((f64::from(h) / k).ceil() as i32).max(least.1));
            c.allocate(iw, ih, -1, Some(gsk::Transform::new().scale(k as f32, k as f32)));
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let (w, h) = (f64::from(o.width()), f64::from(o.height()));
            if w < 1.0 || h < 1.0 {
                return;
            }
            let k = desk();
            let all = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
            if !self.bare.get() {
                sn.append_color(&rgba(k.desk), &all);
            }
            match &*self.what.borrow() {
                What::Nothing => {}
                What::Scene(f) => {
                    let s = Scene { sn, of: o.clone().upcast(), k };
                    let around = |by: f64| {
                        sn.save();
                        sn.translate(&pt((w - 320.0 * by) / 2.0, (h - 180.0 * by) / 2.0));
                        sn.scale(by as f32, by as f32);
                    };
                    // the desk covers the card, what lies on it is seen whole
                    around((w / 320.0).max(h / 180.0));
                    s.fill("M-40 132Q80 94 170 120T360 98V240H-40Z", k.hill);
                    sn.restore();
                    around((w / 320.0).min(h / 180.0));
                    f(&s);
                    sn.restore();
                }
                What::Cairo(f, made) => {
                    // whole in a narrow card, too
                    let by = (h / made).min(w / (made * SHAPE));
                    let cr = sn.append_cairo(&all);
                    cr.scale(by, by);
                    f(&cr, w / by, h / by);
                }
                What::Free(f, made) => {
                    let by = (h / made).min(w / (made * SHAPE));
                    sn.save();
                    sn.scale(by as f32, by as f32);
                    f(sn, o.upcast_ref(), w / by, h / by);
                    sn.restore();
                }
                What::Icon(name) => {
                    let Some(d) = gdk::Display::default() else { return };
                    let size = (h * 0.36) as i32;
                    let p = gtk::IconTheme::for_display(&d).lookup_icon(name, &[], size.max(1), o.scale_factor(), gtk::TextDirection::Ltr, gtk::IconLookupFlags::empty());
                    sn.save();
                    sn.translate(&pt((w - f64::from(size)) / 2.0, (h - f64::from(size)) / 2.0));
                    p.snapshot_symbolic(sn, f64::from(size), f64::from(size), &[rgba(k.on_desk)]);
                    sn.restore();
                }
                What::Widget(c, ..) => o.snapshot_child(c, sn),
            }
        }
    }
}

glib::wrapper! {
    pub struct Pic(ObjectSubclass<imp::Pic>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Pic {
    /// (`pic`'s colour in the stylesheet changes with day and night: then it is painted again.)
    fn with(what: What) -> Pic {
        let o: Pic = glib::Object::new();
        if let What::Widget(w, ..) = &what {
            w.set_parent(&o);
        }
        o.imp().what.replace(what);
        o
    }

    /// The picture of a tweak: one drawn here, else `paint`, else a sign.
    pub fn tweak(id: &str, paint: Option<Paint>, icon: &'static str) -> Pic {
        match (scene_of(id), paint) {
            (Some(s), _) => Pic::with(What::Scene(s)),
            (None, Some(p)) => Pic::with(What::Cairo(p, DRAWN)),
            _ => Pic::with(What::Icon(icon)),
        }
    }

    pub fn paint(p: Paint) -> Pic {
        Pic::with(What::Cairo(p, DRAWN))
    }

    /// A drawing that was made for this height.
    pub fn paint_for(p: Paint, height: f64) -> Pic {
        Pic::with(What::Cairo(p, height))
    }

    pub fn free(f: Free, height: f64) -> Pic {
        Pic::with(What::Free(f, height))
    }

    /// What another picture shows, in this one's place.
    pub fn show(&self, of: Pic) {
        self.imp().what.replace(of.imp().what.take());
        self.queue_draw();
    }

    /// Without the desk: what is drawn lies on the page's floor, in the desk's ink.
    pub fn on_floor(self) -> Pic {
        self.imp().bare.set(true);
        self
    }

    /// As high as this shape (width by height) wants.
    pub fn set_shape(&self, shape: f64) {
        self.imp().shape.set(Some(shape));
        self.queue_resize();
    }

    /// A widget that was made for this room.
    pub fn around(w: &impl IsA<gtk::Widget>, width: f64, height: f64) -> Pic {
        Pic::with(What::Widget(w.clone().upcast(), width, height))
    }

    /// As large as this, whatever is around it.
    pub fn sized(self, w: f64, h: f64) -> Pic {
        self.imp().size.set(Some((w, h)));
        self
    }
}

/// Every picture in `w` is drawn again.
pub fn draw_again(w: &gtk::Widget) {
    if w.is::<Pic>() {
        w.queue_draw();
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        draw_again(&x);
        c = x.next_sibling();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_path_can_be_read() {
        let text = include_str!("pic.rs");
        let end = text.find("#[cfg(test)]").unwrap_or(text.len());
        let mut n = 0;
        for d in text[..end].split('"').skip(1).step_by(2).filter(|d| d.starts_with('M') && d.contains('h') | d.contains('a') | d.contains('C') | d.contains('Q') && !d.contains('{') && d.chars().nth(1).is_some_and(|c| c.is_ascii_digit() || c == '-')) {
            assert!(gsk::Path::parse(d).is_ok(), "{d}");
            n += 1;
        }
        assert!(n > 10, "{n} paths were looked at");
    }
}
