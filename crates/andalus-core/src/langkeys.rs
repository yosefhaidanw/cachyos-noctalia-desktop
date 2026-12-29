//! The keys that switch the keyboard's language, as KDE's own shortcut ("Switch to Next Keyboard
//! Layout"). Unlike XKB's options it answers when a key is let go, so Alt+Shift+Tab and Alt+Shift+N
//! stay what they are (tried under a private KWin 6.8.4).
//!
//! Every pair is a thing of its own in the journal (kind [`KIND`]): what else the shortcut has, KDE's
//! own key or one the person chose, is never touched, neither by a change nor by its Undo.
//!
//! `ANDALUS_LANGKEYS_FAKE=<file.json>` stands in for KDE's service in tests and pictures: `{"keys":
//! [402653259], "taken": {"268435488": "Search"}}`.
use crate::journal::Entry;
use crate::{kdebus, Result};
use serde_json::{json, Value};

/// The kind of its journal entries; the key is the pair's [`Pair::name`].
pub const KIND: &str = "kshortcut";
const ON: &str = "on";

const DEST: &str = "org.kde.kglobalaccel";
const PATH: &str = "/kglobalaccel";
const IFACE: &str = "org.kde.KGlobalAccel";
/// The action: component, action, and both once more as KDE shows them.
const ACTION: [&str; 4] = ["KDE Keyboard Layout Switcher", "Switch to Next Keyboard Layout", "Keyboard Layout Switcher", "Switch to Next Keyboard Layout"];

/// Two keys held together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    AltShift,
    WinSpace,
}

impl Pair {
    pub const ALL: [Pair; 2] = [Pair::AltShift, Pair::WinSpace];

    /// As KDE writes it.
    pub fn name(self) -> &'static str {
        match self {
            Pair::AltShift => "Alt+Shift",
            Pair::WinSpace => "Meta+Space",
        }
    }

    /// The XKB option that does the same.
    pub fn option(self) -> &'static str {
        match self {
            Pair::AltShift => "grp:alt_shift_toggle",
            Pair::WinSpace => "grp:win_space_toggle",
        }
    }

    pub fn of_option(o: &str) -> Option<Pair> {
        Pair::ALL.into_iter().find(|p| p.option() == o)
    }

    fn of_name(n: &str) -> Option<Pair> {
        Pair::ALL.into_iter().find(|p| p.name() == n)
    }

    /// Qt's numbers for it, ours first (Alt held and Shift pressed, or the other way round: KDE
    /// answers both with either).
    fn codes(self) -> &'static [i64] {
        match self {
            Pair::AltShift => &[0x0900_0020, 0x0300_0023],
            Pair::WinSpace => &[0x1000_0020],
        }
    }
}

fn fake() -> Option<std::path::PathBuf> {
    std::env::var_os("ANDALUS_LANGKEYS_FAKE").filter(|v| !v.is_empty()).map(Into::into)
}

fn fake_read(p: &std::path::Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

fn numbers(v: &Value) -> Vec<i64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|k| *k != 0).collect()
}

/// The keys of the shortcut now. None: KDE's service does not run, or does not know the shortcut.
fn keys() -> Option<Vec<i64>> {
    if let Some(f) = fake() {
        return fake_read(&f)?.get("keys").map(numbers);
    }
    kdebus::call(DEST, PATH, IFACE, "getComponent", &["s", ACTION[0]])?;
    let mut a = vec!["as", "4"];
    a.extend(ACTION);
    kdebus::call(DEST, PATH, IFACE, "shortcut", &a).map(|v| numbers(&v))
}

/// `asa(ai)` as busctl takes it: each key is four numbers, three of them for keys pressed after it.
fn set_args(keys: &[i64]) -> Vec<String> {
    let mut a: Vec<String> = ["asa(ai)", "4"].into_iter().chain(ACTION).map(String::from).collect();
    a.push(keys.len().to_string());
    for k in keys {
        a.extend(["4".into(), k.to_string(), "0".into(), "0".into(), "0".into()]);
    }
    a
}

fn write(new: &[i64]) -> Result<()> {
    if let Some(f) = fake() {
        let mut v = fake_read(&f).ok_or("the made-up shortcuts cannot be read")?;
        v["keys"] = json!(new);
        return std::fs::write(&f, v.to_string()).map_err(|e| e.to_string());
    }
    let a = set_args(new);
    kdebus::tell(DEST, PATH, IFACE, "setForeignShortcutKeys", &a.iter().map(String::as_str).collect::<Vec<_>>());
    // (it answers in an order of its own)
    let sorted = |mut v: Vec<i64>| {
        v.sort_unstable();
        v
    };
    if keys().map(sorted) == Some(sorted(new.to_vec())) { Ok(()) } else { Err("KDE did not take the keys".into()) }
}

/// The pairs in use. None: they cannot be set this way here.
pub fn read() -> Option<Vec<Pair>> {
    keys().map(|k| Pair::ALL.into_iter().filter(|p| has(&k, *p)).collect())
}

