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

/// This app's name: in the system's language, whatever the window's own is.
pub fn own_name() -> &'static str {
    match andalus_core::l10n::session_lang() {
        andalus_core::l10n::Lang::Ar => "مركز أندلس",
        andalus_core::l10n::Lang::En => "Andalus Center",
    }
}

fn table() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static T: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    // an Arabic string that starts with a Latin word gets a right-to-left mark (once, kept for
    // the program's life): GTK picks a paragraph's direction from its first strong letter
    T.get_or_init(|| {
        let system = andalus_core::l10n::session_lang();
        crate::strings_more::all()
            .map(|(k, en, ar)| {
                let fixed = andalus_core::l10n::rtl_start(andalus_core::l10n::own_names(ar, system));
                let ar: &'static str = if fixed == *ar { ar } else { Box::leak(fixed.into_boxed_str()) };
                (*k, (*en, ar))
            })
            .collect()
    })
}

pub fn try_tr(key: &str) -> Option<&'static str> {
    table().get(key).map(|(en, ar)| if is_arabic() && !ar.is_empty() { *ar } else { *en })
}

/// A text in English and in Arabic.
#[cfg(test)]
pub fn both(key: &str) -> Option<(&'static str, &'static str)> {
    table().get(key).copied()
}

/// A text in both languages, one per line (what the search looks through).
pub fn pair(key: &str) -> String {
    table().get(key).map(|(en, ar)| format!("{en}\n{ar}")).unwrap_or_default()
}

/// A percentage as each language writes it: "10%" in English, "10٪" in Arabic (no space).
pub fn percent(n: u32) -> String {
    if is_arabic() { format!("\u{2066}{n}٪\u{2069}") } else { format!("{n}%") }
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

/// A text with a count: the English singular or plural, or the Arabic form for `n`
/// (strings_more/plural.rs). `{n}` is the count, each `{}` the next argument.
pub fn trn(key: &'static str, n: usize, args: &[&dyn std::fmt::Display]) -> String {
    plural_in(key, n, args, is_arabic())
}

fn plural_in(key: &str, n: usize, args: &[&dyn std::fmt::Display], arabic: bool) -> String {
    use crate::strings_more::plural::arabic_form;
    let Some((_, en, ar)) = crate::strings_more::plural::all().find(|(k, _, _)| *k == key) else {
        if cfg!(debug_assertions) {
            eprintln!("andalus-center: missing plural '{key}'");
        }
        return format!("{key} {n}");
    };
    let form = if arabic { ar[arabic_form(n as u64)] } else { en[usize::from(n != 1)] };
    let mut out = String::new();
    let mut it = args.iter();
    let mut rest = form.replace("{n}", &n.to_string());
    while let Some(p) = rest.find("{}") {
        out.push_str(&rest[..p]);
        if let Some(a) = it.next() {
            out.push_str(&a.to_string());
        }
        rest = rest[p + 2..].to_string();
    }
    out.push_str(&rest);
    if arabic { andalus_core::l10n::rtl_start(out) } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every text the sources name is there.
    #[test]
    fn no_text_is_missing() {
        fn read(d: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
                if e.is_dir() {
                    read(&e, out);
                } else if e.extension().is_some_and(|x| x == "rs") {
                    out.push((e.display().to_string(), std::fs::read_to_string(&e).unwrap()));
                }
            }
        }
        let mut files = vec![];
        read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut files);
        let known: std::collections::BTreeSet<&str> = crate::strings_more::all().map(|t| t.0).chain(crate::strings_more::plural::all().map(|t| t.0)).collect();
        let mut missing = vec![];
        for (f, s) in &files {
            for call in ["tr(\"", "trf(\"", "trn(\""] {
                for (i, _) in s.match_indices(call) {
                    let key = s[i + call.len()..].split('"').next().unwrap_or("");
                    if !s[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') && key.contains('.') && !known.contains(key) {
                        missing.push(format!("{key} ({f})"));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "no text for {missing:?}");
    }

    #[test]
    fn every_key_has_both_languages_and_no_duplicates() {
        let mut seen = std::collections::BTreeSet::new();
        for (k, en, ar) in crate::strings_more::all() {
            assert!(seen.insert(*k), "duplicate key {k}");
            assert!(!en.is_empty() && !ar.is_empty(), "{k}: missing a translation");
            assert_eq!(en.matches("{}").count(), ar.matches("{}").count(), "{k}: placeholders differ");
        }
        for (k, en, ar) in crate::strings_more::plural::all() {
            assert!(seen.insert(*k), "duplicate key {k}");
            let args = en[1].matches("{}").count();
            assert!(en.iter().chain(ar).all(|s| !s.is_empty() && s.matches("{}").count() == args), "{k}: placeholders differ");
            // the singular and the dual name the number in words; the others show it
            assert!(en[1].contains("{n}") && ar[3..].iter().all(|s| s.contains("{n}")), "{k}: the count is missing");
            assert!(!ar[1].contains("{n}") && !ar[2].contains("{n}"), "{k}: Arabic one/two say it in words");
        }
    }

    #[test]
    fn arabic_plural_forms_follow_the_last_two_digits() {
        use crate::strings_more::plural::arabic_form;
        let f: Vec<usize> = [0, 1, 2, 3, 10, 11, 99, 100, 101, 102, 103, 111, 1000].iter().map(|&n| arabic_form(n)).collect();
        assert_eq!(f, [0, 1, 2, 3, 3, 4, 4, 5, 5, 5, 3, 4, 5]);
        assert_eq!(plural_in("done.fail", 1, &[], false), "Finished with 1 problem");
        assert_eq!(plural_in("done.fail", 3, &[], false), "Finished with 3 problems");
        assert_eq!(plural_in("hist.n", 1, &[], false), "1 change");
        assert_eq!(plural_in("done.fail", 2, &[], true), "انتهى مع مشكلتين");
        assert_eq!(plural_in("done.fail", 12, &[], true), "انتهى مع 12 مشكلةً");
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
            for pat in ["tr(\"", "trf(\"", "trn(\""] {
                for (i, _) in t.match_indices(pat) {
                    let s = &t[i + pat.len()..];
                    let k = &s[..s.find('"').unwrap()];
                    let known = if pat == "trn(\"" { crate::strings_more::plural::all().any(|p| p.0 == k) } else { table().get(k).is_some() };
                    if !known {
                        missing.push(format!("{}: {k}", p.file_name().unwrap().to_string_lossy()));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "missing strings: {missing:#?}");
    }
}
