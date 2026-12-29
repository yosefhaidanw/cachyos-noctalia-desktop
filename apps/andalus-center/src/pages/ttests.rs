//! Troubleshoot → hands-on tests: under an area's checks, a "Test it yourself" card with the tests
//! that fit this PC (speakers and microphone, latency, DNS and download speed, the Wi-Fi signal,
//! a Bluetooth scan, frame rate and solid colours, Vulkan, a controller, the keyboard and mouse,
//! the disk and the CPU). They are for before and after a fix. Nothing plays, records, downloads
//! or writes until the user presses a button; every test has a running state with Stop, and
//! everything stops when the area or the page closes (`Tests` drops). Meters update at about
//! 30 Hz from worker threads; the pieces without a window are in andalus_core::ttest.
use crate::engine::{self, Level};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::ttest::{self as tt, Side};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Screenshots and tests: ANDALUS_CENTER_TT_FAKE=1 runs no program and reads no device (every
/// test fits; canned devices, levels and results); ANDALUS_CENTER_TT_RUN=<test,…|all> starts
/// those tests when the area opens.
pub(super) fn fake() -> bool {
    std::env::var_os("ANDALUS_CENTER_TT_FAKE").is_some_and(|v| !v.is_empty())
}

/// Starts a test or builds its first body.
type TestFn = fn(&Rc<Studio>, &Rc<TRow>);
/// What a lookup found: (ms, address) or the error.
type Lookup = (String, Result<(f64, String), String>);
/// A test's outcome kept for its end.
type Slot<T> = Rc<RefCell<Option<T>>>;

/// A test: id (strings `tt.<id>` and `tt.<id>_d`), area, icon, how it starts, whether it fits.
struct Def {
    id: &'static str,
    group: &'static str,
    icon: &'static str,
    /// None: no Start button (the body holds the buttons: the speaker test)
    start: Option<TestFn>,
    /// builds the body shown before the test runs (device pickers)
    setup: Option<TestFn>,
    fits: fn() -> bool,
}

fn yes() -> bool {
    true
}

const DEFS: &[Def] = &[
    Def { id: "speakers", group: "sound", icon: "studio-audio-volume-high-symbolic", start: None, setup: Some(speakers_setup), fits: || tt::have("paplay") || tt::have("pw-play") },
    Def { id: "mic", group: "sound", icon: "studio-audio-input-microphone-symbolic", start: Some(mic_start), setup: Some(mic_setup), fits: || (tt::have("parec") || tt::have("pw-record")) && (tt::have("paplay") || tt::have("pw-play")) },
    Def { id: "latency", group: "network", icon: "studio-network-server-symbolic", start: Some(latency_start), setup: None, fits: || tt::have("ping") },
    Def { id: "dns", group: "network", icon: "studio-web-browser-symbolic", start: Some(dns_start), setup: None, fits: || tt::have("getent") },
    Def { id: "speed", group: "network", icon: "studio-folder-download-symbolic", start: Some(speed_start), setup: None, fits: || tt::have("curl") },
    Def { id: "wifi", group: "network", icon: "studio-network-wireless-symbolic", start: Some(wifi_start), setup: None, fits: || !tt::wifi_ifaces().is_empty() },
    Def { id: "btscan", group: "bluetooth", icon: "studio-bluetooth-symbolic", start: Some(bt_start), setup: None, fits: || tt::have("bluetoothctl") },
    Def { id: "fps", group: "display", icon: "studio-video-display-symbolic", start: Some(fps_start), setup: None, fits: yes },
    Def { id: "colors", group: "display", icon: "studio-preferences-desktop-display-symbolic", start: Some(colors_start), setup: None, fits: yes },
    Def { id: "vulkan", group: "games", icon: "studio-gpu-symbolic", start: Some(vulkan_start), setup: None, fits: || tt::have("vulkaninfo") },
    Def { id: "vkcube", group: "games", icon: "studio-applications-graphics-symbolic", start: Some(vkcube_start), setup: None, fits: || tt::have("vkcube") },
    Def { id: "pad", group: "games", icon: "studio-input-gaming-symbolic", start: Some(pad_start), setup: None, fits: yes },
    Def { id: "keyboard", group: "input", icon: "studio-input-keyboard-symbolic", start: Some(keyboard_start), setup: None, fits: yes },
    Def { id: "mouse", group: "input", icon: "studio-input-mouse-symbolic", start: Some(mouse_start), setup: None, fits: yes },
    Def { id: "disk", group: "system", icon: "studio-drive-harddisk-symbolic", start: Some(disk_start), setup: None, fits: yes },
    Def { id: "cpu", group: "system", icon: "studio-cpu-symbolic", start: Some(cpu_start), setup: None, fits: yes },
];

/// A running test: the stop flag its worker watches and the programs it started (killed on stop).
#[derive(Clone, Default)]
pub(super) struct Run {
    stop: Arc<AtomicBool>,
    kids: Arc<Mutex<Vec<Child>>>,
}

impl Run {
    pub(super) fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub(super) fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut k) = self.kids.lock() {
            for c in k.iter_mut() {
                let _ = c.kill();
            }
        }
    }

    /// Start a program (its stdout piped when `out`); it is killed when the test stops.
    pub(super) fn spawn(&self, mut c: Command, out: bool) -> Result<Option<std::process::ChildStdout>, String> {
        let name = c.get_program().to_string_lossy().to_string();
        let mut ch = c.stdin(Stdio::null()).stdout(if out { Stdio::piped() } else { Stdio::null() }).stderr(Stdio::null()).spawn().map_err(|e| format!("{name}: {e}"))?;
        let so = ch.stdout.take();
        if let Ok(mut k) = self.kids.lock() {
            k.push(ch);
        }
        if self.stopped() {
            self.stop();
        }
        Ok(so)
    }

    /// Wait for the programs started so far (polling, so Stop can kill them). Ok(true) when the
    /// last one exited with 0.
    pub(super) fn wait(&self) -> bool {
        loop {
            let done = match self.kids.lock() {
                Ok(mut k) => k.iter_mut().all(|c| c.try_wait().ok().flatten().is_some()),
                Err(_) => true,
            };
            if done {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let mut k = self.kids.lock().map(|mut k| std::mem::take(&mut *k)).unwrap_or_default();
        k.last_mut().and_then(|c| c.wait().ok()).is_some_and(|s| s.success())
    }

    /// Kill and reap what is left (the end of a streaming test).
    fn reap(&self) {
        let k = self.kids.lock().map(|mut k| std::mem::take(&mut *k)).unwrap_or_default();
        for mut c in k {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Sleep in small steps; false when stopped meanwhile.
    pub(super) fn nap(&self, ms: u64) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(ms) {
            if self.stopped() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        !self.stopped()
    }
}

/// One test in the card: its head row (picture, name, one line, status, Start / Stop) and the
/// body under it (meters, results, Details).
pub struct TRow {
    def: &'static Def,
    btn: gtk::Button,
    state: gtk::Box,
    body: gtk::Box,
    body_row: gtk::ListBoxRow,
    run: RefCell<Option<Run>>,
    /// undone on stop: window controllers, timers, full-screen windows
    cleanup: RefCell<Vec<Box<dyn FnOnce()>>>,
    /// the devices of the pickers (speakers, microphone)
    devices: RefCell<Vec<tt::AudioDevice>>,
    picker: RefCell<Option<gtk::DropDown>>,
    /// a body part that survives a run (the speaker buttons, the microphone picker)
    fixed: RefCell<Option<gtk::Widget>>,
}

/// The tests of one open area; dropping it stops them all.
pub struct Tests {
    rows: Vec<Rc<TRow>>,
}

impl Drop for Tests {
    fn drop(&mut self) {
        for r in &self.rows {
            r.halt();
        }
    }
}

thread_local! {
    /// The tests of the open area (the page may outlive its last view: nothing else stops them
    /// when another page opens or the window closes).
    static OPEN: RefCell<std::rc::Weak<Tests>> = const { RefCell::new(std::rc::Weak::new()) };
}

/// Stop the tests of the open area, if any (another page opens, the window closes).
pub fn stop_open() {
    if let Some(t) = OPEN.with(|o| o.borrow().upgrade()) {
        t.stop_all();
    }
}

impl Tests {
    pub fn stop_all(&self) {
        for r in &self.rows {
            r.halt();
        }
    }
}

impl TRow {
    fn running(&self) -> bool {
        self.run.borrow().is_some()
    }

    /// Stop the worker and undo what the test set up (no UI change: the test's own loop ends).
    fn halt(&self) {
        if let Some(r) = self.run.borrow_mut().take() {
            r.stop();
            // the disk test's file goes now, not when its worker gets round to it (the window
            // may be closing: the worker would not)
            if self.def.id == "disk" && !fake() {
                tt::clean_disk_tests(&tt::cache_dir(), true);
            }
        }
        let c: Vec<_> = self.cleanup.borrow_mut().drain(..).collect();
        for f in c {
            f();
        }
    }

    fn set_state(&self, w: Option<&gtk::Widget>) {
        widgets::clear(&self.state);
        if let Some(w) = w {
            self.state.append(w);
        }
    }

    /// The running state: Stop, a spinner and "Testing…", a fresh body (the fixed part kept).
    fn begin(&self, keep_body: bool) -> Run {
        self.halt();
        let r = Run::default();
        self.run.replace(Some(r.clone()));
        self.btn.set_label(tr("tt.stop"));
        self.btn.remove_css_class("suggested-action");
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let sp = adw::Spinner::new();
        sp.set_size_request(16, 16);
        b.append(&sp);
        let l = label(tr("tt.testing"), &["dim-label"]);
        l.set_wrap(false);
        b.append(&l);
        b.set_valign(gtk::Align::Center);
        self.set_state(Some(b.upcast_ref()));
        if !keep_body {
            self.clear_body();
        }
        self.body_row.set_visible(true);
        r
    }

    fn clear_body(&self) {
        widgets::clear(&self.body);
        if let Some(f) = self.fixed.borrow().as_ref() {
            self.body.append(f);
        }
    }

    /// The end: the verdict as a status word, Start again.
    fn finish(&self, lv: Option<Level>, word: &str) {
        self.halt();
        self.btn.set_label(tr("tt.again"));
        match lv {
            Some(l) => self.set_state(Some(widgets::status(word, l).upcast_ref())),
            None => self.set_state(None),
        }
    }

    fn add(&self, w: &impl IsA<gtk::Widget>) {
        self.body.append(w);
        self.body_row.set_visible(true);
    }
}

/// The card for an area (None when no test fits). `fits` is computed off the UI thread.
pub fn card(st: &Rc<Studio>, group: &str, fits: &BTreeSet<&'static str>) -> Option<(gtk::Widget, Rc<Tests>)> {
    let defs: Vec<&'static Def> = DEFS.iter().filter(|d| d.group == group && fits.contains(d.id)).collect();
    if defs.is_empty() {
        return None;
    }
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 8);
    outer.add_css_class("tt-section");
    let hb = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    hb.append(&label(tr("tt.title"), &["tt-title"]));
    outer.append(&hb);
    outer.append(&label(tr("tt.sub"), &["page-note"]));
    let list = widgets::boxed_list();
    list.add_css_class("ts-card");
    list.add_css_class("tt-card");
    let mut rows = vec![];
    for d in defs {
        let head = widgets::action_row(tr_dyn("tt", d.id, ""), tr_dyn("tt", d.id, "_d"));
        head.add_css_class("ts-head");
        head.add_prefix(&crate::changes::sym_bubble(d.icon));
        let state = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        state.set_valign(gtk::Align::Center);
        head.add_suffix(&state);
        let btn = gtk::Button::with_label(tr("tt.start"));
        btn.add_css_class("ledge");
        btn.set_valign(gtk::Align::Center);
        btn.add_css_class("tt-go");
        btn.update_property(&[gtk::accessible::Property::Label(tr_dyn("tt", d.id, ""))]);
        if d.start.is_some() {
            head.add_suffix(&btn);
            head.set_activatable_widget(Some(&btn));
        }
        list.append(&head);
        let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
        body.add_css_class("tt-body");
        let body_row = gtk::ListBoxRow::new();
        body_row.set_activatable(false);
        body_row.set_focusable(false);
        body_row.set_child(Some(&body));
        body_row.set_visible(false);
        list.append(&body_row);
        let r = Rc::new(TRow {
            def: d,
            btn,
            state,
            body,
            body_row,
            run: RefCell::new(None),
            cleanup: RefCell::new(vec![]),
            devices: RefCell::new(vec![]),
            picker: RefCell::new(None),
            fixed: RefCell::new(None),
        });
        let (w, wr) = (Rc::downgrade(st), Rc::downgrade(&r));
        r.btn.connect_clicked(move |_| {
            let (Some(st), Some(r)) = (w.upgrade(), wr.upgrade()) else { return };
            if r.running() {
                r.halt();
            } else if let Some(f) = r.def.start {
                f(&st, &r);
            }
        });
        if let Some(f) = d.setup {
            f(st, &r);
        }
        rows.push(r);
    }
    outer.append(&list);
    let tests = Rc::new(Tests { rows });
    OPEN.with(|o| *o.borrow_mut() = Rc::downgrade(&tests));
    // screenshots: ANDALUS_CENTER_TT_RUN starts tests when the area opens
    if let Ok(v) = std::env::var("ANDALUS_CENTER_TT_RUN") {
        for r in &tests.rows {
            if v == "all" || v.split(',').any(|x| x == r.def.id) {
                if let Some(f) = r.def.start {
                    f(st, r);
                }
            }
        }
    }
    Some((outer.upcast(), tests))
}

/// Every test with its area.
pub fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    DEFS.iter().map(|d| (d.id, d.group))
}

/// Which tests fit this PC (run off the UI thread: some look for programs and devices).
pub fn fitting() -> BTreeSet<&'static str> {
    DEFS.iter().filter(|d| fake() || (d.fits)()).map(|d| d.id).collect()
}

