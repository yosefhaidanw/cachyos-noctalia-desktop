//! The keys that switch the language, in a home of their own with a made-up shortcut service: what
//! goes together is one run, and Undo takes back only what was ours. One test, alone in its program:
//! it sets the environment.
//!
//! `ANDALUS_LANGKEYS_DO="on alt"` (only in a private KDE session) does one thing with the real
//! service instead and says what came of it: `on|off alt|win`, `digits 0|1`, `add <code>`, `undo <run>`, `show`.
use andalus_core::keyboard::{change_to, undo, Keyboard, Layout};
use andalus_core::langkeys::{self, Pair};
use andalus_core::scratch::Scratch;

fn change(f: impl FnOnce(&mut Keyboard)) -> Result<Option<String>, String> {
    let was = Keyboard::read();
    let mut now = was.clone();
    f(&mut now);
    change_to(&now, &was)
}

fn act(what: &str) {
    let w: Vec<&str> = what.split_whitespace().collect();
    let pair = |n: &str| if n == "alt" { Pair::AltShift } else { Pair::WinSpace };
    let r = match w[..] {
        ["show"] => Ok(None),
        [on @ ("on" | "off"), p] => change(|k| k.set_switch(pair(p).option(), on == "on")),
        ["digits", v] => change(|k| {
            let i = k.layouts.iter().position(|l| l.code == "ara").unwrap();
            let v = k.layouts[i].with_digits(v == "1").unwrap();
            assert!(k.set_variant(i, v));
        }),
        ["add", c] => change(|k| {
            assert!(k.add(Layout::new(c, "")));
            Pair::ALL.into_iter().for_each(|p| k.set_switch(p.option(), true));
        }),
        ["undo", run] => undo(run).map(|b| Some(format!("undone {b}"))),
        _ => panic!("{what}"),
    };
    let k = Keyboard::read();
    let list: Vec<String> = k.layouts.iter().map(|l| format!("{}({})", l.code, l.variant)).collect();
    println!("RESULT {r:?} | {} | shortcut {:?} | options {:?} | service {}", list.join(","), k.shortcuts, k.options, k.service);
}

#[test]
fn what_goes_together_is_one_run_and_undo_leaves_the_rest() {
    if let Ok(what) = std::env::var("ANDALUS_LANGKEYS_DO") {
        return act(&what);
    }
    if !andalus_core::system::have("kwriteconfig6") {
        return;
    }
    let home = Scratch::new("langkeys");
    std::env::set_var("HOME", &*home);
    for (k, d) in [("XDG_CONFIG_HOME", ".config"), ("XDG_DATA_HOME", ".local/share"), ("XDG_CACHE_HOME", ".cache"), ("XDG_RUNTIME_DIR", "run"), ("XDG_STATE_HOME", "state"), ("XDG_CONFIG_DIRS", "etc")] {
        std::env::set_var(k, home.join(d));
    }
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "disabled:");
    let rc = home.join(".config/kxkbrc");
    std::fs::create_dir_all(rc.parent().unwrap()).unwrap();
    let before = "[Layout]\nLayoutList=us\nUse=true\n";
    std::fs::write(&rc, before).unwrap();
    let service = home.join("service.json");
    std::env::set_var("ANDALUS_LANGKEYS_FAKE", &service);
    let own = 0x1800_004b_i64;
    let have = |v: &[i64], taken: &str| std::fs::write(&service, format!("{{\"keys\":{v:?},\"taken\":{taken}}}")).unwrap();
    let keys = || serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&service).unwrap()).unwrap()["keys"].to_string();

    // what something else has is not taken, and the language of the same run goes back with it
    have(&[own], "{\"268435488\":\"Search\"}");
    assert_eq!((langkeys::taken(Pair::WinSpace).as_deref(), langkeys::taken(Pair::AltShift)), (Some("Search"), None));
    let no = change(|k| {
        assert!(k.add(Layout::new("fr", "")));
        Pair::ALL.into_iter().for_each(|p| k.set_switch(p.option(), true));
    });
    assert!(no.unwrap_err().contains("Search"));
    assert_eq!((keys(), std::fs::read_to_string(&rc).unwrap()), ("[402653259]".into(), before.into()));

    // off, and Undo (chosen in KDE's settings, Shift first)
    // (a journal of its own: this pair was never ours)
    std::env::set_var("XDG_STATE_HOME", home.join("state2"));
    have(&[own, 0x0300_0023], "{}");
    let run = change(|k| k.set_switch(Pair::AltShift.option(), false)).unwrap().unwrap();
    assert_eq!(keys(), "[402653259]");
    assert!(undo(&run).unwrap());
    assert_eq!(langkeys::read().unwrap(), [Pair::AltShift]);

    std::env::set_var("XDG_STATE_HOME", home.join("state"));
    have(&[own], "{}");

    // a language with its keys: one run, one Undo
    let run = change(|k| {
        assert!(k.service && k.add(Layout::new("ara", "")));
        k.set_switch(Pair::AltShift.option(), true);
        k.set_switch(Pair::WinSpace.option(), true);
    });
    let run = run.unwrap().unwrap();
    assert_eq!(langkeys::read().unwrap(), Pair::ALL);
    assert_eq!(keys(), "[402653259,150994976,268435488]", "KDE's own key stays the first");
    assert_eq!(Keyboard::read().layouts.len(), 2);
    assert!(change(|_| {}).unwrap().is_none());
    assert!(undo(&run).unwrap());
    assert_eq!((keys(), std::fs::read_to_string(&rc).unwrap()), ("[402653259]".into(), before.into()));
    assert!(!undo(&run).unwrap(), "undone already");

    // someone gave the shortcut another key since, and took one of ours away
    let run = change(|k| Pair::ALL.into_iter().for_each(|p| k.set_switch(p.option(), true))).unwrap().unwrap();
    have(&[0x1000_0020, 777], "{}");
    assert!(undo(&run).unwrap());
    assert_eq!(keys(), "[777]");
}
