//! Where everything is: the places of the rail and the parts of each, as one table. A thing lives
//! with what it is about (a sound setting and a sound repair with Sound), never with what one does
//! to it; from anywhere else there are only links. Why, and how it was tried: docs/19-order.md.
//!
//! A page keeps the name it always had, so every old link arrives; the table says which part of which
//! place shows it.
use crate::engine::Ctx;
use crate::i18n::tr;

/// A part of a place: a tab of the strip under the search.
pub struct Part {
    pub id: &'static str,
    pub name: &'static str,
    /// the page that shows it, and the place on that page ("": none)
    pub page: &'static str,
    pub at: &'static str,
    /// of the look: the data's sections
    pub sections: &'static [&'static str],
    /// the settings (tweaks) that live here
    pub tweaks: &'static [&'static str],
    /// the pages of KDE's settings that belong here
    pub kde: &'static [&'static str],
    /// what can go wrong with it: symptoms (data/troubleshoot/symptoms.toml), the likeliest first
    pub fix: &'static [&'static str],
}

const fn part(id: &'static str, name: &'static str, page: &'static str, at: &'static str) -> Part {
    Part { id, name, page, at, sections: &[], tweaks: &[], kde: &[], fix: &[] }
}

impl Part {
    /// What the part is, in a sentence ("": its name says it).
    pub fn said(&self) -> &'static str {
        crate::i18n::try_tr(&format!("{}_d", self.name)).unwrap_or("")
    }

    const fn sections(self, sections: &'static [&'static str]) -> Part {
        Part { sections, ..self }
    }
    const fn tweaks(self, tweaks: &'static [&'static str]) -> Part {
        Part { tweaks, ..self }
    }
    const fn kde(self, kde: &'static [&'static str]) -> Part {
        Part { kde, ..self }
    }
    const fn fix(self, fix: &'static [&'static str]) -> Part {
        Part { fix, ..self }
    }
}

pub struct Place {
    /// the page the rail opens
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub parts: &'static [Part],
}

