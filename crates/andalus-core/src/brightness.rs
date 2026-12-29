//! How bright a built-in screen is, through KDE's power service (`org.kde.ScreenBrightness`).
//!
//! Only screens the service calls internal: an external one may be told over its cable (DDC), which
//! Andalus never does. It is a control of the moment: no journal, no Undo but the slider itself.
//!
//! `ANDALUS_EVERYDAY_FAKE`, part "brightness": `{"display0": {"Label": …, "IsInternal": true,
//! "MaxBrightness": 400, "Brightness": 240}}`.
use crate::kdebus::{self, number, yes};
use serde_json::{Map, Value};

const DEST: &str = "org.kde.ScreenBrightness";
const PATH: &str = "/org/kde/ScreenBrightness";
const IFACE: &str = "org.kde.ScreenBrightness";
const DISPLAY: &str = "org.kde.ScreenBrightness.Display";

/// Never darker than this (per cent): one has to see the slider to bring it back.
pub const LEAST: u32 = 5;
/// `SetBrightness`: no picture of a sun over the screen; the slider is one.
const QUIET: &str = "1";

#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    /// "display0"
    pub id: String,
    pub label: String,
    pub built_in: bool,
    pub max: i64,
    pub now: i64,
}

impl Panel {
    fn from(id: &str, m: &Map<String, Value>) -> Option<Panel> {
        let max = number(m, "MaxBrightness").filter(|v| *v >= 1.0)? as i64;
        let now = (number(m, "Brightness")? as i64).clamp(0, max);
        Some(Panel { id: id.into(), label: m.get("Label").and_then(Value::as_str).unwrap_or("").into(), built_in: yes(m, "IsInternal"), max, now })
    }

    pub fn percent(&self) -> u32 {
        (self.now as f64 * 100.0 / self.max as f64).round() as u32
    }

    /// The service's number for this many per cent.
    fn value(&self, percent: u32) -> i64 {
        (self.max as f64 * f64::from(percent.clamp(LEAST, 100)) / 100.0).round().max(1.0) as i64
    }
}

/// Every screen the service knows; none when it does not run. Not on the UI thread.
pub fn read() -> Vec<Panel> {
    if let Some(f) = kdebus::fake("brightness") {
        return f.as_ref().and_then(Value::as_object).into_iter().flatten().filter_map(|(id, m)| Panel::from(id, m.as_object()?)).collect();
    }
    let Some(top) = kdebus::properties(DEST, PATH, IFACE) else { return vec![] };
    let ids = top.get("DisplaysDBusNames").and_then(Value::as_array).cloned().unwrap_or_default();
    ids.iter().filter_map(Value::as_str).filter(|id| plain(id)).filter_map(|id| Panel::from(id, &kdebus::properties(DEST, &format!("{PATH}/{id}"), DISPLAY)?)).collect()
}

/// The built-in screen, the only one that gets a slider.
pub fn built_in() -> Option<Panel> {
    read().into_iter().find(|p| p.built_in)
}

/// The name of an object, not a way to another one.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Make it this bright. False: not done; always so for a screen that is not built in.
pub fn set(p: &Panel, percent: u32) -> bool {
    if !p.built_in || !plain(&p.id) {
        return false;
    }
    if kdebus::fake("brightness").is_some() {
        return true;
    }
    kdebus::tell(DEST, &format!("{PATH}/{}", p.id), DISPLAY, "SetBrightness", &["iu", &p.value(percent).to_string(), QUIET])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn panel(v: Value) -> Option<Panel> {
        Panel::from("display0", v.as_object().unwrap())
    }

    #[test]
    fn it_never_goes_dark_and_never_too_far() {
        let p = panel(json!({ "Label": "Built-in", "IsInternal": true, "MaxBrightness": 400, "Brightness": 240 })).unwrap();
        assert_eq!((p.percent(), p.value(0), p.value(62), p.value(900)), (60, 20, 248, 400));
        // a panel with few steps still has one left
        let few = panel(json!({ "IsInternal": true, "MaxBrightness": 7, "Brightness": 9 })).unwrap();
        assert_eq!((few.percent(), few.value(0)), (100, 1));
    }

    #[test]
    fn a_screen_on_a_cable_is_left_alone() {
        let p = panel(json!({ "Label": "Desk", "IsInternal": false, "MaxBrightness": 100, "Brightness": 50 })).unwrap();
        assert!(!set(&p, 80));
        assert!(!set(&Panel { built_in: true, id: "../x".into(), ..p }, 80));
        // (nothing said about it: not built in)
        assert!(!panel(json!({ "MaxBrightness": 100, "Brightness": 50 })).unwrap().built_in);
        assert!(panel(json!({ "MaxBrightness": 0, "Brightness": 0 })).is_none());
    }
}
