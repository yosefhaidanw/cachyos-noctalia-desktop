//! The screens of a KDE Plasma session: what is connected and how it is set up ([`Layout`]), a setup
//! that can be saved and brought back ([`Setup`]), checks in plain facts ([`Finding`]), ready setups
//! ([`preset`]) and the way a setup is changed without ever leaving anyone in front of a black
//! screen ([`crate::screenguard`]).
//!
//! One layer talks to KDE ([`Tool`]). `kscreen-doctor` takes a whole setup in one command, so it is
//! used wherever it is installed. `kscreenctl` (Plasma 6.8), meant to replace it one day, changes one
//! thing at a time; it is used when the other is gone. The syntax of both was read in their sources.
//! Neither can be trusted to say that something failed (kscreen-doctor ends with 0 in any case):
//! whether a change worked is always read back.
//!
//! What is never touched: modes the screen does not report, overscan, DDC/CI, brightness limits.
//!
//! A screen is known by what it says about itself (maker, model, serial number, as a hash), not by
//! its connector: DP-1 and DP-2 can swap. Two that say the same are told apart by their connector.
//!
//! `ANDALUS_SCREENS_FAKE=<file.json>` (a saved `kscreen-doctor -j`) stands in for the real screens in
//! tests and pictures: it is read, a change is kept beside it, and no program is started.
use crate::system::{have, output_c};
use crate::{live, state, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

// ------------------------------------------------------------------------------------- the layout

#[derive(Debug, Clone, PartialEq)]
pub struct Mode {
    /// KDE's number for it; it can be another one after the next change
    pub id: String,
    pub w: i32,
    pub h: i32,
    pub hz: f64,
}

/// Variable refresh rate: KDE's policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Vrr {
    Never,
    Always,
    Automatic,
}

impl Vrr {
    pub const ALL: [Vrr; 3] = [Vrr::Automatic, Vrr::Always, Vrr::Never];
    fn word(self) -> &'static str {
        match self {
            Vrr::Never => "never",
            Vrr::Always => "always",
            Vrr::Automatic => "automatic",
        }
    }
}

/// How the picture is turned: KDE's names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Turn {
    None,
    Left,
    Inverted,
    Right,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl Turn {
    /// In the order of KScreen's bits (1, 2, 4 …).
    const ALL: [Turn; 8] = [Turn::None, Turn::Left, Turn::Inverted, Turn::Right, Turn::Flipped, Turn::Flipped90, Turn::Flipped180, Turn::Flipped270];
    /// What a person can choose (a mirror image stays when it is there, it is not offered).
    pub const OFFERED: [Turn; 4] = [Turn::None, Turn::Right, Turn::Left, Turn::Inverted];

    fn word(self) -> &'static str {
        ["none", "left", "inverted", "right", "flipped", "flipped90", "flipped180", "flipped270"][self as usize]
    }

    /// kscreenctl's word: the same turns in degrees, counter-clockwise.
    fn degrees(self) -> &'static str {
        match self {
            Turn::None => "normal",
            Turn::Left => "90",
            Turn::Inverted => "180",
            Turn::Right => "270",
            t => t.word(),
        }
    }

    /// Does it swap width and height?
    pub fn sideways(self) -> bool {
        matches!(self, Turn::Left | Turn::Right | Turn::Flipped90 | Turn::Flipped270)
    }
}

/// A connected screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// the connector: "DP-1"
    pub name: String,
    /// what KDE's tools are to call it: the connector; its number when two graphics cards both have
    /// one of that name
    pub call: String,
    /// who it is, as a hash; with the connector behind it when another one says the same
    pub key: String,
    /// "Dell S2721DGF", or empty when it does not say
    pub model: String,
    /// another connected screen says exactly the same about itself
    pub twin: bool,
    pub on: bool,
    pub can_disable: bool,
    pub modes: Vec<Mode>,
    /// index into `modes`
    pub mode: Option<usize>,
    pub preferred: Option<usize>,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub turn: Turn,
    pub priority: i64,
    /// the key of the screen it repeats
    pub mirrors: Option<String>,
    /// None: this screen or its driver cannot do it
    pub vrr: Option<Vrr>,
    pub hdr: Option<bool>,
    pub wcg: Option<bool>,
    /// millimetres; None when it does not say (or says something impossible)
    pub mm: Option<(i32, i32)>,
    /// built into the PC (a laptop, a handheld, an all-in-one)
    pub panel: bool,
    /// on the graphics of the processor although the PC has a card of its own
    pub wrong_port: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub screens: Vec<Screen>,
}

/// So close that it is the same speed (59.94 and 60 are not).
fn same_hz(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.02
}

impl Screen {
    pub fn now(&self) -> Option<&Mode> {
        self.mode.and_then(|i| self.modes.get(i))
    }

    /// The size it is made for: what it prefers, else its largest.
    pub fn native(&self) -> Option<(i32, i32)> {
        self.preferred.and_then(|i| self.modes.get(i)).or_else(|| self.modes.iter().max_by_key(|m| i64::from(m.w) * i64::from(m.h))).map(|m| (m.w, m.h))
    }

    /// Its speeds at this size, the fastest first, each once.
    pub fn speeds(&self, w: i32, h: i32) -> Vec<f64> {
        let mut v: Vec<f64> = self.modes.iter().filter(|m| (m.w, m.h) == (w, h)).map(|m| m.hz).collect();
        v.sort_by(|a, b| b.total_cmp(a));
        v.dedup_by(|a, b| same_hz(*a, *b));
        v
    }

    /// Its sizes, the largest first.
    pub fn sizes(&self) -> Vec<(i32, i32)> {
        let mut v: Vec<(i32, i32)> = self.modes.iter().map(|m| (m.w, m.h)).collect();
        v.sort_by_key(|(w, h)| std::cmp::Reverse((i64::from(*w) * i64::from(*h), *w)));
        v.dedup();
        v
    }

    /// The fastest it can do at the size it has now (off: at its own size).
    pub fn best_hz(&self) -> Option<f64> {
        let (w, h) = self.now().map(|m| (m.w, m.h)).or_else(|| self.native())?;
        self.speeds(w, h).first().copied()
    }

    /// The mode for a size and a speed: this one, else the nearest speed at that size, else what the
    /// screen itself prefers. Only modes it reports.
    fn find(&self, w: i32, h: i32, hz: f64) -> Option<&Mode> {
        let near = self.modes.iter().filter(|m| (m.w, m.h) == (w, h)).min_by(|a, b| (a.hz - hz).abs().total_cmp(&(b.hz - hz).abs()));
        near.or_else(|| {
            let (w, h) = self.native()?;
            self.modes.iter().filter(|m| (m.w, m.h) == (w, h)).max_by(|a, b| a.hz.total_cmp(&b.hz))
        })
    }

