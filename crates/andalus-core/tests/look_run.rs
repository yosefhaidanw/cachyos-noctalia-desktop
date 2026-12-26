//! The look in a home of its own: light and dark is one choice, a part that is not installed gets
//! its stand-in, the check says what did not take effect, and Undo gives every byte back. One test,
//! alone in its program: it sets the environment.
use andalus_core::apply::{self, UserStep};
use andalus_core::scratch::Scratch;
use andalus_core::{look, tweaks};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn tool(p: &Path, text: &str) {
    put(p, text);
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// every file of the settings folders, with its bytes
fn files(home: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(d: &Path, home: &Path, m: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, home, m);
            } else {
                m.insert(p.strip_prefix(home).unwrap().display().to_string(), std::fs::read(&p).unwrap());
            }
        }
    }
    let mut m = BTreeMap::new();
    for d in [".config", ".local/state/noctalia"] {
        walk(&home.join(d), home, &mut m);
    }
    m
}

fn steps(id: &str) -> Vec<UserStep> {
    let t = tweaks::load().unwrap().into_iter().find(|t| t.id == id).unwrap_or_else(|| panic!("{id}"));
    // (packages are the root job's)
    t.actions.iter().filter(|a| !a.needs_root()).map(|a| UserStep { tweak: t.id.clone(), action: a.clone(), notify: vec![] }).collect()
}

fn run(name: &str, ids: &[&str]) -> (Vec<String>, Vec<String>) {
    let s: Vec<UserStep> = ids.iter().flat_map(|i| steps(i)).collect();
    apply::capture_before(name, &s);
    let errors = s.iter().filter_map(|s| apply::run_user_step(name, s).err()).collect();
    let said = apply::notify_after(name, &s, &[]);
    apply::settle(name);
    (errors, said)
}

fn undo(name: &str) {
    let u = apply::plan_undo(name);
    assert!(u.job.ops.is_empty());
    for e in &u.user {
        apply::undo_user(name, e).unwrap_or_else(|er| panic!("undo {} {}: {er}", e.kind, e.key));
    }
}

