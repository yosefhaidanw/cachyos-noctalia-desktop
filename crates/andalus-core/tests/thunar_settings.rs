//! The Andalus desktop runs thunar-explorer.sh (the look) and then dotfiles.sh in one run: the
//! second must keep what the first set, and the person's own settings, in a home with a space.
use andalus_core::scratch::Scratch;
use std::path::Path;
use std::process::Command;

#[test]
fn the_app_configs_keep_thunars_look() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").canonicalize().unwrap();
    let s = Scratch::new("thunar-settings");
    let (home, bin) = (s.join("my home"), s.join("bin"));
    let xml = home.join(".config/xfce4/xfconf/xfce-perchannel-xml/thunar.xml");
    std::fs::create_dir_all(xml.parent().unwrap()).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(&xml, "<channel name=\"thunar\" version=\"1.0\"><property name=\"misc-mine\" type=\"int\" value=\"3\"/></channel>").unwrap();
    // never the real ones: pkill would close the Thunar windows of whoever runs the tests
    for t in ["pkill", "thunar", "xfconf-query"] {
        std::fs::write(bin.join(t), "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(bin.join(t), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    let task = |name: &str, args: &[&str]| {
        let mut c = Command::new("bash");
        c.arg(repo.join("tasks").join(name)).args(args);
        c.env("HOME", &home).env("XDG_RUNTIME_DIR", s.join("run")).env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent");
        c.env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()));
        for v in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "WAYLAND_DISPLAY", "DISPLAY"] {
            c.env_remove(v);
        }
        let o = c.output().unwrap();
        (o.status.code(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    assert_eq!(task("thunar-explorer.sh", &[]).0, Some(0));
    assert_eq!(task("dotfiles.sh", &[]).0, Some(0));
    assert_eq!(task("thunar-explorer.sh", &["--check"]), (Some(0), "thunar-explorer: up to date\n".into()));
    assert_eq!(task("dotfiles.sh", &["--check"]).0, Some(0));
    assert!(std::fs::read_to_string(&xml).unwrap().contains("misc-mine"), "the person's own setting stays");
}
