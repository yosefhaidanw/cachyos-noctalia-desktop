//! A game's cover: upright, two wide and three high; or lying, in the form of the store's pictures,
//! for games that are only looked up. An upright one for which there is only a wide picture shows it
//! whole in the middle, over itself enlarged, soft and darker; one without a picture bears its
//! name.
use crate::theme;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::gdk_pixbuf::{InterpType, Pixbuf};
use gtk::{gdk, glib, graphene, gsk, pango};
use std::cell::{Cell, RefCell};
use std::path::Path;

/// A decoded picture. (Made on another thread, drawn on the window's.)
#[derive(Debug, Clone)]
pub enum Art {
    Upright(gdk::Texture),
    /// the picture, and what lies behind it
    Wide(gdk::Texture, gdk::Texture),
}

/// Read a picture, `wide` pixels across.
pub fn decode(p: &Path, wide: i32) -> Option<Art> {
    let pb = Pixbuf::from_file_at_scale(p, wide, -1, true).ok()?;
    let (w, h) = (pb.width(), pb.height());
    if h >= w {
        return Some(Art::Upright(gdk::Texture::for_pixbuf(&pb)));
    }
    // (made tiny and large again: soft, without the graphics card having to blur it for each frame)
    let part = (h * 2 / 3).clamp(1, w);
    let back = pb.new_subpixbuf((w - part) / 2, 0, part, h).scale_simple(6, 9, InterpType::Bilinear)?.scale_simple(60, 90, InterpType::Bilinear)?;
    Some(Art::Wide(gdk::Texture::for_pixbuf(&pb), gdk::Texture::for_pixbuf(&back)))
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Cover {
        pub art: RefCell<Option<Art>>,
        pub name: RefCell<String>,
        pub least: Cell<f64>,
        /// it lies: as wide and high as the store's picture
        pub lies: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Cover {
        const NAME: &'static str = "AndalusCover";
        type Type = super::Cover;
        type ParentType = gtk::Widget;

        fn class_init(k: &mut Self::Class) {
            k.set_css_name("cover");
            k.set_accessible_role(gtk::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for Cover {}

    impl WidgetImpl for Cover {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, of: i32) -> (i32, i32, i32, i32) {
            let w = theme::rem(self.least.get());
            let n = if o == gtk::Orientation::Horizontal { w } else if self.lies.get() { of.max(w) * 215 / 460 } else { of.max(w) * 3 / 2 };
            (n, n, -1, -1)
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            let o = self.obj();
            let (w, h) = (o.width() as f32, o.height() as f32);
            let all = graphene::Rect::new(0.0, 0.0, w, h);
            // fills `all`, what is too much is cut off
            let fill = |t: &gdk::Texture| {
                let (tw, th) = (t.width() as f32, t.height() as f32);
                let k = (w / tw).max(h / th);
                sn.append_scaled_texture(t, gsk::ScalingFilter::Trilinear, &graphene::Rect::new((w - tw * k) / 2.0, (h - th * k) / 2.0, tw * k, th * k));
            };
            sn.push_rounded_clip(&gsk::RoundedRect::from_rect(all, theme::rem(0.4) as f32));
            match self.art.borrow().as_ref() {
                Some(Art::Upright(t)) => fill(t),
                // (the search's small one is flatter: shown whole, like a wide one in an upright frame)
                Some(Art::Wide(t, _)) if self.lies.get() && f64::from(t.width()) < f64::from(t.height()) * 2.35 => fill(t),
                Some(Art::Wide(t, back)) => {
                    fill(back);
                    sn.append_color(&gdk::RGBA::new(0.07, 0.05, 0.03, 0.42), &all);
                    let th = w * t.height() as f32 / t.width() as f32;
                    sn.append_scaled_texture(t, gsk::ScalingFilter::Trilinear, &graphene::Rect::new(0.0, (h - th) / 2.0, w, th));
                }
                None => {
                    let l = o.create_pango_layout(Some(&self.name.borrow()));
                    let wide = w * 0.84;
                    l.set_alignment(pango::Alignment::Center);
                    let mut f = o.pango_context().font_description().unwrap_or_default();
                    f.set_weight(pango::Weight::Semibold);
                    // as large as it goes in with every word whole
                    for part in [0.17, 0.145, 0.125, 0.105, 0.09] {
                        f.set_absolute_size(f64::from(w.min(h * 1.5)) * part * f64::from(pango::SCALE));
                        l.set_font_description(Some(&f));
                        l.set_wrap(pango::WrapMode::Word);
                        l.set_width((wide * pango::SCALE as f32) as i32);
                        let (lw, lh) = l.pixel_size();
                        if lw as f32 <= wide && lh as f32 <= h * 0.8 {
                            break;
                        }
                    }
                    l.set_wrap(pango::WrapMode::WordChar);
                    l.set_ellipsize(pango::EllipsizeMode::End);
                    l.set_height((h * 0.8 * pango::SCALE as f32) as i32);
                    let lh = l.pixel_size().1;
                    sn.translate(&graphene::Point::new((w - wide) / 2.0, (h - lh as f32) / 2.0));
                    sn.append_layout(&l, &o.color());
                }
            }
            sn.pop();
        }
    }
}

glib::wrapper! {
    pub struct Cover(ObjectSubclass<imp::Cover>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Cover {
    /// `least`: how wide it is at least, in rem.
    pub fn new(name: &str, least: f64) -> Cover {
        let c: Cover = glib::Object::new();
        c.imp().name.replace(name.into());
        c.imp().least.set(least);
        c
    }

    /// One that lies.
    pub fn lying(name: &str, least: f64) -> Cover {
        let c = Cover::new(name, least);
        c.imp().lies.set(true);
        c
    }

    pub fn set_least(&self, rem: f64) {
        if self.imp().least.replace(rem) != rem {
            self.queue_resize();
        }
    }

    pub fn set(&self, a: Option<Art>) {
        self.imp().art.replace(a);
        self.queue_draw();
    }

    pub fn art(&self) -> Option<Art> {
        self.imp().art.borrow().clone()
    }
}
