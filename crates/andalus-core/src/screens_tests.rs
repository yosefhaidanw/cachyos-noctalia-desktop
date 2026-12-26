use super::*;

fn sample(n: &str) -> Layout {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/samples/screens/");
    parse_doctor(&std::fs::read_to_string(format!("{p}{n}.json")).unwrap(), &BTreeMap::new()).unwrap()
}

const ALL: [&str; 8] = ["one", "one-plain", "laptop", "twins", "three", "four", "handheld", "mirror"];

fn by<'a>(l: &'a Layout, name: &str) -> &'a Screen {
    l.screens.iter().find(|s| s.name == name).unwrap()
}

/// The setup in effect after it was applied to made-up screens.
fn after(l: &Layout, s: &Setup) -> Setup {
    let mut l = l.clone();
    pretend(&mut l, s);
    l.setup()
}

fn fine(s: &Setup, what: &str) {
    let r: Vec<[i32; 4]> = s.placed().map(Want::rect).collect();
    assert!(!r.is_empty(), "{what}: nothing is on");
    for (i, a) in r.iter().enumerate() {
        assert!(r[i + 1..].iter().all(|b| !overlap(a, b)), "{what}: {r:?}");
        assert!(r.len() == 1 || r.iter().enumerate().any(|(n, b)| n != i && touch(a, b)), "{what}: {r:?}");
    }
    assert_eq!((r.iter().map(|r| r[0]).min(), r.iter().map(|r| r[1]).min()), (Some(0), Some(0)), "{what}");
    assert_eq!(s.screens.iter().filter(|s| s.on && s.place == 1).count(), 1, "{what}: one main screen");
}

#[test]
fn every_sample_reads_and_saves_the_same() {
    for n in ALL {
        let l = sample(n);
        let s = l.setup();
        assert_eq!(Setup::parse(&s.json()).unwrap(), s, "{n}");
        // what is there now fits what is there now
        assert_eq!(s.fit(&l), s, "{n}");
        assert!(after(&l, &s).same(&s), "{n}");
        assert!(!s.json().contains("serial"));
        let mut k: Vec<&String> = l.screens.iter().map(|s| &s.key).collect();
        k.dedup();
        assert_eq!(k.len(), l.screens.len());
    }
    let t = sample("twins");
    assert!(t.screens.iter().all(|s| s.twin && s.title().contains(&s.name)));
    assert_eq!(by(&sample("mirror"), "HDMI-A-1").mirrors.as_deref(), Some(by(&sample("mirror"), "eDP-1").key.as_str()));
}

#[test]
fn no_preset_leaves_a_screen_out_of_reach() {
    for n in ALL {
        let l = sample(n);
        let mut all = presets(&l);
        assert_eq!(all.len() > 1, l.screens.len() > 1, "{n}");
        all.push(Preset::Game);
        for p in all {
            let s = preset(&l, &p);
            fine(&s, &format!("{n} {p:?}"));
            doctor_args(&l, &s).unwrap();
            ctl_args(&l, &s).unwrap();
            assert!(after(&l, &s).same(&s), "{n} {p:?}");
            // and back again
            let back = l.setup().fit(&l);
            assert!(back.same(&l.setup()));
        }
    }
}

