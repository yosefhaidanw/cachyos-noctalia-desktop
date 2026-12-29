//! `andalus data check`: everything that can be wrong with the data files and shows only on
//! somebody's PC, found before a package is made (a test and scripts/build-package.sh run it).
//! How to add an app, a tweak, a look option or a new kind of file: docs/16-data.md.
use crate::catalog::Catalog;
use crate::l10n::{Lang, Table};
use crate::profile::Profile;
use crate::tweaks::{Action, Tweak};
use crate::{data, l10n, look, tweaks};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What was looked at, and what is wrong with it.
#[derive(Debug, Default)]
pub struct Report {
    pub files: usize,
    pub ids: usize,
    pub texts: usize,
    /// Must be mended before a release.
    pub problems: Vec<String>,
    /// Ids that data/ids.txt does not list yet (`andalus data ids`).
    pub new_ids: Vec<String>,
}

/// The fields of each kind that may be translated.
pub fn fields(kind: &str) -> &'static [&'static str] {
    match kind {
        "category" => &["name", "description"],
        "app" => &["name", "description", "notes", "caution"],
        "tweak" => &["name", "description", "notes"],
        "task" => &["name", "no_undo"],
        "preset" | "profile" | "look_section" | "look_choice" | "look_preset" => &["name", "description"],
        "role" | "distro" => &["name"],
        "part" => &["name", "note"],
        "launcher" => &["description", "how"],
        _ => &[],
    }
}

/// All of it, read once.
pub struct Data {
    pub cat: Catalog,
    pub tweaks: Vec<Tweak>,
    pub look: look::Look,
    pub tasks: Vec<tweaks::TaskInfo>,
    pub profiles: Vec<(String, Profile)>,
}

impl Data {
    pub fn load() -> crate::Result<Data> {
        let mut profiles = vec![];
        for f in data::tomls(&data::dir().join("profiles")) {
            profiles.push((stem(&f), data::read_toml(&f)?));
        }
        Ok(Data { cat: Catalog::load()?, tweaks: tweaks::load()?, look: look::load()?, tasks: tweaks::task_infos()?, profiles })
    }

    /// Every text people read, by its translation key.
    pub fn texts(&self) -> BTreeMap<String, String> {
        let mut w = BTreeMap::new();
        let mut put = |kind: &str, id: &str, field: &str, en: &str| {
            if !en.trim().is_empty() {
                w.insert(format!("{kind}.{id}.{field}"), en.to_string());
            }
        };
        for c in &self.cat.categories {
            put("category", &c.id, "name", &c.name);
            put("category", &c.id, "description", &c.description);
        }
        // (an app's name is a brand: it may be translated, but need not be)
        for a in &self.cat.apps {
            put("app", &a.id, "description", &a.description);
            put("app", &a.id, "notes", &a.notes);
            put("app", &a.id, "caution", &a.caution);
        }
        for p in &self.cat.parts {
            put("part", &p.id, "name", &p.name);
            put("part", &p.id, "note", &p.note);
        }
        for l in &self.cat.launchers {
            put("launcher", &l.id, "description", &l.description);
            put("launcher", &l.id, "how", &l.how);
        }
        for p in &self.cat.presets {
            put("preset", &p.id, "name", &p.name);
            put("preset", &p.id, "description", &p.description);
        }
        for r in &self.cat.roles {
            put("role", &r.id, "name", &r.name);
        }
        for t in &self.tweaks {
            put("tweak", &t.id, "name", &t.name);
            put("tweak", &t.id, "description", &t.description);
            put("tweak", &t.id, "notes", &t.notes);
        }
        for t in &self.tasks {
            put("task", &t.id, "name", &t.name);
            put("task", &t.id, "no_undo", &t.no_undo);
        }
        for (id, p) in &self.profiles {
            put("profile", id, "name", &p.name);
            put("profile", id, "description", &p.description);
        }
        for x in &self.look.sections {
            put("look_section", &x.id, "name", &x.name);
            put("look_section", &x.id, "description", &x.description);
        }
        for x in &self.look.choices {
            put("look_choice", &x.id, "name", &x.name);
            put("look_choice", &x.id, "description", &x.description);
        }
        for x in &self.look.presets {
            put("look_preset", &x.id, "name", &x.name);
            put("look_preset", &x.id, "description", &x.description);
        }
        w
    }

