//! The screens as they stand, each a button: how they are arranged, which one is the main one, which
//! one the settings under it are for. It shows what is, so nothing in it moves while one chooses; what
//! would be stands in the bar and on the cards of the ready setups.
use super::home::short;
use super::screens::{called, hz, line, percent, size};
use crate::i18n::{tr, trf};
use crate::theme::Width;
use crate::widgets::ltr;
use adw::prelude::*;
use adw::subclass::prelude::*;
use andalus_core::screens::{Layout, Screen, Setup};
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

/// Where each screen is drawn, in the desktop's own measure: those that are on where they stand,
/// those that are off or repeat another beside them.
fn rects(l: &Layout, s: &Setup) -> Vec<(String, [f64; 4])> {
    let mut v: Vec<(String, [f64; 4])> = s
        .placed()
        .map(|w| {
            let (a, b) = w.size();
            (w.key.clone(), [w.x, w.y, a, b].map(f64::from))
        })
        .collect();
    let right = v.iter().map(|(_, r)| r[0] + r[2]).fold(0.0, f64::max);
    let deep = v.iter().map(|(_, r)| r[1] + r[3]).fold(0.0, f64::max).max(1.0);
    let mut x = right + deep * 0.12;
    for w in s.screens.iter().filter(|w| !w.placed()) {
        let (a, b) = l.screen(&w.key).and_then(Screen::native).unwrap_or((1920, 1080));
        let k = deep * 0.6 / f64::from(b.max(1));
        v.push((w.key.clone(), [x, deep * 0.4, f64::from(a) * k, deep * 0.6]));
        x += f64::from(a) * k + deep * 0.12;
    }
    v
}

/// The scale and the free edges to draw `rects` in the middle of w x h.
fn fitted(r: &[(String, [f64; 4])], w: f64, h: f64) -> (f64, f64, f64) {
    let (a, b) = r.iter().fold((1.0f64, 1.0f64), |(a, b), (_, r)| (a.max(r[0] + r[2]), b.max(r[1] + r[3])));
    let k = (w / a).min(h / b);
    (k, (w - a * k) / 2.0, (h - b * k) / 2.0)
}

mod imp {
    use super::*;

    /// Lines under each other in the middle; those that do not fit whole are left out, the last first.
    #[derive(Default)]
    pub struct Lines;

