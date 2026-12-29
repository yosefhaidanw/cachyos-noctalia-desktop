//! The questions of the first setup (data/guides/tour.toml): which app does which everyday job,
//! what the PC is used for, and the few settings worth offering to anybody. How an app becomes the
//! default for a job is in roles.rs; here is only what is asked, and what does a job now.
use crate::catalog::{App, Catalog};
use crate::opens::{By, World};
use crate::roles::{self, DesktopFile, Role};
use crate::system::System;
use crate::tweaks::Action;
use crate::trouble::L;
use serde::Deserialize;

/// The format this program knows.
pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub say: L,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub role: String,
    pub icon: String,
    pub name: L,
    pub app: Vec<Choice>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Use {
    pub id: String,
    pub glyph: String,
    pub name: L,
    pub say: L,
    pub apps: Vec<String>,
    /// also the settings for games
    #[serde(default)]
    pub games: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Questions {
    schema: u32,
    pub settings: Vec<String>,
    #[serde(rename = "job")]
    pub jobs: Vec<Job>,
    /// jobs only the control center shows
    #[serde(default)]
    pub more: Vec<Job>,
    #[serde(rename = "use")]
    pub uses: Vec<Use>,
}

impl Questions {
    pub fn parse(text: &str) -> crate::Result<Questions> {
        let q: Questions = toml::from_str(text).map_err(|e| format!("tour.toml: {e}"))?;
        if q.schema != SCHEMA {
            return Err(format!("tour.toml: schema {}, this one knows {SCHEMA}", q.schema));
        }
        Ok(q)
    }

    pub fn load() -> crate::Result<Questions> {
        Questions::parse(&crate::data::read(&crate::data::dir().join("guides/tour.toml"))?)
    }

    /// What does not fit the catalog and the settings, or is not said in both languages.
    pub fn check(&self, cat: &Catalog, tweak: impl Fn(&str) -> bool) -> Vec<String> {
        let mut v = vec![];
        for j in self.jobs.iter().chain(&self.more) {
            if !cat.role(&j.role).is_some_and(|r| r.default_app) {
                v.push(format!("tour: '{}' is no role with a default app", j.role));
            }
            if !(2..=4).contains(&j.app.len()) {
                v.push(format!("tour {}: {} choices", j.role, j.app.len()));
            }
            v.extend(j.app.iter().filter(|a| cat.app(&a.id).is_none_or(|x| x.role.as_ref() != Some(&j.role))).map(|a| format!("tour {}: '{}' is no app of that role", j.role, a.id)));
        }
        for u in &self.uses {
            v.extend(u.apps.iter().filter(|a| cat.app(a).is_none()).map(|a| format!("tour {}: unknown app '{a}'", u.id)));
        }
        v.extend(self.settings.iter().filter(|s| !tweak(s)).map(|s| format!("tour: unknown setting '{s}'")));
        let said = self.jobs.iter().flat_map(|j| std::iter::once((&j.role, &j.name)).chain(j.app.iter().map(|a| (&a.id, &a.say)))).chain(self.uses.iter().flat_map(|u| [(&u.id, &u.name), (&u.id, &u.say)]));
        v.extend(said.filter(|(_, l)| l.en.trim().is_empty() || l.ar.trim().is_empty()).map(|(id, _)| format!("tour {id}: a text is missing in English or Arabic")));
        v
    }
}

/// What does a job on this PC now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Now {
    /// its id in the catalog, or among the distribution's own apps (`roles::Other` has the same);
    /// empty for a program neither knows
    pub id: String,
    pub name: String,
    pub icon: String,
    /// its .desktop file, only for a program neither knows
    pub desktop: String,
}

fn here(a: &App, sys: &System) -> bool {
    let main = a.packages.pacman.first().or(a.packages.aur.first());
    main.is_some_and(|p| sys.installed(p)) || crate::plan::installed_via(a, sys).is_some()
}

