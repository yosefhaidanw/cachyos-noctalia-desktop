//! The two codes a phone's camera reads: where to get KDE Connect for it. They hold an address of the
//! shop and nothing else, made once and drawn from here; nothing is fetched.
use gtk::{glib, graphene, gsk, prelude::*, subclass::prelude::*};
use std::cell::Cell;

/// A row for each number, a module for each bit, the first one the highest.
type Code = &'static [u64];

pub const ANDROID: Code = &[0x1fc59fe7f, 0x1054f5041, 0x174113a5d, 0x175dcb75d, 0x174896a5d, 0x105bf1d41, 0x1fd55557f, 0xe06c00, 0x1f7aed0aa, 0x6351b247, 0x554704da, 0x118171fd4, 0x7dea4b8, 0x1b201fa43, 0x477a9892, 0x1eb270ec4, 0x1ffeea7b2, 0x90153f4b, 0x1c407d8fa, 0x150d04814, 0xc61487b2, 0x1e98d7e6b, 0x1347e888a, 0x150251abc, 0x12eacd7f9, 0x1d4fd15, 0x1fd879356, 0x104d35f1f, 0x175de81f0, 0x17505f218, 0x175f2c546, 0x105631ccc, 0x1fdf28762];
pub const IPHONE: Code = &[0x1fc44f7f, 0x10488741, 0x1752205d, 0x1749845d, 0x1749965d, 0x10477b41, 0x1fd5557f, 0x122d00, 0x1df10bc4, 0x12bb9de9, 0x1ef744a7, 0x41df8e2, 0x1dc659eb, 0x79e4dc9, 0x10c4955b, 0x111e192a, 0xd6d1feb, 0xe8fa04d, 0x10575853, 0x821dfaa, 0x175269f0, 0x166317, 0x1fd0b75b, 0x105a2d18, 0x175d39f2, 0x174b8a14, 0x175752b9, 0x1059eb82, 0x1fde4753];

/// The white around it, in modules: a camera needs it.
const EDGE: usize = 3;
/// How large it is, in rem.
const SIZE: f64 = 8.6;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Qr {
        pub code: Cell<Code>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Qr {
        const NAME: &'static str = "AndalusQr";
        type Type = super::Qr;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("qr");
            klass.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Qr {}

    impl WidgetImpl for Qr {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let n = crate::theme::rem(SIZE);
            (n, n, -1, -1)
        }

        /// Dark on white in the dark theme too: many cameras read no other.
        fn snapshot(&self, sn: &gtk::Snapshot) {
            let code = self.code.get();
            let n = code.len();
            let all = (self.obj().width().min(self.obj().height())) as f32;
            // (whole pixels: no grey seams between the modules)
            let one = (all / (n + 2 * EDGE) as f32).floor().max(1.0);
            let from = ((all - one * n as f32) / 2.0).floor();
            let r = graphene::Rect::new(0.0, 0.0, all, all);
            sn.push_rounded_clip(&gsk::RoundedRect::from_rect(r, one * 1.6));
            sn.append_color(&gtk::gdk::RGBA::WHITE, &r);
            for (y, row) in code.iter().enumerate() {
                let mut x = 0;
                while x < n {
                    let on = |x: usize| x < n && row >> (n - 1 - x) & 1 == 1;
                    let long = (x..n).take_while(|x| on(*x)).count();
                    if long > 0 {
                        sn.append_color(&gtk::gdk::RGBA::BLACK, &graphene::Rect::new(from + x as f32 * one, from + y as f32 * one, one * long as f32, one));
                    }
                    x += long.max(1);
                }
            }
            sn.pop();
        }
    }
}

glib::wrapper! {
    pub struct Qr(ObjectSubclass<imp::Qr>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Qr {
    pub fn new() -> Qr {
        let o: Qr = glib::Object::new();
        o.set_halign(gtk::Align::Center);
        o.set_valign(gtk::Align::Start);
        o
    }

    /// `says`: for who does not see it: what it leads to.
    pub fn show(&self, code: Code, says: &str) {
        self.imp().code.set(code);
        self.update_property(&[gtk::accessible::Property::Label(says)]);
        self.queue_draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three large corners every code has: a slip in the numbers would show here.
    #[test]
    fn the_codes_are_whole() {
        for c in [ANDROID, IPHONE] {
            let n = c.len();
            assert!(n % 4 == 1 && c.iter().all(|r| *r < 1 << n));
            let at = |x: usize, y: usize| c[y] >> (n - 1 - x) & 1 == 1;
            for (cx, cy) in [(0, 0), (n - 7, 0), (0, n - 7)] {
                for i in 0..7 {
                    assert!(at(cx + i, cy) && at(cx + i, cy + 6) && at(cx, cy + i) && at(cx + 6, cy + i));
                    assert!(i % 6 == 0 || !at(cx + i, cy + 1) || i == 6);
                }
            }
        }
    }
}
