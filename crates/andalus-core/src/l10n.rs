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
//! [tweak.keyd-win-search]      # also: preset.<id>, profile.<file stem>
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

fn table(lang: Lang) -> Option<&'static Table> {
    static AR: OnceLock<Table> = OnceLock::new();
    match lang {
        Lang::En => None,
        // a broken file only costs the translation, never the app
        Lang::Ar => Some(AR.get_or_init(|| load_dir(&crate::data::dir().join("i18n/ar")).unwrap_or_default())),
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
    pub fn description_in(&self, l: Lang) -> &str {
        field(l, "app", &self.id, "description", &self.description)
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
pub fn setup_name(l: Lang, _app_id: &str, app_name: &str) -> String {
    t!("app_setup", "{}: setup", app_name).render(l)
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

    fn fill(template: &str, args: impl Iterator<Item = String>) -> String {
        let mut out = String::new();
        let mut it = args;
        let mut rest = template;
        while let Some(p) = rest.find("{}") {
            out.push_str(&rest[..p]);
            if let Some(a) = it.next() {
                out.push_str(&a);
            }
            rest = &rest[p + 2..];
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

impl PartialEq<&str> for Text {
    fn eq(&self, o: &&str) -> bool {
        self.to_string() == *o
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
        for (i, _) in src.match_indices("t!(\"") {
            // not the macro's own definition / docs
            let s = &src[i + 4..];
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