/// A string by a built key (`tt.<id><suffix>`): the key itself when missing.
fn tr_dyn(pre: &str, id: &str, suf: &str) -> &'static str {
    let k = format!("{pre}.{id}{suf}");
    crate::i18n::try_tr(&k).unwrap_or_else(|| {
        if cfg!(debug_assertions) {
            eprintln!("andalus-center: missing string '{k}'");
        }
        ""
    })
}

// ---------------------------------------------------------------- small pieces of a body

/// A picture of hardware (keyboard, controller, speaker sides) laid out as it really is, also in
/// Arabic: the whole subtree left to right (a widget's direction is not inherited).
fn force_ltr(w: &impl IsA<gtk::Widget>) {
    let w = w.as_ref();
    w.set_direction(gtk::TextDirection::Ltr);
    // icons with a right-to-left variant (arrows) are looked up again
    if let Some(i) = w.downcast_ref::<gtk::Image>() {
        if let Some(n) = i.icon_name() {
            i.set_icon_name(None);
            i.set_icon_name(Some(&n));
        }
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        force_ltr(&x);
        c = x.next_sibling();
    }
}

/// A sentence that may start with a Latin name: kept right to left in Arabic.
fn rtl(s: String) -> String {
    if is_arabic() {
        andalus_core::l10n::rtl_start(s)
    } else {
        s
    }
}

/// A result in words: a status icon and a line.
fn line(lv: Level, text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.add_css_class("tt-line");
    b.append(&widgets::level_icon(lv));
    let l = label(text, &["tt-line-text"]);
    l.set_hexpand(true);
    b.append(&l);
    b
}

/// A result line whose text changes (the label is returned).
fn line_l(lv: Level, text: &str) -> (gtk::Box, gtk::Label, gtk::Image) {
    let b = line(lv, text);
    let i = b.first_child().and_downcast::<gtk::Image>().unwrap_or_else(|| widgets::level_icon(lv));
    let l = b.last_child().and_downcast::<gtk::Label>().unwrap_or_else(|| label(text, &[]));
    (b, l, i)
}

fn set_icon(i: &gtk::Image, lv: Level) {
    let n = widgets::level_icon(lv);
    i.set_icon_name(n.icon_name().as_deref());
    for c in ["level-ok", "level-warn", "level-fail", "level-info"] {
        i.remove_css_class(c);
    }
    for c in n.css_classes() {
        i.add_css_class(&c);
    }
}

/// A big figure with its unit and a caption under it ("18 ms", "Internet").
fn figure(value: &str, caption: &str) -> (gtk::Box, gtk::Label, gtk::Label) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.add_css_class("tt-figure");
    let v = gtk::Label::new(None);
    v.add_css_class("tt-figure-value");
    // figures and units read left to right ("-58 dBm"); on the reading side in Arabic
    v.set_direction(gtk::TextDirection::Ltr);
    v.set_xalign(if is_arabic() { 1.0 } else { 0.0 });
    // the label is left to right already: bidi isolates around a value would flip its sign
    v.connect_label_notify(|l| {
        let t = l.label();
        let plain = widgets::plain(&t);
        if plain != t.as_str() {
            l.set_label(&plain);
        }
    });
    v.set_label(value);
    let c = gtk::Label::new(Some(caption));
    c.add_css_class("tt-figure-caption");
    c.set_xalign(0.0);
    c.set_wrap(true);
    b.append(&v);
    b.append(&c);
    (b, v, c)
}

fn figures(items: &[&gtk::Box]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 28);
    b.add_css_class("tt-figures");
    for i in items {
        b.append(*i);
    }
    b
}

fn meter() -> gtk::LevelBar {
    let m = gtk::LevelBar::for_interval(0.0, 1.0);
    m.set_mode(gtk::LevelBarMode::Continuous);
    m.add_css_class("tt-meter");
    // the bar's own colour steps would paint red for a loud voice: one ink colour instead
    for o in ["low", "high", "full"] {
        m.remove_offset_value(Some(o));
    }
    m.set_hexpand(true);
    m.set_valign(gtk::Align::Center);
    m
}

fn progress() -> gtk::ProgressBar {
    let p = gtk::ProgressBar::new();
    p.add_css_class("tt-progress");
    p.set_hexpand(true);
    p
}

fn note(text: &str) -> gtk::Label {
    label(text, &["tt-note"])
}

/// The raw output, folded.
fn details(text: &str) -> gtk::Expander {
    let e = gtk::Expander::new(Some(tr("ts.details")));
    e.add_css_class("tt-details");
    let l = label(text.trim_end(), &["mono", "ts-raw"]);
    l.set_selectable(true);
    l.set_wrap_mode(gtk::pango::WrapMode::Char);
    l.set_direction(gtk::TextDirection::Ltr);
    l.set_margin_top(6);
    e.set_child(Some(&l));
    e
}

/// "3 keys work", and words instead of "0 keys work" before the first one.
fn tested_n(key: &'static str, n: usize) -> String {
    if n == 0 {
        crate::i18n::try_tr(&format!("{key}_0")).map_or_else(|| trn(key, n, &[]), str::to_string)
    } else {
        trn(key, n, &[])
    }
}

fn ms(v: f64) -> String {
    widgets::ltr(&if v < 10.0 { format!("{v:.1} ms") } else { format!("{v:.0} ms") })
}

fn mbps(bits_per_s: f64) -> String {
    let m = bits_per_s / 1e6;
    widgets::ltr(&if m >= 100.0 { format!("{m:.0} Mbit/s") } else { format!("{m:.1} Mbit/s") })
}

fn mbs(v: f64) -> String {
    widgets::ltr(&if v >= 1000.0 { format!("{:.2} GB/s", v / 1000.0) } else { format!("{v:.0} MB/s") })
}

/// Run a worker thread that talks to the UI through a channel; the UI side gets each message
/// (while the row lives) and then `done` once the worker has ended.
fn work<M: Send + 'static>(st: &Rc<Studio>, r: &Rc<TRow>, f: impl FnOnce(async_channel::Sender<M>) + Send + 'static, mut on: impl FnMut(&Rc<TRow>, M) + 'static, done: impl FnOnce(&Rc<TRow>) + 'static) {
    let (tx, rx) = async_channel::bounded::<M>(64);
    std::thread::spawn(move || f(tx));
    let w = Rc::downgrade(r);
    st.spawn(async move {
        while let Ok(m) = rx.recv().await {
            let Some(r) = w.upgrade() else { return };
            on(&r, m);
        }
        if let Some(r) = w.upgrade() {
            done(&r);
        }
    });
}

/// A device picker for the sound tests (loaded off the UI thread; one device = just its name).
fn device_picker(st: &Rc<Studio>, r: &Rc<TRow>, input: bool, holder: &gtk::Box) {
    let w = Rc::downgrade(r);
    let holder = holder.clone();
    st.spawn(async move {
        let devs = engine::bg(move || {
            if fake() {
                let v = if input { vec![("alsa_input.usb-mic", "USB Microphone"), ("alsa_input.pci.analog", "Built-in Audio Analog Stereo")] } else { vec![("alsa_output.hdmi", "Navi 48 HDMI/DP Audio (Monitor)"), ("alsa_output.usb-headset", "USB Headset")] };
                v.into_iter().map(|(n, d)| tt::AudioDevice { name: n.into(), desc: d.into() }).collect()
            } else {
                tt::audio_devices(input)
            }
        })
        .await;
        let Some(r) = w.upgrade() else { return };
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.add_css_class("tt-device");
        let i = gtk::Image::from_icon_name(if input { "studio-audio-input-microphone-symbolic" } else { "studio-audio-volume-high-symbolic" });
        i.add_css_class("dim-label");
        row.append(&i);
        let key = label(if input { tr("tt.input") } else { tr("tt.output") }, &["tt-device-key"]);
        key.set_wrap(false);
        row.append(&key);
        if devs.len() > 1 {
            let names: Vec<&str> = devs.iter().map(|d| d.desc.as_str()).collect();
            let dd = gtk::DropDown::from_strings(&names);
            dd.set_hexpand(true);
            dd.set_halign(gtk::Align::Start);
            dd.add_css_class("tt-picker");
            row.append(&dd);
            r.picker.replace(Some(dd));
        } else {
            let l = label(devs.first().map(|d| d.desc.as_str()).unwrap_or(tr("tt.default_device")), &["tt-device-name"]);
            row.append(&l);
        }
        r.devices.replace(devs);
        holder.prepend(&row);
    });
}

fn chosen_device(r: &TRow) -> Option<String> {
    let devs = r.devices.borrow();
    let i = r.picker.borrow().as_ref().map(|d| d.selected() as usize).unwrap_or(0);
    devs.get(i).map(|d| d.name.clone())
}

// ---------------------------------------------------------------- sound: speakers

fn speakers_setup(st: &Rc<Studio>, r: &Rc<TRow>) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let sides = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    sides.add_css_class("tt-sides");
    sides.set_homogeneous(true);
    // left and right as you face the screen: kept in that order in Arabic too
    sides.set_direction(gtk::TextDirection::Ltr);
    let status = note(tr("tt.speakers_hint"));
    for (side, key, icon) in [(Side::Left, "tt.left", "studio-go-previous-symbolic"), (Side::Both, "tt.both", "studio-audio-volume-high-symbolic"), (Side::Right, "tt.right", "studio-go-next-symbolic")] {
        let bt = gtk::Button::new();
        bt.add_css_class("tt-side");
        let c = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let i = gtk::Image::from_icon_name(icon);
        i.set_pixel_size(20);
        c.append(&i);
        let l = gtk::Label::new(Some(tr_dyn("tt", key.trim_start_matches("tt."), "")));
        c.append(&l);
        bt.set_child(Some(&c));
        let (w, wr, status, sides2) = (Rc::downgrade(st), Rc::downgrade(r), status.clone(), sides.clone());
        bt.connect_clicked(move |_| {
            let (Some(st), Some(r)) = (w.upgrade(), wr.upgrade()) else { return };
            play_side(&st, &r, side, &status, &sides2);
        });
        sides.append(&bt);
    }
    force_ltr(&sides);
    b.append(&sides);
    b.append(&status);
    device_picker(st, r, false, &b);
    r.fixed.replace(Some(b.clone().upcast()));
    r.add(&b);
}

