//! A ready look on its small card: one window and the taskbar, close by. What sets the looks apart
//! (the buttons, the folders, the taskbar) is large; nothing is written in a size nobody can read.
use super::{fill, glass_edge, lift, mix, node, on, rect, shift, At, Desk, Node, Pen};
use crate::preview;
use gtk::prelude::*;

/// The height the card is drawn for.
pub(super) const HIGH: f64 = 150.0;
/// How large the taskbar and the window are beside the ones of the large desktop ([`super::H`]).
const BAR: f64 = 0.66;
const WINDOW: f64 = 1.08;

impl Desk {
    pub(super) fn close_by(&self, pen: &Pen, sn: &gtk::Snapshot, w: f64, h: f64) {
        let paper = self.paper(pen, w, h);
        if let Some(p) = &paper {
            sn.append_node(p);
        }
        let (fx, fy, fw, fh) = {
            let (x, y, a, b) = self.free(w / BAR, h / BAR);
            (x * BAR, y * BAR, a * BAR, b * BAR)
        };
        let at = ((fx + fw * 0.13).round(), (fy + fh * 0.10).round(), (fw * 0.74).round(), (fh * 0.80).round());
        lift(sn, at, 10.0);
        if let Some(n) = node(|sn| self.little(sn, at.2, at.3)) {
            shift(sn, &n, at.0, at.1);
        }
        glass_edge(sn, at, 9.0 * WINDOW, self.palette[4]);
        let back: Option<Node> = paper.and_then(|p| {
            node(|sn| {
                sn.scale((1.0 / BAR) as f32, (1.0 / BAR) as f32);
                sn.append_node(&p);
            })
        });
        sn.save();
        sn.scale(BAR as f32, BAR as f32);
        self.foot(pen, sn, back.as_ref(), w / BAR, h / BAR);
        sn.restore();
    }

    /// A window with folders and a button in it.
    fn little(&self, sn: &gtk::Snapshot, w: f64, h: f64) {
        let [win, view, _, accent, ink] = self.palette;
        let top = (30.0 + 2.0 * (self.bar.margin - 7.0)) * WINDOW;
        {
            let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
            cr.scale(WINDOW, WINDOW);
            preview::draw_bar(&cr, &self.bar, (w / WINDOW, h / WINDOW), (win, view, ink));
        }
        let (room, pad) = (h - top, 11.0);
        let s = (room * 0.44).min((w - 2.0 * pad) / 4.2);
        let step = (w - 2.0 * pad - s) / 3.0;
        // (a folder, downloads, a picture, music: what every theme draws in its own way)
        for (i, icon) in [0, 2, 7, 9].into_iter().enumerate() {
            self.icons.draw(sn, icon, self.from(w, pad + step * i as f64, s), top + room * 0.12, s);
        }
        let cr = sn.append_cairo(&rect(0.0, 0.0, w, h));
        let (y, t) = (top + room * 0.70, room * 0.17);
        let (long, r) = (w * 0.27, self.app.radius.min(t / 2.0));
        let stone = |(x, y, bw, bh): At, c, r| {
            preview::rounded(&cr, self.from(w, x, bw), y, bw, bh, r);
            fill(&cr, c, 1.0);
        };
        stone((w - pad - long, y, long, t), accent, r);
        stone((w - pad - long * 0.72, y + t / 2.0 - 1.2, long * 0.44, 2.4), on(accent), 1.2);
        stone((pad, y + t * 0.18, w * 0.38, 2.6), mix(view, ink, 0.45), 1.3);
        stone((pad, y + t * 0.66, w * 0.25, 2.6), mix(view, ink, 0.28), 1.3);
    }
}