    /// Names that may be translated but need not be (brands).
    pub fn brands(&self) -> BTreeSet<String> {
        let apps = self.cat.apps.iter().map(|a| format!("app.{}.name", a.id));
        apps.chain(self.cat.preinstalled.iter().map(|p| format!("distro.{}.name", p.id))).collect()
    }

    /// (kind, id) of everything that a person's files may name: history, profiles, exported looks.
    pub fn ids(&self) -> Vec<(&'static str, String)> {
        let mut v = vec![];
        v.extend(self.cat.categories.iter().map(|x| ("category", x.id.clone())));
        v.extend(self.cat.apps.iter().map(|x| ("app", x.id.clone())));
        v.extend(self.cat.presets.iter().map(|x| ("preset", x.id.clone())));
        v.extend(self.cat.roles.iter().map(|x| ("role", x.id.clone())));
        v.extend(self.tweaks.iter().map(|x| ("tweak", x.id.clone())));
        v.extend(self.tasks.iter().map(|x| ("task", x.id.clone())));
        v.extend(self.profiles.iter().map(|x| ("profile", x.0.clone())));
        v.extend(self.look.choices.iter().map(|x| ("look_choice", x.id.clone())));
        v.extend(self.look.presets.iter().map(|x| ("look_preset", x.id.clone())));
        v
    }
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().to_string()
}

/// Every `*.toml` below a directory.
fn all_tomls(dir: &Path, out: &mut Vec<PathBuf>) {
    out.extend(data::tomls(dir));
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    // (installed, the files that tweaks bring lie beside the data: not ours to read)
    let brought = |d: &PathBuf| ["dotfiles", "system", "icons", "scripts", "packages", "brave"].iter().any(|n| *d == data::dir().join(n));
    for d in dirs.into_iter().filter(|d| !brought(d)) {
        all_tomls(&d, out);
    }
}

pub fn run() -> Report {
    let mut r = Report::default();
    let dir = data::dir();
    let rel = |p: &Path| p.strip_prefix(&dir).unwrap_or(p).display().to_string();

    // 1. every file says which format it is in
    let mut files = vec![];
    all_tomls(&dir, &mut files);
    for f in &files {
        match data::read(f).and_then(|t| data::schema(&t, &rel(f))) {
            Ok(Some(data::SCHEMA)) => {}
            Ok(Some(n)) => r.problems.push(format!("{}: schema = {n}, this Andalus writes {}", rel(f), data::SCHEMA)),
            Ok(None) => r.problems.push(format!("{}: no `schema = {}` before the first table", rel(f), data::SCHEMA)),
            Err(e) => r.problems.push(e),
        }
    }
    r.files = files.len();

    // 2. it loads: unknown fields, unknown actions, names of files and units, ids given twice
    let d = match Data::load() {
        Ok(d) => d,
        Err(e) => {
            r.problems.push(e);
            return r;
        }
    };
    if let Err(e) = data::read(&dir.join("troubleshoot/manifest.toml")).and_then(|t| crate::trouble::Manifest::parse(&t)) {
        r.problems.push(e);
    }
    if let Err(e) = crate::shape::check_table() {
        r.problems.push(e);
    }
    if let Err(e) = crate::hardware::check_table() {
        r.problems.push(e);
    }
    if let Err(e) = crate::wishes::check_table(&d.cat) {
        r.problems.push(e);
    }
    if let Err(e) = crate::firststep::check_table(&d.cat) {
        r.problems.push(e);
    }
    if let Err(e) = crate::startup::check_table() {
        r.problems.push(e);
    }
    match crate::gear::load() {
        Ok(t) => r.problems.extend(t.lists().filter(|f| d.cat.app(&f.app).is_none()).map(|f| format!("devices.toml: unknown app '{}'", f.app))),
        Err(e) => r.problems.push(e),
    }
    r.problems.extend(guide(&d));
    match crate::tour::Questions::load() {
        Ok(q) => r.problems.extend(q.check(&d.cat, |s| d.tweaks.iter().any(|t| t.id == s))),
        Err(e) => r.problems.push(e),
    }
    match crate::pack::read_file(&dir.join("packs/community.toml")) {
        Ok(t) => r.problems.extend(crate::pack::problems(&t, "packs/community.toml", &crate::pack::Known { cat: &d.cat, tweaks: &d.tweaks, look: &d.look }, true)),
        Err(e) => r.problems.push(e),
    }

    // 3. what names what
    r.problems.extend(d.cat.problems());
    r.problems.extend(d.look.problems(&d.tweaks, &d.cat));
    r.problems.extend(references(&d));

    // 4. ids stay valid
    r.ids = d.ids().len();
    ids(&d, &mut r);

    // 5. both languages
    let texts = d.texts();
    r.texts = texts.len();
    r.problems.extend(english(&d));
    match l10n::load_dir(&dir.join("i18n").join(Lang::Ar.code())) {
        Ok(ar) => r.problems.extend(arabic(&d, &texts, &ar)),
        Err(e) => r.problems.push(e),
    }

    // 6. pictures and where they come from
    r.problems.extend(pictures(&d, &dir));

    // 7. what Undo does with it
    r.problems.extend(undo(&d, &dir));
    r
}

