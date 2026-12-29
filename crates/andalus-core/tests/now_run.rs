//! Settings that work at once, in a home of their own: every one of them is carried out and taken
//! back, byte for byte; then what a person does with a switch: on, off, on again, three quick
//! presses, a change by somebody else in between, a step that fails. One test, alone in its
//! program: it sets the environment.
use andalus_core::catalog::Catalog;
use andalus_core::now::{self, No, Wait};
use andalus_core::part::Refusal;
use andalus_core::scratch::Scratch;
use andalus_core::system::{LocalPkg, System};
use andalus_core::tweaks::{self, Action, Tweak, TweakState};
use andalus_core::{apply, state};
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

/// A file without the headings that have nothing under them (Undo takes a line out again, and
/// leaves the heading that came with it) and the empty lines before those.
fn plain(t: &str) -> String {
    let lines: Vec<&str> = t.lines().collect();
    let mut out: Vec<&str> = vec![];
    for (i, l) in lines.iter().enumerate() {
        let next = lines[i + 1..].iter().find(|x| !x.trim().is_empty());
        let empty = l.starts_with('[') && l.ends_with(']') && next.is_none_or(|n| n.starts_with('['));
        if !empty {
            out.push(l);
        }
    }
    out.join("\n").trim_end().to_string()
}

/// Every file of the person, with its bytes (not what Andalus notes, copies and caches). A file with
/// nothing in it is as good as none.
fn files(home: &Path) -> BTreeMap<String, String> {
    fn walk(d: &Path, home: &Path, m: &mut BTreeMap<String, String>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            let name = p.strip_prefix(home).unwrap().display().to_string();
            // (the lists of what the launchers say, which every program that installs one makes anew)
            if [".local/share/applications/mimeinfo.cache", ".local/share/applications/intent.cache"].contains(&name.as_str()) {
                continue;
            }
            if [".local/state/andalus", ".local/share/flatpak", ".cache", "Backups"].contains(&name.as_str()) {
                continue;
            }
            if p.is_dir() {
                walk(&p, home, m);
            } else {
                let t = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).to_string();
                if !t.trim().is_empty() {
                    m.insert(name, t);
                }
            }
        }
    }
    let mut m = BTreeMap::new();
    walk(home, home, &mut m);
    m
}

fn same(home: &Path, before: &BTreeMap<String, String>, what: &str) {
    let now = files(home);
    let names: std::collections::BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    for n in names {
        let of = |m: &BTreeMap<String, String>| m.get(n).map(|t| if n.ends_with("noctalia/config.toml") { plain(t) } else { t.clone() });
        assert_eq!(of(before), of(&now), "{what}: {n} is not as before");
    }
}

/// As if everything the settings need were installed.
fn full(all: &[Tweak], cat: &Catalog) -> System {
    let mut names: Vec<String> = vec![];
    for t in all {
        names.extend(t.when_installed.iter().cloned());
        for a in &t.actions {
            if let Action::Packages { install, .. } = a {
                names.extend(install.iter().cloned());
            }
        }
        for a in t.requires_apps.iter().filter_map(|a| cat.app(a)) {
            names.extend(a.packages.pacman.iter().chain(&a.packages.aur).cloned());
        }
    }
    let packages = names.into_iter().map(|n| (n, LocalPkg { version: "1".into(), explicit: true, ..Default::default() })).collect();
    System { os_id: "cachyos".into(), os_name: "CachyOS".into(), desktop: "KDE".into(), packages, ..Default::default() }
}

