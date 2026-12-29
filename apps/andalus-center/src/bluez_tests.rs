//! Against scripts/fakes/bluez.py on a bus of the test's own. What it proves: what we ask and in which
//! order, every state, that a number is always shown and a no is a no, and that nothing of ours stays
//! behind. What it cannot: radio, range, and what single devices make of it.
use super::*;
use andalus_core::scratch::Scratch;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

const SCENE: &str = r#"{"adapter": {}, "devices": [
 {"addr": "00:00:5E:00:53:11", "name": "Sample Controller", "icon": "input-gaming", "paired": true, "fail": "connect"},
 {"addr": "00:00:5E:00:53:10", "name": "Sample\u202e Headphones", "icon": "audio-headphones", "paired": true, "connected": true, "battery": 72},
 {"addr": "00:00:5E:00:53:12", "name": "New Earbuds", "icon": "audio-headset", "found": true},
 {"addr": "00:00:5E:00:53:13", "name": "New Phone", "icon": "phone", "found": true, "ask": "confirm"},
 {"addr": "00:00:5E:00:53:14", "found": true},
 {"addr": "00:00:5E:00:53:15", "name": "Gone Soon", "found": true, "fail": "vanish"},
 {"addr": "00:00:5E:00:53:16", "name": "New Keyboard", "icon": "input-keyboard", "found": true, "ask": "display"},
 {"addr": "00:00:5E:00:53:17", "name": "Old Thing", "found": true, "ask": "pin", "code": "0000"},
 {"addr": "00:00:5E:00:53:18", "name": "Number Thing", "found": true, "ask": "passkey", "code": "42"},
 {"addr": "00:00:5E:00:53:19", "name": "Speaker", "icon": "audio-card", "found": true, "ask": "authorize"},
 {"addr": "00:00:5E:00:53:1A", "name": "Asks for another", "found": true, "ask": "stranger"}]}"#;

fn at(n: &str) -> String {
    format!("/org/bluez/hci0/dev_00_00_5E_00_53_{n}")
}

struct Pc {
    dir: Scratch,
    address: String,
    bus: Child,
    bluez: Option<Child>,
}

impl Pc {
    /// None: this machine lacks what the made-up BlueZ is written with.
    fn new(scene: &str) -> Option<Pc> {
        let there = Command::new("python3").args(["-c", "import dbus, gi"]).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        if !there || !andalus_core::system::have("dbus-daemon") {
            eprintln!("skipped: needs dbus-daemon, dbus-python and PyGObject");
            return None;
        }
        let dir = Scratch::new("bluez");
        std::fs::write(dir.join("bus.conf"), r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN" "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>system</type><listen>unix:tmpdir=/tmp</listen><policy context="default"><allow send_destination="*"/><allow receive_sender="*"/><allow own="*"/><allow user="*"/></policy></busconfig>"#).unwrap();
        std::fs::write(dir.join("scene.json"), scene).unwrap();
        let mut bus = Command::new("dbus-daemon").arg(format!("--config-file={}", dir.join("bus.conf").display())).args(["--nofork", "--print-address"]).stdout(Stdio::piped()).spawn().unwrap();
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap()).read_line(&mut address).unwrap();
        let mut pc = Pc { dir, address: address.trim().into(), bus, bluez: None };
        pc.start();
        Some(pc)
    }

    fn start(&mut self) {
        let fake = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/fakes/bluez.py");
        let log = std::fs::File::create(self.dir.join("asked")).unwrap();
        self.bluez = Some(Command::new("python3").args([fake, &self.address]).arg(self.dir.join("scene.json")).stdout(log).spawn().unwrap());
        self.until("ready", 1);
    }

    fn stop(&mut self) {
        if let Some(mut b) = self.bluez.take() {
            let _ = b.kill();
            let _ = b.wait();
        }
    }

