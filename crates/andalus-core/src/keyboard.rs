//! The keyboard as KDE keeps it: languages, easy key changes, repeat, all through KDE's own files
//! (`kxkbrc [Layout]`, `kcminputrc [Keyboard]`; names and values from KDE's kcfg files and from
//! KWin 6.8.4, tried under a private KWin).
//!
//! What a person picks on the Keyboard page is set at once, each as a run of its own in the journal
//! ([`change`]), so that Undo and History know it like any other change.
use crate::apply::{self, UserStep};
use crate::journal::Entry;
use crate::langkeys::{self, Pair};
use crate::settings::kread_opt;
use crate::tweaks::{Action, OneOrMany};
use crate::Result;
use std::collections::BTreeMap;

/// XKB holds four languages at a time.
pub const MOST: usize = 4;

/// Where the names of all layouts and options are.
const LIST: &str = "/usr/share/X11/xkb/rules/evdev.lst";

/// One language of the keyboard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    /// "ara"
    pub code: String,
    /// "azerty", or empty
    pub variant: String,
    /// the person's own short label for it (KDE's DisplayNames), or empty
    pub label: String,
}

impl Layout {
    pub fn new(code: &str, variant: &str) -> Layout {
        Layout { code: code.into(), variant: variant.into(), label: String::new() }
    }
    fn same(&self, o: &Layout) -> bool {
        self.code == o.code && self.variant == o.variant
    }
    /// The two or three letters KDE shows in the panel.
    pub fn short(&self) -> String {
        if self.label.is_empty() { self.code.to_uppercase() } else { self.label.clone() }
    }
}

/// Which windows share a language (`SwitchMode`; KDE's words in the file).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Share {
    All,
    Desktop,
    App,
    Window,
}

impl Share {
    pub fn id(self) -> &'static str {
        match self {
            Share::All => "Global",
            Share::Desktop => "Desktop",
            Share::App => "WinClass",
            Share::Window => "Window",
        }
    }
    /// KWin compares without upper and lower case; what it does not know is "all".
    fn read(s: &str) -> Share {
        [Share::Desktop, Share::App, Share::Window].into_iter().find(|x| x.id().eq_ignore_ascii_case(s)).unwrap_or(Share::All)
    }
}

/// A choice among key changes that exclude each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// what Caps Lock does
    Caps,
    /// Alt and Win
    AltWin,
    /// the key that starts a compose sequence (Compose, a, e = æ)
    Compose,
}

impl Family {
    /// KDE's options offered here ("" = as printed on the key).
    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Family::Caps => &["", "ctrl:nocaps", "ctrl:swapcaps", "caps:escape", "caps:backspace", "caps:none"],
            Family::AltWin => &["", "altwin:swap_alt_win", "altwin:swap_lalt_lwin"],
            Family::Compose => &["", "compose:ralt", "compose:menu", "compose:rctrl"],
        }
    }
    fn holds(self, o: &str) -> bool {
        match self {
            Family::Caps => o.starts_with("caps:") || matches!(o, "ctrl:nocaps" | "ctrl:swapcaps" | "ctrl:swapcaps_hyper" | "ctrl:hyper_capscontrol" | "ctrl:swapcaps_and_switch_layout"),
            Family::AltWin => o.starts_with("altwin:"),
            Family::Compose => o.starts_with("compose:"),
        }
    }
}

/// Key pairs that switch the language, as KDE's options.
pub const SWITCH: &[&str] = &["grp:alt_shift_toggle", "grp:win_space_toggle", "grp:ctrl_shift_toggle", "grp:rctrl_toggle", "grp:caps_toggle"];

/// What KDE's keyboard settings say now.
#[derive(Debug, Clone, PartialEq)]
pub struct Keyboard {
    pub layouts: Vec<Layout>,
    /// KDE has a list of its own (else: the system's layout)
    pub listed: bool,
    pub share: Share,
    /// the options in effect, in the person's order
    pub options: Vec<String>,
    /// a held key repeats (KDE can also show accents instead, or nothing)
    pub repeats: bool,
    /// ms until a held key repeats
    pub delay: u32,
    /// repeats per second
    pub rate: f64,
    /// how KDE's own shortcut switches the language ("Alt+Shift", "Meta+Space")
    pub shortcuts: Vec<String>,
    /// KDE's shortcut can be set from here (its service runs)
    pub service: bool,
}

/// KDE's defaults (kcfg).
pub const DELAY: u32 = 600;
pub const RATE: f64 = 25.0;

