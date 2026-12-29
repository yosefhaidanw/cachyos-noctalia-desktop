//! Made-up answers of `pactl -f json`, in the shape PipeWire 1.6 gives them.
use super::*;
use crate::scratch::Scratch;
use serde_json::json;

fn vol(l: u32, r: u32) -> Value {
    json!({"front-left": {"value": l * 65536 / 100, "value_percent": format!("{l}%")}, "front-right": {"value": r * 65536 / 100, "value_percent": format!("{r}%")}})
}

fn port(kind: &str, there: &str) -> Value {
    json!({"name": "p", "type": kind, "availability": there})
}

fn dev(index: u64, name: &str, port_: Value, props: Value) -> Value {
    json!({"index": index, "name": name, "description": "Driver's Words", "mute": false, "volume": vol(80, 80), "active_port": "p", "ports": [port_], "properties": props, "monitor_source": ""})
}

fn stream(index: u64, sink: u64, props: Value) -> Value {
    json!({"index": index, "sink": sink, "corked": false, "mute": false, "volume": vol(70, 70), "properties": props})
}

fn desk() -> Value {
    json!({
        "sinks": [
            dev(1, "alsa_output.usb-Sample", port("Analog", "availability unknown"), json!({"device.bus": "usb", "node.nick": "Sample Cloud", "device.name": "alsa_card.usb"})),
            dev(2, "alsa_output.hdmi", port("HDMI", "available"), json!({"device.bus": "pci", "node.nick": "Sample Monitor", "device.name": "alsa_card.hdmi"})),
            dev(3, "alsa_output.board", port("SPDIF", "availability unknown"), json!({"device.bus": "pci", "node.nick": "ALC1220 Digital"})),
            dev(4, "alsa_output.line", port("Line", "not available"), json!({"device.bus": "pci", "node.nick": "ALC1220 Analog"})),
            dev(5, "auto_null", port("", ""), json!({})),
        ],
        "sources": [
            json!({"index": 8, "name": "alsa_output.usb-Sample.monitor", "description": "Monitor", "volume": vol(100, 100), "monitor_source": "alsa_output.usb-Sample", "properties": {"device.class": "monitor"}}),
            dev(9, "alsa_input.usb-Sample", port("Mic", "availability unknown"), json!({"device.bus": "usb", "node.nick": "Sample Cloud"})),
            dev(10, "alsa_input.board", port("Mic", "not available"), json!({"device.bus": "pci"})),
        ],
        "sink_inputs": [], "cards": [],
    })
}

fn info() -> Value {
    json!({"default_sink_name": "alsa_output.usb-Sample", "default_source_name": "alsa_input.usb-Sample"})
}

fn read_with(all: &Value, info: &Value, pins: Option<&str>, root: &Path) -> Audio {
    put_together(&all.to_string(), &info.to_string(), pins, &Names { apps: Apps::read(root), games: BTreeMap::from([(1245620, "Sample Ring".to_string())]), root: root.into() }).unwrap()
}

#[test]
fn only_what_is_there_is_listed_under_names_people_know() {
    let a = read_with(&desk(), &info(), None, Path::new("/nonexistent"));
    let v: Vec<_> = a.outputs.iter().map(|d| (d.name.as_str(), d.place)).collect();
    assert_eq!(v, [("Sample Cloud", Place::Usb), ("Sample Monitor", Place::Screen), ("", Place::Digital)]);
    assert_eq!(a.inputs.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["alsa_input.usb-Sample"]);
    assert_eq!(a.out().unwrap().name, "Sample Cloud");
    // the chosen one stays, and says that nothing is in it
    let a = read_with(&desk(), &json!({"default_sink_name": "alsa_output.line"}), None, Path::new("/nonexistent"));
    assert_eq!((a.out().unwrap().there, a.out().unwrap().place, a.outputs.len()), (false, Place::Line, 4));
    assert!(a.mic().is_none());
}

#[test]
fn names_bring_no_tricks_and_no_driver_words() {
    let mut all = desk();
    all["sinks"][0]["properties"]["node.nick"] = json!("USB Audio");
    all["sinks"][1]["properties"]["node.nick"] = json!("a\u{202E}b");
    let a = read_with(&all, &info(), None, Path::new("/nonexistent"));
    assert_eq!((a.outputs[0].name.as_str(), a.outputs[1].name.as_str()), ("Driver's Words", "ab"));
}

