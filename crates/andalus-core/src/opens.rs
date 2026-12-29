//! What really opens a type: KDE's own answer, by KDE's rules, and beside it what programs that ask
//! the other way (GLib, xdg-mime) take. The two agree as soon as somebody chose; where nobody did,
//! KDE takes the first by its file's name, and the others the first of a cache.
//!
//! KDE (kservice: kmimeassociations.cpp, kserviceoffer.cpp): every mimeapps.list counts, one nearer
//! to the person counts more; a default counts more than an added application of the same list. A
//! program that names the type itself comes before one that names a wider type; what is still equal
//! goes by the name of the .desktop file.
use crate::roles::{app_dirs, mimeapps_lookup};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Who settled it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    /// no list names it: it only came first
    Nobody,
    /// a list of the system or of the distribution
    System,
    Person,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opens {
    /// the .desktop file
    pub id: String,
    pub by: By,
    /// what programs that do not ask KDE open instead
    pub other: Option<String>,
}

/// One application as far as it matters here.
#[derive(Debug, Default)]
struct App {
    mime: Vec<String>,
    /// shown on this desktop: else only a list can choose it
    shown: bool,
}

/// How near a program is to a type: how many steps to a wider type, and how much it counts.
type Offer = (u32, i32);

/// The applications, the lists and the types of this PC, read once for many questions.
pub struct World {
    apps: BTreeMap<String, App>,
    /// the nearest first: its text, whether it is of one desktop, whether it is the person's
    lists: Vec<(String, bool, bool)>,
    caches: Vec<String>,
    alias: HashMap<String, String>,
    wider: HashMap<String, Vec<String>>,
    kde: bool,
    known: RefCell<HashMap<String, BTreeMap<String, Offer>>>,
}

/// Where to look; the nearest first.
pub struct Places {
    pub config: Vec<PathBuf>,
    pub apps: Vec<PathBuf>,
    pub mime: Vec<PathBuf>,
    /// so many of `config`, and the first of `apps`, are the person's own
    pub own: usize,
    /// XDG_CURRENT_DESKTOP
    pub desktops: Vec<String>,
}

impl Places {
    pub fn now() -> Places {
        let dir = |k: &str, or: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| crate::data::home().join(or));
        let mut config = vec![dir("XDG_CONFIG_HOME", ".config")];
        config.extend(std::env::var("XDG_CONFIG_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/etc/xdg".into()).split(':').filter(|s| !s.is_empty()).map(PathBuf::from));
        let apps = app_dirs();
        let mime = apps.iter().filter_map(|a| a.parent()).map(|p| p.join("mime")).collect();
        let desktops = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').filter(|s| !s.is_empty()).map(String::from).collect();
        Places { config, apps, mime, own: 1, desktops }
    }
}

fn can_run(p: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let ok = |p: &Path| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if p.starts_with('/') { ok(Path::new(p)) } else { std::env::var_os("PATH").is_some_and(|v| std::env::split_paths(&v).any(|d| ok(&d.join(p)))) }
}

/// None: it counts as not being there.
fn read_app(text: &str, desktops: &[String]) -> Option<App> {
    let mut a = App { shown: true, ..App::default() };
    let mut main = false;
    let list = |v: &str| v.split(';').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect::<Vec<_>>();
    let ours = |v: &str| list(v).iter().any(|x| desktops.iter().any(|d| d.eq_ignore_ascii_case(x)));
    for l in text.lines().map(str::trim) {
        if l.starts_with('[') {
            main = l == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = l.split_once('=').filter(|_| main) else { continue };
        let v = v.trim();
        match k.trim() {
            "Type" if v != "Application" => return None,
            "Hidden" if v == "true" => return None,
            "TryExec" if !v.is_empty() && !can_run(v) => return None,
            "MimeType" => a.mime = list(v),
            "OnlyShowIn" if !v.is_empty() => a.shown &= ours(v),
            "NotShowIn" => a.shown &= !ours(v),
            _ => {}
        }
    }
    Some(a)
}

/// The .desktop files below `dir`, by their ids ("kde/x.desktop" is "kde-x.desktop").
fn files(dir: &Path, before: &str, deep: u8, out: &mut Vec<(String, PathBuf)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, name) = (e.path(), e.file_name().to_string_lossy().to_string());
        if name.ends_with(".desktop") {
            out.push((format!("{before}{name}"), p));
        } else if deep > 0 && p.is_dir() {
            files(&p, &format!("{before}{name}-"), deep - 1, out);
        }
    }
}

impl World {
    pub fn now() -> World {
        World::read(&Places::now())
    }

