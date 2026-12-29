//! "I come from Windows" (data/guides): which program here does the job of one people know from
//! Windows, and where the places of Windows are. Data only: a place names a page, a page of the
//! desktop's settings, a program or one of two folders, never a command.
use crate::l10n::Lang;
use crate::trouble::L;
use serde::Deserialize;

/// The format this program knows.
pub const SCHEMA: u32 = 1;

/// How near to the one from Windows it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    Same,
    Close,
    Web,
    None,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: String,
    pub name: L,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub ar: String,
    /// further words it is searched by
    #[serde(default)]
    pub find: String,
    pub group: String,
    pub fit: Fit,
    /// catalog ids, the best one first
    #[serde(default)]
    pub apps: Vec<String>,
    /// a page of the app instead of an app, or the one that sets the app up
    #[serde(default)]
    pub open: Option<String>,
    /// `say` has a catch to know before one installs it
    #[serde(default)]
    pub care: bool,
    pub say: L,
}

impl Program {
    pub fn name_in(&self, l: Lang) -> &str {
        if l == Lang::Ar && !self.ar.is_empty() { &self.ar } else { &self.name }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub id: String,
    pub name: L,
    #[serde(default)]
    pub find: String,
    pub say: L,
    #[serde(default)]
    pub open: Vec<String>,
}

/// Where a place leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// a page of Andalus Center, and where on it
    Page(String, Option<String>),
    /// the desktop's settings, or one page of them
    Settings(Option<String>),
    /// a program, by its desktop id
    App(String),
    Home,
    Trash,
}

fn word(s: &str, more: &str) -> bool {
    !s.is_empty() && s.len() <= 80 && !s.starts_with(['-', '.']) && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c))
}