/// The installed apps of a job: the catalog's, then the distribution's own.
fn candidates(cat: &Catalog, sys: &System, role: &Role) -> Vec<(Now, String, Vec<String>, String)> {
    let known = cat.apps.iter().filter(|a| a.role.as_ref() == Some(&role.id) && here(a, sys)).map(|a| {
        let p = &a.packages;
        (Now { id: a.id.clone(), name: a.name.clone(), icon: a.icon.clone(), desktop: String::new() }, a.desktop.clone(), p.pacman.iter().chain(&p.aur).cloned().collect(), p.flatpak.clone())
    });
    let own = cat.preinstalled.iter().filter(|p| p.role == role.id && p.packages.iter().any(|x| sys.packages.contains_key(x)));
    known.chain(own.map(|p| (Now { id: p.id.clone(), name: p.name.clone(), icon: p.icon.clone(), desktop: String::new() }, String::new(), p.packages.clone(), String::new()))).collect()
}

/// The first installed app of a job, whether it is the default or not.
pub fn first(cat: &Catalog, sys: &System, role: &Role) -> Option<Now> {
    candidates(cat, sys, role).into_iter().next().map(|c| c.0)
}

/// All installed apps that can do a job.
pub fn all(cat: &Catalog, sys: &System, role: &Role) -> Vec<Now> {
    candidates(cat, sys, role).into_iter().map(|c| c.0).collect()
}

/// The step that gives a job to one of the installed apps, or to the program that had it (`Now`
/// with a .desktop file).
pub fn give(cat: &Catalog, sys: &System, role: &Role, to: &Now) -> Option<Action> {
    let (desktop, packages, flatpak) = if to.id.is_empty() {
        (to.desktop.clone(), vec![], String::new())
    } else {
        candidates(cat, sys, role).into_iter().find(|c| c.0.id == to.id).map(|(_, d, p, f)| (d, p, f))?
    };
    Some(Action::RoleDefault { role: role.clone(), app: to.name.clone(), desktop, packages, flatpak })
}