/// A place's or a part's name in one or two words, where the whole one has no room: `<name>_s`, or
/// the name itself.
pub fn short(name: &'static str) -> &'static str {
    crate::i18n::try_tr(&format!("{name}_s")).unwrap_or_else(|| tr(name))
}

/// The page that is made of a part's own list: its settings, its repairs, the doors to KDE.
pub const THING: &str = "thing";

pub static PLACES: [Place; 10] = [
    Place { id: "dashboard", name: "page.home", icon: "home", parts: &[] },
    Place {
        id: "center-apps",
        name: "page.apps",
        icon: "apps",
        parts: &[
            part("get", "or.get", "center-apps", "").tweaks(&["brave-debloat", "brave-user"]).kde(&["kcm_app-permissions"]).fix(&["get-app", "app-crash"]),
            part("here", "or.here", "center-apps", "here").fix(&["app-crash"]),
            part("defaults", "or.defaults", THING, "defaults").kde(&["kcm_componentchooser", "kcm_filetypes"]),
            part("startup", "or.startup", "startup", "").tweaks(&["hello-autostart-off"]).fix(&["slow-start", "app-crash"]),
            part("windows", "or.windows", "windows", ""),
        ],
    },
    Place {
        id: "center-look",
        name: "or.look",
        icon: "look",
        parts: &[
            part("colors", "or.colors", "center-look", "colors").sections(&["colors"]).tweaks(&["andalus-desktop", "kde-desktop-basics", "andalus-wallpapers", "andalus-desktop-app"]).fix(&["desktop-gone"]),
            part("taskbar", "or.taskbar", "center-look", "taskbar").sections(&["taskbar"]).tweaks(&["noctalia-shell", "desktop-menu", "desktop-refresh", "launcher-cleanup"]).fix(&["desktop-gone"]),
            part("windows-look", "or.wins", "center-look", "windows-look").sections(&["buttons", "switcher", "effects"]).tweaks(&["unified-window-buttons"]).fix(&["desktop-gone"]),
            part("icons", "or.icons", "center-look", "icons").sections(&["icons", "cursor"]).tweaks(&["icon-overrides", "brand-app-icons"]).fix(&["desktop-gone", "thumbnails"]),
            part("fonts", "or.fonts", "center-look", "fonts").sections(&["fonts"]).fix(&["letters", "screen-wrong"]),
            part("access", "or.access", "center-look", "access").sections(&["access"]).tweaks(&["less-motion", "sticky-keys", "slow-double-click", "find-pointer"]).fix(&["keyboard", "mouse"]),
            part("inside", "or.inside", "center-look", "inside").sections(&["style", "gtk", "files", "terminal"]).tweaks(&["thunar-explorer", "desktop-dotfiles"]).fix(&["desktop-gone"]),
            part("login", "or.login", "center-look", "login").sections(&["login"]).fix(&["no-start"]),
        ],
    },
    Place {
        id: "devices",
        name: "page.devices",
        icon: "dev",
        parts: &[
            part("screens", "dev.screens", "devices", "screens").fix(&["black-flicker", "screen-wrong", "second-screen"]),
            part("night", "ev.night", "devices", "rest-night").fix(&["screen-wrong"]),
            part("sound", "or.sound", THING, "sound").tweaks(&["headset-sound"]).kde(&["kcm_pulseaudio"]).fix(&["no-sound", "crackle", "mic", "bt-sound"]),
            part("keyboard", "dev.keyboard", "devices", "keyboard").fix(&["keyboard"]),
            part("mouse", "ev.mouse_tab", "devices", "mouse").fix(&["mouse", "keyboard"]),
            part("bluetooth", "or.bluetooth", THING, "bluetooth").tweaks(&["bluetooth"]).kde(&["kcm_bluetooth"]).fix(&["bt-pair", "bt-sound", "controller"]),
            part("printers", "or.printers", THING, "printers").tweaks(&["printing", "printer-names"]).kde(&["kcm_printer_manager"]).fix(&["printer"]),
            part("mine", "dev.mine", "devices", "mine").fix(&["mouse", "keyboard"]),
        ],
    },
    Place {
        id: "network",
        name: "or.network",
        icon: "net",
        parts: &[
            part("net", "or.net", THING, "net").kde(&["kcm_networkmanagement", "kcm_mobile_hotspot", "kcm_proxy"]).fix(&["no-internet", "wifi"]),
            part("phone", "or.phone", "phone", "").fix(&["no-internet", "wifi"]),
            part("firewall", "or.firewall", THING, "firewall").tweaks(&["firewall-on", "firewall-kdeconnect", "firewall-localsend", "firewall-steam", "firewall-minecraft", "firewall-sunshine"]).kde(&["kcm_firewall"]),
        ],
    },
    Place {
        id: "games",
        name: "page.games",
        icon: "game",
        parts: &[
            part("play", "or.play", "games", "").fix(&["game-slow", "game-start", "controller"]),
            part("gaming", "or.gaming", "games", "while").tweaks(&["game-power", "dual-gpu-games", "ntsync", "mangohud-config", "gamemode-group"]).fix(&["game-slow", "game-start", "controller"]),
            part("eac", "or.eac", "eac", "").fix(&["game-slow", "game-start", "controller"]),
        ],
    },
    Place {
        id: "perf",
        name: "or.pc",
        icon: "cpu",
        parts: &[
            part("parts", "or.parts", "perf", "").fix(&["slow-pc", "freeze"]),
            part("heat", "or.heat", "sensors", "").fix(&["hot-loud", "freeze"]),
            part("space", "or.space", "space", "").tweaks(&["remove-orphans"]).fix(&["disk-full"]),
            part("speed", "or.speed", THING, "speed").tweaks(&["performance-power", "cachyos-services", "scx-loader"]).fix(&["slow-pc", "freeze"]),
            part("power", "or.power", "devices", "rest-sleep").fix(&["no-wake", "battery", "shutdown"]),
            part("drivers", "or.drivers", THING, "drivers").tweaks(&["drivers"]).fix(&["black-flicker", "game-slow", "since-update"]),
        ],
    },
    Place {
        id: "updates",
        name: "or.undo",
        icon: "log",
        parts: &[
            part("new", "or.updates", "updates", "").fix(&["update-fails", "since-update", "no-start"]),
            part("changed", "or.changed", "history", ""),
            part("copies", "or.copies", "safety", ""),
            part("setups", "or.setups", "profiles", ""),
        ],
    },
    Place {
        id: "troubleshoot",
        name: "or.fix",
        icon: "tool",
        parts: &[part("symptom", "or.symptom", "troubleshoot", ""), part("report", "or.report", "report", ""), part("map", "or.map", "map", "")],
    },
    Place { id: "settings", name: "or.settings", icon: "gear", parts: &[] },
];

/// Settings that set, all at once, what the look's cards set one by one. They stay in the data (the
/// whole desktop is made of them, the history and packs name them), but have no card: two switches for
/// one thing say two things. The search leads to the part that has the cards.
pub const FOLDED: [(&str, &str); 11] = [
    // (LACT's own window switches its service on: we show nothing that tunes a graphics card)
    ("gpu-control-lact", "drivers"),
    ("kde-look", "colors"),
    ("kde-fonts", "fonts"),
    ("kwin-effects", "windows-look"),
    ("window-decoration", "windows-look"),
    ("kde-settings", "colors"),
    ("arabic-font", "fonts"),
    ("gtk-apps-match", "inside"),
    ("win11-icons", "icons"),
    // (our own pick for every job at once: the part asks job by job)
    ("default-apps", "defaults"),
    // (the firewall and two openings at once: the part has a switch for each)
    ("firewall-lan-sharing", "firewall"),
];

/// Addresses whose page shows them under a row or a group with another name: (address, its text).
/// Search and old links ring that one, and open it where it is a fold.
pub const SHOWN_AS: [(&str, &str); 19] = [
    ("style", "lk7.n_kde"),
    ("gtk", "lk7.n_other"),
    ("gtk-apps-match", "lk7.n_other"),
    ("terminal", "lk7.n_term"),
    ("konsole-profile", "lk7.n_term"),
    ("fastfetch", "lk7.n_term"),
    ("files", "lk7.n_files"),
    ("file-manager", "lk7.n_files"),
    ("taskbar-style", "lk7.bar_which"),
    ("taskbar-position", "lk7.bar_which"),
    ("taskbar-visibility", "lk7.bar_which"),
    ("taskbar-size", "lk7.bar_which"),
    ("firewall-minecraft", "fw.who"),
    ("firewall-sunshine", "fw.who"),
    ("performance-power", "mode.title"),
    ("scx-loader", "sd.more"),
    ("cachyos-services", "sd.more"),
    ("firewall-lan-sharing", "fw.switch"),
    ("remove-orphans", "sp.safe"),
];

/// A part and the place it is in.
pub type Found = (&'static Place, &'static Part);

pub fn all() -> impl Iterator<Item = Found> {
    PLACES.iter().flat_map(|p| p.parts.iter().map(move |x| (p, x)))
}

pub fn by_id(id: &str) -> Option<Found> {
    all().find(|(_, p)| p.id == id)
}

pub fn place(id: &str) -> Option<&'static Place> {
    PLACES.iter().find(|p| p.id == id)
}

