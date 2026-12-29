//! What to do first with a program that has no window of its own, or needs one step before it is of
//! use (`guides/first.toml`): shown after it was installed, and in its own view for good.
use crate::trouble::L;
use crate::{catalog::Catalog, data, Result};
use serde::Deserialize;

/// Where the step is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Go {
    /// a page of this app, and the place on it
    Page(String, Option<String>),
    /// typed in a terminal by the person: shown and copied, never run here
    Command(String),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct First {
    /// the catalogue's ids
    pub apps: Vec<String>,
    pub say: L,
    #[serde(default)]
    go: String,
}

impl First {
    pub fn go(&self) -> Option<Go> {
        let (kind, what) = self.go.split_once(':')?;
        match kind {
            "page" => Some(match what.split_once('@') {
                Some((p, at)) => Go::Page(p.into(), Some(at.into())),
                None => Go::Page(what.into(), None),
            }),
            "command" => Some(Go::Command(what.into())),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    #[allow(dead_code)]
    schema: u32,
    first: Vec<First>,
}

pub fn load() -> Result<Vec<First>> {
    let p = data::dir().join("guides/first.toml");
    let text = data::read(&p)?;
    data::schema(&text, "guides/first.toml")?;
    toml::from_str::<Table>(&text).map(|t| t.first).map_err(|e| format!("{}: {e}", p.display()))
}

/// The step of this app.
pub fn of(app: &str) -> Option<First> {
    load().ok()?.into_iter().find(|f| f.apps.iter().any(|a| a == app))
}

/// For `andalus data check`.
pub fn check_table(cat: &Catalog) -> Result<()> {
    let mut seen = std::collections::BTreeSet::new();
    for f in load()? {
        let bad = |why: &str| Err(format!("first.toml: {:?}: {why}", f.apps));
        if f.apps.is_empty() || f.apps.iter().any(|a| cat.app(a).is_none() || !seen.insert(a.clone())) {
            return bad("no such app, or there twice");
        }
        if f.say.en.is_empty() || f.say.ar.is_empty() {
            return bad("a text in both languages is missing");
        }
        if !f.go.is_empty() && f.go().is_none() {
            return bad("go is page:… or command:…");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_fits_the_catalogue() {
        check_table(&Catalog::load().unwrap()).unwrap();
        assert_eq!(of("tailscale").unwrap().go(), Some(Go::Command("sudo tailscale up".into())));
        assert_eq!(of("firewall").unwrap().go(), Some(Go::Page("thing".into(), Some("firewall".into()))));
        assert!(of("vlc").is_none());
    }
}
