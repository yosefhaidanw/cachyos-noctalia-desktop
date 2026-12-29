use super::*;

fn all() -> (Symptoms, Matcher) {
    let s = Symptoms::load().unwrap();
    let m = Matcher::load(&s).unwrap();
    (s, m)
}

#[test]
fn everything_named_is_there() {
    let (s, _) = all();
    s.check(&Manifest::load().unwrap()).unwrap();
    for x in &s.symptom {
        assert!(!x.name.en.is_empty() && !x.name.ar.is_empty(), "{}", x.id);
    }
    for (id, x) in &s.step {
        assert!(!x.en.is_empty() && !x.ar.is_empty() && x.why.as_ref().is_none_or(|w| !w.en.is_empty() && !w.ar.is_empty()), "{id}");
    }
}

/// A repair that no step and no page offers helps nobody.
#[test]
fn every_repair_is_reached() {
    let (s, m) = (all().0, Manifest::load().unwrap());
    // (the rows of Storage)
    let space = ["disk-space.vacuum-journal", "disk-space.clear-thumbnails", "disk-space.remove-orphans"];
    let used: Vec<&str> = s.symptom.iter().flat_map(|x| x.all_steps()).filter_map(|(id, _)| s.step.get(id)).flat_map(|x| x.run.iter().chain(&x.back)).map(String::as_str).chain(space).collect();
    for t in &m.tool {
        for a in &t.action {
            let id = format!("{}.{}", t.id, a.id);
            assert!(used.contains(&id.as_str()), "{id}");
        }
    }
}

/// How many of the lines "from, right ones, sentence" are right at first and in the first three.
fn count(m: &Matcher, text: &str, show: bool) -> (usize, usize, usize) {
    let mut n = (0, 0, 0);
    for l in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = l.split('\t').collect();
        let (right, said) = (f[f.len() - 2], f[f.len() - 1]);
        if right == "-" {
            continue;
        }
        let right: Vec<&str> = right.split('|').map(|r| if r == "slow-internet" { "no-internet" } else { r }).collect();
        let r = m.rank(said, false);
        let hit = r.iter().take(3).position(|x| right.contains(x));
        // ANDALUS_RANKS=1: each sentence's own place, to compare two states of the words
        if std::env::var_os("ANDALUS_RANKS").is_some() {
            println!("rank\t{said}\t{}", hit.map_or(9, |h| h + 1));
        }
        n = (n.0 + 1, n.1 + usize::from(hit == Some(0)), n.2 + usize::from(hit.is_some()));
        if show && hit.is_none() {
            println!("{said}: {:?}, not {right:?}", &r[..r.len().min(3)]);
        }
    }
    n
}

#[test]
fn everyday_sentences_find_their_symptom() {
    let (s, m) = all();
    let text = include_str!("../../samples/trouble/words/sentences.tsv");
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        for r in l.split('\t').nth(1).unwrap().split('|') {
            assert!(r == "-" || s.get(r).is_some(), "{l}");
        }
    }
    let (all, first, three) = count(&m, text, false);
    assert!(all > 280 && first * 100 >= all * 95 && three * 100 >= all * 97, "{first} and {three} of {all}");
}

/// How people say it who know no technical words.
#[test]
fn plain_talk_is_understood() {
    let (n, _, three) = count(&all().1, include_str!("../../samples/trouble/words/everyday.tsv"), false);
    assert!(n >= 160 && three * 100 >= n * 95, "{three} of {n}");
}

/// What is named counts more than the verb beside it: "opens", "when I switch it on", "at once".
#[test]
fn the_thing_named_leads() {
    let m = all().1;
    for (said, right) in [
        ("البرنامج يفتح ويقفل على طول", "app-crash"),
        ("المتصفح يشتغل ثانية ويقفل على طول", "app-crash"),
        ("ويندوز ما يطلع لي بالقائمة لما اشغل الجهاز", "boot-menu"),
        ("windows is not in the menu when i turn on the computer", "boot-menu"),
        ("الجهاز يطول لما اشغله", "slow-start"),
        ("اشغل الجهاز وما يصير شي", "no-start"),
    ] {
        assert_eq!(m.rank(said, false).first(), Some(&right), "{said}");
    }
}