impl Target {
    pub fn parse(s: &str) -> Result<Target, String> {
        let bad = || format!("guide: '{s}' leads nowhere");
        let (kind, rest) = s.split_once(':').ok_or_else(bad)?;
        match (kind, rest) {
            ("page", r) => {
                let (p, at) = r.split_once('@').map_or((r, None), |(p, a)| (p, Some(a)));
                (word(p, "-") && at.is_none_or(|a| word(a, "-"))).then(|| Target::Page(p.into(), at.map(Into::into))).ok_or_else(bad)
            }
            ("settings", "") => Ok(Target::Settings(None)),
            ("settings", m) if m.starts_with("kcm_") && word(m, "_") => Ok(Target::Settings(Some(m.into()))),
            ("app", a) if word(a, "-_.") => Ok(Target::App(a.into())),
            ("folder", "home") => Ok(Target::Home),
            ("folder", "trash") => Ok(Target::Trash),
            _ => Err(bad()),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Guide {
    pub groups: Vec<Group>,
    pub programs: Vec<Program>,
    pub places: Vec<Place>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Apps {
    #[allow(dead_code)]
    schema: u32,
    group: Vec<Group>,
    program: Vec<Program>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Places {
    #[allow(dead_code)]
    schema: u32,
    place: Vec<Place>,
}

/// The format's number first: a newer file has fields that are not mistakes.
fn known(name: &str, text: &str) -> crate::Result<()> {
    #[derive(Deserialize)]
    struct Only {
        #[serde(default)]
        schema: u32,
    }
    match toml::from_str::<Only>(text).map_err(|e| format!("{name}: {e}"))?.schema {
        0 => Err(format!("{name}: no schema number")),
        n if n > SCHEMA => Err(format!("{name}: made for a newer Andalus Center (schema {n}, this one knows {SCHEMA})")),
        _ => Ok(()),
    }
}

impl Guide {
    pub fn parse(apps: &str, places: &str) -> crate::Result<Guide> {
        known("windows-apps.toml", apps)?;
        known("windows-places.toml", places)?;
        let a: Apps = toml::from_str(apps).map_err(|e| format!("windows-apps.toml: {e}"))?;
        let p: Places = toml::from_str(places).map_err(|e| format!("windows-places.toml: {e}"))?;
        let g = Guide { groups: a.group, programs: a.program, places: p.place };
        g.check()?;
        Ok(g)
    }

    pub fn load() -> crate::Result<Guide> {
        let d = crate::data::dir().join("guides");
        Guide::parse(&crate::data::read(&d.join("windows-apps.toml"))?, &crate::data::read(&d.join("windows-places.toml"))?)
    }

    fn check(&self) -> crate::Result<()> {
        let mut seen = std::collections::HashSet::new();
        for id in self.programs.iter().map(|p| &p.id).chain(self.places.iter().map(|p| &p.id)) {
            if !crate::trouble::valid_id(id) || !seen.insert(id) {
                return Err(format!("guide: the id '{id}' is wrong or there twice"));
            }
        }
        for p in &self.programs {
            if !self.groups.iter().any(|g| g.id == p.group) {
                return Err(format!("guide: {}: no section '{}'", p.id, p.group));
            }
            let leads = !p.apps.is_empty() || p.open.is_some();
            if leads != (p.fit != Fit::None) {
                return Err(format!("guide: {}: says '{:?}' and names {} apps", p.id, p.fit, p.apps.len()));
            }
        }
        for t in self.places.iter().flat_map(|p| &p.open) {
            Target::parse(t)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_app_of_the_guide_is_in_the_catalog() {
        let g = Guide::load().unwrap();
        let cat = crate::catalog::Catalog::load().unwrap();
        assert!(g.programs.len() >= 60, "{}", g.programs.len());
        // the mark is for a real catch: on most rows it would say nothing
        let care = g.programs.iter().filter(|p| p.care).count();
        assert!(care > 0 && care * 3 < g.programs.len(), "{care}");
        for p in &g.programs {
            for a in &p.apps {
                assert!(cat.app(a).is_some(), "{}: '{a}' is not in the catalog", p.id);
            }
        }
        // ("page:center-apps@x": a section, an app or what is installed)
        for t in g.places.iter().flat_map(|p| &p.open) {
            if let Target::Page(p, Some(at)) = Target::parse(t).unwrap() {
                if p == "center-apps" {
                    assert!(at == "here" || cat.app(&at).is_some(), "{t}");
                }
            }
        }
    }

    #[test]
    fn everything_is_said_in_both_languages() {
        let g = Guide::load().unwrap();
        let arabic = |s: &str| s.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c));
        for (id, l) in g.programs.iter().map(|p| (&p.id, &p.say)).chain(g.places.iter().flat_map(|p| [(&p.id, &p.say), (&p.id, &p.name)])).chain(g.groups.iter().map(|g| (&g.id, &g.name))) {
            assert!(!l.en.is_empty() && !arabic(&l.en) && arabic(&l.ar), "{id}: {l:?}");
        }
        // each is found by an Arabic word too
        for (id, find) in g.programs.iter().map(|p| (&p.id, &p.find)).chain(g.places.iter().map(|p| (&p.id, &p.find))) {
            assert!(arabic(find), "{id}: {find}");
        }
    }

    #[test]
    fn a_place_never_names_a_command() {
        assert_eq!(Target::parse("page:center-apps@here"), Ok(Target::Page("center-apps".into(), Some("here".into()))));
        assert_eq!(Target::parse("settings:"), Ok(Target::Settings(None)));
        assert_eq!(Target::parse("settings:kcm_keys"), Ok(Target::Settings(Some("kcm_keys".into()))));
        for bad in ["run:rm", "settings:--help", "settings:kcm_x y", "app:-x", "app:../x", "app:a/b", "folder:/etc", "page:", "page:a@", "nothing"] {
            assert!(Target::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_wrong_file_is_refused_with_a_reason() {
        let places = "schema = 1\nplace = []\n";
        let one = |fit: &str, more: &str| format!("schema = 1\n[[group]]\nid = \"g\"\nname = {{ en = \"G\" }}\n[[program]]\nid = \"x\"\nname = \"X\"\ngroup = \"g\"\nfit = \"{fit}\"\nsay = {{ en = \"s\" }}\n{more}");
        assert!(Guide::parse(&one("close", "apps = [\"a\"]"), places).is_ok());
        assert!(Guide::parse(&one("close", ""), places).is_err(), "nothing to open");
        assert!(Guide::parse(&one("none", "apps = [\"a\"]"), places).is_err());
        assert!(Guide::parse(&one("close", "apps = [\"a\"]\ntypo = 1"), places).is_err());
        let newer = "schema = 2\nsomething = \"new\"\n";
        assert!(Guide::parse(newer, places).unwrap_err().contains("newer"));
        assert!(Guide::parse("group = []\nprogram = []\n", places).unwrap_err().contains("schema"));
    }
}