fn play_side(st: &Rc<Studio>, r: &Rc<TRow>, side: Side, status: &gtk::Label, sides: &gtk::Box) {
    let run = r.begin(true);
    sides.set_sensitive(false);
    status.set_label(match side {
        Side::Left => tr("tt.playing_left"),
        Side::Right => tr("tt.playing_right"),
        Side::Both => tr("tt.playing_both"),
    });
    let dev = chosen_device(r);
    let (status, sides) = (status.clone(), sides.clone());
    let res: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));
    let res2 = res.clone();
    work(
        st,
        r,
        move |tx: async_channel::Sender<bool>| {
            let ok = if fake() {
                run.nap(900)
            } else {
                match tt::speaker_sample(side).ok().and_then(|f| tt::play_cmd(&f, dev.as_deref())) {
                    Some(c) => run.spawn(c, false).is_ok() && run.wait(),
                    None => false,
                }
            };
            let _ = tx.send_blocking(ok);
        },
        move |_, ok| res2.set(Some(ok)),
        move |r| {
            sides.set_sensitive(true);
            let stopped = !r.running();
            match res.get() {
                Some(true) => {
                    status.set_label(match side {
                        Side::Left => tr("tt.heard_left"),
                        Side::Right => tr("tt.heard_right"),
                        Side::Both => tr("tt.heard_both"),
                    });
                    r.finish(None, "");
                }
                _ if stopped => {
                    status.set_label(tr("tt.speakers_hint"));
                    r.finish(None, "");
                }
                _ => {
                    status.set_label(tr("tt.play_failed"));
                    r.finish(Some(Level::Fail), tr("ts.lv_fail"));
                }
            }
        },
    );
}

// ---------------------------------------------------------------- sound: microphone

fn mic_setup(st: &Rc<Studio>, r: &Rc<TRow>) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.append(&note(tr("tt.mic_hint")));
    device_picker(st, r, true, &b);
    r.fixed.replace(Some(b.clone().upcast()));
    r.add(&b);
}

pub(super) enum Mic {
    Level(f32, f64),
    Playing,
    Done(f32),
    Failed(String),
}

pub(super) const MIC_SECS: f64 = 5.0;

fn mic_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    // the sound server lists no input at all (monitors of outputs do not count)
    if r.devices.borrow().is_empty() && !fake() && tt::have("pactl") {
        r.add(&line(Level::Warn, tr("tt.mic_none")));
        r.finish(Some(Level::Warn), tr("ts.lv_warn"));
        return;
    }
    let dev = chosen_device(r);
    if let Some(p) = r.picker.borrow().as_ref() {
        p.set_sensitive(false);
    }
    let m = meter();
    let (fig, val, cap) = figure(&widgets::ltr(&format!("{} dB", -60)), tr("tt.mic_listening"));
    let mb = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    mb.append(&fig);
    mb.append(&m);
    r.add(&mb);
    let pb = progress();
    r.add(&pb);
    let out: Rc<RefCell<Option<f32>>> = Rc::new(RefCell::new(None));
    let err: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let (out2, err2) = (out.clone(), err.clone());
    let (m2, val2, cap2, pb2) = (m.clone(), val.clone(), cap.clone(), pb.clone());
    work(
        st,
        r,
        move |tx: async_channel::Sender<Mic>| {
            let res = mic_worker(&run, dev.as_deref(), &tx);
            let _ = tx.send_blocking(match res {
                Ok(p) => Mic::Done(p),
                Err(e) => Mic::Failed(e),
            });
        },
        move |_, msg| match msg {
            Mic::Level(db, t) => {
                m2.set_value(tt::meter(db));
                val2.set_label(&widgets::ltr(&format!("{db:.0} dB")));
                pb2.set_fraction(t / MIC_SECS);
            }
            Mic::Playing => {
                m2.set_value(0.0);
                cap2.set_label(tr("tt.mic_playing"));
                pb2.set_visible(false);
            }
            Mic::Done(p) => *out2.borrow_mut() = Some(p),
            Mic::Failed(e) => *err2.borrow_mut() = Some(e),
        },
        move |r| {
            if let Some(p) = r.picker.borrow().as_ref() {
                p.set_sensitive(true);
            }
            pb.set_visible(false);
            let stopped = !r.running();
            if let Some(e) = err.borrow().clone() {
                if stopped && e == "stopped" {
                    r.clear_body();
                    r.finish(None, "");
                    return;
                }
                r.add(&line(Level::Fail, tr("tt.mic_failed")));
                r.add(&details(&e));
                r.finish(Some(Level::Fail), tr("ts.lv_fail"));
                return;
            }
            let Some(peak) = *out.borrow() else {
                r.finish(None, "");
                return;
            };
            cap.set_label(tr("tt.mic_loudest"));
            val.set_label(&widgets::ltr(&format!("{peak:.0} dB")));
            m.set_value(tt::meter(peak));
            let (lv, text, word) = match tt::mic_verdict(peak) {
                "heard" => (Level::Ok, tr("tt.mic_heard"), tr("ts.lv_ok")),
                "quiet" => (Level::Warn, tr("tt.mic_quiet"), tr("ts.lv_warn")),
                _ => (Level::Fail, tr("tt.mic_silent"), tr("ts.lv_fail")),
            };
            r.add(&line(lv, text));
            r.finish(Some(lv), word);
        },
    );
}

/// Record MIC_SECS seconds (the level sent ~30 times a second), then play it back. The loudest
/// moment in dBFS.
pub(super) fn mic_worker(run: &Run, dev: Option<&str>, tx: &async_channel::Sender<Mic>) -> Result<f32, String> {
    let block = (tt::REC_RATE / 30) as usize;
    let total = (tt::REC_RATE as f64 * MIC_SECS) as usize;
    let mut all: Vec<i16> = Vec::with_capacity(total);
    let mut peak = -96f32;
    if fake() {
        let mut i = 0usize;
        while all.len() < total {
            if !run.nap(33) {
                return Err("stopped".into());
            }
            let a = (((i as f32) * 0.21).sin().abs() * 0.6 + 0.05) * 32767.0 * if (i / 20) % 3 == 2 { 0.05 } else { 1.0 };
            let s: Vec<i16> = (0..block).map(|k| (((k as f32) * 0.3).sin() * a) as i16).collect();
            let db = tt::peak_db(&s);
            peak = peak.max(db);
            all.extend(s);
            let _ = tx.send_blocking(Mic::Level(db, all.len() as f64 / tt::REC_RATE as f64));
            i += 1;
        }
        let _ = tx.send_blocking(Mic::Playing);
        run.nap(1500);
        return Ok(peak);
    }
    let cmd = tt::record_cmd(dev).ok_or_else(|| tr("tt.no_recorder").to_string())?;
    let mut so = run.spawn(cmd, true)?.ok_or("no output")?;
    let mut buf = vec![0u8; block * 2];
    while all.len() < total {
        if run.stopped() {
            run.reap();
            return Err("stopped".into());
        }
        if so.read_exact(&mut buf).is_err() {
            run.reap();
            return Err(if run.stopped() { "stopped".into() } else { tr("tt.mic_no_stream").to_string() });
        }
        let s: Vec<i16> = buf.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
        let db = tt::peak_db(&s);
        peak = peak.max(db);
        all.extend_from_slice(&s);
        let _ = tx.send_blocking(Mic::Level(db, all.len() as f64 / tt::REC_RATE as f64));
    }
    run.reap();
    // play it back on the default output
    let f = tt::cache_dir().join("mic-test.wav");
    std::fs::write(&f, tt::write_wav(tt::REC_RATE, 1, &all)).map_err(|e| e.to_string())?;
    let _ = tx.send_blocking(Mic::Playing);
    if let Some(c) = tt::play_cmd(&f, None) {
        if run.spawn(c, false).is_ok() {
            run.wait();
        }
    }
    let _ = std::fs::remove_file(&f);
    if run.stopped() {
        return Err("stopped".into());
    }
    Ok(peak)
}

// ---------------------------------------------------------------- network: latency

fn latency_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    let (f1, v1, c1) = figure("…", tr("tt.router"));
    let (f2, v2, c2) = figure("…", tr("tt.internet"));
    r.add(&figures(&[&f1, &f2]));
    type Res = (Option<String>, Option<tt::Ping>, Option<tt::Ping>, String);
    let res: Rc<RefCell<Option<Res>>> = Rc::new(RefCell::new(None));
    let res2 = res.clone();
    work(
        st,
        r,
        move |tx: async_channel::Sender<Res>| {
            let out = if fake() {
                run.nap(1200);
                let p = |avg: f64, rec: u32| tt::Ping { sent: 10, received: rec, min_ms: Some(avg * 0.7), avg_ms: Some(avg), max_ms: Some(avg * 1.8), mdev_ms: Some(avg * 0.2) };
                (Some("192.168.1.1".to_string()), Some(p(2.4, 10)), Some(p(18.3, 10)), "fake".to_string())
            } else {
                let gw = tt::gateway();
                let g2 = gw.clone();
                let h = std::thread::spawn(move || g2.map(|g| tt::ping(&g, 10)));
                let (inet, raw2) = tt::ping(tt::PING_INTERNET, 10);
                let (router, raw1) = h.join().ok().flatten().unwrap_or((None, String::new()));
                (gw, router, inet, format!("{raw1}\n{raw2}"))
            };
            if !run.stopped() {
                let _ = tx.send_blocking(out);
            }
        },
        move |_, m| *res2.borrow_mut() = Some(m),
        move |r| {
            let Some((gw, router, inet, raw)) = res.borrow_mut().take() else {
                r.clear_body();
                r.finish(None, "");
                return;
            };
            let mut worst = Level::Ok;
            let mut say = |v: &gtk::Label, c: &gtk::Label, p: Option<&tt::Ping>, what: &str, slow: f64| -> Level {
                let lv = match p {
                    Some(p) if p.received == 0 || p.avg_ms.is_none() => {
                        v.set_label(tr("tt.no_reply"));
                        Level::Fail
                    }
                    Some(p) => {
                        let avg = p.avg_ms.unwrap_or(0.0);
                        v.set_label(&ms(avg));
                        let loss = p.loss_pct();
                        c.set_label(&if loss > 0 { rtl(trf("tt.lost", &[&what, &loss])) } else { what.to_string() });
                        if loss > 0 || avg > slow {
                            Level::Warn
                        } else {
                            Level::Ok
                        }
                    }
                    None => {
                        v.set_label("—");
                        Level::Fail
                    }
                };
                if lv == Level::Fail || (lv == Level::Warn && worst == Level::Ok) {
                    worst = lv;
                }
                lv
            };
            let rl = say(&v1, &c1, router.as_ref(), &gw.clone().map(|g| format!("{} · {}", tr("tt.router"), widgets::ltr(&g))).unwrap_or_else(|| tr("tt.router").to_string()), 20.0);
            let il = say(&v2, &c2, inet.as_ref(), tr("tt.internet"), 120.0);
            let text = match (rl, il) {
                (_, Level::Ok) if gw.is_none() => tr("tt.lat_ok"),
                (Level::Ok, Level::Ok) => tr("tt.lat_ok"),
                (Level::Fail, Level::Fail) => tr("tt.lat_offline"),
                (Level::Ok, Level::Fail) => tr("tt.lat_isp"),
                (Level::Fail, _) | (Level::Warn, _) => tr("tt.lat_local"),
                _ => tr("tt.lat_slow"),
            };
            if gw.is_none() && worst == Level::Fail && il == Level::Ok {
                worst = Level::Ok;
            }
            r.add(&line(worst, text));
            r.add(&details(&raw));
            r.finish(Some(worst), word(worst));
        },
    );
}

fn word(l: Level) -> &'static str {
    match l {
        Level::Ok => tr("ts.lv_ok"),
        Level::Info => tr("ts.lv_info"),
        Level::Warn => tr("ts.lv_warn"),
        Level::Fail => tr("ts.lv_fail"),
    }
}

// ---------------------------------------------------------------- network: DNS

