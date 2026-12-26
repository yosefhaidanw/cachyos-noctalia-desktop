//! The screens, and what each of them shows.
//!
//! - **Which screens there are:** GDK's monitors, followed by events only (a screen plugged or
//!   unplugged, a new size, scale or rotation), gathered for a moment and then handled once.
//! - **Which one is the main one:** KDE's own order (`kde_output_order_v1`, what System Settings
//!   calls the primary screen), read over a small Wayland connection of our own; without it, the
//!   first monitor GDK lists.
//! - **Who is who:** a screen is known by make, model and description, not by its connector: the
//!   same monitor on another port (DP-1 → DP-3 after a dock) is still the same monitor. Two of the
//!   same model without a serial number are told apart by the connector.
//! - **What each shows:** `screens.json` holds, for wallpapers, layouts and taskbars, the choice
//!   for all screens and those made for one screen. A screen that comes back gets its own again.
//!   With one screen and no choice for one screen the file is never made: nothing changes there.
use crate::paths;
use gtk::{gdk, glib, prelude::*};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Screen {
    /// stable identity (see the module's head)
    pub id: String,
    pub connector: String,
    /// for people: "Dell U2723QE", or the connector when the screen does not say
    pub name: String,
    /// logical pixels: place in the arrangement and size (rotation included)
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f64,
    pub main: bool,
}

impl Screen {
    /// Size in device pixels.
    pub fn px(&self) -> (u32, u32) {
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        (((self.w as f64 * s).round() as u32).max(1), ((self.h as f64 * s).round() as u32).max(1))
    }
}

// ───────────────────────────── who is who

/// What a monitor says about itself.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub connector: String,
    pub make: String,
    pub model: String,
    pub description: String,
    pub geometry: (i32, i32, i32, i32),
    pub scale: f64,
}

fn meaningful(s: &str) -> &str {
    let t = s.trim();
    if t.eq_ignore_ascii_case("unknown") { "" } else { t }
}

fn is_laptop_panel(connector: &str) -> bool {
    ["eDP", "LVDS", "DSI"].iter().any(|p| connector.starts_with(p))
}

/// The screens in the order they are shown and numbered: from left to right, then top to bottom.
/// `order` = the compositor's connectors, the main one first (empty: the first of `facts`).
pub fn model(facts: &[Facts], order: &[String]) -> Vec<Screen> {
    let base = |f: &Facts| -> String {
        // some compositors put the connector into the description: it must not count
        let d = f.description.replace(&f.connector, "");
        let parts = [meaningful(&f.make), meaningful(&f.model), d.trim()];
        if parts.iter().all(|p| p.is_empty()) { format!("#{}", f.connector) } else { parts.join("|") }
    };
    let bases: Vec<String> = facts.iter().map(base).collect();
    let main = order.iter().find(|c| facts.iter().any(|f| f.connector == **c)).cloned().or_else(|| facts.first().map(|f| f.connector.clone()));
    let mut out: Vec<Screen> = facts
        .iter()
        .zip(&bases)
        .map(|(f, b)| {
            let twins = bases.iter().filter(|x| *x == b).count() > 1;
            let (make, model) = (meaningful(&f.make), meaningful(&f.model));
            let name = if is_laptop_panel(&f.connector) {
                crate::i18n::t("Built-in screen", "الشاشة المدمجة").to_string()
            } else if model.is_empty() {
                f.connector.clone()
            } else if make.is_empty() || model.to_lowercase().starts_with(&make.to_lowercase()) {
                model.to_string()
            } else {
                // "Dell Inc." → "Dell"
                format!("{} {model}", make.split_whitespace().next().unwrap_or(make).trim_end_matches(','))
            };
            Screen {
                id: if twins { format!("{b}#{}", f.connector) } else { b.clone() },
                connector: f.connector.clone(),
                name: if twins && !model.is_empty() { format!("{name} ({})", f.connector) } else { name },
                x: f.geometry.0,
                y: f.geometry.1,
                w: f.geometry.2,
                h: f.geometry.3,
                scale: f.scale,
                main: Some(&f.connector) == main.as_ref(),
            }
        })
        .collect();
    out.sort_by(|a, b| (a.x, a.y, &a.connector).cmp(&(b.x, b.y, &b.connector)));
    out
}

