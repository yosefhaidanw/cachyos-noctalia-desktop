//! The app's colour sets (the owner's six), each for a dark and a light window, and the CSS that puts
//! the chosen one over the tokens of style.css. Heat and warning colours keep their meaning in
//! every set. The machine's drawing has its own table (stage/).
use gtk::gdk;
use std::cell::RefCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Palette {
    #[default]
    Glass,
    Sand,
    Mute,
    Rose,
    Olive,
    Copper,
}

/// One set for one brightness. `g0` the darkest ground, `g1` the window, `g2` cards, `g3` tracks.
#[derive(Debug, Clone, Copy)]
pub struct Colors {
    pub g0: &'static str,
    pub g1: &'static str,
    pub g2: &'static str,
    pub g3: &'static str,
    pub ink: &'static str,
    pub ink2: &'static str,
    pub ink3: &'static str,
    pub hair: &'static str,
    pub acc: &'static str,
    pub acc_ink: &'static str,
    pub acc_soft: &'static str,
    pub need: &'static str,
    pub need_soft: &'static str,
    pub need_ink: &'static str,
    pub well: &'static str,
    pub hot: &'static str,
    pub warm: &'static str,
    pub line: &'static str,
}

const fn c(v: [&'static str; 18]) -> Colors {
    Colors { g0: v[0], g1: v[1], g2: v[2], g3: v[3], ink: v[4], ink2: v[5], ink3: v[6], hair: v[7], acc: v[8], acc_ink: v[9], acc_soft: v[10], need: v[11], need_soft: v[12], need_ink: v[13], well: v[14], hot: v[15], warm: v[16], line: v[17] }
}

/// (dark, light), in the order of [`Palette::ALL`].
const COLORS: [(Colors, Colors); 6] = [
    (
        c(["#0a1115", "#101b21", "#17262e", "#203540", "#e9f1f3", "#a5b9c0", "#7f979f", "#ffffff17", "#a9dde2", "#08181c", "#a9dde21f", "#f2b765", "#f2b7651f", "#1d1203", "#0b151a", "#ec9560", "#e6b277", "#8fb0ba"]),
        c(["#dfe7ea", "#eaf0f2", "#f8fbfb", "#cfdbdf", "#0e2129", "#40565f", "#526871", "#0e212922", "#0c5f6d", "#f4fbfb", "#0c5f6d17", "#8a4b00", "#8a4b0014", "#fff8ee", "#cddade", "#bd5a22", "#b06f1c", "#2f5564"]),
    ),
    (
        c(["#0f1329", "#191d34", "#242944", "#323857", "#f4efe7", "#c6bcac", "#afa390", "#ffffff1a", "#e8d1a8", "#1f1401", "#e8d1a822", "#ffaa6f", "#ffaa6f22", "#241104", "#11142b", "#f98455", "#e6b374", "#c2ae8e"]),
        c(["#e5dbcb", "#efe5d5", "#f9f3e9", "#d5cbb9", "#181d2f", "#494f63", "#515870", "#181d2f24", "#334190", "#f9fafe", "#33419019", "#8e421b", "#8e421b18", "#fef9f7", "#d5cbb9", "#ba451c", "#b57727", "#3d4b86"]),
    ),
    (
        c(["#0b0b0c", "#141516", "#202021", "#2e2f30", "#eef0f3", "#bcbec0", "#a3a5a7", "#ffffff1a", "#eeeef0", "#151617", "#eeeef022", "#f0b55d", "#f0b55d22", "#201301", "#0c0d0e", "#f98455", "#e6b374", "#afb1b4"]),
        c(["#e2e3e3", "#eceded", "#fafafa", "#d2d2d3", "#1d1e20", "#4e5053", "#58595c", "#1d1e2024", "#262628", "#f8fafe", "#26262819", "#8c4411", "#8c441118", "#fff9f5", "#d2d2d3", "#ba451c", "#b57727", "#4e5053"]),
    ),
    (
        c(["#22080c", "#2d1216", "#3c1d21", "#4f2a2f", "#f8eded", "#cdb8b8", "#b79d9d", "#ffffff1a", "#ffbfb8", "#250e0d", "#ffbfb822", "#e6ba5a", "#e6ba5a22", "#1e1400", "#24090e", "#f98455", "#e6b374", "#cfa5a5"]),
        c(["#ece0de", "#f6e9e8", "#fef9f8", "#ddcfcd", "#2c171b", "#61484c", "#6e5055", "#2c171b24", "#96233f", "#fef8f9", "#96233f19", "#824c01", "#824c0118", "#fef9f5", "#ddcfcd", "#ba451c", "#b57727", "#783846"]),
    ),
    (
        c(["#0c1109", "#161b13", "#21271e", "#2f372c", "#eff1e8", "#bcc0ae", "#a3a793", "#ffffff1a", "#cadc83", "#141803", "#cadc8322", "#f4b261", "#f4b26122", "#211201", "#0e130b", "#f98455", "#e6b374", "#aeb595"]),
        c(["#e0e1d3", "#eaebdd", "#f7f8ef", "#d0d1c2", "#19210f", "#495440", "#525e47", "#19210f24", "#466224", "#f9fbf7", "#46622419", "#8c4411", "#8c441118", "#fff9f5", "#d0d1c2", "#ba451c", "#b57727", "#475538"]),
    ),
    (
        c(["#0c0a08", "#161311", "#211f1c", "#302d2a", "#f5efe7", "#c7bcac", "#b0a290", "#ffffff1a", "#dcb875", "#1f1401", "#dcb87522", "#ffaa6f", "#ffaa6f22", "#241104", "#0d0b09", "#f98455", "#e6b374", "#cdab7b"]),
        c(["#d9d5cd", "#e3dfd7", "#efece7", "#cac5bc", "#291a0b", "#5e4c3c", "#695542", "#291a0b24", "#704813", "#fdf9f6", "#70481319", "#903e2f", "#903e2f18", "#fef9f8", "#cac5bc", "#ba451c", "#b57727", "#6a4723"]),
    ),
];

impl Palette {
    pub const ALL: [Palette; 6] = [Palette::Glass, Palette::Sand, Palette::Mute, Palette::Rose, Palette::Olive, Palette::Copper];

    pub fn id(self) -> &'static str {
        match self {
            Palette::Glass => "glass",
            Palette::Sand => "sand",
            Palette::Mute => "mute",
            Palette::Rose => "rose",
            Palette::Olive => "olive",
            Palette::Copper => "copper",
        }
    }

    /// The set saved in the settings; anything unknown is the first one.
    pub fn from_id(id: &str) -> Palette {
        Palette::ALL.into_iter().find(|s| s.id() == id).unwrap_or_default()
    }

    pub fn colors(self, dark: bool) -> &'static Colors {
        let (d, l) = &COLORS[self as usize];
        if dark { d } else { l }
    }
}

