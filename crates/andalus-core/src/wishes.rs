//! What one could do that this PC cannot do yet (`guides/wishes.toml`), for the cards of "Get apps".
use crate::trouble::L;
use crate::{catalog::Catalog, data, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ground {
    Table,
    Night,
    Garden,
    Room,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wish {
    /// the catalogue's id
    pub app: String,
    pub ground: Ground,
    pub say: L,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    #[allow(dead_code)]
    schema: u32,
    wish: Vec<Wish>,
}

/// In the order they are offered.
pub fn load() -> Result<Vec<Wish>> {
    let p = data::dir().join("guides/wishes.toml");
    let text = data::read(&p)?;
    data::schema(&text, "guides/wishes.toml")?;
    toml::from_str::<Table>(&text).map(|t| t.wish).map_err(|e| format!("{}: {e}", p.display()))
}

/// For `andalus data check`.
pub fn check_table(cat: &Catalog) -> Result<()> {
    check(&load()?, cat)
}

fn check(v: &[Wish], cat: &Catalog) -> Result<()> {
    let arabic = |s: &str| s.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c));
    for (i, w) in v.iter().enumerate() {
        let bad = |why: &str| Err(format!("wishes.toml: '{}': {why}", w.app));
        let Some(a) = cat.app(&w.app) else { return bad("no such app") };
        if a.proprietary || a.packages.pacman.is_empty() && a.packages.flatpak.is_empty() {
            return bad("only open apps from the repositories or Flathub");
        }
        if v[..i].iter().any(|x| x.app == w.app) {
            return bad("there twice");
        }
        if w.say.en.is_empty() || arabic(&w.say.en) || !arabic(&w.say.ar) {
            return bad("a text in both languages is missing");
        }
        let after = |n: usize| v[(i + n) % v.len()].ground;
        if v.len() > 2 && (w.ground == after(1) || w.ground == after(2)) {
            return bad("one of the next two stands on the same ground");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_in_a_row_never_look_alike() {
        let (mut v, cat) = (load().unwrap(), Catalog::load().unwrap());
        check(&v, &cat).unwrap();
        // the last two and the first are neighbours as well
        let n = v.len();
        v[n - 1].ground = v[0].ground;
        assert!(check(&v, &cat).unwrap_err().contains("same ground"));
    }
}
