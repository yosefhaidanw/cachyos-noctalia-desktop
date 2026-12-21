//! English or Arabic for the texts that have both (the first-run card, the shortcuts help, the
//! taskbar settings). The language: `ANDALUS_LANG` (en|ar), else the one chosen in Andalus Center
//! (~/.config/andalus/studio.json "language"), else the session locale.
use std::sync::OnceLock;

fn detect() -> bool {
    if let Ok(v) = std::env::var("ANDALUS_LANG") {
        return v.starts_with("ar");
    }
    let cfg = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| crate::paths::expand_home("~/.config"))
        .join("andalus/studio.json");
    if let Some(l) = std::fs::read(cfg)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("language").and_then(|l| l.as_str()).map(String::from))
    {
        return l.starts_with("ar");
    }
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .is_some_and(|v| v.starts_with("ar"))
}

pub fn is_arabic() -> bool {
    static AR: OnceLock<bool> = OnceLock::new();
    *AR.get_or_init(detect)
}

/// The text in the UI language.
pub fn t(en: &'static str, ar: &'static str) -> &'static str {
    if is_arabic() { ar } else { en }
}

/// Text direction for widgets that carry translated text.
pub fn direction() -> gtk::TextDirection {
    if is_arabic() { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr }
}