static NOW: Mutex<Vec<Screen>> = Mutex::new(Vec::new());
static ORDER: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn monitors() -> Vec<gdk::Monitor> {
    let Some(d) = gdk::Display::default() else { return vec![] };
    let l = d.monitors();
    (0..l.n_items()).filter_map(|i| l.item(i).and_downcast::<gdk::Monitor>()).filter(|m| m.is_valid()).collect()
}

/// The GDK monitor on `connector` (GTK thread).
pub fn monitor(connector: &str) -> Option<gdk::Monitor> {
    monitors().into_iter().find(|m| m.connector().as_deref() == Some(connector))
}

/// Ask GDK now (GTK thread). No screen at all (all off for a moment, e.g. while suspending) keeps
/// the last answer: nothing is decided about screens nobody can see.
fn refresh() -> Vec<Screen> {
    let facts: Vec<Facts> = monitors()
        .iter()
        .filter_map(|m| {
            let g = m.geometry();
            let s = |v: Option<glib::GString>| v.map(|x| x.to_string()).unwrap_or_default();
            (g.width() > 0 && g.height() > 0).then(|| Facts {
                connector: s(m.connector()),
                make: s(m.manufacturer()),
                model: s(m.model()),
                description: s(m.description()),
                geometry: (g.x(), g.y(), g.width(), g.height()),
                scale: m.scale(),
            })
        })
        .filter(|f| !f.connector.is_empty())
        .collect();
    let mut now = lock(&NOW);
    if !facts.is_empty() {
        *now = model(&facts, &lock(&ORDER));
    }
    now.clone()
}

/// The connected screens, left to right. Any thread; the command line asks GDK the first time.
pub fn list() -> Vec<Screen> {
    let known = lock(&NOW).clone();
    if !known.is_empty() || (gtk::is_initialized() && !gtk::is_initialized_main_thread()) {
        return known;
    }
    if !gtk::is_initialized() && gtk::init().is_err() {
        return vec![];
    }
    if lock(&ORDER).is_empty() {
        let order = output_order::once();
        *lock(&ORDER) = order;
    }
    refresh()
}

pub fn main_of(l: &[Screen]) -> Option<&Screen> {
    l.iter().find(|s| s.main).or(l.first())
}

pub fn main() -> Option<Screen> {
    main_of(&list()).cloned()
}

type Changed = std::rc::Rc<dyn Fn(Vec<Screen>, Vec<Screen>)>;

/// Follow the screens (GTK thread, once): `changed(before, now)` runs after they really changed
/// and have been quiet for a moment (a dock brings its screens one after another).
pub fn watch(changed: impl Fn(Vec<Screen>, Vec<Screen>) + 'static) {
    thread_local! {
        static PENDING: RefCell<Option<glib::SourceId>> = const { RefCell::new(None) };
        static LAST: RefCell<Vec<Screen>> = const { RefCell::new(Vec::new()) };
        static CB: RefCell<Option<Changed>> = const { RefCell::new(None) };
    }
    fn soon() {
        if let Some(id) = PENDING.with(|p| p.borrow_mut().take()) {
            id.remove();
        }
        let id = glib::timeout_add_local_once(Duration::from_millis(600), || {
            PENDING.with(|p| p.borrow_mut().take());
            let now = refresh();
            let before = LAST.with(|l| l.replace(now.clone()));
            if before != now {
                let cb = CB.with(|c| c.borrow().clone());
                if let Some(f) = cb {
                    f(before, now);
                }
            }
        });
        PENDING.with(|p| *p.borrow_mut() = Some(id));
    }
    fn follow(m: &gdk::Monitor) {
        // (each monitor object is followed once: a screen that comes back is a new object)
        m.connect_geometry_notify(|_| soon());
        m.connect_scale_notify(|_| soon());
    }
    CB.with(|c| *c.borrow_mut() = Some(std::rc::Rc::new(changed)));
    if let Some(d) = gdk::Display::default() {
        for m in monitors() {
            follow(&m);
        }
        d.monitors().connect_items_changed(|l, pos, _, added| {
            for i in pos..pos + added {
                if let Some(m) = l.item(i).and_downcast::<gdk::Monitor>() {
                    follow(&m);
                }
            }
            soon();
        });
    }
    LAST.with(|l| *l.borrow_mut() = refresh());
    // the main screen: told by the compositor now and whenever it changes
    std::thread::spawn(|| {
        output_order::follow(|order| {
            *lock(&ORDER) = order;
            glib::MainContext::default().invoke(soon);
        });
    });
}