/// A KConfig list: parted at commas that are not written as `\,`. `\0` stands for a list with one
/// empty text.
fn split(s: &str) -> Vec<String> {
    if s.is_empty() {
        return vec![];
    }
    let mut v = vec![String::new()];
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('0') | None => {}
                Some(c) => v.last_mut().unwrap().push(c),
            },
            ',' => v.push(String::new()),
            c => v.last_mut().unwrap().push(c),
        }
    }
    v
}

/// The other way; a list of nothing but empty texts is an empty one.
fn join<'a>(v: impl Iterator<Item = &'a str>) -> String {
    let v: Vec<String> = v.map(|x| x.replace('\\', "\\\\").replace(',', "\\,")).collect();
    if v.iter().all(String::is_empty) { String::new() } else { v.join(",") }
}

impl Keyboard {
    /// Read KDE's files. Off the UI thread.
    pub fn read() -> Keyboard {
        let layout: BTreeMap<&str, String> = ["LayoutList", "VariantList", "DisplayNames", "Options", "ResetOldOptions", "SwitchMode"].into_iter().filter_map(|k| Some((k, kread_opt("kxkbrc", "Layout", k)?))).collect();
        let keys: BTreeMap<&str, String> = ["KeyRepeat", "RepeatDelay", "RepeatRate"].into_iter().filter_map(|k| Some((k, kread_opt("kcminputrc", "Keyboard", k)?))).collect();
        let (system, variants, _) = if layout.get("LayoutList").is_some_and(|l| !l.trim_matches(',').is_empty()) { Default::default() } else { crate::settings::keyboard_now() };
        let shortcut = kread_opt("kglobalshortcutsrc", "KDE Keyboard Layout Switcher", "Switch to Next Keyboard Layout");
        let mut k = Keyboard::from(&layout, &keys, (&system, &variants), shortcut.as_deref());
        // (KDE writes its file a moment after a change; its service knows at once)
        if let Some(now) = langkeys::read() {
            k.service = true;
            k.shortcuts.retain(|s| !Pair::ALL.into_iter().any(|p| same_pair(s, p)));
            k.shortcuts.extend(now.iter().map(|p| p.name().to_string()));
        }
        k
    }

