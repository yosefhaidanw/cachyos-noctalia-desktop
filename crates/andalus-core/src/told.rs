//! What a run did, as names in English and Arabic: [`names`] for one, [`Told`] for many. From the
//! run's record; where there is none (an older Andalus, a change made at once by a page) from its
//! notes ([`crate::named`]).
use crate::apply;
use crate::catalog::{App, Catalog};
use crate::data::current_id;
use crate::journal::{self, Entry};
use crate::l10n::{self, Lang};
use crate::look::Choice;
use crate::named::{self, About, Place};
use crate::tweaks::Tweak;
use crate::{part, state};
use std::collections::{BTreeMap, BTreeSet};

/// One thing a run did.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub en: String,
    pub ar: String,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// a setting or look option was turned on (its id, as the record names it)
    Setting(String),
    /// an app was installed (its id in the catalog)
    Installed(String),
    /// a package was removed
    Removed(String),
    /// an undo
    Undo,
    Other,
}

impl Thing {
    pub fn name(&self, l: Lang) -> &str {
        if l == Lang::Ar { &self.ar } else { &self.en }
    }

    pub fn setting(&self) -> Option<&str> {
        match &self.what {
            What::Setting(id) => Some(id),
            _ => None,
        }
    }
}

/// English and Arabic.
pub type Two = (String, String);

pub(crate) fn both(en: &str, ar: &str) -> Two {
    (en.into(), ar.into())
}

/// A name in both languages; a Latin one keeps its direction inside Arabic.
fn name(of: impl Fn(Lang) -> String) -> Two {
    let ar = of(Lang::Ar);
    let arabic = ar.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
    (of(Lang::En), if arabic || ar.is_empty() { ar } else { ltr(&ar) })
}

pub(crate) fn ltr(s: &str) -> String {
    format!("\u{2066}{}\u{2069}", s.trim_matches(['\u{200e}', '\u{200f}', '\u{2066}', '\u{2069}']))
}

pub(crate) fn as_is(s: &str) -> Two {
    (s.into(), ltr(s))
}

pub(crate) fn into(en: &str, ar: &str, x: &Two) -> Two {
    (en.replacen("{}", &x.0, 1), ar.replacen("{}", &x.1, 1))
}

fn thing(t: Two, what: What) -> Thing {
    Thing { en: t.0, ar: t.1, what }
}

/// The page of a change that works at once.
fn page(by: &str) -> Option<Two> {
    Some(match by {
        "keyboard" => both("Keyboard", "لوحة المفاتيح"),
        "pointer" => both("Mouse and touchpad", "الفأرة ولوحة اللمس"),
        "night-light" => both("Night light", "الإضاءة الليلية"),
        "power" => both("Power and sleep", "الطاقة والسكون"),
        "screens" => both("Screens", "الشاشات"),
        crate::pclang::BY => both("Language of the PC", "لغة الحاسوب"),
        _ => return None,
    })
}

fn place(p: Place) -> Two {
    match p {
        Place::Login => both("Sign-in screen", "شاشة الدخول"),
        Place::Fonts => both("Fonts", "الخطوط"),
        Place::Pointer => both("Pointer", "المؤشر"),
        Place::Switcher => both("Window switcher", "مبدّل النوافذ"),
        Place::Keyboard => both("Keyboard", "لوحة المفاتيح"),
        Place::Screens => both("Screens", "الشاشات"),
        Place::Power => both("Power mode", "وضع الطاقة"),
        Place::Firewall => both("Firewall", "الجدار الناري"),
        Place::DefaultApps => both("Default apps", "التطبيقات الافتراضية"),
        Place::Bluetooth => both("Bluetooth", "البلوتوث"),
    }
}

/// The names and the records, read once (files: not on a window's thread).
#[derive(Default)]
pub struct Told {
    cat: Option<Catalog>,
    tweaks: Vec<Tweak>,
    groups: Vec<Choice>,
    records: BTreeMap<String, serde_json::Value>,
    /// the run of an undo -> what it undid (a run, and the setting if only that)
    undid: BTreeMap<String, (String, Option<String>)>,
}