fn has(keys: &[i64], p: Pair) -> bool {
    p.codes().iter().any(|c| keys.contains(c))
}

/// The keys with this pair, or without it; every other stays, in its order.
fn with(keys: &[i64], p: Pair, on: bool) -> Vec<i64> {
    let mut v: Vec<i64> = keys.iter().copied().filter(|k| on || !p.codes().contains(k)).collect();
    if on && !has(&v, p) {
        v.push(p.codes()[0]);
    }
    v
}

/// What else this pair does ("KRunner"), if something has it. It is never taken away from there.
pub fn taken(p: Pair) -> Option<String> {
    if let Some(f) = fake() {
        let v = fake_read(&f)?;
        return p.codes().iter().find_map(|c| v.get("taken")?.get(c.to_string())?.as_str().map(String::from));
    }
    p.codes().iter().find_map(|c| {
        let c = c.to_string();
        // (0: exactly this key)
        let v = kdebus::call(DEST, PATH, IFACE, "globalShortcutsByKey", &["(ai)(i)", "4", &c, "0", "0", "0", "0"])?;
        other(&v)
    })
}

/// The name of the first action in KDE's answer that is not ours: (action, its name, component, its
/// name, …). A program's launcher is called by the program.
fn other(v: &Value) -> Option<String> {
    v.as_array()?.iter().find_map(|s| {
        let t = |i: usize| s.get(i).and_then(Value::as_str).unwrap_or("");
        if t(2) == ACTION[0] && t(0) == ACTION[1] {
            return None;
        }
        let names = if t(0).starts_with('_') { [t(3), t(1), t(2)] } else { [t(1), t(0), t(3)] };
        names.into_iter().find(|n| !n.is_empty()).map(String::from)
    })
}

/// Switch a pair on or off as a part of `run`.
pub(crate) fn set(run: &str, p: Pair, on: bool) -> Result<()> {
    let now = keys().ok_or("KDE's shortcuts are not running")?;
    if has(&now, p) == on {
        return Ok(());
    }
    if let Some(who) = taken(p).filter(|_| on) {
        return Err(format!("{} is in use: {who}", p.name()));
    }
    let thing = (KIND.to_string(), p.name().to_string());
    crate::journal::add(&Entry::new(run, KIND, p.name(), has(&now, p).then(|| ON.into())))?;
    let done = write(&with(&now, p, on));
    crate::journal::touched();
    crate::journal::note_written(run, &[thing]);
    done
}

/// Its state for the journal: is the pair in use? None: not known.
pub(crate) fn live(key: &str) -> Option<Option<String>> {
    let (p, now) = (Pair::of_name(key)?, keys()?);
    Some(has(&now, p).then(|| ON.into()))
}

/// Put one pair back as it was; the shortcut's other keys stay as they are now.
pub(crate) fn undo(e: &Entry) -> Result<()> {
    let p = Pair::of_name(&e.key).ok_or("bad journal entry")?;
    let now = keys().ok_or("KDE's shortcuts are not running")?;
    let new = with(&now, p, e.before.is_some());
    if new == now { Ok(()) } else { write(&new) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// KDE's own key, Meta+Alt+K
    const OWN: i64 = 0x1800_004b;

    #[test]
    fn a_pair_comes_and_goes_and_the_others_stay() {
        let a = with(&[OWN], Pair::AltShift, true);
        assert_eq!(a, [OWN, 0x0900_0020]);
        let b = with(&a, Pair::WinSpace, true);
        assert_eq!(b, [OWN, 0x0900_0020, 0x1000_0020]);
        assert_eq!(with(&b, Pair::AltShift, true), b, "there already");
        assert_eq!(with(&b, Pair::AltShift, false), [OWN, 0x1000_0020]);
        // chosen in KDE's settings with Shift first: the same pair
        assert!(has(&[0x0300_0023], Pair::AltShift));
        assert_eq!(with(&[0x0300_0023, OWN], Pair::AltShift, false), [OWN]);
    }

    #[test]
    fn busctl_gets_what_kde_expects() {
        let a = set_args(&[OWN, 0x1000_0020]);
        assert_eq!(a[..2], ["asa(ai)", "4"]);
        assert_eq!(a[6..], ["2", "4", "402653259", "0", "0", "0", "4", "268435488", "0", "0", "0"]);
        assert_eq!(set_args(&[]).last().unwrap(), "0");
    }

    #[test]
    fn who_else_has_the_keys_is_said_by_name() {
        let own = json!([ACTION[1], "x", ACTION[0], "y", "", "", [1], [1]]);
        assert_eq!(other(&json!([own])), None);
        assert_eq!(other(&json!([own, ["_launch", "KRunner", "org.kde.krunner.desktop", "Search", "", "", [1], []]])).as_deref(), Some("Search"));
        assert_eq!(other(&json!([["Overview", "Toggle Overview", "kwin", "KWin", "", "", [1], []]])).as_deref(), Some("Toggle Overview"));
    }
}