    /// The diagonal in inches.
    pub fn inches(&self) -> Option<f64> {
        self.mm.map(|(w, h)| f64::from(w).hypot(f64::from(h)) / 25.4)
    }

    /// Most likely a television: a large picture of the usual shape that is not built in.
    pub fn tv(&self) -> bool {
        !self.panel && self.inches().is_some_and(|i| i >= 37.0) && self.native().is_some_and(|(w, h)| f64::from(w) / f64::from(h.max(1)) < 1.95)
    }

    /// The scale that gives letters a usual size, in steps of a quarter; None when the screen does
    /// not say how large it is.
    pub fn good_scale(&self) -> Option<f64> {
        let (w, h) = self.now().map(|m| (m.w, m.h)).or_else(|| self.native())?;
        self.good_scale_at(w, h)
    }

    /// The same at another size.
    pub fn good_scale_at(&self, w: i32, h: i32) -> Option<f64> {
        let (inches, (mw, mh)) = (self.inches()?, self.mm?);
        let dots = f64::from(w.max(h)) / (f64::from(mw.max(mh)) / 25.4);
        // dots an inch at which 100 % looks right: the nearer the eyes, the more
        let right = match (self.panel, inches) {
            (_, i) if i < 10.0 => 150.0,
            (true, _) => 120.0,
            // across the room
            (false, i) if i >= 37.0 => 48.0,
            _ => 100.0,
        };
        // (never so large that windows no longer fit)
        let room = f64::from(w.min(h)) / 720.0;
        let s = (dots / right).min(room).clamp(1.0, 3.0);
        Some((s * 4.0 + 0.1).floor().max(4.0) / 4.0)
    }

    pub fn want(&self) -> Want {
        let m = self.now().or_else(|| self.native().and_then(|(w, h)| self.find(w, h, f64::MAX)));
        Want {
            key: self.key.clone(),
            name: self.title(),
            on: self.on,
            w: m.map_or(0, |m| m.w),
            h: m.map_or(0, |m| m.h),
            hz: m.map_or(0.0, |m| m.hz),
            x: self.x,
            y: self.y,
            scale: if self.scale > 0.0 { self.scale } else { 1.0 },
            turn: self.turn,
            place: self.priority,
            mirrors: self.mirrors.clone(),
            vrr: self.vrr,
            hdr: self.hdr,
            wcg: self.wcg,
        }
    }

    /// What it is called: its model, with the connector when there are two of it or none is known.
    pub fn title(&self) -> String {
        match (self.model.is_empty(), self.twin) {
            (true, _) => self.name.clone(),
            (false, true) => format!("{} ({})", self.model, self.name),
            (false, false) => self.model.clone(),
        }
    }
}

impl Layout {
    pub fn screen(&self, key: &str) -> Option<&Screen> {
        self.screens.iter().find(|s| s.key == key)
    }

    /// Exactly this set of screens, whatever they are plugged into.
    pub fn set(&self) -> String {
        let mut k: Vec<&str> = self.screens.iter().map(|s| s.key.as_str()).collect();
        k.sort_unstable();
        crate::tweaks::task_hash(k.join("\n").as_bytes())
    }

    /// How everything is set up now.
    pub fn setup(&self) -> Setup {
        let mut s = Setup { v: 1, screens: self.screens.iter().map(Screen::want).collect() };
        s.order();
        s
    }

    /// The main screen.
    pub fn main(&self) -> Option<&Screen> {
        self.screens.iter().filter(|s| s.on).min_by_key(|s| if s.priority == 1 { -1 } else { s.priority })
    }
}

// ------------------------------------------------------------------------------------- a setup

/// How one screen is to be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Want {
    pub key: String,
    /// for people
    pub name: String,
    pub on: bool,
    pub w: i32,
    pub h: i32,
    pub hz: f64,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub turn: Turn,
    /// 1 = the main screen
    pub place: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrors: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vrr: Option<Vrr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hdr: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wcg: Option<bool>,
}

impl Want {
    /// Its size on the desktop.
    pub fn size(&self) -> (i32, i32) {
        let (w, h) = if self.turn.sideways() { (self.h, self.w) } else { (self.w, self.h) };
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        ((f64::from(w) / s).round() as i32, (f64::from(h) / s).round() as i32)
    }

    /// Is it a place of its own on the desktop?
    pub fn placed(&self) -> bool {
        self.on && self.mirrors.is_none()
    }

    fn rect(&self) -> [i32; 4] {
        let (w, h) = self.size();
        [self.x, self.y, self.x + w, self.y + h]
    }
}

/// How all screens of a set are to be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub v: u32,
    pub screens: Vec<Want>,
}