    fn from(l: &BTreeMap<&str, String>, k: &BTreeMap<&str, String>, system: (&str, &str), shortcut: Option<&str>) -> Keyboard {
        let get = |n: &str| l.get(n).map(String::as_str).unwrap_or("");
        let listed = !get("LayoutList").trim_matches(',').is_empty();
        let (list, variants) = if listed { (get("LayoutList"), get("VariantList")) } else { system };
        let (list, variants, labels) = (split(list), split(variants), if listed { split(get("DisplayNames")) } else { vec![] });
        let at = |v: &[String], i: usize| v.get(i).map(|s| s.trim().to_string()).unwrap_or_default();
        let layouts = (0..list.len()).map(|i| Layout { code: at(&list, i), variant: at(&variants, i), label: at(&labels, i) }).filter(|x| !x.code.is_empty()).collect();
        let num = |n: &str| k.get(n).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite());
        Keyboard {
            layouts,
            listed,
            share: Share::read(get("SwitchMode")),
            // KWin looks at them only with ResetOldOptions
            options: if get("ResetOldOptions") == "true" { split(get("Options")).into_iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect() } else { vec![] },
            repeats: k.get("KeyRepeat").is_none_or(|v| v == "repeat"),
            delay: num("RepeatDelay").map_or(DELAY, |v| v.clamp(100.0, 5000.0) as u32),
            rate: num("RepeatRate").map_or(RATE, |v| v.clamp(0.2, 200.0)),
            shortcuts: next_layout(shortcut),
            service: false,
        }
    }

    /// Add one at the end. False: it is there, or four are there.
    pub fn add(&mut self, l: Layout) -> bool {
        let ok = self.layouts.len() < MOST && !self.layouts.iter().any(|x| x.same(&l)) && valid(&l.code) && (l.variant.is_empty() || valid(&l.variant));
        if ok {
            self.layouts.push(l);
        }
        ok
    }

    /// Take one out; the last one stays, always.
    pub fn remove(&mut self, i: usize) -> bool {
        let ok = self.layouts.len() > 1 && i < self.layouts.len();
        if ok {
            self.layouts.remove(i);
        }
        ok
    }

    /// Another kind of the same language ("azerty"), in its place: XKB counts the languages by their
    /// places. False: not a name, or this very one is there already.
    pub fn set_variant(&mut self, i: usize, variant: &str) -> bool {
        let Some(l) = self.layouts.get(i) else { return false };
        let new = Layout { variant: variant.into(), ..l.clone() };
        let ok = (variant.is_empty() || valid(variant)) && !self.layouts.iter().any(|x| x.same(&new));
        if ok {
            self.layouts[i] = new;
        }
        ok
    }

    /// Would this change take away the last language that types a to z? Passwords, addresses and
    /// commands need one: ask first. `latin` says whether a layout does (the window reads that from
    /// the compiled keymap).
    pub fn loses_latin(&self, was: &Keyboard, latin: impl Fn(&Layout) -> bool) -> bool {
        was.layouts.iter().any(&latin) && !self.layouts.iter().any(&latin)
    }

    /// The first one is the one after sign-in.
    pub fn earlier(&mut self, i: usize) -> bool {
        let ok = i > 0 && i < self.layouts.len();
        if ok {
            self.layouts.swap(i - 1, i);
        }
        ok
    }

    /// The option of a family that is in effect ("" = none).
    pub fn chosen(&self, f: Family) -> &str {
        self.options.iter().find(|o| f.holds(o)).map_or("", String::as_str)
    }

    /// Choose among a family; every other option of the person stays.
    pub fn choose(&mut self, f: Family, option: &str) {
        self.options.retain(|o| !f.holds(o));
        if option.is_empty() {
            return;
        }
        // Caps Lock cannot do two things
        if f == Family::Caps {
            self.options.retain(|o| o != "grp:caps_toggle" && o != "compose:caps");
        }
        // nor can the right Ctrl
        if option == "compose:rctrl" {
            self.options.retain(|o| o != "grp:rctrl_toggle");
        }
        self.options.push(option.into());
    }

    /// Is this key pair in use, by the option or by KDE's own shortcut?
    pub fn switches(&self, option: &str) -> bool {
        self.options.iter().any(|o| o == option) || self.by_shortcut(option)
    }

    /// KDE's own shortcut has this pair: the option on top of it would switch twice.
    pub fn by_shortcut(&self, option: &str) -> bool {
        match (Pair::of_option(option), option) {
            (Some(p), _) => self.shortcuts.iter().any(|s| same_pair(s, p)),
            (None, "grp:ctrl_shift_toggle") => self.shortcuts.iter().any(|s| s.eq_ignore_ascii_case("Ctrl+Shift") || s.eq_ignore_ascii_case("Shift+Ctrl")),
            _ => false,
        }
    }

    /// Can this pair be switched here? (Not when KDE's shortcut has it and its service is away.)
    pub fn can_switch(&self, option: &str) -> bool {
        !self.by_shortcut(option) || self.service && Pair::of_option(option).is_some()
    }

    /// This pair is on by the XKB option, which also answers inside Alt+Shift+Tab. Off and on again
    /// makes it KDE's shortcut, which does not.
    pub fn old_way(&self, option: &str) -> bool {
        self.service && option == Pair::AltShift.option() && self.options.iter().any(|o| o == option)
    }

    /// A new choice is KDE's shortcut where that can be set, else the XKB option; one of before stays
    /// as it is until it is switched off.
    pub fn set_switch(&mut self, option: &str, on: bool) {
        if on && self.switches(option) || !self.can_switch(option) {
            return;
        }
        self.options.retain(|o| o != option);
        if let Some(p) = Pair::of_option(option).filter(|_| self.service) {
            self.shortcuts.retain(|s| !same_pair(s, p));
            if on {
                self.shortcuts.push(p.name().into());
            }
            return;
        }
        if on {
            match option {
                "grp:caps_toggle" => self.options.retain(|o| !Family::Caps.holds(o) && o != "compose:caps"),
                "grp:rctrl_toggle" => self.options.retain(|o| o != "compose:rctrl"),
                _ => {}
            }
            self.options.push(option.into());
        }
    }

    /// The pairs of KDE's shortcut to set to get from `was` to this.
    pub fn pairs(&self, was: &Keyboard) -> Vec<(Pair, bool)> {
        Pair::ALL.into_iter().map(|p| (p, self.by_shortcut(p.option()))).filter(|(p, on)| was.by_shortcut(p.option()) != *on).collect()
    }

    /// The keys to write to get from `was` to this: only what differs.
    pub fn steps(&self, was: &Keyboard) -> Vec<UserStep> {
        let mut v = vec![];
        let mut set = |file: &str, group: &str, key: &str, value: String| v.push(kconfig(file, group, key, value));
        if self.layouts != was.layouts {
            let l = &self.layouts;
            set("kxkbrc", "Layout", "LayoutList", join(l.iter().map(|x| x.code.as_str())));
            for (key, now, before) in [
                ("VariantList", join(l.iter().map(|x| x.variant.as_str())), join(was.layouts.iter().map(|x| x.variant.as_str()))),
                ("DisplayNames", join(l.iter().map(|x| x.label.as_str())), join(was.layouts.iter().map(|x| x.label.as_str()))),
            ] {
                // (without a list of KDE's own, the variants came from the system)
                if now != before || (!was.listed && !now.is_empty()) {
                    set("kxkbrc", "Layout", key, now);
                }
            }
            // KDE's own settings page shows the list only with this
            if !was.listed {
                set("kxkbrc", "Layout", "Use", "true".into());
            }
        }
        if self.share != was.share {
            set("kxkbrc", "Layout", "SwitchMode", self.share.id().into());
        }
        if self.options != was.options {
            set("kxkbrc", "Layout", "Options", join(self.options.iter().map(String::as_str)));
            // KWin takes the options only with this (and without it, `was` had none)
            set("kxkbrc", "Layout", "ResetOldOptions", "true".into());
        }
        if self.delay != was.delay {
            set("kcminputrc", "Keyboard", "RepeatDelay", self.delay.to_string());
        }
        if self.rate != was.rate {
            set("kcminputrc", "Keyboard", "RepeatRate", self.rate.to_string());
        }
        // (only on: "off" and "show accents" are KDE's own page's)
        if self.repeats && !was.repeats {
            set("kcminputrc", "Keyboard", "KeyRepeat", "repeat".into());
        }
        v
    }
}