/// The part a setting lives in.
pub fn of_tweak(id: &str) -> Option<Found> {
    all().find(|(_, p)| p.tweaks.contains(&id)).or_else(|| FOLDED.iter().find(|(t, _)| *t == id).and_then(|(_, p)| by_id(p)))
}

/// The part that `page`, opened at `at`, shows. (The look's groups and options are in the data.)
pub fn find(page: &str, at: Option<&str>, ctx: Option<&Ctx>) -> Option<Found> {
    let mut here = all().filter(|(_, p)| p.page == page);
    let first = all().find(|(_, p)| p.page == page)?;
    let Some(at) = at.filter(|a| !a.is_empty()) else { return Some(first) };
    let known = match page {
        "center-look" => {
            let group = |g: &str| ctx.and_then(|c| c.look.choices.iter().find(|c| c.id == g)).map(|c| c.section.clone());
            let section = group(at).or_else(|| ctx.and_then(|c| c.tweak(at)).and_then(|t| t.choice.as_deref()).and_then(group)).unwrap_or_else(|| at.to_string());
            here.find(|(_, p)| p.id == at || p.tweaks.contains(&at) || p.sections.contains(&section.as_str()))
        }
        "tweaks" => here.find(|(_, p)| p.at == at || p.tweaks.contains(&at)),
        // (the lid and the power button are with sleep)
        "devices" if at.starts_with("rest-") && at != "rest-night" => by_id("power"),
        _ => here.find(|(_, p)| !p.at.is_empty() && at.strip_prefix(p.at).is_some_and(|r| r.is_empty() || r.starts_with('-'))),
    };
    known.or(Some(first))
}