/// KDE's screen order (`kde_output_order_v1`: a list of connectors, the main one first), read with
/// the few Wayland messages it takes. A connection of its own, so GDK's is never disturbed; it
/// sleeps in `read` until the compositor says something.
mod output_order {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    const REGISTRY: u32 = 2;
    const SYNC: u32 = 3;
    const ORDER: u32 = 4;

    fn connect() -> Option<UnixStream> {
        let d = std::env::var_os("WAYLAND_DISPLAY").filter(|d| !d.is_empty())?;
        let p = std::path::PathBuf::from(d);
        let p = if p.is_absolute() { p } else { std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join(p) };
        UnixStream::connect(p).ok()
    }

    fn msg(obj: u32, op: u16, body: &[u8]) -> Vec<u8> {
        let mut m = obj.to_ne_bytes().to_vec();
        m.extend((((8 + body.len()) as u32) << 16 | op as u32).to_ne_bytes());
        m.extend(body);
        m
    }

    pub fn string(s: &str) -> Vec<u8> {
        let mut b = (s.len() as u32 + 1).to_ne_bytes().to_vec();
        b.extend(s.as_bytes());
        b.push(0);
        b.resize(b.len().next_multiple_of(4), 0);
        b
    }

    pub fn read_u32(b: &[u8], at: usize) -> Option<u32> {
        Some(u32::from_ne_bytes(b.get(at..at + 4)?.try_into().ok()?))
    }

    /// A string argument at `at`: the text and where the next argument starts.
    pub fn read_string(b: &[u8], at: usize) -> Option<(String, usize)> {
        let n = read_u32(b, at)? as usize;
        let raw = b.get(at + 4..(at + 4).checked_add(n)?)?;
        Some((String::from_utf8_lossy(raw.split(|c| *c == 0).next()?).to_string(), at + 4 + n.next_multiple_of(4)))
    }

    /// Runs until the connection ends or `told` returns false; it gets each complete list.
    fn run(mut told: impl FnMut(Vec<String>) -> bool, wait: Option<Duration>) -> Option<()> {
        let mut s = connect()?;
        s.set_read_timeout(wait).ok()?;
        let mut hello = msg(1, 1, &REGISTRY.to_ne_bytes()); // wl_display.get_registry
        hello.extend(msg(1, 0, &SYNC.to_ne_bytes())); // wl_display.sync: the registry is complete
        s.write_all(&hello).ok()?;
        let (mut bound, mut order) = (false, Vec::new());
        loop {
            let mut head = [0u8; 8];
            s.read_exact(&mut head).ok()?;
            let (obj, w) = (read_u32(&head, 0)?, read_u32(&head, 4)?);
            let (op, len) = (w & 0xffff, (w >> 16) as usize);
            let mut body = vec![0u8; len.checked_sub(8)?];
            s.read_exact(&mut body).ok()?;
            match (obj, op) {
                (1, 0) => return None, // wl_display.error
                (REGISTRY, 0) if !bound => {
                    let (iface, _) = read_string(&body, 4)?;
                    if iface == "kde_output_order_v1" {
                        bound = true;
                        let mut b = body[..4].to_vec();
                        b.extend(string(&iface));
                        b.extend(1u32.to_ne_bytes());
                        b.extend(ORDER.to_ne_bytes());
                        s.write_all(&msg(REGISTRY, 0, &b)).ok()?;
                    }
                }
                (SYNC, 0) if !bound => return None, // not KDE
                (ORDER, 0) => order.push(read_string(&body, 0)?.0),
                // (asked in the guard: told every time, and over when nobody listens any more)
                (ORDER, 1) if !told(std::mem::take(&mut order)) => return Some(()),
                _ => {}
            }
        }
    }

