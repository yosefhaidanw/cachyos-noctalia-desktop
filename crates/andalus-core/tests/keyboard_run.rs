//! The Keyboard page's changes in a home of their own: each is a run, Undo gives every byte back,
//! and the colour of the keys goes the same way on a made-up machine. One test, alone in its
//! program: it sets the environment.
//!
//! `ANDALUS_KEYBOARD_LIVE=1` (under a private KWin only) keeps the session bus, waits after each
//! change and so shows what KWin makes of it.
use andalus_core::keyboard::{change, undo, Family, Keyboard, Layout, Share};
use andalus_core::keylight;
use andalus_core::scratch::Scratch;
use std::path::Path;

fn put(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn every_change_is_a_run_that_can_be_undone() {
    if !andalus_core::system::have("kwriteconfig6") {
        return;
    }
    let live = std::env::var_os("ANDALUS_KEYBOARD_LIVE").is_some();
    let home = Scratch::new("keyboard");
    let cfg = if live { std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).expect("a config folder of its own") } else { home.join(".config") };
    if !live {
        std::env::set_var("HOME", &*home);
        for (k, d) in [("XDG_CONFIG_HOME", ".config"), ("XDG_DATA_HOME", ".local/share"), ("XDG_CACHE_HOME", ".cache"), ("XDG_RUNTIME_DIR", "run")] {
            std::env::set_var(k, home.join(d));
        }
        // no session: nothing here may speak to the desktop of whoever runs the tests
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "disabled:");
        std::env::set_var("XDG_CONFIG_DIRS", home.join("etc"));
    }
    std::env::set_var("XDG_STATE_HOME", home.join("state"));
    let sys = home.join("pc");
    std::env::set_var("ANDALUS_LIVE_ROOT", &sys);
    let wait = || if live { std::thread::sleep(std::time::Duration::from_millis(900)) };

    let before = "[Layout]\nDisplayNames=,Ar\nLayoutList=us,ara\nOptions=terminate:ctrl_alt_bksp\nResetOldOptions=true\nUse=true\nVariantList=,\n\n[Other]\nmine=1\n";
    let (rc, input) = (cfg.join("kxkbrc"), cfg.join("kcminputrc"));
    put(&rc, before);
    let _ = std::fs::remove_file(&input);
    if live {
        andalus_core::settings::notify("keyboard").unwrap();
        wait();
    }

    let say = |what: &str| if live { println!("## {what}") };
    let set = |what: &str, f: &dyn Fn(&mut Keyboard)| {
        say(what);
        let was = Keyboard::read();
        let mut now = was.clone();
        f(&mut now);
        let run = change(&now.steps(&was)).unwrap();
        wait();
        assert_eq!(Keyboard::read(), now);
        run
    };
    let runs = [
        set("add fr", &|k| assert!(k.add(Layout::new("fr", "")))),
        set("ara first", &|k| assert!(k.earlier(1))),
        set("caps = esc", &|k| k.choose(Family::Caps, "caps:escape")),
        set("alt-win", &|k| k.choose(Family::AltWin, "altwin:swap_alt_win")),
        set("per app", &|k| k.share = Share::App),
        set("repeat", &|k| (k.delay, k.rate) = (250, 40.0)),
    ];
    assert_eq!(Keyboard::read().options, ["terminate:ctrl_alt_bksp", "caps:escape", "altwin:swap_alt_win"]);
    assert!(input.exists());
    for r in runs.iter().rev() {
        say("undo");
        assert!(undo(r).unwrap());
        wait();
    }
    assert_eq!(std::fs::read_to_string(&rc).unwrap(), before, "every byte of the person's file is back");
    assert_eq!(std::fs::read_to_string(&input).unwrap_or_default(), "", "nothing is left in a file that was not there");
    assert!(!undo(&runs[0]).unwrap(), "undone already");
    // Undo leaves what was chosen since
    let a = set("caps = ctrl", &|k| k.choose(Family::Caps, "ctrl:nocaps"));
    let b = set("caps off", &|k| k.choose(Family::Caps, "caps:none"));
    assert!(!undo(&a).unwrap());
    assert_eq!(Keyboard::read().chosen(Family::Caps), "caps:none");
    assert!(undo(&b).unwrap());

    // the colour of the keys
    let led = sys.join("sys/devices/platform/x/leds/x::kbd_backlight");
    for (f, t) in [("brightness", "1\n"), ("max_brightness", "3\n"), ("multi_index", "red green blue\n"), ("multi_intensity", "9 8 7\n")] {
        put(&led.join(f), t);
    }
    std::fs::create_dir_all(sys.join("sys/class/leds")).unwrap();
    std::os::unix::fs::symlink("../../devices/platform/x/leds/x::kbd_backlight", sys.join("sys/class/leds/x::kbd_backlight")).unwrap();
    // (a kernel's file keeps nothing of what was in it before; an ordinary one keeps its tail)
    let now = || keylight::find(&sys)[0].colour.unwrap();
    keylight::restore().unwrap();
    assert_eq!(now(), [9, 8, 7], "nothing chosen, nothing written");
    put(&cfg.join("kdeglobals"), "[General]\nDeviceLedsAccentColored=true\n");
    let r = keylight::choose([200, 100, 0]).unwrap();
    assert_eq!((now(), keylight::chosen(), keylight::kde_owns()), ([200, 100, 0], Some([200, 100, 0]), false));
    put(&led.join("multi_intensity"), "0 0 0\n");
    keylight::restore().unwrap();
    assert_eq!(now(), [200, 100, 0], "back after a restart");
    let r2 = keylight::choose([1, 2, 3]).unwrap();
    assert!(undo(&r2).unwrap());
    assert_eq!(now(), [200, 100, 0]);
    // KDE is the owner: nothing of ours is written
    let k = keylight::give_to_kde().unwrap();
    put(&led.join("multi_intensity"), "5 5 5\n");
    keylight::restore().unwrap();
    assert_eq!(now(), [5, 5, 5]);
    assert!(undo(&k).unwrap());
    assert_eq!(now(), [200, 100, 0], "ours again");
    assert!(undo(&r).unwrap());
    assert!(keylight::kde_owns(), "KDE has the keys back");
    keylight::set_brightness(1.0).unwrap();
    assert_eq!(keylight::find(&sys)[0].brightness, 3);
}