/// ANDALUS_SENTENCES=<file.tsv …>: how it does on sentences that are not in here.
#[test]
fn other_sentences() {
    for f in std::env::var("ANDALUS_SENTENCES").unwrap_or_default().split_whitespace() {
        println!("{f}: {:?}", count(&all().1, &std::fs::read_to_string(f).unwrap(), std::env::var_os("ANDALUS_SHOW").is_some()));
    }
}

#[test]
fn what_is_named_counts_more_than_how_bad_it_is() {
    let m = all().1;
    let first = |t: &str| m.rank(t, false).first().copied().unwrap_or("-").to_string();
    for (said, id) in [
        ("the update hung", "update-fails"),
        ("computer hung", "freeze"),
        ("علق التحديث", "update-fails"),
        ("الجهاز ما يطفي", "shutdown"),
        ("الجهاز يطفي لحاله", "freeze"),
        ("الشاشة تطفي", "black-flicker"),
        ("closed the laptop, opened it, black", "no-wake"),
        ("bluetooth headset won't connect", "bt-pair"),
        ("bluetooth headset connected, no sound", "bt-sound"),
        ("Dead by Daylight stutters", "game-slow"),
        // so many minutes are slow; after so many minutes is when
        ("the pc needs 4 minutes to start", "slow-start"),
        ("الجهاز ياخذ خمس دقايق لين يفتح", "slow-start"),
        ("it freezes after 10 minutes", "freeze"),
        ("i press play and nothing happens", "game-start"),
        ("النت طايح", "no-internet"),
        ("النت فاصل عندي", "no-internet"),
    ] {
        assert_eq!(first(said), id, "{said}");
    }
}

#[test]
fn this_pcs_games_are_games() {
    let s = Symptoms::load().unwrap();
    let m = Matcher::load(&s).unwrap().with_games(["Hollow Knight: Silksong", "Hades", "Control", "Proton Experimental", "Steam Linux Runtime 3.0", "Ori"]);
    let first = |t: &str| m.rank(t, false).first().copied().unwrap_or("-").to_string();
    assert_eq!(first("hollow knight crashes"), "game-start");
    assert_eq!(first("hades stutters"), "game-slow");
    assert_eq!(first("Hades won't start"), "game-start");
    // an everyday word stays one when something else is named
    assert_eq!(first("volume control: no sound"), "no-sound");
    assert_eq!(first("mouse control dead"), "mouse");
    assert!(!m.sense[m.title].entries.iter().any(|e| matches!(&e.form, Form::Row(r) if r[0].iter().collect::<String>() == "proton")));
}

#[test]
fn a_name_is_no_complaint() {
    let m = all().1;
    let wrong: Vec<&str> = include_str!("../../samples/trouble/words/settings.txt").lines().filter(|l| !l.starts_with('#') && !m.rank(l, true).is_empty()).collect();
    assert!(wrong.len() <= 1, "{wrong:?}");
    assert!(!m.rank("no sound", true).is_empty() && !m.rank("الصوت لا يعمل", true).is_empty());
    for t in ["", "   ", "؟", "ـــ", "\u{202B}", "asdf"] {
        assert!(m.rank(t, false).is_empty(), "{t}");
    }
}

#[test]
fn spelling() {
    assert_eq!(words("Doesn’t WORK, 2.5 GHz… الأصواتُ مشكلة"), ["doesnt", "work", "2.5", "ghz", "الاصوات", "مشكله"]);
    let w = |s: &str| s.chars().collect::<Vec<_>>();
    assert!(slip(&w("speaker"), &w("spekaer"), 1) && slip(&w("mouse"), &w("mose"), 1) && !slip(&w("mouse"), &w("moe"), 1));
    for x in ["يقطع", "بيقطع", "كيتقطع", "وتقطع", "قطعت"] {
        assert!(stem(&w(x), &w("قطع")), "{x}");
    }
    assert!(!stem(&w("القطعة"), &w("قطع")) || bare(&w("القطعة")) == w("قطعة"));
    assert!(!stem(&w("مقاطعات"), &w("قطع")));
}

