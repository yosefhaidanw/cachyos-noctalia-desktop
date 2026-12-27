//! Reading KDE's running programs over D-Bus (systemd's `busctl`, which answers in JSON). Nothing is
//! started for a question: a program that does not run gives no answer.
//!
//! `ANDALUS_EVERYDAY_FAKE=<file.json>` stands in for them in tests and pictures: `{"input": {"event4":
//! {…}}, "night": {…}, "power": {…}}`, each with the properties the real one has.
use serde_json::{Map, Value};

fn ask(system: bool, args: &[&str]) -> Option<Value> {
    let mut a = vec![if system { "--system" } else { "--user" }, "--json=short", "--auto-start=no", "--timeout=3"];
    a.extend(args);
    let out = crate::system::output_c("busctl", &a, 5)?;
    serde_json::from_str::<Value>(out.trim()).ok()
}

/// All properties of an object, by name.
pub(crate) fn properties(dest: &str, path: &str, iface: &str) -> Option<Map<String, Value>> {
    let v = ask(false, &["call", dest, path, "org.freedesktop.DBus.Properties", "GetAll", "s", iface])?;
    let m = v.get("data")?.get(0)?.as_object()?;
    Some(m.iter().map(|(k, v)| (k.clone(), v.get("data").cloned().unwrap_or(Value::Null))).collect())
}

/// The first value a method answers with. `args`: their signature and values, as busctl takes them.
pub(crate) fn call(dest: &str, path: &str, iface: &str, method: &str, args: &[&str]) -> Option<Value> {
    let mut a = vec!["call", dest, path, iface, method];
    a.extend(args);
    ask(false, &a)?.get("data")?.get(0).cloned()
}

/// A property of a system service.
pub(crate) fn system_property(dest: &str, path: &str, iface: &str, name: &str) -> Option<Value> {
    ask(true, &["get-property", dest, path, iface, name])?.get("data").cloned()
}

/// A method that answers nothing.
pub(crate) fn tell(dest: &str, path: &str, iface: &str, method: &str, args: &[&str]) -> bool {
    let mut a = vec!["--user", "--auto-start=no", "--timeout=3", "call", dest, path, iface, method];
    a.extend(args);
    crate::system::output_c("busctl", &a, 5).is_some()
}

/// The made-up answers for one of the parts.
pub(crate) fn fake(part: &str) -> Option<Option<Value>> {
    let f = std::env::var_os("ANDALUS_EVERYDAY_FAKE").filter(|v| !v.is_empty())?;
    let v: Value = std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    Some(v.get(part).cloned())
}

pub(crate) fn yes(m: &Map<String, Value>, k: &str) -> bool {
    m.get(k).and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn number(m: &Map<String, Value>, k: &str) -> Option<f64> {
    m.get(k).and_then(Value::as_f64)
}