#[test]
fn at_once_and_back() {
    let have = |t: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join(t).is_file());
    if !have("kwriteconfig6") || !have("kreadconfig6") || !have("python3") {
        eprintln!("skipped: KDE's config tools are not here");
        return;
    }
    let s = Scratch::new("now-run");
    let (home, bin) = (s.join("home"), s.join("bin"));
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").canonicalize().unwrap();
    // nothing here may reach a program of whoever runs the tests
    for t in ["noctalia", "kde-material-you-colors", "klassy-settings", "fc-cache", "qdbus6", "pgrep"] {
        tool(&bin.join(t), "#!/bin/sh\nexit 1\n");
    }
    tool(&bin.join("fc-list"), "#!/bin/sh\necho Any\n");
    tool(&bin.join("andalus-desktop"), "#!/bin/sh\nset -e\ncase \"$1 $2\" in\n'bar set') printf '# >>> andalus-desktop taskbar: %s (test)\\n[theme]\\nmode = \"dark\"\\n[bar]\\norder = [\"x\"]\\n' \"$3\" > \"$HOME/.config/noctalia/config.toml\" ;;\n'bar tune') printf '{\"taskbar\": {\"%s\": \"%s\"}}' \"${3%%=*}\" \"${3#*=}\" > \"$HOME/.config/andalus-desktop/settings.json\"; echo '# tuned' >> \"$HOME/.config/noctalia/config.toml\" ;;\n*) exit 2 ;;\nesac\n");
    put(&home.join(".config/noctalia/config.toml"), "# mine\n[theme]\nmode = \"dark\"   # night\n[bar]\norder = [\"main\"]\n");
    put(&home.join(".config/andalus-desktop/settings.json"), "{\"other\": 1,\n \"taskbar\": {\"position\": \"top\"}}");
    put(&home.join(".local/state/noctalia/settings.toml"), "[wallpaper]\nx = 1\n\n[theme]\nmode = \"dark\"\n");
    for v in ["3", "4"] {
        put(&home.join(format!(".config/gtk-{v}.0/settings.ini")), "[Settings]\ngtk-theme-name=Mine\ngtk-font-name=Sans 9\n");
        put(&home.join(format!(".config/gtk-{v}.0/window-controls.css")), "/* mine */\n");
    }
    put(&home.join(".config/kdeglobals"), "[General]\nColorScheme=Mine\nfont=Mine,13,-1,5,400,0,0,0,0,0,0,0,0,0,0,1\n\n[KDE]\nAnimationDurationFactor=0.7\nwidgetStyle=Oxygen\n");
    put(&home.join(".config/kwinrc"), "[Plugins]\nblurEnabled=false\n\n[TabBox]\nLayoutName=mine\n\n[Windows]\nmine=1\n");
    put(&home.join(".config/kcminputrc"), "[Mouse]\ncursorSize=36\ncursorTheme=Mine\n");
    put(&home.join(".config/ghostty/config"), "# mine\nfont-family = Mine\nbackground-opacity = 0.5\n");
    put(&home.join(".config/konsolerc"), "[Desktop Entry]\nDefaultProfile=Mine.profile\n");
    put(&home.join(".config/fastfetch/config.jsonc"), "{\"mine\": 1}\n");
    put(&home.join(".config/MangoHud/MangoHud.conf"), "mine\n");
    put(&home.join(".config/autostart/cachyos-hello.desktop"), "[Desktop Entry]\nName=Hello\nExec=cachyos-hello\n");
    put(&home.join(".config/autostart/kde-material-you-colors.desktop"), "[Desktop Entry]\nName=x\nExec=x\n");
    put(&home.join(".config/mimeapps.list"), "[Default Applications]\ninode/directory=mine.desktop\n");
    put(&home.join(".local/share/applications/mine.desktop"), "[Desktop Entry]\nType=Application\nName=Mine\nExec=/usr/bin/env\nMimeType=inode/directory;\n");

    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    for v in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CONFIG_DIRS", "XDG_DATA_DIRS"] {
        std::env::remove_var(v);
    }
    let bus = std::env::var("ANDALUS_NOW_BUS").ok().and_then(|_| std::env::var("DBUS_SESSION_BUS_ADDRESS").ok()).unwrap_or("unix:path=/nonexistent".into());
    for (k, v) in [("PATH", path.as_str()), ("HOME", home.to_str().unwrap()), ("XDG_CACHE_HOME", home.join(".cache").to_str().unwrap()), ("XDG_RUNTIME_DIR", s.to_str().unwrap()), ("DBUS_SESSION_BUS_ADDRESS", &bus), ("GSETTINGS_BACKEND", "keyfile"), ("ANDALUS_FAKE_DESKTOP", "kde"), ("XDG_CURRENT_DESKTOP", "KDE"), ("LANG", "C.UTF-8"), ("LC_ALL", "C.UTF-8"), ("ANDALUS_DATA", data.to_str().unwrap()), ("QT_QPA_PLATFORM", "offscreen")] {
        std::env::set_var(k, v);
    }
    let all = tweaks::load().unwrap();
    let cat = Catalog::load().unwrap();
    let sys = full(&all, &cat);
    // themes that are only looked for by name
    for t in &all {
        for p in t.parts.iter().filter(|p| tweaks::part_here(p) == Some(false)) {
            let (k, n) = p.split_once(':').unwrap();
            match k {
                "icons" => put(&home.join(format!(".local/share/icons/{n}/index.theme")), "[Icon Theme]\nName=x\n"),
                "cursor" => put(&home.join(format!(".local/share/icons/{n}/cursors/default")), "x"),
                "colors" => put(&home.join(format!(".local/share/color-schemes/{n}.colors")), "[General]\nName=x\n"),
                "plasma" => put(&home.join(format!(".local/share/plasma/desktoptheme/{n}/metadata.json")), "{}"),
                "gtk" => put(&home.join(format!(".local/share/themes/{n}/index.theme")), "x"),
                "bin" => tool(&bin.join(n), "#!/bin/sh\nexit 1\n"),
                _ => {}
            }
        }
        for a in &t.actions {
            if let Action::DefaultApp { desktop, mime } = a {
                put(&home.join(".local/share/applications").join(desktop), &format!("[Desktop Entry]\nType=Application\nName=x\nExec=/usr/bin/env\nMimeType={mime};\n"));
            }
        }
    }
    // (a GSettings key nobody set gets its value of now written down by Undo: it reads the same, but
    // there is a line for it. Here all of them have one from the start.)
    for a in all.iter().flat_map(|t| &t.actions) {
        let keys: Vec<(&str, &str)> = match a {
            Action::Gsettings { schema, key, .. } => vec![(schema, key)],
            Action::Font { .. } => ["font-name", "monospace-font-name"].map(|k| ("org.gnome.desktop.interface", k)).to_vec(),
            _ => vec![],
        };
        for (s, k) in keys {
            if let Some(v) = andalus_core::settings::gsettings_get(s, k) {
                andalus_core::settings::gsettings_set(s, k, &v).unwrap();
            }
        }
    }
    for t in ["klassy", "klassy-dark"] {
        put(&home.join(format!(".local/share/icons/{t}/index.theme")), "[Icon Theme]\nName=x\nInherits=Win11\nDirectories=apps/16,apps/32\n\n[apps/16]\nSize=16\nType=Fixed\n\n[apps/32]\nSize=32\nType=Fixed\n");
    }
    let before = files(&home);
    let one = |id: &str| all.iter().find(|t| t.id == id).unwrap_or_else(|| panic!("{id}"));
    let on = |id: &str, again: Option<&str>| now::turn_on(&[id.to_string()], &all, &cat, &sys, again);
    let off = |id: &str| now::turn_off(id, &all, &cat, &sys);
    let applied = |id: &str| one(id).state(&sys) == TweakState::Applied;
    let kget = |f: &str, g: &str, k: &str| andalus_core::settings::kread_opt(f, g, k);
    let records = || state::records("apply").len();

    // every one: on, then Undo; on, then off
    let (mut done, mut not) = (0, vec![]);
    let mut slowest = (std::time::Duration::ZERO, String::new());
    for t in all.iter().filter(|t| now::by_kind(t).is_none()) {
        if let Some(w) = now::waits(t, &cat, &sys) {
            assert!(matches!(w, Wait::Missing(_)), "{}: {w:?}", t.id);
            not.push(t.id.clone());
            continue;
        }
        let from = std::time::Instant::now();
        let r = match on(&t.id, None) {
            Ok(r) => r,
            Err(No::NotHere(why)) => {
                not.push(format!("{} ({why})", t.id));
                continue;
            }
            Err(e) => panic!("{}: {e:?}", t.id),
        };
        if from.elapsed() > slowest.0 {
            slowest = (from.elapsed(), t.id.clone());
        }
        let Some(r) = r else {
            not.push(format!("{} (on already)", t.id));
            continue;
        };
        assert!(!matches!(t.state(&sys), TweakState::Needed(_)), "{}: {:?}", t.id, t.state(&sys));
        assert!(now::undo(&r.run).unwrap_or_else(|e| panic!("{}: {e}", t.id)), "{}: nothing to undo", t.id);
        same(&home, &before, &format!("{} undone", t.id));
        if done % 6 == 0 {
            on(&t.id, None).unwrap().unwrap();
            off(&t.id).unwrap_or_else(|e| panic!("{} off: {e:?}", t.id));
            same(&home, &before, &format!("{} off", t.id));
        }
        done += 1;
    }
    eprintln!("{done} settings on and back; not tried here: {not:?}; slowest: {slowest:?}");
    assert!(done > 90, "{done}");

    // it is on already
    let a = on("less-motion", None).unwrap().unwrap();
    assert_eq!(on("less-motion", None), Ok(None));
    // off, and on again, is a new run
    assert_eq!(off("less-motion").unwrap().run, a.run);
    assert_eq!(kget("kdeglobals", "KDE", "AnimationDurationFactor").as_deref(), Some("0.7"));
    assert_ne!(on("less-motion", None).unwrap().unwrap().run, a.run);
    // changed by the person since: Undo and off leave it
    let last = now::run_of("less-motion").unwrap();
    assert!(last.alone);
    andalus_core::settings::kwrite("kdeglobals", "KDE", "AnimationDurationFactor", Some("0.5")).unwrap();
    assert_eq!(now::undo(&last.run), Ok(false));
    assert_eq!(off("less-motion"), Err(No::Kept(Refusal::Changed)));
    assert_eq!(kget("kdeglobals", "KDE", "AnimationDurationFactor").as_deref(), Some("0.5"));
    andalus_core::settings::kwrite("kdeglobals", "KDE", "AnimationDurationFactor", Some("0.7")).unwrap();
    same(&home, &before, "the person's own change taken back");

    // three quick presses: the last one counts, one record, one Undo to where it began
    let n = records();
    let a = on("look-cursor-size-24", None).unwrap().unwrap();
    let b = on("look-cursor-size-32", Some(&a.run)).unwrap().unwrap();
    let c = on("look-cursor-size-48", Some(&b.run)).unwrap().unwrap();
    assert!(a.run == b.run && b.run == c.run);
    assert_eq!((records(), apply::runs()[0].as_str()), (n + 1, a.run.as_str()));
    assert!(applied("look-cursor-size-48"));
    assert_eq!(now::run_of("look-cursor-size-48").unwrap(), now::Setter { run: a.run.clone(), alone: true });
    assert_eq!(now::run_of("look-cursor-size-24"), None, "the record has the last wish");
    assert!(now::undo(&a.run).unwrap());
    same(&home, &before, "three quick presses undone");
    // back to where the presses began: nothing is left to undo
    let a = on("look-switcher-grid", None).unwrap().unwrap();
    let b = on("look-switcher-cover", Some(&a.run)).unwrap().unwrap();
    assert_eq!(a.run, b.run);
    assert!(now::undo(&b.run).unwrap());
    let x = on("look-switcher-grid", None).unwrap().unwrap();
    let a = on("look-switcher-cover", None).unwrap().unwrap();
    assert_ne!(a.run, x.run);
    let b = on("look-switcher-grid", Some(&a.run)).unwrap().unwrap();
    assert_eq!(b.run, a.run);
    assert!(apply::undo_records().1.contains(&a.run), "no change, no line in the history");
    assert!(now::undo(&x.run).unwrap());
    same(&home, &before, "to and fro");
    // something else in between: a run of its own
    let a = on("look-switcher-grid", None).unwrap().unwrap();
    let m = on("sticky-keys", None).unwrap().unwrap();
    let b = on("look-switcher-cover", Some(&a.run)).unwrap().unwrap();
    assert_ne!(a.run, b.run);
    // (the older one is not what stands: it stays, and the newer goes back to it)
    assert_eq!(now::undo(&a.run), Ok(false));
    for r in [&b.run, &m.run] {
        assert!(now::undo(r).unwrap());
    }
    assert_eq!(kget("kwinrc", "TabBox", "LayoutName").as_deref(), Some("thumbnail_grid"));
    assert!(now::undo(&a.run).unwrap());
    same(&home, &before, "with something in between");

    // two at once are one run; one of them goes back alone, the other with the switch
    let ids = ["sticky-keys".to_string(), "slow-double-click".to_string()];
    let r = now::turn_on(&ids, &all, &cat, &sys, None).unwrap().unwrap();
    assert!(!now::run_of("sticky-keys").unwrap().alone);
    off("sticky-keys").unwrap();
    assert!(!applied("sticky-keys") && applied("slow-double-click"));
    assert_eq!(now::run_of("sticky-keys"), None);
    off("slow-double-click").unwrap();
    same(&home, &before, "both off, one by one");
    assert_eq!(now::undo(&r.run), Ok(false));

    // on, but not by Andalus: KDE's own value, and Undo brings the person's back
    andalus_core::settings::kwrite("kaccessrc", "Keyboard", "StickyKeys", Some("true")).unwrap();
    let mine = files(&home);
    let r = off("sticky-keys").unwrap();
    assert!(!applied("sticky-keys"));
    assert!(now::undo(&r.run).unwrap());
    same(&home, &mine, "the person's own switch");
    std::fs::remove_file(home.join(".config/kaccessrc")).unwrap();
    // of several values nobody knows how they were
    let four = one("kwin-effects");
    for a in &four.actions {
        if let Action::Kconfig { file, group, key, value } = a {
            andalus_core::settings::kwrite(file, &group.list()[0], key, Some(value)).unwrap();
        }
    }
    assert_eq!(off("kwin-effects"), Err(No::NotKnown));
    put(&home.join(".config/kwinrc"), &before[".config/kwinrc"]);
    same(&home, &before, "own values");

    // a step that fails: what was set before it goes back, and the history has no change in effect
    let ro = home.join(".config/gtk-4.0");
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    let root = std::fs::write(ro.join("probe"), "").is_ok();
    if !root {
        let e = on("look-buttons-windows", None).unwrap_err();
        assert!(matches!(&e, No::Failed { back: true, why } if !why.is_empty()), "{e:?}");
        same(&home, &before, "a step failed");
        assert_eq!(now::run_of("look-buttons-windows"), None);
    }
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
    let _ = std::fs::remove_file(ro.join("probe"));

    // what has to wait says so, and nothing is written
    let n = records();
    assert_eq!(on("shortcut-guard", None), Err(No::Waits("shortcut-guard".into(), Wait::Service)));
    let two = ["less-motion".to_string(), "bluetooth".to_string()];
    assert_eq!(now::turn_on(&two, &all, &cat, &sys, None), Err(No::Waits("bluetooth".into(), Wait::Root)));
    assert_eq!(off("bluetooth"), Err(No::Waits("bluetooth".into(), Wait::Root)));
    same(&home, &before, "nothing happened");
    assert_eq!(records(), n);

    // the colours follow the wallpaper: fixed ones stop the program that makes them, Undo starts it
    // again, and not where the person has it switched off
    let runs = home.join(".cache/daemon");
    tool(&bin.join("pgrep"), "#!/bin/sh\n[ -f \"$HOME/.cache/daemon\" ] && echo 1\n");
    tool(&bin.join("kde-material-you-colors"), "#!/bin/sh\nif [ \"$1\" = --stop ]; then rm -f \"$HOME/.cache/daemon\"; else : > \"$HOME/.cache/daemon\"; fi\n");
    andalus_core::settings::kwrite("kdeglobals", "General", "ColorScheme", Some("MaterialYouDark")).unwrap();
    let entry = home.join(".config/autostart/kde-material-you-colors.desktop");
    let there = || {
        for _ in 0..40 {
            if runs.exists() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    };
    put(&runs, "");
    let mine = files(&home);
    let r = on("look-colors-breeze-dark", None).unwrap().unwrap();
    assert!(!runs.exists(), "it would paint over the new colours");
    assert!(now::undo(&r.run).unwrap());
    assert!(there(), "the colours follow the wallpaper again");
    same(&home, &mine, "back to the wallpaper's colours");
    std::fs::remove_file(&runs).unwrap();
    put(&entry, "[Desktop Entry]\nName=x\nExec=x\nHidden=true\n");
    let r = on("look-colors-breeze-dark", None).unwrap().unwrap();
    assert!(now::undo(&r.run).unwrap());
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!runs.exists(), "switched off by the person");
}