    /// The order now (the command line).
    pub fn once() -> Vec<String> {
        let mut out = vec![];
        run(
            |o| {
                out = o;
                false
            },
            Some(Duration::from_millis(500)),
        );
        out
    }

    /// Every order from now on; returns when there is none to follow.
    pub fn follow(mut f: impl FnMut(Vec<String>)) {
        run(
            |o| {
                f(o);
                true
            },
            None,
        );
    }
}

// ───────────────────────────── what each screen shows

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    Wall,
    Layout,
    Bar,
}

/// Where a choice goes.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Scope {
    #[default]
    All,
    /// one screen, by id
    One(String),
}

/// One kind of choice. Nothing in it = every screen shows the same as the main one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub by: BTreeMap<String, String>,
}

/// The key of `s` in a map of ids. Twins carry their connector ("…#DP-1"): a screen that was one
/// of two and is now alone, or the other way round, still finds its own.
fn key_of<V>(m: &BTreeMap<String, V>, s: &Screen) -> Option<String> {
    let base = s.id.strip_suffix(&format!("#{}", s.connector)).filter(|b| !b.is_empty()).unwrap_or(&s.id);
    [s.id.clone(), format!("{base}#{}", s.connector), base.to_string()].into_iter().find(|k| m.contains_key(k))
}

impl Choice {
    pub fn own(&self, s: &Screen) -> Option<&String> {
        key_of(&self.by, s).and_then(|k| self.by.get(&k))
    }

    /// What `s` should show; None: the same as the main screen does.
    /// ("" = nothing of ours was there when the first own choice was made.)
    pub fn wanted(&self, s: &Screen) -> Option<&String> {
        self.own(s).or(self.all.as_ref())
    }

    /// The connected screens differ in this.
    pub fn differs(&self, l: &[Screen]) -> bool {
        l.len() > 1 && l.iter().any(|s| self.wanted(s) != self.wanted(&l[0]))
    }

    /// `v` was chosen for `scope`; `current` = what the main screen showed until now.
    pub fn choose(&mut self, scope: &Scope, v: &str, current: &str, l: &[Screen]) {
        match scope {
            // one screen connected (a laptop away from its dock): the choice is this screen's;
            // those kept for the absent ones stay
            Scope::All if l.len() == 1 && *self != Choice::default() => match key_of(&self.by, &l[0]) {
                Some(k) => {
                    self.by.insert(k, v.into());
                }
                None => self.all = Some(v.into()),
            },
            Scope::All => *self = Choice::default(),
            Scope::One(id) => {
                if self.all.is_none() {
                    self.all = Some(current.into());
                }
                if let Some(s) = l.iter().find(|s| s.id == *id) {
                    if let Some(k) = key_of(&self.by, s) {
                        self.by.remove(&k);
                    }
                }
                self.by.insert(id.clone(), v.into());
                // every connected screen the same again, and nothing kept for an absent one
                let absent = self.by.keys().any(|k| !l.iter().any(|s| key_of(&self.by, s).as_ref() == Some(k)));
                if l.len() > 1 && !absent && l.iter().all(|s| self.wanted(s).map(String::as_str) == Some(v)) {
                    *self = Choice::default();
                }
            }
        }
    }
}