    pub fn read(at: &Places) -> World {
        let desktops = if at.desktops.is_empty() { vec!["KDE".to_string()] } else { at.desktops.clone() };
        let mut apps: BTreeMap<String, Option<App>> = BTreeMap::new();
        for d in &at.apps {
            let mut v = vec![];
            files(d, "", 3, &mut v);
            for (id, p) in v {
                // (the nearest file of a name counts, even when it says "not there")
                apps.entry(id).or_insert_with(|| read_app(&std::fs::read_to_string(p).unwrap_or_default(), &desktops));
            }
        }
        let mut names: Vec<(String, bool)> = at.desktops.iter().map(|d| (format!("{}-mimeapps.list", d.to_lowercase()), true)).collect();
        names.push(("mimeapps.list".into(), false));
        let mut seen = BTreeSet::new();
        let mut lists = vec![];
        for (i, d) in at.config.iter().chain(&at.apps).enumerate() {
            for (n, one) in &names {
                let Ok(p) = d.join(n).canonicalize() else { continue };
                if let Some(t) = seen.insert(p.clone()).then(|| std::fs::read_to_string(p).ok()).flatten() {
                    lists.push((t, *one, i < at.own || i == at.config.len()));
                }
            }
        }
        let read = |f: &str| at.mime.iter().filter_map(|d| std::fs::read_to_string(d.join(f)).ok()).collect::<Vec<_>>().join("\n");
        let pairs = |t: &str| t.lines().filter_map(|l| l.trim().split_once(' ')).map(|(a, b)| (a.to_string(), b.trim().to_string())).collect::<Vec<_>>();
        let mut wider: HashMap<String, Vec<String>> = HashMap::new();
        for (a, b) in pairs(&read("subclasses")) {
            let v = wider.entry(a).or_default();
            if !v.contains(&b) {
                v.push(b);
            }
        }
        World {
            apps: apps.into_iter().filter_map(|(id, a)| Some((id, a?))).collect(),
            lists,
            caches: at.apps.iter().filter_map(|d| std::fs::read_to_string(d.join("mimeinfo.cache")).ok()).collect(),
            alias: pairs(&read("aliases")).into_iter().collect(),
            wider,
            kde: desktops.iter().any(|d| d.eq_ignore_ascii_case("KDE")),
            known: RefCell::default(),
        }
    }

    /// The same PC when these programs (.desktop files) are gone.
    pub fn without(mut self, gone: &[String]) -> World {
        self.apps.retain(|id, _| !gone.contains(id));
        self.known.take();
        self
    }

    fn real<'a>(&'a self, mime: &'a str) -> &'a str {
        self.alias.get(mime).map_or(mime, String::as_str)
    }

    /// The next wider types: a Word file is also a ZIP file, all text is text/plain.
    fn parents(&self, mime: &str) -> Vec<String> {
        if let Some(v) = self.wider.get(mime) {
            return v.iter().map(|p| self.real(p).to_string()).collect();
        }
        let kind = mime.split('/').next().unwrap_or("");
        match (kind, mime) {
            ("x-scheme-handler" | "inode" | "all" | "fonts" | "print" | "uri", _) | (_, "application/octet-stream") => vec![],
            ("text", m) if m != "text/plain" => vec!["text/plain".into()],
            _ => vec!["application/octet-stream".into()],
        }
    }

    fn is_a(&self, mime: &str, wide: &str, deep: u8) -> bool {
        self.parents(mime).iter().any(|p| p == wide || deep > 0 && self.is_a(p, wide, deep - 1))
    }

    /// Every program KDE would offer for this type.
    fn offers(&self, mime: &str) -> BTreeMap<String, Offer> {
        if let Some(v) = self.known.borrow().get(mime) {
            return v.clone();
        }
        let mut v: BTreeMap<String, Offer> = BTreeMap::new();
        for (id, a) in self.apps.iter().filter(|(_, a)| a.shown) {
            let own = a.mime.iter().any(|m| self.real(m) == mime);
            // (one that also names a wider type is taken for that one)
            if own && !a.mime.iter().any(|m| self.real(m) != mime && self.is_a(mime, self.real(m), 8)) {
                v.insert(id.clone(), (0, 1));
            }
        }
        let mut never = BTreeSet::new();
        for (i, (text, one, _)) in self.lists.iter().rev().enumerate() {
            let base = 1000 + 50 * i as i32;
            let add = |v: &mut BTreeMap<String, Offer>, group: &str, base: i32| {
                let mut n = 0;
                for id in self.named(text, mime, group).into_iter().filter(|id| self.apps.contains_key(id)) {
                    let o = v.entry(id).or_insert((0, 0));
                    *o = (0, o.1.max(base - n));
                    n += 1;
                }
            };
            if !one {
                add(&mut v, "Added Associations", base);
                for id in mimeapps_lookup(text, mime, "Removed Associations") {
                    v.remove(&id);
                    never.insert(id);
                }
            }
            add(&mut v, "Default Applications", base + 25);
        }
        // (an empty answer first, for types that go round in a circle)
        self.known.borrow_mut().insert(mime.into(), v.clone());
        for p in self.parents(mime) {
            for (id, (level, pref)) in self.offers(&p).into_iter().filter(|(id, _)| !never.contains(id)) {
                let o = v.entry(id).or_insert((level + 1, pref));
                *o = (o.0.min(level + 1), o.1.max(pref));
            }
        }
        self.known.borrow_mut().insert(mime.into(), v.clone());
        v
    }