/// What `run` did, the settings first.
pub fn names(run: &str) -> Vec<Thing> {
    let t = Told::read();
    t.of(run, &entries(&journal::read(), run))
}

/// The entries of a run, each thing once (the first has the value from before it).
pub fn entries(journal: &[Entry], run: &str) -> Vec<Entry> {
    let mut once = BTreeSet::new();
    journal.iter().filter(|e| e.run == run && once.insert((e.kind.as_str(), e.key.as_str()))).cloned().collect()
}

/// The runs in effect, newest first, with what of them still stands.
pub fn latest(most: usize) -> Vec<(String, Vec<Thing>)> {
    let (journal, (undos, undone), gone, told) = (apply::read_journal(), apply::undo_records(), part::undone(), Told::read());
    apply::runs()
        .into_iter()
        .filter(|r| !undos.contains(r) && !undone.contains(r))
        .map(|r| {
            // (a setting taken back alone is no change any more)
            let v = told.of(&r, &entries(&journal, &r)).into_iter().filter(|t| !t.setting().is_some_and(|s| gone.contains(&(r.clone(), s.to_string())))).collect::<Vec<_>>();
            (r, v)
        })
        .filter(|(_, v)| !v.is_empty())
        .take(most)
        .collect()
}

impl Told {
    pub fn read() -> Told {
        let text = |v: &serde_json::Value, k: &str| v.pointer(k).and_then(|x| x.as_str()).map(String::from);
        let mut undid = BTreeMap::new();
        for v in state::records("undo") {
            let Some(run) = text(&v, "/run") else { continue };
            if let Some(of) = text(&v, "/undo_of") {
                undid.insert(run, (of, None));
            } else if let Some(of) = text(&v, "/undo_of_part/run") {
                undid.insert(run, (of, text(&v, "/undo_of_part/tweak")));
            }
        }
        Told {
            cat: Catalog::load().ok(),
            tweaks: crate::tweaks::load().unwrap_or_default(),
            groups: crate::look::load().map(|k| k.choices).unwrap_or_default(),
            records: state::records("apply").into_iter().filter_map(|v| Some((text(&v, "/run")?, v))).collect(),
            undid,
        }
    }

    pub(crate) fn tweaks(&self) -> &[Tweak] {
        &self.tweaks
    }

    fn app(&self, id: &str, else_: &str) -> Two {
        match self.cat.as_ref().and_then(|c| c.app(current_id("app", id))) {
            Some(a) => name(|l| a.name_in(l).to_string()),
            None => as_is(else_),
        }
    }

    /// A package by the name of the app it is.
    pub(crate) fn package(&self, pkg: &str) -> Two {
        let main = |a: &&App| a.packages.pacman.first().or(a.packages.aur.first()).is_some_and(|p| p == pkg);
        match self.cat.as_ref().and_then(|c| c.apps.iter().find(main)) {
            Some(a) => name(|l| a.name_in(l).to_string()),
            None => as_is(pkg),
        }
    }

    /// A Flatpak by the name of the app it is, else by the end of its id.
    pub(crate) fn flatpak(&self, id: &str) -> Two {
        match self.cat.as_ref().and_then(|c| c.apps.iter().find(|a| a.packages.flatpak == id)) {
            Some(a) => name(|l| a.name_in(l).to_string()),
            None => as_is(id.rsplit('.').next().unwrap_or(id)),
        }
    }

    pub(crate) fn task_name(&self, script: &str) -> Option<Two> {
        other("task", script)
    }

    /// What a note is about, where that has a name.
    pub(crate) fn known(&self, e: &Entry) -> Option<Two> {
        let one = named::about(std::slice::from_ref(e), &self.tweaks);
        if matches!(one.as_slice(), [About::Other(k, key)] if other(k, key).is_none()) {
            return None;
        }
        self.guessed(std::slice::from_ref(e)).into_iter().next().map(|t| (t.en, t.ar))
    }