fn dns_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    let mut labels = BTreeMap::new();
    for n in tt::DNS_NAMES {
        let (b, l, i) = line_l(Level::Info, &format!("{}  …", widgets::ltr(n)));
        r.add(&b);
        labels.insert(*n, (l, i));
    }
    let results: Rc<RefCell<Vec<Lookup>>> = Rc::new(RefCell::new(vec![]));
    let res2 = results.clone();
    work(
        st,
        r,
        move |tx: async_channel::Sender<Lookup>| {
            for (i, n) in tt::DNS_NAMES.iter().enumerate() {
                if run.stopped() {
                    return;
                }
                let x = if fake() {
                    run.nap(300);
                    Ok(([24.0, 11.5, 9.2][i % 3], "104.16.0.1".to_string()))
                } else {
                    tt::dns_lookup(n)
                };
                let _ = tx.send_blocking((n.to_string(), x));
            }
        },
        move |_, (n, x)| {
            if let Some((l, i)) = labels.get(n.as_str()) {
                match &x {
                    Ok((t, a)) => {
                        l.set_label(&format!("{}  {}  ·  {}", widgets::ltr(&n), ms(*t), widgets::ltr(a)));
                        set_icon(i, if *t > 500.0 { Level::Warn } else { Level::Ok });
                    }
                    Err(_) => {
                        l.set_label(&rtl(trf("tt.dns_not_found", &[&widgets::ltr(&n)])));
                        set_icon(i, Level::Fail);
                    }
                }
            }
            res2.borrow_mut().push((n, x));
        },
        move |r| {
            let res = results.borrow();
            if res.len() < tt::DNS_NAMES.len() {
                r.clear_body();
                r.finish(None, "");
                return;
            }
            let fails = res.iter().filter(|x| x.1.is_err()).count();
            let slow = res.iter().any(|x| x.1.as_ref().is_ok_and(|v| v.0 > 500.0));
            let (lv, text) = if fails == res.len() {
                (Level::Fail, tr("tt.dns_fail"))
            } else if fails > 0 || slow {
                (Level::Warn, tr("tt.dns_slow"))
            } else {
                (Level::Ok, tr("tt.dns_ok"))
            };
            r.add(&line(lv, text));
            r.finish(Some(lv), word(lv));
        },
    );
}

// ---------------------------------------------------------------- network: download speed

enum Speed {
    Now(f64, f64, f64),
    End(Result<(f64, f64), String>),
}

/// Shown in the note (the URL is andalus_core::ttest::SPEED_URL).
const SPEED_HOST: &str = "speed.cloudflare.com";

fn speed_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    let (f1, v1, _) = figure("…", tr("tt.speed_now"));
    let (f2, v2, _) = figure("…", tr("tt.speed_got"));
    r.add(&figures(&[&f1, &f2]));
    let pb = progress();
    r.add(&pb);
    r.add(&note(&trf("tt.speed_note", &[&widgets::ltr(SPEED_HOST)])));
    let end: Slot<Result<(f64, f64), String>> = Rc::new(RefCell::new(None));
    let end2 = end.clone();
    let (v1b, pb2) = (v1.clone(), pb.clone());
    work(
        st,
        r,
        move |tx: async_channel::Sender<Speed>| {
            let r = speed_worker(&run, &tx);
            let _ = tx.send_blocking(Speed::End(r));
        },
        move |_, m| match m {
            Speed::Now(bps, mb, t) => {
                v1b.set_label(&mbps(bps));
                v2.set_label(&widgets::ltr(&format!("{mb:.0} MB")));
                pb2.set_fraction(t / tt::SPEED_SECS as f64);
            }
            Speed::End(x) => *end2.borrow_mut() = Some(x),
        },
        move |r| {
            pb.set_visible(false);
            match end.borrow_mut().take() {
                Some(Ok((avg, _))) => {
                    v1.set_label(&mbps(avg));
                    if let Some(c) = f1.last_child().and_downcast::<gtk::Label>() {
                        c.set_label(tr("tt.speed_avg"));
                    }
                    let (lv, text) = if avg < 5e6 { (Level::Warn, tr("tt.speed_slow")) } else { (Level::Ok, tr("tt.speed_ok")) };
                    r.add(&line(lv, text));
                    r.finish(Some(lv), word(lv));
                }
                Some(Err(e)) if e != "stopped" => {
                    r.add(&line(Level::Fail, tr("tt.speed_fail")));
                    r.add(&details(&format!("{}\n{e}", tt::SPEED_URL)));
                    r.finish(Some(Level::Fail), tr("ts.lv_fail"));
                }
                _ => {
                    r.clear_body();
                    r.finish(None, "");
                }
            }
        },
    );
}

/// Download for SPEED_SECS: (average bits/s after the first second, MB) or the error.
fn speed_worker(run: &Run, tx: &async_channel::Sender<Speed>) -> Result<(f64, f64), String> {
    let t0 = Instant::now();
    let mut total = 0usize;
    let mut last = (Instant::now(), 0usize);
    let mut ramp: Option<(Instant, usize)> = None;
    let mut so: Option<std::process::ChildStdout> = None;
    if !fake() {
        let mut c = Command::new("curl");
        // the parts one after another, all to stdout; --fail: an error page is not counted
        c.args(["-s", "-S", "-L", "--fail", "--max-time", &(tt::SPEED_SECS + 5).to_string()]);
        c.args(std::iter::repeat_n(tt::SPEED_URL, tt::SPEED_PARTS));
        so = run.spawn(c, true)?;
    }
    let mut buf = vec![0u8; 256 * 1024];
    while t0.elapsed().as_secs_f64() < tt::SPEED_SECS as f64 {
        if run.stopped() {
            run.reap();
            return Err("stopped".into());
        }
        let n = match so.as_mut() {
            Some(s) => s.read(&mut buf).map_err(|e| e.to_string())?,
            None => {
                std::thread::sleep(Duration::from_millis(20));
                (2.4e6 + 0.6e6 * (t0.elapsed().as_secs_f64() * 2.0).sin()) as usize / 50
            }
        };
        if n == 0 {
            break;
        }
        total += n;
        if ramp.is_none() && t0.elapsed() > Duration::from_secs(1) {
            ramp = Some((Instant::now(), total));
        }
        let dt = last.0.elapsed().as_secs_f64();
        if dt >= 0.25 {
            let bps = (total - last.1) as f64 * 8.0 / dt;
            last = (Instant::now(), total);
            let _ = tx.send_blocking(Speed::Now(bps, total as f64 / 1e6, t0.elapsed().as_secs_f64()));
        }
    }
    let ok_exit = {
        run.reap();
        total > 0
    };
    if !ok_exit {
        return Err(tr("tt.speed_nothing").to_string());
    }
    let avg = match ramp {
        Some((t, b)) if t.elapsed().as_secs_f64() > 1.0 => (total - b) as f64 * 8.0 / t.elapsed().as_secs_f64(),
        _ => total as f64 * 8.0 / t0.elapsed().as_secs_f64(),
    };
    Ok((avg, total as f64 / 1e6))
}

// ---------------------------------------------------------------- network: Wi-Fi signal

const WIFI_SECS: u64 = 120;

fn wifi_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    let m = meter();
    m.add_css_class("tt-signal");
    let (fig, val, cap) = figure("…", tr("tt.wifi_looking"));
    let mb = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    mb.append(&fig);
    mb.append(&m);
    r.add(&mb);
    let info = note("");
    r.add(&info);
    r.add(&note(tr("tt.wifi_hint")));
    let last: Rc<Cell<Option<i32>>> = Rc::new(Cell::new(None));
    let last2 = last.clone();
    work(
        st,
        r,
        move |tx: async_channel::Sender<Option<tt::WifiLink>>| {
            let ifs = tt::wifi_ifaces();
            let t = Instant::now();
            let mut k = 0;
            while !run.stopped() && t.elapsed() < Duration::from_secs(WIFI_SECS) {
                let l = if fake() {
                    k += 1;
                    Some(tt::WifiLink { ssid: "Home-5G".into(), signal_dbm: -58 - (k % 7), freq_mhz: Some(5180), rx_mbit: Some(816.6), tx_mbit: Some(720.6) })
                } else {
                    ifs.iter().find_map(|i| tt::wifi_link(i))
                };
                let _ = tx.send_blocking(l);
                if !run.nap(500) {
                    break;
                }
            }
        },
        move |_, l| match l {
            Some(l) => {
                let (f, w) = tt::signal_quality(l.signal_dbm);
                m.set_value(f);
                val.set_label(&widgets::ltr(&format!("{} dBm", l.signal_dbm)));
                cap.set_label(wifi_word(w));
                let band = l.freq_mhz.map(|f| if f >= 5925 { "6 GHz" } else if f >= 4900 { "5 GHz" } else { "2.4 GHz" });
                let mut parts = vec![];
                if !l.ssid.is_empty() {
                    parts.push(widgets::ltr(&l.ssid));
                }
                if let Some(b) = band {
                    parts.push(widgets::ltr(b));
                }
                if let Some(x) = l.rx_mbit {
                    parts.push(trf("tt.wifi_rate", &[&widgets::ltr(&format!("{x:.0} Mbit/s"))]));
                }
                info.set_label(&rtl(parts.join("  ·  ")));
                last2.set(Some(l.signal_dbm));
            }
            None => {
                m.set_value(0.0);
                val.set_label("—");
                cap.set_label(tr("tt.wifi_none"));
                last2.set(None);
            }
        },
        move |r| match last.get() {
            Some(d) => {
                let w = tt::signal_quality(d).1;
                let lv = match w {
                    "excellent" | "good" => Level::Ok,
                    "fair" => Level::Info,
                    _ => Level::Warn,
                };
                r.finish(Some(lv), wifi_word(w));
            }
            None => r.finish(Some(Level::Warn), tr("tt.wifi_none")),
        },
    );
}

fn wifi_word(w: &str) -> &'static str {
    match w {
        "excellent" => tr("tt.sig_excellent"),
        "good" => tr("tt.sig_good"),
        "fair" => tr("tt.sig_fair"),
        _ => tr("tt.sig_weak"),
    }
}

// ---------------------------------------------------------------- Bluetooth scan

enum Bt {
    Off,
    Found(String, String),
    Tick(f64),
    Raw(String),
}

const BT_SECS: u64 = 12;

