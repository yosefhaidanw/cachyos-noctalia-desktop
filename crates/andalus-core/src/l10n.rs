//! Translations of the data (catalog, tweaks, profiles) and of the texts the engine generates
//! (plan steps, checks, warnings, the helper's operations).
//!
//! English is the data itself and the templates in the code, so English output never depends on
//! a file. Other languages live in `data/i18n/<lang>/*.toml`, all files of a language merged:
//!
//! ```toml
//! [category.browsers]
//! name = "المتصفحات"
//!
//! [app.brave]
//! description = "…"
//! notes = "…"
//!
//! [tweak.keyd-win-search]      # also: preset.<id>, profile.<file stem>, look_section.<id>,
//!                              # look_choice.<id>, look_preset.<id>
//! name = "…"
//! description = "…"
//!
//! [template]                   # engine texts, by the key given in `t!(…)`
//! install = "تثبيت {}"
//! ```
//!
//! A missing translation falls back to English. Engine texts are [`Text`]s: a template key, the
//! English template and typed arguments. Package names, paths and commands ([`Arg::Code`]) stay as
//! they are; in a right-to-left language they are isolated left-to-right (U+2066 … U+2069).
use crate::catalog::{App, Category, Preset};
use crate::profile::Profile;
use crate::tweaks::Tweak;
use serde::{Serialize, Serializer};
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Lang {
    #[default]
    En,
    Ar,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ar => "ar",
        }
    }

    pub fn rtl(self) -> bool {
        self == Lang::Ar
    }

    /// Languages with a translation directory.
    pub const TRANSLATED: &'static [Lang] = &[Lang::Ar];
}

/// The language of the whole session, as gettext picks it: the messages locale is the first set of
/// `LC_ALL`, `LC_MESSAGES`, `LANG`; under a real locale (not C/POSIX) the first entry of
/// `LANGUAGE` (what KDE's System Settings › Language writes) takes precedence. Arabic only when
/// that says Arabic; English for everything else, including no locale at all.
pub fn session_lang() -> Lang {
    session_lang_from(|k| std::env::var(k).ok())
}

/// [`session_lang`] over any environment (for tests).
pub fn session_lang_from(get: impl Fn(&str) -> Option<String>) -> Lang {
    let set = |k: &str| get(k).filter(|v| !v.trim().is_empty());
    let Some(msgs) = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| set(k)) else { return Lang::En };
    let base = msgs.split(['.', '@']).next().unwrap_or("");
    if base == "C" || base == "POSIX" {
        return Lang::En;
    }
    let first = set("LANGUAGE").and_then(|l| l.split(':').find(|x| !x.trim().is_empty()).map(str::to_string));
    if is_ar_code(first.as_deref().unwrap_or(&msgs)) { Lang::Ar } else { Lang::En }
}

/// "ar", "ar_EG", "ar_EG.UTF-8", "ar@latin"… but not "arn" (Mapudungun) or "en".
pub fn is_ar_code(code: &str) -> bool {
    let c = code.trim();
    c.strip_prefix("ar").is_some_and(|rest| rest.is_empty() || rest.starts_with(['_', '.', '@', '-']))
}

/// `kind.id.field` → text, for every file of `data/i18n/<lang>/`.
pub type Table = HashMap<String, String>;

fn flatten(prefix: &str, v: &toml::Value, out: &mut Table, dups: &mut Vec<String>) {
    match v {
        toml::Value::Table(t) => {
            for (k, v) in t {
                let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten(&key, v, out, dups);
            }
        }
        toml::Value::String(s) => {
            if out.insert(prefix.to_string(), s.clone()).is_some() {
                dups.push(prefix.to_string());
            }
        }
        other => dups.push(format!("{prefix}: not a string ({})", other.type_str())),
    }
}