fn overlap(a: &[i32; 4], b: &[i32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Do they share a piece of an edge (so that the pointer can cross)?
fn touch(a: &[i32; 4], b: &[i32; 4]) -> bool {
    let side = (a[2] - b[0]).abs() <= 1 || (b[2] - a[0]).abs() <= 1;
    let level = (a[3] - b[1]).abs() <= 1 || (b[3] - a[1]).abs() <= 1;
    side && a[1] < b[3] && b[1] < a[3] || level && a[0] < b[2] && b[0] < a[2]
}

impl Setup {
    pub fn json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn parse(text: &str) -> Result<Setup> {
        let s: Setup = serde_json::from_str(text).map_err(|e| format!("a saved setup of the screens: {e}"))?;
        if s.v != 1 {
            return Err("saved by a newer Andalus".into());
        }
        if s.screens.iter().any(|w| !w.scale.is_finite() || !(0.25..=20.0).contains(&w.scale) || !w.hz.is_finite()) {
            return Err("a saved setup of the screens has impossible values".into());
        }
        Ok(s)
    }

    /// The same setup always looks the same: sorted, from 0,0 on, places 1, 2, 3 …
    fn order(&mut self) {
        self.screens.sort_by(|a, b| a.key.cmp(&b.key));
        let (x, y) = (self.placed().map(|s| s.x).min().unwrap_or(0), self.placed().map(|s| s.y).min().unwrap_or(0));
        let mut on: Vec<(i64, usize)> = self.screens.iter().enumerate().filter(|(_, s)| s.on).map(|(i, s)| (if s.place == 1 { -1 } else { s.place }, i)).collect();
        on.sort_unstable();
        for s in &mut self.screens {
            if s.placed() {
                (s.x, s.y) = (s.x - x, s.y - y);
            } else {
                (s.x, s.y) = (0, 0);
            }
            s.place = 0;
        }
        for (n, (_, i)) in on.iter().enumerate() {
            self.screens[*i].place = n as i64 + 1;
        }
    }

    pub fn placed(&self) -> impl Iterator<Item = &Want> {
        self.screens.iter().filter(|s| s.placed())
    }

    pub fn get(&self, key: &str) -> Option<&Want> {
        self.screens.iter().find(|s| s.key == key)
    }

    pub fn main(&self) -> Option<&Want> {
        self.screens.iter().find(|s| s.on && s.place == 1)
    }

    /// Change one screen; what stands beside it moves along when it gets larger or smaller.
    pub fn change(&mut self, key: &str, f: impl FnOnce(&mut Want)) {
        let Some(i) = self.screens.iter().position(|s| s.key == key) else { return };
        let (was, stood) = (self.screens[i].rect(), self.screens[i].placed());
        f(&mut self.screens[i]);
        if self.screens[i].placed() != stood {
            if !stood {
                // it comes on (or stands for itself again): at the right end
                let end = self.placed().filter(|s| s.key != key).map(|s| s.rect()[2]).max().unwrap_or(0);
                let w = &mut self.screens[i];
                (w.x, w.y) = (end, 0);
                w.place = if w.place < 1 { 1000 } else { w.place };
            }
            return self.settle();
        }
        let now = self.screens[i].rect();
        if was == now {
            // (another speed: a place that someone chose stays as it is, whatever it looks like)
            return;
        }
        let (dx, dy) = (now[2] - was[2], now[3] - was[3]);
        for (n, s) in self.screens.iter_mut().enumerate() {
            if n != i && s.placed() {
                if s.x >= was[2] - 1 {
                    s.x += dx;
                } else if s.y >= was[3] - 1 {
                    s.y += dy;
                }
            }
        }
        self.settle();
    }

    /// Everything stands where it stands in `other` again (as far as it still fits).
    pub fn stand_as(&mut self, other: &Setup) {
        for s in &mut self.screens {
            if let Some(o) = other.get(&s.key) {
                (s.x, s.y, s.place, s.mirrors) = (o.x, o.y, o.place, o.mirrors.clone());
            }
        }
        self.settle();
    }

    pub fn set_main(&mut self, key: &str) {
        for s in &mut self.screens {
            s.place = if s.key == key && s.on { 1 } else { s.place.max(1) + 1 };
        }
        self.order();
    }

    /// Nothing on top of each other, nothing out of reach: else all in a row, in the order they stand.
    fn settle(&mut self) {
        let r: Vec<[i32; 4]> = self.placed().map(Want::rect).collect();
        let clash = r.iter().enumerate().any(|(i, a)| r[i + 1..].iter().any(|b| overlap(a, b)));
        let mut seen = vec![false; r.len()];
        let mut todo = vec![0];
        while let Some(i) = todo.pop() {
            if i < r.len() && !std::mem::replace(&mut seen[i], true) {
                todo.extend((0..r.len()).filter(|n| !seen[*n] && touch(&r[i], &r[*n])));
            }
        }
        if clash || seen.contains(&false) {
            let mut keys: Vec<(i32, i32, String)> = self.placed().map(|s| (s.x, s.y, s.key.clone())).collect();
            keys.sort();
            self.row(&keys.into_iter().map(|k| k.2).collect::<Vec<_>>());
        }
        self.order();
    }

    /// These in a row from left to right, on one line at the bottom (as they stand on a desk).
    fn row(&mut self, keys: &[String]) {
        let deep = keys.iter().filter_map(|k| self.get(k)).map(|s| s.size().1).max().unwrap_or(0);
        let mut x = 0;
        for k in keys {
            if let Some(s) = self.screens.iter_mut().find(|s| s.key == *k) {
                let (w, h) = s.size();
                (s.x, s.y) = (x, deep - h);
                x += w;
            }
        }
        self.order();
    }

    /// This setup for the screens that are connected now: what is gone is left out, what is new stays
    /// as it is, only modes and abilities the screens have, and at least one of them is on.
    pub fn fit(&self, l: &Layout) -> Setup {
        let mut out = Setup { v: 1, screens: vec![] };
        for s in &l.screens {
            let mut w = self.get(&s.key).cloned().unwrap_or_else(|| Want { place: 1000 + s.priority, ..s.want() });
            let m = s.find(w.w, w.h, w.hz);
            match m {
                Some(m) => (w.w, w.h, w.hz) = (m.w, m.h, m.hz),
                // (no mode at all: nothing can be shown on it)
                None => w.on = false,
            }
            w.on |= s.on && !s.can_disable;
            w.name = s.title();
            w.vrr = s.vrr.map(|now| w.vrr.unwrap_or(now));
            w.hdr = s.hdr.map(|now| w.hdr.unwrap_or(now));
            w.wcg = s.wcg.map(|now| w.wcg.unwrap_or(now));
            out.screens.push(w);
        }
        // a mirror needs what it repeats, itself on and not repeating anything
        let firm: Vec<String> = out.placed().map(|s| s.key.clone()).collect();
        for s in &mut out.screens {
            if s.mirrors.as_ref().is_some_and(|m| !firm.contains(m)) {
                s.mirrors = None;
            }
        }
        if !out.screens.iter().any(|s| s.on) {
            // (the built-in one, else the one that is on now, else the first)
            let best = l.screens.iter().enumerate().filter(|(_, s)| !s.modes.is_empty()).max_by_key(|(i, s)| (s.panel, s.on, std::cmp::Reverse(*i))).map(|(i, _)| i);
            if let Some(i) = best {
                out.screens[i].on = true;
                out.screens[i].mirrors = None;
            }
        }
        out.order();
        // (all of it as it was saved: then also where everything stood, whatever that looks like)
        if !out.same(self) {
            out.settle();
        }
        out
    }

    /// Is this what `other` says, as far as anyone can see? (KDE rounds the scale.)
    pub fn same(&self, other: &Setup) -> bool {
        self.screens.len() == other.screens.len()
            && self.screens.iter().all(|a| {
                other.get(&a.key).is_some_and(|b| {
                    a.on == b.on
                        && (!a.on
                            || (a.w, a.h) == (b.w, b.h)
                                && same_hz(a.hz, b.hz)
                                && (a.scale - b.scale).abs() < 0.01
                                && a.turn == b.turn
                                && (a.place == 1) == (b.place == 1)
                                && a.mirrors == b.mirrors
                                && (a.mirrors.is_some() || (a.x - b.x).abs() <= 1 && (a.y - b.y).abs() <= 1)
                                && (a.vrr, a.hdr, a.wcg) == (b.vrr, b.hdr, b.wcg))
                })
            })
    }
}

// ------------------------------------------------------------------------------------- KDE's tools

/// The program that reads and changes the screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// `kscreen-doctor`: everything in one command
    Doctor,
    /// `kscreenctl`: one thing at a time
    Ctl,
}

/// Why the screens cannot be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// another desktop
    NotKde,
    /// an X11 session (or none)
    NotWayland,
    /// neither of KDE's two tools
    NoTool,
    /// it did not answer, or not in a way we know
    Failed(String),
}

