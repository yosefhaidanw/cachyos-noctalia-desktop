//! The screen at the head of its room: drawn in its own proportions, with a window, the taskbar and a
//! few icons on it as large as they really are there. So one sees what a size, a resolution or a
//! turn gives before trying it.
use super::canvas::{mix, Canvas, Glide};
use crate::pic::{desk, Scene};
use adw::prelude::*;
use andalus_core::screens::Screen;
use gtk::{graphene, gsk};
use std::rc::Rc;

/// The window on it, in the desktop's own points: that of a file manager or a page of text.
const WINDOW: (f64, f64) = (900.0, 560.0);
const BAR: f64 = 44.0;
const ICON: f64 = 64.0;
/// How the picture grows with the screen: an ordinary one is 27 inches.
const USUAL: f64 = 27.0;

/// What is drawn. The numbers glide when something else is chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// as it stands: turned already
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    pub inches: f64,
    /// built in: a keyboard under it, not a foot
    pub panel: bool,
}

impl Look {
    /// This screen with a mode, a scale and a turn that may only be chosen yet.
    pub fn of(s: &Screen, (w, h): (i32, i32), scale: f64, sideways: bool) -> Look {
        let (w, h) = if sideways { (h, w) } else { (w, h) };
        Look { w: f64::from(w.max(1)), h: f64::from(h.max(1)), scale: scale.max(0.25), inches: s.inches().unwrap_or(USUAL), panel: s.panel }
    }

    /// The picture's size within `room`: whole, and a little larger for a larger screen.
    fn fit(&self, room: (f64, f64)) -> (f64, f64) {
        let grow = (self.inches / USUAL).sqrt().clamp(0.8, 1.15) / 1.15;
        let k = (room.0 / self.w).min(room.1 / self.h) * grow;
        (self.w * k, self.h * k)
    }

    /// The window's part of the width, and of the height. A window larger than the screen fills it.
    fn window(&self) -> (f64, f64) {
        ((WINDOW.0 * self.scale / self.w).min(0.94), (WINDOW.1 * self.scale / self.h).min(0.94 - BAR * self.scale / self.h))
    }

    fn between(a: &Look, b: &Look, t: f64) -> Look {
        Look { w: mix(a.w, b.w, t), h: mix(a.h, b.h, t), scale: mix(a.scale, b.scale, t), inches: mix(a.inches, b.inches, t), panel: b.panel }
    }
}

/// The drawing and what it shows.
pub struct Drawing {
    pub canvas: Canvas,
    look: Rc<Glide<Look>>,
}

impl Drawing {
    /// `height` in rem; `words`: what it says to a screen reader.
    pub fn new(first: Look, height: f64, words: &str) -> Drawing {
        let look = Glide::new(first);
        let l = look.clone();
        let canvas = Canvas::new(height * 1.75, height, move |sn, of, w, h| paint(sn, of, &l.now(), w, h));
        canvas.say(words);
        Drawing { canvas, look }
    }

    pub fn show(&self, to: Look) {
        self.look.go(&self.canvas, to, 260, Look::between);
    }
}

