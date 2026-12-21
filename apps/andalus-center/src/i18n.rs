//! The string table: English and Arabic, chosen at runtime (no gettext). Arabic also turns the
//! whole UI right-to-left (`gtk::Widget::set_default_direction`).
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static ARABIC: AtomicBool = AtomicBool::new(false);

pub fn set_arabic(on: bool) {
    ARABIC.store(on, Ordering::Relaxed);
}

pub fn is_arabic() -> bool {
    ARABIC.load(Ordering::Relaxed)
}

/// The language for data texts (catalog, tweaks, plans: andalus_core::l10n).
pub fn lang() -> andalus_core::l10n::Lang {
    if is_arabic() { andalus_core::l10n::Lang::Ar } else { andalus_core::l10n::Lang::En }
}

/// An app's name for display: a descriptive name translated, a brand as it is (isolated
/// left-to-right inside Arabic text, so "Core Fonts (Noto + Emoji + CJK)" keeps its brackets).
pub fn app_name(a: &andalus_core::catalog::App) -> String {
    let n = a.name_in(lang());
    if is_arabic() && !n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) {
        format!("\u{2066}{n}\u{2069}")
    } else {
        n.to_string()
    }
}

/// An engine text in the current language.
pub fn tx(t: &andalus_core::l10n::Text) -> String {
    t.render(lang())
}

fn table() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static T: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    // an Arabic string that starts with a Latin word gets a right-to-left mark (once, kept for
    // the program's life): GTK picks a paragraph's direction from its first strong letter
    T.get_or_init(|| {
        crate::strings_more::all()
            .map(|(k, en, ar)| {
                let fixed = andalus_core::l10n::rtl_start(ar.to_string());
                let ar: &'static str = if fixed.len() == ar.len() { ar } else { Box::leak(fixed.into_boxed_str()) };
                (*k, (*en, ar))
            })
            .collect()
    })
}

pub fn try_tr(key: &str) -> Option<&'static str> {
    table().get(key).map(|(en, ar)| if is_arabic() && !ar.is_empty() { *ar } else { *en })
}

/// The text for `key` in the current language (the key itself when missing).
pub fn tr(key: &'static str) -> &'static str {
    match try_tr(key) {
        Some(s) => s,
        None => {
            if cfg!(debug_assertions) {
                eprintln!("andalus-center: missing string '{key}'");
            }
            key
        }
    }
}

/// `tr(key)` with each `{}` replaced by the next argument.
pub fn trf(key: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut it = args.iter();
    let mut rest = tr(key);
    while let Some(p) = rest.find("{}") {
        out.push_str(&rest[..p]);
        if let Some(a) = it.next() {
            out.push_str(&a.to_string());
        }
        rest = &rest[p + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_both_languages_and_no_duplicates() {
        let mut seen = std::collections::BTreeSet::new();
        for (k, en, ar) in crate::strings_more::all() {
            assert!(seen.insert(*k), "duplicate key {k}");
            assert!(!en.is_empty() && !ar.is_empty(), "{k}: missing a translation");
            assert_eq!(en.matches("{}").count(), ar.matches("{}").count(), "{k}: placeholders differ");
        }
    }

    #[test]
    fn every_used_key_exists() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = vec![];
        // src/ and src/pages/
        let mut files: Vec<std::path::PathBuf> = vec![];
        for d in [dir.clone(), dir.join("pages")] {
            files.extend(std::fs::read_dir(&d).unwrap().flatten().map(|e| e.path()));
        }
        assert!(files.iter().any(|p| p.ends_with("pages/review.rs")), "the pages were not scanned");
        for p in files {
            if p.extension().is_none_or(|x| x != "rs") || p.ends_with("strings.rs") {
                continue;
            }
            let t = std::fs::read_to_string(&p).unwrap();
            for pat in ["tr(\"", "trf(\""] {
                for (i, _) in t.match_indices(pat) {
                    let s = &t[i + pat.len()..];
                    let k = &s[..s.find('"').unwrap()];
                    if table().get(k).is_none() {
                        missing.push(format!("{}: {k}", p.file_name().unwrap().to_string_lossy()));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "missing strings: {missing:#?}");
    }
}