fn fake() -> Option<PathBuf> {
    std::env::var_os("ANDALUS_SCREENS_FAKE").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Are the screens made up (no program is started, nothing real changes)?
pub fn is_fake() -> bool {
    fake().is_some()
}

/// Where a change of made-up screens is kept.
fn fake_now() -> PathBuf {
    state::dir().join("screens").join("fake.json")
}

pub fn tool() -> std::result::Result<Tool, Trouble> {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    if !env("XDG_CURRENT_DESKTOP").split(':').any(|d| d.eq_ignore_ascii_case("KDE")) {
        return Err(Trouble::NotKde);
    }
    if env("WAYLAND_DISPLAY").is_empty() {
        return Err(Trouble::NotWayland);
    }
    // (tests: ANDALUS_SCREENS_TOOL=kscreenctl leaves the other one out)
    let only = env("ANDALUS_SCREENS_TOOL");
    [("kscreen-doctor", Tool::Doctor), ("kscreenctl", Tool::Ctl)].into_iter().find(|(p, _)| (only.is_empty() || only == *p) && have(p)).map(|x| x.1).ok_or(Trouble::NoTool)
}

/// The screens as they are now. Starts a program: not for the window's own thread.
pub fn read() -> std::result::Result<Layout, Trouble> {
    if let Some(f) = fake() {
        let text = std::fs::read_to_string(&f).map_err(|e| Trouble::Failed(e.to_string()))?;
        let mut l = parse_doctor(&text, &BTreeMap::new()).map_err(Trouble::Failed)?;
        if let Some(s) = std::fs::read_to_string(fake_now()).ok().and_then(|t| Setup::parse(&t).ok()) {
            pretend(&mut l, &s);
        }
        return Ok(l);
    }
    let (prog, args): (&str, &[&str]) = match tool()? {
        Tool::Doctor => ("kscreen-doctor", &["-j"]),
        Tool::Ctl => ("kscreenctl", &["list-outputs", "--json"]),
    };
    let text = output_c(prog, args, 8).ok_or_else(|| Trouble::Failed(format!("{prog} did not answer")))?;
    let edid = edids();
    match prog {
        "kscreenctl" => parse_ctl(&text, &edid),
        _ => parse_doctor(&text, &edid),
    }
    .map_err(Trouble::Failed)
}

/// What a screen says about itself (its EDID), and where it is plugged in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edid {
    pub maker: String,
    pub model: String,
    /// everything that names it, as a hash
    id: String,
    mm: Option<(i32, i32)>,
    wrong_port: bool,
}

/// The first block of an EDID (VESA E-EDID 1.4, section 3).
fn parse_edid(b: &[u8]) -> Option<Edid> {
    if b.len() < 128 || b[..8] != [0, 255, 255, 255, 255, 255, 255, 0] {
        return None;
    }
    let m = u16::from_be_bytes([b[8], b[9]]);
    let maker: String = [m >> 10, m >> 5, m].iter().map(|v| (b'@' + (v & 31) as u8) as char).collect();
    let text = |tag: u8| {
        (0..4).map(|i| &b[54 + i * 18..72 + i * 18]).find(|d| d[..3] == [0, 0, 0] && d[3] == tag).map(|d| {
            let t = d[5..].split(|c| *c == b'\n').next().unwrap_or(&[]);
            t.iter().map(|c| if (32..127).contains(c) { *c as char } else { ' ' }).collect::<String>().trim().to_string()
        })
    };
    let model = text(0xfc).unwrap_or_default();
    // maker, product and serial number, and the serial number in words
    let mut id: Vec<u8> = b[8..16].to_vec();
    id.extend(text(0xff).unwrap_or_default().bytes());
    // the first timing has the size in millimetres, the header in centimetres
    let d = &b[54..72];
    let fine = (i32::from(d[12]) | (i32::from(d[14]) & 0xf0) << 4, i32::from(d[13]) | (i32::from(d[14]) & 0x0f) << 8);
    let mm = if d[..2] != [0, 0] && fine.0 > 0 { fine } else { (i32::from(b[21]) * 10, i32::from(b[22]) * 10) };
    Some(Edid { maker, model, id: crate::tweaks::task_hash(&id), mm: real_size(mm), wrong_port: false })
}

/// A size in millimetres that a screen can have (some say 0, or 16 x 9 for the shape).
fn real_size((w, h): (i32, i32)) -> Option<(i32, i32)> {
    (w >= 60 && h >= 60 && w < 5000 && h < 5000 && (w, h) != (160, 90) && (w, h) != (160, 100)).then_some((w, h))
}

/// By connector: what the kernel read from each screen.
fn edids() -> BTreeMap<String, Edid> {
    let drm = live::root().join("sys/class/drm");
    let mut v = BTreeMap::new();
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default().trim().to_string();
    let mut all: Vec<(String, String, Option<Edid>, bool)> = vec![];
    let mut cards: BTreeMap<String, bool> = BTreeMap::new();
    for e in std::fs::read_dir(&drm).into_iter().flatten().flatten() {
        let file = e.file_name().to_string_lossy().to_string();
        if !file.starts_with("card") {
            continue;
        }
        match file.split_once('-') {
            Some((card, conn)) => {
                let edid = std::fs::read(e.path().join("edid")).ok().and_then(|b| parse_edid(&b));
                all.push((card.into(), conn.into(), edid, read(e.path().join("status")) == "connected"));
            }
            None => {
                let d = e.path().join("device");
                let vram = read(d.join("mem_info_vram_total")).parse::<u64>().unwrap_or(0);
                // a card of its own: NVIDIA's (not a Tegra: those have no PCI class), or an AMD one
                // with memory that no processor's graphics has. Intel: not told apart, so not judged.
                let own = read(d.join("vendor")) == "0x10de" && read(d.join("class")).starts_with("0x03") || vram >= 6 << 30;
                cards.insert(file, own);
            }
        }
    }
    let desk = !all.iter().any(|(_, c, _, _)| is_panel(c));
    // (memory lent to a processor's graphics can be large too: only sure with one of each)
    let sure = desk && cards.len() == 2 && cards.values().filter(|o| **o).count() == 1;
    for (card, conn, edid, there) in all.into_iter().filter(|x| x.3) {
        let mut e = edid.unwrap_or_default();
        e.wrong_port = there && sure && cards.get(&card) == Some(&false);
        // (two cards with a connector of the same name: whose words these are cannot be told)
        if v.insert(conn.clone(), e).is_some() {
            v.insert(conn, Edid::default());
        }
    }
    v
}

fn is_panel(connector: &str) -> bool {
    ["eDP", "LVDS", "DSI"].iter().any(|p| connector.starts_with(p))
}