/// data/ids.txt as it should be: every id of now and every one of a release before.
pub fn ids_file() -> crate::Result<String> {
    let old = std::fs::read_to_string(data::dir().join("ids.txt")).unwrap_or_default();
    let mut all: BTreeSet<String> = old.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(str::to_string).collect();
    all.extend(Data::load()?.ids().iter().map(|(k, i)| format!("{k} {i}")));
    let head = "# Every id a release had, by kind: a person's history, profile or exported look may name it for\n# ever. Lines are only added (`andalus data ids > ids.new`, then put it in this file's place);\n# what an id is called now is in renamed.toml. See docs/16-data.md.\n";
    Ok(format!("{head}{}\n", all.into_iter().collect::<Vec<_>>().join("\n")))
}

/// "From Windows": its apps are in the catalog, and it is said in both languages.
fn guide(d: &Data) -> Vec<String> {
    let g = match crate::guide::Guide::load() {
        Ok(g) => g,
        Err(e) => return vec![e],
    };
    let mut v: Vec<String> = g.programs.iter().flat_map(|p| p.apps.iter().map(move |a| (p, a))).filter(|(_, a)| d.cat.app(a).is_none()).map(|(p, a)| format!("guide {}: unknown app '{a}'", p.id)).collect();
    v.extend(d.cat.parts.iter().filter(|p| !p.see.is_empty() && !g.programs.iter().any(|x| x.id == p.see)).map(|p| format!("part {}: the guide has no '{}'", p.id, p.see)));
    let said = g.programs.iter().map(|p| (&p.id, &p.say)).chain(g.places.iter().flat_map(|p| [(&p.id, &p.say), (&p.id, &p.name)])).chain(g.groups.iter().map(|x| (&x.id, &x.name)));
    v.extend(said.filter(|(_, l)| l.en.trim().is_empty() || l.ar.trim().is_empty()).map(|(id, _)| format!("guide {id}: a text is missing in English or Arabic")));
    v
}

