//! One setting out of a run that did three, taken back alone, in a home of its own. One test, alone
//! in its program: it sets the environment.
use andalus_core::part::{self, Refusal};
use andalus_core::plan::{Plan, TweakChange};
use andalus_core::scratch::Scratch;
use andalus_core::tweaks::{self, Tweak};
use andalus_core::{apply, catalog, state};
use std::path::Path;

const IDS: [&str; 3] = ["A", "B", "C"];

fn tweak(id: &str, actions: serde_json::Value) -> Tweak {
    serde_json::from_value(serde_json::json!({"id": id, "name": id, "description": "", "category": "", "action": actions})).unwrap()
}

fn key(k: &str, v: &str) -> serde_json::Value {
    serde_json::json!({"type": "kconfig", "file": "partrc", "group": "Main", "key": k, "value": v})
}

/// What the Center does with a plan; returns the run.
fn go(all: &[Tweak], ids: &[&str], record: bool) -> String {
    let change = |id: &&str| TweakChange { id: id.to_string(), name: id.to_string(), root: false, risk: vec![], steps: vec![], actions: (0..all.iter().find(|t| t.id == **id).unwrap().actions.len()).collect() };
    let plan = Plan { tweaks: ids.iter().map(change).collect(), ..Default::default() };
    let w = apply::prepare(&plan, all, &catalog::Catalog::load().unwrap());
    assert!(w.job.ops.is_empty());
    apply::capture_before(&w.run, &w.user);
    for s in &w.user {
        apply::run_user_step(&w.run, s).unwrap();
    }
    apply::settle(&w.run);
    let mut r = serde_json::json!({"run": w.run, "plan": plan, "failures": 0, "parts": w.parts});
    if !record {
        r.as_object_mut().unwrap().remove("parts");
    }
    state::record_run("apply", &r).unwrap();
    w.run
}

fn back(run: &str, tweak: &str) {
    let u = part::plan_undo(run, tweak).unwrap_or_else(|e| panic!("{tweak}: {e:?}"));
    assert!(u.job.ops.is_empty());
    for e in &u.user {
        apply::undo_user(run, e).unwrap();
    }
    part::record_undo(run, tweak, &u.job.run, 0);
}

fn why(run: &str, tweak: &str) -> Refusal {
    part::plan_undo(run, tweak).err().unwrap_or_else(|| panic!("{tweak} was offered"))
}

#[test]
fn one_of_three() {
    let have = |t: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join(t).is_file());
    if !have("kwriteconfig6") || !have("kreadconfig6") {
        eprintln!("skipped: KDE's config tools are not here");
        return;
    }
    let s = Scratch::new("part-run");
    let home = s.join("home");
    std::fs::create_dir_all(home.join(".config")).unwrap();
    let rc = home.join(".config/partrc");
    let start = "[Main]\na=0\nb=0\nmine=yes\n";
    std::fs::write(&rc, start).unwrap();
    for v in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CONFIG_DIRS", "XDG_DATA_DIRS"] {
        std::env::remove_var(v);
    }
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").canonicalize().unwrap();
    for (k, v) in [("HOME", home.to_str().unwrap()), ("XDG_RUNTIME_DIR", s.to_str().unwrap()), ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"), ("LANG", "C.UTF-8"), ("ANDALUS_DATA", data.to_str().unwrap()), ("QT_QPA_PLATFORM", "offscreen")] {
        std::env::set_var(k, v);
    }
    assert!(tweaks::load().is_ok());
    let text = || std::fs::read_to_string(&rc).unwrap();
    let all = [tweak("A", serde_json::json!([key("a", "1"), key("a2", "1")])), tweak("B", serde_json::json!([key("b", "1"), key("b2", "1")])), tweak("C", serde_json::json!([key("c", "1")])), tweak("B2", serde_json::json!([key("b", "2")])), tweak("AB", serde_json::json!([key("a", "1"), key("ab", "1")]))];

    // the middle one of three goes back, the others stay, and it is not offered twice
    let run = go(&all, &IDS, true);
    assert!(text().contains("a=1") && text().contains("b=1") && text().contains("c=1"), "{}", text());
    andalus_core::now::undo_part(&run, "B").unwrap();
    assert!(matches!(andalus_core::now::undo_part(&run, "B"), Err(andalus_core::now::No::Kept(Refusal::Undone))));
    let t = text();
    assert!(t.contains("a=1") && t.contains("a2=1") && t.contains("c=1") && t.contains("mine=yes"), "{t}");
    assert!(t.contains("b=0") && !t.contains("b2"), "{t}");
    assert_eq!(why(&run, "B"), Refusal::Undone);
    assert!(!apply::undo_records().1.contains(&run), "the run itself is still in effect");

    // turned on again later: the undo of the first run leaves that alone
    let again = go(&all, &["B"], true);
    let u = apply::plan_undo(&run);
    assert_eq!(u.user.len(), 3, "{:?}", u.user);
    assert!(u.not_undone.is_empty());
    for e in &u.user {
        apply::undo_user(&run, e).unwrap();
    }
    apply::record_undo(&run, &u.job.run, 0);
    assert!(text().contains("a=0") && text().contains("b=1") && !text().contains("c="), "{}", text());
    back(&again, "B");
    assert_eq!(text().replace("\n\n", "\n"), start);

    // changed by hand since
    let run = go(&all, &IDS, true);
    std::fs::write(&rc, text().replace("a2=1", "a2=7")).unwrap();
    assert_eq!(why(&run, "A"), Refusal::Changed);
    assert!(part::plan_undo(&run, "C").is_ok());

    // a later run on the same key, until that one is undone
    let later = go(&all, &["B2"], true);
    assert!(matches!(why(&run, "B"), Refusal::Later(r) if r != run));
    let u = apply::plan_undo(&later);
    u.user.iter().for_each(|e| apply::undo_user(&later, e).unwrap());
    apply::record_undo(&later, &u.job.run, 0);
    assert!(part::plan_undo(&run, "B").is_ok());

    // two settings of one run that write the same key; a record of an older Andalus
    std::fs::write(&rc, start).unwrap();
    let run = go(&all, &["A", "AB", "C"], true);
    assert_eq!(why(&run, "A"), Refusal::Shared(Some("AB".into())));
    assert_eq!(why(&run, "AB"), Refusal::Shared(Some("A".into())));
    assert!(part::plan_undo(&run, "C").is_ok());
    std::fs::write(&rc, start).unwrap();
    let run = go(&all, &IDS, false);
    assert_eq!(why(&run, "B"), Refusal::Old);
}