pub(crate) fn kconfig(file: &str, group: &str, key: &str, value: String) -> UserStep {
    UserStep { tweak: "keyboard".into(), action: Action::Kconfig { file: file.into(), group: OneOrMany::One(group.into()), key: key.into(), value }, notify: vec![] }
}

/// The keys of KDE's shortcut "Switch to Next Keyboard Layout" (`keys,default,name`; more than one
/// is parted by a tab). Not in the file: KDE's default.
fn next_layout(line: Option<&str>) -> Vec<String> {
    let keys = match line {
        Some(l) => l.split(',').next().unwrap_or("").replace("\\t", "\t"),
        None => "Meta+Alt+K".into(),
    };
    keys.split('\t').map(str::trim).filter(|k| !k.is_empty() && *k != "none").map(String::from).collect()
}

fn same_pair(s: &str, p: Pair) -> bool {
    let turned = p.name().split_once('+').map(|(a, b)| format!("{b}+{a}"));
    s.eq_ignore_ascii_case(p.name()) || p == Pair::AltShift && turned.is_some_and(|t| s.eq_ignore_ascii_case(&t))
}

/// A layout's or variant's name as XKB writes them.
fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

/// One change or undo at a time: what a run finds before it is kept in one place for the process.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Set these keys now, as a run of its own. Returns the run, for [`undo`]. When a step fails, what
/// was set before it is put back.
pub fn change(steps: &[UserStep]) -> Result<String> {
    change_by("keyboard", steps)
}

/// Everything that differs, KDE's files and its shortcut, as one run with one Undo. None: nothing did.
pub fn change_to(now: &Keyboard, was: &Keyboard) -> Result<Option<String>> {
    let (steps, pairs) = (now.steps(was), now.pairs(was));
    if steps.is_empty() && pairs.is_empty() {
        return Ok(None);
    }
    change_with("keyboard", &steps, &pairs).map(Some)
}

/// [`change`], with who asked for it in the history.
pub(crate) fn change_by(by: &str, steps: &[UserStep]) -> Result<String> {
    change_with(by, steps, &[])
}

fn change_with(by: &str, steps: &[UserStep], pairs: &[(Pair, bool)]) -> Result<String> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let run = apply::new_run_id();
    apply::capture_before(&run, steps);
    let bad = steps.iter().find_map(|s| apply::run_user_step(&run, s).err());
    let bad = bad.or_else(|| pairs.iter().find_map(|(p, on)| langkeys::set(&run, *p, *on).err()));
    apply::notify_after(&run, steps, &[]);
    apply::settle(&run);
    let _ = crate::state::record_run("apply", &serde_json::json!({ "run": run, "plan": {}, "failures": bad.iter().count(), "by": by }));
    match bad {
        None => Ok(run),
        Some(e) => {
            let _ = put_back(&run);
            Err(e)
        }
    }
}

/// Put back what [`change`] set. What was changed since stays; false: nothing was left to put back.
pub fn undo(run: &str) -> Result<bool> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    put_back(run)
}

