//! What a run changed, so that it can be undone without harming what came later.
//!
//! Two notes per changed thing, one JSON object per line, append-only:
//!
//! - [`Entry`], written *before* the change: the state it had (`journal.jsonl`);
//! - [`Written`], written after it: the state the run left (`written.jsonl`). Undo compares it with
//!   the state now. If they differ, someone changed it since (the person, or a later run), and
//!   undo leaves it alone.
//!
//! The user's side keeps both in `~/.local/state/andalus`. The root helper keeps its own copy in
//! [`ROOT_DIR`], on disk before each change: if the window dies while the helper works, nothing is
//! lost ([`read`] puts the two together).
use crate::job::{Event, Job, RootOp};
use crate::{data, settings, state, tweaks, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The helper's journal: `<uid>-<run>.jsonl` and `<uid>-<run>.written.jsonl`. Root-owned, readable
/// by all (unit names, paths and package names; never file contents).
pub const ROOT_DIR: &str = "/var/lib/andalus/journal";

/// `ANDALUS_NO_ROOT=1`: the system part of this PC is neither read nor started, so that a test in a
/// home of its own never meets the runs of the person who starts it, or asks for a password.
pub fn no_root() -> bool {
    std::env::var_os("ANDALUS_NO_ROOT").is_some_and(|v| !v.is_empty())
}

/// The state before a change.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub run: String,
    pub time: u64,
    /// service | user_service | file | user_file | power_profile | ufw | ufw_state | kconfig |
    /// default_app | group | packages | removed | drivers | task | gsettings | keyfile | theme |
    /// plymouth | printer_names | screens | autostart | autostart_unit | kshortcut
    pub kind: String,
    pub key: String,
    /// the state before (None = did not exist / unset)
    pub before: Option<String>,
    /// services: whether it was running (None: not recorded, before 0.7.14)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
}

impl Entry {
    pub fn new(run: &str, kind: &str, key: impl Into<String>, before: Option<String>) -> Entry {
        Entry { run: run.into(), time: now(), kind: kind.into(), key: key.into(), before, active: None }
    }
}

/// The state a run left: the value itself, or the hash of a file (None = unset / no file).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Written {
    pub run: String,
    pub kind: String,
    pub key: String,
    pub now: Option<String>,
}

/// (kind, key) → what the run left there last
pub type Left = BTreeMap<(String, String), Option<String>>;

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Append one line. A line cut short by a crash or a full disk is closed first, so that it cannot
/// swallow the next one.
fn append<T: Serialize>(p: &Path, value: &T, sync: bool) -> Result<()> {
    let err = |e: std::io::Error| format!("{}: {e}", p.display());
    let mut f = std::fs::OpenOptions::new().create(true).read(true).append(true).open(p).map_err(err)?;
    let mut line = String::new();
    if f.metadata().map_err(err)?.len() > 0 {
        let mut last = [0u8];
        f.seek(SeekFrom::End(-1)).map_err(err)?;
        f.read_exact(&mut last).map_err(err)?;
        if last[0] != b'\n' {
            line.push('\n');
        }
    }
    line.push_str(&serde_json::to_string(value).map_err(|e| e.to_string())?);
    line.push('\n');
    // one write (O_APPEND keeps it whole): a background task writes alongside the main steps
    f.write_all(line.as_bytes()).map_err(err)?;
    if sync { f.sync_data().map_err(err) } else { Ok(()) }
}

fn lines<T: for<'a> Deserialize<'a>>(p: &Path) -> Vec<T> {
    std::fs::read_to_string(p).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

thread_local! {
    /// what the step now running on this thread has noted ([`touched`])
    static TOUCHED: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(vec![]) };
}

/// Note the state before a change, as the user. An error means the change must not be made: it
/// could not be undone.
pub fn add(e: &Entry) -> Result<()> {
    let d = state::dir();
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    append(&d.join("journal.jsonl"), e, false).map_err(|e| format!("not changed, because its state could not be saved for undo: {e}"))?;
    TOUCHED.with(|t| t.borrow_mut().push((e.kind.clone(), e.key.clone())));
    Ok(())
}

/// What was noted on this thread since the last call.
pub fn touched() -> Vec<(String, String)> {
    TOUCHED.with(|t| std::mem::take(&mut *t.borrow_mut()))
}