/// A screen's widgets as last placed: on which connector, for which size.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placed {
    pub connector: String,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub wall: Choice,
    pub layout: Choice,
    pub bar: Choice,
    /// by screen id
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub placed: BTreeMap<String, Placed>,
    /// taskbar settings of single screens, over the ones for all (settings.json): by screen id,
    /// then setting → value as `bar tune` takes them
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tune: BTreeMap<String, BTreeMap<String, String>>,
}

impl Store {
    pub fn choice(&self, w: What) -> &Choice {
        match w {
            What::Wall => &self.wall,
            What::Layout => &self.layout,
            What::Bar => &self.bar,
        }
    }

    /// The taskbar settings of `s`: those for all with its own over them; None: it has none.
    pub fn taskbar(&self, s: &Screen, all: &crate::settings::Taskbar) -> Option<crate::settings::Taskbar> {
        let own = self.tune.get(&key_of(&self.tune, s)?)?;
        let mut t = all.clone();
        for (k, v) in own {
            let _ = t.set(k, v); // (one this version does not know: skipped)
        }
        Some(t)
    }

    /// `key` was set for `scope`: kept for a single screen; set for all, it holds on every screen
    /// (with one screen connected the absent ones keep theirs).
    pub fn tuned(&mut self, scope: &Scope, key: &str, value: &str, l: &[Screen]) {
        match scope {
            Scope::One(id) => {
                let k = l.iter().find(|s| s.id == *id).and_then(|s| key_of(&self.tune, s)).unwrap_or_else(|| id.clone());
                self.tune.entry(k).or_default().insert(key.into(), value.into());
            }
            Scope::All => {
                let here = if l.len() == 1 { Some(key_of(&self.tune, &l[0])) } else { None };
                for (id, own) in &mut self.tune {
                    if here.as_ref().is_none_or(|h| h.as_ref() == Some(id)) {
                        own.remove(key);
                    }
                }
                self.tune.retain(|_, own| !own.is_empty());
            }
        }
    }

    pub fn placed(&self, s: &Screen) -> Option<&Placed> {
        key_of(&self.placed, s).and_then(|k| self.placed.get(&k))
    }

    pub fn set_placed(&mut self, s: &Screen) {
        if let Some(k) = key_of(&self.placed, s) {
            self.placed.remove(&k);
        }
        self.placed.insert(s.id.clone(), Placed { connector: s.connector.clone(), w: s.w, h: s.h });
    }
}

pub fn load() -> Store {
    std::fs::read(paths::screens_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Change the store: read, changed and written under a lock (the resident instance and the
/// command line both do). Nothing is written when nothing changed.
pub fn update<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE);
    let file = paths::screens_file();
    let before = load();
    let mut s = before.clone();
    // the lock file only where there is something to protect
    let guard = file.parent().filter(|_| file.exists()).and_then(|d| {
        let l = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(d.join(".screens.lock")).ok()?;
        l.lock().ok()?;
        Some(l)
    });
    if guard.is_some() {
        s = load();
    }
    let before = if guard.is_some() { s.clone() } else { before };
    let r = f(&mut s);
    if s != before {
        let _ = std::fs::create_dir_all(paths::config_dir());
        let tmp = file.with_extension(format!("tmp{}", std::process::id()));
        if let Ok(b) = serde_json::to_vec_pretty(&s) {
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(&tmp, &file);
            }
        }
    }
    r
}

/// `--screen <name>` out of a command's arguments (they are left without it).
pub fn take_scope(args: &mut Vec<String>) -> Result<Scope, String> {
    let Some(i) = args.iter().position(|a| a == "--screen" || a.starts_with("--screen=")) else { return Ok(Scope::All) };
    let a = args.remove(i);
    let v = match a.split_once('=') {
        Some((_, v)) => v.to_string(),
        None if i < args.len() => args.remove(i),
        None => return Err("usage: --screen <name|number|main|all> (see: andalus-desktop screens)".into()),
    };
    find(&v, &list())
}