fn put_back(run: &str) -> Result<bool> {
    let u = apply::plan_undo(run);
    if u.user.is_empty() {
        return Ok(false);
    }
    let errors: Vec<String> = u.user.iter().filter_map(|e: &Entry| apply::undo_user(run, e).err()).collect();
    apply::notify_after_undo(&u.user);
    apply::record_undo(run, &u.job.run, errors.len());
    match errors.into_iter().next() {
        None => Ok(true),
        Some(e) => Err(e),
    }
}

/// The kinds of Arabic that come with both rows of digits: (123, ١٢٣).
const DIGITS: &[(&str, &str)] = &[("", "digits"), ("azerty", "azerty_digits")];

impl Layout {
    /// Does it type ١٢٣ (true) or 123? None: not Arabic, or a kind that has only its own.
    pub fn eastern(&self) -> Option<bool> {
        let v = self.variant.as_str();
        DIGITS.iter().filter(|_| self.code == "ara").find(|d| d.0 == v || d.1 == v).map(|d| d.1 == v)
    }

    /// The variant with the other digits, everything else the same.
    pub fn with_digits(&self, eastern: bool) -> Option<&'static str> {
        let v = self.variant.as_str();
        DIGITS.iter().filter(|_| self.code == "ara").find(|d| d.0 == v || d.1 == v).map(|d| if eastern { d.1 } else { d.0 })
    }
}

/// The layout people of a language (with its country, where that matters) mostly have.
const SPOKEN: &[(&str, &str)] = &[
    ("ar", "ara"), ("bg", "bg"), ("bn", "bd"), ("cs", "cz"), ("da", "dk"), ("de_CH", "ch"), ("de", "de"), ("el", "gr"), ("en_GB", "gb"), ("en", "us"), ("es_ES", "es"), ("es", "latam"), ("et", "ee"), ("fa", "ir"), ("fi", "fi"),
    ("fr_BE", "be"), ("fr_CA", "ca"), ("fr", "fr"), ("he", "il"), ("hr", "hr"), ("hu", "hu"), ("is", "is"), ("it", "it"), ("lt", "lt"), ("lv", "lv"), ("nb", "no"), ("nl_BE", "be"), ("nn", "no"), ("pl", "pl"), ("pt_BR", "br"), ("pt", "pt"),
    ("ro", "ro"), ("ru", "ru"), ("sk", "sk"), ("sl", "si"), ("sr", "rs"), ("sv", "se"), ("th", "th"), ("tr", "tr"), ("uk", "ua"), ("ur", "pk"), ("vi", "vn"),
];

/// The layout for a locale ("ar_SA.UTF-8").
fn spoken(locale: &str) -> Option<&'static str> {
    let l = locale.split(['.', '@']).next()?;
    SPOKEN.iter().find(|(k, _)| l == *k || l.strip_prefix(k).is_some_and(|r| r.starts_with('_'))).map(|x| x.1)
}

/// The language to offer: the first of these locales (the interface's, then the formats') whose
/// keyboard is missing. Not English while some layout types a to z, and none when all places are taken.
/// A French keyboard is there: Arabic comes in its French kind.
pub fn suggested<'a>(have: &[Layout], locales: impl IntoIterator<Item = &'a str>, latin: impl Fn(&Layout) -> bool) -> Option<Layout> {
    if have.len() >= MOST {
        return None;
    }
    let code = locales.into_iter().filter_map(spoken).find(|c| !have.iter().any(|l| l.code == *c) && !(matches!(*c, "us" | "gb") && have.iter().any(&latin)))?;
    Some(Layout::new(code, arabic_kind(code, have)))
}

/// The kind of keyboard to mark first when this language is added.
pub fn arabic_kind(code: &str, have: &[Layout]) -> &'static str {
    let french = |l: &Layout| matches!(l.code.as_str(), "fr" | "be") || l.variant.contains("azerty");
    if code == "ara" && have.first().is_some_and(french) { "azerty" } else { "" }
}

/// The locales of this session, the interface's first.
pub fn locales() -> Vec<String> {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let ui = get("LC_ALL").or_else(|| get("LC_MESSAGES")).or_else(|| get("LANG"));
    let list = get("LANGUAGE").into_iter().flat_map(|l| l.split(':').map(String::from).collect::<Vec<_>>());
    list.chain(ui).chain(["LC_TIME", "LC_NUMERIC", "LC_MONETARY"].into_iter().filter_map(get)).collect()
}