    /// What was asked, by name.
    fn asked(&self) -> Vec<String> {
        let t = std::fs::read_to_string(self.dir.join("asked")).unwrap();
        t.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).filter_map(|v| v["call"].as_str().map(String::from)).collect()
    }

    fn until(&self, what: &str, times: usize) {
        let t = Instant::now();
        while self.asked().iter().filter(|a| *a == what).count() < times {
            assert!(t.elapsed() < Duration::from_secs(10), "no '{what}' in {:?}", self.asked());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn connect(&self) -> gio::DBusConnection {
        let f = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        gio::DBusConnection::for_address_sync(&self.address, f, None, gio::Cancellable::NONE).unwrap()
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        self.stop();
        let _ = self.bus.kill();
        let _ = self.bus.wait();
    }
}

fn run<F: std::future::Future<Output = ()>>(f: impl FnOnce() -> F) {
    let c = glib::MainContext::new();
    c.with_thread_default(|| c.block_on(f())).unwrap();
}

async fn until(b: &Rc<Blue>, what: &str, f: impl Fn(&State) -> bool) {
    let t = Instant::now();
    while !f(&b.state()) {
        assert!(t.elapsed() < Duration::from_secs(10), "never {what}: {:?}", b.state());
        glib::timeout_future(Duration::from_millis(10)).await;
    }
}

async fn ready(pc: &Pc) -> Rc<Blue> {
    let b = Blue::on(&pc.connect(), |_| {});
    until(&b, "read", |s| *s != State::Unknown).await;
    b
}

/// With all the new devices found, and the search over.
async fn found(b: &Rc<Blue>) {
    let s = b.look().await.unwrap();
    until(b, "found", |s| s.devices().len() == 11).await;
    drop(s);
    until(b, "still", |s| matches!(s, State::Here { looking: false, .. })).await;
}

fn dev(b: &Rc<Blue>, n: &str) -> Device {
    b.state().devices().iter().find(|d| d.path == at(n)).cloned().unwrap()
}

#[test]
fn the_list_is_read_and_followed() {
    let Some(pc) = Pc::new(SCENE) else { return };
    run(|| async {
        let told = Rc::new(Cell::new(0));
        let t = told.clone();
        let b = Blue::on(&pc.connect(), move |_| t.set(t.get() + 1));
        until(&b, "read", |s| s.devices().len() == 2).await;
        let State::Here { radio, looking, devices } = b.state() else { panic!() };
        assert_eq!((radio, looking), (Radio::On, false));
        // the connected one first; no tricks in its name
        assert_eq!((devices[0].name.as_str(), devices[0].kind, devices[0].battery, devices[0].connected), ("Sample Headphones", Kind::Headphones, Some(72), true));
        assert_eq!((devices[1].name.as_str(), devices[1].paired, devices[1].connected), ("Sample Controller", true, false));

        found(&b).await;
        let names: Vec<_> = b.state().devices().iter().map(|d| d.name.clone()).collect();
        assert_eq!(names[..5], ["Sample Headphones", "Sample Controller", "New Earbuds", "New Phone", ""], "newcomers at the end, one without a name");
        assert_eq!(b.connect(&at("11")).await, Err(Fault::NoAnswer));
        b.disconnect(&at("10")).await.unwrap();
        until(&b, "disconnected", |s| !s.devices()[0].connected).await;
        assert_eq!(b.state().devices()[0].path, at("10"), "a row stays in its place");
        b.forget(&at("10")).await.unwrap();
        until(&b, "forgotten", |s| s.devices().iter().all(|d| d.path != at("10"))).await;
        assert_eq!(b.forget(&at("10")).await, Err(Fault::Gone));
        b.power(false).await.unwrap();
        until(&b, "off", |s| matches!(s, State::Here { radio: Radio::Off, .. })).await;
        assert_eq!(b.look().await.map(|_| ()), Err(Fault::Off));
        b.power(true).await.unwrap();
        until(&b, "on", |s| matches!(s, State::Here { radio: Radio::On, .. })).await;
        assert!(told.get() > 3);
    });
    assert!(!pc.asked().contains(&"RegisterAgent".to_string()), "no agent without pairing");
}

#[test]
fn pairing_asks_the_person_and_only_the_person() {
    let Some(pc) = Pc::new(SCENE) else { return };
    run(|| async {
        let b = ready(&pc).await;
        found(&b).await;
        let seen = Rc::new(RefCell::new(vec![]));
        // `answer`: what the person does with each question
        let pair = |n: &'static str, answer: fn(Ask)| {
            let (b, seen) = (b.clone(), seen.clone());
            seen.borrow_mut().clear();
            async move {
                let s = seen.clone();
                b.pair(&at(n), move |a| {
                    s.borrow_mut().push(match &a {
                        Ask::Same(n, _) => format!("same {n}"),
                        Ask::Type(n) => format!("type {n}"),
                        Ask::Code { digits, .. } => format!("code {digits}"),
                        Ask::Over => "over".into(),
                    });
                    answer(a)
                })
                .await
            }
        };
        let said = || seen.borrow().join(", ");
        assert_eq!((pair("12", drop).await, said()), (Ok(()), "over".into()));
        assert!(dev(&b, "12").paired && dev(&b, "12").connected);
        // a dropped question is a no
        assert_eq!((pair("13", drop).await, said()), (Err(Fault::Refused), "same 004711, over".into()));
        assert!(!dev(&b, "13").paired);
        assert_eq!(pair("13", |a| if let Ask::Same(_, r) = a { r.yes() }).await, Ok(()));
        assert_eq!((pair("16", drop).await, said()), (Ok(()), "type 004711, over".into()));
        assert_eq!((pair("15", drop).await, said()), (Err(Fault::Gone), "over".into()));
        fn code(a: Ask, wrong: &str, right: &str) {
            if let Ask::Code { mut reply, .. } = a {
                assert!(!reply.code(wrong) && reply.code(right));
            }
        }
        assert_eq!((pair("17", |a| code(a, "", " 0000 ")).await, said()), (Ok(()), "code false, over".into()));
        assert_eq!((pair("18", |a| code(a, "4x", "42")).await, said()), (Ok(()), "code true, over".into()));
        // its own services are part of what was asked for; another device's question is refused unseen
        assert_eq!((pair("19", drop).await, said()), (Ok(()), "over".into()));
        assert_eq!((pair("1A", drop).await, said()), (Err(Fault::Refused), "over".into()));
        // one at a time
        let b2 = b.clone();
        let first = glib::spawn_future_local(async move { b2.pair(&at("12"), drop).await });
        glib::timeout_future(Duration::from_millis(5)).await;
        assert_eq!(b.pair(&at("13"), drop).await, Err(Fault::Busy));
        assert_eq!(first.await.unwrap(), Ok(()));
        glib::timeout_future(Duration::from_millis(100)).await;
    });
    let a = pc.asked();
    let n = |w: &str| a.iter().filter(|x| *x == w).count();
    assert_eq!((n("RegisterAgent"), n("UnregisterAgent"), n("RequestDefaultAgent")), (10, 10, 0), "{a:?}");
}