#[test]
fn presets_do_what_they_say() {
    let l = sample("laptop");
    let (panel, dell) = (by(&l, "eDP-1").key.clone(), by(&l, "HDMI-A-1").key.clone());
    let r = preset(&l, &Preset::Right);
    assert_eq!((r.get(&dell).unwrap().x, r.get(&panel).unwrap().x), (0, 2560));
    let r = preset(&l, &Preset::Left);
    assert_eq!((r.get(&panel).unwrap().x, r.get(&dell).unwrap().x), (0, 1440));
    let m = preset(&l, &Preset::Mirror);
    assert_eq!(m.get(&panel).unwrap().mirrors.as_ref(), Some(&dell));
    let o = preset(&l, &Preset::Only(panel.clone()));
    assert!(o.get(&panel).unwrap().on && !o.get(&dell).unwrap().on && o.main().unwrap().key == panel);
    // the television, which is off now: its own size, its best speed, a scale for the sofa
    let l = sample("three");
    let t = preset(&l, &Preset::Tv);
    let tv = t.main().unwrap();
    assert_eq!((tv.w, tv.h, tv.hz, tv.scale), (3840, 2160, 119.88, 1.5));
    assert_eq!(t.screens.iter().filter(|s| s.on).count(), 1);
    // for games: the fastest one becomes the main one
    let l = sample("four");
    let g = preset(&l, &Preset::Game);
    let m = g.main().unwrap();
    assert_eq!((m.name.as_str(), m.hz, m.vrr), ("DELL S2721DGF", 143.972, Some(Vrr::Automatic)));
    assert_eq!(g.screens.iter().filter(|s| s.on).count(), 4);
    // of two that are as fast, the main one stays it
    assert_eq!(game_screen(&sample("twins")).unwrap().name, "DP-1");
    assert_eq!(presets(&sample("one")), []);
}

#[test]
fn neighbours_move_along() {
    let l = sample("four");
    let mut s = l.setup();
    let k = by(&l, "DP-1").key.clone();
    s.change(&k, |w| w.scale = 2.0);
    let x = |s: &Setup, n: &str| s.get(&by(&l, n).key).unwrap().x;
    assert_eq!((x(&s, "DP-2"), x(&s, "DP-3"), x(&s, "HDMI-A-1")), (1920, 4480, 6400));
    s.change(&k, |w| w.turn = Turn::Left);
    assert_eq!(x(&s, "DP-2"), 1080);
    fine(&s, "turned");
    // another speed moves nothing
    let was = s.clone();
    s.change(&by(&l, "DP-2").key, |w| w.hz = 59.951);
    assert!(s.screens.iter().zip(&was.screens).all(|(a, b)| (a.x, a.y) == (b.x, b.y)));
    s.set_main(&by(&l, "DP-3").key);
    assert_eq!(s.main().unwrap().key, by(&l, "DP-3").key);
}

#[test]
fn off_and_on_again() {
    let l = sample("three");
    let mut s = l.setup();
    let k = by(&l, "HDMI-A-1").key.clone();
    s.change(&k, |w| w.on = true);
    fine(&s, "the television comes on");
    assert_eq!((s.get(&k).unwrap().x, s.main().unwrap().key.as_str()), (3640, by(&l, "DP-1").key.as_str()));
    s.change(&k, |w| w.on = false);
    assert!(s.same(&l.setup()));
    // the main one goes off: another one is it; back on, all is as it was
    let m = by(&l, "DP-1").key.clone();
    s.change(&m, |w| w.on = false);
    fine(&s, "without the main one");
    s.change(&m, |w| w.on = true);
    s.stand_as(&l.setup());
    assert!(s.same(&l.setup()));
}

#[test]
fn a_screen_that_is_gone_is_left_out_and_one_stays_on() {
    let l = sample("four");
    let s = l.setup();
    for gone in ["DP-1", "DP-2", "DP-3", "HDMI-A-1"] {
        let mut less = l.clone();
        less.screens.retain(|x| x.name != gone);
        let f = s.fit(&less);
        assert_eq!(f.screens.len(), 3);
        fine(&f, gone);
        doctor_args(&less, &f).unwrap();
    }
    // the only one that was on is unplugged
    let l = sample("laptop");
    let s = preset(&l, &Preset::Only(by(&l, "HDMI-A-1").key.clone()));
    let mut less = l.clone();
    pretend(&mut less, &s);
    less.screens.retain(|x| x.name == "eDP-1");
    let f = s.fit(&less);
    fine(&f, "only the panel is left");
    assert!(doctor_args(&less, &f).unwrap().contains(&"output.eDP-1.enable".to_string()));
    // a mirror of something that is gone stands for itself
    let l = sample("mirror");
    let s = l.setup();
    let mut less = l.clone();
    less.screens.retain(|x| x.name == "HDMI-A-1");
    less.screens[0].mirrors = None;
    fine(&s.fit(&less), "the mirror alone");
    // a new one stays as it is
    let l = sample("twins");
    let mut old = l.setup();
    old.screens.truncate(1);
    fine(&old.fit(&l), "one more than was saved");
}