/// Note what these things look like now, after a step of `run`.
pub fn note_written(run: &str, things: &[(String, String)]) {
    let p = state::dir().join("written.jsonl");
    for (kind, key) in things {
        if let Some(now) = live(kind, key) {
            let _ = append(&p, &Written { run: run.into(), kind: kind.clone(), key: key.clone(), now }, false);
        }
    }
}

/// A [`Written`] line of this kind (its key: `<kind> <key>` of the entry): the value from before the
/// run was the system's (the distribution's defaults, the global theme), not in the person's own
/// file. Undo takes our line out again instead of writing the value down, so that what the system
/// says keeps counting.
const INHERITED: &str = "inherited";

pub fn note_inherited(e: &Entry) -> Result<()> {
    let w = Written { run: e.run.clone(), kind: INHERITED.into(), key: format!("{} {}", e.kind, e.key), now: None };
    append(&state::dir().join("written.jsonl"), &w, false)
}

/// Was the value from before run `run` the system's ([`note_inherited`])?
pub fn was_inherited(run: &str, e: &Entry) -> bool {
    left(run).contains_key(&(INHERITED.to_string(), format!("{} {}", e.kind, e.key)))
}

/// After the last step of a run: later steps and the session itself (Plasma, on being told) may
/// have changed what an earlier step wrote. That is still the run's doing, not the person's.
pub fn settle(run: &str) {
    let left = left(run);
    let mut once = HashSet::new();
    let things: Vec<(String, String)> = read()
        .into_iter()
        .filter(|e| e.run == run && !ROOT_KINDS.contains(&e.kind.as_str()))
        .map(|e| (e.kind, e.key))
        .filter(|t| once.insert(t.clone()))
        .filter(|t| live(&t.0, &t.1).is_some_and(|now| left.get(t) != Some(&now)))
        .collect();
    note_written(run, &things);
}

/// Kinds the root helper changes (it notes what it left itself).
const ROOT_KINDS: &[&str] = &["service", "file", "power_profile", "plymouth", "ufw", "ufw_state", "packages", "removed", "removed_flatpak", "drivers", "group", crate::hosts::KIND];

fn my_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// The helper's notes of this user's runs, whose names end in `suffix`.
fn root_files(dir: &Path, uid: u32, written: bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.retain(|p| {
        p.file_name().is_some_and(|n| {
            let n = n.to_string_lossy();
            n.starts_with(&format!("{uid}-")) && n.ends_with(".jsonl") && n.ends_with(".written.jsonl") == written
        })
    });
    v.sort();
    v
}

/// Every noted change: this user's journal, and what only the helper could still write down.
pub fn read() -> Vec<Entry> {
    let own = lines(&state::dir().join("journal.jsonl"));
    match my_uid() {
        Some(uid) if !no_root() => merge(own, root_files(Path::new(ROOT_DIR), uid, false).iter().flat_map(|p| lines(p)).collect()),
        _ => own,
    }
}

fn merge(mut own: Vec<Entry>, root: Vec<Entry>) -> Vec<Entry> {
    let have: HashSet<(String, String, String)> = own.iter().map(|e| (e.run.clone(), e.kind.clone(), e.key.clone())).collect();
    let n = own.len();
    own.extend(root.into_iter().filter(|e| !have.contains(&(e.run.clone(), e.kind.clone(), e.key.clone()))));
    if own.len() > n {
        // back into their place (stable: within a second, the order they were noted in)
        own.sort_by_key(|e| e.time);
    }
    own
}

/// What `run` left behind, by the last note about each thing.
pub fn left(run: &str) -> Left {
    let mut m = Left::new();
    let mut take = |v: Vec<Written>| m.extend(v.into_iter().filter(|w| w.run == run).map(|w| ((w.kind, w.key), w.now)));
    if let Some(uid) = my_uid().filter(|_| !no_root()) {
        take(lines(&Path::new(ROOT_DIR).join(format!("{uid}-{run}.written.jsonl"))));
    }
    take(lines(&state::dir().join("written.jsonl")));
    m
}

/// The helper's side of the journal.
pub struct RootJournal {
    dir: PathBuf,
    stem: String,
}

