//! A desktop in small, drawn from the options of the look: a window with its buttons, colours,
//! icons and fonts, a terminal, the taskbar and the pointer. Nothing in it lies on top of anything
//! else. And the samples of the fonts, also of those that are not installed (pre-rendered lines).
use crate::lookdata::{Asset, LookCtx};
use crate::pic::Pic;
use crate::preview::{self, Bar, Rgb, Style, TermLook, ICONS};
use andalus_core::tweaks::Tweak;
use gtk::prelude::*;
use gtk::{cairo, gdk, graphene, pango};
use std::cell::RefCell;
use std::collections::HashMap;

/// The height the desktop is drawn for.
const H: f64 = 300.0;
/// The height a font's sample is drawn for.
const SAMPLE_H: f64 = 92.0;

const INK: &str = "#2b1d12";
const PAPER: &str = "#fffaf1";

/// The icons of a theme.
enum Icons {
    Theme(gtk::IconTheme),
    /// the pre-rendered row of a theme that is not installed
    Row(gdk::Texture),
    None,
}

/// Where the icons of `preview::ICONS` are in the pre-rendered row (two times as large).
const ROW_STEP: f32 = 84.0;
const ROW_ICON: f32 = 64.0;

impl Icons {
    fn of(lc: &LookCtx, theme: &str) -> Icons {
        thread_local! { static THEMES: RefCell<HashMap<String, gtk::IconTheme>> = RefCell::default(); }
        if theme.is_empty() {
            return Icons::None;
        }
        if lc.has_icons(theme) || lc.force_live {
            return Icons::Theme(THEMES.with_borrow_mut(|m| {
                m.entry(theme.to_string())
                    .or_insert_with(|| {
                        let t = gtk::IconTheme::new();
                        t.set_theme_name(Some(theme));
                        t
                    })
                    .clone()
            }));
        }
        preview::asset_texture(lc, &preview::asset_path("icons", theme)).map_or(Icons::None, Icons::Row)
    }

    fn draw(&self, sn: &gtk::Snapshot, i: usize, x: f64, y: f64, size: f64) {
        sn.save();
        sn.translate(&graphene::Point::new(x as f32, y as f32));
        match self {
            Icons::Theme(t) => {
                let (name, other) = ICONS[i % ICONS.len()];
                // (from a size that is drawn with all its details)
                let p = t.lookup_icon(name, other, 48, 2, gtk::TextDirection::Ltr, gtk::IconLookupFlags::empty());
                p.snapshot(sn, size, size);
            }
            Icons::Row(t) => {
                let k = size as f32 / ROW_ICON;
                sn.push_clip(&graphene::Rect::new(0.0, 0.0, size as f32, size as f32));
                sn.append_texture(t, &graphene::Rect::new(-(i as f32) * ROW_STEP * k, 0.0, t.width() as f32 * k, t.height() as f32 * k));
                sn.pop();
            }
            Icons::None => {}
        }
        sn.restore();
    }
}

/// The desktop as the chosen options make it.
pub struct Mock {
    bar: Bar,
    palette: Vec<Rgb>,
    ui: (String, f64),
    mono: String,
    arabic: String,
    icons: Icons,
    pointer: Option<(gdk::Texture, f64)>,
    term: TermLook,
    blur: bool,
    dock: bool,
}

fn value(t: Option<&Tweak>, k: &str) -> Option<String> {
    t.and_then(|t| t.preview.as_ref()).and_then(|p| p.values.get(k).cloned())
}