/// The window's tokens in this set.
fn css(p: Palette, dark: bool) -> String {
    let k = p.colors(dark);
    let (g0, g1, g2, g3) = (k.g0, k.g1, k.g2, k.g3);
    // the ground under the machine: a step darker than the window beside it
    let room = if dark { format!("color-mix(in srgb, {g0} 66%, #000)") } else { format!("color-mix(in srgb, {g0} 94%, {})", k.line) };
    let strong = if dark { "rgba(255, 255, 255, 0.20)".to_string() } else { format!("color-mix(in srgb, {} 26%, transparent)", k.ink) };
    let ok = if dark { "#7fd3a0" } else { "#17602e" };
    let mut s = String::from(":root {\n");
    let mut t = |n: &str, v: &str| s.push_str(&format!("  --{n}: {v};\n"));
    for (n, v) in [("ground", g0), ("canvas", g1), ("rail", g1), ("surface", g2), ("tile", g3), ("track", g3), ("well", k.well), ("room", &room)] {
        t(n, v);
    }
    for (n, v) in [("ink", k.ink), ("ink-2", k.ink2), ("ink-3", k.ink3), ("hairline", k.hair), ("hairline-strong", &strong), ("subtle", k.acc_soft)] {
        t(n, v);
    }
    for (n, v) in [("acc", k.acc), ("acc-ink", k.acc_ink), ("acc-soft", k.acc_soft), ("need", k.need), ("need-soft", k.need_soft), ("need-ink", k.need_ink), ("hot", k.hot), ("warm", k.warm)] {
        t(n, v);
    }
    // libadwaita's names
    for n in ["accent-bg-color", "accent-color"] {
        t(n, k.acc);
    }
    t("accent-fg-color", k.acc_ink);
    for n in ["window", "view", "headerbar", "sidebar", "secondary-sidebar", "dialog", "overview", "thumbnail"] {
        t(&format!("{n}-bg-color"), g1);
        t(&format!("{n}-fg-color"), k.ink);
        t(&format!("{n}-backdrop-color"), g1);
    }
    for n in ["card", "popover"] {
        t(&format!("{n}-bg-color"), g2);
        t(&format!("{n}-fg-color"), k.ink);
    }
    t("active-toggle-bg-color", k.acc);
    t("active-toggle-fg-color", k.acc_ink);
    t("success-color", ok);
    t("warning-color", k.need);
    // a failure is redder than a warning in every set
    let err = if dark { "#ff9d8a" } else { "#a3271b" };
    t("error-color", err);
    t("destructive-color", err);
    s.push_str("}");
    // the ground of each set's picture in the settings
    for p in Palette::ALL {
        let k = p.colors(dark);
        s.push_str(&format!("\n.ground-{} {{ background-color: {}; }}", p.id(), k.g0));
    }
    s
}