impl RootJournal {
    pub fn open(dir: &Path, uid: u32, run: &str) -> Result<RootJournal> {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // and the folder it is in, in case a strange umask once made it
        for d in [Path::new(ROOT_DIR).parent().filter(|_| dir == Path::new(ROOT_DIR)), Some(dir)].into_iter().flatten() {
            std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        Ok(RootJournal { dir: dir.into(), stem: format!("{uid}-{run}") })
    }
    fn put<T: Serialize>(&self, name: String, v: &T) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let p = self.dir.join(name);
        append(&p, v, true)?;
        // readable by the person's own window, whatever umask we were started with
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).map_err(|e| format!("{}: {e}", p.display()))
    }
    /// On disk before it returns; an error means the change must not be made.
    pub fn add(&self, e: &Entry) -> Result<()> {
        self.put(format!("{}.jsonl", self.stem), e)
    }
    pub fn written(&self, w: &Written) -> Result<()> {
        self.put(format!("{}.written.jsonl", self.stem), w)
    }
}

/// The entry an event of a root job stands for. The window and the helper both note it.
pub fn entry_of(job: &Job, ev: &Event) -> Option<Entry> {
    let new = |kind: &str, key: String| Some(Entry::new(&job.run, kind, key, None));
    match ev {
        Event::Before { kind, key, value, active, .. } => Some(Entry { active: *active, ..Entry::new(&job.run, kind, key.clone(), value.clone()) }),
        // groups and packages have no "before": what was added is noted. (Firewall rules and drivers
        // are noted by the helper itself, one [`Event::Before`] each.)
        Event::Done { index, ok: true, skipped: false, .. } => match job.ops.get(*index)? {
            RootOp::Install { packages } => new("packages", packages.join(" ")),
            RootOp::GroupAdd { group } => new("group", group.clone()),
            // removals cannot be undone by Andalus: noted so History and Undo can say what to reinstall
            RootOp::Remove { packages } => new("removed", packages.join(" ")),
            RootOp::RemoveNamed { packages, along } => new("removed", packages.iter().chain(along).map(String::as_str).collect::<Vec<_>>().join(" ")),
            RootOp::FlatpakRemove { apps } => new("removed_flatpak", apps.join(" ")),
            _ => None,
        },
        _ => None,
    }
}