#[test]
fn a_pairing_can_be_stopped() {
    let Some(pc) = Pc::new(SCENE) else { return };
    run(|| async {
        let b = ready(&pc).await;
        found(&b).await;
        let kept = Rc::new(RefCell::new(None));
        let (k, w) = (kept.clone(), Rc::downgrade(&b));
        let phone = at("13");
        let r = b.pair(&phone, move |a| {
            if matches!(a, Ask::Same(..)) {
                k.replace(Some(a));
                w.upgrade().unwrap().stop_pairing();
            }
        });
        assert_eq!(r.await, Err(Fault::Stopped));
        // the page that waits goes away: the agent goes too, and the next pairing can start
        kept.take();
        let waits = b.pair(&phone, std::mem::forget);
        let _ = glib::future_with_timeout(Duration::from_millis(300), waits).await;
        assert_eq!(b.pair(&at("12"), drop).await, Ok(()));
        glib::timeout_future(Duration::from_millis(100)).await;
    });
    let a = pc.asked();
    let n = |w: &str| a.iter().filter(|x| *x == w).count();
    assert_eq!((n("RegisterAgent"), n("UnregisterAgent")), (3, 3), "{a:?}");
}

#[test]
fn every_state_of_the_pc_is_told() {
    let none = SCENE.replace("\"adapter\": {}", "\"adapter\": null");
    let Some(mut pc) = Pc::new(&none) else { return };
    run(|| async {
        let b = ready(&pc).await;
        assert_eq!((b.state(), Blue::once(&pc.connect()).await), (State::NoAdapter, State::NoAdapter));
        assert_eq!(b.power(true).await, Err(Fault::Gone));
        // BlueZ ends and comes back, with an adapter that a key has turned off
        pc.stop();
        until(&b, "stopped", |s| *s == State::Stopped).await;
        std::fs::write(pc.dir.join("scene.json"), SCENE.replace("\"adapter\": {}", r#""adapter": {"Powered": false, "PowerState": "off-blocked"}"#)).unwrap();
        pc.start();
        until(&b, "back", |s| matches!(s, State::Here { radio: Radio::Blocked, .. })).await;
    });
}

/// The other half of the next test: a program in the middle of a search and a pairing.
#[test]
#[ignore = "started by the next test"]
fn child() {
    let Ok(address) = std::env::var("ANDALUS_BLUEZ_CHILD") else { return };
    run(|| async {
        let f = gio::DBusConnectionFlags::AUTHENTICATION_CLIENT | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION;
        let b = Blue::on(&gio::DBusConnection::for_address_sync(&address, f, None, gio::Cancellable::NONE).unwrap(), |_| {});
        until(&b, "read", |s| *s != State::Unknown).await;
        found(&b).await;
        let b2 = b.clone();
        glib::spawn_future_local(async move { b2.pair(&at("13"), std::mem::forget).await });
        glib::timeout_future(Duration::from_millis(200)).await;
        let _s = b.look().await.unwrap();
        // (should the test that ends it fail before)
        glib::timeout_future(Duration::from_secs(20)).await;
    });
}

#[test]
fn a_program_that_dies_leaves_nothing_behind() {
    let Some(pc) = Pc::new(SCENE) else { return };
    let me = std::env::current_exe().unwrap();
    let mut c = Command::new(me).args(["bluez::tests::child", "--ignored", "--exact"]).env("ANDALUS_BLUEZ_CHILD", &pc.address).stdout(Stdio::null()).spawn().unwrap();
    pc.until("asked", 1);
    pc.until("StartDiscovery", 2);
    std::thread::sleep(Duration::from_millis(100));
    // (SIGKILL: nothing of ours can tidy up)
    c.kill().unwrap();
    c.wait().unwrap();
    for w in ["gone: agent", "gone: search", "gone: pairing"] {
        pc.until(w, 1);
    }
    assert!(!pc.asked().iter().any(|a| a == "UnregisterAgent"));
    // and the next program finds everything free
    run(|| async {
        let b = ready(&pc).await;
        assert!(matches!(b.state(), State::Here { looking: false, .. }));
        assert_eq!(b.pair(&at("12"), drop).await, Ok(()));
    });
}