thread_local! {
    static PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

thread_local! {
    static CURRENT: std::cell::Cell<Palette> = const { std::cell::Cell::new(Palette::Glass) };
}

/// The set in use.
pub fn current() -> Palette {
    CURRENT.with(|c| c.get())
}

/// Use `p` from now on and follow light and dark.
pub fn start(p: Palette) {
    set(p);
    adw::StyleManager::default().connect_dark_notify(|sm| put(current(), sm.is_dark()));
}

/// Another set, at once.
pub fn set(p: Palette) {
    CURRENT.with(|c| c.set(p));
    put(p, adw::StyleManager::default().is_dark());
}

fn put(p: Palette, dark: bool) {
    let Some(d) = gdk::Display::default() else { return };
    PROVIDER.with(|c| {
        let mut c = c.borrow_mut();
        let pr = c.get_or_insert_with(|| {
            let pr = gtk::CssProvider::new();
            // above style.css and style-dark.css
            gtk::style_context_add_provider_for_display(&d, &pr, gtk::STYLE_PROVIDER_PRIORITY_USER + 13);
            pr
        });
        pr.load_from_string(&css(p, dark));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lum(hex: &str) -> f64 {
        let v = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
        let f = |x: f64| if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(v(1)) + 0.7152 * f(v(3)) + 0.0722 * f(v(5))
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (a, b) = (lum(a), lum(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_set_is_readable() {
        for p in Palette::ALL {
            for dark in [true, false] {
                let k = p.colors(dark);
                let (err, ok) = if dark { ("#ff9d8a", "#7fd3a0") } else { ("#a3271b", "#17602e") };
                for ground in [k.g0, k.g1, k.g2] {
                    for (n, ink) in [("ink", k.ink), ("ink2", k.ink2), ("ink3", k.ink3), ("acc", k.acc), ("need", k.need), ("error", err), ("ok", ok)] {
                        let c = contrast(ink, ground);
                        assert!(c >= 4.5, "{} dark={dark}: {n} {ink} on {ground}: {c:.2}", p.id());
                    }
                }
                assert!(contrast(k.acc_ink, k.acc) >= 4.5 && contrast(k.need_ink, k.need) >= 4.5, "{}", p.id());
            }
        }
    }

    #[test]
    fn ids_round_trip() {
        for p in Palette::ALL {
            assert_eq!(Palette::from_id(p.id()), p);
        }
        assert_eq!(Palette::from_id("blueprint"), Palette::Glass);
    }
}