#[test]
fn one_command_for_everything_and_only_what_the_screens_offer() {
    let l = sample("laptop");
    let s = preset(&l, &Preset::Only(by(&l, "eDP-1").key.clone()));
    let a = doctor_args(&l, &s).unwrap();
    assert_eq!(
        a,
        ["output.eDP-1.enable", "output.eDP-1.mode.1", "output.eDP-1.scale.2", "output.eDP-1.rotation.none", "output.eDP-1.position.0,0", "output.eDP-1.mirror.none", "output.eDP-1.vrrpolicy.automatic", "output.eDP-1.hdr.disable", "output.eDP-1.wcg.disable", "output.HDMI-A-1.disable", "output.eDP-1.priority.1"]
    );
    let c = ctl_args(&l, &s).unwrap();
    assert_eq!(c[0], ["eDP-1", "set-mode", "1"]);
    assert_eq!(c.last().unwrap(), &["HDMI-A-1", "set-enabled", "false"], "off comes last");
    // a mode nobody reported, no screen at all, one that is not there
    let mut bad = l.setup();
    bad.screens[0].hz = 500.0;
    assert!(doctor_args(&l, &bad).is_err());
    let mut none = l.setup();
    none.screens.iter_mut().for_each(|s| s.on = false);
    assert!(doctor_args(&l, &none).is_err() && ctl_args(&l, &none).is_err());
    assert!(doctor_args(&sample("one"), &l.setup()).is_err());
    // the nearest speed instead of one that is no longer there
    let f = bad.fit(&l);
    assert!(doctor_args(&l, &f).is_ok());
    assert_eq!([scale(1.0), scale(1.25), scale(4.0 / 3.0), scale(100.0)], ["1", "1.25", "1.333333", "100"]);
}

#[test]
fn checks_in_facts() {
    let f = |n: &str| check(&sample(n));
    let one = f("one");
    assert!(matches!(&one[0], Finding::Slow { now, best, .. } if *now == 59.951 && *best == 143.972), "{one:?}");
    assert!(matches!(&one[1], Finding::VrrOff { .. }) && one.len() == 2);
    assert_eq!(f("one-plain"), []);
    assert_eq!(f("handheld").iter().filter(|x| x.matters()).count(), 0, "{:?}", f("handheld"));
    assert!(f("laptop").contains(&Finding::MixedScales) && f("laptop").len() == 1, "{:?}", f("laptop"));
    assert!(f("twins").contains(&Finding::Twins));
    assert!(f("three").iter().any(|x| matches!(x, Finding::HdrOn { .. })));
    assert!(f("four").iter().any(|x| matches!(x, Finding::WrongPort { .. })));
}

#[test]
fn a_scale_for_the_eyes() {
    let s = |n: &str, c: &str| by(&sample(n), c).good_scale();
    assert_eq!(s("one", "DP-1"), Some(1.0));
    assert_eq!(s("laptop", "HDMI-A-1"), Some(1.5));
    assert_eq!(s("laptop", "eDP-1"), Some(2.0));
    assert_eq!(s("handheld", "eDP-1"), Some(1.0));
    let mut x = by(&sample("one"), "DP-1").clone();
    x.mm = None;
    assert_eq!(x.good_scale(), None, "it does not say how large it is");
    assert!([(0, 0), (-1, -1), (160, 90), (16, 9)].into_iter().all(|m| real_size(m).is_none()));
}