/// Addresses of older versions, guides and notes: a tool, a group, a symptom.
#[test]
fn old_addresses_arrive() {
    let s = Symptoms::load().unwrap();
    let m = Manifest::load().unwrap();
    for x in m.tool.iter().map(|t| &t.id).chain(m.group.iter().map(|g| &g.id)) {
        assert!(s.at(x).is_some(), "{x}");
    }
    let to = |x: &str| s.at(x).unwrap().id.as_str();
    assert_eq!((to("audio"), to("audio-crackle"), to("steam"), to("shader-cache"), to("boot"), to("sleep"), to("pacman-lock"), to("printer")), ("no-sound", "crackle", "game-start", "game-slow", "no-start", "no-wake", "update-fails", "printer"));
    assert_eq!((to("sound"), to("network"), to("desktop"), to("input"), to("no-wake")), ("no-sound", "no-internet", "desktop-gone", "keyboard", "no-wake"));
    assert!(s.at("nothing-like-it").is_none());
}

/// The checks on PCs that nobody has: the programs they ask are the ones in samples/trouble/stub.
#[test]
fn checks_say_what_is_wrong() {
    let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/trouble");
    let tmp = crate::scratch::Scratch::new("trouble-samples");
    let (s, m) = (Symptoms::load().unwrap(), Manifest::load().unwrap());
    let done = tmp.join("done");
    let run = |pc: &str, tool: &str, arg: &str| {
        let pc = at.join("pcs").join(pc);
        let mut c = std::process::Command::new("/usr/bin/bash");
        c.arg(crate::trouble::script(tool)).arg(arg).env_clear().env("PATH", format!("{}:/usr/bin", at.join("stub").display())).env("SAMPLE", &pc).env("DONE", &done).env("HOME", &*tmp).env("TZ", "UTC").env("ANDALUS_TRY_DB", tmp.join("db"));
        if pc.join("root").is_dir() {
            c.env("ANDALUS_TEST_ROOT", pc.join("root"));
        }
        let o = c.stdin(std::process::Stdio::null()).output().expect("bash");
        crate::trouble::parse(&String::from_utf8_lossy(&o.stdout))
    };
    let mut n = 0;
    for l in include_str!("../../samples/trouble/pcs.txt").lines().filter(|l| !l.starts_with('#')) {
        let mut f = l.split(':');
        let (pc, tool) = f.next().unwrap().split_once(' ').unwrap();
        let r = run(pc, tool, "check");
        let mut said: Vec<&str> = r.offers.iter().map(String::as_str).collect();
        for x in &r.statuses {
            assert!(m.msg.contains_key(&x.key), "{l}: {}", x.key);
            assert_eq!(m.msg[&x.key].en.matches("{}").count(), x.args.len(), "{l}: {}", x.key);
            said.push(&x.key);
            said.extend(x.args.iter().map(String::as_str));
        }
        for w in f.next().unwrap().split_whitespace() {
            assert!(said.contains(&w), "{l}: {w} is missing in {said:?}");
        }
        for w in f.next().unwrap_or("").split_whitespace() {
            assert!(!said.contains(&w), "{l}: {w} is too much in {said:?}");
        }
        for o in &r.offers {
            assert!(m.tool(tool).unwrap().action(o).is_some() || s.step.contains_key(o), "{tool} offers {o}, which nobody does");
        }
        n += 1;
    }
    assert!(n > 40);
    // sound that was turned right down comes back low, and the microphone stays as it was
    assert_eq!(run("audio-low", "audio", "unmute").statuses[0].key, "audio_unmuted");
    assert_eq!(std::fs::read_to_string(&done).unwrap(), "set-sink-mute @DEFAULT_SINK@ 0\nset-sink-volume @DEFAULT_SINK@ 30%\n");
    std::fs::remove_file(&done).unwrap();
    assert_eq!(run("audio-low", "audio", "unmute-mic").statuses[0].key, "audio_mic_on");
    assert_eq!(std::fs::read_to_string(&done).unwrap(), "set-source-mute @DEFAULT_SOURCE@ 0\n");
}

