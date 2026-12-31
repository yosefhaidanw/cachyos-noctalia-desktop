//! The language of the whole PC, as KDE keeps it for one person: `[Translations] LANGUAGE` in
//! plasma-localerc, which Plasma hands to every program at the next sign-in. No password, nothing
//! to fetch, and one step back. It has nothing to do with the language of our own windows
//! (Center's studio.json, Studio's settings.json): each stays when the other changes.
use crate::apply::UserStep;
use crate::tweaks::{Action, OneOrMany};
use crate::{now, settings, Result};

const FILE: &str = "plasma-localerc";

/// By whom the history knows such a change.
pub const BY: &str = "language";

#[derive(Debug, Clone, PartialEq)]
pub struct PcLanguage {
    /// what the programs speak now
    pub now: String,
    /// and after the next sign-in
    pub next: String,
    /// KDE's setting is heard (not under the bare "C" locale, which has no languages)
    pub works: bool,
}

/// KDE is the desktop here, so that somebody reads what is set.
pub fn here() -> bool {
    crate::system::have("kwriteconfig6") && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|x| x == "KDE"))
}

pub fn read() -> PcLanguage {
    let conf = std::fs::read_to_string("/etc/locale.conf").unwrap_or_default();
    let of = |k: &str| conf.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=').map(|v| v.trim_matches(['"', '\'']).to_string()));
    look(|k| std::env::var(k).ok(), |g, k| settings::kread_opt(FILE, g, k), of)
}

fn look(env: impl Fn(&str) -> Option<String>, kde: impl Fn(&str, &str) -> Option<String>, conf: impl Fn(&str) -> Option<String>) -> PcLanguage {
    let full = |v: Option<String>| v.filter(|v| !v.trim().is_empty());
    let env = |k: &str| full(env(k));
    let messages = env("LC_ALL").or_else(|| env("LC_MESSAGES")).or_else(|| env("LANG"));
    let now = match &messages {
        Some(m) if real(m) => code(&env("LANGUAGE").unwrap_or_else(|| m.clone())),
        _ => "en".into(),
    };
    let locale = full(kde("Formats", "LC_ALL")).or_else(|| full(kde("Formats", "LC_MESSAGES"))).or_else(|| full(kde("Formats", "LANG"))).or_else(|| full(conf("LANG"))).or(messages);
    let works = locale.as_deref().is_some_and(real);
    let next = if works { full(kde("Translations", "LANGUAGE")).or_else(|| full(conf("LANGUAGE"))).or(locale).map_or("en".into(), |l| code(&l)) } else { "en".into() };
    PcLanguage { now, next, works }
}

fn real(locale: &str) -> bool {
    !matches!(locale.split('.').next().unwrap_or(""), "" | "C" | "POSIX")
}

/// "ar_EG.UTF-8:en" → "ar". The country counts only where it is another language to read.
fn code(v: &str) -> String {
    let one = v.split(':').find(|x| !x.trim().is_empty()).unwrap_or("en").split(['.', '@']).next().unwrap_or("en").trim();
    let lang = one.split('_').next().unwrap_or(one);
    if ["pt", "zh"].contains(&lang) { one.to_string() } else { lang.to_string() }
}

/// A language by its own name.
pub fn name(code: &str) -> &str {
    const NAMES: &[(&str, &str)] = &[
        ("ar", "العربية"), ("en", "English"), ("de", "Deutsch"), ("fr", "Français"), ("es", "Español"), ("it", "Italiano"), ("pt", "Português"), ("pt_BR", "Português (Brasil)"),
        ("nl", "Nederlands"), ("tr", "Türkçe"), ("ru", "Русский"), ("uk", "Українська"), ("pl", "Polski"), ("cs", "Čeština"), ("sk", "Slovenčina"), ("hu", "Magyar"), ("ro", "Română"),
        ("sv", "Svenska"), ("da", "Dansk"), ("nb", "Norsk"), ("fi", "Suomi"), ("el", "Ελληνικά"), ("he", "עברית"), ("fa", "فارسی"), ("ur", "اردو"), ("hi", "हिन्दी"), ("id", "Indonesia"),
        ("ja", "日本語"), ("ko", "한국어"), ("zh_CN", "简体中文"), ("zh_TW", "繁體中文"),
    ];
    NAMES.iter().find(|n| n.0 == code).map_or(code, |n| n.1)
}

/// What KDE's own page writes: the language, and English for what is not translated. (English stands
/// alone: whatever comes after it would be taken, for English has no translations to be found.)
fn value(code: &str) -> String {
    if code == "en" { "en_US".into() } else { format!("{code}:en_US") }
}

/// The whole PC speaks this from the next sign-in on. The run, for `now::undo`.
pub fn set(code: &str) -> Result<String> {
    if code.is_empty() || code.len() > 12 || !code.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_') {
        return Err(format!("no such language: {code:?}"));
    }
    let action = Action::Kconfig { file: FILE.into(), group: OneOrMany::One("Translations".into()), key: "LANGUAGE".into(), value: value(code) };
    now::change(BY, &[UserStep { tweak: String::new(), action, notify: vec![] }], |_| Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(env: &[(&str, &str)], kde: &[(&str, &str)], conf: &[(&str, &str)]) -> (String, String, bool) {
        let of = |l: &[(&str, &str)], k: &str| l.iter().find(|x| x.0 == k).map(|x| x.1.to_string());
        let p = look(|k| of(env, k), |_, k| of(kde, k), |k| of(conf, k));
        (p.now, p.next, p.works)
    }

    #[test]
    fn what_it_is_and_what_it_will_be() {
        let is = |a: (String, String, bool), b: (&str, &str, bool)| assert_eq!((a.0.as_str(), a.1.as_str(), a.2), b);
        let en = [("LANG", "en_US.UTF-8")];
        is(at(&en, &en, &en), ("en", "en", true));
        // chosen a moment ago: the programs that are open still speak the old one
        is(at(&en, &[("LANG", "en_US.UTF-8"), ("LANGUAGE", "ar:en_US")], &en), ("en", "ar", true));
        // signed in with it, and then taken back
        is(at(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "ar:en_US")], &en, &en), ("ar", "en", true));
        // an Arabic installation that is to speak English
        let ar = [("LANG", "ar_EG.UTF-8")];
        is(at(&ar, &[("LANG", "ar_EG.UTF-8"), ("LANGUAGE", "en_US")], &ar), ("ar", "en", true));
        is(at(&[("LANG", "pt_BR.UTF-8")], &[], &[("LANG", "pt_BR.UTF-8")]), ("pt_BR", "pt_BR", true));
        // no language is heard here
        is(at(&[("LANG", "C.UTF-8"), ("LANGUAGE", "ar")], &[], &[("LANG", "C.UTF-8")]), ("en", "en", false));
        is(at(&[], &[], &[]), ("en", "en", false));
    }

    #[test]
    fn what_is_written() {
        assert_eq!((value("ar"), value("en"), value("de")), ("ar:en_US".into(), "en_US".into(), "de:en_US".into()));
        assert!(["", "a b", "../x", "ar:en"].iter().all(|c| set(c).is_err()));
        assert_eq!((name("ar"), name("en"), name("xx")), ("العربية", "English", "xx"));
    }
}
