//! What is ticked on the "To do" widget. The tasks themselves are the widget's text, in the page
//! (page.rs); a click on the desktop never writes to the page, only to this file of its own:
//! `~/.local/state/andalus-desktop/todo.json`, {"<page>/<widget>": ["task", …]}.
//!
//! A task is known by its words: one that is written anew is open again. The file is replaced as a
//! whole; one that cannot be read is put aside.
use crate::paths;
use gtk::gio;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

type Ticks = BTreeMap<String, Vec<String>>;

fn file() -> PathBuf {
    paths::state_dir().join("todo.json")
}

fn all() -> MutexGuard<'static, Ticks> {
    static ALL: OnceLock<Mutex<Ticks>> = OnceLock::new();
    ALL.get_or_init(|| Mutex::new(load(&file()))).lock().unwrap_or_else(|e| e.into_inner())
}

fn load(p: &Path) -> Ticks {
    let Ok(t) = fs::read_to_string(p) else { return Ticks::new() };
    serde_json::from_str(&t).unwrap_or_else(|e| {
        eprintln!("andalus-desktop: {}: {e}; put aside", p.display());
        if let Some(to) = (1..100).map(|n| p.with_extension(format!("broken-{n}.json"))).find(|t| !t.exists()) {
            let _ = fs::rename(p, to);
        }
        Ticks::new()
    })
}

fn save(p: &Path, t: &Ticks) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    // (one that was damaged meanwhile is put aside, not written over)
    load(p);
    let tmp = p.with_extension("json.tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(serde_json::to_string_pretty(t)?.as_bytes())?;
    f.sync_all()?;
    fs::rename(&tmp, p)
}

/// The tasks of a text, one a line: (what it is known by, its words). The same words twice are two.
pub fn tasks(text: &str) -> Vec<(String, String)> {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let n = seen.entry(l).or_default();
            *n += 1;
            (if *n == 1 { l.to_string() } else { format!("{l}\n{n}") }, l.to_string())
        })
        .collect()
}

pub fn is_ticked(page: &str, widget: &str, task: &str) -> bool {
    all().get(&format!("{page}/{widget}")).is_some_and(|t| t.iter().any(|x| x == task))
}

/// Tick a task, or open it again. `text`: the widget's tasks now; ticks of others are forgotten.
pub fn toggle(page: &str, widget: &str, text: &str, task: &str) {
    flip(&mut all(), &format!("{page}/{widget}"), text, task);
    // (the disk may be slow; whoever writes last writes the newest)
    gio::spawn_blocking(|| {
        static WRITING: Mutex<()> = Mutex::new(());
        let _one = WRITING.lock();
        let now = all().clone();
        if let Err(e) = save(&file(), &now) {
            eprintln!("andalus-desktop: {}: {e}", file().display());
        }
    });
}

fn flip(all: &mut Ticks, key: &str, text: &str, task: &str) {
    let there = tasks(text);
    let mut t = all.remove(key).unwrap_or_default();
    let had = t.iter().any(|x| x == task);
    t.retain(|x| x != task && there.iter().any(|(k, _)| k == x));
    if !had && there.iter().any(|(k, _)| k == task) {
        t.push(task.into());
    }
    if !t.is_empty() {
        all.insert(key.into(), t);
    }
}

/// The text without the ticked tasks.
pub fn without_ticked(page: &str, widget: &str, text: &str) -> String {
    tasks(text).into_iter().filter(|(k, _)| !is_ticked(page, widget, k)).map(|(_, l)| l).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_belong_to_the_words() {
        let text = "milk\n\n  bread \nmilk\r\n";
        let keys: Vec<String> = tasks(text).into_iter().map(|t| t.0).collect();
        assert_eq!(keys, ["milk", "bread", "milk\n2"]);
        let mut t = Ticks::new();
        flip(&mut t, "mine/a", text, "milk\n2");
        flip(&mut t, "mine/a", text, "bread");
        flip(&mut t, "mine-2/a", text, "bread");
        assert_eq!(t["mine/a"], ["milk\n2", "bread"]);
        // another tick; one whose task is gone is forgotten; one that never was is not kept
        flip(&mut t, "mine/a", "milk\nmilk", "milk");
        assert_eq!(t["mine/a"], ["milk\n2", "milk"]);
        flip(&mut t, "mine-2/a", text, "bread");
        flip(&mut t, "mine-2/a", text, "eggs");
        assert!(!t.contains_key("mine-2/a"));
    }

    #[test]
    fn the_file_is_kept_whole() {
        let d = std::env::temp_dir().join(format!("andalus-todo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let p = d.join("todo.json");
        assert!(load(&p).is_empty());
        let t = Ticks::from([("mine/a".to_string(), vec!["خبز".to_string(), "milk\n2".into()])]);
        save(&p, &t).unwrap();
        assert_eq!(load(&p), t);
        fs::write(&p, "{broken").unwrap();
        assert!(load(&p).is_empty() && !p.exists());
        assert_eq!(fs::read_to_string(d.join("todo.broken-1.json")).unwrap(), "{broken");
        fs::remove_dir_all(d).unwrap();
    }
}
