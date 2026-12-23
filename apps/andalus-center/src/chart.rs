//! A small line of the last minutes: thin, in the accent colour, with its two ends of the scale
//! and a dot at "now". A gap in the readings stays a gap.
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use std::cell::{Cell, RefCell};

const PLOT: f32 = 66.0;
const LEFT: f32 = 46.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Chart {
        /// (seconds ago, value), oldest first
        pub values: RefCell<Vec<(f64, Option<f64>)>>,
        /// the seconds the whole width stands for
        pub span: Cell<f64>,
        pub scale: Cell<(f64, f64)>,
        pub unit: RefCell<String>,
        /// under the left and the right end
        pub ends: RefCell<(String, String)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Chart {
        const NAME: &'static str = "AndalusChart";
        type Type = super::Chart;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("chart");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Chart {}

    impl WidgetImpl for Chart {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                (200, 380, -1, -1)
            } else {
                let h = PLOT as i32 + 34;
                (h, h, -1, -1)
            }
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let w = self.obj();
            let width = w.width() as f32;
            let k = crate::theme::current().colors(adw::StyleManager::default().is_dark());
            let color = gdk::RGBA::parse(k.acc).unwrap_or(w.color());
            let dim = w.color();
            let (lo, hi) = self.scale.get();
            let right = width - 7.0;
            let y = |v: f64| 6.0 + PLOT * (1.0 - ((v - lo) / (hi - lo).max(0.001)).clamp(0.0, 1.0) as f32);
            let text = |s: &str, x: f32, y: f32, end: bool| {
                let l = w.create_pango_layout(Some(s));
                let (_, r) = l.pixel_extents();
                sn.save();
                sn.translate(&graphene::Point::new(if end { x - r.width() as f32 } else { x }, y));
                sn.append_layout(&l, &dim);
                sn.restore();
                r.height() as f32
            };
            let hair = gdk::RGBA::new(dim.red(), dim.green(), dim.blue(), 0.22);
            for v in [hi, lo] {
                sn.append_color(&hair, &graphene::Rect::new(LEFT, y(v), right - LEFT, 1.0));
                text(&format!("\u{2066}{v:.0}{}\u{2069}", self.unit.borrow()), 0.0, y(v) - 9.0, false);
            }
            let ends = self.ends.borrow();
            text(&ends.0, LEFT, PLOT + 13.0, false);
            text(&ends.1, right, PLOT + 13.0, true);
            let vals = self.values.borrow();
            let span = self.span.get().max(1.0);
            let x = |ago: f64| (right - (ago / span) as f32 * (right - LEFT)).max(LEFT);
            let b = gsk::PathBuilder::new();
            let mut down = false;
            for (ago, v) in vals.iter() {
                match v {
                    Some(v) if down => b.line_to(x(*ago), y(*v)),
                    Some(v) => {
                        b.move_to(x(*ago), y(*v));
                        down = true;
                    }
                    None => down = false,
                }
            }
            let st = gsk::Stroke::new(2.2);
            st.set_line_join(gsk::LineJoin::Round);
            st.set_line_cap(gsk::LineCap::Round);
            sn.append_stroke(&b.to_path(), &st, &color);
            if let Some((_, Some(v))) = vals.last() {
                let b = gsk::PathBuilder::new();
                b.add_circle(&graphene::Point::new(right, y(*v)), 4.5);
                sn.append_fill(&b.to_path(), gsk::FillRule::Winding, &color);
            }
        }
    }
}

glib::wrapper! {
    pub struct Chart(ObjectSubclass<imp::Chart>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Chart {
    /// `lo`..`hi`: the scale; `ends`: the words under its left and right end.
    pub fn new(name: &str, lo: f64, hi: f64, unit: &str, ends: (&str, &str)) -> Chart {
        let c: Chart = glib::Object::new();
        let i = c.imp();
        i.scale.set((lo, hi));
        i.unit.replace(unit.into());
        i.ends.replace((ends.0.into(), ends.1.into()));
        // time runs left to right in both languages, like the clock on the drawing's devices
        c.set_direction(gtk::TextDirection::Ltr);
        c.update_property(&[gtk::accessible::Property::Label(name)]);
        c
    }

    /// The values, oldest first, as (seconds ago, value); `span`: the seconds the width stands for;
    /// `start`: the words under the left end, when they change.
    pub fn set(&self, values: Vec<(f64, Option<f64>)>, span: f64, start: Option<String>) {
        let i = self.imp();
        if let Some(s) = start {
            i.ends.borrow_mut().0 = s;
        }
        // a value above the scale lifts it to the next ten
        let (lo, hi) = i.scale.get();
        let top = values.iter().filter_map(|(_, v)| *v).fold(hi, f64::max);
        i.scale.set((lo, if top > hi { (top / 10.0).ceil() * 10.0 } else { hi }));
        i.values.replace(values);
        i.span.set(span);
        self.queue_draw();
    }
}
