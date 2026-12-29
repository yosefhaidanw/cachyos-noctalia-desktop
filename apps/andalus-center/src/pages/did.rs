//! What a run did, in the words of the pages: the names from [`andalus_core::told`] in the window's
//! language.
use crate::i18n::{lang, tr, trf, trn};
use andalus_core::part::Refusal;
use andalus_core::told::{self, Told};

/// One thing a run did.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub name: String,
    pub what: told::What,
}

impl Thing {
    /// The setting (tweak) behind it, as the record names it.
    pub fn setting(&self) -> Option<&str> {
        match &self.what {
            told::What::Setting(id) => Some(id),
            _ => None,
        }
    }
}

fn here(v: Vec<told::Thing>) -> Vec<Thing> {
    v.into_iter().map(|t| Thing { name: t.name(lang()).to_string(), what: t.what }).collect()
}

/// The names and the records, read once. Not on the UI thread.
#[derive(Default)]
pub struct Names(Told);

impl Names {
    pub fn read() -> Names {
        Names(Told::read())
    }

    pub fn setting(&self, id: &str, else_: &str) -> String {
        let (en, ar) = self.0.setting(id, else_);
        if crate::i18n::is_arabic() { ar } else { en }
    }

    /// What `run` did, the settings first.
    pub fn of(&self, run: &str, entries: &[andalus_core::journal::Entry]) -> Vec<Thing> {
        here(self.0.of(run, entries))
    }
}

/// "Less motion, Numlock, Icons: Papirus and 4 more".
pub fn line(v: &[Thing]) -> String {
    // (one more takes no more room than "and 1 more")
    let n = if v.len() <= 4 { v.len() } else { 3 };
    let names = v[..n].iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(if crate::i18n::is_arabic() { "، " } else { ", " });
    if v.len() > n { trn("fx.more", v.len() - n, &[&names]) } else { names }
}

/// Why a setting cannot be taken back alone, in a sentence.
pub fn why(r: &Refusal, names: &Names) -> String {
    match r {
        Refusal::Old => tr("fx.no_old").into(),
        Refusal::Packages => tr("fx.no_packages").into(),
        Refusal::Steps => tr("fx.no_steps").into(),
        Refusal::Shared(Some(id)) => trf("fx.no_shared", &[&names.setting(id, id)]),
        Refusal::Shared(None) => tr("fx.no_shared_some").into(),
        Refusal::Later(run) => match names.of(run, &[]) {
            v if v.is_empty() => tr("fx.no_later").into(),
            v => trf("ut.later", &[&line(&v)]),
        },
        Refusal::Changed => tr("fx.no_changed").into(),
        Refusal::Undone => tr("hist.undone").into(),
    }
}

/// The runs in effect, newest first, with what they did: for Home.
pub fn latest(most: usize) -> Vec<(String, Vec<Thing>)> {
    told::latest(most).into_iter().map(|(r, v)| (r, here(v))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_are_all_named_five_are_three_and_the_rest() {
        let many = |k: usize| line(&(0..k).map(|i| Thing { name: format!("n{i}"), what: told::What::Other }).collect::<Vec<_>>());
        assert!(many(4).contains("n3"));
        assert!(many(5).contains("n2") && !many(5).contains("n3") && many(5).contains('2'), "{}", many(5));
    }
}