impl Mock {
    /// `pick`: the option of a group; `by_hand`: a font or theme that was set without Andalus.
    pub fn new<'a>(lc: &LookCtx, pick: impl Fn(&str) -> Option<&'a Tweak>, by_hand: impl Fn(&str) -> Option<String>) -> Mock {
        let one = |group: &str, key: &str| value(pick(group), key).or_else(|| by_hand(group));
        let style = if value(pick("decoration"), "theme").as_deref() == Some("Breeze") { Style::Breeze } else { Style::from(&value(pick("klassy-style"), "style").unwrap_or_default()) };
        let bar = Bar {
            left: value(pick("button-layout"), "left").unwrap_or_else(|| "M".into()),
            right: value(pick("button-layout"), "right").unwrap_or_else(|| "IAX".into()),
            style,
            margin: value(pick("titlebar-height"), "margin").and_then(|m| m.parse().ok()).unwrap_or(7.0),
        };
        let scheme = value(pick("colors"), "scheme").unwrap_or_else(|| "BreezeDark".into());
        let palette = preview::palette_of(lc, &scheme).or_else(|| preview::known_palette("BreezeDark")).unwrap_or_default().into_iter().map(preview::rgb).collect();
        let size = value(pick("cursor-size"), "size").and_then(|s| s.parse().ok()).unwrap_or(24u32);
        let pointer = one("cursor", "theme").or_else(|| lc.current_cursor.clone()).and_then(|t| lc.cursors.get(&t)).and_then(|r| r.first()).and_then(|i| preview::nearest(i, size)).map(|c| (preview::cursor_texture(c), f64::from(size)));
        // the terminal's options are three groups
        let mut look = std::collections::BTreeMap::new();
        for g in ["terminal-opacity", "terminal-padding", "terminal-theme"] {
            if let Some(p) = pick(g).and_then(|t| t.preview.as_ref()) {
                look.extend(p.values.clone());
            }
        }
        Mock {
            bar,
            palette,
            ui: (one("ui-font", "family").unwrap_or_else(|| "Noto Sans".into()), value(pick("ui-font-size"), "size").and_then(|s| s.parse().ok()).unwrap_or(10.0)),
            mono: one("mono-font", "family").unwrap_or_else(|| "monospace".into()),
            arabic: one("arabic-font", "family").unwrap_or_else(|| "sans-serif".into()),
            icons: Icons::of(lc, &one("icons", "theme").unwrap_or_default()),
            pointer,
            term: TermLook::of(&look),
            blur: value(pick("translucency"), "strength").as_deref() != Some("0"),
            dock: style == Style::Circles,
        }
    }

    pub fn pic(self) -> Pic {
        Pic::free(Box::new(move |sn, of, w, h| self.draw(sn, of, w, h)), H)
    }

    fn draw(&self, sn: &gtk::Snapshot, of: &gtk::Widget, w: f64, h: f64) {
        let [win, view, _, sel, ink] = self.palette[..] else { return };
        let all = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
        let (edge, gap, task) = (16.0, 14.0, if self.dock { 38.0 } else { 32.0 });
        let high = h - edge - gap - task;
        let files = ((w - 2.0 * edge - gap) * 0.62).round();
        let (tx, tw) = (edge + files + gap, w - 2.0 * edge - gap - files);
        let cr = sn.append_cairo(&all);
        preview::backdrop(&cr, w, h);
        preview::draw_window(&cr, &self.bar, (edge, edge, files, high), None, (win, view, ink));
        // the terminal, through which the desk is seen
        let (bg, fg, prompt, accent) = preview::term_palette(&self.term.theme);
        preview::rounded(&cr, tx, edge, tw, high, 9.0);
        cr.set_source_rgba(bg.0, bg.1, bg.2, self.term.opacity);
        let _ = cr.fill();
        // the taskbar, or a dock
        let icons = 5.0 * 30.0;
        if self.dock {
            preview::rounded(&cr, (w - icons) / 2.0 - 10.0, h - task, icons + 14.0, task - 6.0, 9.0);
        } else {
            cr.rectangle(0.0, h - task, w, task);
        }
        cr.set_source_rgba(win.0, win.1, win.2, if self.blur { 0.88 } else { 1.0 });
        let _ = cr.fill();
        // the window's own part, over the lines that draw_window hints at
        let th = 30.0 + 2.0 * (self.bar.margin - 7.0);
        let (x0, y0) = (edge + 1.0, edge + th);
        cr.rectangle(x0 + 5.0, y0 + 4.0, files - 12.0, high - th - 10.0);
        cr.set_source_rgb(view.0, view.1, view.2);
        let _ = cr.fill();
        let ar = crate::i18n::is_arabic();
        let names: [(usize, &str); 6] =
            if ar { [(1, "المستندات"), (2, "التنزيلات"), (7, "الصور"), (9, "الموسيقى"), (8, "Videos"), (6, "Notes")] } else { [(1, "Documents"), (2, "Downloads"), (7, "Pictures"), (9, "Music"), (8, "فيديو"), (6, "ملاحظات")] };
        let size = self.ui.1 * 96.0 / 72.0;
        // a button at the end, in the colour of what is selected
        let foot = size + 26.0;
        let (cw, ch) = ((files - 16.0) / 3.0, (high - th - 8.0 - foot) / 2.0);
        let at = |i: usize| (x0 + 7.0 + (i % 3) as f64 * cw, y0 + 5.0 + (i / 3) as f64 * ch);
        let (sx, sy) = at(0);
        preview::rounded(&cr, sx + 2.0, sy, cw - 4.0, ch - 3.0, 5.0);
        cr.set_source_rgba(sel.0, sel.1, sel.2, 0.30);
        let _ = cr.fill();
        let (bw, bh) = (size * 5.4, size + 11.0);
        let (bx, by) = (x0 + files - 12.0 - bw, edge + high - 9.0 - bh);
        preview::rounded(&cr, bx, by, bw, bh, 5.0);
        cr.set_source_rgb(sel.0, sel.1, sel.2);
        let _ = cr.fill();
        drop(cr);

        let write = |t: &str, px: f64, bold: bool, mono: bool| {
            let l = of.create_pango_layout(Some(t));
            let mut f = pango::FontDescription::new();
            let is_ar = t.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
            f.set_family(if mono { &self.mono } else if is_ar { &self.arabic } else { &self.ui.0 });
            f.set_absolute_size(px * f64::from(pango::SCALE));
            if bold {
                f.set_weight(pango::Weight::Semibold);
            }
            l.set_font_description(Some(&f));
            l
        };
        let put = |l: &pango::Layout, x: f64, y: f64, c: Rgb| {
            sn.save();
            sn.translate(&graphene::Point::new(x as f32, y as f32));
            sn.append_layout(l, &gdk::RGBA::new(c.0 as f32, c.1 as f32, c.2 as f32, 1.0));
            sn.restore();
        };
        // cut at `room`, in the middle of it
        let middle = |l: &pango::Layout, x: f64, y: f64, room: f64, c: Rgb| {
            if f64::from(l.pixel_size().0) > room {
                l.set_ellipsize(pango::EllipsizeMode::End);
                l.set_width((room * f64::from(pango::SCALE)) as i32);
            }
            put(l, x + (room - f64::from(l.pixel_size().0)) / 2.0, y - f64::from(l.pixel_size().1) / 2.0, c);
        };
        let (from, to) = preview::title_room(&self.bar, files);
        middle(&write(if ar { "ملفاتي" } else { "Files" }, size, true, false), edge + from + 4.0, edge + th / 2.0, to - from - 8.0, ink);
        let pic = (ch - size - 24.0).clamp(18.0, 44.0);
        for (i, (icon, name)) in names.iter().enumerate() {
            let (x, y) = at(i);
            self.icons.draw(sn, *icon, x + (cw - pic) / 2.0, y + 7.0, pic);
            middle(&write(name, size, false, false), x + 4.0, y + pic + 9.0 + size * 0.75, cw - 8.0, ink);
        }
        let on_sel = if sel.0 * 0.3 + sel.1 * 0.59 + sel.2 * 0.11 > 0.62 { (0.08, 0.09, 0.1) } else { (1.0, 1.0, 1.0) };
        middle(&write(if ar { "فتح" } else { "Open" }, size, true, false), bx, by + bh / 2.0, bw, on_sel);
        // a few lines of code
        let pad = 4.0 + self.term.padding;
        let (px, mut y) = (11.5, edge + pad);
        sn.push_clip(&graphene::Rect::new(tx as f32, edge as f32, (tw - pad / 2.0) as f32, high as f32));
        for (t, c) in [("~ > ls", prompt), ("notes.md  src", fg), ("~ > cat main.rs", prompt), ("fn main() {", accent), ("  if a != b {", fg), ("    run(0O, 1l)", fg), ("  }", fg), ("}", accent), ("~ >", prompt)] {
            let l = write(t, px, false, true);
            if y + f64::from(l.pixel_size().1) > edge + high - pad {
                break;
            }
            put(&l, tx + pad, y, c);
            y += px * 1.62;
        }
        sn.pop();
        for i in 0..5usize {
            let s = 20.0;
            self.icons.draw(sn, [0, 4, 3, 5, 6][i], (w - icons) / 2.0 + i as f64 * 30.0 + 2.0, h - task + ((if self.dock { task - 6.0 } else { task }) - s) / 2.0, s);
        }
        if !self.dock {
            let l = write("10:08", size, false, false);
            let (lw, lh) = l.pixel_size();
            put(&l, w - 14.0 - f64::from(lw), h - task / 2.0 - f64::from(lh) / 2.0, ink);
        }
        if let Some((t, s)) = &self.pointer {
            // beside the button it is about to press, in the free part of the line
            let k = s / f64::from(t.height()).max(1.0);
            let (pw, ph) = (f64::from(t.width()) * k, *s);
            sn.append_texture(t, &graphene::Rect::new((bx - pw - 8.0) as f32, (by + bh - ph.min(bh + 6.0)) as f32, pw as f32, ph as f32));
        }
    }
}