/// A screen by connector, number (as `screens` lists them), "main", or part of its name.
pub fn find(v: &str, l: &[Screen]) -> Result<Scope, String> {
    if v == "all" {
        return Ok(Scope::All);
    }
    let low = v.to_lowercase();
    let s = l
        .iter()
        .find(|s| s.connector == v)
        .or_else(|| (low == "main").then(|| main_of(l)).flatten())
        .or_else(|| v.parse::<usize>().ok().and_then(|n| l.get(n.wrapping_sub(1))))
        .or_else(|| {
            if v.len() == 1 && v.parse::<usize>().is_ok() {
                return None; // a number that is not in the list, not a digit of a model's name
            }
            let mut m = l.iter().filter(|s| s.name.to_lowercase().contains(&low) || s.connector.to_lowercase() == low);
            m.next().filter(|_| m.next().is_none())
        });
    match s {
        // with one screen "this screen" and "all" are the same thing
        Some(_) if l.len() == 1 => Ok(Scope::All),
        Some(s) => Ok(Scope::One(s.id.clone())),
        None => Err(format!("no single screen matches '{v}' (see: andalus-desktop screens)")),
    }
}

/// The screens a scope means, of those connected.
pub fn of_scope(scope: &Scope, l: &[Screen]) -> Vec<Screen> {
    match scope {
        Scope::All => l.to_vec(),
        Scope::One(id) => l.iter().filter(|s| s.id == *id).cloned().collect(),
    }
}

pub fn cli() -> Result<(), String> {
    let l = list();
    if l.is_empty() {
        return Err("no screen found".into());
    }
    let walls = crate::noctalia::wallpapers(&l);
    let st = load();
    let or = |v: Option<String>, d: String| v.unwrap_or(d);
    let (lay, bar) = (crate::layouts::current(), crate::bars::current());
    for (i, s) in l.iter().enumerate() {
        println!(
            "{} {} {:<10} {}x{} at {},{} scale {}{}  {}",
            if s.main { "*" } else { " " },
            i + 1,
            s.connector,
            s.w,
            s.h,
            s.x,
            s.y,
            s.scale,
            if s.main { "  main" } else { "" },
            s.name
        );
        println!("      layout {}, taskbar {}", or(st.layout.wanted(s).cloned(), lay.clone()), or(crate::bars::shown_on(&st, s, &l), bar.clone()));
        println!("      wallpaper {}", walls.get(&s.connector).cloned().unwrap_or_default());
    }
    Ok(())
}

thread_local!(static BUSY: Cell<bool> = const { Cell::new(false) });