/// "DEL" + "DELL S2721DGF" → "DELL S2721DGF"; a bare number gets its maker's letters.
fn model_name(e: &Edid) -> String {
    match e.model.as_str() {
        "" if e.maker.is_empty() => String::new(),
        "" => e.maker.clone(),
        m if m.chars().next().is_some_and(|c| c.is_ascii_digit()) => format!("{} {m}", e.maker),
        m => m.to_string(),
    }
}

fn int(v: &Value) -> i32 {
    v.as_f64().unwrap_or(0.0).round() as i32
}

/// Fill in who each screen is and what mirrors what.
fn finish(mut screens: Vec<(i64, i64, Screen)>, edid: &BTreeMap<String, Edid>) -> Result<Layout> {
    let names: Vec<String> = screens.iter().map(|s| s.2.name.clone()).collect();
    for (id, _, s) in &mut screens {
        s.call = if names.iter().filter(|n| **n == s.name).count() > 1 { id.to_string() } else { s.name.clone() };
        // the connector goes into a command: only what connectors are made of
        if s.name.is_empty() || !s.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Err(format!("a connector with a strange name: {:?}", s.name));
        }
        let e = edid.get(&s.name);
        s.panel |= is_panel(&s.name);
        if let Some(e) = e {
            s.model = model_name(e);
            s.mm = s.mm.or(e.mm);
            s.wrong_port = e.wrong_port;
        }
        s.key = match e.filter(|e| !e.id.is_empty()) {
            Some(e) => e.id.clone(),
            None => s.name.clone(),
        };
    }
    let keys: Vec<String> = screens.iter().map(|s| s.2.key.clone()).collect();
    for (_, _, s) in &mut screens {
        if keys.iter().filter(|k| **k == s.key).count() > 1 {
            s.twin = true;
            s.key = format!("{}@{}", s.key, s.call);
        }
    }
    let ids: Vec<(i64, String)> = screens.iter().map(|(id, _, s)| (*id, s.key.clone())).collect();
    let mut out: Vec<Screen> = screens
        .into_iter()
        .map(|(_, of, mut s)| {
            s.mirrors = ids.iter().find(|(id, k)| of != 0 && *id == of && *k != s.key).map(|x| x.1.clone());
            s
        })
        .collect();
    out.sort_by(|a, b| (!a.on, a.x, a.y, &a.name).cmp(&(!b.on, b.x, b.y, &b.name)));
    Ok(Layout { screens: out })
}

/// `kscreen-doctor -j` (libkscreen's ConfigSerializer).
pub fn parse_doctor(text: &str, edid: &BTreeMap<String, Edid>) -> Result<Layout> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("kscreen-doctor: {e}"))?;
    let outputs = v["outputs"].as_array().ok_or("kscreen-doctor: no outputs")?;
    let mut all = vec![];
    for o in outputs.iter().filter(|o| o["connected"].as_bool() == Some(true)) {
        let modes: Vec<Mode> = modes(&o["modes"], |m| &m["size"]);
        let at = |id: &Value| id.as_str().and_then(|id| modes.iter().position(|m| m.id == id));
        let on = o["enabled"].as_bool();
        let turn = o["rotation"].as_u64().filter(|r| r.is_power_of_two()).and_then(|r| Turn::ALL.get(r.trailing_zeros() as usize)).copied().unwrap_or(Turn::None);
        let (mode, preferred) = (at(&o["currentModeId"]), o["preferredModes"].as_array().and_then(|p| p.iter().find_map(at)));
        // (for pictures and tests: what the kernel would have said)
        let said = o["model"].as_str().unwrap_or_default().to_string();
        let mut s = Screen {
            name: o["name"].as_str().unwrap_or_default().into(),
            call: String::new(),
            key: String::new(),
            model: said,
            twin: false,
            // (KScreen leaves it out for a screen that cannot be switched off)
            on: on.unwrap_or(true) && mode.is_some(),
            can_disable: on.is_some(),
            mode,
            preferred,
            modes,
            x: int(&o["pos"]["x"]),
            y: int(&o["pos"]["y"]),
            scale: o["scale"].as_f64().unwrap_or(1.0),
            turn,
            priority: o["priority"].as_i64().unwrap_or(0),
            mirrors: None,
            vrr: o["vrrPolicy"].as_i64().and_then(|p| [Vrr::Never, Vrr::Always, Vrr::Automatic].get(p as usize).copied()),
            hdr: o["hdr"].as_bool(),
            wcg: o["wcg"].as_bool(),
            mm: real_size((int(&o["sizeMM"]["width"]), int(&o["sizeMM"]["height"]))),
            // KScreen::Output::Panel
            panel: o["type"].as_i64() == Some(7),
            wrong_port: false,
        };
        if s.scale <= 0.0 {
            s.scale = 1.0;
        }
        all.push((o["id"].as_i64().unwrap_or(-1), o["replicationSource"].as_i64().unwrap_or(0), s));
    }
    if is_fake() || cfg!(test) {
        // what the samples say about the screens stands in for the kernel's word
        let e: BTreeMap<String, Edid> = outputs
            .iter()
            .filter_map(|o| {
                let model = o["model"].as_str()?;
                let id = crate::tweaks::task_hash(format!("{model}{}", o["serial"].as_str().unwrap_or("")).as_bytes());
                Some((o["name"].as_str()?.to_string(), Edid { model: model.into(), id, wrong_port: o["wrongPort"].as_bool() == Some(true), ..Default::default() }))
            })
            .collect();
        if !e.is_empty() {
            return finish(all, &e);
        }
    }
    finish(all, edid)
}

fn modes<'a>(v: &'a Value, size: fn(&'a Value) -> &'a Value) -> Vec<Mode> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let (id, s) = (m["id"].as_str()?, size(m));
            let m = Mode { id: id.into(), w: int(&s["width"]), h: int(&s["height"]), hz: (m["refreshRate"].as_f64()? * 1000.0).round() / 1000.0 };
            (m.w > 0 && m.h > 0 && m.hz > 0.0 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(m)
        })
        .collect()
}