fn file_hash(p: &Path) -> Option<Option<String>> {
    match std::fs::read(p) {
        Ok(b) => Some(Some(tweaks::task_hash(&b))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
        Err(_) => None,
    }
}

/// The groups of a KDE key as the journal writes them: parted by `/`. A name may have one itself
/// ("SynPS/2 Synaptics TouchPad"), so that and the signs that part a key are written as `%2F`.
pub fn group_text(groups: &[String]) -> String {
    groups.iter().map(|g| g.replace('%', "%25").replace('/', "%2F").replace('|', "%7C")).collect::<Vec<_>>().join("/")
}

/// [`group_text`], read again.
pub fn groups_of(text: &str) -> Vec<String> {
    text.split('/').map(|g| g.replace("%2F", "/").replace("%7C", "|").replace("%25", "%")).collect()
}

/// `file|group/group|key`, as the journal names a KDE key.
pub fn kconfig_key(file: &str, groups: &[String], key: &str) -> String {
    format!("{file}|{}|{key}", group_text(groups))
}

/// How a changed thing is now. None: this cannot be told (a task, a file only root may read).
pub fn live(kind: &str, key: &str) -> Option<Option<String>> {
    live_with(kind, key, &|p, a| crate::system::output_c(p, a, 5))
}

/// [`live`], with the caller's way of starting a program (the helper clears the environment).
pub fn live_with(kind: &str, key: &str, run: &dyn Fn(&str, &[&str]) -> Option<String>) -> Option<Option<String>> {
    let set = |v: String| Some(v).filter(|v| !v.is_empty());
    match kind {
        "kconfig" => {
            let f: Vec<&str> = key.splitn(3, '|').collect();
            let [file, groups, k] = f[..] else { return None };
            let groups = groups_of(groups);
            crate::system::have("kreadconfig6").then(|| settings::kread_groups(file, &groups, k))
        }
        "gsettings" => {
            let (schema, k) = key.split_once('|')?;
            crate::system::have("gsettings").then(|| settings::gsettings_get(schema, k).map(|v| settings::gvariant_norm(&v)))
        }
        "keyfile" => {
            let f: Vec<&str> = key.splitn(3, '|').collect();
            let [path, section, k] = f[..] else { return None };
            match std::fs::read_to_string(settings::user_path(path)?) {
                Ok(t) => Some(settings::keyfile_get(&t, section, k)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
                Err(_) => None,
            }
        }
        "theme" => {
            let (f, g, k, _) = settings::theme_kind(key)?;
            crate::system::have("kreadconfig6").then(|| crate::apply::theme_before(key, settings::kread_opt(f, g, k)))
        }
        "default_app" => crate::system::have("xdg-mime").then(|| tweaks::xdg_mime_query(key).filter(|v| !v.is_empty())),
        "user_file" => file_hash(&data::expand(key)),
        "shell" => Some(crate::shell::written(key)),
        "file" => file_hash(Path::new(key)),
        "service" => run("systemctl", &["show", "--property=UnitFileState,ActiveState", "--", key]).map(|t| set(tweaks::UnitNow::parse(&t).enabled)),
        "user_service" => tweaks::UnitNow::read(key, true).map(|n| set(n.enabled)),
        "power_profile" => {
            let saved = std::fs::read_to_string(tweaks::PPD_STATE).ok().and_then(|t| tweaks::saved_power_profile(&t));
            saved.or_else(|| run("powerprofilesctl", &["get"]).map(|t| t.trim().to_string())).map(set)
        }
        crate::hosts::KIND => std::fs::read_to_string(key).ok().map(|t| crate::hosts::live(&t)),
        "plymouth" => Some(crate::login::plymouth_current(Path::new("/"))),
        "screens" => crate::screens::live(key),
        crate::langkeys::KIND => crate::langkeys::live(key),
        crate::startup::FILE | crate::startup::UNIT => crate::startup::live_state(kind, key),
        _ => None,
    }
}

/// Where a changed thing stands, seen from the run that changed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// as the run left it: undo may put the old state back
    Ours,
    /// as it was before the run: nothing to undo
    Back,
    /// someone changed it since: undo leaves it alone
    Changed,
    /// not known (a run from before 0.7.14, or a kind that cannot be compared)
    Unknown,
}

/// A [`Written`] line of this kind holds the hash of a root-owned file from *before* the run (its
/// saved copy can only be read by root).
pub const FILE_BEFORE: &str = "file_before";

pub fn standing(e: &Entry, left: &Left) -> Standing {
    let Some(now) = live(&e.kind, &e.key) else { return Standing::Unknown };
    let running = || tweaks::UnitNow::read(&e.key, e.kind == "user_service").map(|n| n.running());
    let mut before = before_as_live(e);
    if e.kind == "file" && before.is_none() {
        // the helper's note of the old content's hash
        before = left.get(&(FILE_BEFORE.to_string(), e.key.clone())).cloned();
    }
    judge(e, &now, left.get(&(e.kind.clone(), e.key.clone())), &before, &running)
}

/// The state from before `e`, further back where that state was the doing of an older run that has
/// been undone meanwhile: undoing the older one first left this thing alone (the newer run had
/// changed it), and without this the newer one's undo would bring the older one's value back.
/// `e` first, the oldest (whose `before` counts) last.
pub fn origins(e: &Entry, journal: &[Entry], undos: &BTreeSet<String>, undone: &BTreeSet<String>) -> Vec<Entry> {
    origins_with(e, journal, undos, undone, &left)
}

fn origins_with(e: &Entry, journal: &[Entry], undos: &BTreeSet<String>, undone: &BTreeSet<String>, left: &dyn Fn(&str) -> Left) -> Vec<Entry> {
    let key = (e.kind.clone(), e.key.clone());
    let mut way = vec![e.clone()];
    // (newest first; the first entry of a run holds the state from before it)
    let mut older: Vec<&Entry> = vec![];
    for x in journal.iter().filter(|x| x.kind == e.kind && x.key == e.key && !undos.contains(&x.run)) {
        if x.run == e.run {
            break;
        }
        if older.last().is_none_or(|l| l.run != x.run) {
            older.push(x);
        }
    }
    for x in older.into_iter().rev() {
        let at = &way[way.len() - 1];
        if !undone.contains(&x.run) {
            break;
        }
        let mut before = before_as_live(at);
        if at.kind == "file" && before.is_none() {
            before = left(&at.run).get(&(FILE_BEFORE.to_string(), at.key.clone())).cloned();
        }
        match (before, left(&x.run).get(&key)) {
            (Some(b), Some(l)) if b == *l || material_you(at, l, &b) => way.push(x.clone()),
            _ => break,
        }
    }
    way
}

/// `e.before` in the form [`live`] gives; None: cannot be told.
fn before_as_live(e: &Entry) -> Option<Option<String>> {
    match e.kind.as_str() {
        // the backup of that run, by its hash
        "user_file" => match &e.before {
            Some(run) => file_hash(&crate::apply::backup_path(run, &e.key)).filter(Option::is_some),
            None => Some(None),
        },
        "file" => e.before.is_none().then_some(None),
        crate::startup::FILE | crate::startup::UNIT => crate::startup::before_state(e),
        "gsettings" => Some(e.before.as_deref().map(settings::gvariant_norm)),
        _ => Some(e.before.clone().filter(|b| !b.is_empty() || e.kind != "service" && e.kind != "user_service")),
    }
}

/// How a unit is set up for the next start, whatever systemd calls it.
fn unit_class(s: Option<&str>) -> &'static str {
    match s.unwrap_or("") {
        s if s.starts_with("masked") => "masked",
        "enabled" | "enabled-runtime" => "on",
        "static" | "alias" | "indirect" | "generated" | "transient" => "own",
        _ => "off",
    }
}