// --------------------------------------------------------------------------------- font samples

/// The blank column nearest to `at` (a part of the width): where a line can be cut between words.
fn cut(a: &Asset, at: f64) -> u32 {
    let (w, h, bpp) = (a.width as usize, a.height as usize, if a.alpha { 4 } else { 3 });
    let want = (at * w as f64) as usize;
    let blank = |x: usize| a.alpha && (0..h).all(|y| a.pixels[(y * w + x) * bpp + 3] < 8);
    let wide = |x: usize| x >= 3 && x + 3 < w && (x - 3..=x + 3).all(blank);
    (0..w / 8).flat_map(|d| [want.saturating_sub(d), want + d]).find(|x| wide(*x)).unwrap_or(want) as u32
}

/// A font on a sheet of paper: a few letters large, or the beginning of its pre-rendered line.
pub fn font(lc: &LookCtx, family: &str, sample: &str) -> Pic {
    let arabic = sample == "arabic";
    let text = match sample {
        "code" => "{ } =>",
        "arabic" => "أبجد هوز",
        _ => "Aa Bb 12",
    };
    let line = (!lc.has_font(family) && !lc.force_live).then(|| preview::asset_path("fonts", family)).and_then(|p| Some((preview::asset_texture(lc, &p)?, lc.assets.get(&p)?)));
    // (the line, from and to where)
    let line = line.map(|(t, a)| if arabic { (t, cut(a, 0.555), a.width) } else { (t, 0, cut(a, if sample == "code" { 0.27 } else { 0.385 })) });
    let family = family.to_string();
    Pic::free(
        Box::new(move |sn, of, w, h| {
            let (x, y, pw, ph) = (12.0, 11.0, w - 24.0, h - 22.0);
            let cr: cairo::Context = sn.append_cairo(&graphene::Rect::new(0.0, 0.0, w as f32, h as f32));
            preview::rounded(&cr, x, y, pw, ph, 6.0);
            let c = crate::theme::rgba(PAPER);
            cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
            let _ = cr.fill();
            drop(cr);
            sn.save();
            if let Some((t, from, to)) = &line {
                let (tw, th) = (f64::from(to - from), f64::from(t.height()));
                let k = ((pw - 16.0) / tw).min((ph - 16.0) / th);
                sn.translate(&graphene::Point::new((x + (pw - tw * k) / 2.0) as f32, (y + (ph - th * k) / 2.0) as f32));
                sn.push_clip(&graphene::Rect::new(0.0, 0.0, (tw * k) as f32, (th * k) as f32));
                sn.append_scaled_texture(t, gtk::gsk::ScalingFilter::Trilinear, &graphene::Rect::new((-f64::from(*from) * k) as f32, 0.0, (f64::from(t.width()) * k) as f32, (th * k) as f32));
                sn.pop();
            } else {
                let l = of.create_pango_layout(Some(text));
                let mut f = pango::FontDescription::new();
                f.set_family(&family);
                f.set_absolute_size(30.0 * f64::from(pango::SCALE));
                l.set_font_description(Some(&f));
                let (lw, lh) = l.pixel_size();
                let k = ((pw - 14.0) / f64::from(lw)).min((ph - 6.0) / f64::from(lh)).min(1.25);
                sn.translate(&graphene::Point::new((x + (pw - f64::from(lw) * k) / 2.0) as f32, (y + (ph - f64::from(lh) * k) / 2.0) as f32));
                sn.scale(k as f32, k as f32);
                sn.append_layout(&l, &crate::theme::rgba(INK));
            }
            sn.restore();
        }),
        SAMPLE_H,
    )
}

