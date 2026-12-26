//! A brand-new account: none of the settings files the desktop tasks look at is there yet. Their
//! `--check` must say "something to do" or "cannot tell, because …", never just stop: a check that
//! stops leaves its task out of the plan, and the look half done.
use std::path::Path;
use std::process::{Command, Stdio};

#[test]
fn every_task_can_look_at_an_empty_home() {
    let s = andalus_core::scratch::Scratch::new("fresh-home");
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").canonicalize().unwrap();
    let mut bad = vec![];
    for e in std::fs::read_dir(data.join("tasks")).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "sh")) {
        let home = s.join(&format!("home-{}", e.file_name().to_string_lossy()));
        std::fs::create_dir_all(&home).unwrap();
        let mut c = Command::new("bash");
        for v in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CONFIG_DIRS", "WAYLAND_DISPLAY", "DISPLAY"] {
            c.env_remove(v);
        }
        let o = c.arg(e.path()).arg("--check").env("HOME", &home).env("XDG_RUNTIME_DIR", s.join("run")).env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent").env("ANDALUS_DATA", &data).env("ANDALUS_FILES", data.parent().unwrap()).stdin(Stdio::null()).output().unwrap();
        let said = String::from_utf8_lossy(&o.stderr);
        if !matches!(o.status.code(), Some(0 | 1)) && !said.contains("cannot tell") {
            bad.push(format!("{}: {} {said}", e.file_name().to_string_lossy(), o.status));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