    /// What a group of a list says about a type, also under its other names.
    fn named(&self, text: &str, mime: &str, group: &str) -> Vec<String> {
        let mut v = mimeapps_lookup(text, mime, group);
        for a in self.alias.iter().filter(|(_, real)| *real == mime).map(|(a, _)| a) {
            v.extend(mimeapps_lookup(text, a, group));
        }
        v
    }

    fn by_kde(&self, mime: &str) -> Option<String> {
        let v = self.offers(mime);
        v.into_iter().min_by(|(a, x), (b, y)| x.0.cmp(&y.0).then(y.1.cmp(&x.1)).then(a.cmp(b))).map(|(id, _)| id)
    }

    /// The other way of asking: the first default, else the first added, else the first of the cache.
    fn by_spec(&self, mime: &str) -> Option<String> {
        let here = |v: Vec<String>| v.into_iter().find(|id| self.apps.contains_key(id));
        let of = |g: &str| self.lists.iter().find_map(|l| here(mimeapps_lookup(&l.0, mime, g)));
        let never: Vec<String> = self.lists.iter().flat_map(|l| mimeapps_lookup(&l.0, mime, "Removed Associations")).collect();
        let first = of("Default Applications").or_else(|| of("Added Associations")).or_else(|| self.caches.iter().find_map(|t| here(mimeapps_lookup(t, mime, "MIME Cache").into_iter().filter(|id| !never.contains(id)).collect())));
        first.or_else(|| self.parents(mime).iter().filter(|p| *p != "application/octet-stream").find_map(|p| self.by_spec(p)))
    }