/// Read every `*.toml` of `dir` into one table. Errors: unreadable or invalid files, keys given
/// twice (in one file or across files), values that are not strings.
pub fn load_dir(dir: &std::path::Path) -> crate::Result<Table> {
    let mut out = Table::new();
    let mut problems = vec![];
    for f in crate::data::tomls(dir) {
        let text = crate::data::read(&f)?;
        let v: toml::Value = toml::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
        let mut dups = vec![];
        flatten("", &v, &mut out, &mut dups);
        problems.extend(dups.into_iter().map(|d| format!("{}: {d}", f.file_name().unwrap_or_default().to_string_lossy())));
    }
    if problems.is_empty() { Ok(out) } else { Err(format!("translations: duplicate or invalid keys: {}", problems.join(", "))) }
}

/// Does `s` start, in reading order, with a left-to-right letter (a brand, a path)? Text views
/// pick a paragraph's direction from its first strong letter, so such a right-to-left text
/// needs a right-to-left mark in front.
fn starts_ltr(s: &str) -> bool {
    for c in s.chars() {
        let u = c as u32;
        let rtl = matches!(u, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF) || c == '\u{200F}';
        if rtl {
            return false;
        }
        if c.is_alphabetic() || c == '\u{200E}' {
            return true;
        }
    }
    false
}

/// `s` for a right-to-left language: an RLM in front when it starts with Latin text.
pub fn rtl_start(s: String) -> String {
    if starts_ltr(&s) { format!("\u{200F}{s}") } else { s }
}

/// The two apps are called what the system's language calls them (as the app menu, the window list
/// and the task bar do), also when the window itself is set to Arabic: on an English system
/// "Andalus Center" inside the Arabic texts too.
pub fn own_names(ar: &str, system: Lang) -> String {
    if system == Lang::Ar {
        return ar.to_string();
    }
    let mut s = ar.to_string();
    for (name, en) in [("مركز أندلس", "Andalus Center"), ("استوديو أندلس", "Andalus Studio")] {
        // (a one-letter word stays joined to the name with a stroke: لاستوديو → لـ Andalus Studio)
        for p in ["ل", "ب", "ك"] {
            s = s.replace(&format!(" {p}{name}"), &format!(" {p}ـ {en}"));
        }
        s = s.replace(name, en);
    }
    s
}

fn table(lang: Lang) -> Option<&'static Table> {
    static AR: OnceLock<Table> = OnceLock::new();
    match lang {
        Lang::En => None,
        // a broken file only costs the translation, never the app
        Lang::Ar => Some(AR.get_or_init(|| {
            let t = load_dir(&crate::data::dir().join("i18n/ar")).unwrap_or_default();
            let system = session_lang();
            t.into_iter().map(|(k, v)| (k, rtl_start(own_names(&v, system)))).collect()
        })),
    }
}

/// The translation of `key` (`app.brave.description`, `template.install`, …), if there is one.
pub fn lookup(lang: Lang, key: &str) -> Option<&'static str> {
    table(lang)?.get(key).map(String::as_str).filter(|s| !s.is_empty())
}

/// `kind.id.field` in `lang`, else `en`.
pub fn field<'a>(lang: Lang, kind: &str, id: &str, field: &str, en: &'a str) -> &'a str {
    if lang == Lang::En || en.is_empty() {
        return en;
    }
    lookup(lang, &format!("{kind}.{id}.{field}")).unwrap_or(en)
}

impl Category {
    pub fn name_in(&self, l: Lang) -> &str {
        field(l, "category", &self.id, "name", &self.name)
    }
}

impl App {
    /// Brands stay as they are; only descriptive names ("Core Fonts", "Disk Tools") are translated.
    pub fn name_in(&self, l: Lang) -> &str {
        field(l, "app", &self.id, "name", &self.name)
    }
    pub fn description_in(&self, l: Lang) -> &str {
        field(l, "app", &self.id, "description", &self.description)
    }
    /// What can go wrong with it ("" = nothing special).
    pub fn caution_in(&self, l: Lang) -> &str {
        field(l, "app", &self.id, "caution", &self.caution)
    }
    pub fn notes_in(&self, l: Lang) -> &str {
        field(l, "app", &self.id, "notes", &self.notes)
    }
}