/// The wallpaper colours service (KDE Material You Colors) writes its scheme again whenever the
/// wallpaper changes, under two names: still ours, if the run itself left them.
fn material_you(e: &Entry, left: &Option<String>, now: &Option<String>) -> bool {
    let my = |v: &Option<String>| v.as_deref().is_some_and(|v| v.starts_with("MaterialYou"));
    (e.kind == "theme" && e.key == "colors" || e.kind == "kconfig" && e.key.ends_with("|ColorScheme")) && my(left) && my(now)
}

fn judge(e: &Entry, now: &Option<String>, left: Option<&Option<String>>, before: &Option<Option<String>>, running: &dyn Fn() -> Option<bool>) -> Standing {
    let unit = e.kind == "service" || e.kind == "user_service";
    let same = |a: &Option<String>, b: &Option<String>| if unit { unit_class(a.as_deref()) == unit_class(b.as_deref()) } else { a == b };
    if before.as_ref().is_some_and(|b| same(b, now)) && (!unit || e.active.is_some_and(|a| running() == Some(a))) {
        return Standing::Back;
    }
    match left {
        None => Standing::Unknown,
        Some(l) if same(l, now) || material_you(e, l, now) => Standing::Ours,
        Some(_) => Standing::Changed,
    }
}

/// The `systemctl` verbs that bring a unit back to how it was, in order. `active` None: an old
/// journal, where "enabled" meant "and running" too.
pub fn restore_unit(before: &str, active: Option<bool>, now: &tweaks::UnitNow) -> Vec<&'static str> {
    let mut v = vec![];
    // the unit is gone (its package was removed): nothing to bring back
    if now.enabled.is_empty() && !now.running() {
        return v;
    }
    let (was, is) = (unit_class(Some(before)), unit_class(Some(&now.enabled)));
    // Andalus masks nothing: someone made sure that it never starts
    if is == "masked" && was != "masked" {
        return v;
    }
    match was {
        "masked" if is != "masked" => v.push("mask"),
        "on" if is != "on" => v.push("enable"),
        "off" if is == "on" => v.push("disable"),
        _ => {}
    }
    let run = match (active, was) {
        (Some(a), _) => Some(a),
        (None, "on") => Some(true),
        (None, "own") => None,
        (None, _) => Some(false),
    };
    match run {
        Some(true) if !now.running() => v.push("start"),
        Some(false) if now.running() => v.push("stop"),
        _ => {}
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use tweaks::UnitNow;

    fn dir(tag: &str) -> crate::scratch::Scratch {
        crate::scratch::Scratch::new(tag)
    }
    fn e(kind: &str, key: &str, before: Option<&str>) -> Entry {
        Entry { run: "1".into(), time: 5, kind: kind.into(), key: key.into(), before: before.map(String::from), active: None }
    }
    fn s(v: &str) -> Option<String> {
        Some(v.into())
    }

    #[test]
    fn a_group_with_a_slash_in_its_name() {
        let g = ["Libinput".to_string(), "2".into(), "SynPS/2 100% a|b".into()];
        let k = kconfig_key("kcminputrc", &g, "TapToClick");
        assert_eq!(k.split('|').count(), 3, "{k}");
        assert_eq!(groups_of(k.split('|').nth(1).unwrap()), g);
        assert_eq!(group_text(&["Containments".into(), "2".into()]), "Containments/2", "as it always was");
    }

    #[test]
    fn an_old_journal_still_loads_and_a_cut_line_costs_only_itself() {
        let d = dir("lines");
        let p = d.join("j");
        std::fs::write(&p, "{\"run\":\"1\",\"time\":2,\"kind\":\"service\",\"key\":\"ufw.service\",\"before\":\"disabled\"}\n{\"run\":\"1\",\"ti").unwrap();
        append(&p, &e("group", "video", None), true).unwrap();
        let v: Vec<Entry> = lines(&p);
        assert_eq!(v.len(), 2, "{v:?}");
        assert_eq!((v[0].active, v[0].before.as_deref()), (None, Some("disabled")));
        assert_eq!(v[1].key, "video");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn what_only_the_helper_noted_is_not_lost() {
        let d = dir("root");
        let j = RootJournal::open(&d, 1000, "7").unwrap();
        j.add(&Entry { run: "7".into(), time: 10, active: Some(true), ..e("service", "ufw.service", Some("disabled")) }).unwrap();
        j.add(&Entry { run: "7".into(), time: 11, ..e("file", "/etc/keyd/default.conf", None) }).unwrap();
        j.written(&Written { run: "7".into(), kind: "service".into(), key: "ufw.service".into(), now: s("enabled") }).unwrap();
        // another person's run on the same PC
        RootJournal::open(&d, 1001, "8").unwrap().add(&e("service", "sshd.service", None)).unwrap();
        let files = root_files(&d, 1000, false);
        assert_eq!(files.len(), 1, "{files:?}");
        assert_eq!(root_files(&d, 1000, true).len(), 1);
        assert_eq!(root_files(&d, 100, false).len(), 0, "100 is not 1000");
        let root: Vec<Entry> = files.iter().flat_map(|p| lines(p)).collect();
        // the window wrote the first one down and then died; a later run came after
        let own = vec![Entry { run: "7".into(), time: 10, ..e("service", "ufw.service", Some("disabled")) }, Entry { run: "9".into(), time: 20, ..e("kconfig", "x", None) }];
        let all = merge(own, root);
        assert_eq!(all.iter().map(|e| (e.run.as_str(), e.kind.as_str())).collect::<Vec<_>>(), [("7", "service"), ("7", "file"), ("9", "kconfig")]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn undo_only_touches_what_is_still_as_the_run_left_it() {
        let no = || None;
        let k = e("kconfig", "kdeglobals|KDE|widgetStyle", Some("Breeze"));
        let b = Some(s("Breeze"));
        assert_eq!(judge(&k, &s("Darkly"), Some(&s("Darkly")), &b, &no), Standing::Ours);
        assert_eq!(judge(&k, &s("Oxygen"), Some(&s("Darkly")), &b, &no), Standing::Changed, "the person chose another style since");
        assert_eq!(judge(&k, &None, Some(&s("Darkly")), &b, &no), Standing::Changed, "or removed it");
        assert_eq!(judge(&k, &s("Breeze"), Some(&s("Darkly")), &b, &no), Standing::Back);
        assert_eq!(judge(&k, &s("Darkly"), None, &b, &no), Standing::Unknown, "a run from before 0.7.14");
        // a file the run created, and the person edited
        let f = e("user_file", "~/.config/x", None);
        assert_eq!(judge(&f, &s("h1"), Some(&s("h1")), &Some(None), &no), Standing::Ours);
        assert_eq!(judge(&f, &s("h2"), Some(&s("h1")), &Some(None), &no), Standing::Changed);
        assert_eq!(judge(&f, &None, Some(&s("h1")), &Some(None), &no), Standing::Back);
        // the wallpaper colours service swaps its own scheme names
        let t = e("theme", "colors", Some("BreezeLight"));
        assert_eq!(judge(&t, &s("MaterialYouLight"), Some(&s("MaterialYouDark")), &Some(s("BreezeLight")), &no), Standing::Ours);
        assert_eq!(judge(&t, &s("MaterialYouLight"), Some(&s("BreezeDark")), &Some(s("BreezeLight")), &no), Standing::Changed, "chosen by the person since");
        assert_eq!(judge(&t, &s("Nord"), Some(&s("MaterialYouDark")), &Some(s("BreezeLight")), &no), Standing::Changed);
    }

    #[test]
    fn runs_undone_in_any_order_give_back_the_first_state() {
        let set = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<BTreeSet<_>>();
        let k = "kdeglobals|KDE|widgetStyle";
        let of = |run: &str, before: &str| Entry { run: run.into(), ..e("kconfig", k, Some(before)) };
        let j = [of("1", "Breeze"), of("2", "Darkly"), of("3", "Oxygen")];
        let left = |run: &str| Left::from([(("kconfig".to_string(), k.to_string()), s(match run { "1" => "Darkly", "2" => "Oxygen", _ => "Fusion" }))]);
        let back = |undone: &[&str]| origins_with(&j[2], &j, &set(&[]), &set(undone), &left).pop().unwrap().before.unwrap();
        assert_eq!(back(&[]), "Oxygen", "the run before is in effect: its value");
        assert_eq!(back(&["2"]), "Darkly", "2 undone, 1 in effect");
        assert_eq!(back(&["1", "2"]), "Breeze");
        assert_eq!(back(&["1"]), "Oxygen", "2 still needs its own");
        // the person chose something themselves between the runs
        let mine = [of("1", "Breeze"), of("2", "Nord")];
        assert_eq!(origins_with(&mine[1], &mine, &set(&[]), &set(&["1"]), &left)[0].before.as_deref(), Some("Nord"));
        assert_eq!(origins_with(&mine[1], &mine, &set(&[]), &set(&["1"]), &left).len(), 1);
    }

    #[test]
    fn a_service_is_judged_by_its_setup_and_by_running() {
        let u = |active| Entry { active, ..e("service", "x.service", Some("disabled")) };
        let b = Some(s("disabled"));
        assert_eq!(judge(&u(Some(true)), &s("enabled"), Some(&s("enabled")), &b, &|| Some(true)), Standing::Ours);
        assert_eq!(judge(&u(Some(true)), &s("disabled"), Some(&s("enabled")), &b, &|| Some(true)), Standing::Back);
        assert_eq!(judge(&u(Some(true)), &s("disabled"), Some(&s("enabled")), &b, &|| Some(false)), Standing::Changed, "switched off and stopped by hand since: stays");
        assert_eq!(judge(&u(None), &s("enabled"), Some(&s("enabled")), &b, &|| Some(true)), Standing::Ours);
    }

    #[test]
    fn units_go_back_to_exactly_how_they_were() {
        let now = |e: &str, a: &str| UnitNow { enabled: e.into(), active: a.into() };
        // it ran without being switched on: undo must not stop it
        assert_eq!(restore_unit("disabled", Some(true), &now("enabled", "active")), ["disable"]);
        assert_eq!(restore_unit("disabled", Some(false), &now("enabled", "active")), ["disable", "stop"]);
        // switched on, but not running
        assert_eq!(restore_unit("enabled", Some(false), &now("disabled", "inactive")), ["enable"]);
        assert!(restore_unit("enabled", Some(true), &now("masked", "inactive")).is_empty(), "masked by the person since");
        assert!(restore_unit("disabled", None, &now("masked", "inactive")).is_empty());
        assert_eq!(restore_unit("masked", Some(false), &now("enabled", "active")), ["mask", "stop"]);
        assert_eq!(restore_unit("static", Some(false), &now("static", "active")), ["stop"]);
        // journals from before 0.7.14
        assert_eq!(restore_unit("disabled", None, &now("enabled", "active")), ["disable", "stop"]);
        assert_eq!(restore_unit("enabled", None, &now("disabled", "inactive")), ["enable", "start"]);
        assert!(restore_unit("enabled", Some(true), &now("enabled", "active")).is_empty());
        assert!(restore_unit("disabled", Some(false), &now("", "inactive")).is_empty(), "its package is gone");
    }
}