    #[glib::object_subclass]
    impl ObjectSubclass for Lines {
        const NAME: &'static str = "AndalusLines";
        type Type = super::Lines;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Lines {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl Lines {
        fn all(&self) -> Vec<gtk::Widget> {
            std::iter::successors(self.obj().first_child(), gtk::Widget::next_sibling).collect()
        }
    }

    impl WidgetImpl for Lines {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let each = self.all().into_iter().map(|c| c.measure(o, -1).1);
            (0, if o == gtk::Orientation::Horizontal { each.max().unwrap_or(0) } else { each.sum() }, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            // (a size that would be cut says nothing: it is left out, the tooltip has it)
            let (all, cut): (Vec<_>, Vec<_>) = self.all().into_iter().partition(|c| !c.has_css_class("scr-what") || c.measure(gtk::Orientation::Horizontal, -1).1 <= w);
            cut.iter().for_each(|c| c.set_child_visible(false));
            let all: Vec<_> = all.into_iter().map(|c| (c.measure(gtk::Orientation::Vertical, -1).1, c)).collect();
            let mut deep = 0;
            let n = all.iter().take_while(|(x, _)| { deep += x; deep <= h }).count();
            let mut y = (h - all[..n].iter().map(|x| x.0).sum::<i32>()) / 2;
            for (i, (x, c)) in all.iter().enumerate() {
                c.set_child_visible(i < n);
                if i < n {
                    let _ = c.measure(gtk::Orientation::Horizontal, -1);
                    c.size_allocate(&gtk::Allocation::new(0, y, w, *x), -1);
                    y += x;
                }
            }
        }
    }

    /// The screens, each a button, to scale and where they stand (left is left in Arabic too).
    #[derive(Default)]
    pub struct Wall {
        pub rects: RefCell<Vec<(String, [f64; 4])>>,
        pub buttons: RefCell<Vec<(String, gtk::ToggleButton)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Wall {
        const NAME: &'static str = "AndalusWall";
        type Type = super::Wall;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("wall");
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Wall {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Wall {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, w: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (crate::theme::rem(8.0), crate::theme::rem(30.0), -1, -1);
            }
            // as high as the arrangement needs at this width, within reason
            let r = self.rects.borrow();
            let (k, _, _) = fitted(&r, f64::from(if w > 0 { w } else { crate::theme::rem(30.0) }), 1e9);
            let deep = r.iter().map(|(_, r)| r[1] + r[3]).fold(1.0, f64::max);
            let most = if crate::theme::width() == Width::Small { 9.0 } else { 12.0 };
            let h = ((deep * k) as i32).clamp(crate::theme::rem(6.0), crate::theme::rem(most));
            (h, h, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let r = self.rects.borrow();
            let (k, ox, oy) = fitted(&r, f64::from(w), f64::from(h));
            // (the gap between two screens: their rings do not touch)
            let gap = 3.0;
            for (key, b) in self.buttons.borrow().iter() {
                let Some((_, r)) = r.iter().find(|x| x.0 == *key) else { continue };
                let (x, y) = (ox + r[0] * k + gap, oy + r[1] * k + gap);
                let (bw, bh) = ((r[2] * k - 2.0 * gap).max(1.0) as i32, (r[3] * k - 2.0 * gap).max(1.0) as i32);
                let least = (b.measure(gtk::Orientation::Horizontal, -1).0, b.measure(gtk::Orientation::Vertical, -1).0);
                b.size_allocate(&gtk::Allocation::new(x as i32, y as i32, bw.max(least.0), bh.max(least.1)), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Wall(ObjectSubclass<imp::Wall>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

glib::wrapper! {
    pub struct Lines(ObjectSubclass<imp::Lines>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// What stands on a screen in the picture; what has no room is left out, its tooltip has it all.
fn face(s: &Screen, main: bool, several: bool) -> gtk::Widget {
    let b: Lines = glib::Object::new();
    // (a screen that stands upright is narrow: its maker and its name one under the other)
    let (name, (w, h)) = (called(s), s.want().size());
    let mut lines: Vec<(String, &str)> = match name.split_once(' ').filter(|_| h > w && !s.panel) {
        Some((a, b)) => vec![(a.into(), "scr-name"), (b.into(), "scr-name")],
        None => vec![(name, "scr-name")],
    };
    match s.now().filter(|_| s.on) {
        Some(m) => lines.extend([(size(m.w, m.h), "scr-what"), (hz(m.hz, false), "scr-what")]),
        None => lines.push((tr("scr.is_off").into(), "scr-what")),
    }
    if s.mirrors.is_some() {
        lines.push((tr("scr.repeats").into(), "scr-main"));
    } else if main && several {
        lines.push((tr("scr.main").into(), "scr-main"));
    }
    for (t, class) in lines {
        let l = short(&t, class);
        l.set_xalign(0.5);
        l.set_parent(&b);
    }
    b.upcast()
}

/// All that is known about a screen, for its tooltip and a screen reader.
fn about(l: &Layout, s: &Screen) -> String {
    let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
    let mut v = vec![called(s)];
    if let Some(i) = s.inches() {
        v.push(trf("scr.inches", &[&ltr(&format!("{i:.0}"))]));
    }
    match s.now().filter(|_| s.on) {
        Some(m) => v.extend([size(m.w, m.h), hz(m.hz, false), percent(s.scale)]),
        None => v.push(tr("scr.is_off").into()),
    }
    if s.mirrors.is_some() {
        v.push(tr("scr.repeats").into());
    } else if l.main().is_some_and(|m| m.key == s.key) {
        v.push(tr("scr.main").into());
    }
    v.push(ltr(&s.name));
    line(v.join(sep))
}

impl Wall {
    pub fn new(l: &Layout, chosen: &str, pick: impl Fn(&str) + 'static) -> Wall {
        let o: Wall = glib::Object::new();
        o.update_property(&[gtk::accessible::Property::Label(tr("dev.screens"))]);
        let pick = Rc::new(pick);
        let main = l.main().map(|m| m.key.clone());
        let mut first: Option<gtk::ToggleButton> = None;
        // (Tab goes from left to right)
        let r = rects(l, &l.setup());
        let mut order: Vec<&Screen> = l.screens.iter().collect();
        order.sort_by_key(|s| r.iter().find(|x| x.0 == s.key).map_or(0, |x| x.1[0] as i64));
        for s in order {
            let b = gtk::ToggleButton::builder().child(&face(s, main.as_ref() == Some(&s.key), l.screens.len() > 1)).build();
            b.add_css_class("scr");
            if !s.on {
                b.add_css_class("off");
            }
            let words = about(l, s);
            b.set_tooltip_text(Some(&words));
            b.update_property(&[gtk::accessible::Property::Label(&words)]);
            b.set_group(first.as_ref());
            first.get_or_insert_with(|| b.clone());
            b.set_active(s.key == chosen);
            let (key, pick) = (s.key.clone(), pick.clone());
            b.connect_toggled(move |b| if b.is_active() { pick(&key) });
            b.set_parent(&o);
            o.imp().buttons.borrow_mut().push((s.key.clone(), b));
        }
        o.imp().rects.replace(r);
        o
    }
}

/// A setup as a small picture; the main screen is filled.
pub fn little(l: &Rc<Layout>, s: Setup) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::new();
    a.add_css_class("setup-pic");
    a.set_content_height(crate::theme::rem(4.6));
    a.set_hexpand(true);
    a.set_accessible_role(gtk::AccessibleRole::Presentation);
    let l = l.clone();
    a.set_draw_func(move |a, c, w, h| {
        let ink = a.color();
        let r: Vec<_> = rects(&l, &s).into_iter().filter(|(k, _)| s.get(k).is_some_and(|w| w.on)).collect();
        let (k, ox, oy) = fitted(&r, f64::from(w), f64::from(h));
        for (key, r) in &r {
            let main = s.main().is_some_and(|m| m.key == *key);
            let same = s.get(key).is_some_and(|w| w.mirrors.is_some());
            c.set_source_rgba(ink.red().into(), ink.green().into(), ink.blue().into(), if main || same { 1.0 } else { 0.35 });
            c.rectangle(ox + r[0] * k + 1.5, oy + r[1] * k + 1.5, (r[2] * k - 3.0).max(1.0), (r[3] * k - 3.0).max(1.0));
            let _ = c.fill();
        }
    });
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_to_scale_and_whole() {
        let r = vec![("a".to_string(), [0.0, 0.0, 2560.0, 1440.0]), ("b".to_string(), [2560.0, 360.0, 1920.0, 1080.0])];
        let (k, x, y) = fitted(&r, 448.0, 500.0);
        assert_eq!((k, x, y), (0.1, 0.0, 178.0));
        // a low place: the height decides
        let (k, x, y) = fitted(&r, 1000.0, 144.0);
        assert_eq!((k, y), (0.1, 0.0));
        assert_eq!(x, 276.0);
    }
}
