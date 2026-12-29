//! The firewall's setting was cut into single ones: the history of the old one must still go back,
//! and not take more than its own. One test, alone in its program: it sets the environment.
use andalus_core::job::RootOp;
use andalus_core::scratch::Scratch;
use andalus_core::{apply, state, tweaks};
use std::path::Path;

const OLD: &str = "1797000000";
const NEW: &str = "1797000500";

#[test]
fn the_old_firewall_setting_goes_back() {
    let s = Scratch::new("firewall-undo");
    let home = s.join("home");
    std::fs::create_dir_all(&home).unwrap();
    for v in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME"] {
        std::env::remove_var(v);
    }
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").canonicalize().unwrap();
    for (k, v) in [("HOME", home.to_str().unwrap()), ("XDG_RUNTIME_DIR", s.to_str().unwrap()), ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"), ("LANG", "C.UTF-8"), ("ANDALUS_DATA", data.to_str().unwrap())] {
        std::env::set_var(k, v);
    }
    // what the helper wrote down for "firewall-lan-sharing" at home, then, elsewhere, for the new
    // "firewall-kdeconnect" (at home it found the rule there, and noted nothing)
    let entry = |run: &str, kind: &str, key: &str, before: Option<&str>| serde_json::json!({"run": run, "time": 1, "kind": kind, "key": key, "before": before}).to_string();
    let lines = [
        entry(OLD, "ufw_state", "ufw", Some("disabled")),
        entry(OLD, "ufw", "53317|any|192.168.1.0/24", None),
        entry(OLD, "ufw", "1714:1764|tcp|192.168.1.0/24", None),
        entry(OLD, "ufw", "1714:1764|udp|192.168.1.0/24", None),
        entry(NEW, "ufw", "1714:1764|tcp|10.0.5.0/24", None),
        entry(NEW, "ufw", "1714:1764|udp|10.0.5.0/24", None),
    ];
    std::fs::create_dir_all(state::dir()).unwrap();
    std::fs::write(state::dir().join("journal.jsonl"), lines.join("\n") + "\n").unwrap();

    let del = |ports: &str, proto: &str, from: &str| RootOp::UfwDelete { ports: ports.into(), proto: proto.into(), from: from.into() };
    // (a PC with snapshots takes one first)
    let ops = |u: &apply::Undo| u.job.ops.iter().filter(|o| !matches!(o, RootOp::Snapshot { .. })).cloned().collect::<Vec<_>>();
    let all = tweaks::load().unwrap();
    let u = apply::plan_undo(OLD);
    u.job.validate(&all).expect("the helper takes it");
    // its own rules and the state of the firewall, and nothing of the later run
    let home = "192.168.1.0/24";
    assert_eq!(ops(&u), [del("1714:1764", "udp", home), del("1714:1764", "tcp", home), del("53317", "any", home), RootOp::UfwDisable]);
    assert!(u.user.is_empty() && u.not_undone.is_empty(), "{:?}", u.not_undone);
    // each rule that goes is named to the person before they agree
    let said: Vec<String> = u.job.ops.iter().map(|o| o.describe().to_string()).collect();
    assert!(said.iter().any(|t| t.contains("1714:1764") && t.contains(home)) && said.iter().any(|t| t.contains("firewall off")), "{said:?}");

    let n = apply::plan_undo(NEW);
    n.job.validate(&all).unwrap();
    assert_eq!(ops(&n), [del("1714:1764", "udp", "10.0.5.0/24"), del("1714:1764", "tcp", "10.0.5.0/24")]);
}