    /// A setting's name; a look option says of what it is one ("Icons: Papirus").
    pub fn setting(&self, id: &str, else_: &str) -> Two {
        if let Some(app) = id.strip_prefix("app:") {
            return into("{}: setup", "إعداد {}", &self.app(app, else_.trim_end_matches(": setup")));
        }
        let Some(t) = self.tweaks.iter().find(|t| t.id == current_id("tweak", id)) else { return as_is(else_) };
        let n = name(|l| t.name_in(l));
        let Some(g) = t.choice.as_ref().and_then(|c| self.groups.iter().find(|g| g.id == *c)) else { return n };
        let with = |n: String, g: &str| if n.starts_with(g) { n } else { format!("{g}: {n}") };
        (with(n.0, g.name_in(Lang::En)), with(n.1, g.name_in(Lang::Ar)))
    }

    /// Did the record of `run` name what it did? (Otherwise it is guessed from its notes.)
    pub fn of(&self, run: &str, entries: &[Entry]) -> Vec<Thing> {
        if let Some((of, one)) = self.undid.get(run) {
            let v: Vec<Two> = match one {
                Some(id) => vec![self.setting(id, id)],
                None => self.recorded(of).into_iter().map(|t| (t.en, t.ar)).collect(),
            };
            let t = match (v.first(), v.len()) {
                (None, _) => both("An undo", "تراجع"),
                (Some(x), 1) => into("Undone: {}", "تراجع عن: {}", x),
                (Some(_), _) => into("Undone: {}", "تراجع عن: {}", &(v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", "), v.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join("، "))),
            };
            return vec![thing(t, What::Undo)];
        }
        let v = self.recorded(run);
        if v.is_empty() { self.guessed(entries) } else { v }
    }

    fn recorded(&self, run: &str) -> Vec<Thing> {
        let Some(r) = self.records.get(run) else { return vec![] };
        let list = |k: &str| r.pointer(k).and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let mut v = vec![];
        for t in list("/plan/tweaks") {
            let id = text(&t, "id");
            v.push(thing(self.setting(&id, &text(&t, "name")), What::Setting(id)));
        }
        for a in list("/plan/apps") {
            let id = text(&a, "id");
            v.push(thing(into("{} installed", "تثبيت {}", &self.app(&id, &text(&a, "name"))), What::Installed(id)));
        }
        for p in list("/plan/remove") {
            let p = text(&p, "package");
            v.push(thing(into("{} removed", "إزالة {}", &self.package(&p)), What::Removed(p)));
        }
        v.extend(list("/plan/defaults").iter().map(|d| thing(into("{} as the default app", "{} تطبيقًا افتراضيًا", &self.app(&text(d, "app"), &text(d, "name"))), What::Other)));
        // (turned off by itself: not a setting that this run turned on)
        if let Some(id) = r.get("off").and_then(|x| x.as_str()) {
            v.push(thing(into("{}: turned off", "إيقاف {}", &self.setting(id, id)), What::Other));
        }
        if v.is_empty() {
            v.extend(r.get("by").and_then(|b| b.as_str()).and_then(page).map(|t| thing(t, What::Other)));
        }
        v
    }

    fn guessed(&self, entries: &[Entry]) -> Vec<Thing> {
        let (own, rest): (Vec<Entry>, Vec<Entry>) = entries.iter().cloned().partition(|e| matches!(e.kind.as_str(), "autostart" | "autostart_unit" | "webapp" | "drivers" | "plymouth" | "kshortcut"));
        let mut v = vec![];
        for e in &own {
            let t = match e.kind.as_str() {
                "drivers" => both("Drivers", "التعريفات"),
                "plymouth" => both("Start screen", "شاشة الإقلاع"),
                "webapp" => both("Web app", "تطبيق ويب"),
                "kshortcut" => both("Key to switch the language", "مفتاح تبديل اللغة"),
                _ => into("Starts with the PC: {}", "ما يبدأ مع الحاسوب: {}", &program(&e.key)),
            };
            v.push(thing(t, What::Other));
        }
        let mut others = 0;
        for a in named::about(&rest, &self.tweaks) {
            match a {
                // (not `Setting`: that the whole of it was turned on is not known)
                About::Tweak(id) => v.push(thing(self.setting(&id, &id), What::Other)),
                About::Look(g) => match self.groups.iter().find(|x| x.id == g) {
                    Some(g) => v.push(thing(name(|l| g.name_in(l).to_string()), What::Other)),
                    None => others += 1,
                },
                About::Packages(p) => v.push(self.some_packages("{} installed", "تثبيت {}", &p)),
                About::Removed(p) => v.push(self.some_packages("{} removed", "إزالة {}", &p)),
                About::Place(p) => v.push(thing(place(p), What::Other)),
                About::Other(kind, key) => match other(&kind, &key) {
                    Some(t) => v.push(thing(t, What::Other)),
                    None => others += 1,
                },
            }
        }
        // (the service of a program that came with it is a part of the program)
        let came: Vec<String> = v.iter().filter_map(|t| t.en.strip_suffix(" installed")).map(String::from).collect();
        v.retain(|t| !came.iter().any(|c| t.en == format!("{c} in the background")));
        if others > 0 {
            v.push(thing(settings(others), What::Other));
        }
        let mut once = BTreeSet::new();
        v.retain(|t| once.insert(t.en.clone()));
        v
    }

    fn some_packages(&self, en: &str, ar: &str, p: &[String]) -> Thing {
        match p {
            [one] => thing(into(en, ar, &self.package(one)), What::Other),
            // the known ones are what a person asked for; what came with them is a number
            _ => {
                let known: Vec<Two> = p.iter().map(|x| self.package(x)).zip(p).filter(|(n, x)| n.0 != **x).map(|x| x.0).take(3).collect();
                let t = if known.is_empty() {
                    let n = p.len().to_string();
                    (format!("{n} programs"), l10n::counted_programs(p.len()))
                } else {
                    (known.iter().map(|k| k.0.as_str()).collect::<Vec<_>>().join(", "), known.iter().map(|k| k.1.as_str()).collect::<Vec<_>>().join("، "))
                };
                thing(into(en, ar, &t), What::Other)
            }
        }
    }
}