fn bt_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    let pb = progress();
    r.add(&pb);
    let found = gtk::Box::new(gtk::Orientation::Vertical, 4);
    found.add_css_class("tt-found");
    r.add(&found);
    let seen: Rc<RefCell<BTreeSet<String>>> = Rc::new(RefCell::new(BTreeSet::new()));
    let off = Rc::new(Cell::new(false));
    let raw = Rc::new(RefCell::new(String::new()));
    let (seen2, off2, raw2, pb2, found2) = (seen.clone(), off.clone(), raw.clone(), pb.clone(), found.clone());
    work(
        st,
        r,
        move |tx: async_channel::Sender<Bt>| {
            if fake() {
                for (i, (m, n)) in [("AA:BB:CC:11:22:33", "WH-1000XM4"), ("AA:BB:CC:44:55:66", "Xbox Wireless Controller"), ("AA:BB:CC:77:88:99", "AA:BB:CC:77:88:99")].iter().enumerate() {
                    if !run.nap(500) {
                        return;
                    }
                    let _ = tx.send_blocking(Bt::Found(m.to_string(), n.to_string()));
                    let _ = tx.send_blocking(Bt::Tick((i + 1) as f64 / 3.0));
                }
                return;
            }
            let show = Command::new("bluetoothctl").arg("show").stdin(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
            if tt::parse_bt_powered(&show) != Some(true) {
                let _ = tx.send_blocking(Bt::Raw(show));
                let _ = tx.send_blocking(Bt::Off);
                return;
            }
            // known names (paired devices show as "[CHG] … RSSI" when they are near)
            let known: BTreeMap<String, String> = Command::new("bluetoothctl")
                .arg("devices")
                .stdin(Stdio::null())
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).lines().filter_map(tt::parse_bt_device).collect())
                .unwrap_or_default();
            let mut c = Command::new("bluetoothctl");
            c.args(["--timeout", &BT_SECS.to_string(), "scan", "on"]);
            let Ok(Some(so)) = run.spawn(c, true) else {
                let _ = tx.send_blocking(Bt::Raw("bluetoothctl could not start".into()));
                return;
            };
            let t = Instant::now();
            let (ltx, lrx) = std::sync::mpsc::channel::<String>();
            std::thread::spawn(move || {
                use std::io::BufRead;
                for l in std::io::BufReader::new(so).lines().map_while(Result::ok) {
                    if ltx.send(l).is_err() {
                        break;
                    }
                }
            });
            loop {
                if run.stopped() {
                    break;
                }
                match lrx.recv_timeout(Duration::from_millis(250)) {
                    Ok(l) => {
                        let _ = tx.send_blocking(Bt::Raw(tt::strip_ansi(&l)));
                        if let Some((m, n)) = tt::parse_bt_device(&l) {
                            let _ = tx.send_blocking(Bt::Found(m, n));
                        } else if let Some(m) = tt::parse_bt_seen(&l) {
                            let n = known.get(&m).cloned().unwrap_or_else(|| m.clone());
                            let _ = tx.send_blocking(Bt::Found(m, n));
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => break,
                }
                let _ = tx.send_blocking(Bt::Tick(t.elapsed().as_secs_f64() / BT_SECS as f64));
            }
            run.reap();
        },
        move |_, m| match m {
            Bt::Off => off2.set(true),
            Bt::Tick(f) => pb2.set_fraction(f.min(1.0)),
            Bt::Raw(l) => {
                let mut r = raw2.borrow_mut();
                r.push_str(&l);
                r.push('\n');
            }
            Bt::Found(mac, name) => {
                if seen2.borrow_mut().insert(mac.clone()) {
                    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                    b.add_css_class("tt-line");
                    let i = gtk::Image::from_icon_name("studio-bluetooth-symbolic");
                    i.add_css_class("dim-label");
                    b.append(&i);
                    let nl = label(&widgets::ltr(&name), &["tt-line-text"]);
                    nl.set_hexpand(true);
                    b.append(&nl);
                    if name != mac {
                        let ml = label(&widgets::ltr(&mac), &["tt-dim", "mono"]);
                        ml.set_wrap(false);
                        b.append(&ml);
                    }
                    found2.append(&b);
                }
            }
        },
        move |r| {
            pb.set_visible(false);
            if off.get() {
                r.add(&line(Level::Warn, tr("tt.bt_off")));
                r.finish(Some(Level::Warn), tr("ts.lv_warn"));
                return;
            }
            let n = seen.borrow().len();
            let (lv, text) = if n == 0 { (Level::Info, tr("tt.bt_none").to_string()) } else { (Level::Ok, trn("tt.bt_found", n, &[])) };
            found.prepend(&line(lv, &text));
            if !raw.borrow().trim().is_empty() {
                r.add(&details(&raw.borrow()));
            }
            r.finish(Some(lv), word(lv));
        },
    );
}

// ---------------------------------------------------------------- display: frame rate

/// The moving bars of the frame-rate test, drawn from the frame clock's time (a dropped frame
/// shows as a jump).
fn fps_area(height: i32) -> (gtk::DrawingArea, Rc<Cell<f64>>) {
    let a = gtk::DrawingArea::new();
    a.add_css_class("tt-fps-area");
    a.set_content_height(height);
    a.set_hexpand(true);
    let t = Rc::new(Cell::new(0.0f64));
    let t2 = t.clone();
    a.set_draw_func(move |w, cr, width, height| {
        let fg = w.color();
        let (wf, hf) = (width as f64, height as f64);
        let x = (t2.get() * 0.5).fract();
        // a column of blocks sweeping across, with fading trails
        let bw = (wf / 14.0).max(18.0);
        for k in 0..6 {
            let xx = ((x - k as f64 * 0.012).rem_euclid(1.0)) * (wf + bw) - bw;
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, if k == 0 { 0.9 } else { 0.12 });
            cr.rectangle(xx, 0.0, bw, hf);
            let _ = cr.fill();
        }
        // a ticking line under it: every frame one step
        cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.35);
        for i in 0..60 {
            let xx = i as f64 * wf / 60.0;
            cr.rectangle(xx, hf - 4.0, 1.0, 4.0);
        }
        let _ = cr.fill();
    });
    (a, t)
}

/// Frame statistics over a window of frames: (fps, spread of the frame times in ms).
#[derive(Default)]
struct Frames {
    times: Vec<i64>,
}

impl Frames {
    fn push(&mut self, us: i64) {
        self.times.push(us);
        if self.times.len() > 600 {
            self.times.drain(..300);
        }
    }

    fn stats(&self, last: usize) -> Option<(f64, f64)> {
        let t = &self.times[self.times.len().saturating_sub(last + 1)..];
        if t.len() < 10 {
            return None;
        }
        let d: Vec<f64> = t.windows(2).map(|w| (w[1] - w[0]) as f64 / 1000.0).collect();
        let mean = d.iter().sum::<f64>() / d.len() as f64;
        let var = d.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / d.len() as f64;
        Some((1000.0 / mean, var.sqrt()))
    }
}

fn refresh_hz(w: &impl IsA<gtk::Widget>) -> Option<f64> {
    let surf = w.native()?.surface()?;
    let m = surf.display().monitor_at_surface(&surf)?;
    let r = m.refresh_rate();
    (r > 0).then_some(r as f64 / 1000.0)
}

const FPS_SECS: f64 = 6.0;