impl Preset {
    pub fn name_in(&self, l: Lang) -> &str {
        field(l, "preset", &self.id, "name", &self.name)
    }
    pub fn description_in(&self, l: Lang) -> &str {
        field(l, "preset", &self.id, "description", &self.description)
    }
}

impl Tweak {
    /// `app:<id>` tweaks (an app's setup) are named after the app.
    pub fn name_in(&self, l: Lang) -> String {
        match self.id.strip_prefix("app:") {
            Some(app) => setup_name(l, app, self.name.trim_end_matches(": setup")),
            None => field(l, "tweak", &self.id, "name", &self.name).to_string(),
        }
    }
    pub fn description_in(&self, l: Lang) -> &str {
        field(l, "tweak", &self.id, "description", &self.description)
    }
    pub fn notes_in(&self, l: Lang) -> &str {
        field(l, "tweak", &self.id, "notes", &self.notes)
    }
}

/// "<App>: setup" (the plan's entry for an app's `setup` actions).
pub fn setup_name(l: Lang, app_id: &str, app_name: &str) -> String {
    t!("app_setup", "{}: setup", Arg::data("app", app_id, "name", app_name)).render(l)
}

impl Profile {
    /// `id` = the file stem in data/profiles (profiles carry no id of their own).
    pub fn name_in(&self, id: &str, l: Lang) -> &str {
        field(l, "profile", id, "name", &self.name)
    }
    pub fn description_in(&self, id: &str, l: Lang) -> &str {
        field(l, "profile", id, "description", &self.description)
    }
}

/// A parameter of a [`Text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    /// package names, paths, commands, numbers, brand names: as they are (isolated left-to-right
    /// inside right-to-left text)
    Code(String),
    /// a data text (a tweak's name, …) by its translation key, with the English to fall back to
    Data { key: String, en: String },
    /// a nested engine text
    Text(Text),
}

impl Arg {
    /// The `field` of `kind` `id` (`Arg::data("tweak", "ntsync", "name", &t.name)`).
    pub fn data(kind: &str, id: &str, field: &str, en: &str) -> Arg {
        Arg::Data { key: format!("{kind}.{id}.{field}"), en: en.to_string() }
    }

    fn render(&self, l: Lang) -> String {
        match self {
            Arg::Code(s) if l.rtl() && !s.is_empty() => format!("\u{2066}{s}\u{2069}"),
            Arg::Code(s) => s.clone(),
            Arg::Data { key, en } => match lookup(l, key) {
                Some(t) => t.to_string(),
                None if l.rtl() && !en.is_empty() => format!("\u{2066}{en}\u{2069}"),
                None => en.clone(),
            },
            Arg::Text(t) => t.render(l),
        }
    }

    fn english(&self) -> String {
        match self {
            Arg::Code(s) => s.clone(),
            Arg::Data { en, .. } => en.clone(),
            Arg::Text(t) => t.to_string(),
        }
    }
}

impl From<String> for Arg {
    fn from(s: String) -> Arg {
        Arg::Code(s)
    }
}
impl From<&String> for Arg {
    fn from(s: &String) -> Arg {
        Arg::Code(s.clone())
    }
}
impl From<&str> for Arg {
    fn from(s: &str) -> Arg {
        Arg::Code(s.to_string())
    }
}
impl From<usize> for Arg {
    fn from(n: usize) -> Arg {
        Arg::Code(n.to_string())
    }
}
impl From<Text> for Arg {
    fn from(t: Text) -> Arg {
        Arg::Text(t)
    }
}