/// Kinds of a job that people know by name, beside the one the job is asked by.
const KINDS: [(&str, &[(&str, &str)]); 6] = [
    ("browser", &[("http", "x-scheme-handler/http")]),
    ("image-viewer", &[("JPEG", "image/jpeg"), ("WebP", "image/webp"), ("GIF", "image/gif")]),
    ("video-player", &[("MKV", "video/x-matroska"), ("WebM", "video/webm")]),
    ("music-player", &[("FLAC", "audio/flac"), ("OGG", "audio/ogg")]),
    ("office", &[("Excel", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"), ("PowerPoint", "application/vnd.openxmlformats-officedocument.presentationml.presentation")]),
    ("archive-manager", &[("7z", "application/x-7z-compressed"), ("RAR", "application/vnd.rar"), ("TAR", "application/x-compressed-tar")]),
];

/// What a program says it is, for each job. (A program made for something else may open a type too:
/// Filelight takes folders, to show how full they are.)
const MADE_FOR: [(&str, &[&str]); 11] = [
    ("browser", &["WebBrowser"]),
    ("file-manager", &["FileManager"]),
    ("text-editor", &["TextEditor", "IDE"]),
    ("image-viewer", &["Viewer", "Graphics", "Photography"]),
    ("video-player", &["Video", "AudioVideo", "Player"]),
    ("music-player", &["Audio", "AudioVideo", "Music", "Player"]),
    ("document-viewer", &["Viewer", "Office"]),
    ("office", &["Office", "WordProcessor"]),
    ("archive-manager", &["Archiving", "Compression"]),
    ("torrent-client", &["P2P", "FileTransfer"]),
    ("mail", &["Email"]),
];

/// Who does a job, and whether anybody wanted that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Does {
    pub now: Option<Now>,
    pub by: By,
    /// false: nobody chose it, and it is made for something else
    pub fits: bool,
    /// nobody chose, and programs that ask in another way take this one
    pub other: Option<Now>,
    /// kinds the program could open too, but that go to another one without anybody's choice
    pub elsewhere: Vec<(&'static str, Now)>,
}

impl Does {
    /// Nothing is left open.
    pub fn settled(&self) -> bool {
        self.now.is_none() || self.fits && self.other.is_none() && self.elsewhere.is_empty()
    }

    fn just(now: Option<Now>, by: By) -> Does {
        Does { now, by, fits: true, other: None, elsewhere: vec![] }
    }

    /// Of a PC that is only pretended: its first program does it, by choice.
    pub fn pretended(cat: &Catalog, sys: &System, role: &Role) -> Does {
        Does::just(first(cat, sys, role), By::Person)
    }
}

/// Is a program with these words in its .desktop file made for this job? In doubt it is.
fn made_for(role: &str, d: &DesktopFile) -> bool {
    let known = MADE_FOR.iter().find(|m| m.0 == role).map(|m| m.1);
    !d.hidden && (d.categories.is_empty() || known.is_none_or(|k| d.categories.iter().any(|c| k.contains(&c.as_str()))))
}

/// Who does this job now, as KDE has it. Runs `pacman -Ql` for the installed ones: not for the UI
/// thread.
pub fn does(cat: &Catalog, sys: &System, world: &World, role: &Role) -> Does {
    let all: Vec<(Now, Vec<DesktopFile>)> = candidates(cat, sys, role).into_iter().map(|(n, d, p, f)| (n, roles::app_desktops(role, &d, &p, &f))).collect();
    let who = |id: &str| -> Option<Now> {
        if let Some(c) = all.iter().find(|c| c.1.iter().any(|d| d.id == id)) {
            return Some(c.0.clone());
        }
        Some(named(&std::fs::read_to_string(roles::find_desktop(id)?).ok()?, id))
    };
    if role.kde == "terminal" {
        let read = |k: &str| crate::kconfig::kreadconfig6(&["--file", "kdeglobals", "--group", "General", "--key", k]).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let konsole = || Does::just(who("org.kde.konsole.desktop"), By::Nobody);
        // (as KTerminalLauncherJob: the service, else the command, else Konsole)
        return match (read("TerminalService"), read("TerminalApplication")) {
            (Some(s), _) => who(&s).map_or_else(konsole, |n| Does::just(Some(n), By::Person)),
            (None, Some(c)) => {
                let word = c.split_whitespace().next().and_then(|w| w.rsplit('/').next()).unwrap_or(&c).to_string();
                let of = all.iter().find(|x| x.1.iter().any(|d| d.terminal_command() == word)).map(|x| x.0.clone());
                Does::just(Some(of.unwrap_or(Now { id: String::new(), name: word, icon: String::new(), desktop: String::new() })), By::Person)
            }
            _ => konsole(),
        };
    }
    let Some(o) = world.opens(&role.probe) else { return Does::just(None, By::Nobody) };
    let now = who(&o.id);
    let file = |id: &str| roles::find_desktop(id).and_then(|p| std::fs::read_to_string(p).ok()).map(|t| roles::parse_desktop(id, &t)).unwrap_or_default();
    let known = all.iter().find(|c| Some(&c.0) == now.as_ref());
    let fits = o.by != By::Nobody || known.is_some() || made_for(&role.id, &file(&o.id));
    let mine: Vec<String> = known.map_or_else(|| file(&o.id).mime, |c| c.1.iter().flat_map(|d| d.mime.clone()).collect());
    let kinds = KINDS.iter().filter(|k| k.0 == role.id).flat_map(|k| k.1);
    let elsewhere = kinds.filter(|k| role.all_types || mine.iter().any(|m| m == k.1)).filter_map(|k| {
        let x = world.opens(k.1).filter(|x| x.by == By::Nobody && x.id != o.id)?;
        Some((k.0, who(&x.id).filter(|n| Some(n) != now.as_ref())?))
    });
    Does { by: o.by, fits, other: o.other.filter(|_| o.by == By::Nobody).and_then(|x| who(&x)).filter(|n| Some(n) != now.as_ref()), elsewhere: elsewhere.collect(), now }
}

/// What does a job, for a question that needs a first answer: who does it now, else the first
/// installed app of that job.
pub fn now(cat: &Catalog, sys: &System, role: &Role) -> Option<Now> {
    does(cat, sys, &World::now(), role).now.or_else(|| first(cat, sys, role))
}

/// A program by its .desktop file.
fn named(text: &str, id: &str) -> Now {
    let main = text.lines().skip_while(|l| l.trim() != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('['));
    let get = |k: &str| main.clone().find_map(|l| l.split_once('=').filter(|(x, _)| x.trim() == k)).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
    let name = Some(get("Name")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.trim_end_matches(".desktop").to_string());
    Now { id: String::new(), name, icon: get("Icon"), desktop: id.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_questions_fit_the_catalog() {
        let q = Questions::load().unwrap();
        let cat = Catalog::load().unwrap();
        let tweaks = crate::tweaks::load().unwrap();
        assert_eq!(q.check(&cat, |s| tweaks.iter().any(|t| t.id == s)), Vec::<String>::new());
        assert_eq!((q.jobs.len(), q.more.len()), (9, 2));
        // one job is asked once
        let roles: std::collections::BTreeSet<_> = q.jobs.iter().map(|j| &j.role).collect();
        assert_eq!(roles.len(), q.jobs.len());
    }

    #[test]
    fn a_wrong_question_is_named() {
        let cat = Catalog::load().unwrap();
        let t = "schema = 1\nsettings = ['nope']\n[[job]]\nrole = 'browser'\nicon = ''\nname = { en = 'x' }\n[[job.app]]\nid = 'vlc'\nsay = { en = 'x', ar = 'x' }\n[[use]]\nid = 'u'\nglyph = ''\nname = { en = 'x', ar = 'x' }\nsay = { en = 'x', ar = 'x' }\napps = ['nope']\n";
        assert_eq!(Questions::parse(t).unwrap().check(&cat, |_| false).len(), 5);
        assert!(Questions::parse("schema = 2\nsettings = []\njob = []\nuse = []").is_err());
    }

    #[test]
    fn a_job_is_given_only_to_an_app_that_is_here() {
        let (cat, sys) = (Catalog::load().unwrap(), crate::roles::tests::sys(&["vlc", "haruna"]));
        let role = cat.role("video-player").unwrap();
        let ids: Vec<String> = all(&cat, &sys, role).into_iter().map(|n| n.id).collect();
        assert!(ids.contains(&"vlc".into()) && ids.contains(&"haruna".into()), "{ids:?}");
        let to = |id: &str| give(&cat, &sys, role, &Now { id: id.into(), name: id.into(), icon: String::new(), desktop: String::new() });
        assert!(matches!(to("haruna"), Some(Action::RoleDefault { packages, .. }) if packages == ["haruna"]));
        assert!(to("showtime").is_none());
        let other = Now { id: String::new(), name: "X".into(), icon: String::new(), desktop: "x.desktop".into() };
        assert!(matches!(give(&cat, &sys, role, &other), Some(Action::RoleDefault { desktop, .. }) if desktop == "x.desktop"));
    }

    #[test]
    fn what_a_program_is_made_for() {
        let d = |t: &str| roles::parse_desktop("x.desktop", &format!("[Desktop Entry]\n{t}"));
        assert!(!made_for("file-manager", &d("Categories=Qt;KDE;Utility;")));
        assert!(made_for("file-manager", &d("Categories=System;FileTools;FileManager;")));
        assert!(!made_for("document-viewer", &d("Categories=Network;WebBrowser;")));
        // what says nothing is not judged; what hides itself is no program to look at pictures with
        assert!(made_for("image-viewer", &d("")) && made_for("nothing-we-know", &d("Categories=X;")));
        assert!(!made_for("image-viewer", &d("Categories=Graphics;\nNoDisplay=true")));
        let cat = Catalog::load().unwrap();
        assert!(KINDS.iter().all(|k| cat.role(k.0).is_some_and(|r| k.1.iter().all(|m| r.wants(m.1)))));
        assert!(MADE_FOR.iter().all(|m| cat.role(m.0).is_some()));
    }

    #[test]
    fn a_program_nobody_knows_has_its_own_name() {
        let n = named("[Desktop Action x]\nName=No\n[Desktop Entry]\nName=My Player\nName[ar]=x\nIcon=mp\n[Desktop Action y]\nName=No", "a.desktop");
        assert_eq!((n.name.as_str(), n.icon.as_str(), n.id.as_str()), ("My Player", "mp", ""));
        assert_eq!(named("", "a.desktop").name, "a");
    }
}