/// Where a link to `page` at `at` leads now: a setting's page is that of its part.
pub fn lead(page: &str, at: Option<String>) -> (String, Option<String>) {
    let Some(a) = at.as_deref() else { return (page.into(), None) };
    if page == "tweaks" {
        // (the tabs the settings had before this order)
        let old = match a {
            "desktop" | "whole" => Some("colors"),
            "effects" => Some("windows-look"),
            "access" => Some("access"),
            "security" => Some("firewall"),
            "hardware" => Some("drivers"),
            "maintenance" => Some("space"),
            "performance" => Some("speed"),
            "gaming" => Some("gaming"),
            "browser" => return ("center-apps".into(), Some("brave".into())),
            _ => None,
        };
        if let Some((_, p)) = old.and_then(by_id) {
            return (p.page.into(), Some(p.at.to_string()).filter(|a| !a.is_empty()));
        }
        if let Some((_, p)) = of_tweak(a) {
            let folded = FOLDED.iter().any(|(t, _)| *t == a);
            return match p.page {
                // its own card is there
                "tweaks" => (page.into(), at),
                "games" => (p.page.into(), Some(format!("{}-{a}", p.at))),
                // (they stand in the browser's own window)
                "center-apps" => (p.page.into(), at),
                "center-look" => (p.page.into(), Some(if folded { p.id } else { a }.to_string())),
                // (a setting named after its part has a row there)
                THING if a.strip_prefix(p.at).is_some_and(|r| r.starts_with('-')) => (THING.into(), at),
                // the page is opened at the part, and the part is all there is
                p2 => (p2.into(), Some(p.at.to_string()).filter(|a| !a.is_empty())),
            };
        }
    }
    if page == "games" {
        // (the tab with the launch line, its picture, and the games' own tab)
        if a == "line" || a.starts_with("where") {
            return (page.into(), Some(if a == "line" { "while".into() } else { format!("while-{a}") }));
        }
        if a == "library" {
            return (page.into(), None);
        }
    }
    (page.into(), at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn data() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    /// Every setting has one home: none is lost, none is in two places.
    #[test]
    fn every_setting_has_one_home() {
        let all_tweaks = andalus_core::tweaks::load().unwrap();
        let mut seen = BTreeSet::new();
        for id in all().flat_map(|(_, p)| p.tweaks).chain(FOLDED.iter().map(|(t, _)| t)) {
            assert!(seen.insert(*id), "{id} is in two places");
            assert!(all_tweaks.iter().any(|t| t.id == *id), "{id} is no setting");
        }
        for t in all_tweaks.iter().filter(|t| t.choice.is_none() && !crate::pages::tweaks::is_input(&t.id)) {
            assert!(seen.contains(t.id.as_str()), "{} has no place", t.id);
        }
    }

    #[test]
    fn every_section_of_the_look_and_every_repair_has_one() {
        let look = andalus_core::look::load().unwrap();
        for s in look.sections.iter().filter(|s| look.choices.iter().any(|c| c.section == s.id)) {
            assert_eq!(all().filter(|(_, p)| p.sections.contains(&s.id.as_str())).count(), 1, "{}", s.id);
        }
        let text = std::fs::read_to_string(data().join("troubleshoot/symptoms.toml")).unwrap();
        for f in all().flat_map(|(_, p)| p.fix) {
            assert!(text.contains(&format!("[[symptom]]\nid = \"{f}\"\n")), "{f}");
        }
        for k in all().flat_map(|(_, p)| p.kde) {
            assert!(crate::kdepages::PAGES.iter().any(|p| p.id == *k), "{k}");
        }
    }

    #[test]
    fn parts_have_names_of_their_own_and_places_open_their_first() {
        let ids: BTreeSet<&str> = all().map(|(_, p)| p.id).collect();
        assert_eq!(ids.len(), all().count());
        for p in &PLACES {
            assert!(crate::i18n::try_tr(p.name).is_some(), "{}", p.name);
            assert!(crate::glyph::has(p.icon), "{}", p.icon);
        }
        for (_, p) in all() {
            assert!(crate::i18n::try_tr(p.name).is_some(), "{}", p.name);
            let f = find(p.page, Some(p.at), None).unwrap().1;
            assert_eq!(f.id, p.id, "a part is found by its own page and place");
        }
    }

    /// The rail's names and the short names of the tabs stand on one line in the smallest window.
    #[test]
    fn short_names_are_short() {
        for ar in [false, true] {
            let short = |n: &'static str| {
                let (en, a) = crate::i18n::both(&format!("{n}_s")).or_else(|| crate::i18n::both(n)).unwrap();
                if ar { a } else { en }
            };
            for p in &PLACES {
                assert!(short(p.name).chars().count() <= 10, "{}", short(p.name));
                let all: usize = p.parts.iter().map(|x| short(x.name).chars().count() + 3).sum();
                assert!(all <= 100, "{}: {all}", p.id);
            }
        }
    }

    /// The links of older versions, of guides and of notes people keep.
    #[test]
    fn old_addresses_arrive() {
        let to = |page: &str, at: &str| {
            let (p, a) = lead(page, Some(at).filter(|a| !a.is_empty()).map(String::from));
            find(&p, a.as_deref(), None).map(|(_, x)| x.id).unwrap_or("-")
        };
        assert_eq!(to("tweaks", "firewall-lan-sharing"), "firewall");
        assert_eq!(to("tweaks", "firewall-on"), "firewall");
        assert_eq!(to("tweaks", "security"), "firewall");
        assert_eq!(to("tweaks", "performance"), "speed");
        assert_eq!(to("tweaks", "win11-icons"), "icons");
        assert_eq!(to("tweaks", "thunar-explorer"), "inside");
        assert_eq!(to("tweaks", "hello-autostart-off"), "startup");
        assert_eq!(to("tweaks", "browser"), "get");
        assert_eq!(to("tweaks", "brave-user"), "get");
        assert_eq!(lead("tweaks", Some("brave-user".into())).1.as_deref(), Some("brave-user"));
        assert_eq!(to("center-apps", "here"), "here");
        assert_eq!(to("center-apps", "media"), "get");
        assert_eq!(to("tweaks", "less-motion"), "access");
        assert_eq!(to("tweaks", "access"), "access");
        assert_eq!(to("tweaks", "whole"), "colors");
        assert_eq!(to("tweaks", "desktop"), "colors");
        assert_eq!(to("tweaks", "andalus-desktop"), "colors");
        assert_eq!(to("tweaks", "kwin-effects"), "windows-look");
        assert_eq!(to("center-look", "whole"), "colors");
        assert_eq!(to("center-look", "effects"), "windows-look");
        assert_eq!(to("center-look", "switcher"), "windows-look");
        assert_eq!(to("devices", "screens-hdr"), "screens");
        assert_eq!(to("devices", "keyboard-numlock-on"), "keyboard");
        assert_eq!(to("devices", "rest-night"), "night");
        assert_eq!(to("devices", "rest-lid"), "power");
        assert_eq!(to("tweaks", "gaming"), "gaming");
        assert_eq!(to("tweaks", "game-power"), "gaming");
        assert_eq!(lead("tweaks", Some("ntsync".into())), ("games".into(), Some("while-ntsync".into())));
        assert_eq!(to("games", "line"), "gaming");
        assert_eq!(to("games", "where-heroic"), "gaming");
        assert_eq!(to("games", "library"), "play");
        assert_eq!(to("games", "does-not-start"), "play");
        assert_eq!(to("eac", "guide"), "eac");
        assert_eq!(to("history", ""), "changed");
        assert_eq!(to("profiles", "pack"), "setups");
    }
}