/// An option's picture on its card.
pub fn option(lc: &LookCtx, t: &Tweak, tweaks: &[Tweak]) -> Pic {
    let kind = t.preview.as_ref().map(|p| p.kind.as_str()).unwrap_or("");
    let v = |k: &str| value(Some(t), k).unwrap_or_default();
    match kind {
        "font" => font(lc, &v("family"), &v("sample")),
        "icons" => {
            let i = Icons::of(lc, &v("theme"));
            Pic::free(
                Box::new(move |sn, _, w, h| {
                    // eight in two lines, or six where it is narrow
                    let n = if w < 165.0 { 3 } else { 4 };
                    let (s, gap) = (32.0, 10.0);
                    let (x, y) = ((w - n as f64 * (s + gap) + gap) / 2.0, (h - 2.0 * s - gap) / 2.0);
                    for k in 0..2 * n {
                        i.draw(sn, [0, 3, 4, 5, 6, 7, 8, 9][k], x + (k % n) as f64 * (s + gap), y + (k / n) as f64 * (s + gap), s);
                    }
                }),
                SAMPLE_H,
            )
        }
        "font-size" => {
            let family = preview::ui_family(lc, tweaks);
            let px = v("size").parse::<f64>().unwrap_or(10.0) * 96.0 / 72.0 * 1.7;
            Pic::free(
                Box::new(move |sn, of, w, h| {
                    let l = of.create_pango_layout(Some("Aa أبجد"));
                    let mut f = pango::FontDescription::new();
                    f.set_family(&family);
                    f.set_absolute_size(px * f64::from(pango::SCALE));
                    l.set_font_description(Some(&f));
                    let (lw, lh) = l.pixel_size();
                    let cr = sn.append_cairo(&graphene::Rect::new(0.0, 0.0, w as f32, h as f32));
                    preview::rounded(&cr, 12.0, 11.0, w - 24.0, h - 22.0, 6.0);
                    let c = crate::theme::rgba(PAPER);
                    cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
                    let _ = cr.fill();
                    drop(cr);
                    sn.save();
                    sn.translate(&graphene::Point::new(((w - f64::from(lw)) / 2.0) as f32, ((h - f64::from(lh)) / 2.0) as f32));
                    sn.append_layout(&l, &crate::theme::rgba(INK));
                    sn.restore();
                }),
                SAMPLE_H,
            )
        }
        _ => {
            if let Some(p) = preview::painter(lc, t, tweaks) {
                return Pic::paint_for(Box::new(move |cr, w, h| p(cr, w, h)), SAMPLE_H);
            }
            match preview::card_preview(lc, t, tweaks) {
                Some((w, _)) => Pic::around(&w, 160.0, SAMPLE_H),
                None => Pic::tweak("", None, "studio-applications-graphics-symbolic"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_between_words() {
        // two words of 40 columns with 8 blank ones between
        let (w, h) = (88usize, 2usize);
        let mut pixels = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in (0..40).chain(48..88) {
                pixels[(y * w + x) * 4 + 3] = 255;
            }
        }
        let a = Asset { width: w as u32, height: h as u32, alpha: true, pixels };
        let x = cut(&a, 0.45);
        assert!((43..=44).contains(&x), "{x}");
    }
}
