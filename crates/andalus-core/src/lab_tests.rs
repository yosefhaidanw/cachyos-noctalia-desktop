use super::*;
use crate::scratch::Scratch;

fn put(p: &Path, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A process: number, name, arguments, variables, what it has loaded.
fn process(proc: &Path, pid: u32, comm: &str, args: &[&str], env: &[&str], maps: &[&str]) {
    let d = proc.join(pid.to_string());
    let nul = |l: &[&str]| l.iter().map(|a| format!("{a}\0")).collect::<String>();
    put(&d.join("comm"), format!("{comm}\n"));
    put(&d.join("cmdline"), nul(args));
    put(&d.join("environ"), nul(env));
    put(&d.join("maps"), maps.iter().map(|m| format!("7f00-7f01 r--p 00000000 00:1f 12 {m}\n")).collect::<String>());
    let zeros = "0 ".repeat(18);
    put(&d.join("stat"), format!("{pid} (a ) name) S {zeros}{pid} 0 0"));
}

/// A game as Steam starts one, with everything around it.
fn game(h: &Path, id: u32, first: u32, loaded: &[&str]) -> (PathBuf, PathBuf) {
    let (proc, proton, compat) = (h.join("proc"), h.join("Proton 10/proton"), h.join(format!("compatdata/{id}")));
    put(&proton, "");
    std::fs::create_dir_all(compat.join("pfx")).unwrap();
    let (data, app) = (format!("STEAM_COMPAT_DATA_PATH={}", compat.display()), format!("SteamAppId={id}"));
    let (p, exe) = (proton.to_str().unwrap(), "/games/My Game/game.exe");
    process(&proc, first, "reaper", &["reaper", "SteamLaunch", "--", "/rt/Proton EasyAntiCheat Runtime", "--", p, "waitforexitandrun", exe], &[&data, &app, "LD_PRELOAD=/overlay.so", "PROTON_LOG=1", "GAME=a=b"], &[]);
    // (inside the container: another place for the same Proton)
    process(&proc, first + 1, "python3", &["python3", "/run/host/proton", "waitforexitandrun", exe], &[&data, &app, "INSIDE=1"], &[]);
    process(&proc, first + 2, "wineserver", &["/x/wineserver"], &[&data], &[]);
    process(&proc, first + 3, "game.exe", &["Z:\\games\\My Game\\game.exe"], &[&data], loaded);
    (proc, compat)
}

#[test]
fn a_running_game_is_found_with_what_it_needs() {
    let h = Scratch::new("lab-run");
    let (proc, compat) = game(&h, 42, 100, &["/games/My Game/engine.dll"]);
    process(&proc, 7, "bash", &["bash"], &["HOME=/x"], &[]);
    let l = sessions_in(&proc);
    assert_eq!(l.len(), 1);
    let s = &l[0];
    assert_eq!((s.id, &s.compat, s.guard, s.open), (42, &compat, None, false));
    assert_eq!(s.exe.as_deref(), Some(Path::new("/games/My Game/game.exe")));
    let c = command(s, Path::new("/tools/Cheat Engine/cheatengine-x86_64.exe"), Some(Path::new("/my tables/a b.CT")));
    let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(args, ["run", "/tools/Cheat Engine/cheatengine-x86_64.exe", "Z:\\my tables\\a b.CT"]);
    let env: Vec<_> = c.get_envs().filter_map(|(k, v)| Some((k.to_str()?, v?.to_str()?))).collect();
    assert!(env.contains(&("GAME", "a=b")) && !env.iter().any(|(k, _)| ["LD_PRELOAD", "PROTON_LOG", "INSIDE"].contains(k)));
}

#[test]
fn an_anti_cheat_is_seen_only_when_it_runs() {
    for (file, who) in [("/g/EasyAntiCheat/easyanticheat_x64.so", Some("Easy Anti-Cheat")), ("/g/BattlEye/BEClient_x64.so", Some("BattlEye")), ("/g/EasyAntiCheat/other.dll", None), ("/g/beclouds.dll", None)] {
        let h = Scratch::new("lab-guard");
        let (proc, _) = game(&h, 42, 100, &[file]);
        assert_eq!(sessions_in(&proc)[0].guard, who, "{file}");
    }
    let h = Scratch::new("lab-guard-exe");
    let (proc, compat) = game(&h, 42, 100, &[]);
    process(&proc, 110, "start_protected", &["Z:\\g\\start_protected_game.exe"], &[&format!("STEAM_COMPAT_DATA_PATH={}", compat.display())], &[]);
    assert_eq!(sessions_in(&proc)[0].guard, Some("Easy Anti-Cheat"));
}

#[test]
fn two_games_and_what_is_left_of_one() {
    let h = Scratch::new("lab-two");
    let (proc, _) = game(&h, 42, 100, &["/t/cheatengine-x86_64.exe"]);
    game(&h, 43, 200, &[]);
    let l = sessions_in(&proc);
    assert_eq!(l.iter().map(|s| (s.id, s.open)).collect::<Vec<_>>(), [(42, true), (43, false)]);
    // the server is gone: the game is over
    std::fs::remove_dir_all(proc.join("202")).unwrap();
    assert_eq!(sessions_in(&proc).len(), 1);
    // only the program beside the game is left
    for p in ["100", "101"] {
        std::fs::remove_dir_all(proc.join(p)).unwrap();
    }
    let p = h.join("Proton 10/proton");
    process(&proc, 120, "python3", &["python3", p.to_str().unwrap(), "run", "/t/cheatengine-x86_64.exe"], &[&format!("STEAM_COMPAT_DATA_PATH={}", h.join("compatdata/42").display())], &[]);
    assert!(sessions_in(&proc).is_empty());
}

fn place(h: &Path) -> Place {
    let (folder, compat) = (h.join("game"), h.join("compat"));
    std::fs::create_dir_all(compat.join("pfx/drive_c/users/steamuser")).unwrap();
    put(&folder.join("cfg/a.ini"), "one");
    put(&folder.join("cfg/deep/b.ini"), "two");
    Place { id: 42, name: "My Game".into(), folder: Some(folder.canonicalize().unwrap()), compat: compat.canonicalize().unwrap() }
}

#[test]
fn a_copy_goes_back_and_nothing_is_lost() {
    let h = Scratch::new("lab-copy");
    let (g, root) = (place(&h), h.join("lab"));
    let cfg = g.folder.clone().unwrap().join("cfg");
    std::os::unix::fs::symlink("/etc", cfg.join("link")).unwrap();
    let c = keep_in(&root, &g, &cfg, false).unwrap();
    assert!(!c.dir.join("data/link").exists(), "a link is not followed");
    std::fs::write(cfg.join("a.ini"), "changed").unwrap();
    std::fs::write(cfg.join("new.ini"), "later").unwrap();
    std::fs::remove_dir_all(cfg.join("deep")).unwrap();
    let kept = copies_in(&root, &g);
    assert_eq!(kept, std::slice::from_ref(&c));
    put_back_in(&root, &g, &kept[0]).unwrap();
    let read = |p: &str| std::fs::read_to_string(cfg.join(p)).unwrap();
    assert_eq!((read("a.ini"), read("deep/b.ini"), read("new.ini")), ("one".into(), "two".into(), "later".into()));
    // what was there before is a copy too
    let all = copies_in(&root, &g);
    let b = all.iter().find(|c| c.before).unwrap();
    assert_eq!((all.len(), std::fs::read_to_string(b.dir.join("data/a.ini")).unwrap()), (2, "changed".into()));
    // a single file
    let one = keep_in(&root, &g, &cfg.join("a.ini"), false).unwrap();
    std::fs::remove_file(cfg.join("a.ini")).unwrap();
    put_back_in(&root, &g, &one).unwrap();
    assert_eq!(read("a.ini"), "one");
}

#[test]
fn only_the_games_own_files() {
    let h = Scratch::new("lab-out");
    let (g, root) = (place(&h), h.join("lab"));
    put(&h.join("private/key"), "x");
    assert_eq!(keep_in(&root, &g, &h.join("private"), false), Err(CopyFail::Outside));
    let folder = g.folder.clone().unwrap();
    std::os::unix::fs::symlink(h.join("private"), folder.join("way")).unwrap();
    assert_eq!(keep_in(&root, &g, &folder.join("way"), false), Err(CopyFail::Outside));
    let c = keep_in(&root, &g, &folder.join("cfg/a.ini"), false).unwrap();
    for to in [h.join("private/key"), folder.join("../private/key"), folder.join("way/key"), PathBuf::from("a.ini")] {
        assert_eq!(put_back_in(&root, &g, &Copy { from: to.clone(), ..c.clone() }), Err(CopyFail::Outside), "{}", to.display());
    }
    assert_eq!(std::fs::read_to_string(h.join("private/key")).unwrap(), "x");
    // an interrupted copy is not offered
    std::fs::remove_file(c.dir.join("copy.toml")).unwrap();
    assert!(copies_in(&root, &g).is_empty());
}

#[test]
fn a_table_with_a_script_is_told_apart() {
    let h = Scratch::new("lab-table");
    put(&h.join("a.CT"), "<CheatTable><CheatEntries/></CheatTable>");
    put(&h.join("b.CT"), "<CheatTable><LuaScript>os.execute()</LuaScript></CheatTable>");
    put(&h.join("c.CT"), "<AssemblerScript>[ENABLE]</AssemblerScript>");
    assert_eq!(["a.CT", "b.CT", "c.CT", "none.CT"].map(|n| has_script(&h.join(n))), [false, true, true, true]);
}

#[test]
fn what_is_no_installer_is_not_run() {
    let h = Scratch::new("lab-setup");
    put(&h.join("page.exe"), "<html>");
    assert!(unpack(&h.join("page.exe")).is_err());
    let c = sandbox(Path::new("/a b/setup.exe"), Path::new("/w"));
    let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert!(args.contains(&"--unshare-all".to_string()) && !args.iter().any(|a| a == "--share-net" || a.starts_with("/home")));
    put(&h.join("in/Cheat Engine/cheatengine-x86_64.exe"), "MZ");
    assert!(engine_in(&h.join("in")).is_some() && engine_in(&h.join("in/Cheat Engine")).is_some() && engine_in(&h).is_none());
}

/// By hand: `cargo test -p andalus-core real_pc -- --ignored --nocapture` (only reads).
#[test]
#[ignore]
fn real_pc() {
    for s in sessions() {
        println!("{} proton {} guard {:?} open {} variables {}", s.id, s.proton.display(), s.guard, s.open, s.env.len());
    }
    let l = places(&crate::data::home());
    println!("{} games, {} with a folder, {} with saves", l.len(), l.iter().filter(|p| p.folder.is_some()).count(), l.iter().filter(|p| p.saves().is_some()).count());
}

/// By hand, with a file to try: ANDALUS_LAB_SETUP=<setup.exe>.
#[test]
#[ignore]
fn real_unpack() {
    if let Some(p) = std::env::var_os("ANDALUS_LAB_SETUP") {
        println!("{:?}", unpack(Path::new(&p)));
    }
}