/// After a change of screens: the layout's widgets, the taskbar and the wallpaper of a screen
/// that came (back) are put right, off the GTK thread and without a word. Changes that arrive
/// meanwhile are handled in one go afterwards.
pub fn settle(before: Vec<Screen>, now: Vec<Screen>) {
    thread_local!(static NEXT: RefCell<Option<Vec<Screen>>> = const { RefCell::new(None) });
    if BUSY.with(|b| b.replace(true)) {
        NEXT.with(|n| {
            n.borrow_mut().get_or_insert(before);
        });
        return;
    }
    glib::spawn_future_local(async move {
        let _ = gtk::gio::spawn_blocking(move || {
            if !crate::noctalia::available() {
                crate::noctalia::bring_back(&before, &now);
                return;
            }
            crate::noctalia::bring_back(&before, &now);
            if let Err(e) = crate::layouts::sync() {
                eprintln!("andalus-desktop: screens: layout: {e}");
            }
            if let Err(e) = crate::bars::sync() {
                eprintln!("andalus-desktop: screens: taskbar: {e}");
            }
        })
        .await;
        BUSY.with(|b| b.set(false));
        if let Some(b) = NEXT.with(|n| n.borrow_mut().take()) {
            settle(b, list());
        }
    });
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn facts(c: &str, make: &str, model: &str, g: (i32, i32, i32, i32)) -> Facts {
        Facts { connector: c.into(), make: make.into(), model: model.into(), description: format!("{make} {model} {c}"), geometry: g, scale: 1.0 }
    }

    pub fn screens(n: usize) -> Vec<Screen> {
        let f: Vec<Facts> = (0..n)
            .map(|i| facts(&format!("DP-{}", i + 1), "Dell Inc.", &format!("U{i}"), (i as i32 * 1920, 0, 1920, 1080)))
            .collect();
        model(&f, &[])
    }

    #[test]
    fn the_main_screen_is_the_compositors_and_the_order_is_the_arrangement() {
        let f = [facts("HDMI-A-1", "LG", "27GP", (2560, 0, 1920, 1080)), facts("eDP-1", "BOE", "0x1", (0, 0, 2560, 1600))];
        let l = model(&f, &["eDP-1".into(), "HDMI-A-1".into()]);
        assert_eq!(l.iter().map(|s| s.connector.as_str()).collect::<Vec<_>>(), ["eDP-1", "HDMI-A-1"], "left to right");
        assert_eq!(main_of(&l).unwrap().connector, "eDP-1");
        assert_eq!(main_of(&model(&f, &[])).unwrap().connector, "HDMI-A-1", "no order known: GDK's first");
        assert_eq!(main_of(&model(&f, &["DP-9".into(), "HDMI-A-1".into()])).unwrap().connector, "HDMI-A-1", "an order naming a screen that is gone");
        assert!(model(&[], &["eDP-1".into()]).is_empty());
        assert_eq!(l[1].name, "LG 27GP");
    }

    #[test]
    fn a_screen_is_known_on_another_port() {
        let a = &model(&[facts("DP-1", "Dell", "U27", (0, 0, 100, 100))], &[])[0];
        let b = &model(&[facts("DP-3", "Dell", "U27", (0, 0, 100, 100))], &[])[0];
        assert_eq!(a.id, b.id, "the connector in the description does not count");
        // nothing said (a virtual screen): the connector is all there is
        let v = &model(&[facts("Virtual-1", "", "", (0, 0, 100, 100))], &[])[0];
        assert_eq!((v.id.as_str(), v.name.as_str()), ("#Virtual-1", "Virtual-1"));
    }

    #[test]
    fn taskbar_settings_of_one_screen_lie_over_the_shared_ones() {
        let l = screens(3);
        let all = crate::settings::Taskbar { position: "top".into(), size: "large".into(), ..Default::default() };
        let mut st = Store::default();
        assert!(st.taskbar(&l[1], &all).is_none());
        st.tuned(&Scope::One(l[1].id.clone()), "position", "left", &l);
        let t = st.taskbar(&l[1], &all).unwrap();
        assert_eq!((t.position.as_str(), t.size.as_str()), ("left", "large"));
        assert!(st.taskbar(&l[0], &all).is_none());
        st.tuned(&Scope::All, "position", "bottom", &l[..1]);
        assert!(st.taskbar(&l[1], &all).is_some(), "absent now: kept");
        st.tuned(&Scope::All, "position", "bottom", &l);
        assert_eq!(st, Store::default());
    }

    #[test]
    fn twins_keep_their_own_choices_together_and_apart() {
        let two = model(&[facts("DP-1", "Dell", "U27", (0, 0, 100, 100)), facts("DP-2", "Dell", "U27", (100, 0, 100, 100))], &[]);
        assert_ne!(two[0].id, two[1].id);
        let mut c = Choice::default();
        c.choose(&Scope::One(two[1].id.clone()), "b", "a", &two);
        assert_eq!((c.wanted(&two[0]).unwrap().as_str(), c.wanted(&two[1]).unwrap().as_str()), ("a", "b"));
        // DP-2 alone: its id has no connector now, its choice is found all the same
        let alone = model(&[facts("DP-2", "Dell", "U27", (0, 0, 100, 100))], &[]);
        assert_eq!(c.own(&alone[0]).map(String::as_str), Some("b"));
        c.choose(&Scope::One(alone[0].id.clone()), "c", "a", &alone);
        assert_eq!(c.by.len(), 1, "changed, not added twice: {c:?}");
    }

    #[test]
    fn pixels_follow_scale_and_rotation() {
        let s = Screen { w: 1280, h: 720, scale: 1.5, ..Screen::default() };
        assert_eq!(s.px(), (1920, 1080));
        let r = Screen { w: 1080, h: 1920, scale: 1.0, ..Screen::default() };
        assert_eq!(r.px(), (1080, 1920));
        assert_eq!(Screen::default().px(), (1, 1), "never zero");
    }

    #[test]
    fn choices_for_all_and_for_one() {
        let l = screens(3);
        let mut c = Choice::default();
        assert_eq!(c.wanted(&l[0]), None, "nothing chosen: as the main screen");
        c.choose(&Scope::One(l[1].id.clone()), "x", "main", &l);
        assert_eq!(c.wanted(&l[0]).unwrap(), "main");
        assert_eq!(c.wanted(&l[1]).unwrap(), "x");
        assert!(c.differs(&l));
        // the same on every screen again: back to the simple state
        c.choose(&Scope::One(l[1].id.clone()), "main", "main", &l);
        assert_eq!(c, Choice::default());
        c.choose(&Scope::One(l[1].id.clone()), "x", "main", &l);
        c.choose(&Scope::All, "y", "main", &l);
        assert_eq!(c, Choice::default(), "for all: every own choice is gone");
    }

    #[test]
    fn a_laptop_away_from_its_dock_keeps_the_docks_choices() {
        let l = screens(2);
        let mut c = Choice::default();
        c.choose(&Scope::One(l[1].id.clone()), "dock", "home", &l);
        let away = &l[..1];
        c.choose(&Scope::All, "train", "home", away);
        assert_eq!(c.wanted(&l[0]).unwrap(), "train");
        assert_eq!(c.wanted(&l[1]).unwrap(), "dock", "back at the dock");
        // one screen and no choices: stays empty (no file is made)
        let mut one = Choice::default();
        one.choose(&Scope::All, "x", "y", away);
        assert_eq!(one, Choice::default());
    }

    #[test]
    fn screens_are_found_by_name_number_and_connector() {
        let l = screens(3);
        let one = |v: &str| match find(v, &l) {
            Ok(Scope::One(id)) => l.iter().find(|s| s.id == id).unwrap().connector.clone(),
            o => format!("{o:?}"),
        };
        assert_eq!(one("DP-2"), "DP-2");
        assert_eq!(one("3"), "DP-3");
        assert_eq!(one("u1"), "DP-2");
        assert_eq!(one("main"), "DP-1");
        assert_eq!(find("all", &l), Ok(Scope::All));
        assert!(find("dell", &l).is_err(), "three match");
        assert!(find("0", &l).is_err() && find("9", &l).is_err());
        assert_eq!(find("DP-1", &l[..1]), Ok(Scope::All), "one screen");
        let mut args: Vec<String> = ["set", "x", "--screen=all"].map(String::from).to_vec();
        assert_eq!(take_scope(&mut args), Ok(Scope::All));
        assert_eq!(args, ["set", "x"]);
    }

    #[test]
    fn wayland_strings() {
        use super::output_order::*;
        let b = string("DP-3");
        assert_eq!(b.len(), 12);
        assert_eq!(read_string(&b, 0), Some(("DP-3".into(), 12)));
        assert_eq!(read_string(&b[..6], 0), None, "cut short");
        assert_eq!(read_u32(&b, 0), Some(5));
    }

    #[test]
    fn an_old_or_broken_store_is_read_as_empty() {
        let s: Store = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Store::default());
        assert_eq!(serde_json::to_string(&Store::default()).unwrap(), "{\"wall\":{},\"layout\":{},\"bar\":{}}");
    }
}