fn references(d: &Data) -> Vec<String> {
    let mut v = vec![];
    let tweak = |id: &str| d.tweaks.iter().any(|t| t.id == id);
    for t in &d.tweaks {
        for a in &t.requires_apps {
            if d.cat.app(a).is_none() {
                v.push(format!("tweak {}: requires the unknown app '{a}'", t.id));
            }
        }
    }
    let actions = d.tweaks.iter().map(|t| (format!("tweak {}", t.id), &t.actions)).chain(d.cat.apps.iter().map(|a| (format!("app {}", a.id), &a.setup)));
    for (who, list) in actions {
        for a in list {
            if let Err(e) = a.validate() {
                v.push(format!("{who}: {e}"));
            }
            match a {
                Action::File { source, .. } if !tweaks::source_path(source).is_file() => v.push(format!("{who}: there is no {source}")),
                Action::Template { source, .. } if !data::dir().join("appearance/templates").join(source).is_file() => v.push(format!("{who}: there is no template {source}")),
                Action::Task { script } if !d.tasks.iter().any(|t| format!("{}.sh", t.id) == *script) => v.push(format!("{who}: {script} is not in tasks/tasks.toml")),
                _ => {}
            }
        }
    }
    for (id, p) in &d.profiles {
        v.extend(p.apps.iter().chain(&p.exclude).chain(p.defaults.values()).filter(|a| d.cat.app(a).is_none()).map(|a| format!("profile {id}: unknown app '{a}'")));
        v.extend(p.presets.iter().filter(|x| d.cat.preset(x).is_none()).map(|x| format!("profile {id}: unknown preset '{x}'")));
        v.extend(p.tweaks.iter().filter(|x| !tweak(x)).map(|x| format!("profile {id}: unknown tweak '{x}'")));
        if let Some(l) = p.look.as_deref().filter(|l| *l != "keep" && d.look.preset(l).is_none()) {
            v.push(format!("profile {id}: unknown look '{l}'"));
        }
        // a person's own profile may come from a newer Andalus, ours may not have a slip in it
        let t: toml::Table = data::read_toml(&data::dir().join("profiles").join(format!("{id}.toml"))).unwrap_or_default();
        v.extend(t.keys().filter(|k| !crate::profile::FIELDS.contains(&k.as_str())).map(|k| format!("profile {id}: unknown field '{k}'")));
    }
    for s in std::fs::read_dir(data::dir().join("tasks")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "sh")) {
        if !d.tasks.iter().any(|t| t.id == stem(&s)) {
            v.push(format!("tasks/{}.sh is not in tasks/tasks.toml", stem(&s)));
        }
    }
    v
}