/// A layout one can add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub code: String,
    pub variant: String,
    /// "Arabic (AZERTY)", in the person's language where XKB has it
    pub name: String,
}

/// Every layout and variant of this system, by name. `lang` "ar": XKB's own translation.
pub fn known(lang: &str) -> Vec<Known> {
    let text = std::fs::read_to_string(LIST).unwrap_or_default();
    let mut words = BTreeMap::new();
    for f in ["xkeyboard-config", "xkeyboard-config-2"] {
        if let Ok(b) = std::fs::read(format!("/usr/share/locale/{lang}/LC_MESSAGES/{f}.mo")) {
            words.extend(mo(&b).unwrap_or_default());
        }
    }
    let mut v = parse_known(&text);
    for k in &mut v {
        if let Some(t) = words.get(&k.name).filter(|t| !t.is_empty()) {
            k.name = t.clone();
        }
    }
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}

fn parse_known(text: &str) -> Vec<Known> {
    let mut part = "";
    let mut v = vec![];
    for l in text.lines() {
        if let Some(p) = l.strip_prefix('!') {
            part = p.trim();
            continue;
        }
        let Some((id, rest)) = l.trim().split_once(char::is_whitespace) else { continue };
        let rest = rest.trim();
        match part {
            "layout" if id != "custom" => v.push(Known { code: id.into(), variant: String::new(), name: rest.into() }),
            "variant" => {
                if let Some((code, name)) = rest.split_once(':') {
                    v.push(Known { code: code.trim().into(), variant: id.into(), name: name.trim().into() });
                }
            }
            _ => {}
        }
    }
    v
}

