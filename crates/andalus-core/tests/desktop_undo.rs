//! The desktop tasks and their undo in a home of its own: every byte back, once and after repeated,
//! interrupted and broken-off runs; the person's later changes stay; a home set up by an older
//! Andalus gets what can be known. One test, alone in its program: it sets the environment. The
//! programs that would reach a session (systemctl, pkill, qdbus6, noctalia, …) are stand-ins.
use andalus_core::apply::{self, UserStep};
use andalus_core::scratch::Scratch;
use andalus_core::tweaks::Action;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const TASKS: &[&str] = &["dotfiles.sh", "noctalia.sh", "launcher-entries.sh", "mangohud-config.sh", "desktop-menu.sh"];
const PANELS: &str = "plasma-org.kde.plasma.desktop-appletsrc";
const LAYOUT: &str = "[ActionPlugins][0]\nRightButton;NoModifier=org.kde.contextmenu\n\n[Containments][1]\nItemGeometries-1600x900=\nlastScreen=0\nplugin=org.kde.plasma.folder\nwallpaperplugin=org.kde.image\n\n[Containments][2]\nformfactor=2\nlastScreen=0\nlocation=4\nplugin=org.kde.panel\n\n[Containments][2][Applets][3]\nplugin=org.kde.plasma.kickoff\n\n[Containments][2][Applets][3][Configuration][General]\nicon=/usr/share/icons/cachyos.svg\n\n[Containments][2][Applets][7]\nplugin=org.kde.plasma.systemtray\n\n[Containments][2][Applets][7][Applets][10]\nplugin=org.kde.plasma.clipboard\n\n[Containments][2][General]\nAppletOrder=3;7\n\n[ScreenMapping]\nscreenMapping=\n";

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// every file below the home but the copies we keep and the engine's own state
fn files(home: &Path) -> BTreeMap<String, String> {
    fn walk(d: &Path, home: &Path, m: &mut BTreeMap<String, String>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            let rel = p.strip_prefix(home).unwrap().display().to_string();
            if rel == "Backups" || rel == ".local/state/andalus" || rel == ".cache" {
                continue;
            }
            if p.is_symlink() {
                m.insert(rel, format!("-> {}", std::fs::read_link(&p).unwrap().display()));
            } else if p.is_dir() {
                walk(&p, home, m);
            } else {
                m.insert(rel, String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into_owned());
            }
        }
    }
    let mut m = BTreeMap::new();
    walk(home, home, &mut m);
    m
}

fn steps(tasks: &[&str]) -> Vec<UserStep> {
    tasks.iter().map(|t| UserStep { tweak: "andalus-desktop".into(), action: Action::Task { script: t.to_string() }, notify: vec![] }).collect()
}