/// The ids in data/ids.txt were in a release: a person's history, profile or exported look may
/// name them for ever. Each still exists, or data/renamed.toml says what it is called now.
fn ids(d: &Data, r: &mut Report) {
    let now: BTreeSet<(&str, String)> = d.ids().into_iter().collect();
    let mut seen = BTreeSet::new();
    for (k, id) in d.ids() {
        if !seen.insert((k, id.clone())) {
            r.problems.push(format!("{k} '{id}' is there twice"));
        }
    }
    let known: BTreeSet<(String, String)> = std::fs::read_to_string(data::dir().join("ids.txt"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(' ').map(|(k, i)| (k.to_string(), i.trim().to_string())))
        .collect();
    if known.is_empty() {
        r.problems.push("ids.txt is missing or empty (andalus data ids)".into());
    }
    for (k, id) in &known {
        if !now.iter().any(|(k2, i)| k2 == k && i == id) && data::current_id(k, id) == *id {
            r.problems.push(format!("{k} '{id}' was in a release and is gone: say in renamed.toml what it is called now (\"\" when nothing took its place)"));
        }
    }
    let renamed = data::renamed();
    for (k, list) in renamed.iter() {
        for (old, new) in list {
            if now.iter().any(|(k2, i)| k2 == k && i == old) {
                r.problems.push(format!("renamed.toml: the old {k} '{old}' exists again: an id never changes its meaning"));
            }
            if !new.is_empty() && !now.iter().any(|(k2, i)| k2 == k && i == new) {
                r.problems.push(format!("renamed.toml: {k} '{old}' is now '{new}', which does not exist"));
            }
        }
    }
    r.new_ids = now.iter().filter(|(k, i)| !known.contains(&(k.to_string(), i.clone()))).map(|(k, i)| format!("{k} {i}")).collect();
}

/// Everything shown has a name, and what needs a description has one.
fn english(d: &Data) -> Vec<String> {
    let mut v = vec![];
    let mut need = |kind: &str, id: &str, field: &str, en: &str| {
        if en.trim().is_empty() {
            v.push(format!("{kind} {id}: no {field}"));
        }
        if en.chars().any(char::is_control) {
            v.push(format!("{kind} {id}: control characters in its {field}"));
        }
    };
    d.cat.categories.iter().for_each(|x| need("category", &x.id, "name", &x.name));
    d.cat.parts.iter().for_each(|x| need("part", &x.id, "name", &x.name));
    for l in &d.cat.launchers {
        need("launcher", &l.id, "name", &l.name);
        need("launcher", &l.id, "description", &l.description);
        need("launcher", &l.id, "how", &l.how);
    }
    d.cat.roles.iter().for_each(|x| need("role", &x.id, "name", &x.name));
    for a in &d.cat.apps {
        need("app", &a.id, "name", &a.name);
        need("app", &a.id, "description", &a.description);
        need("app", &a.id, "license", &a.license);
    }
    for t in &d.tweaks {
        need("tweak", &t.id, "name", &t.name);
        need("tweak", &t.id, "description", &t.description);
    }
    d.tasks.iter().for_each(|x| need("task", &x.id, "name", &x.name));
    for x in &d.look.presets {
        need("look preset", &x.id, "name", &x.name);
        need("look preset", &x.id, "description", &x.description);
    }
    d.look.choices.iter().for_each(|x| need("choice", &x.id, "name", &x.name));
    d.look.sections.iter().for_each(|x| need("section", &x.id, "name", &x.name));
    v
}

fn arabic(d: &Data, texts: &BTreeMap<String, String>, ar: &Table) -> Vec<String> {
    let mut v: Vec<String> = texts.iter().filter(|(k, _)| ar.get(*k).is_none_or(|t| t.trim().is_empty())).map(|(k, en)| format!("no Arabic: {k}   # {en}")).collect();
    let brands = d.brands();
    for (k, t) in ar {
        if t.chars().any(char::is_control) {
            v.push(format!("i18n/ar {k}: control characters"));
        }
        // (the engine's templates are in the sources: a unit test of l10n.rs compares them)
        let Some((kind, rest)) = k.split_once('.').filter(|(kind, _)| *kind != "template") else { continue };
        let field = rest.rsplit_once('.').map_or("", |x| x.1);
        if !fields(kind).contains(&field) {
            v.push(format!("i18n/ar {k}: unknown kind or field"));
        } else if !texts.contains_key(k) && !brands.contains(k) {
            v.push(format!("i18n/ar {k}: no such id, or its English text is empty"));
        }
    }
    v.sort();
    v
}

/// The file of a preview that is drawn from a picture when the thing itself is not installed
/// (apps/andalus-center/src/preview.rs, `asset_path`).
pub fn preview_file(kind: &str, name: &str) -> String {
    let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    format!("{kind}/{slug}.webp")
}

fn pictures(d: &Data, dir: &Path) -> Vec<String> {
    let mut v = vec![];
    let previews = dir.join("appearance/previews");
    for t in &d.tweaks {
        let Some(p) = &t.preview else { continue };
        let get = |k: &str| p.values.get(k).filter(|x| !x.is_empty());
        let file = match p.kind.as_str() {
            "font" => get("family").map(|f| preview_file("fonts", f)),
            "icons" => get("theme").map(|f| preview_file("icons", f)),
            "cursor" => get("theme").map(|f| preview_file("cursors", f)),
            _ => None,
        };
        if let Some(f) = file.filter(|f| !previews.join(f).is_file()) {
            v.push(format!("tweak {}: there is no picture appearance/previews/{f}", t.id));
        }
    }
    // each folder with pictures says whose they are and under which licence
    for (folder, credits) in [("fonts", "CREDITS.md"), ("icons", "CREDITS.md"), ("cursors", "CREDITS.md"), ("wallpapers", "wallpapers/CREDITS.md")] {
        if !previews.join(folder).is_dir() {
            continue;
        }
        let text = std::fs::read_to_string(previews.join(credits)).unwrap_or_default();
        if !text.to_lowercase().contains("licence") && !text.to_lowercase().contains("license") {
            v.push(format!("appearance/previews/{credits} does not say the licence of {folder}/"));
        }
    }
    // the table of the credits: no row without a licence
    for l in std::fs::read_to_string(previews.join("CREDITS.md")).unwrap_or_default().lines().filter(|l| l.starts_with("| ")) {
        let c: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
        if c.len() < 3 || c[2].is_empty() {
            v.push(format!("appearance/previews/CREDITS.md: no licence in \"{l}\""));
        }
    }
    let list = std::fs::read_to_string(dir.join("wallpapers/extra-sources.tsv")).unwrap_or_default();
    for (n, l) in list.lines().enumerate().skip(1).filter(|(_, l)| !l.trim().is_empty()) {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() < 7 || [0, 1, 3, 4, 6].iter().any(|i| c[*i].trim().is_empty()) {
            v.push(format!("wallpapers/extra-sources.tsv:{}: category, file, licence, author or address is missing", n + 1));
        }
    }
    v
}

/// What the engine does when a change is undone. No arm for a new action: it does not compile
/// until somebody decided.
fn goes_back(a: &Action) -> bool {
    match a {
        // the old value is in the journal
        Action::Service { .. }
        | Action::File { .. }
        | Action::Kconfig { .. }
        | Action::KconfigUnset { .. }
        | Action::KeyboardLayout { .. }
        | Action::PowerProfile { .. }
        | Action::DefaultApp { .. }
        | Action::RoleDefault { .. }
        | Action::UfwEnable
        | Action::PrinterNames
        | Action::UfwAllow { .. }
        | Action::Gsettings { .. }
        | Action::Keyfile { .. }
        | Action::Template { .. }
        | Action::Font { .. }
        | Action::Theme { .. }
        | Action::LoginScreen { .. }
        | Action::Plymouth { .. }
        | Action::RemoveFile { .. }
        | Action::Shell { .. } => true,
        // these stay, and undo says so in words (`apply::plan_undo`)
        Action::Packages { .. } | Action::GroupAdd { .. } | Action::Drivers | Action::RemoveOrphans => true,
        // by its script, or tasks.toml says why not
        Action::Task { .. } => false,
    }
}

fn undo(d: &Data, dir: &Path) -> Vec<String> {
    let mut v = vec![];
    let used: BTreeSet<&str> = d.tweaks.iter().flat_map(|t| &t.actions).filter(|a| !goes_back(a)).filter_map(|a| if let Action::Task { script } = a { Some(script.as_str()) } else { None }).collect();
    for t in &d.tasks {
        let script = format!("{}.sh", t.id);
        if !dir.join("tasks").join(&script).is_file() {
            v.push(format!("tasks/tasks.toml: there is no {script}"));
            continue;
        }
        match (tweaks::task_can_undo(&script), t.no_undo.trim().is_empty()) {
            (true, false) => v.push(format!("task {}: has --undo, so no_undo is wrong", t.id)),
            (false, true) => v.push(format!("task {}: neither --undo (TASK_CAN_UNDO=1) nor a reason in no_undo", t.id)),
            _ => {}
        }
        if !used.contains(script.as_str()) && t.no_undo.is_empty() && !tweaks::task_can_undo(&script) {
            v.push(format!("task {}: no tweak uses it", t.id));
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin() {
        data::force_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    }

    /// The same as `andalus data check`.
    #[test]
    fn the_data_is_in_order() {
        pin();
        let r = run();
        assert!(r.problems.is_empty(), "{} problem(s) in data/:\n  {}", r.problems.len(), r.problems.join("\n  "));
        assert!(r.files > 30 && r.ids > 600 && r.texts > 1000, "{r:?}");
    }

    #[test]
    fn what_is_wrong_is_found() {
        pin();
        let mut d = Data::load().unwrap();
        let ar = l10n::load_dir(&data::dir().join("i18n/ar")).unwrap();
        d.tweaks[0].description.clear();
        d.tweaks[1].requires_apps.push("no-such-app".into());
        // (one that was in a release; what is newer than the last one is in the list too)
        d.tweaks.iter_mut().find(|t| t.id == "ntsync").unwrap().id = "a-new-one".into();
        d.cat.apps[0].license.clear();
        d.tasks[0].no_undo = if d.tasks[0].no_undo.is_empty() { "x".into() } else { String::new() };
        assert_eq!(english(&d).len(), 2);
        assert_eq!(references(&d).iter().filter(|p| p.contains("no-such-app")).count(), 1);
        let texts = d.texts();
        assert!(arabic(&d, &texts, &ar).iter().any(|p| p.starts_with("no Arabic: tweak.a-new-one.name")));
        assert_eq!(undo(&d, &data::dir()).len(), 1);
        let mut r = Report::default();
        ids(&d, &mut r);
        assert!(r.new_ids.iter().any(|i| i == "tweak a-new-one") && !r.new_ids.iter().any(|i| i == "tweak gamemode-group"), "{:?}", r.new_ids);
        assert_eq!(r.problems.len(), 1, "the id that was released is gone: {:?}", r.problems);
    }
}