fn fps_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    r.begin(false);
    let (area, t) = fps_area(110);
    r.add(&area);
    let (f1, v1, _) = figure("…", tr("tt.fps_drawn"));
    let (f2, v2, _) = figure("…", tr("tt.fps_screen"));
    let (f3, v3, _) = figure("…", tr("tt.fps_steady"));
    r.add(&figures(&[&f1, &f2, &f3]));
    let full = widgets::pill_button(tr("tt.fullscreen"), false);
    full.set_halign(gtk::Align::Start);
    let ws = Rc::downgrade(st);
    full.connect_clicked(move |_| {
        if let Some(st) = ws.upgrade() {
            fps_fullscreen(&st);
        }
    });
    r.add(&full);
    let frames = Rc::new(RefCell::new(Frames::default()));
    let start: Rc<Cell<Option<i64>>> = Rc::new(Cell::new(None));
    let last_ui = Rc::new(Cell::new(0i64));
    let wr = Rc::downgrade(r);
    let id = area.add_tick_callback(move |a, clock| {
        let now = clock.frame_time();
        let s0 = start.get().unwrap_or(now);
        start.set(Some(s0));
        t.set((now - s0) as f64 / 1e6);
        frames.borrow_mut().push(now);
        a.queue_draw();
        // the figures 4 times a second
        if now - last_ui.get() > 250_000 {
            last_ui.set(now);
            let hz = refresh_hz(a);
            if let Some((fps, jit)) = frames.borrow().stats(60) {
                v1.set_label(&widgets::ltr(&format!("{fps:.0} fps")));
                v3.set_label(&widgets::ltr(&format!("± {jit:.1} ms")));
            }
            v2.set_label(&hz.map(|h| widgets::ltr(&format!("{h:.0} Hz"))).unwrap_or_else(|| "—".into()));
        }
        if (now - s0) as f64 / 1e6 >= FPS_SECS {
            if let Some(r) = wr.upgrade() {
                let st = frames.borrow().stats(usize::MAX / 2);
                fps_verdict(&r, st, refresh_hz(a));
            }
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
    // Stop (or leaving the area) ends the ticks
    let id = Rc::new(RefCell::new(Some(id)));
    let wr = Rc::downgrade(r);
    r.cleanup.borrow_mut().push(Box::new(move || {
        if let Some(i) = id.borrow_mut().take() {
            i.remove();
        }
        // a stop by the user: back to the start state (the verdict path has no run left)
        if let Some(r) = wr.upgrade() {
            glib::idle_add_local_once(move || {
                if !r.running() && r.state.first_child().is_some_and(|c| c.is::<gtk::Box>()) {
                    r.clear_body();
                    r.finish(None, "");
                }
            });
        }
    }));
    // keeps the Studio "busy" (the screenshot hook waits) only for the first run's length
    let _ = st;
}

fn fps_verdict(r: &Rc<TRow>, st: Option<(f64, f64)>, hz: Option<f64>) {
    let Some((fps, jit)) = st else {
        r.finish(None, "");
        return;
    };
    // the run is over: drop the tick before finish() runs the cleanup
    r.cleanup.borrow_mut().clear();
    let (lv, text) = match hz {
        Some(h) if fps >= h * 0.9 && jit < 3.0 => (Level::Ok, trf("tt.fps_ok", &[&widgets::ltr(&format!("{fps:.0}"))])),
        Some(h) if fps >= h * 0.9 => (Level::Info, tr("tt.fps_jitter").to_string()),
        Some(_) => (Level::Warn, trf("tt.fps_low", &[&widgets::ltr(&format!("{fps:.0}"))])),
        None => (Level::Info, trf("tt.fps_ok", &[&widgets::ltr(&format!("{fps:.0}"))])),
    };
    r.add(&line(lv, &text));
    r.finish(Some(lv), word(lv));
}

/// A window over the whole screen (Esc or a click closes it): the frame-rate bars or colours.
fn full_window(st: &Rc<Studio>) -> gtk::Window {
    let w = gtk::Window::new();
    w.set_transient_for(Some(&st.win));
    w.set_modal(true);
    w.set_decorated(false);
    w.add_css_class("tt-full");
    w.fullscreen();
    let k = gtk::EventControllerKey::new();
    let w2 = w.clone();
    k.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            w2.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    w.add_controller(k);
    w
}

fn fps_fullscreen(st: &Rc<Studio>) {
    let w = full_window(st);
    let ov = gtk::Overlay::new();
    let (area, t) = fps_area(200);
    area.set_vexpand(true);
    ov.set_child(Some(&area));
    let l = gtk::Label::new(None);
    l.add_css_class("tt-full-figure");
    l.set_halign(gtk::Align::Center);
    l.set_valign(gtk::Align::Center);
    ov.add_overlay(&l);
    let hint = gtk::Label::new(Some(tr("tt.full_hint")));
    hint.add_css_class("tt-full-hint");
    hint.set_halign(gtk::Align::Center);
    hint.set_valign(gtk::Align::End);
    hint.set_margin_bottom(28);
    ov.add_overlay(&hint);
    w.set_child(Some(&ov));
    let g = gtk::GestureClick::new();
    let w2 = w.clone();
    g.connect_released(move |_, _, _, _| w2.close());
    w.add_controller(g);
    let frames = RefCell::new(Frames::default());
    let start = Cell::new(None::<i64>);
    let last = Cell::new(0i64);
    area.add_tick_callback(move |a, clock| {
        let now = clock.frame_time();
        let s0 = start.get().unwrap_or(now);
        start.set(Some(s0));
        t.set((now - s0) as f64 / 1e6);
        frames.borrow_mut().push(now);
        a.queue_draw();
        if now - last.get() > 250_000 {
            last.set(now);
            if let Some((fps, jit)) = frames.borrow().stats(120) {
                let hz = refresh_hz(a).map(|h| format!(" / {h:.0} Hz")).unwrap_or_default();
                l.set_label(&widgets::ltr(&format!("{fps:.0} fps{hz}   ± {jit:.1} ms")));
            }
        }
        glib::ControlFlow::Continue
    });
    w.present();
}

// ---------------------------------------------------------------- display: solid colours

/// Black, white, red, green, blue, grey.
const COLOURS: &[(f64, f64, f64)] = &[(0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (0.5, 0.5, 0.5)];

fn colors_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    r.begin(false);
    r.add(&note(tr("tt.colors_running")));
    let w = full_window(st);
    let i = Rc::new(Cell::new(0usize));
    let area = gtk::DrawingArea::new();
    let i2 = i.clone();
    area.set_draw_func(move |_, cr, _, _| {
        let (r, g, b) = COLOURS[i2.get() % COLOURS.len()];
        cr.set_source_rgb(r, g, b);
        let _ = cr.paint();
    });
    let ov = gtk::Overlay::new();
    ov.set_child(Some(&area));
    let hint = gtk::Label::new(Some(tr("tt.colors_hint")));
    hint.add_css_class("tt-full-hint");
    hint.set_halign(gtk::Align::Center);
    hint.set_valign(gtk::Align::End);
    hint.set_margin_bottom(28);
    ov.add_overlay(&hint);
    w.set_child(Some(&ov));
    // the hint goes after a few seconds: it would hide pixels
    let hw = hint.downgrade();
    glib::timeout_add_local_once(Duration::from_secs(4), move || {
        if let Some(h) = hw.upgrade() {
            h.set_visible(false);
        }
    });
    let next = {
        let (i, area, w) = (i.clone(), area.clone(), w.clone());
        Rc::new(move || {
            if i.get() + 1 >= COLOURS.len() {
                w.close();
            } else {
                i.set(i.get() + 1);
                area.queue_draw();
            }
        })
    };
    let g = gtk::GestureClick::new();
    let n2 = next.clone();
    g.connect_released(move |_, _, _, _| n2());
    w.add_controller(g);
    let k = gtk::EventControllerKey::new();
    let n3 = next.clone();
    k.connect_key_pressed(move |_, key, _, _| {
        use gtk::gdk::Key;
        if matches!(key, Key::space | Key::Right | Key::Left | Key::Return | Key::KP_Enter) {
            n3();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    w.add_controller(k);
    let wr = Rc::downgrade(r);
    let i4 = i.clone();
    w.connect_close_request(move |_| {
        if let Some(r) = wr.upgrade() {
            r.cleanup.borrow_mut().clear();
            r.clear_body();
            let seen = i4.get() + 1;
            r.add(&line(Level::Info, &trf("tt.colors_done", &[&seen, &COLOURS.len()])));
            r.finish(None, "");
        }
        glib::Propagation::Proceed
    });
    let w2 = w.clone();
    r.cleanup.borrow_mut().push(Box::new(move || w2.close()));
    w.present();
    let _ = st;
}

// ---------------------------------------------------------------- games: Vulkan

fn vulkan_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    let res: Slot<(Vec<tt::VkGpu>, String)> = Rc::new(RefCell::new(None));
    let res2 = res.clone();
    work(
        st,
        r,
        move |tx: async_channel::Sender<(Vec<tt::VkGpu>, String)>| {
            let raw = if fake() {
                run.nap(600);
                "Devices:\n========\nGPU0:\n\tapiVersion = 1.4.363\n\tdeviceType = PHYSICAL_DEVICE_TYPE_DISCRETE_GPU\n\tdeviceName = AMD Radeon RX 9070 XT (RADV GFX1201)\n\tdriverInfo = Mesa 26.3.2\nGPU1:\n\tapiVersion = 1.4.318\n\tdeviceType = PHYSICAL_DEVICE_TYPE_CPU\n\tdeviceName = llvmpipe (LLVM 21.1.0, 256 bits)\n\tdriverName = llvmpipe\n".to_string()
            } else {
                Command::new("vulkaninfo")
                    .arg("--summary")
                    .stdin(Stdio::null())
                    .output()
                    .map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
                    .unwrap_or_else(|e| format!("vulkaninfo: {e}"))
            };
            if !run.stopped() {
                let _ = tx.send_blocking((tt::parse_vulkan(&raw), raw));
            }
        },
        move |_, m| *res2.borrow_mut() = Some(m),
        move |r| {
            let Some((gpus, raw)) = res.borrow_mut().take() else {
                r.finish(None, "");
                return;
            };
            for g in &gpus {
                let kind = match g.kind.as_str() {
                    "discrete" => tr("tt.vk_discrete"),
                    "integrated" => tr("tt.vk_integrated"),
                    "cpu" => tr("tt.vk_cpu"),
                    _ => tr("tt.vk_other"),
                };
                let lv = if g.kind == "cpu" { Level::Info } else { Level::Ok };
                let (b, _, _) = line_l(lv, &format!("{}  ·  {}", widgets::ltr(&g.name), kind));
                let sub = label(&widgets::ltr(&format!("Vulkan {}  ·  {}", g.api, g.driver)), &["tt-dim"]);
                if let Some(t) = b.last_child() {
                    b.remove(&t);
                    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
                    v.set_hexpand(true);
                    v.append(&t);
                    v.append(&sub);
                    b.append(&v);
                }
                r.add(&b);
            }
            let real = gpus.iter().any(|g| g.kind != "cpu");
            let (lv, text) = match (gpus.is_empty(), real) {
                (true, _) => (Level::Fail, tr("tt.vk_none")),
                (false, false) => (Level::Warn, tr("tt.vk_soft")),
                _ => (Level::Ok, tr("tt.vk_ok")),
            };
            r.add(&line(lv, text));
            r.add(&details(&raw));
            r.finish(Some(lv), word(lv));
        },
    );
}

// ---------------------------------------------------------------- games: vkcube

fn vkcube_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    r.add(&note(tr("tt.vkcube_running")));
    let res = Rc::new(Cell::new(None::<bool>));
    let res2 = res.clone();
    work(
        st,
        r,
        move |tx: async_channel::Sender<bool>| {
            let ok = if fake() {
                run.nap(1500)
            } else {
                // about five seconds at 60 frames a second, then it closes by itself
                let mut c = Command::new("vkcube");
                c.args(["--c", "300"]);
                run.spawn(c, false).is_ok() && run.wait()
            };
            if !run.stopped() {
                let _ = tx.send_blocking(ok);
            }
        },
        move |_, ok| res2.set(Some(ok)),
        move |r| {
            r.clear_body();
            match res.get() {
                Some(true) => {
                    r.add(&line(Level::Ok, tr("tt.vkcube_ok")));
                    r.finish(Some(Level::Ok), tr("ts.lv_ok"));
                }
                Some(false) => {
                    r.add(&line(Level::Fail, tr("tt.vkcube_fail")));
                    r.finish(Some(Level::Fail), tr("ts.lv_fail"));
                }
                None => r.finish(None, ""),
            }
        },
    );
}

// ---------------------------------------------------------------- games: controller

#[derive(Clone, Default)]
struct PadState {
    down: BTreeSet<u16>,
    /// LX LY LT RX RY RT (Z and RZ: 0..1), HAT X, HAT Y
    axes: [f64; 8],
}

enum PadMsg {
    Which(String),
    State(PadState),
    None,
    Denied(String),
    Gone,
}

const PAD_BUTTONS: &[u16] = &[0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13a, 0x13b, 0x13c, 0x13d, 0x13e];

fn pad_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    // the picture: two sticks, two triggers, the buttons as keycaps
    let pic = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    pic.add_css_class("tt-pad");
    pic.set_direction(gtk::TextDirection::Ltr);
    let state = Rc::new(RefCell::new(PadState::default()));
    let stick = |ax: usize, ay: usize, name: &str| {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let a = gtk::DrawingArea::new();
        a.set_content_width(84);
        a.set_content_height(84);
        let s = state.clone();
        a.set_draw_func(move |w, cr, wd, ht| {
            let fg = w.color();
            let (cx, cy, rad) = (wd as f64 / 2.0, ht as f64 / 2.0, wd.min(ht) as f64 / 2.0 - 3.0);
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.25);
            cr.set_line_width(1.5);
            cr.arc(cx, cy, rad, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
            cr.move_to(cx - rad, cy);
            cr.line_to(cx + rad, cy);
            cr.move_to(cx, cy - rad);
            cr.line_to(cx, cy + rad);
            let _ = cr.stroke();
            let st = s.borrow();
            let (x, y) = (st.axes[ax].clamp(-1.0, 1.0), st.axes[ay].clamp(-1.0, 1.0));
            cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 0.95);
            cr.arc(cx + x * (rad - 7.0), cy + y * (rad - 7.0), 7.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        });
        v.append(&a);
        let l = gtk::Label::new(Some(name));
        l.add_css_class("tt-dim");
        v.append(&l);
        (v, a)
    };
    let (ls, la) = stick(0, 1, tr("tt.pad_left"));
    let (rs, ra) = stick(3, 4, tr("tt.pad_right"));
    let trig = gtk::Box::new(gtk::Orientation::Vertical, 8);
    trig.set_valign(gtk::Align::Center);
    trig.set_hexpand(true);
    let tbar = |n: &str| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let l = gtk::Label::new(Some(n));
        l.add_css_class("tt-key");
        l.set_width_chars(3);
        b.append(&l);
        let m = meter();
        b.append(&m);
        (b, m)
    };
    let (lt, ltm) = tbar("LT");
    let (rt, rtm) = tbar("RT");
    trig.append(&lt);
    trig.append(&rt);
    let keys = gtk::FlowBox::new();
    keys.set_selection_mode(gtk::SelectionMode::None);
    keys.set_max_children_per_line(6);
    keys.set_min_children_per_line(4);
    keys.set_row_spacing(6);
    keys.set_column_spacing(6);
    let mut caps: BTreeMap<u16, gtk::Label> = BTreeMap::new();
    for &c in PAD_BUTTONS {
        let l = gtk::Label::new(tt::pad_button(c));
        l.add_css_class("tt-key");
        keys.append(&l);
        caps.insert(c, l);
    }
    trig.append(&keys);
    // the d-pad as the cross it is, under the left stick (where a pad has it)
    let dpad = gtk::Grid::new();
    dpad.add_css_class("tt-dpad");
    dpad.set_row_spacing(3);
    dpad.set_column_spacing(3);
    dpad.set_halign(gtk::Align::Center);
    dpad.set_margin_top(8);
    for (c, x, y) in [(0x220u16, 1, 0), (0x222, 0, 1), (0x223, 2, 1), (0x221, 1, 2)] {
        let l = gtk::Label::new(tt::pad_button(c));
        l.add_css_class("tt-key");
        dpad.attach(&l, x, y, 1, 1);
        caps.insert(c, l);
    }
    ls.append(&dpad);
    pic.append(&ls);
    pic.append(&trig);
    pic.append(&rs);
    force_ltr(&pic);
    let name = note(tr("tt.pad_looking"));
    r.add(&name);
    r.add(&pic);
    pic.set_visible(false);
    let tested: Rc<RefCell<BTreeSet<u16>>> = Rc::new(RefCell::new(BTreeSet::new()));
    let end = Rc::new(RefCell::new(None::<PadMsg>));
    let end2 = end.clone();
    let (name2, pic2) = (name.clone(), pic.clone());
    work(
        st,
        r,
        move |tx: async_channel::Sender<PadMsg>| pad_worker(&run, &tx),
        move |_, m| match m {
            PadMsg::Which(n) => {
                name2.set_label(&rtl(trf("tt.pad_which", &[&widgets::ltr(&n)])));
                pic2.set_visible(true);
            }
            PadMsg::State(s) => {
                for (c, l) in &caps {
                    // the d-pad as buttons or as the hat
                    let hat = match c {
                        0x220 => s.axes[7] < -0.5,
                        0x221 => s.axes[7] > 0.5,
                        0x222 => s.axes[6] < -0.5,
                        0x223 => s.axes[6] > 0.5,
                        _ => false,
                    };
                    let on = s.down.contains(c) || hat;
                    if on {
                        l.add_css_class("down");
                        l.add_css_class("on");
                        tested.borrow_mut().insert(*c);
                    } else {
                        l.remove_css_class("down");
                    }
                }
                ltm.set_value(s.axes[2].clamp(0.0, 1.0));
                rtm.set_value(s.axes[5].clamp(0.0, 1.0));
                *state.borrow_mut() = s;
                la.queue_draw();
                ra.queue_draw();
            }
            other => *end2.borrow_mut() = Some(other),
        },
        move |r| {
            let e = end.borrow_mut().take();
            match e {
                Some(PadMsg::None) => {
                    r.clear_body();
                    r.add(&line(Level::Info, tr("tt.pad_none")));
                    r.finish(Some(Level::Info), tr("ts.lv_info"));
                }
                Some(PadMsg::Denied(p)) => {
                    r.clear_body();
                    r.add(&line(Level::Warn, &rtl(trf("tt.pad_denied", &[&widgets::ltr(&p)]))));
                    r.finish(Some(Level::Warn), tr("ts.lv_warn"));
                }
                Some(PadMsg::Gone) => {
                    r.add(&line(Level::Warn, tr("tt.pad_gone")));
                    r.finish(Some(Level::Warn), tr("ts.lv_warn"));
                }
                _ => r.finish(None, ""),
            }
        },
    );
}

fn pad_worker(run: &Run, tx: &async_channel::Sender<PadMsg>) {
    let limit = Duration::from_secs(300);
    if fake() {
        let _ = tx.send_blocking(PadMsg::Which("Xbox Wireless Controller".into()));
        let t = Instant::now();
        let mut k = 0u32;
        while run.nap(33) && t.elapsed() < limit {
            k += 1;
            let f = k as f64 * 0.08;
            let mut s = PadState { axes: [f.cos() * 0.8, f.sin() * 0.8, (f * 0.7).sin().abs(), 0.3, -0.6, 0.15, 0.0, -1.0], ..Default::default() };
            for (i, &c) in [0x130u16, 0x133, 0x137].iter().enumerate() {
                if (k / 15) % 4 == i as u32 {
                    s.down.insert(c);
                }
            }
            s.down.insert(0x131);
            let _ = tx.send_blocking(PadMsg::State(s));
        }
        return;
    }
    let pads = tt::pads();
    // the first one this user may read (else the first, to say why not)
    let Some(p) = pads.iter().find(|p| std::fs::File::open(format!("/dev/input/{}", p.event)).is_ok()).or(pads.first()) else {
        let _ = tx.send_blocking(PadMsg::None);
        return;
    };
    let _ = tx.send_blocking(PadMsg::Which(p.name.clone()));
    let state = Arc::new(Mutex::new((PadState::default(), true)));
    let s2 = state.clone();
    let t = Instant::now();
    // the reader sees every event; the UI gets the state at most 30 times a second
    let stop = run.stop.clone();
    let ev = p.event.clone();
    let reader = std::thread::spawn(move || {
        tt::read_pad(&ev, &stop, &mut |e, v| {
            if let Ok(mut g) = s2.lock() {
                match e.kind {
                    tt::EV_KEY if e.value != 0 => {
                        g.0.down.insert(e.code);
                    }
                    tt::EV_KEY => {
                        g.0.down.remove(&e.code);
                    }
                    tt::EV_ABS => {
                        let i = match e.code {
                            0..=5 => e.code as usize,
                            16 => 6,
                            17 => 7,
                            _ => return,
                        };
                        g.0.axes[i] = v;
                    }
                    _ => return,
                }
                g.1 = true;
            }
        })
    });
    while !reader.is_finished() && t.elapsed() < limit {
        if let Ok(mut g) = state.lock() {
            if g.1 {
                g.1 = false;
                let _ = tx.send_blocking(PadMsg::State(g.0.clone()));
            }
        }
        if !run.nap(33) {
            break;
        }
    }
    run.stop.store(true, Ordering::Relaxed);
    match reader.join() {
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let _ = tx.send_blocking(PadMsg::Denied(format!("/dev/input/{}", p.event)));
        }
        Ok(Err(_)) => {
            let _ = tx.send_blocking(PadMsg::Gone);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- input: keyboard

/// The main block of a keyboard: (evdev code, width in quarter keys, fixed label). A key without
/// a label shows what the current layout types on it.
const KB: &[&[(u16, u8, &str)]] = &[
    &[(1, 4, "Esc"), (0, 4, ""), (59, 4, "F1"), (60, 4, "F2"), (61, 4, "F3"), (62, 4, "F4"), (0, 2, ""), (63, 4, "F5"), (64, 4, "F6"), (65, 4, "F7"), (66, 4, "F8"), (0, 2, ""), (67, 4, "F9"), (68, 4, "F10"), (87, 4, "F11"), (88, 4, "F12")],
    &[(41, 4, ""), (2, 4, ""), (3, 4, ""), (4, 4, ""), (5, 4, ""), (6, 4, ""), (7, 4, ""), (8, 4, ""), (9, 4, ""), (10, 4, ""), (11, 4, ""), (12, 4, ""), (13, 4, ""), (14, 8, "⌫")],
    &[(15, 6, "Tab"), (16, 4, ""), (17, 4, ""), (18, 4, ""), (19, 4, ""), (20, 4, ""), (21, 4, ""), (22, 4, ""), (23, 4, ""), (24, 4, ""), (25, 4, ""), (26, 4, ""), (27, 4, ""), (43, 6, "")],
    &[(58, 7, "Caps"), (30, 4, ""), (31, 4, ""), (32, 4, ""), (33, 4, ""), (34, 4, ""), (35, 4, ""), (36, 4, ""), (37, 4, ""), (38, 4, ""), (39, 4, ""), (40, 4, ""), (28, 9, "Enter")],
    &[(42, 9, "Shift"), (44, 4, ""), (45, 4, ""), (46, 4, ""), (47, 4, ""), (48, 4, ""), (49, 4, ""), (50, 4, ""), (51, 4, ""), (52, 4, ""), (53, 4, ""), (54, 11, "Shift")],
    &[(29, 5, "Ctrl"), (125, 5, "Super"), (56, 5, "Alt"), (57, 25, ""), (100, 5, "Alt"), (126, 5, "Super"), (127, 5, "Menu"), (97, 5, "Ctrl")],
    &[(110, 6, "Ins"), (111, 6, "Del"), (102, 6, "Home"), (107, 6, "End"), (104, 6, "PgUp"), (109, 6, "PgDn"), (0, 3, ""), (105, 4, "←"), (103, 4, "↑"), (108, 4, "↓"), (106, 4, "→"), (0, 1, "")],
];

fn key_label(d: &gtk::gdk::Display, code: u16) -> String {
    d.map_keycode(code as u32 + 8)
        .and_then(|v| v.into_iter().find(|(k, _)| k.group() == 0 && k.level() == 0).map(|x| x.1))
        .and_then(|k| k.to_unicode())
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

fn keyboard_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    r.begin(false);
    let grid = gtk::Grid::new();
    grid.add_css_class("tt-kbd");
    grid.set_column_homogeneous(true);
    grid.set_row_spacing(4);
    grid.set_column_spacing(4);
    // as on the keyboard, in Arabic too
    grid.set_direction(gtk::TextDirection::Ltr);
    let disp = WidgetExt::display(&st.win);
    let mut caps: BTreeMap<u16, gtk::Label> = BTreeMap::new();
    for (y, row) in KB.iter().enumerate() {
        let mut x = 0i32;
        for &(code, w, fixed) in row.iter() {
            if code != 0 {
                let text = if fixed.is_empty() { key_label(&disp, code) } else { fixed.to_string() };
                let l = gtk::Label::new(Some(&text));
                l.add_css_class("tt-key");
                l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                if y == 6 {
                    l.set_margin_top(6);
                }
                grid.attach(&l, x, y as i32, w as i32, 1);
                caps.insert(code, l);
            }
            x += w as i32;
        }
    }
    let (fig, val, cap) = figure("…", tr("tt.kbd_press"));
    val.set_width_chars(6);
    force_ltr(&grid);
    r.add(&fig);
    r.add(&grid);
    let count = note(&tested_n("tt.kbd_count", 0));
    r.add(&count);
    let tested: Rc<RefCell<BTreeSet<u32>>> = Rc::new(RefCell::new(BTreeSet::new()));
    let k = gtk::EventControllerKey::new();
    k.set_propagation_phase(gtk::PropagationPhase::Capture);
    let caps = Rc::new(caps);
    let (c2, t2) = (caps.clone(), tested.clone());
    k.connect_key_pressed(move |_, key, code, _| {
        let ev = code.saturating_sub(8) as u16;
        if let Some(l) = c2.get(&ev) {
            l.add_css_class("down");
            l.add_css_class("on");
        }
        let name = key.to_unicode().filter(|c| !c.is_control() && !c.is_whitespace()).map(|c| c.to_string()).or_else(|| key.name().map(|n| n.to_string())).unwrap_or_else(|| format!("#{code}"));
        val.set_label(&widgets::ltr(&name));
        cap.set_label(&widgets::ltr(&format!("{} {ev}", tr("tt.kbd_code"))));
        t2.borrow_mut().insert(code);
        count.set_label(&tested_n("tt.kbd_count", t2.borrow().len()));
        // every key is the test's while it runs (Tab, arrows and Esc included)
        glib::Propagation::Stop
    });
    let c3 = caps.clone();
    k.connect_key_released(move |_, _, code, _| {
        if let Some(l) = c3.get(&(code.saturating_sub(8) as u16)) {
            l.remove_css_class("down");
        }
    });
    st.win.add_controller(k.clone());
    let win = st.win.downgrade();
    let wr = Rc::downgrade(r);
    r.cleanup.borrow_mut().push(Box::new(move || {
        if let Some(w) = win.upgrade() {
            w.remove_controller(&k);
        }
        if let Some(r) = wr.upgrade() {
            let n = tested.borrow().len();
            glib::idle_add_local_once(move || {
                if !r.running() {
                    r.finish(if n > 0 { Some(Level::Ok) } else { None }, &tested_n("tt.kbd_count", n));
                }
            });
        }
    }));
}

// ---------------------------------------------------------------- input: mouse

fn mouse_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    r.begin(false);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    row.set_direction(gtk::TextDirection::Ltr);
    // the mouse: buttons light while held and stay marked once they worked
    let down: Rc<RefCell<BTreeSet<u32>>> = Rc::new(RefCell::new(BTreeSet::new()));
    let seen: Rc<RefCell<BTreeSet<u32>>> = Rc::new(RefCell::new(BTreeSet::new()));
    let wheel = Rc::new(Cell::new(0i32));
    let pic = gtk::DrawingArea::new();
    pic.set_content_width(110);
    pic.set_content_height(160);
    let (d2, s2, w2) = (down.clone(), seen.clone(), wheel.clone());
    pic.set_draw_func(move |w, cr, wd, ht| {
        let fg = w.color();
        let (r0, g0, b0) = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
        let (x0, y0, mw, mh) = (14.0, 4.0, wd as f64 - 28.0, ht as f64 - 8.0);
        let rad = mw / 2.0;
        // the body
        cr.new_path();
        cr.arc(x0 + rad, y0 + rad, rad, std::f64::consts::PI, 0.0);
        cr.line_to(x0 + mw, y0 + mh - rad);
        cr.arc(x0 + rad, y0 + mh - rad, rad, 0.0, std::f64::consts::PI);
        cr.close_path();
        cr.set_source_rgba(r0, g0, b0, 0.35);
        cr.set_line_width(1.5);
        let _ = cr.stroke();
        let fill = |b: u32| if d2.borrow().contains(&b) { 0.9 } else if s2.borrow().contains(&b) { 0.25 } else { 0.0 };
        let split = y0 + mh * 0.42;
        // left and right buttons
        for b in [1u32, 3] {
            let a = fill(b);
            if a > 0.0 {
                cr.new_path();
                if b == 1 {
                    cr.arc(x0 + rad, y0 + rad, rad - 2.0, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
                    cr.line_to(x0 + rad - 1.0, split);
                    cr.line_to(x0 + 2.0, split);
                } else {
                    cr.arc(x0 + rad, y0 + rad, rad - 2.0, 1.5 * std::f64::consts::PI, 0.0);
                    cr.line_to(x0 + mw - 2.0, split);
                    cr.line_to(x0 + rad + 1.0, split);
                }
                cr.close_path();
                cr.set_source_rgba(r0, g0, b0, a);
                let _ = cr.fill();
            }
        }
        cr.set_source_rgba(r0, g0, b0, 0.35);
        cr.move_to(x0 + rad, y0);
        cr.line_to(x0 + rad, split);
        cr.move_to(x0, split);
        cr.line_to(x0 + mw, split);
        let _ = cr.stroke();
        // the wheel (middle button); a scroll moves its mark
        let (wx, wy, ww, wh) = (x0 + rad - 6.0, y0 + mh * 0.12, 12.0, mh * 0.2);
        cr.rectangle(wx, wy, ww, wh);
        let a = fill(2).max(0.0);
        if a > 0.0 {
            cr.set_source_rgba(r0, g0, b0, a);
            let _ = cr.fill_preserve();
        }
        cr.set_source_rgba(r0, g0, b0, 0.6);
        let _ = cr.stroke();
        let off = (w2.get().rem_euclid(4)) as f64 * wh / 4.0;
        cr.rectangle(wx + 2.0, wy + off, ww - 4.0, wh / 4.0);
        let _ = cr.fill();
        // side buttons (back 8, forward 9) on the left edge
        for (b, y) in [(9u32, y0 + mh * 0.5), (8, y0 + mh * 0.64)] {
            cr.rectangle(2.0, y, 9.0, mh * 0.11);
            let a = fill(b);
            if a > 0.0 {
                cr.set_source_rgba(r0, g0, b0, a);
                let _ = cr.fill_preserve();
            }
            cr.set_source_rgba(r0, g0, b0, 0.5);
            let _ = cr.stroke();
        }
    });
    row.append(&pic);
    // the pad: click and scroll here; the counts
    let pad = gtk::Box::new(gtk::Orientation::Vertical, 8);
    pad.add_css_class("tt-pad-area");
    pad.set_hexpand(true);
    let hint = label(tr("tt.mouse_hint"), &["tt-note"]);
    hint.set_halign(gtk::Align::Center);
    hint.set_valign(gtk::Align::Center);
    hint.set_vexpand(true);
    hint.set_xalign(0.5);
    hint.set_justify(gtk::Justification::Center);
    pad.append(&hint);
    let counts = adw::WrapBox::new();
    counts.set_child_spacing(6);
    counts.set_line_spacing(6);
    counts.set_halign(gtk::Align::Center);
    let mut chips: BTreeMap<&'static str, gtk::Label> = BTreeMap::new();
    for k in ["tt.m_left", "tt.m_middle", "tt.m_right", "tt.m_back", "tt.m_forward", "tt.m_up", "tt.m_down", "tt.m_double"] {
        let l = gtk::Label::new(Some(tr_dyn("tt", k.trim_start_matches("tt."), "")));
        l.add_css_class("tt-key");
        counts.append(&l);
        chips.insert(k, l);
    }
    pad.append(&counts);
    // the pad is drawn left to right like the mouse; its words follow the language
    pad.set_direction(if is_arabic() { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr });
    row.append(&pad);
    r.add(&row);
    let chips = Rc::new(chips);
    let mark = {
        let chips = chips.clone();
        move |k: &str| {
            if let Some(l) = chips.get(k) {
                l.add_css_class("on");
            }
        }
    };
    let g = gtk::GestureClick::new();
    g.set_button(0);
    let (d3, s3, p3, m3) = (down.clone(), seen.clone(), pic.clone(), mark.clone());
    g.connect_pressed(move |g, n, _, _| {
        let b = g.current_button();
        d3.borrow_mut().insert(b);
        s3.borrow_mut().insert(b);
        m3(match b {
            1 => "tt.m_left",
            2 => "tt.m_middle",
            3 => "tt.m_right",
            8 => "tt.m_back",
            9 => "tt.m_forward",
            _ => "",
        });
        if n == 2 && b == 1 {
            m3("tt.m_double");
        }
        p3.queue_draw();
    });
    let (d4, p4) = (down.clone(), pic.clone());
    g.connect_released(move |g, _, _, _| {
        d4.borrow_mut().remove(&g.current_button());
        p4.queue_draw();
    });
    pad.add_controller(g);
    let sc = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    let (p5, m5) = (pic.clone(), mark.clone());
    sc.connect_scroll(move |_, _, dy| {
        if dy < 0.0 {
            wheel.set(wheel.get() - 1);
            m5("tt.m_up");
        } else if dy > 0.0 {
            wheel.set(wheel.get() + 1);
            m5("tt.m_down");
        }
        p5.queue_draw();
        glib::Propagation::Stop
    });
    pad.add_controller(sc);
    let wr = Rc::downgrade(r);
    r.cleanup.borrow_mut().push(Box::new(move || {
        if let Some(r) = wr.upgrade() {
            let n = seen.borrow().len();
            glib::idle_add_local_once(move || {
                if !r.running() {
                    r.finish(if n > 0 { Some(Level::Ok) } else { None }, &tested_n("tt.mouse_count", n));
                }
            });
        }
    }));
    let _ = st;
}

// ---------------------------------------------------------------- system: disk

enum Disk {
    Phase(tt::DiskPhase, f64),
    End(Result<(f64, f64), String>),
}

fn disk_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    let (f1, v1, _) = figure("…", tr("tt.disk_write"));
    let (f2, v2, _) = figure("…", tr("tt.disk_read"));
    r.add(&figures(&[&f1, &f2]));
    let pb = progress();
    pb.set_show_text(true);
    r.add(&pb);
    r.add(&note(&trf("tt.disk_note", &[&tt::DISK_TEST_MB])));
    let end = Rc::new(RefCell::new(None));
    let (end2, pb2) = (end.clone(), pb.clone());
    work(
        st,
        r,
        move |tx: async_channel::Sender<Disk>| {
            let dir = tt::cache_dir();
            let res = if fake() {
                let mut ok = true;
                for i in 0..40 {
                    ok = run.nap(50);
                    if !ok {
                        break;
                    }
                    let _ = tx.send_blocking(Disk::Phase(if i < 20 { tt::DiskPhase::Write } else { tt::DiskPhase::Read }, (i % 20 + 1) as f64 / 20.0));
                }
                if ok {
                    Ok((1840.0, 3270.0))
                } else {
                    Err("stopped".into())
                }
            } else if tt::free_bytes(&dir).is_some_and(|f| f < (tt::DISK_TEST_MB as u64 * 4) << 20) {
                Err(tr("tt.disk_space").to_string())
            } else {
                let last = Mutex::new(Instant::now());
                let t = tx.clone();
                tt::disk_test(&dir, tt::DISK_TEST_MB, &run.stop, &move |ph, f| {
                    if let Ok(mut l) = last.lock() {
                        if l.elapsed() > Duration::from_millis(50) || f >= 1.0 {
                            *l = Instant::now();
                            let _ = t.send_blocking(Disk::Phase(ph, f));
                        }
                    }
                })
            };
            let _ = tx.send_blocking(Disk::End(res));
        },
        move |_, m| match m {
            Disk::Phase(p, f) => {
                pb2.set_fraction(f);
                pb2.set_text(Some(match p {
                    tt::DiskPhase::Write => tr("tt.disk_writing"),
                    tt::DiskPhase::Read => tr("tt.disk_reading"),
                }));
            }
            Disk::End(x) => *end2.borrow_mut() = Some(x),
        },
        move |r| {
            pb.set_visible(false);
            match end.borrow_mut().take() {
                Some(Ok((w, rd))) => {
                    v1.set_label(&mbs(w));
                    v2.set_label(&mbs(rd));
                    let (lv, text) = if rd < 80.0 { (Level::Warn, tr("tt.disk_slow")) } else if rd < 400.0 { (Level::Info, tr("tt.disk_hdd")) } else { (Level::Ok, tr("tt.disk_ok")) };
                    r.add(&line(lv, text));
                    r.finish(Some(lv), word(lv));
                }
                Some(Err(e)) if e != "stopped" => {
                    r.add(&line(Level::Fail, &e));
                    r.finish(Some(Level::Fail), tr("ts.lv_fail"));
                }
                _ => {
                    r.clear_body();
                    r.finish(None, "");
                }
            }
        },
    );
}

// ---------------------------------------------------------------- system: CPU

enum Cpu {
    Tick(f64, Option<f64>),
    End(f64, usize, Option<f64>, bool),
}

const CPU_SECS: f64 = 10.0;

fn cpu_start(st: &Rc<Studio>, r: &Rc<TRow>) {
    let run = r.begin(false);
    let (f1, v1, _) = figure("…", tr("tt.cpu_temp"));
    let (f2, v2, c2) = figure("…", tr("tt.cpu_score"));
    let tm = meter();
    tm.add_css_class("tt-temp");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 28);
    top.add_css_class("tt-figures");
    top.append(&f1);
    top.append(&f2);
    top.append(&tm);
    r.add(&top);
    let pb = progress();
    r.add(&pb);
    r.add(&note(tr("tt.cpu_note")));
    let end = Rc::new(RefCell::new(None));
    let (end2, pb2, v1b) = (end.clone(), pb.clone(), v1.clone());
    work(
        st,
        r,
        move |tx: async_channel::Sender<Cpu>| {
            let hot = Arc::new(Mutex::new(None::<f64>));
            let t0 = Instant::now();
            let h2 = hot.clone();
            let t2 = tx.clone();
            let (score, n) = if fake() {
                while run.nap(250) && t0.elapsed().as_secs_f64() < 3.0 {
                    let c = 52.0 + t0.elapsed().as_secs_f64() * 9.0;
                    if let Ok(mut h) = h2.lock() {
                        *h = Some(h.unwrap_or(0.0).max(c));
                    }
                    let _ = t2.send_blocking(Cpu::Tick(t0.elapsed().as_secs_f64() / 3.0, Some(c)));
                }
                (4820.0, 16)
            } else {
                tt::cpu_bench(CPU_SECS, &run.stop, &move |f| {
                    let c = tt::cpu_temp();
                    if let (Some(c), Ok(mut h)) = (c, h2.lock()) {
                        *h = Some(h.unwrap_or(0.0).max(c));
                    }
                    let _ = t2.send_blocking(Cpu::Tick(f, c));
                })
            };
            let hottest = hot.lock().ok().and_then(|h| *h);
            let _ = tx.send_blocking(Cpu::End(score, n, hottest, run.stopped()));
        },
        move |_, m| match m {
            Cpu::Tick(f, c) => {
                pb2.set_fraction(f);
                if let Some(c) = c {
                    v1b.set_label(&widgets::ltr(&format!("{c:.0} °C")));
                    tm.set_value((c / 100.0).clamp(0.0, 1.0));
                }
            }
            e => *end2.borrow_mut() = Some(e),
        },
        move |r| {
            pb.set_visible(false);
            let Some(Cpu::End(score, n, hot, stopped)) = end.borrow_mut().take() else {
                r.finish(None, "");
                return;
            };
            if stopped {
                r.clear_body();
                r.finish(None, "");
                return;
            }
            v2.set_label(&widgets::ltr(&format!("{score:.0}")));
            // the figure stays the score: its caption names it, then the threads it ran on
            c2.set_label(&format!("{} · {}", tr("tt.cpu_score"), trn("tt.cpu_threads", n, &[])));
            match hot {
                Some(h) => {
                    v1.set_label(&widgets::ltr(&format!("{h:.0} °C")));
                    if let Some(c) = f1.last_child().and_downcast::<gtk::Label>() {
                        c.set_label(tr("tt.cpu_hottest"));
                    }
                }
                None => v1.set_label("—"),
            }
            let (lv, text) = match hot {
                // many processors boost up to 95 °C by design; at their limit they slow down
                Some(h) if h >= 98.0 => (Level::Warn, tr("tt.cpu_hot")),
                Some(_) => (Level::Ok, tr("tt.cpu_ok")),
                None => (Level::Info, tr("tt.cpu_nosensor")),
            };
            r.add(&line(lv, text));
            r.finish(Some(lv), word(lv));
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the tests are made while running: no other test would miss them.
    #[test]
    fn every_test_has_its_texts() {
        for d in DEFS {
            for k in [format!("tt.{}", d.id), format!("tt.{}_d", d.id)] {
                assert!(crate::i18n::try_tr(&k).is_some(), "no text for {k}");
            }
        }
        for k in ["tt.kbd_count_0", "tt.mouse_count_0"] {
            assert!(crate::i18n::try_tr(k).is_some(), "no text for {k}");
        }
    }
}
