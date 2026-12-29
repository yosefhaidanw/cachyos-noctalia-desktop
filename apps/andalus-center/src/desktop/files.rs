//! The file manager in small, as each of them really looks: Thunar as Andalus sets it up (a list with
//! colourful folders, the places at the side), Dolphin and GNOME's Files.
use super::{fill, line, mix, rect, Desk, Look, Pen};
use crate::i18n::is_arabic;
use crate::preview;
use gtk::prelude::*;
use std::f64::consts::TAU;

/// Icon (preview::ICONS) and name.
type Entry = (usize, &'static str);

fn places(ar: bool) -> [Entry; 5] {
    if ar { [(0, "المنزل"), (2, "التنزيلات"), (1, "المستندات"), (9, "الموسيقى"), (10, "المهملات")] } else { [(0, "Home"), (2, "Downloads"), (1, "Documents"), (9, "Music"), (10, "Trash")] }
}

fn content(ar: bool) -> [Entry; 8] {
    if ar {
        [(1, "المستندات"), (2, "التنزيلات"), (0, "الأندلس"), (0, "المشاريع"), (7, "قرطبة.jpg"), (8, "رحلة.mp4"), (9, "عود.mp3"), (6, "ملاحظات.txt")]
    } else {
        [(1, "Documents"), (2, "Downloads"), (0, "Andalus"), (0, "Projects"), (7, "Cordoba.jpg"), (8, "Journey.mp4"), (9, "Oud.mp3"), (6, "Notes.txt")]
    }
}

impl Desk {
    pub(super) fn manager(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        match self.files.as_str() {
            "dolphin" => self.dolphin(pen, sn, w, h),
            "nautilus" => self.nautilus(pen, sn, w, h),
            _ => self.thunar(pen, sn, w, h),
        }
    }

    fn px(&self) -> f64 {
        self.ui.1 * 96.0 / 72.0 * 0.92
    }

    /// The bar above, with the window's own title bar; returns where it ends.
    fn titled(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64, k: &Look, title: &str) -> f64 {
        let [win, _, _, _, ink] = self.palette;
        let th = 30.0 + 2.0 * (self.bar.margin - 7.0);
        preview::draw_bar(&sn.append_cairo(&rect(0.0, 0.0, w, h)), &self.bar, (w, h), (win, k.win, ink));
        let (from, to) = preview::title_room(&self.bar, w);
        pen.fit(sn, &pen.text(title, self.px(), true), from + 4.0, th / 2.0, to - from - 8.0, 0.5, ink);
        th
    }

    /// The left end of something in a window `all` wide: in Arabic the contents of a window are
    /// mirrored, its title buttons are not (they stay on the right in every Andalus look).
    pub(super) fn from(&self, all: f64, x: f64, w: f64) -> f64 {
        if is_arabic() { all - x - w } else { x }
    }

    /// A text in its room, mirrored with it ([`Desk::from`]); `at` as in `Pen::fit`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn say(&self, pen: &Pen, sn: &gtk::Snapshot, l: &gtk::pango::Layout, all: f64, x: f64, y: f64, room: f64, at: f64, c: preview::Rgb) {
        pen.fit(sn, l, self.from(all, x, room), y, room, if is_arabic() { 1.0 - at } else { at }, c);
    }

    /// Back, forward and the address, which fills the line.
    fn address(&self, pen: &Pen, sn: &gtk::Snapshot, k: &Look, (x, y, w, t): super::At, path: &str) {
        let mid = y + t / 2.0;
        {
            let cr = sn.append_cairo(&rect(x, y, w, t));
            if is_arabic() {
                cr.translate(2.0 * x + w, 0.0);
                cr.scale(-1.0, 1.0);
            }
            cr.set_line_width(1.5);
            for (i, d) in [-1.0f64, 1.0].into_iter().enumerate() {
                let cx = x + 13.0 + 19.0 * i as f64;
                cr.move_to(cx - 2.2 * d, mid - 4.0);
                cr.line_to(cx + 2.2 * d, mid);
                cr.line_to(cx - 2.2 * d, mid + 4.0);
                cr.set_source_rgba(k.ink.0, k.ink.1, k.ink.2, if i == 0 { 0.85 } else { 0.4 });
                let _ = cr.stroke();
            }
            preview::rounded(&cr, x + 46.0, y + 3.0, w - 46.0 - 34.0, t - 6.0, k.radius.min(7.0));
            fill(&cr, k.ink, 0.08);
            // search
            let sx = x + w - 17.0;
            cr.arc(sx - 1.0, mid - 1.0, 4.0, 0.0, TAU);
            cr.move_to(sx + 2.0, mid + 2.0);
            cr.line_to(sx + 5.5, mid + 5.5);
            cr.set_source_rgba(k.ink.0, k.ink.1, k.ink.2, 0.85);
            let _ = cr.stroke();
        }
        self.say(pen, sn, &pen.text(path, self.px(), false), 2.0 * x + w, x + 55.0, mid, w - 98.0, 0.0, k.ink);
    }

    /// The places at the side, the first one open.
    fn side(&self, pen: &Pen, sn: &gtk::Snapshot, k: &Look, (x, y, w, h): super::At, round: f64) {
        let row = (self.px() + 11.0).max(h / 9.0);
        for (i, (icon, name)) in places(is_arabic()).into_iter().enumerate() {
            let ry = y + 5.0 + row * i as f64;
            if ry + row > y + h {
                break;
            }
            if i == 0 {
                let cr = sn.append_cairo(&rect(x, ry, w, row));
                preview::rounded(&cr, x + 4.0, ry + 1.0, w - 8.0, row - 2.0, round);
                fill(&cr, k.ink, 0.11);
                if round < 6.0 {
                    preview::rounded(&cr, self.from(2.0 * x + w, x + 4.0, 2.6), ry + row * 0.26, 2.6, row * 0.48, 1.3);
                    fill(&cr, k.accent, 1.0);
                }
            }
            let s = (row * 0.62).min(17.0);
            self.icons.draw(sn, icon, self.from(2.0 * x + w, x + 12.0, s), ry + (row - s) / 2.0, s);
            self.say(pen, sn, &pen.text(name, self.px(), false), 2.0 * x + w, x + 18.0 + s, ry + row / 2.0, w - s - 24.0, 0.0, k.ink);
        }
    }

    /// Large icons with their names under them.
    fn grid(&self, pen: &Pen, sn: &gtk::Snapshot, k: &Look, (x, y, w, h): super::At) {
        let cols = ((w / 82.0).floor() as usize).clamp(3, 4);
        let cell = (w - 12.0) / cols as f64;
        let tall = (h - 8.0) / 2.0;
        let s = (tall - self.px() * 1.4 - 10.0).clamp(16.0, 46.0);
        for (i, (icon, name)) in content(is_arabic()).into_iter().take(2 * cols).enumerate() {
            let (cx, cy) = (self.from(2.0 * x + w, x + 6.0 + cell * (i % cols) as f64, cell), y + 4.0 + tall * (i / cols) as f64);
            let top = cy + (tall - s - self.px() * 1.4 - 3.0) / 2.0;
            if i == 0 {
                let cr = sn.append_cairo(&rect(cx, cy, cell, tall));
                preview::rounded(&cr, cx + 2.0, top - 4.0, cell - 4.0, s + self.px() * 1.4 + 10.0, k.radius.min(8.0));
                fill(&cr, k.accent, 0.28);
            }
            self.icons.draw(sn, icon, cx + (cell - s) / 2.0, top, s);
            pen.fit(sn, &pen.text(name, self.px(), false), cx + 3.0, top + s + 3.0 + self.px() * 0.7, cell - 6.0, 0.5, k.ink);
        }
    }

    /// Thunar, set up by data/tasks/thunar-explorer.sh: the colours of what lies in front ([`Desk::front`]) under the title bar
    /// all windows have.
    fn thunar(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        let k = self.front;
        let ar = is_arabic();
        let home = if ar { "المنزل" } else { "Home" };
        let top = self.titled(pen, sn, w, h, &k, home);
        self.address(pen, sn, &k, (2.0, top, w - 4.0, 28.0), home);
        let (y, sw) = (top + 29.0, (w * 0.30).min(130.0));
        let room = h - y - 3.0;
        {
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            // (inside the window's round corners)
            cr.save().ok();
            preview::rounded(&cr, 1.0, 1.0, w - 2.0, h - 2.0, 8.5);
            cr.clip();
            cr.rectangle(self.from(w, sw, w), y, w, h - y);
            fill(&cr, k.view, 1.0);
            cr.restore().ok();
            cr.rectangle(self.from(w, sw - 0.5, 1.0), y, 1.0, room);
            fill(&cr, k.ink, 0.10);
        }
        self.side(pen, sn, &k, (self.from(w, 0.0, sw), y, sw, room), 4.0);
        // the list: one row chosen
        let head = 17.0;
        let x = sw + 10.0;
        let wide = w - x - 8.0;
        self.say(pen, sn, &pen.text(if ar { "الاسم" } else { "Name" }, self.px() * 0.82, false), w, x, y + head / 2.0 + 1.0, wide * 0.5, 0.0, mix(k.ink, k.view, 0.3));
        self.say(pen, sn, &pen.text(if ar { "تاريخ التعديل" } else { "Date modified" }, self.px() * 0.82, false), w, x + wide * 0.62, y + head / 2.0 + 1.0, wide * 0.38, 0.0, mix(k.ink, k.view, 0.3));
        let all = content(ar);
        let n = (((room - head) / 25.0).floor() as usize).clamp(3, all.len());
        let row = (room - head) / n as f64;
        for (i, (icon, name)) in all.into_iter().take(n).enumerate() {
            let ry = y + head + row * i as f64;
            if i == 1 {
                let cr = sn.append_cairo(&rect(0.0, ry, w, row));
                preview::rounded(&cr, self.from(w, sw + 4.0, w - sw - 10.0), ry + 0.5, w - sw - 10.0, row - 1.0, 4.0);
                fill(&cr, k.ink, 0.14);
            }
            let s = (row * 0.84).min(24.0);
            self.icons.draw(sn, icon, self.from(w, x, s), ry + (row - s) / 2.0, s);
            self.say(pen, sn, &pen.text(name, self.px(), false), w, x + s + 6.0, ry + row / 2.0, wide * 0.62 - s - 10.0, 0.0, k.ink);
            self.say(pen, sn, &pen.text(["12/27", "12/26", "12/24", "12/20", "12/19", "12/11", "12/05", "12/01"][i], self.px(), false), w, x + wide * 0.62, ry + row / 2.0, wide * 0.38, 0.0, mix(k.ink, k.view, 0.25));
        }
    }

    /// Dolphin, in the application style and the colour scheme.
    fn dolphin(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        let k = self.app;
        let home = if is_arabic() { "المنزل" } else { "Home" };
        let top = self.titled(pen, sn, w, h, &k, home);
        self.address(pen, sn, &k, (2.0, top, w - 4.0, 28.0), home);
        let (y, sw) = (top + 29.0, (w * 0.29).min(124.0));
        let room = h - y - 3.0;
        {
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            // (inside the window's round corners)
            cr.save().ok();
            preview::rounded(&cr, 1.0, 1.0, w - 2.0, h - 2.0, 8.5);
            cr.clip();
            cr.rectangle(self.from(w, sw, w), y, w, h - y);
            fill(&cr, k.view, 1.0);
            cr.restore().ok();
            cr.rectangle(1.5, y, w - 3.0, 1.0);
            fill(&cr, k.ink, 0.16);
        }
        self.side(pen, sn, &k, (self.from(w, 0.0, sw), y, sw, room), k.radius.clamp(3.0, 5.0));
        self.grid(pen, sn, &k, (self.from(w, sw, w - sw - 2.0), y, w - sw - 2.0, room));
    }

    /// GNOME's Files: its header is its title bar, with the buttons GTK was given.
    fn nautilus(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        let (g, k) = (&self.gtk, self.gtk.look);
        let (head, sw) = (34.0, (w * 0.30).min(128.0));
        let used = 24.0 * self.gtk_bar.1.chars().count() as f64 + 14.0;
        {
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            cr.save().ok();
            preview::rounded(&cr, 0.5, 0.5, w - 1.0, h - 1.0, g.corner);
            cr.clip();
            cr.rectangle(0.0, 0.0, w, h);
            fill(&cr, k.view, 1.0);
            cr.rectangle(self.from(w, 0.0, sw), 0.0, sw, h);
            fill(&cr, mix(k.win, k.ink, 0.05), 1.0);
            cr.restore().ok();
            preview::rounded(&cr, 0.5, 0.5, w - 1.0, h - 1.0, g.corner);
            line(&cr, k.ink, 0.2);
            for (i, c) in self.gtk_bar.1.chars().rev().enumerate() {
                let cx = w - 24.0 * (i as f64 + 0.5) - 6.0;
                cr.arc(cx, head / 2.0, 8.5, 0.0, TAU);
                fill(&cr, k.ink, 0.10);
                preview::sign(&cr, c, cx, head / 2.0, 3.6, k.ink);
            }
            // (mirrored, the buttons are over the places, and the address has its part for itself)
            let path = if is_arabic() { (8.0, w - sw - 16.0) } else { (sw + 8.0, (w - sw - used - 14.0).max(20.0)) };
            preview::rounded(&cr, path.0, 6.0, path.1, head - 12.0, 8.0);
            fill(&cr, k.ink, 0.09);
        }
        let ar = is_arabic();
        let (tx, tw) = if ar { (w - sw + 6.0, sw - used - 4.0) } else { (8.0, sw - 16.0) };
        let l = pen.text(if ar { "الملفات" } else { "Files" }, self.px(), true);
        // (a name that is cut says nothing)
        if f64::from(l.pixel_size().0) <= tw {
            pen.fit(sn, &l, tx, head / 2.0, tw, 0.5, k.ink);
        }
        self.say(pen, sn, &pen.text(if ar { "المنزل" } else { "Home" }, self.px(), true), w, sw + 18.0, head / 2.0, w * 0.3, 0.0, k.ink);
        self.side(pen, sn, &k, (self.from(w, 0.0, sw), head, sw, h - head - 4.0), 7.0);
        self.grid(pen, sn, &k, (self.from(w, sw, w - sw - 2.0), head, w - sw - 2.0, h - head - 6.0));
    }
}