/// `kscreenctl list-outputs --json`.
pub fn parse_ctl(text: &str, edid: &BTreeMap<String, Edid>) -> Result<Layout> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("kscreenctl: {e}"))?;
    let mut all = vec![];
    for (n, o) in v.as_array().ok_or("kscreenctl: no outputs")?.iter().enumerate() {
        let list = o["modes"].as_array().cloned().unwrap_or_default();
        let modes: Vec<Mode> = modes(&o["modes"], |m| &m["resolution"]);
        let at = |what: &str| list.iter().find(|m| m[what].as_bool() == Some(true)).and_then(|m| m["id"].as_str()).and_then(|id| modes.iter().position(|m| m.id == id));
        let can = |c: &str| o["capabilities"].as_array().is_some_and(|l| l.iter().any(|x| x.as_str() == Some(c)));
        let (mode, preferred) = (at("current"), at("preferred"));
        let r = o["rotation"].as_str().unwrap_or("");
        let turn = Turn::ALL.into_iter().find(|t| t.degrees() == r || t.word() == r).unwrap_or(Turn::None);
        let s = Screen {
            name: o["name"].as_str().unwrap_or_default().into(),
            call: String::new(),
            key: String::new(),
            model: String::new(),
            twin: false,
            on: o["enabled"].as_bool().unwrap_or(true) && mode.is_some(),
            can_disable: can("disable"),
            mode,
            preferred,
            x: int(&o["position"]["x"]),
            y: int(&o["position"]["y"]),
            scale: o["scale"].as_f64().filter(|s| *s > 0.0).unwrap_or(1.0),
            turn,
            priority: o["priority"].as_i64().unwrap_or(0),
            mirrors: None,
            vrr: can("vrr").then(|| [Vrr::Never, Vrr::Always].into_iter().find(|v| o["vrrPolicy"].as_str() == Some(v.word())).unwrap_or(Vrr::Automatic)),
            hdr: can("hdr").then(|| o["hdr"].as_bool() == Some(true)),
            wcg: can("wcg").then(|| o["wcg"].as_bool() == Some(true)),
            mm: None,
            panel: false,
            wrong_port: false,
            modes,
        };
        // (it numbers the outputs of KScreen, but does not say the number: they come in its order)
        all.push((n as i64 + 1, o["replicaOf"].as_i64().unwrap_or(0), s));
    }
    let l = finish(all, edid)?;
    // (it takes names only)
    if l.screens.iter().any(|s| s.call != s.name) {
        return Err("two connectors with the same name".into());
    }
    Ok(l)
}

/// The connectors a setup is about, with their modes.
fn pairs<'a>(l: &'a Layout, s: &'a Setup) -> Result<Vec<(&'a Screen, &'a Want, &'a Mode)>> {
    if !s.screens.iter().any(|w| w.on) {
        return Err("at least one screen has to stay on".into());
    }
    let mut v = vec![];
    for w in &s.screens {
        let o = l.screen(&w.key).ok_or_else(|| format!("{} is not connected", w.name))?;
        match o.modes.iter().find(|m| (m.w, m.h) == (w.w, w.h) && same_hz(m.hz, w.hz)).or(o.now()).or(o.modes.first()) {
            Some(m) if !w.on || (m.w, m.h) == (w.w, w.h) && same_hz(m.hz, w.hz) => v.push((o, w, m)),
            None if !w.on => {}
            _ => return Err(format!("{} does not offer {}x{} at {} Hz", w.name, w.w, w.h, w.hz)),
        }
    }
    // (the main one first: each place is set after the ones before it)
    v.sort_by_key(|(_, w, _)| (!w.on, w.place));
    Ok(v)
}