fn run(name: &str, tasks: &[&str]) {
    let s = steps(tasks);
    apply::record_before(name, &s);
    apply::capture_before(name, &s);
    for x in &s {
        apply::run_user_step(name, x).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    apply::settle(name);
}

/// what it said
fn undo(name: &str) -> Vec<String> {
    let u = apply::plan_undo(name);
    for e in &u.user {
        apply::undo_user(name, e).unwrap_or_else(|er| panic!("undo {name} {} {}: {er}", e.kind, e.key));
    }
    apply::record_undo(name, "", 0);
    apply::notify_after_undo(&u.user)
}

fn same(home: &Path, before: &BTreeMap<String, String>, when: &str) {
    let now = files(home);
    let d: Vec<String> = before.keys().chain(now.keys()).filter(|k| before.get(*k) != now.get(*k)).map(|k| format!("{k}: {:?} -> {:?}", before.get(k), now.get(k))).collect();
    assert!(d.is_empty(), "{when}:\n{}", d.join("\n"));
}

#[test]
fn the_desktop_goes_back() {
    let have = |t: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join(t).is_file());
    if !have("kwriteconfig6") || !have("kreadconfig6") || !have("python3") {
        eprintln!("skipped: KDE's config tools or python3 are not here");
        return;
    }
    let s = Scratch::new("desktop-undo");
    let (home, bin) = (s.join("home"), s.join("bin"));
    for (t, code) in [("systemctl", 1), ("pkill", 1), ("qdbus6", 1), ("busctl", 1), ("gdbus", 1), ("dbus-send", 1), ("noctalia", 0), ("andalus-desktop", 1), ("xfconf-query", 1), ("kbuildsycoca6", 0), ("update-desktop-database", 0), ("thunar", 1), ("sleep", 0)] {
        put(&bin.join(t), &format!("#!/bin/sh\nexit {code}\n"));
        std::fs::set_permissions(bin.join(t), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").canonicalize().unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    for v in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_DIRS", "ANDALUS_FILES", "ANDALUS_TASK_FIRST"] {
        std::env::remove_var(v);
    }
    for (k, v) in [("PATH", path.as_str()), ("HOME", home.to_str().unwrap()), ("XDG_RUNTIME_DIR", s.to_str().unwrap()), ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"), ("XDG_CURRENT_DESKTOP", "KDE"), ("LANG", "C.UTF-8"), ("LC_ALL", "C.UTF-8"), ("ANDALUS_DATA", data.to_str().unwrap()), ("QT_QPA_PLATFORM", "offscreen")] {
        std::env::set_var(k, v);
    }
    let at = |p: &str| home.join(p);
    let text = |p: &str| std::fs::read_to_string(home.join(p)).unwrap_or_default();
    let rc = format!(".config/{PANELS}");
    put(&at(&rc), LAYOUT);
    put(&at(".config/plasmashellrc"), "[PlasmaViews][Panel 2]\nfloating=1\n");
    put(&at(".config/fish/config.fish"), "# mine\n");
    put(&at(".config/xfce4/xfconf/xfce-perchannel-xml/thunar.xml"), "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\n<channel name=\"thunar\" version=\"1.0\">\n  <property name=\"last-view\" type=\"string\" value=\"ThunarIconView\"/>\n</channel>\n");
    let before = files(&home);

    // 1. a new PC: the taskbar is always there, and all of it goes back
    run("r1", TASKS);
    let conf = text(".config/noctalia/config.toml");
    let bar = conf.split("[bar.main]").nth(1).unwrap().split("\n[").next().unwrap().to_string();
    assert!(bar.contains("\nauto_hide = false") && bar.contains("\nsmart_auto_hide = false") && bar.contains("\nreserve_space = true"), "{bar}");
    assert!(text(".config/andalus-desktop/settings.json").contains("\"visibility\": \"always\""));
    assert_eq!(andalus_core::shell::live("visibility").as_deref(), Some("always"));
    assert!(!text(&rc).contains("org.kde.panel") && text(&rc).contains("_wallpaper=false"));
    assert_ne!(text(".config/fish/config.fish"), "# mine\n");
    undo("r1");
    same(&home, &before, "after one run and its undo");

    // 2. again (nothing remembered from the first time), twice, the newer one undone first
    run("r2", TASKS);
    let set = files(&home);
    run("r3", TASKS);
    same(&home, &set, "applying again changes nothing");
    undo("r3");
    same(&home, &set, "an undo of a run that found everything done");
    undo("r2");
    same(&home, &before, "after two runs and both undos");

    // 3. the older one first: the desktop goes back with it, the newer one has nothing left to do
    run("r4", TASKS);
    run("r5", TASKS);
    undo("r4");
    undo("r5");
    same(&home, &before, "after two runs, the older undone first");

    // 4. broken off in the middle (power cut): applied again, then undone
    let st = steps(TASKS);
    apply::record_before("r6", &st);
    apply::capture_before("r6", &st);
    apply::run_user_step("r6", &st[0]).unwrap();
    // the second task starts and ends without its own end
    let rec = |a: &[&str]| assert!(std::process::Command::new("python3").arg("-I").arg(data.join("tasks/lib/record.py")).args(a).status().unwrap().success());
    let state = at(".local/state/andalus/undo/noctalia");
    let (state, c) = (state.to_str().unwrap().to_string(), at(".config/noctalia/config.toml").display().to_string());
    rec(&["start", &state, "1", &format!("live|{c}")]);
    put(Path::new(&c), "[bar]\norder = [\"half\"]\n");
    run("r7", TASKS);
    undo("r7");
    undo("r6");
    same(&home, &before, "after an apply that was cut off");

    // 5. what the person changed since stays, and it is said
    run("r8", TASKS);
    put(&at(".config/fish/config.fish"), "# mine again\n");
    put(&at(&rc), &text(&rc).replace("_run_command=false", "_run_command=true"));
    let said = undo("r8").join("\n");
    assert_eq!(text(".config/fish/config.fish"), "# mine again\n");
    assert!(text(&rc).contains("_run_command=true") && !text(&rc).contains("_wallpaper=false") && text(&rc).contains("org.kde.panel"), "{}", text(&rc));
    assert!(said.contains("config.fish") && said.contains("_run_command"), "{said}");
    put(&at(".config/fish/config.fish"), "# mine\n");
    put(&at(&rc), LAYOUT);

    // 6. a widget added meanwhile took a number of the old panel: the panel gets new ones
    run("r9", TASKS);
    put(&at(&rc), &format!("{}\n[Containments][1][Applets][3]\nplugin=org.kde.plasma.notes\n", text(&rc)));
    undo("r9");
    let t = text(&rc);
    assert!(t.contains("[Containments][1][Applets][3]\nplugin=org.kde.plasma.notes") && t.contains("plugin=org.kde.plasma.kickoff"), "{t}");
    assert!(!t.contains("[Containments][2][Applets][3]") && t.contains("AppletOrder=11;7"), "{t}");
    put(&at(&rc), LAYOUT);
    same(&home, &before, "the rest is as before");

    // 7. somebody who has the Andalus desktop: the taskbar stays as it is, byte for byte
    let ours = std::fs::read_to_string(data.join("../dotfiles/.config/noctalia/config.toml")).unwrap().replace("/home/akrab", home.to_str().unwrap());
    put(&at(".config/noctalia/config.toml"), &ours);
    run("r10", &["noctalia.sh"]);
    assert_eq!(text(".config/noctalia/config.toml"), ours);
    assert!(!at(".config/andalus-desktop/settings.json").exists());
    undo("r10");
    assert_eq!(text(".config/noctalia/config.toml"), ours);
    std::fs::remove_dir_all(at(".config/noctalia")).unwrap();

    // … another interface font (Look > Fonts) is no difference, and stays when the rest is put right
    let check = |t: &str| std::process::Command::new("bash").arg(data.join("tasks").join(t)).arg("--check").env("ANDALUS_DATA", &data).output().unwrap().status.code();
    let fira = ours.replace("font_family = \"Inter\"", "font_family = \"Fira Sans\"");
    assert_ne!(fira, ours);
    run("r13", &["noctalia.sh"]);
    put(&at(".config/noctalia/config.toml"), &fira);
    assert_eq!(check("noctalia.sh"), Some(0), "the chosen font is not a missing setting");
    put(&at(".config/noctalia/config.toml"), &fira.replace("[shell]\n", "[shell]\nlang = \"xx\"\n").replace("[theme]", "[theme_gone]"));
    assert_eq!(check("noctalia.sh"), Some(1));
    run("r14", &["noctalia.sh"]);
    assert_eq!(text(".config/noctalia/config.toml"), fira);
    undo("r14");
    undo("r13");
    // (there may be nothing left: it was all ours)
    let _ = std::fs::remove_dir_all(at(".config/noctalia"));

    // … and Noctalia of one's own, without Andalus: a new desktop, and the own config comes back
    put(&at(".config/noctalia/config.toml"), "[bar]\norder = [\"mine\"]\n");
    run("r12", &["noctalia.sh"]);
    assert_eq!(andalus_core::shell::live("visibility").as_deref(), Some("always"));
    undo("r12");
    assert_eq!(text(".config/noctalia/config.toml"), "[bar]\norder = [\"mine\"]\n");
    assert!(!at(".config/andalus-desktop").exists());
    std::fs::remove_dir_all(at(".config/noctalia")).unwrap();

    // 8. set up by an older Andalus, without records: the panel from the copy it kept
    run("r11", &["desktop-menu.sh"]);
    std::fs::remove_dir_all(at(".local/state/andalus/undo")).unwrap();
    let said = undo("r11").join("\n");
    assert!(text(&rc).contains("plugin=org.kde.plasma.kickoff"), "{}", text(&rc));
    assert!(said.contains("Backups"), "{said}");

    // 9. the browser is open when the window buttons are applied: told once, not "missing" for ever
    let pref = ".config/BraveSoftware/Brave-Browser/Default/Preferences";
    put(&at(pref), "{}");
    let open = |yes: bool| {
        let p = bin.join("pgrep");
        std::fs::write(&p, format!("#!/bin/sh\nexit {}\n", if yes { 0 } else { 1 })).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    open(true);
    assert_eq!(check("window-buttons.sh"), Some(1));
    run("r15", &["window-buttons.sh"]);
    assert_eq!((check("window-buttons.sh"), text(pref).as_str()), (Some(0), "{}"));
    open(false);
    assert_eq!(check("window-buttons.sh"), Some(1), "closed: now it can be done");
    run("r16", &["window-buttons.sh"]);
    assert_eq!(check("window-buttons.sh"), Some(0));
    assert!(text(pref).contains("\"custom_chrome_frame\":false"), "{}", text(pref));
}