/// The texts of a gettext catalogue (.mo, little endian as every PC here writes it).
fn mo(b: &[u8]) -> Option<BTreeMap<String, String>> {
    let u = |at: usize| b.get(at..at.checked_add(4)?).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize);
    if u(0)? != 0x9504_12de {
        return None;
    }
    let (n, from, to) = (u(8)?, u(12)?, u(16)?);
    let text = |table: usize, i: usize| -> Option<String> {
        let at = table.checked_add(i.checked_mul(8)?)?;
        let (len, start) = (u(at)?, u(at + 4)?);
        String::from_utf8(b.get(start..start.checked_add(len)?)?.to_vec()).ok()
    };
    let mut m = BTreeMap::new();
    for i in 0..n.min(b.len() / 8) {
        let (Some(id), Some(t)) = (text(from, i), text(to, i)) else { continue };
        // (a text with a context in front: "context\u{4}text")
        m.insert(id.rsplit('\u{4}').next().unwrap_or("").to_string(), t);
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kb(layout: &[(&'static str, &str)], shortcut: Option<&str>) -> Keyboard {
        let l = layout.iter().map(|(k, v)| (*k, v.to_string())).collect();
        Keyboard::from(&l, &BTreeMap::new(), ("us,ara", ",digits"), shortcut)
    }

    fn written(v: &[UserStep]) -> Vec<(String, String)> {
        v.iter()
            .map(|s| match &s.action {
                Action::Kconfig { key, value, .. } => (key.clone(), value.clone()),
                a => panic!("{a:?}"),
            })
            .collect()
    }

    fn pair(k: &str, v: &str) -> (String, String) {
        (k.into(), v.into())
    }

    #[test]
    fn adding_a_language_keeps_every_other() {
        let was = kb(&[("LayoutList", "us,fr"), ("VariantList", ",azerty"), ("DisplayNames", "A\\,B,")], None);
        assert_eq!(was.layouts[0].label, "A,B");
        let mut now = was.clone();
        assert!(now.add(Layout::new("ara", "")));
        assert_eq!(written(&now.steps(&was)), [pair("LayoutList", "us,fr,ara"), pair("VariantList", ",azerty,"), pair("DisplayNames", "A\\,B,,")]);
        assert!(!now.add(Layout::new("ara", "")), "there already");
        assert!(now.add(Layout::new("ara", "mac")), "a variant is another one");
        assert!(!now.add(Layout::new("de", "")), "four at most");
        assert!(!kb(&[], None).add(Layout::new("de,us", "")), "not a name");
    }

    #[test]
    fn the_systems_languages_come_along_when_kde_has_no_list() {
        let was = kb(&[], None);
        assert!(!was.listed);
        let mut now = was.clone();
        assert!(now.earlier(1));
        assert_eq!(written(&now.steps(&was)), [pair("LayoutList", "ara,us"), pair("VariantList", "digits,"), pair("Use", "true")]);
        assert!(was.steps(&was).is_empty(), "nothing chosen, nothing written");
    }

    #[test]
    fn the_last_language_stays() {
        let mut k = kb(&[("LayoutList", "us")], None);
        assert!(!k.remove(0) && !k.remove(7) && !k.earlier(0) && k.layouts.len() == 1);
        // a list with one variant, empty: an empty list, never KDE's mark for "one empty text"
        assert_eq!(join([""].into_iter()), "");
        assert_eq!(split("\\0"), [""]);
    }

    #[test]
    fn a_key_change_keeps_the_persons_other_options() {
        let was = kb(&[("Options", "terminate:ctrl_alt_bksp,caps:super,grp:caps_toggle"), ("ResetOldOptions", "true")], None);
        assert_eq!(was.chosen(Family::Caps), "caps:super", "one of their own is shown as it is");
        let mut k = was.clone();
        k.choose(Family::Caps, "caps:escape");
        k.choose(Family::AltWin, "altwin:swap_alt_win");
        assert_eq!(written(&k.steps(&was)), [pair("Options", "terminate:ctrl_alt_bksp,caps:escape,altwin:swap_alt_win"), pair("ResetOldOptions", "true")]);
        k.set_switch("grp:caps_toggle", true);
        assert_eq!(k.chosen(Family::Caps), "", "Caps Lock does one thing");
        k.choose(Family::AltWin, "");
        assert_eq!(k.options, ["terminate:ctrl_alt_bksp", "grp:caps_toggle"]);
    }

    #[test]
    fn options_kwin_ignores_are_not_switched_on_by_the_way() {
        let was = kb(&[("Options", "caps:none")], None);
        assert!(was.options.is_empty());
        let mut k = was.clone();
        k.choose(Family::Compose, "compose:ralt");
        assert_eq!(written(&k.steps(&was))[0], pair("Options", "compose:ralt"));
    }

    #[test]
    fn a_pair_kdes_shortcut_has_is_not_set_twice() {
        let mut k = kb(&[], Some("Alt+Shift\tMeta+Space,Meta+Alt+K,Switch to Next Keyboard Layout"));
        assert!(k.switches("grp:alt_shift_toggle") && k.by_shortcut("grp:win_space_toggle") && !k.switches("grp:ctrl_shift_toggle"));
        k.set_switch("grp:alt_shift_toggle", true);
        assert!(k.options.is_empty());
        k.set_switch("grp:ctrl_shift_toggle", true);
        assert_eq!(k.options, ["grp:ctrl_shift_toggle"]);
        assert_eq!(next_layout(None), ["Meta+Alt+K"]);
        assert!(next_layout(Some("none,Meta+Alt+K,x")).is_empty());
    }

    #[test]
    fn a_new_choice_is_kdes_shortcut_and_an_old_one_stays() {
        let alt = "grp:alt_shift_toggle";
        let was = Keyboard { service: true, ..kb(&[("Options", alt), ("ResetOldOptions", "true")], None) };
        let mut k = was.clone();
        k.set_switch(alt, true);
        assert_eq!(k, was, "on already, by the person's own option");
        assert!(k.old_way(alt));
        k.set_switch("grp:win_space_toggle", true);
        assert!(k.steps(&was).is_empty(), "no option for a new one");
        assert_eq!(k.pairs(&was), [(Pair::WinSpace, true)]);
        // off and on again: the new way
        k.set_switch(alt, false);
        assert!(!k.switches(alt) && k.options.is_empty());
        k.set_switch(alt, true);
        assert!(k.by_shortcut(alt) && !k.old_way(alt) && k.options.is_empty());
        assert_eq!(k.shortcuts[0], "Meta+Alt+K", "KDE's own key stays");
        assert_eq!(k.pairs(&was), [(Pair::AltShift, true), (Pair::WinSpace, true)]);
        assert_eq!(written(&k.steps(&was))[0], pair("Options", ""));
        // the service away: what the shortcut has cannot be switched, what is free goes the old way
        let mut k = kb(&[], Some("Shift+Alt,Meta+Alt+K,x"));
        assert!(!k.can_switch(alt) && k.can_switch("grp:win_space_toggle"));
        k.set_switch(alt, false);
        assert!(k.switches(alt));
        k.set_switch("grp:win_space_toggle", true);
        assert_eq!(k.options, ["grp:win_space_toggle"]);
    }

    #[test]
    fn the_digits_change_in_their_place() {
        for (i, list) in [(1, "us,ara"), (0, "ara,us,fr"), (2, "us,fr,ara,de")] {
            let was = kb(&[("LayoutList", list)], None);
            let mut k = was.clone();
            assert_eq!(k.layouts[i].eastern(), Some(false));
            assert!(k.set_variant(i, k.layouts[i].with_digits(true).unwrap()));
            let mut v = vec![""; list.split(',').count()];
            v[i] = "digits";
            assert_eq!(written(&k.steps(&was)), [pair("LayoutList", list), pair("VariantList", &v.join(","))]);
            assert_eq!(k.layouts[i].with_digits(false), Some(""));
        }
        assert_eq!(Layout::new("ara", "azerty").with_digits(true), Some("azerty_digits"));
        assert_eq!((Layout::new("ara", "mac").eastern(), Layout::new("us", "").eastern()), (None, None));
        let mut k = kb(&[("LayoutList", "ara,ara"), ("VariantList", ",digits")], None);
        assert!(!k.set_variant(0, "digits") && !k.set_variant(9, "") && !k.set_variant(0, "a b"), "there already, no place, no name");
    }

    #[test]
    fn the_last_language_of_a_to_z_is_noticed() {
        let latin = |l: &Layout| l.code != "ara";
        let was = kb(&[("LayoutList", "us,ara,ara"), ("VariantList", ",,digits")], None);
        let mut k = was.clone();
        assert!(k.remove(1) && !k.loses_latin(&was, latin));
        assert!(k.remove(0) && k.loses_latin(&was, latin));
        assert!(!k.loses_latin(&k, latin), "there was none before either");
    }

    #[test]
    fn the_persons_language_is_offered_once() {
        let latin = |l: &Layout| l.code != "ara";
        let s = |have: &[(&str, &str)], loc: &[&str]| {
            let h: Vec<Layout> = have.iter().map(|(c, v)| Layout::new(c, v)).collect();
            suggested(&h, loc.iter().copied(), latin).map(|l| (l.code, l.variant))
        };
        let is = |c: &str, v: &str| Some((c.to_string(), v.to_string()));
        assert_eq!(s(&[("us", "")], &["ar_SA.UTF-8"]), is("ara", ""));
        assert_eq!(s(&[("us", "")], &["en_US.UTF-8", "ar_EG.UTF-8"]), is("ara", ""), "from the formats");
        assert_eq!(s(&[("fr", "")], &["ar_MA.UTF-8"]), is("ara", "azerty"));
        assert_eq!(s(&[("us", ""), ("ara", "digits")], &["ar"]), None);
        assert_eq!(s(&[("fr", "")], &["en_GB.UTF-8"]), None, "one can write English");
        assert_eq!(s(&[("ara", "")], &["en_GB.UTF-8"]), is("gb", ""));
        assert_eq!(s(&[("us", "")], &["C.UTF-8", "POSIX", ""]), None);
        assert_eq!(s(&[("a", ""), ("b", ""), ("c", ""), ("d", "")], &["ar"]), None, "no place left");
        assert_eq!((spoken("de_CH"), spoken("de_AT@euro"), spoken("ary")), (Some("ch"), Some("de"), None));
    }

    #[test]
    fn the_modes_are_kdes_words() {
        for s in [Share::All, Share::Desktop, Share::App, Share::Window] {
            assert_eq!(kb(&[("SwitchMode", &s.id().to_lowercase())], None).share, s);
        }
        assert_eq!(kb(&[("SwitchMode", "x")], None).share, Share::All);
    }

    #[test]
    fn numbers_out_of_kdes_range_are_brought_in() {
        let k = |d: &str, r: &str| Keyboard::from(&BTreeMap::new(), &[("RepeatDelay", d.to_string()), ("RepeatRate", r.to_string())].into(), ("us", ""), None);
        assert_eq!((k("5", "9999").delay, k("5", "9999").rate), (100, 200.0));
        assert_eq!((k("x", "NaN").delay, k("x", "NaN").rate), (DELAY, RATE));
    }

    #[test]
    fn the_list_of_layouts_is_read() {
        let v = parse_known("! model\n  pc105 Generic\n! layout\n  us              English (US)\n  custom  A user-defined custom Layout\n! variant\n  chr             us: Cherokee\n! option\n  grp  Switching\n");
        assert_eq!(v.len(), 2);
        assert_eq!((v[1].code.as_str(), v[1].variant.as_str(), v[1].name.as_str()), ("us", "chr", "Cherokee"));
        assert!(mo(b"").is_none() && mo(&[0xde, 0x12, 4, 0x95, 0, 0, 0, 0, 255, 255, 255, 255, 1, 0, 0, 0, 1, 0, 0, 0]).is_some_and(|m| m.is_empty()));
    }
}