    /// What opens this type on this PC.
    pub fn opens(&self, mime: &str) -> Option<Opens> {
        let mime = self.real(mime).to_string();
        let spec = self.by_spec(&mime);
        let id = if self.kde { self.by_kde(&mime) } else { spec.clone() }?;
        let named = |l: &&(String, bool, bool)| self.named(&l.0, &mime, "Default Applications").contains(&id) || self.named(&l.0, &mime, "Added Associations").contains(&id);
        let by = self.lists.iter().filter(named).map(|l| if l.2 { By::Person } else { By::System }).max().unwrap_or(By::Nobody);
        Some(Opens { other: spec.filter(|s| *s != id), id, by })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Pc(PathBuf);

    impl Pc {
        fn new(name: &str) -> Pc {
            let d = std::env::temp_dir().join(format!("andalus-opens-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let pc = Pc(d);
            pc.put("usr/mime/subclasses", "application/docx application/zip\ntext/x-python text/plain\n");
            pc.put("usr/mime/aliases", "application/x-zip-compressed application/zip\n");
            pc
        }

        fn put(&self, p: &str, t: &str) {
            let p = self.0.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }

        fn app(&self, id: &str, more: &str) {
            self.put(&format!("usr/applications/{id}.desktop"), &format!("[Desktop Entry]\nType=Application\nName={id}\nExec={id}\n{more}\n"));
        }

        fn world(&self, desktop: &str) -> World {
            let d = |s: &str| self.0.join(s);
            World::read(&Places { config: vec![d("home/config"), d("etc")], apps: vec![d("home/applications"), d("usr/applications")], mime: vec![d("usr/mime")], own: 1, desktops: vec![desktop.into()] })
        }

        fn ask(&self, mime: &str) -> Option<(String, By, Option<String>)> {
            let short = |s: String| s.trim_end_matches(".desktop").to_string();
            self.world("KDE").opens(mime).map(|o| (short(o.id), o.by, o.other.map(short)))
        }
    }

    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn is(id: &str, by: By, other: Option<&str>) -> Option<(String, By, Option<String>)> {
        Some((id.into(), by, other.map(String::from)))
    }

    #[test]
    fn nobody_chose_and_kde_goes_by_the_name() {
        let pc = Pc::new("none");
        pc.app("org.filelight", "MimeType=inode/directory;");
        pc.app("thunar", "MimeType=inode/directory;");
        pc.put("usr/applications/mimeinfo.cache", "[MIME Cache]\ninode/directory=thunar.desktop;org.filelight.desktop;\n");
        assert_eq!(pc.ask("inode/directory"), is("org.filelight", By::Nobody, Some("thunar")));
        assert_eq!(pc.world("GNOME").opens("inode/directory"), Some(Opens { id: "thunar.desktop".into(), by: By::Nobody, other: None }));
        // the distribution's list names one that is not there, then one that is
        pc.put("usr/applications/kde-mimeapps.list", "[Default Applications]\ninode/directory=dolphin.desktop\n");
        assert_eq!(pc.ask("inode/directory"), is("org.filelight", By::Nobody, Some("thunar")));
        pc.app("dolphin", "MimeType=inode/directory;");
        assert_eq!(pc.ask("inode/directory"), is("dolphin", By::System, None));
        // the person's own word is the last
        pc.put("home/config/mimeapps.list", "[Default Applications]\ninode/directory=gone.desktop;thunar.desktop;\n");
        assert_eq!(pc.ask("inode/directory"), is("thunar", By::Person, None));
        assert_eq!(pc.ask("x-scheme-handler/mailto"), None);
        // and when that one goes
        let then = |gone: &[&str]| pc.world("KDE").without(&gone.iter().map(|g| format!("{g}.desktop")).collect::<Vec<_>>()).opens("inode/directory").map(|o| o.id);
        assert_eq!(then(&["thunar"]).as_deref(), Some("dolphin.desktop"));
        assert_eq!(then(&["thunar", "dolphin", "org.filelight"]), None);
    }

    #[test]
    fn lists_count_by_how_near_they_are() {
        let pc = Pc::new("lists");
        for a in ["a", "b", "c"] {
            pc.app(a, "MimeType=image/png;");
        }
        pc.put("etc/mimeapps.list", "[Default Applications]\nimage/png=b.desktop;\n");
        assert_eq!(pc.ask("image/png"), is("b", By::System, None));
        // to KDE an application the person added counts more than the system's default
        pc.put("home/config/mimeapps.list", "[Added Associations]\nimage/png=c.desktop;\n");
        assert_eq!(pc.ask("image/png"), is("c", By::Person, Some("b")));
        pc.put("home/config/mimeapps.list", "[Default Applications]\nimage/png=a.desktop;\n[Added Associations]\nimage/png=c.desktop;\n");
        assert_eq!(pc.ask("image/png"), is("a", By::Person, None));
        pc.put("home/config/mimeapps.list", "[Removed Associations]\nimage/png=a.desktop;b.desktop;\n");
        assert_eq!(pc.ask("image/png").unwrap().0, "c");
    }

    #[test]
    fn a_wider_type_comes_after_and_what_cannot_run_not_at_all() {
        let pc = Pc::new("wide");
        pc.app("ark", "MimeType=application/x-zip-compressed;");
        assert_eq!(pc.ask("application/docx"), is("ark", By::Nobody, None));
        assert_eq!(pc.ask("application/zip"), is("ark", By::Nobody, None));
        pc.app("writer", "MimeType=application/docx;");
        assert_eq!(pc.ask("application/docx").unwrap().0, "writer");
        // it names text and one kind of text: it is there for text
        pc.app("a-editor", "MimeType=text/plain;text/x-python;");
        pc.app("py", "MimeType=text/x-python;");
        assert_eq!(pc.ask("text/x-python").unwrap().0, "py");
        for (id, more) in [("a1", "Hidden=true"), ("a2", "TryExec=/nonexistent/x"), ("a3", "OnlyShowIn=GNOME;"), ("a4", "NotShowIn=KDE;")] {
            pc.app(id, &format!("{more}\nMimeType=text/x-python;"));
        }
        assert_eq!(pc.ask("text/x-python").unwrap().0, "py");
        // (shown elsewhere only, but chosen)
        pc.put("home/config/mimeapps.list", "[Default Applications]\ntext/x-python=a1.desktop;a4.desktop;\n");
        assert_eq!(pc.ask("text/x-python"), is("a4", By::Person, None));
    }

    /// ANDALUS_OPENS=<types>: what this PC opens (read only), to be compared with KDE's own answer.
    #[test]
    fn of_this_pc() {
        if let Ok(v) = std::env::var("ANDALUS_OPENS") {
            let w = World::now();
            v.split_whitespace().for_each(|m| println!("{m} {}", w.opens(m).map_or("-".into(), |o| format!("{} {:?} {:?}", o.id, o.by, o.other))));
        }
    }
}
