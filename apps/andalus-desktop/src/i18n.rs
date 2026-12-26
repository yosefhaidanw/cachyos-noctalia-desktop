//! English or Arabic for every text of Andalus Studio. The language: `ANDALUS_LANG` (en|ar), else
//! the one picked in the Studio's own settings (settings.json "language"), else the session's:
//! Arabic only when the whole system is Arabic, English otherwise. Decided once per process; a
//! new choice restarts the resident instance (app::relaunch).
use std::sync::OnceLock;

/// The language the Studio shows, from an explicit override, the saved choice and the session.
/// `choice` is "" (follow the system), "en" or "ar"; `env` reads an environment variable.
pub fn decide(choice: &str, env: impl Fn(&str) -> Option<String>) -> bool {
    if let Some(v) = env("ANDALUS_LANG").filter(|v| !v.trim().is_empty()) {
        return is_ar_code(&v);
    }
    match choice {
        "ar" => true,
        "en" => false,
        _ => session_is_arabic(env),
    }
}

/// The session's language as gettext picks it: the messages locale is the first set of `LC_ALL`,
/// `LC_MESSAGES`, `LANG`; under a real locale (not C/POSIX) the first entry of `LANGUAGE` (what
/// KDE's System Settings › Language writes) takes precedence. Formats (LC_TIME…) never count.
/// (The same rule as andalus_core::l10n::session_lang; the Studio stays independent of it.)
pub fn session_is_arabic(env: impl Fn(&str) -> Option<String>) -> bool {
    let set = |k: &str| env(k).filter(|v| !v.trim().is_empty());
    let Some(msgs) = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| set(k)) else { return false };
    let base = msgs.split(['.', '@']).next().unwrap_or("");
    if base == "C" || base == "POSIX" {
        return false;
    }
    let first = set("LANGUAGE").and_then(|l| l.split(':').find(|x| !x.trim().is_empty()).map(str::to_string));
    is_ar_code(first.as_deref().unwrap_or(&msgs))
}

/// "ar", "ar_EG", "ar_EG.UTF-8", "ar@latin"… but not "arn" or "en".
fn is_ar_code(code: &str) -> bool {
    let c = code.trim();
    c.strip_prefix("ar").is_some_and(|rest| rest.is_empty() || rest.starts_with(['_', '.', '@', '-']))
}

fn detect() -> bool {
    decide(&crate::settings::load().language, |k| std::env::var(k).ok())
}

pub fn is_arabic() -> bool {
    static AR: OnceLock<bool> = OnceLock::new();
    *AR.get_or_init(detect)
}

/// The text in the UI language.
pub fn t(en: &'static str, ar: &'static str) -> &'static str {
    if is_arabic() { ar } else { en }
}

/// A size as text ("3840×2160"): in Arabic the two numbers would change places around the sign, so
/// it is isolated left-to-right.
pub fn size(w: impl std::fmt::Display, h: impl std::fmt::Display) -> String {
    size_in(is_arabic(), w, h)
}

fn size_in(rtl: bool, w: impl std::fmt::Display, h: impl std::fmt::Display) -> String {
    if rtl { format!("\u{2066}{w}×{h}\u{2069}") } else { format!("{w}×{h}") }
}

/// Text direction for widgets that carry translated text.
pub fn direction() -> gtk::TextDirection {
    if is_arabic() { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr }
}

/// The app's name: in the system's language, as in the app menu, whatever the window's own is.
pub fn app_name() -> &'static str {
    static AR: OnceLock<bool> = OnceLock::new();
    if *AR.get_or_init(|| session_is_arabic(|k| std::env::var(k).ok())) { "استوديو أندلس" } else { "Andalus Studio" }
}

/// [`t`] for a text with the app's name in it ("{}").
pub fn tn(en: &'static str, ar: &'static str) -> String {
    t(en, ar).replace("{}", app_name())
}

#[cfg(test)]
mod tests {
    use super::{decide, session_is_arabic};

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| pairs.iter().find(|p| p.0 == k).map(|p| p.1.to_string())
    }

    #[test]
    fn english_unless_the_whole_system_is_arabic() {
        assert!(!session_is_arabic(env(&[])));
        assert!(!session_is_arabic(env(&[("LANG", "en_US.UTF-8")])));
        assert!(session_is_arabic(env(&[("LANG", "ar_EG.UTF-8")])));
        assert!(session_is_arabic(env(&[("LANG", "ar")])));
        assert!(session_is_arabic(env(&[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "ar_SA.UTF-8")])));
        assert!(!session_is_arabic(env(&[("LANG", "ar_EG.UTF-8"), ("LC_MESSAGES", "en_US.UTF-8")])));
        assert!(!session_is_arabic(env(&[("LANG", "ar_EG.UTF-8"), ("LC_ALL", "en_US.UTF-8")])));
        // Arabic formats (dates, numbers) alone keep English texts
        assert!(!session_is_arabic(env(&[("LANG", "en_US.UTF-8"), ("LC_TIME", "ar_EG.UTF-8"), ("LC_NUMERIC", "ar_EG.UTF-8")])));
        // LANGUAGE: the first entry, and only under a real locale
        assert!(session_is_arabic(env(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "ar:en")])));
        assert!(!session_is_arabic(env(&[("LANG", "ar_EG.UTF-8"), ("LANGUAGE", "en_US:ar")])));
        assert!(!session_is_arabic(env(&[("LANG", "C.UTF-8"), ("LANGUAGE", "ar")])));
        assert!(!session_is_arabic(env(&[("LANGUAGE", "ar")])));
        assert!(!session_is_arabic(env(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "")])));
        assert!(!session_is_arabic(env(&[("LANG", "arn_CL.UTF-8")])));
    }

    #[test]
    fn sizes_keep_their_order_in_arabic() {
        assert_eq!(super::size_in(true, 3840, 2160), "\u{2066}3840×2160\u{2069}");
        assert_eq!(super::size_in(false, 3840, 2160), "3840×2160");
    }

    #[test]
    fn the_studio_choice_wins_over_the_system_and_the_override_over_both() {
        assert!(decide("ar", env(&[("LANG", "en_US.UTF-8")])));
        assert!(!decide("en", env(&[("LANG", "ar_EG.UTF-8")])));
        assert!(decide("", env(&[("LANG", "ar_EG.UTF-8")])));
        assert!(!decide("", env(&[("LANG", "en_US.UTF-8")])));
        assert!(!decide("bogus", env(&[("LANG", "en_US.UTF-8")])));
        assert!(!decide("ar", env(&[("ANDALUS_LANG", "en"), ("LANG", "ar_EG.UTF-8")])));
        assert!(decide("en", env(&[("ANDALUS_LANG", "ar")])));
        assert!(!decide("", env(&[("ANDALUS_LANG", ""), ("LANG", "en_US.UTF-8")])));
    }
}