/// What has no setting of its own, by the kind of its note.
fn other(kind: &str, key: &str) -> Option<Two> {
    match kind {
        "service" | "user_service" => named::service(key).map(|(en, ar)| into("{} in the background", "{} في الخلفية", &(en.into(), if en == ar { ltr(ar) } else { ar.into() }))),
        "task" => {
            let id = key.strip_suffix(".sh").unwrap_or(key);
            crate::tweaks::task_info(id).map(|i| name(|l| l10n::field(l, "task", id, "name", &i.name).to_string()))
        }
        "group" => Some(both("What your account may do", "صلاحيات حسابك")),
        _ => None,
    }
}

/// So many settings that have no name.
fn settings(n: usize) -> Two {
    let ar = match (n, n % 100) {
        (1, _) => "إعداد واحد في سطح المكتب".into(),
        (2, _) => "إعدادان في سطح المكتب".into(),
        (_, 3..=10) => format!("{n} إعدادات في سطح المكتب"),
        (_, 11..=99) => format!("{n} إعدادًا في سطح المكتب"),
        _ => format!("{n} إعداد في سطح المكتب"),
    };
    (if n == 1 { "1 setting of the desktop".into() } else { format!("{n} settings of the desktop") }, ar)
}

/// The program of an autostart entry, by the name in its file if that is there.
pub(crate) fn program(key: &str) -> Two {
    let text = std::fs::read_to_string(crate::data::expand(key)).unwrap_or_default();
    let line = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).map(str::trim).filter(|n| !n.is_empty()).map(String::from);
    let en = line("Name=").unwrap_or_else(|| crate::startup::short_name(key).to_string());
    let ar = line("Name[ar]=").unwrap_or_else(|| ltr(&en));
    (en, ar)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told() -> Told {
        crate::data::force_dir(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")));
        let rec = serde_json::json!({"run": "5", "plan": {"tweaks": [{"id": "less-motion", "name": "x"}, {"id": "gone-since", "name": "An old one"}], "apps": [{"id": "vlc", "name": "VLC"}], "remove": [{"package": "firefox"}]}});
        Told {
            cat: Catalog::load().ok(),
            tweaks: crate::tweaks::load().unwrap(),
            groups: crate::look::load().unwrap().choices,
            records: [("5".to_string(), rec), ("6".into(), serde_json::json!({"run": "6", "plan": {}, "by": "night-light"})), ("9".into(), serde_json::json!({"run": "9", "plan": {}, "by": "now", "off": "less-motion"}))].into(),
            undid: [("7".to_string(), ("5".to_string(), Some("less-motion".to_string()))), ("10".to_string(), ("5".to_string(), None))].into(),
        }
    }

    #[test]
    fn runs_are_named_by_what_they_did() {
        let n = told();
        let v = n.of("5", &[]);
        assert_eq!(v.iter().map(|t| t.en.as_str()).collect::<Vec<_>>(), ["Less motion", "An old one", "VLC installed", "Firefox removed"]);
        assert_eq!((v[0].setting(), v[2].what.clone()), (Some("less-motion"), What::Installed("vlc".into())));
        assert!(v[0].ar.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)), "{}", v[0].ar);
        assert_eq!(n.of("6", &[])[0].name(Lang::Ar), "الإضاءة الليلية");
        assert_eq!(n.of("7", &[])[0].en, "Undone: Less motion");
        assert_eq!(n.of("9", &[])[0].en, "Less motion: turned off");
        assert!(n.of("10", &[])[0].en.starts_with("Undone: Less motion, An old one"));
        assert!(n.setting("look-icons-papirus", "").0.ends_with(": Papirus"));
        assert!(n.setting("look-icons-papirus", "").1.ends_with("\u{2066}Papirus\u{2069}"));
    }

    #[test]
    fn without_a_record_the_notes_say_it() {
        let n = told();
        let e = |k: &str, key: &str| Entry::new("8", k, key, None);
        let of = |v: &[Entry]| n.of("8", v).into_iter().map(|t| t.en).collect::<Vec<_>>();
        assert_eq!(of(&[e("kconfig", "kdeglobals|KDE|AnimationDurationFactor"), e("packages", "vlc")]), ["Less motion", "VLC installed"]);
        assert_eq!(of(&[e("packages", "libone libtwo")]), ["2 programs installed"]);
        assert_eq!(of(&[e("kconfig", "some|A|b"), e("kconfig", "some|A|c")]), ["2 settings of the desktop"]);
        assert_eq!(of(&[e("theme", "cursor"), e("kconfig", "some|A|c")]), ["Pointer", "1 setting of the desktop"]);
        // a program's own service is a part of it; one by itself has a name, a script, too
        assert_eq!(of(&[e("packages", "tailscale"), e("service", "tailscaled.service")]), ["Tailscale installed"]);
        assert_eq!(of(&[e("service", "cups.service")]), ["Printing in the background"]);
        assert!(!of(&[e("task", "noctalia.sh"), e("kshortcut", "Meta+Space")]).iter().any(|t| t.contains(".sh") || t.contains("setting of")));
        // none of them can be undone "alone": nobody noted what belongs to what
        assert!(n.of("8", &[e("kconfig", "kdeglobals|KDE|AnimationDurationFactor")])[0].setting().is_none());
        assert!(of(&[e("file", "/etc/very/secret/path.conf")]).iter().all(|x| !x.contains('/')), "no path is a name");
    }
}
