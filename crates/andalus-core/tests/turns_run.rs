//! Light and dark, to and fro, with the whole look of Andalus and its scripts, in a home of its own:
//! every turn is at once, one Undo puts back every file as it was, and ten turns leave nothing over.
//! KDE Material You Colors and Klassy are stand-ins that write what the real ones write. One test,
//! alone in its program: it sets the environment.
use andalus_core::catalog::Catalog;
use andalus_core::now::{self, Wait};
use andalus_core::scratch::Scratch;
use andalus_core::system::{LocalPkg, System};
use andalus_core::tweaks;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const DARK: [&str; 4] = ["look-colors-materialyou", "look-icons-andalus", "look-gtk-adw-dark", "look-konsole-andalus"];
const LIGHT: [&str; 4] = ["look-colors-materialyou-light", "look-icons-andalus-light", "look-gtk-adw-light", "look-konsole-andalus-light"];

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn tool(p: &Path, text: &str) {
    put(p, text);
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Every file and link of the home but Andalus' own notes; the copies in ~/Backups count.
fn files(home: &Path) -> BTreeMap<String, String> {
    fn walk(d: &Path, home: &Path, m: &mut BTreeMap<String, String>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            let name = p.strip_prefix(home).unwrap().display().to_string();
            if [".local/state/andalus", ".local/share/flatpak", ".cache"].contains(&name.as_str()) {
                continue;
            }
            if p.is_symlink() {
                m.insert(name, format!("link to {}", std::fs::read_link(&p).unwrap().display()));
            } else if p.is_dir() {
                walk(&p, home, m);
            } else {
                // (KDE's tool leaves a file it made without a line in it: as good as none)
                let t = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).to_string();
                if !t.trim().is_empty() {
                    m.insert(name, t);
                }
            }
        }
    }
    let mut m = BTreeMap::new();
    walk(home, home, &mut m);
    // (a copy made again has another time in its folder's name; two of them are still two)
    let mut out = BTreeMap::new();
    for (n, t) in m {
        let n = if n.starts_with("Backups/") { n.split('/').map(|p| p.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-')).collect::<Vec<_>>().join("/") } else { n };
        let mut to = n.clone();
        while out.contains_key(&to) {
            to.push_str(" and one more");
        }
        out.insert(to, t);
    }
    out
}

fn same(home: &Path, before: &BTreeMap<String, String>, what: &str) {
    let now = files(home);
    let names: std::collections::BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    let bad: Vec<String> = names.into_iter().filter(|n| before.get(*n) != now.get(*n)).map(|n| format!("{n}\n--- before\n{}\n--- now\n{}", before.get(n).map_or("(none)", |s| s), now.get(n).map_or("(none)", |s| s))).collect();
    assert!(bad.is_empty(), "{what}: not as before: {}", bad.join("\n\n"));
}

#[test]
fn ten_turns() {
    let have = |t: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join(t).is_file());
    if !have("kwriteconfig6") || !have("kreadconfig6") || !have("python3") {
        eprintln!("skipped: KDE's config tools are not here");
        return;
    }
    let s = Scratch::new("turns-run");
    let (home, bin) = (s.join("home"), s.join("bin"));
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data").canonicalize().unwrap();
    for t in ["noctalia", "fc-cache", "qdbus6", "andalus-desktop"] {
        tool(&bin.join(t), "#!/bin/sh\nexit 1\n");
    }
    // the program that keeps the wallpaper's colours: "runs" while its file is there
    tool(&bin.join("pgrep"), "#!/bin/sh\n[ -f \"$HOME/.cache/daemon\" ] && echo 1\n");
    tool(&bin.join("pkill"), "#!/bin/sh\nrm -f \"$HOME/.cache/daemon\"\n");
    tool(&bin.join("kde-material-you-colors"), "#!/bin/sh\nmkdir -p \"$HOME/.cache\"\nif [ \"$1\" = --stop ]; then rm -f \"$HOME/.cache/daemon\"; exit; fi\nd=\"$HOME/.local/share/color-schemes\"; mkdir -p \"$d\"\nfor s in Dark Light; do printf '[General]\\nColorScheme=MaterialYou%s\\nName=MaterialYou%s\\n' $s $s > \"$d/MaterialYou$s.colors\"; done\n: > \"$HOME/.cache/daemon\"\n");
    // Klassy makes both icon themes anew, whichever is asked for: seen here by a count
    tool(&bin.join("klassy-settings"), "#!/bin/sh\necho x >> \"$HOME/.cache/klassy-made\"\nfor t in klassy:Win11 klassy-dark:Win11-dark; do\nd=\"$HOME/.local/share/icons/${t%%:*}\"; rm -rf \"$d\"; mkdir -p \"$d/apps/16\"\nprintf '[Icon Theme]\\nName=%s\\nInherits=%s\\nDirectories=apps/16\\n\\n[apps/16]\\nSize=16\\nType=Fixed\\n' ${t%%:*} ${t#*:} > \"$d/index.theme\"\necho made > \"$d/apps/16/x.svg\"\ndone\n");
    std::fs::create_dir_all(home.join(".cache")).unwrap();
    // what a person has
    put(&home.join(".config/gtk-3.0/gtk.css"), "/* mine */\n@import 'colors.css';\n");
    put(&home.join(".config/gtk-3.0/settings.ini"), "[Settings]\ngtk-theme-name=Mine\ngtk-font-name=Sans 9\n");
    put(&home.join(".config/gtk-4.0/settings.ini"), "[Settings]\ngtk-theme-name=Mine\n");
    put(&home.join(".config/kdeglobals"), "[General]\nColorScheme=Mine\n\n[Icons]\nTheme=Mine\n");
    put(&home.join(".config/konsolerc"), "[Desktop Entry]\nDefaultProfile=Mine.profile\n");
    for t in ["Win11", "Win11-dark"] {
        put(&home.join(format!(".local/share/icons/{t}/index.theme")), "[Icon Theme]\nName=x\n");
    }
    for t in ["adw-gtk3", "adw-gtk3-dark"] {
        put(&home.join(format!(".local/share/themes/{t}/index.theme")), "x");
    }

    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    for v in ["WAYLAND_DISPLAY", "DISPLAY", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CONFIG_DIRS", "XDG_DATA_DIRS"] {
        std::env::remove_var(v);
    }
    // (there is a session as far as the scripts ask)
    tool(&bin.join("systemctl"), "#!/bin/sh\nexit 0\n");
    for (k, v) in [("PATH", path.as_str()), ("HOME", home.to_str().unwrap()), ("XDG_CACHE_HOME", home.join(".cache").to_str().unwrap()), ("XDG_RUNTIME_DIR", s.to_str().unwrap()), ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent"), ("GSETTINGS_BACKEND", "keyfile"), ("ANDALUS_FAKE_DESKTOP", "kde"), ("XDG_CURRENT_DESKTOP", "KDE"), ("LANG", "C.UTF-8"), ("LC_ALL", "C.UTF-8"), ("ANDALUS_DATA", data.to_str().unwrap()), ("ANDALUS_NO_ROOT", "1"), ("QT_QPA_PLATFORM", "offscreen")] {
        std::env::set_var(k, v);
    }
    for (sc, k) in [("org.gnome.desktop.interface", "gtk-theme"), ("org.gnome.desktop.interface", "color-scheme"), ("org.gnome.desktop.interface", "icon-theme")] {
        if let Some(v) = andalus_core::settings::gsettings_get(sc, k) {
            andalus_core::settings::gsettings_set(sc, k, &v).unwrap();
        }
    }
    let all = tweaks::load().unwrap();
    let cat = Catalog::load().unwrap();
    let mut names: Vec<String> = ["adw-gtk-theme", "konsole", "ttf-jetbrains-mono-nerd"].map(String::from).to_vec();
    for a in ["klassy", "icons-win11", "material-you"].iter().filter_map(|a| cat.app(a)) {
        names.extend(a.packages.pacman.iter().chain(&a.packages.aur).cloned());
    }
    let packages = names.into_iter().map(|n| (n, LocalPkg { version: "1".into(), explicit: true, ..Default::default() })).collect();
    let sys = System { os_id: "cachyos".into(), os_name: "CachyOS".into(), desktop: "KDE".into(), packages, ..Default::default() };
    let waits = |ids: &[&str]| -> Vec<Wait> { ids.iter().filter_map(|id| now::waits(all.iter().find(|t| t.id == *id).unwrap(), &cat, &sys)).collect() };
    let turn = |ids: &[&str], again: Option<&str>| {
        let v: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
        now::turn_on(&v, &all, &cat, &sys, again).unwrap_or_else(|e| panic!("{e:?}"))
    };
    let made = || std::fs::read_to_string(home.join(".cache/klassy-made")).unwrap_or_default().lines().count();

    // the first time: Klassy makes its icons and the program its colours. That is for the review
    let mine = files(&home);
    assert_eq!(waits(&DARK), [Wait::Script, Wait::Script]);
    let plan = andalus_core::plan::build(&andalus_core::profile::Profile { name: "x".into(), tweaks: DARK.map(String::from).to_vec(), ..Default::default() }, &cat, &all, &sys).unwrap();
    let w = andalus_core::apply::prepare(&plan, &all, &cat);
    assert!(w.job.ops.is_empty() && w.aur.is_empty(), "nothing is installed here");
    let first = now::change("the review", &w.user, |_| Ok(())).unwrap();
    assert!(waits(&LIGHT).is_empty(), "{:?}", waits(&LIGHT));

    // ten turns, each a run of its own; at every one the files are noted
    let klassy = made();
    let mut seen = vec![files(&home)];
    let mut runs = vec![];
    for i in 0..10 {
        let ids = if i % 2 == 0 { LIGHT } else { DARK };
        assert!(waits(&ids).is_empty(), "turn {i}: {:?}", waits(&ids));
        let from = std::time::Instant::now();
        runs.push(turn(&ids, None).unwrap_or_else(|| panic!("turn {i}: nothing to do")).run);
        eprintln!("turn {i}: {:?}", from.elapsed());
        seen.push(files(&home));
        // one press back and once more there: at every point, not only at the end
        assert!(now::undo(&runs[i]).unwrap());
        same(&home, &seen[i], &format!("turn {i} undone"));
        runs[i] = turn(&ids, None).unwrap().run;
        same(&home, &seen[i + 1], &format!("turn {i} once more"));
    }
    assert_eq!(made(), klassy, "Klassy's icons are not made again");
    // (the second time the same side comes, everything is as the first time)
    same(&home, &seen[2], "ten turns are as two");
    assert_eq!(seen[1], seen[9]);
    // the program was closed: turning starts it, at once
    std::fs::remove_file(home.join(".cache/daemon")).unwrap();
    assert!(waits(&LIGHT).is_empty());
    let r = turn(&LIGHT, None).unwrap();
    assert!((0..40).any(|_| home.join(".cache/daemon").exists() || { std::thread::sleep(std::time::Duration::from_millis(50)); false }));
    assert!(now::undo(&r.run).unwrap());
    same(&home, &seen[10], "with the program started");
    // all of them back, the newest first, and the first one, too: the person's own files
    for (i, r) in runs.iter().enumerate().rev() {
        assert!(now::undo(r).unwrap());
        same(&home, &seen[i], &format!("back to before turn {i}"));
    }
    assert!(now::undo(&first).unwrap());
    same(&home, &mine, "as if nothing had been");
}