/// A text the engine generates: a template key, the English template (`{}` = the next argument)
/// and the arguments. `Display` and `Serialize` give the English text, unchanged from the plain
/// strings these replaced; [`Text::render`] gives it in another language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// `template.<key>` in the translation files; "" = not translatable (an outside message)
    pub key: &'static str,
    pub en: &'static str,
    pub args: Vec<Arg>,
}


impl Text {
    /// A message from outside (a tool's error, an exported profile's name): shown as it is.
    pub fn plain(s: impl Into<String>) -> Text {
        Text { key: "", en: "{}", args: vec![Arg::Code(s.into())] }
    }

    /// The `i`-th argument as English text.
    pub fn arg(&self, i: usize) -> Option<String> {
        self.args.get(i).map(Arg::english)
    }

    /// The `i`-th argument in `l`.
    pub fn arg_in(&self, i: usize, l: Lang) -> Option<String> {
        self.args.get(i).map(|a| a.render(l))
    }

    /// `{}` = the next argument; `{1}` … `{9}` = that argument (translations may reorder).
    fn fill(template: &str, args: impl Iterator<Item = String>) -> String {
        let args: Vec<String> = args.collect();
        let mut out = String::new();
        let mut next = 0;
        let mut rest = template;
        while let Some(p) = rest.find('{') {
            out.push_str(&rest[..p]);
            let tail = &rest[p..];
            let b = tail.as_bytes();
            if let Some(after) = tail.strip_prefix("{}") {
                out.push_str(args.get(next).map_or("", String::as_str));
                next += 1;
                rest = after;
            } else if b.len() >= 3 && (b'1'..=b'9').contains(&b[1]) && b[2] == b'}' {
                out.push_str(args.get((b[1] - b'1') as usize).map_or("", String::as_str));
                rest = &tail[3..];
            } else {
                out.push('{');
                rest = &tail[1..];
            }
        }
        out.push_str(rest);
        out
    }

    pub fn render(&self, l: Lang) -> String {
        if l == Lang::En {
            return self.to_string();
        }
        if self.key.is_empty() {
            // an outside message stays as it is (still isolated when it is Latin text in RTL)
            return self.args.iter().map(|a| a.render(l)).collect::<Vec<_>>().join(" ");
        }
        match lookup(l, &format!("template.{}", self.key)) {
            Some(tpl) if l.rtl() => rtl_start(Self::fill(tpl, self.args.iter().map(|a| a.render(l)))),
            Some(tpl) => Self::fill(tpl, self.args.iter().map(|a| a.render(l))),
            // no translation of this template: all of it in English, isolated as a whole
            None if l.rtl() => format!("\u{2066}{self}\u{2069}"),
            None => self.to_string(),
        }
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&Self::fill(self.en, self.args.iter().map(Arg::english)))
    }
}