#[test]
fn balance_lives_through_silence() {
    let v = Volume::read(&vol(60, 30));
    assert_eq!((v.level() * 100.0).round(), 60.0);
    assert!((v.balance().unwrap() + 0.5).abs() < 0.01);
    let m = Mix::of(&v, None);
    let silent = Mix::of(&Volume::read(&vol(0, 0)), Some(&m));
    assert_eq!(silent, m);
    let [l, r] = silent.at(0.5)[..] else { panic!() };
    assert!(l == 32768 && r.abs_diff(16384) < 3, "{l} {r}");
    assert_eq!(m.balanced(0.03).at(1.0), [65536, 65536]);
    assert_eq!(m.balanced(1.0).at(1.0), [0, 65536]);
    assert_eq!(Mix(vec![1.0]).balanced(0.5), Mix(vec![1.0]));
    assert_eq!(Volume(vec![0.5; 6]).balance(), None);
}

#[test]
fn never_louder_than_full() {
    let loud = Volume::read(&vol(130, 130));
    assert!((loud.level() - 1.3).abs() < 0.001);
    for l in [1.3, f64::INFINITY, f64::NAN, -1.0] {
        assert!(Mix::of(&loud, None).at(l).iter().all(|v| *v <= 65536), "{l}");
    }
    let s = Set::Loud { mic: false, id: "x".into(), level: 1.3, mix: Mix::of(&loud, None) };
    assert_eq!(s.commands(), [["set-sink-volume", "x", "65536", "65536"]]);
}

#[test]
fn a_socket_the_card_does_not_use_is_offered() {
    let card = |now: &str| json!({
        "name": "alsa_card.hdmi", "active_profile": now, "properties": {},
        "profiles": {
            "off": {"sinks": 0, "priority": 0, "available": true}, "output:a": {"sinks": 1, "priority": 10, "available": true},
            "output:b": {"sinks": 1, "priority": 5, "available": true}, "output:b51": {"sinks": 1, "priority": 9, "available": false}, "pro-audio": {"sinks": 4, "priority": 99, "available": true}},
        "ports": {
            "1": {"type": "HDMI", "availability": "not available", "profiles": ["output:a"]},
            "2": {"type": "HDMI", "availability": "available", "properties": {"device.product.name": "Sample TV"}, "profiles": ["output:b", "output:b51", "pro-audio"]}}
    });
    let v = unused(&card("output:a"));
    assert_eq!((v.len(), v[0].profile.as_str(), v[0].before.as_str(), v[0].name.as_str()), (1, "output:b", "output:a", "Sample TV"));
    assert!(unused(&card("output:b")).is_empty() && unused(&card("pro-audio")).is_empty());
}

#[test]
fn a_headset_has_two_ways_to_sound() {
    let card = json!({"name": "bluez_card.X", "active_profile": "headset-head-unit", "properties": {"device.api": "bluez5"}, "profiles": {
        "off": {"sinks": 0, "priority": 0, "available": true}, "a2dp-sink": {"sinks": 1, "priority": 20, "available": true}, "a2dp-sink-sbc": {"sinks": 1, "priority": 10, "available": true},
        "headset-head-unit": {"sinks": 1, "priority": 3, "available": true}, "headset-head-unit-cvsd": {"sinks": 1, "priority": 2, "available": true}}});
    assert_eq!(headset(&card), Some(Headset { card: "bluez_card.X".into(), best: "a2dp-sink".into(), calls: "headset-head-unit".into(), in_call: true }));
    let mut plain = card.clone();
    plain["profiles"].as_object_mut().unwrap().retain(|k, _| !k.starts_with("headset"));
    assert_eq!(headset(&plain), None);
}