#[test]
fn light_dark_stand_ins_and_undo() {
    let have = |t: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join(t).is_file());
    if !have("kwriteconfig6") || !have("kreadconfig6") {
        eprintln!("skipped: KDE's config tools are not here");
        return;
    }
    let s = Scratch::new("look-run");
    let (home, bin) = (s.join("home"), s.join("bin"));
    // the data, with one part no PC has
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").canonicalize().unwrap();
    let data = s.join("data");
    std::fs::create_dir_all(data.join("appearance")).unwrap();
    std::os::unix::fs::symlink(repo.join("../dotfiles"), data.join("dotfiles")).unwrap();
    for e in std::fs::read_dir(&repo).unwrap().flatten().filter(|e| e.file_name() != "appearance") {
        std::os::unix::fs::symlink(e.path(), data.join(e.file_name())).unwrap();
    }
    for e in std::fs::read_dir(repo.join("appearance")).unwrap().flatten() {
        let to = data.join("appearance").join(e.file_name());
        match std::fs::read_to_string(e.path()) {
            Ok(t) if e.path().extension().is_some_and(|x| x == "toml") => put(&to, &t.replace("\"style:Darkly\"", "\"style:NotOnAnyPc\"")),
            _ => std::os::unix::fs::symlink(e.path(), to).unwrap(),
        }
    }
    // Noctalia that does not answer, and an Andalus Studio that only writes the style or one setting
    tool(&bin.join("noctalia"), "#!/bin/sh\nexit 1\n");
    tool(&bin.join("kde-material-you-colors"), "#!/bin/sh\nexit 0\n");
    tool(&bin.join("andalus-desktop"), "#!/bin/sh\nset -e\ncase \"$1 $2\" in\n'bar set') printf '# >>> andalus-desktop taskbar: %s (test)\\n[theme]\\nmode = \"dark\"\\n[bar]\\norder = [\"x\"]\\n' \"$3\" > \"$HOME/.config/noctalia/config.toml\" ;;\n'bar tune') printf '{\"taskbar\": {\"%s\": \"%s\"}}' \"${3%%=*}\" \"${3#*=}\" > \"$HOME/.config/andalus-desktop/settings.json\"; echo '# tuned' >> \"$HOME/.config/noctalia/config.toml\" ;;\n*) exit 2 ;;\nesac\n");
    put(&home.join(".config/noctalia/config.toml"), "# mine\n[theme]\nmode = \"dark\"   # night\n[bar]\norder = [\"main\"]\n");
    put(&home.join(".config/andalus-desktop/settings.json"), "{\"other\": 1,\n \"taskbar\": {\"position\": \"top\"}}");
    put(&home.join(".local/state/noctalia/settings.toml"), "[wallpaper]\nx = 1\n\n[theme]\nsource = \"wallpaper\"\nmode = \"dark\"\n");
    put(&home.join(".config/gtk-3.0/settings.ini"), "[Settings]\ngtk-theme-name=adw-gtk3-dark\n");
    put(&home.join(".config/kdeglobals"), "[General]\nColorScheme=BreezeDark\n\n[KDE]\nwidgetStyle=Oxygen\n");

    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    for v in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CONFIG_DIRS", "XDG_DATA_DIRS"] {
        std::env::remove_var(v);
    }
    for (k, v) in [("PATH", path.as_str()), ("HOME", home.to_str().unwrap()), ("XDG_RUNTIME_DIR", s.to_str().unwrap()), ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"), ("GSETTINGS_BACKEND", "keyfile"), ("ANDALUS_FAKE_DESKTOP", "kde"), ("XDG_CURRENT_DESKTOP", "KDE"), ("LANG", "C.UTF-8"), ("LC_ALL", "C.UTF-8"), ("ANDALUS_DATA", data.to_str().unwrap()), ("QT_QPA_PLATFORM", "offscreen")] {
        std::env::set_var(k, v);
    }
    let text = |p: &str| std::fs::read_to_string(home.join(p)).unwrap_or_default();
    let before = files(&home);

    // light: the GTK theme and Noctalia's mode, which would write the dark theme back
    let (errors, _) = run("t-light", &["look-gtk-adwaita"]);
    assert_eq!(errors, Vec::<String>::new());
    assert!(text(".local/state/noctalia/settings.toml").contains("mode = \"light\""), "{}", text(".local/state/noctalia/settings.toml"));
    assert!(text(".local/state/noctalia/settings.toml").contains("source = \"wallpaper\""), "the rest of the file stays");
    assert_eq!(andalus_core::shell::live("mode").as_deref(), Some("light"));

    // the taskbar: a style and where it sits
    let (errors, _) = run("t-bar", &["look-bar-islands", "look-bar-position-left"]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(andalus_core::shell::live("bar").as_deref(), Some("islands"));
    assert_eq!(andalus_core::shell::live("position").as_deref(), Some("left"));
    assert!(text(".config/noctalia/config.toml").contains("# tuned"));

    // Darkly "could not be built": Breeze takes its place, once, and both the step and the check say so
    let (errors, said) = run("t-part", &["look-style-darkly"]);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("NotOnAnyPc") && errors[0].contains("Breeze"), "{errors:?}");
    let kde = text(".config/kdeglobals");
    assert!(kde.contains("widgetStyle=Breeze") && !kde.contains("Darkly"), "{kde}");
    assert!(!text(".config/darklyrc").contains("MenuOpacity"), "nothing of the missing style is written");
    assert!(!said.iter().any(|s| s.contains("every part")), "{said:?}");
    let l = look::load().unwrap();
    let bad = l.unmet(&["look-style-darkly".into()], &tweaks::load().unwrap(), &Default::default());
    assert_eq!(bad.len(), 1);

    // a new account: its icons and colours are the distribution's, not in its own files. Undo takes our
    // lines out again (the global theme keeps counting), and the GTK files go back too
    put(&home.join("defaults/kdeglobals"), "[Icons]\nTheme=breeze-dark\n\n[General]\nfixed=Hack,10,-1,5,50,0,0,0,0,0\n");
    std::env::set_var("XDG_CONFIG_DIRS", home.join("defaults"));
    std::fs::create_dir_all(home.join(".themes/adw-gtk3-dark")).unwrap();
    put(&home.join(".config/gtk-3.0/gtk.css"), "/* mine */\n");
    let own = files(&home);
    let (errors, _) = run("t-new", &["look-icons-breeze", "look-gtk-adw-dark"]);
    assert_eq!(errors, Vec::<String>::new());
    assert!(text(".config/kdeglobals").contains("Theme=breeze\n"), "{}", text(".config/kdeglobals"));
    assert!(text(".config/gtk-3.0/gtk.css").contains("window-controls.css"));
    undo("t-new");
    let names = |m: &BTreeMap<String, Vec<u8>>| -> BTreeMap<String, String> { m.iter().filter(|(k, _)| !k.contains("glib-2.0")).map(|(k, v)| (k.clone(), String::from_utf8_lossy(v).into_owned())).collect() };
    assert_eq!(names(&files(&home)), names(&own), "what came from the system comes from it again");
    std::fs::remove_file(home.join(".config/gtk-3.0/gtk.css")).unwrap();
    std::env::remove_var("XDG_CONFIG_DIRS");

    // an app that writes a whole file again while the run goes on: the lost line is set once more
    let s1 = steps("look-gtk-adwaita");
    apply::capture_before("t-lost", &s1);
    s1.iter().for_each(|s| apply::run_user_step("t-lost", s).unwrap());
    put(&home.join(".config/gtk-3.0/settings.ini"), "[Settings]\ngtk-theme-name=adw-gtk3-dark\n");
    let said = apply::notify_after("t-lost", &s1, &[]);
    apply::settle("t-lost");
    assert!(text(".config/gtk-3.0/settings.ini").contains("gtk-theme-name=Adwaita"), "{}", text(".config/gtk-3.0/settings.ini"));
    assert!(said.iter().any(|s| s.contains("every part")), "{said:?}");

    // Ghostty is not installed: its options have nothing to do and nothing to complain about
    let (errors, _) = run("t-none", &["look-ghostty-noctalia"]);
    assert_eq!(errors, Vec::<String>::new());

    // three undos in one second are three records, and the next run is none of them
    let recs = apply::undo_records();
    for i in 0..3 {
        apply::record_undo(&format!("90000000{i}"), &format!("99999999{i}99"), 0);
    }
    let (undos, undone) = apply::undo_records();
    assert_eq!((undos.len(), undone.len()), (recs.0.len() + 3, recs.1.len() + 3));
    assert!(!undos.contains(&apply::new_run_id()));

    // settings of Andalus Studio that cannot be read are not replaced by empty ones
    let good = text(".config/andalus-desktop/settings.json");
    put(&home.join(".config/andalus-desktop/settings.json"), "{ \"other\": 1,");
    assert!(andalus_core::shell::set("position", Some("top")).is_err());
    assert_eq!(text(".config/andalus-desktop/settings.json"), "{ \"other\": 1,");
    put(&home.join(".config/andalus-desktop/settings.json"), &good);

    for r in ["t-none", "t-lost", "t-part", "t-bar", "t-light"] {
        undo(r);
    }
    let after = files(&home);
    let ours = |m: &BTreeMap<String, Vec<u8>>| -> BTreeMap<String, String> { m.iter().filter(|(k, _)| !k.contains("glib-2.0")).map(|(k, v)| (k.clone(), String::from_utf8_lossy(v).into_owned())).collect() };
    assert_eq!(ours(&after), ours(&before), "Undo gives every byte back");
}