fn paint(sn: &gtk::Snapshot, of: &gtk::Widget, l: &Look, w: f64, h: f64) {
    let (s, k) = (Scene::on(sn, of), desk());
    // the foot or the keyboard under it is of one size with the room, not with the screen
    let u = h / 100.0;
    let (edge, foot) = (2.2 * u, if l.panel { 8.0 * u } else { 15.0 * u });
    let (pw, ph) = l.fit((w - 2.0 * edge - 2.0, h - foot - 2.0 * edge - 2.0));
    let (x, y) = ((w - pw) / 2.0, h - foot - edge - ph);
    // (by night the room is as dark as a case: it catches some light there)
    let (case, foot_c, base, mid) = crate::theme::look().of([("#2a2f33", "#4b5155", "#6b7074", w / 2.0), ("#6d777c", "#565f64", "#8a9499", w / 2.0), ("#77757b", "#5b595e", "#a5a1a2", w / 2.0), ("#74796f", "#585d54", "#a2a89c", w / 2.0)]);
    if l.panel {
        let bw = pw * 1.16;
        s.fill(&format!("M{} {}h{}l{} {}h{}Z", mid - pw / 2.0 - edge, h - foot, pw + 2.0 * edge, (bw - pw) / 2.0 - edge, 5.5 * u, -bw), base);
        s.rect(mid - bw / 2.0, h - foot + 5.0 * u, bw, 2.4 * u, 1.2 * u, case);
    } else {
        s.rect(mid - 3.5 * u, h - foot - 1.0, 7.0 * u, foot - 2.0 * u, 0.0, foot_c);
        s.rect(mid - 17.0 * u, h - 4.0 * u, 34.0 * u, 3.4 * u, 1.7 * u, case);
    }
    s.rect(x - edge, y - edge, pw + 2.0 * edge, ph + 2.0 * edge, 3.4 * u, case);
    let inside = graphene::Rect::new(x as f32, y as f32, pw as f32, ph as f32);
    sn.push_rounded_clip(&gsk::RoundedRect::from_rect(inside, (1.4 * u) as f32));
    s.rect(x, y, pw, ph, 0.0, k.desk);
    s.fill(&format!("M{} {}C{} {} {} {} {} {}V{}H{}Z", x, y + ph * 0.72, x + pw * 0.3, y + ph * 0.5, x + pw * 0.55, y + ph * 0.86, x + pw, y + ph * 0.58, y + ph, x), k.hill);
    // one point of the desktop, in the drawing
    let p = pw * l.scale / l.w;
    s.rect(x, y + ph - BAR * p, pw, BAR * p, 0.0, k.bar);
    for i in 0..3 {
        s.rect(mid + (f64::from(i) - 1.0) * 52.0 * p - 15.0 * p, y + ph - 37.0 * p, 30.0 * p, 30.0 * p, 7.0 * p, if i == 1 { k.acc } else { k.line });
    }
    let (sw, sh) = l.window();
    let (ww, wh) = (pw * sw, ph * sh);
    // (beside the icons while there is room for both)
    let left = ICON * 1.8 * p;
    let free = pw - left;
    let wx = if free > ww + 0.03 * pw { x + left + (free - ww) * 0.45 } else { x + (pw - ww) / 2.0 };
    let wy = y + (ph - BAR * p - wh) * 0.45;
    if free > ww {
        for i in 0..3 {
            let iy = y + (24.0 + 100.0 * f64::from(i)) * p;
            if iy + ICON * p < y + ph - BAR * p {
                s.rect(x + 26.0 * p, iy, ICON * p, ICON * p, 12.0 * p, k.win);
            }
        }
    }
    s.rect(wx + 1.0, wy + 1.6, ww, wh, 10.0 * p, "rgba(20,30,34,.3)");
    s.rect(wx, wy, ww, wh, 10.0 * p, k.win);
    s.rect(wx, wy, ww, 46.0 * p, 10.0 * p, k.soft);
    let size = 230.0 * p;
    s.text(wx + ww / 2.0, wy + (wh + 46.0 * p) / 2.0, "Aa  أب", "IBM Plex Sans, IBM Plex Sans Arabic", size, k.key_ink);
    sn.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(w: f64, h: f64, scale: f64) -> Look {
        Look { w, h, scale, inches: 27.0, panel: false }
    }

    #[test]
    fn the_window_has_its_true_part_of_the_screen() {
        let part = |w, h, s| (look(w, h, s).window().0 * 100.0).round();
        assert_eq!([part(2560.0, 1440.0, 1.0), part(2560.0, 1440.0, 1.5), part(1920.0, 1080.0, 1.0), part(3840.0, 2160.0, 2.0)], [35.0, 53.0, 47.0, 47.0]);
        // larger than the screen: it fills it, and never covers the taskbar
        let l = look(1080.0, 1920.0, 2.0);
        let (w, h) = l.window();
        assert!(w == 0.94 && h < 1.0);
        let tiny = look(1280.0, 720.0, 2.0);
        assert!(tiny.window().1 + BAR * 2.0 / 720.0 < 0.95);
    }

    #[test]
    fn every_shape_is_whole_in_its_room() {
        for (w, h) in [(2560.0, 1440.0), (3440.0, 1440.0), (5120.0, 1440.0), (1440.0, 2560.0), (1280.0, 800.0)] {
            for inches in [7.0, 27.0, 65.0] {
                let l = Look { inches, ..look(w, h, 1.0) };
                let (pw, ph) = l.fit((180.0, 90.0));
                assert!(pw <= 180.01 && ph <= 90.01, "{w}x{h} {inches}");
                assert!((pw / ph - w / h).abs() < 1e-6, "its own proportions");
            }
        }
        let size = |inches| Look { inches, ..look(2560.0, 1440.0, 1.0) }.fit((180.0, 90.0)).0;
        assert!(size(15.0) < size(27.0) && size(27.0) < size(32.0) && size(65.0) == size(40.0));
    }
}