#[test]
fn the_ten_fit_the_pc_and_stay_in_their_places() {
    let s = all().0;
    let ids = |has: &[&'static str]| s.ten(&has.iter().copied().collect(), &|_| true).iter().map(|x| x.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&["games", "wake", "wifi", "battery", "bluetooth"]), TEN);
    let plain = ids(&[]);
    assert_eq!(plain[..2], ["no-sound", "no-internet"]);
    assert_eq!((plain.len(), plain.iter().collect::<BTreeSet<_>>().len()), (10, 10), "{plain:?}");
    assert_eq!(ids(&["wake", "battery", "wifi"])[2..4], ["battery", "wifi"]);
    assert!(TEN.iter().chain(&INSTEAD).all(|x| s.get(x).unwrap().what.as_ref().is_some_and(|w| !w.ar.is_empty())));
}

#[test]
fn a_visit_begins_with_what_was_found() {
    let s = all().0;
    let m = Manifest::load().unwrap();
    let plan = |id: &str, said: &[(&str, &str)]| {
        let seen: BTreeMap<String, Report> = said.iter().map(|(t, o)| (t.to_string(), crate::trouble::parse(o))).collect();
        s.plan(s.get(id).unwrap(), &m, &|_| true, &seen).into_iter().map(|n| n.step).collect::<Vec<_>>()
    };
    // muted: that first; not muted: no word of it
    let v = plan("no-sound", &[("audio", "@status\twarn\taudio_out_muted\tBuds\n@offer\tunmute\n")]);
    assert_eq!(v[0], "unmute");
    let v = plan("no-sound", &[("audio", "@status\tok\taudio_out_ok\tBuds\t60%\n")]);
    assert!(!v.contains(&"unmute".into()) && !v.contains(&"forget-sound".into()) && v[0] == "choose-output", "{v:?}");
    // a sign-in page only where the network asks for one
    assert!(!plan("no-internet", &[]).contains(&"sign-in".into()));
    assert_eq!(plan("no-internet", &[("network", "@status\tfail\tnet_portal\n")])[0], "sign-in");
    // (nothing else can be done about packages while it is there)
    let left = ("pacman-lock", "@status\tfail\tlock_stale\n@offer\tremove-lock\n");
    assert_eq!(plan("update-fails", &[left, ("update-try", "@status\tfail\ttry_keys\n@offer\trefresh-keys\n")])[..2], ["remove-lock", "refresh-keys"]);
    for x in ["update-fails", "get-app"] {
        assert_eq!(plan(x, &[left, ("disk-space", "@status\tfail\tdisk_full_root\n"), ("update-try", "@status\tok\ttry_ready\t3\t9 MB\n")])[0], "remove-lock", "{x}");
        let v = plan(x, &[("pacman-lock", "@status\twarn\tlock_in_use\tpacman\n"), ("update-try", "@status\tok\ttry_ready\t3\t9 MB\n")]);
        assert!(v[0] == "wait-lock" && !v.contains(&"remove-lock".into()), "{x}: {v:?}");
        assert!(!plan(x, &[("pacman-lock", "@status\tok\tlock_none\n")]).contains(&"wait-lock".into()));
    }
    // (previews are repaired where they are missing; else there is nothing to try)
    for x in s.symptom.iter().filter(|x| x.id != "thumbnails") {
        assert!(!plan(&x.id, &[]).is_empty(), "{} has nothing to try when nothing is found", x.id);
    }
}

#[test]
fn what_a_pc_has() {
    let t = crate::scratch::Scratch::new("symptom-has");
    let put = |p: &str, s: &str| {
        let p = t.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    };
    assert!(has(&t).is_empty());
    put("sys/class/power_supply/mouse/type", "Battery\n");
    put("sys/class/power_supply/mouse/scope", "Device\n");
    put("sys/power/state", "freeze mem\n");
    put("proc/cpuinfo", "flags\t\t: fpu vme\n");
    assert_eq!(has(&t), BTreeSet::from(["wake"]));
    put("sys/class/power_supply/BAT0/type", "Battery\n");
    put("sys/class/net/wlan0/wireless/x", "");
    put("proc/cpuinfo", "flags\t\t: fpu hypervisor\n");
    assert_eq!(has(&t), BTreeSet::from(["battery", "wifi"]));
}

/// "printer" is a letter away from "pointer", and a word in its own right.
#[test]
fn a_known_word_is_no_slip_for_another() {
    let m = all().1;
    assert_eq!(m.rank("printer not working", true), ["printer"]);
    assert_eq!(m.rank("pointer not working", true).first(), Some(&"mouse"));
    assert_eq!(m.rank("ponter not working", true).first(), Some(&"mouse"));
}