#[test]
fn what_the_screen_says_about_itself() {
    let mut b = vec![0u8; 128];
    b[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
    // "DEL", product, serial number
    b[8..16].copy_from_slice(&[0x10, 0xac, 0x34, 0x12, 1, 2, 3, 4]);
    (b[21], b[22]) = (60, 34);
    b[54..56].copy_from_slice(&[1, 1]);
    (b[66], b[67], b[68]) = (0x55, 0x50, 0x21);
    b[72..77].copy_from_slice(&[0, 0, 0, 0xfc, 0]);
    b[77..90].copy_from_slice(b"DELL S2721DG\n");
    let e = parse_edid(&b).unwrap();
    assert_eq!((e.maker.as_str(), model_name(&e).as_str(), e.mm), ("DEL", "DELL S2721DG", Some((0x255, 0x150))));
    let mut other = b.clone();
    other[12] = 9;
    assert_ne!(parse_edid(&other).unwrap().id, e.id, "another serial number is another screen");
    assert_eq!(parse_edid(&b[..100]), None);
    assert_eq!(parse_edid(&[0; 128]), None);
}

#[test]
fn an_answer_nobody_expects_is_no_crash() {
    let p = |t: &str| parse_doctor(t, &BTreeMap::new());
    assert!(p("").is_err() && p("{}").is_err() && p("[]").is_err());
    assert_eq!(p(r#"{"outputs":[]}"#).unwrap().screens.len(), 0);
    let l = p(r#"{"outputs":[{"id":1,"name":"DP-1","connected":true,"enabled":true,"modes":[],"currentModeId":""},{"id":2,"name":"DP-2","connected":false}]}"#).unwrap();
    assert!(l.screens.len() == 1 && !l.screens[0].on && l.main().is_none());
    assert!(check(&l).is_empty() && presets(&l).is_empty() && doctor_args(&l, &preset(&l, &Preset::Game)).is_err());
    assert!(p(r#"{"outputs":[{"id":1,"name":"DP-1.x;y","connected":true,"modes":[]}]}"#).is_err());
    assert!(Setup::parse(r#"{"v":2,"screens":[]}"#).is_err());
}

#[test]
fn two_cards_with_the_same_connector() {
    let m = r#""modes":[{"id":"5","size":{"width":1920,"height":1080},"refreshRate":60}],"currentModeId":"5","connected":true,"enabled":true"#;
    let l = parse_doctor(&format!(r#"{{"outputs":[{{"id":1,"name":"DP-1","pos":{{"x":0,"y":0}},{m}}},{{"id":2,"name":"DP-1","pos":{{"x":1920,"y":0}},{m}}}]}}"#), &BTreeMap::new()).unwrap();
    assert_ne!(l.screens[0].key, l.screens[1].key);
    let a = doctor_args(&l, &preset(&l, &Preset::Only(l.screens[1].key.clone()))).unwrap();
    assert!(a.contains(&"output.1.disable".to_string()) && a.contains(&"output.2.mode.5".to_string()), "{a:?}");
}

#[test]
fn the_other_tool_reads_the_same() {
    let t = r#"[{"name":"DP-1","enabled":true,"scale":1.25,"position":{"x":0,"y":0},"rotation":"90","priority":1,"replicaOf":0,"vrrPolicy":"always","hdr":true,"capabilities":["vrr","hdr","disable"],
      "modes":[{"id":"7","resolution":{"width":2560,"height":1440},"refreshRate":59.95,"current":false,"preferred":true},{"id":"8","resolution":{"width":2560,"height":1440},"refreshRate":143.97,"current":true,"preferred":false}]},
      {"name":"DP-2","enabled":true,"scale":1,"position":{"x":0,"y":0},"rotation":"normal","priority":2,"replicaOf":1,"vrrPolicy":"automatic","hdr":false,"capabilities":[],
      "modes":[{"id":"9","resolution":{"width":1920,"height":1080},"refreshRate":60,"current":true,"preferred":true}]}]"#;
    let l = parse_ctl(t, &BTreeMap::new()).unwrap();
    let (a, b) = (by(&l, "DP-1"), by(&l, "DP-2"));
    assert_eq!((a.now().unwrap().hz, a.turn, a.vrr, a.hdr, a.wcg, a.can_disable), (143.97, Turn::Left, Some(Vrr::Always), Some(true), None, true));
    assert_eq!((b.vrr, b.hdr, b.can_disable, b.mirrors.as_deref()), (None, None, false, Some("DP-1")));
}

/// On the screens of a private KWin only (`kwin_wayland --virtual --output-count 2` with a bus, HOME
/// and runtime dir of its own): every kind of change, with both tools, and back.
#[test]
#[ignore = "changes the screens of the session it runs in"]
fn on_a_private_kwin() {
    assert_eq!(std::env::var("ANDALUS_TEST_PRIVATE_KWIN").as_deref(), Ok("yes"), "not in a private KWin");
    for tool in ["kscreen-doctor", "kscreenctl"] {
        std::env::set_var("ANDALUS_SCREENS_TOOL", tool);
        let start = read().unwrap();
        let first = start.setup();
        let (a, b) = (start.screens[0].key.clone(), start.screens[1].key.clone());
        type Change = Box<dyn Fn(&mut Setup)>;
        let all: Vec<(&str, Change)> = vec![
            ("scale 1.25", { let a = a.clone(); Box::new(move |s| s.change(&a, |w| w.scale = 1.25)) }),
            ("scale 1.75 on the other", { let b = b.clone(); Box::new(move |s| s.change(&b, |w| w.scale = 1.75)) }),
            ("turned", { let a = a.clone(); Box::new(move |s| s.change(&a, |w| w.turn = Turn::Left)) }),
            ("both turned and scaled", { let (a, b) = (a.clone(), b.clone()); Box::new(move |s| { s.change(&a, |w| (w.turn, w.scale) = (Turn::Right, 1.5)); s.change(&b, |w| w.turn = Turn::Inverted) }) }),
            ("one off", { let a = a.clone(); Box::new(move |s| s.change(&a, |w| w.on = false)) }),
            ("the other off", { let b = b.clone(); Box::new(move |s| s.change(&b, |w| w.on = false)) }),
            ("the other main", { let (a, b) = (a.clone(), b.clone()); let m = start.main().unwrap().key.clone(); Box::new(move |s| s.set_main(if m == a { &b } else { &a })) }),
        ];
        let mut bad = vec![];
        for (what, f) in all {
            let l = read().unwrap();
            let mut s = first.clone();
            f(&mut s);
            let s = s.fit(&l);
            let r = apply(&l, &s);
            let got = read().unwrap();
            if r.is_err() {
                bad.push(format!("{what}: {r:?}\n  want {}\n  got  {}", s.json(), got.setup().json()));
            }
            if let Err(e) = apply(&got, &first.fit(&got)) {
                bad.push(format!("back from {what}: {e}"));
            }
            assert!(read().unwrap().setup().same(&first), "{tool}: back from {what}");
        }
        for p in presets(&start) {
            let l = read().unwrap();
            apply(&l, &preset(&l, &p)).unwrap_or_else(|e| bad.push(format!("{p:?}: {e}")));
        }
        let l = read().unwrap();
        apply(&l, &first).unwrap();
        // another speed, where there is one
        if let Some(s) = l.screens.iter().find(|s| s.now().is_some_and(|m| s.speeds(m.w, m.h).len() > 1)) {
            let v = s.speeds(s.now().unwrap().w, s.now().unwrap().h);
            for hz in v {
                let l = read().unwrap();
                let mut to = l.setup();
                to.change(&s.key, |w| w.hz = hz);
                apply(&l, &to).unwrap_or_else(|e| bad.push(format!("{hz} Hz: {e}")));
            }
            println!("{tool}: speeds tried");
        }
        assert!(bad.is_empty(), "{tool}:\n{}", bad.join("\n"));
        println!("{tool}: fine");
    }
}