/// A scale as both tools read it (KDE counts in 120ths).
fn scale(v: f64) -> String {
    let t = format!("{v:.6}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The whole of `s` as one command for kscreen-doctor.
pub fn doctor_args(l: &Layout, s: &Setup) -> Result<Vec<String>> {
    let mut a = vec![];
    let all = pairs(l, s)?;
    for (o, w, m) in &all {
        let mut put = |what: String| a.push(format!("output.{}.{what}", o.call));
        if !w.on {
            if o.on {
                put("disable".into());
            }
            continue;
        }
        if o.can_disable {
            put("enable".into());
        }
        put(format!("mode.{}", m.id));
        put(format!("scale.{}", scale(w.scale)));
        put(format!("rotation.{}", w.turn.word()));
        put(format!("position.{},{}", w.x, w.y));
        match w.mirrors.as_ref().and_then(|k| l.screen(k)) {
            Some(of) => put(format!("mirror.{}", of.call)),
            None => put("mirror.none".into()),
        }
        if let (Some(v), true) = (w.vrr, o.vrr.is_some()) {
            put(format!("vrrpolicy.{}", v.word()));
        }
        for (what, v, can) in [("hdr", w.hdr, o.hdr), ("wcg", w.wcg, o.wcg)] {
            if let (Some(v), Some(_)) = (v, can) {
                put(format!("{what}.{}", if v { "enable" } else { "disable" }));
            }
        }
    }
    // after all are on: the places are counted among those that are
    for (o, w, _) in all.iter().filter(|x| x.1.on) {
        a.push(format!("output.{}.priority.{}", o.call, w.place.max(1)));
    }
    Ok(a)
}

/// The same for kscreenctl, one command after the other: first what is to be on, last what goes off.
pub fn ctl_args(l: &Layout, s: &Setup) -> Result<Vec<Vec<String>>> {
    let all = pairs(l, s)?;
    let mut a: Vec<Vec<String>> = vec![];
    let mut put = |o: &Screen, c: &[&str]| a.push(std::iter::once(o.call.as_str()).chain(c.iter().copied()).map(String::from).collect());
    let on = || all.iter().filter(|x| x.1.on);
    for (o, w, m) in on() {
        if !o.on {
            put(o, &["set-enabled", "true"]);
        }
        if o.mirrors.is_some() && o.mirrors != w.mirrors {
            put(o, &["set-replica-of", "none"]);
        }
        put(o, &["set-mode", &m.id]);
        put(o, &["set-rotation", w.turn.degrees()]);
        put(o, &["set-scale", &format!("{}%", scale(w.scale * 100.0))]);
        if let (Some(v), true) = (w.vrr, o.vrr.is_some()) {
            put(o, &["set-vrr-policy", v.word()]);
        }
        for (what, v, can) in [("set-hdr", w.hdr, o.hdr), ("set-wcg", w.wcg, o.wcg)] {
            if let (Some(v), Some(_)) = (v, can) {
                put(o, &[what, if v { "true" } else { "false" }]);
            }
        }
    }
    // (another size pushes the neighbours: where they stand comes after all sizes)
    for (o, w, _) in on() {
        put(o, &["set-position", &w.x.to_string(), &w.y.to_string()]);
    }
    for (o, w, _) in on() {
        if let Some(of) = w.mirrors.as_ref().and_then(|k| l.screen(k)) {
            put(o, &["set-replica-of", &of.call]);
        }
    }
    for (o, w, _) in on() {
        put(o, &["set-priority", &w.place.max(1).to_string()]);
    }
    for (o, _, _) in all.iter().filter(|x| !x.1.on && x.0.on) {
        put(o, &["set-enabled", "false"]);
    }
    Ok(a)
}

/// Change the screens to `s` and see that they are ([`crate::screenguard`] is the way to call it).
pub(crate) fn apply(l: &Layout, s: &Setup) -> Result<()> {
    if is_fake() {
        doctor_args(l, s)?;
        let p = fake_now();
        std::fs::create_dir_all(p.parent().unwrap_or(&p)).map_err(|e| e.to_string())?;
        return std::fs::write(&p, s.json()).map_err(|e| e.to_string());
    }
    match tool().map_err(|t| format!("{t:?}"))? {
        Tool::Doctor => {
            let a = doctor_args(l, s)?;
            output_c("kscreen-doctor", &a.iter().map(String::as_str).collect::<Vec<_>>(), 12).ok_or("kscreen-doctor did not answer")?;
        }
        Tool::Ctl => {
            for a in ctl_args(l, s)? {
                output_c("kscreenctl", &a.iter().map(String::as_str).collect::<Vec<_>>(), 8).ok_or_else(|| format!("kscreenctl {} failed", a.join(" ")))?;
            }
        }
    }
    // it takes the screens a moment
    let mut now = None;
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        now = read().ok().map(|l| l.setup());
        if now.as_ref().is_some_and(|n| n.same(s)) {
            return Ok(());
        }
    }
    Err(match now {
        Some(_) => "the screens did not take this setup".into(),
        None => "the screens could not be read again".into(),
    })
}

/// Made-up screens as `s` has them.
fn pretend(l: &mut Layout, s: &Setup) {
    for o in &mut l.screens {
        let Some(w) = s.get(&o.key) else { continue };
        o.mode = o.modes.iter().position(|m| (m.w, m.h) == (w.w, w.h) && same_hz(m.hz, w.hz));
        (o.on, o.x, o.y, o.scale, o.turn, o.priority) = (w.on && o.mode.is_some(), w.x, w.y, w.scale, w.turn, w.place);
        (o.mirrors, o.vrr, o.hdr, o.wcg) = (w.mirrors.clone(), w.vrr, w.hdr, w.wcg);
    }
}

// ------------------------------------------------------------------------------------- checks

/// Something worth knowing about a screen (its key), in facts; the window has the words.
#[derive(Debug, Clone, PartialEq)]
pub enum Finding {
    /// it could be faster at this very size
    Slow { key: String, now: f64, best: f64 },
    /// not the size it is made for: blurry
    NotNative { key: String, now: (i32, i32), native: (i32, i32) },
    /// on the processor's graphics although there is a card
    WrongPort { key: String },
    /// letters much smaller or larger than usual
    Scale { key: String, now: f64, good: f64 },
    /// it can follow the picture's own speed, and may not
    VrrOff { key: String },
    /// HDR is on: ordinary programs can look pale
    HdrOn { key: String },
    /// the screens have different scales: old programs are blurry on one of them
    MixedScales,
    /// two the same without a serial number: known by their connector only
    Twins,
}

impl Finding {
    /// Does it stand in the way of a good picture (or is it just good to know)?
    pub fn matters(&self) -> bool {
        matches!(self, Finding::Slow { .. } | Finding::NotNative { .. } | Finding::WrongPort { .. })
    }
}

pub fn check(l: &Layout) -> Vec<Finding> {
    let mut v = vec![];
    let on = || l.screens.iter().filter(|s| s.on);
    for s in on() {
        let Some(m) = s.now() else { continue };
        if s.wrong_port {
            v.push(Finding::WrongPort { key: s.key.clone() });
        }
        // (75 instead of 60 is worth it, 60 instead of 59.94 is not)
        if let Some(best) = s.best_hz().filter(|b| *b > m.hz * 1.08) {
            v.push(Finding::Slow { key: s.key.clone(), now: m.hz, best });
        }
        if let Some(n) = s.native().filter(|n| s.mirrors.is_none() && i64::from(n.0) * i64::from(n.1) > i64::from(m.w) * i64::from(m.h)) {
            v.push(Finding::NotNative { key: s.key.clone(), now: (m.w, m.h), native: n });
        }
    }
    for s in on() {
        if let Some(good) = s.good_scale().filter(|g| s.mirrors.is_none() && (g - s.scale).abs() >= 0.5) {
            v.push(Finding::Scale { key: s.key.clone(), now: s.scale, good });
        }
        if s.vrr == Some(Vrr::Never) {
            v.push(Finding::VrrOff { key: s.key.clone() });
        }
        if s.hdr == Some(true) {
            v.push(Finding::HdrOn { key: s.key.clone() });
        }
    }
    let scales: Vec<f64> = on().filter(|s| s.mirrors.is_none()).map(|s| s.scale).collect();
    if scales.iter().any(|s| (s - scales[0]).abs() > 0.01) {
        v.push(Finding::MixedScales);
    }
    if l.screens.iter().any(|s| s.twin) {
        v.push(Finding::Twins);
    }
    v
}

// ------------------------------------------------------------------------------------- presets

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preset {
    /// the others to the right of the main screen
    Right,
    Left,
    /// all show what the main screen shows
    Mirror,
    /// this one alone
    Only(String),
    /// the television alone
    Tv,
    /// for games: the fastest screen is the main one, at its best speed, with VRR when games want it
    Game,
}

/// The presets that make sense for these screens.
pub fn presets(l: &Layout) -> Vec<Preset> {
    let usable: Vec<&Screen> = l.screens.iter().filter(|s| !s.modes.is_empty()).collect();
    let mut v = vec![];
    if usable.len() > 1 {
        v.extend([Preset::Right, Preset::Left, Preset::Mirror]);
        // (switching a screen off has to be possible for the others)
        let alone = |k: &str| l.screens.iter().all(|s| s.key == k || s.can_disable || !s.on);
        v.extend(usable.iter().filter(|s| !s.tv() && alone(&s.key)).map(|s| Preset::Only(s.key.clone())));
        if usable.iter().any(|s| s.tv() && alone(&s.key)) {
            v.push(Preset::Tv);
        }
    }
    v
}

/// A screen that was off comes on at its own size and best speed.
fn turn_on(l: &Layout, w: &mut Want) {
    if !w.on {
        if let Some((s, (x, y))) = l.screen(&w.key).and_then(|s| Some((s, s.native()?))) {
            (w.w, w.h, w.hz) = (x, y, s.speeds(x, y).first().copied().unwrap_or(w.hz));
            w.on = !s.modes.is_empty();
        }
    }
}

/// The fastest screen that is on; the main one, when it is as fast.
pub fn game_screen(l: &Layout) -> Option<&Screen> {
    let main = l.main().map(|m| m.key.clone());
    l.screens.iter().filter(|s| s.on && s.mirrors.is_none()).max_by(|a, b| {
        let of = |s: &Screen| s.best_hz().unwrap_or(0.0).round();
        of(a).total_cmp(&of(b)).then((Some(&a.key) == main.as_ref()).cmp(&(Some(&b.key) == main.as_ref())))
    })
}

pub fn preset(l: &Layout, p: &Preset) -> Setup {
    let mut s = l.setup();
    let main = l.main().map(|m| m.key.clone()).unwrap_or_default();
    match p {
        Preset::Right | Preset::Left => {
            let mut rest: Vec<(bool, i32, String)> = vec![];
            for w in &mut s.screens {
                w.mirrors = None;
                let was = w.on;
                turn_on(l, w);
                if w.key != main && w.on {
                    rest.push((!was, w.x, w.key.clone()));
                }
            }
            rest.sort();
            let mut keys: Vec<String> = rest.into_iter().map(|r| r.2).collect();
            keys.insert(if *p == Preset::Right { 0 } else { keys.len() }, main);
            s.row(&keys);
        }
        Preset::Mirror => {
            for w in &mut s.screens {
                turn_on(l, w);
                w.mirrors = (w.key != main).then(|| main.clone());
            }
        }
        Preset::Only(k) => only(l, &mut s, k),
        Preset::Tv => {
            if let Some(t) = l.screens.iter().filter(|s| s.tv() && !s.modes.is_empty()).max_by(|a, b| a.inches().unwrap_or(0.0).total_cmp(&b.inches().unwrap_or(0.0))) {
                only(l, &mut s, &t.key.clone());
                let (now, good) = (t.scale, t.good_scale());
                if let (false, Some(g)) = (t.on, good.filter(|g| (g - now).abs() > 0.01)) {
                    s.change(&t.key.clone(), |w| w.scale = g);
                }
            }
        }
        Preset::Game => {
            if let Some(g) = game_screen(l) {
                let (key, best) = (g.key.clone(), g.best_hz());
                if let Some(w) = s.screens.iter_mut().find(|w| w.key == key) {
                    w.hz = best.unwrap_or(w.hz);
                    if w.vrr.is_some() {
                        w.vrr = Some(Vrr::Automatic);
                    }
                }
                s.set_main(&key);
            }
        }
    }
    s.settle();
    s
}

fn only(l: &Layout, s: &mut Setup, key: &str) {
    for w in &mut s.screens {
        w.mirrors = None;
        if w.key == key {
            turn_on(l, w);
            w.place = 1;
        } else {
            w.on = false;
        }
    }
}

// ------------------------------------------------------------------------------------- saved setups

/// A setup the person gave a name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub name: String,
    pub setup: Setup,
}

