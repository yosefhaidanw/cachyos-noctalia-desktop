//! The fonts a widget of one's own page can have: those installed on the computer, the ones that
//! look good as a clock or a note first. A widget keeps the font's name; where that font is not
//! installed (a page from somebody else), Pango takes the widget's usual one.
use gtk::{pango, prelude::*};
use std::cell::RefCell;

/// First in the list, when installed: by their look, Latin ones and those with Arabic mixed as
/// they are met.
const PICKS: &[&str] = &[
    "Outfit", "Poppins", "Bebas Neue", "Oswald", "Anton", "Space Grotesk", "Quicksand", "Comfortaa",
    "Cairo", "Tajawal", "Readex Pro", "Changa", "El Messiri", "Marhey", "Lemonada", "IBM Plex Sans Arabic",
    "Reem Kufi", "Noto Kufi Arabic", "Lalezar", "Rakkas", "Aref Ruqaa", "Gulzar", "Noto Nastaliq Urdu", "Amiri", "Kitab", "Noto Naskh Arabic",
    "Playfair Display", "Cinzel", "Abril Fatface", "Noto Serif Display",
    "Smooch", "Pacifico", "Caveat", "Dancing Script", "Great Vibes", "Permanent Marker",
    "Orbitron", "Audiowide", "Righteous", "Bungee", "Monoton", "Major Mono Display", "Press Start 2P", "VT323",
];

/// A font of one's choice instead of a widget's own.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Own {
    /// "" = the widget's
    pub family: String,
    pub weight: Option<pango::Weight>,
}

impl Own {
    pub fn of(family: &str, weight: &str) -> Own {
        let weight = match weight {
            "light" => Some(pango::Weight::Light),
            "normal" => Some(pango::Weight::Normal),
            "medium" => Some(pango::Weight::Medium),
            "bold" => Some(pango::Weight::Bold),
            "black" => Some(pango::Weight::Heavy),
            _ => None,
        };
        Own { family: if is_name(family) { family.into() } else { String::new() }, weight }
    }

    /// The description `font` with one's own family before its families, and one's own weight.
    pub fn over(&self, font: &str) -> pango::FontDescription {
        let mut fd = pango::FontDescription::from_string(font);
        if !self.family.is_empty() {
            let rest = fd.family().map(|f| format!(",{f}")).unwrap_or_default();
            fd.set_family(&format!("{}{rest}", self.family));
        }
        if let Some(w) = self.weight {
            fd.set_weight(w);
        }
        fd
    }

    /// For the keys of what is kept laid out.
    pub fn key(&self) -> String {
        format!("{}{:?}", self.family, self.weight)
    }
}

/// Could this be a font's name? (it may come in a file from somebody else)
pub fn is_name(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= 60 && s.chars().all(|c| c.is_alphanumeric() || " -_.+&'".contains(c))
}

/// Not for words or a clock: symbols, the many Noto fonts of one script each, the doubles of the
/// Nerd fonts, and the desktop's own bitmap fonts.
fn left_out(n: &str) -> bool {
    let noto = n.strip_prefix("Noto ").is_some_and(|r| {
        !["Sans", "Serif", "Sans Mono", "Sans Display", "Serif Display", "Kufi Arabic", "Naskh Arabic", "Naskh Arabic UI", "Nastaliq Urdu", "Sans Arabic", "Sans Arabic UI", "Rashi Hebrew", "Sans Symbols"].contains(&r) || r.contains("Symbols") || r.contains("Rashi")
    });
    let has = |w: &[&str]| w.iter().any(|w| n.contains(w));
    noto || !is_name(n) || has(&["Symbol", "Emoji", "Awesome", "Icons", "Nerd Font Mono", "Nerd Font Propo", ".pcf", "Dingbats", "MathJax", "KaTeX", "Math", "Estrangelo", "Syriac", "Tibeb", "Webdings", "Wingdings", "Powerline"])
}

/// The names in the list's order: the picks that are there, then the others by name.
fn ordered(mut all: Vec<String>) -> Vec<String> {
    all.retain(|n| !left_out(n));
    all.sort_by_key(|n| (PICKS.iter().position(|p| *p == n).unwrap_or(PICKS.len()), n.to_lowercase()));
    all.dedup();
    all
}

thread_local!(static ALL: RefCell<Vec<String>> = const { RefCell::new(vec![]) });

/// The installed ones that have digits and letters (read once: hundreds of files).
pub fn installed(w: &gtk::Widget) -> Vec<String> {
    if ALL.with(|a| a.borrow().is_empty()) {
        let cx = w.pango_context();
        let names = ordered(cx.list_families().iter().map(|f| f.name().to_string()).collect());
        let good = names.into_iter().filter(|n| has(&cx, n, &['0', '8']) && (has(&cx, n, &['A', 'e']) || arabic(&cx, n))).collect();
        ALL.with(|a| a.replace(good));
    }
    ALL.with(|a| a.borrow().clone())
}

fn has(cx: &pango::Context, family: &str, of: &[char]) -> bool {
    let mut fd = pango::FontDescription::new();
    fd.set_family(family);
    fd.set_size(12 * pango::SCALE);
    let Some(font) = cx.load_font(&fd) else { return false };
    let c = font.coverage(&pango::Language::default());
    of.iter().all(|x| c.get(*x as i32) == pango::CoverageLevel::Exact)
}

pub fn arabic(cx: &pango::Context, family: &str) -> bool {
    has(cx, family, &['ا', 'ب', 'ي'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ones_own_goes_before_the_usual_ones() {
        let o = Own::of("Bebas Neue", "");
        let fd = o.over("Inter Display, Noto Sans Arabic Bold");
        assert_eq!(fd.family().as_deref(), Some("Bebas Neue,Inter Display,Noto Sans Arabic"));
        assert_eq!(fd.weight(), pango::Weight::Bold);
        assert_eq!(Own::of("", "light").over("Inter Display Bold").weight(), pango::Weight::Light);
        assert_eq!(Own::default().over("Smooch").family().as_deref(), Some("Smooch"));
    }

    #[test]
    fn a_name_is_only_a_name() {
        for n in ["Outfit", "Press Start 2P", "Reem Kufi", "خط الثلث"] {
            assert!(is_name(n), "{n}");
        }
        for n in ["", "  ", "a,b", "url(http://x)", "a\nb", "x: y;", "/etc/passwd", &"a".repeat(61)] {
            assert!(!is_name(n), "{n}");
        }
        assert_eq!(Own::of("a,b", ""), Own::default());
    }

    #[test]
    fn the_good_ones_first_and_no_symbols() {
        let l = ordered(["Zed", "Noto Sans Gothic", "Noto Color Emoji", "Cairo", "abel", "Outfit", "Zed", "FontAwesome", "Noto Sans Arabic"].map(String::from).to_vec());
        assert_eq!(l, ["Outfit", "Cairo", "abel", "Noto Sans Arabic", "Zed"]);
    }
}