fn pc() -> Scratch {
    let s = Scratch::new("audio");
    let put = |p: &str, t: &[u8]| {
        let p = s.join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    put("usr/share/applications/sample-browser.desktop", b"[Desktop Entry]\nName=Sample Browser\nExec=/usr/bin/sample-browser %U\n");
    put("usr/share/applications/org.sample.Music.desktop", b"[Desktop Entry]\nName=Sample Music\nExec=/usr/bin/flatpak run org.sample.Music\n");
    put("proc/77/environ", b"HOME=/x\0SteamAppId=1245620\0SECRET=1\0");
    put("proc/78/environ", b"SteamAppId=0\0");
    s
}

#[test]
fn programs_are_called_what_people_call_them() {
    let root = pc();
    let mut all = desk();
    all["sink_inputs"] = json!([
        stream(20, 1, json!({"application.name": "sample", "application.process.binary": "sample-browser", "media.name": "A private page"})),
        stream(21, 1, json!({"application.name": "sample", "application.process.binary": "sample-browser", "media.name": "Another"})),
        stream(22, 1, json!({"application.name": "whatever", "application.process.binary": "music", "application.process.id": "77", "pipewire.access.portal.app_id": "org.sample.Music"})),
        stream(23, 1, json!({"application.name": "ring.exe", "application.process.binary": "wine64-preloader", "application.process.id": "77", "media.name": "audio stream #1"})),
        stream(24, 1, json!({"application.name": "Old Game.exe", "application.process.binary": "wine-preloader", "application.process.id": "78"})),
        stream(25, 1, json!({"application.name": "Chromium", "application.process.binary": "samplechat"})),
        stream(26, 1, json!({"media.name": "/home/someone/private.wav"})),
        stream(27, 1, json!({"media.role": "event", "application.name": "ping"})),
    ]);
    let a = read_with(&all, &info(), Some(""), &root);
    let v: Vec<_> = a.programs.iter().map(|p| (p.name.as_str(), p.desktop.as_deref(), p.steam, p.streams.len())).collect();
    assert_eq!(v, [
        ("Sample Browser", Some("sample-browser"), None, 2),
        ("Sample Music", Some("org.sample.Music"), None, 1),
        ("Sample Ring", None, Some(1245620), 1),
        ("Old Game", None, None, 1),
        ("samplechat", None, None, 1),
        ("", None, None, 1),
    ]);
    assert!(!format!("{a:?}").contains("private"), "a page's or file's name was kept");
}

#[test]
fn one_row_speaks_for_all_streams_of_a_program() {
    let mut all = desk();
    let p = json!({"application.name": "Two", "application.process.binary": "two", "object.id": "40"});
    all["sink_inputs"] = json!([stream(30, 2, p.clone()), stream(31, 2, p)]);
    all["sink_inputs"][1]["volume"] = vol(40, 20);
    all["sink_inputs"][1]["mute"] = json!(true);
    let a = read_with(&all, &info(), None, Path::new("/nonexistent"));
    let p = &a.programs[0];
    assert_eq!(((p.level * 100.0).round(), p.muted, p.kept.as_deref()), (70.0, false, Some("alsa_output.hdmi")));
    let c = Set::ProgramLoud(p.clone(), 0.5).commands();
    assert_eq!(c[0], ["set-sink-input-volume", "30", "32768", "32768"]);
    assert!(c[1][2] == "32768" && c[1][3].parse::<u32>().unwrap().abs_diff(16384) < 4, "{c:?}");
    assert_eq!(Set::ProgramTo(p.clone(), a.output.clone()).commands()[1], ["move-sink-input", "31", "alsa_output.usb-Sample"]);
    // the list of pins knows better than the place
    let line = "update: id:40 key:'target.object' value:'54' type:'Spa:Id'\n";
    assert!(read_with(&all, &info(), Some(line), Path::new("/nonexistent")).programs[0].kept.is_some());
    assert!(read_with(&all, &info(), Some(&line.replace("54", "-1")), Path::new("/nonexistent")).programs[0].kept.is_none());
}

#[test]
fn a_dragged_slider_says_only_its_last_place() {
    let mut w = Wishes::default();
    let loud = |l: f64| Set::Loud { mic: false, id: "x".into(), level: l, mix: Mix(vec![1.0]) };
    for i in 1..=50 {
        w.add(loud(f64::from(i) / 100.0), Box::new(|_| {}));
    }
    w.add(Set::Mute { mic: false, id: "x".into(), on: true }, Box::new(|_| {}));
    w.add(loud(0.6), Box::new(|_| {}));
    assert_eq!(w.list.iter().map(|x| x.0.commands().concat().join(" ")).collect::<Vec<_>>(), ["set-sink-volume x 39322", "set-sink-mute x 1"]);
}

#[test]
fn changes_that_are_shown_are_heard() {
    assert!(matters("Event 'change' on sink #56") && matters("Event 'remove' on sink-input #8") && matters("Event 'change' on server #-1"));
    assert!(!matters("Event 'new' on source-output #90") && !matters("Event 'new' on client #12"));
}

#[test]
fn what_is_no_answer_is_a_fault() {
    let n = Names { apps: Apps::read(Path::new("/nonexistent")), games: BTreeMap::new(), root: "/nonexistent".into() };
    assert_eq!(put_together("Connection failure", "{}", None, &n), Err(Fault::Silent));
    assert_eq!(put_together("[]", "{}", None, &n), Err(Fault::Silent));
    assert_eq!(put_together("{}", "{}", None, &n), Ok(Audio::default()));
}

#[test]
fn twins_are_told_apart() {
    let mut all = desk();
    all["sinks"][1]["properties"]["node.nick"] = json!("Sample Cloud");
    let a = read_with(&all, &info(), None, Path::new("/nonexistent"));
    assert_eq!(twins(&a.outputs).len(), 2);
}

/// With a PipeWire of its own that has the outputs "a" (chosen) and "b" and one program playing
/// (never the one of the desktop): what is set is what is read then.
#[test]
#[ignore = "needs a private PipeWire: ANDALUS_PIPEWIRE_TEST=1"]
fn against_pipewire() {
    assert_eq!(std::env::var("ANDALUS_PIPEWIRE_TEST").as_deref(), Ok("1"), "only on a private PipeWire");
    let now = || read().unwrap();
    assert!(now().outputs.iter().all(|d| ["a", "b"].contains(&d.id.as_str())), "this is not the private one");
    let go = |s: Set| {
        let (tx, rx) = std::sync::mpsc::channel();
        set(s, move |ok| tx.send(ok).unwrap());
        assert!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap());
        std::thread::sleep(std::time::Duration::from_millis(500));
        now()
    };
    let (tx, heard) = std::sync::mpsc::channel();
    let _watch = Watch::start(move || tx.send(()).unwrap_or_default()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let a = now();
    assert_eq!((a.output.as_str(), a.outputs.len(), a.programs.len()), ("a", 2, 1));
    let mix = Mix::of(&a.out().unwrap().volume, None).balanced(-0.5);
    let loud = |level| Set::Loud { mic: false, id: "a".into(), level, mix: mix.clone() };
    let v = go(loud(0.6)).out().unwrap().volume.clone();
    assert!((v.level() - 0.6).abs() < 0.005 && (v.balance().unwrap() + 0.5).abs() < 0.02, "{v:?}");
    heard.recv_timeout(std::time::Duration::from_secs(2)).expect("a change is heard of");
    assert_eq!(go(loud(0.0)).out().unwrap().volume.level(), 0.0);
    assert!((go(loud(0.5)).out().unwrap().volume.balance().unwrap() + 0.5).abs() < 0.02, "the balance is lost in silence");
    assert!(go(Set::Mute { mic: false, id: "a".into(), on: true }).out().unwrap().muted);
    // kept at b, then with the PC again
    let p = |a: &Audio| a.programs[0].clone();
    let a = go(Set::ProgramTo(p(&a), "b".into()));
    assert_eq!(p(&a).kept.as_deref(), Some("b"));
    let a = go(Set::ProgramTo(p(&a), a.output.clone()));
    assert_eq!(p(&a).kept, None);
    let a = go(Set::Use { mic: false, id: "b".into() });
    assert_eq!((a.output.as_str(), p(&a).kept), ("b", None));
    let a = go(Set::ProgramLoud(p(&a), 0.3));
    assert!((p(&a).level - 0.3).abs() < 0.005);
    assert!(p(&go(Set::ProgramMute(p(&a), true))).muted);
}