/// `screens/own.json`: by set of screens.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Shelf {
    v: u32,
    #[serde(default)]
    sets: BTreeMap<String, Vec<Own>>,
    /// how each set was before the game setup
    #[serde(default)]
    before_game: BTreeMap<String, Setup>,
}

/// The longest name of a saved setup, and how many a set may have.
pub const NAME: usize = 40;
pub const MOST: usize = 12;

pub(crate) fn dir() -> PathBuf {
    state::dir().join("screens")
}

/// None: there is a file and it cannot be read; it must not be written over.
fn shelf() -> Result<Shelf> {
    match std::fs::read_to_string(dir().join("own.json")) {
        Ok(t) => {
            let s: Shelf = serde_json::from_str(&t).map_err(|e| format!("own.json: {e}"))?;
            if s.v == 1 { Ok(s) } else { Err("own.json: saved by a newer Andalus".into()) }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Shelf { v: 1, ..Default::default() }),
        Err(e) => Err(format!("own.json: {e}")),
    }
}

/// Written beside it first: a full disk or a crash never leaves half a file.
pub(crate) fn write(name: &str, text: &str) -> Result<()> {
    use std::io::Write;
    let d = dir();
    let err = |e: std::io::Error| format!("{}: {e}", d.join(name).display());
    std::fs::create_dir_all(&d).map_err(err)?;
    let tmp = d.join(format!(".{name}.new"));
    let mut f = std::fs::File::create(&tmp).map_err(err)?;
    f.write_all(text.as_bytes()).and_then(|()| f.sync_all()).map_err(err)?;
    std::fs::rename(&tmp, d.join(name)).map_err(err)
}

fn change_shelf(f: impl FnOnce(&mut Shelf) -> Result<()>) -> Result<()> {
    let mut s = shelf()?;
    f(&mut s)?;
    write("own.json", &serde_json::to_string_pretty(&s).map_err(|e| e.to_string())?)
}

/// The saved setups of exactly these screens.
pub fn own(l: &Layout) -> Vec<Own> {
    shelf().ok().and_then(|mut s| s.sets.remove(&l.set())).unwrap_or_default().into_iter().filter(|o| Setup::parse(&o.setup.json()).is_ok()).collect()
}

/// Save how it is now under a name (the same name again: replaced).
pub fn save_own(l: &Layout, name: &str) -> Result<()> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME).collect();
    if name.is_empty() {
        return Err("a name is needed".into());
    }
    change_shelf(|s| {
        let v = s.sets.entry(l.set()).or_default();
        v.retain(|o| o.name != name);
        if v.len() >= MOST {
            return Err("too many saved setups for these screens".into());
        }
        v.push(Own { name, setup: l.setup() });
        Ok(())
    })
}

pub fn forget_own(l: &Layout, name: &str) -> Result<()> {
    change_shelf(|s| {
        if let Some(v) = s.sets.get_mut(&l.set()) {
            v.retain(|o| o.name != name);
        }
        s.sets.retain(|_, v| !v.is_empty());
        Ok(())
    })
}

/// How it was before the game setup, while that is still in effect.
pub fn before_game(l: &Layout) -> Option<Setup> {
    let b = shelf().ok()?.before_game.remove(&l.set())?;
    let b = Setup::parse(&b.json()).ok()?.fit(l);
    let now = l.setup();
    (now.same(&preset(l, &Preset::Game)) && !b.same(&now)).then_some(b)
}

/// Remember (or forget) how these screens were before the game setup.
pub fn keep_before_game(l: &Layout, before: Option<&Setup>) -> Result<()> {
    change_shelf(|s| {
        match before {
            Some(b) => s.before_game.insert(l.set(), b.clone()),
            None => s.before_game.remove(&l.set()),
        };
        Ok(())
    })
}

// ------------------------------------------------------------------------------------- history

/// The key of a change of these screens in the journal: the set, and their names for people.
pub fn journal_key(l: &Layout) -> String {
    let mut n: Vec<String> = l.screens.iter().map(|s| s.title().replace('|', " ")).collect();
    n.sort();
    format!("{}|{}", l.set(), n.join(", "))
}

/// The setup now, for a key of the journal; None when these screens are not (all) connected.
pub fn live(key: &str) -> Option<Option<String>> {
    let l = read().ok()?;
    (key.split('|').next() == Some(l.set().as_str())).then(|| Some(l.setup().json()))
}

#[cfg(test)]
#[path = "screens_tests.rs"]
mod tests;