impl Serialize for Text {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

impl From<&str> for Text {
    fn from(s: &str) -> Text {
        Text::plain(s)
    }
}
impl From<String> for Text {
    fn from(s: String) -> Text {
        Text::plain(s)
    }
}


/// Every `t!("key", "English", …)` in the core's sources: (file, key, English template).
#[cfg(test)]
pub(crate) fn templates_in_sources() -> Vec<(String, String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut v = vec![];
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "rs") {
            continue;
        }
        let src = std::fs::read_to_string(&p).unwrap();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        for (i, _) in src.match_indices("t!(") {
            let Some(s) = src[i + 3..].trim_start().strip_prefix('"') else { continue };
            let Some(kend) = s.find('"') else { continue };
            let key = &s[..kend];
            let rest = s[kend + 1..].trim_start();
            let Some(rest) = rest.strip_prefix(',') else { continue };
            let rest = rest.trim_start();
            let Some(rest) = rest.strip_prefix('"') else { continue };
            // the English literal, with \" escapes
            let mut en = String::new();
            let mut chars = rest.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(n) = chars.next() {
                            en.push(n);
                        }
                    }
                    '"' => break,
                    c => en.push(c),
                }
            }
            if key == "key" {
                continue;
            }
            v.push((name.clone(), key.to_string(), en));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    #[test]
    fn session_lang_follows_the_messages_locale() {
        use super::{session_lang_from, Lang};
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|p| p.0 == k).map(|p| p.1.to_string());
        assert_eq!(session_lang_from(env(&[])), Lang::En);
        assert_eq!(session_lang_from(env(&[("LANG", "en_US.UTF-8")])), Lang::En);
        assert_eq!(session_lang_from(env(&[("LANG", "ar_EG.UTF-8")])), Lang::Ar);
        assert_eq!(session_lang_from(env(&[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "ar_SA.UTF-8")])), Lang::Ar);
        assert_eq!(session_lang_from(env(&[("LANG", "ar_EG.UTF-8"), ("LC_MESSAGES", "en_US.UTF-8")])), Lang::En);
        assert_eq!(session_lang_from(env(&[("LANG", "ar_EG.UTF-8"), ("LC_ALL", "en_US.UTF-8")])), Lang::En);
        // formats only (LC_TIME, LC_NUMERIC…) never change the language
        assert_eq!(session_lang_from(env(&[("LANG", "en_US.UTF-8"), ("LC_TIME", "ar_EG.UTF-8")])), Lang::En);
        // LANGUAGE: its first entry wins under a real locale, not under C
        assert_eq!(session_lang_from(env(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "ar:en")])), Lang::Ar);
        assert_eq!(session_lang_from(env(&[("LANG", "ar_EG.UTF-8"), ("LANGUAGE", "en_US:ar")])), Lang::En);
        assert_eq!(session_lang_from(env(&[("LANG", "C.UTF-8"), ("LANGUAGE", "ar")])), Lang::En);
        assert_eq!(session_lang_from(env(&[("LANGUAGE", "ar")])), Lang::En);
        assert_eq!(session_lang_from(env(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "")])), Lang::En);
        assert_eq!(session_lang_from(env(&[("LANG", "arn_CL.UTF-8")])), Lang::En);
        assert_eq!(session_lang_from(env(&[("LANG", "ar")])), Lang::Ar);
    }

    #[test]
    fn the_apps_are_called_what_the_system_calls_them() {
        assert_eq!(own_names("حول مركز أندلس", Lang::En), "حول Andalus Center");
        assert_eq!(own_names("الاختصار صار لاستوديو أندلس.", Lang::En), "الاختصار صار لـ Andalus Studio.");
        assert_eq!(own_names("حول مركز أندلس", Lang::Ar), "حول مركز أندلس");
        assert_eq!(own_names("سطح مكتب أندلس", Lang::En), "سطح مكتب أندلس");
    }

    use super::*;
    use crate::catalog::Catalog;
    use std::collections::{BTreeMap, BTreeSet};

    /// The repository's data, not an installed /usr/share/andalus (which may be older).
    fn pin() {
        crate::data::force_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    }

    fn ar() -> Table {
        pin();
        load_dir(&crate::data::dir().join("i18n/ar")).expect("data/i18n/ar parses")
    }

    fn placeholders(s: &str) -> usize {
        s.matches("{}").count()
    }

    /// A translation uses the arguments of an English template with `n` of them: `{}` n times,
    /// or every `{1}`…`{n}` (any order).
    fn uses_args(tr: &str, n: usize) -> bool {
        let seq = placeholders(tr);
        let idx: BTreeSet<usize> = (1..=9).filter(|i| tr.contains(&format!("{{{i}}}"))).collect();
        (seq == n && idx.is_empty()) || (seq == 0 && idx == (1..=n).collect())
    }

    /// The fields each kind may translate.
    fn fields(kind: &str) -> &'static [&'static str] {
        match kind {
            "category" => &["name", "description"],
            "app" => &["name", "description", "notes", "caution"],
            "tweak" => &["name", "description", "notes"],
            "preset" | "profile" | "look_section" | "look_choice" | "look_preset" => &["name", "description"],
            "role" | "distro" => &["name"],
            _ => &[],
        }
    }

    /// What must be translated: key → English.
    fn wanted() -> BTreeMap<String, String> {
        let cat = Catalog::load().expect("catalog");
        let tweaks = crate::tweaks::load().expect("tweaks");
        let mut w = BTreeMap::new();
        let mut put = |k: String, en: &str| {
            if !en.trim().is_empty() {
                w.insert(k, en.to_string());
            }
        };
        for c in &cat.categories {
            put(format!("category.{}.name", c.id), &c.name);
            put(format!("category.{}.description", c.id), &c.description);
        }
        // every app is shown (the extra ones under "Show more")
        // app names are optional (brands stay as they are): allowed, not required
        for a in &cat.apps {
            put(format!("app.{}.description", a.id), &a.description);
            put(format!("app.{}.notes", a.id), &a.notes);
            put(format!("app.{}.caution", a.id), &a.caution);
        }
        for p in &cat.presets {
            put(format!("preset.{}.name", p.id), &p.name);
            put(format!("preset.{}.description", p.id), &p.description);
        }
        for t in &tweaks {
            put(format!("tweak.{}.name", t.id), &t.name);
            put(format!("tweak.{}.description", t.id), &t.description);
            put(format!("tweak.{}.notes", t.id), &t.notes);
        }
        for (id, p) in Profile::builtin() {
            put(format!("profile.{id}.name"), &p.name);
            put(format!("profile.{id}.description"), &p.description);
        }
        for r in &cat.roles {
            put(format!("role.{}.name", r.id), &r.name);
        }
        let look = crate::look::load().expect("appearance");
        for x in &look.sections {
            put(format!("look_section.{}.name", x.id), &x.name);
            put(format!("look_section.{}.description", x.id), &x.description);
        }
        for x in &look.choices {
            put(format!("look_choice.{}.name", x.id), &x.name);
            put(format!("look_choice.{}.description", x.id), &x.description);
        }
        for x in &look.presets {
            put(format!("look_preset.{}.name", x.id), &x.name);
            put(format!("look_preset.{}.description", x.id), &x.description);
        }
        w
    }

    /// Names that may be translated but need not be (brands): apps and distribution apps.
    fn app_names() -> BTreeSet<String> {
        let cat = Catalog::load().expect("catalog");
        cat.apps.iter().map(|a| format!("app.{}.name", a.id)).chain(cat.preinstalled.iter().map(|p| format!("distro.{}.name", p.id))).collect()
    }

    #[test]
    fn english_is_unchanged_and_arabic_isolates_code() {
        pin();
        let t = t!("pkg_install", "install {}", "keyd ufw");
        assert_eq!(t.to_string(), "install keyd ufw");
        assert_eq!(t.render(Lang::En), "install keyd ufw");
        assert_eq!(serde_json::to_string(&t).unwrap(), "\"install keyd ufw\"");
        let ar = t.render(Lang::Ar);
        assert!(ar.contains("\u{2066}keyd ufw\u{2069}"), "{ar}");
        assert!(!ar.contains("install"), "translated: {ar}");
        // nested texts and data arguments
        let n = t!("now", "{} (now: {})", t!("ufw_enable", "firewall on (deny incoming by default)"), "disabled");
        assert_eq!(n.to_string(), "firewall on (deny incoming by default) (now: disabled)");
        let d = t!("name", "{}", Arg::data("tweak", "ntsync", "name", "NTSync for Wine and Proton"));
        assert_eq!(d.to_string(), "NTSync for Wine and Proton");
        assert_ne!(d.render(Lang::Ar), d.to_string());
        // an outside message stays as it is
        assert_eq!(Text::plain("pacman: error").render(Lang::En), "pacman: error");
        // right-to-left text that starts with a Latin word gets a right-to-left mark
        assert_eq!(rtl_start("Brave: نظيف".into()), "\u{200F}Brave: نظيف");
        assert_eq!(rtl_start("نظيف Brave".into()), "نظيف Brave");
        assert_eq!(rtl_start("(Brave) نظيف".into()), "\u{200F}(Brave) نظيف");
        assert!(field(Lang::Ar, "tweak", "brave-debloat", "name", "x").starts_with('\u{200F}'));
    }

    #[test]
    fn arabic_files_parse_and_refer_to_existing_ids() {
        let ar = ar();
        let w = wanted();
        let templates: BTreeSet<String> = templates_in_sources().into_iter().map(|(_, k, _)| k).collect();
        let mut bad = vec![];
        for (k, v) in &ar {
            if v.chars().any(|c| c.is_control()) {
                bad.push(format!("{k}: control characters"));
            }
            match k.split_once('.') {
                Some(("template", key)) => {
                    if !templates.contains(key) {
                        bad.push(format!("{k}: no t!(\"{key}\", …) in crates/andalus-core/src"));
                    }
                }
                Some((kind, rest)) => {
                    let Some((_, field)) = rest.rsplit_once('.') else {
                        bad.push(format!("{k}: expected {kind}.<id>.<field>"));
                        continue;
                    };
                    if !fields(kind).contains(&field) {
                        bad.push(format!("{k}: unknown kind or field"));
                    } else if !w.contains_key(k) && !app_names().contains(k) {
                        bad.push(format!("{k}: no such id, or its English text is empty"));
                    }
                }
                None => bad.push(format!("{k}: not <kind>.<id>.<field>")),
            }
        }
        assert!(bad.is_empty(), "data/i18n/ar has keys that match nothing:\n  {}", bad.join("\n  "));
    }

    #[test]
    fn every_template_has_one_english_text_and_an_arabic_one() {
        let ar = ar();
        let mut en: BTreeMap<String, (String, String)> = BTreeMap::new();
        let mut bad = vec![];
        for (file, key, text) in templates_in_sources() {
            if let Some((f0, e0)) = en.get(&key) {
                if *e0 != text {
                    bad.push(format!("template {key}: \"{e0}\" ({f0}) vs \"{text}\" ({file})"));
                }
                continue;
            }
            match ar.get(&format!("template.{key}")) {
                None => bad.push(format!("missing: [template] {key} = …   # \"{text}\" ({file})")),
                Some(a) if !uses_args(a, placeholders(&text)) => bad.push(format!("template {key}: does not use the arguments of \"{text}\"")),
                _ => {}
            }
            en.insert(key, (file, text));
        }
        assert!(en.len() > 40, "templates found in the sources: {}", en.len());
        assert!(bad.is_empty(), "engine templates:\n  {}", bad.join("\n  "));
    }

    /// Fails with the list of what has no Arabic yet (new apps, tweaks, presets, profiles).
    #[test]
    fn arabic_covers_all_data() {
        let ar = ar();
        let w = wanted();
        let missing: Vec<String> = w.iter().filter(|(k, _)| !ar.contains_key(*k)).map(|(k, en)| format!("{k}   # {en}")).collect();
        let mut by_kind: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for k in w.keys() {
            let e = by_kind.entry(k.split('.').next().unwrap_or("")).or_default();
            e.0 += 1;
            if ar.contains_key(k) {
                e.1 += 1;
            }
        }
        let report: Vec<String> = by_kind.iter().map(|(k, (all, have))| format!("{k}: {have}/{all}")).collect();
        eprintln!("Arabic coverage: {}", report.join(", "));
        assert!(missing.is_empty(), "{} text(s) have no Arabic in data/i18n/ar/*.toml ({}):\n  {}", missing.len(), report.join(", "), missing.join("\n  "));
    }
}
