//! The pictures on the cards of the look's options: each shows what its option alone changes. The
//! samples of the fonts, also of those that are not installed (pre-rendered lines), and the icons.
use crate::lookdata::{Asset, LookCtx};
use crate::pic::Pic;
use crate::preview::{self, ICONS};
use andalus_core::tweaks::Tweak;
use gtk::prelude::*;
use gtk::{cairo, gdk, graphene, pango};
use std::cell::RefCell;
use std::collections::HashMap;

/// The height a font's sample is drawn for.
const SAMPLE_H: f64 = 92.0;

const INK: [&str; 4] = ["#2b1d12", "#2b1d12", "#131316", "#121411"];
const PAPER: [&str; 4] = ["#fffaf1", "#fffaf1", "#e6e2e2", "#e1e5dd"];

/// The icons of a theme.
pub enum Icons {
    Theme(gtk::IconTheme),
    /// the pre-rendered row of a theme that is not installed
    Row(gdk::Texture),
    None,
}

/// Where the icons of `preview::ICONS` are in the pre-rendered row (two times as large).
const ROW_STEP: f32 = 84.0;
const ROW_ICON: f32 = 64.0;

impl Icons {
    pub fn of(lc: &LookCtx, theme: &str) -> Icons {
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

    pub fn draw(&self, sn: &gtk::Snapshot, i: usize, x: f64, y: f64, size: f64) {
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

pub fn value(t: Option<&Tweak>, k: &str) -> Option<String> {
    t.and_then(|t| t.preview.as_ref()).and_then(|p| p.values.get(k).cloned())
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
            let c = crate::theme::rgba(crate::theme::look().of(PAPER));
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
                sn.append_layout(&l, &crate::theme::rgba(crate::theme::look().of(INK)));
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
                    let c = crate::theme::rgba(crate::theme::look().of(PAPER));
                    cr.set_source_rgb(c.red().into(), c.green().into(), c.blue().into());
                    let _ = cr.fill();
                    drop(cr);
                    sn.save();
                    sn.translate(&graphene::Point::new(((w - f64::from(lw)) / 2.0) as f32, ((h - f64::from(lh)) / 2.0) as f32));
                    sn.append_layout(&l, &crate::theme::rgba(crate::theme::look().of(INK)));
                    sn.restore();
                }),
                SAMPLE_H,
            )
        }
        _ => {
            match kind {
                "cursor" => {
                    let p = preview::pointers(lc, &v("theme"));
                    if !p.is_empty() {
                        return crate::desktop::pointer_card(p);
                    }
                }
                "bar" | "files" => return crate::desktop::option_card(lc, t, tweaks),
                "blur" => return crate::desktop::blur_card(&v("strength")),
                "animation" => return crate::desktop::minimize_card(v("effect") == "magiclamp"),
                "plasma" => return crate::desktop::plasma_card(&preview::style_look("plasma", "", &v("theme"), &preview::in_use(lc, tweaks))),
                _ => {}
            }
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
