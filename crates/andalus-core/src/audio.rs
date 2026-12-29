//! Sound: the outputs and microphones, how loud each is, and the programs that play now.
//!
//! Read and set through `pactl` (PipeWire answers it, PulseAudio too): one `pactl -f json list` tells
//! everything, `pactl subscribe` says when to ask again ([`Watch`]). Only what a person sets on the
//! page is ever written, and a number above 100 % never is. No microphone is opened here: doing so
//! would put a Bluetooth headset into its call mode.
//!
//! - **A device whose sockets all say "not available" is left out** (the motherboard's inputs are
//!   listed with nothing in them), unless it is the chosen one. "Unknown" counts as there.
//! - **The names** come from what the device says of itself where that is a name people know (a
//!   screen's, a headset's); the PC's own sockets have words of ours ([`Place`]).
//! - **Programs**: one row per program, however many streams it has ([`Program`]). What a stream calls
//!   itself can be a web page's title or a file's path: it is never kept.
//! - A program moved to the output that is the chosen one follows that choice again; "where the PC
//!   plays" is therefore a move to it.
//!
//! `ANDALUS_AUDIO_FAKE=<folder>` stands in for all of it: `list.json`, `info.json` and `pinned.txt` are
//! the answers, and what would be set is added to `asked.txt`. No program is started then.
use crate::live::Apps;
use crate::phone::clean_name;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

/// What 100 % is in PulseAudio's own numbers.
const FULL: f64 = 65536.0;
/// Further from the middle than this counts as moved.
const MIDDLE: f64 = 0.04;

// ------------------------------------------------------------------------------------- how loud

/// The loudness of every channel; 1.0 is 100 %.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Volume(Vec<f64>);

impl Volume {
    fn read(v: &Value) -> Volume {
        let map = v.as_object();
        // (a JSON object has no order: left and right are asked for by name)
        let of = |k: &str| map?.get(k)?.get("value")?.as_f64().map(|n| n / FULL);
        let known = [of("front-left"), of("front-right")];
        if let ([Some(l), Some(r)], Some(2)) = (known, map.map(|m| m.len())) {
            return Volume(vec![l, r]);
        }
        Volume(map.into_iter().flat_map(|m| m.values()).filter_map(|c| c.get("value")?.as_f64()).map(|n| n / FULL).collect())
    }

    /// The loudest channel: what the page calls the volume.
    pub fn level(&self) -> f64 {
        self.0.iter().copied().fold(0.0, f64::max)
    }

    /// -1 (left only) to 1 (right only); None: it has not two channels.
    pub fn balance(&self) -> Option<f64> {
        let [l, r] = self.0[..] else { return None };
        let top = l.max(r);
        Some(if top <= 0.0 { 0.0 } else { (r - l) / top })
    }
}

/// How the channels stand to each other: kept beside the volume, for at 0 % nobody else knows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mix(Vec<f64>);

impl Mix {
    /// From what is heard now; silent channels say nothing, so `before` stays then.
    pub fn of(v: &Volume, before: Option<&Mix>) -> Mix {
        let top = v.level();
        if top > 0.0 {
            return Mix(v.0.iter().map(|c| c / top).collect());
        }
        match before {
            Some(m) if m.0.len() == v.0.len() => m.clone(),
            _ => Mix(vec![1.0; v.0.len()]),
        }
    }

    pub fn balance(&self) -> Option<f64> {
        Volume(self.0.clone()).balance()
    }

    /// The same with another balance; near the middle it is the middle.
    pub fn balanced(&self, b: f64) -> Mix {
        if self.0.len() != 2 {
            return self.clone();
        }
        let b = if b.is_finite() && b.abs() > MIDDLE { b.clamp(-1.0, 1.0) } else { 0.0 };
        Mix(vec![1.0 - b.max(0.0), 1.0 + b.min(0.0)])
    }

    /// Every channel at this loudness, never above 100 %.
    fn at(&self, level: f64) -> Vec<u32> {
        let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
        self.0.iter().map(|c| (c * level * FULL).round() as u32).collect()
    }
}

// ------------------------------------------------------------------------------------- the devices

/// What a device is, as people would say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// a screen or television
    Screen,
    Usb,
    Bluetooth,
    /// built into the PC
    Speakers,
    /// the PC's socket for headphones
    Headphones,
    /// the PC's socket for loudspeakers
    Line,
    /// S/PDIF
    Digital,
    /// built into the PC, or in its socket
    Mic,
    MicFront,
    MicBack,
    /// the PC's socket for sound from another device
    LineIn,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// what PipeWire calls it: for the commands and to know it again; never shown
    pub id: String,
    index: u64,
    pub place: Place,
    /// the name it gives itself; empty where our own word for its [`Place`] is better
    pub name: String,
    /// the driver's words for it (for a tooltip)
    pub driver: String,
    pub volume: Volume,
    pub muted: bool,
    /// false: nothing is in its socket (only the chosen device is listed then)
    pub there: bool,
    card: String,
}

/// A socket with something in it that its sound card does not use now.
#[derive(Debug, Clone, PartialEq)]
pub struct Unused {
    pub card: String,
    /// the card's setting that uses it, and the one it has now (the way back)
    pub profile: String,
    pub before: String,
    pub place: Place,
    pub name: String,
}

/// The two ways a Bluetooth headset can sound.
#[derive(Debug, Clone, PartialEq)]
pub struct Headset {
    pub card: String,
    /// the settings for the best sound and for calls
    pub best: String,
    pub calls: String,
    pub in_call: bool,
}

/// A program that plays, with all its streams.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// the same for as long as it plays
    pub key: String,
    /// empty: it does not say who it is
    pub name: String,
    /// its desktop file, for the picture
    pub desktop: Option<String>,
    /// its number at Steam, for the picture
    pub steam: Option<u32>,
    pub level: f64,
    pub muted: bool,
    pub paused: bool,
    /// the output it is kept at; None: where the PC plays
    pub kept: Option<String>,
    streams: Vec<Stream>,
}

#[derive(Debug, Clone, PartialEq)]
struct Stream {
    index: u64,
    mix: Mix,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Audio {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    /// the ids of the chosen ones; empty when there is none
    pub output: String,
    pub input: String,
    pub unused: Vec<Unused>,
    pub headsets: Vec<Headset>,
    pub programs: Vec<Program>,
}

impl Audio {
    pub fn out(&self) -> Option<&Device> {
        self.outputs.iter().find(|d| d.id == self.output)
    }

    pub fn mic(&self) -> Option<&Device> {
        self.inputs.iter().find(|d| d.id == self.input)
    }

    /// The call mode of the headset the sound comes from now.
    pub fn headset(&self) -> Option<&Headset> {
        let card = &self.out()?.card;
        self.headsets.iter().find(|h| h.card == *card)
    }
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn prop<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get("properties").map_or("", |p| text(p, k))
}

fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

/// Empty for the words drivers use when they have no name.
fn said(s: &str) -> String {
    let s = clean_name(s);
    let none = ["", "(null)", "n/a", "USB Audio", "USB Audio Device", "Bluetooth", "HDMI", "Generic"];
    if none.iter().any(|n| s.eq_ignore_ascii_case(n)) { String::new() } else { s }
}

fn place(d: &Value, port: &str, input: bool) -> Place {
    let bus = prop(d, "device.bus");
    let kind = port.to_ascii_lowercase();
    if bus == "bluetooth" || prop(d, "device.api") == "bluez5" {
        return Place::Bluetooth;
    }
    if kind == "hdmi" {
        return Place::Screen;
    }
    // (some boards have their sockets on an inner USB line, with the names of sockets)
    if bus == "usb" {
        return if kind == "spdif" { Place::Digital } else { Place::Usb };
    }
    let words = format!("{} {}", text(d, "active_port"), text(d, "description")).to_ascii_lowercase();
    match (input, kind.as_str()) {
        (_, "spdif") => Place::Digital,
        (false, "speaker") => Place::Speakers,
        (false, "headphones" | "headset") => Place::Headphones,
        (false, "line") => Place::Line,
        (true, "line") => Place::LineIn,
        (true, "mic" | "headset") if words.contains("front") => Place::MicFront,
        (true, "mic" | "headset") if words.contains("rear") => Place::MicBack,
        (true, "mic" | "headset") => Place::Mic,
        _ => Place::Other,
    }
}

fn device(d: &Value, input: bool) -> Option<Device> {
    let id = text(d, "name");
    // the sound of an output is no microphone; PipeWire's stand-in is no output
    let echo = id.ends_with(".monitor") || prop(d, "device.class") == "monitor" || input && !["", "n/a"].contains(&text(d, "monitor_source"));
    if id.is_empty() || id.starts_with('-') || echo || id == "auto_null" {
        return None;
    }
    let ports: Vec<&Value> = list(d, "ports").collect();
    let there = ports.is_empty() || ports.iter().any(|p| text(p, "availability") != "not available");
    let port = ports.iter().find(|p| text(p, "name") == text(d, "active_port")).map_or("", |p| text(p, "type"));
    let place = place(d, port, input);
    let own = || [prop(d, "node.nick"), prop(d, "device.product.name")].into_iter().map(said).find(|s| !s.is_empty()).unwrap_or_default();
    let words = || said(text(d, "description"));
    let name = match place {
        Place::Screen => own(),
        // (its other names are the driver's; the description is what its owner called it)
        Place::Bluetooth => Some(words()).filter(|w| !w.is_empty()).unwrap_or_else(own),
        Place::Usb => Some(own()).filter(|w| !w.is_empty()).unwrap_or_else(words),
        Place::Other => words(),
        _ => String::new(),
    };
    Some(Device {
        id: id.into(),
        index: d.get("index").and_then(Value::as_u64)?,
        place,
        name,
        driver: clean_name(text(d, "description")),
        volume: Volume::read(d.get("volume")?),
        muted: d.get("mute").and_then(Value::as_bool).unwrap_or(false),
        there,
        card: prop(d, "device.name").into(),
    })
}

/// The devices of one side; the ones with nothing in them only when chosen.
fn devices(all: &Value, input: bool, chosen: &str) -> Vec<Device> {
    list(all, if input { "sources" } else { "sinks" }).filter_map(|d| device(d, input)).filter(|d| d.there || d.id == chosen).collect()
}

/// The profile with this many outputs that suits best; (name, how good).
fn best<'a>(card: &'a Value, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let p = card.get("profiles")?;
    let good = |n: &&str| p.get(n).is_some_and(|p| p.get("available").and_then(Value::as_bool) == Some(true) && p.get("sinks").and_then(Value::as_u64) > Some(0));
    names.filter(|n| *n != "pro-audio").filter(good).max_by_key(|n| p[*n].get("priority").and_then(Value::as_u64))
}

fn unused(card: &Value) -> Vec<Unused> {
    let now = text(card, "active_profile");
    let mut v = vec![];
    // (all of the card's sockets as they are)
    if now == "pro-audio" || prop(card, "device.api") == "bluez5" {
        return v;
    }
    for port in card.get("ports").and_then(Value::as_object).into_iter().flat_map(|m| m.values()) {
        let of = || list(port, "profiles").filter_map(Value::as_str);
        if text(port, "availability") != "available" || of().any(|p| p == now) {
            continue;
        }
        let Some(profile) = best(card, of()) else { continue };
        let place = match text(port, "type").to_ascii_lowercase().as_str() {
            "hdmi" => Place::Screen,
            "headphones" | "headset" => Place::Headphones,
            "line" => Place::Line,
            "spdif" => Place::Digital,
            "speaker" => Place::Speakers,
            _ => continue,
        };
        let name = if place == Place::Screen { said(prop(port, "device.product.name")) } else { String::new() };
        v.push(Unused { card: text(card, "name").into(), profile: profile.into(), before: now.into(), place, name });
    }
    v
}

fn headset(card: &Value) -> Option<Headset> {
    if prop(card, "device.api") != "bluez5" {
        return None;
    }
    let names = || card.get("profiles").and_then(Value::as_object).into_iter().flat_map(|m| m.keys()).map(String::as_str);
    let calls = |n: &&str| n.starts_with("headset-head-unit") || n.starts_with("handsfree");
    let now = text(card, "active_profile");
    Some(Headset {
        card: text(card, "name").into(),
        best: best(card, names().filter(|n| n.starts_with("a2dp") || n.starts_with("bap-duplex") || n.starts_with("bap-sink")))?.into(),
        calls: best(card, names().filter(calls))?.into(),
        in_call: calls(&now),
    })
}

// ------------------------------------------------------------------------------------- the programs

/// What helps to name a program: the menu, Steam's games, and what the processes are.
struct Names {
    apps: Apps,
    games: BTreeMap<u32, String>,
    root: PathBuf,
}

impl Names {
    fn read(root: &Path) -> Names {
        let lib = crate::steamlib::read_home(&crate::data::home());
        Names { apps: Apps::read(root), games: lib.games.into_iter().map(|g| (g.id, g.name)).collect(), root: root.into() }
    }

    /// Steam's number for the game a process belongs to. Of its environment nothing else is looked at.
    fn steam(&self, pid: &str) -> Option<u32> {
        if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let env = std::fs::read(self.root.join("proc").join(pid).join("environ")).ok()?;
        let id = env.split(|b| *b == 0).find_map(|l| l.strip_prefix(b"SteamAppId="))?;
        std::str::from_utf8(id).ok()?.parse().ok().filter(|n| *n > 0)
    }

    /// (key, name, desktop file, Steam's number) of the program a stream belongs to.
    fn of(&self, s: &Value) -> (String, String, Option<String>, Option<u32>) {
        let app = |(name, id): (String, String)| (format!("app:{id}"), clean_name(&name), Some(id), None);
        let flatpak = prop(s, "pipewire.access.portal.app_id");
        if let Some(a) = Some(flatpak).filter(|i| !i.is_empty()).and_then(|i| self.apps.by_id(i)) {
            return app(a);
        }
        let own = clean_name(prop(s, "application.name"));
        let own = own.strip_suffix(".exe").or(own.strip_suffix(".EXE")).unwrap_or(&own).to_string();
        // (a Flatpak counts its processes by itself: the number is another program's here)
        if let Some(id) = self.steam(prop(s, "application.process.id")).filter(|_| flatpak.is_empty()) {
            // (what Steam does not list, such as a game just removed, still has its own name)
            return (format!("steam:{id}"), self.games.get(&id).map_or(own, |n| clean_name(n)), None, Some(id));
        }
        let program = prop(s, "application.process.binary");
        let runs_others = ["wine", "python", "electron", "java", "node", "bash", "sh"].iter().any(|r| program.strip_prefix(r).is_some_and(|t| t.chars().all(|c| c.is_ascii_digit() || "-.preloader".contains(c))));
        if let Some(a) = Some(program).filter(|p| !p.is_empty() && !runs_others).and_then(|p| self.apps.by_program(p)) {
            return app(a);
        }
        // (many programs are built on Chromium, and say that name for their own)
        let borrowed = own.eq_ignore_ascii_case("chromium") && !program.to_ascii_lowercase().contains("chrom");
        let name = if borrowed && !runs_others { clean_name(program) } else { own };
        (format!("own:{program}:{name}"), name, None, None)
    }
}

/// `pw-metadata -n default`: the streams kept at an output, by their number in PipeWire.
fn pinned(text: &str) -> BTreeMap<String, String> {
    let quoted = |l: &str, k: &str| l.split_once(k)?.1.split('\'').next().map(String::from);
    let mut m = BTreeMap::new();
    for l in text.lines() {
        let Some(id) = l.split_once("id:").and_then(|(_, r)| r.split_whitespace().next()) else { continue };
        let Some("target.object" | "target.node") = quoted(l, "key:'").as_deref() else { continue };
        if let Some(v) = quoted(l, "value:'").filter(|v| v != "-1" && !v.is_empty()) {
            m.insert(id.to_string(), v);
        }
    }
    m
}

fn programs(all: &Value, outputs: &[Device], chosen: &str, pins: Option<&BTreeMap<String, String>>, names: &Names) -> Vec<Program> {
    let mut v: Vec<Program> = vec![];
    for s in list(all, "sink_inputs") {
        // the short sounds of the desktop itself
        if prop(s, "media.role").eq_ignore_ascii_case("event") {
            continue;
        }
        let (Some(index), Some(vol)) = (s.get("index").and_then(Value::as_u64), s.get("volume").map(Volume::read)) else { continue };
        let is = |k: &str| s.get(k).and_then(Value::as_bool).unwrap_or(false);
        let at = outputs.iter().find(|d| Some(d.index) == s.get("sink").and_then(Value::as_u64)).map(|d| d.id.clone());
        // (without the list of pins: another output than the chosen one was somebody's choice)
        let kept = at.filter(|o| match pins {
            Some(p) => p.contains_key(prop(s, "object.id")),
            None => o != chosen,
        });
        let (key, name, desktop, steam) = names.of(s);
        let stream = Stream { index, mix: Mix::of(&vol, None) };
        match v.iter_mut().find(|p| p.key == key) {
            Some(p) => {
                p.level = p.level.max(vol.level());
                p.muted &= is("mute");
                p.paused &= is("corked");
                p.kept = p.kept.take().or(kept);
                p.streams.push(stream);
            }
            None => v.push(Program { key, name, desktop, steam, level: vol.level(), muted: is("mute"), paused: is("corked"), kept, streams: vec![stream] }),
        }
    }
    v
}

// ------------------------------------------------------------------------------------- reading

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// this PC has no `pactl`
    Missing,
    /// the sound service does not answer
    Silent,
}

fn put_together(all: &str, info: &str, pins: Option<&str>, names: &Names) -> Result<Audio, Fault> {
    let all: Value = serde_json::from_str(all).map_err(|_| Fault::Silent)?;
    let info: Value = serde_json::from_str(info).map_err(|_| Fault::Silent)?;
    if !all.is_object() {
        return Err(Fault::Silent);
    }
    let (output, input) = (text(&info, "default_sink_name").to_string(), text(&info, "default_source_name").to_string());
    let outputs = devices(&all, false, &output);
    let pins = pins.map(pinned);
    Ok(Audio {
        programs: programs(&all, &outputs, &output, pins.as_ref(), names),
        inputs: devices(&all, true, &input),
        unused: list(&all, "cards").flat_map(unused).collect(),
        headsets: list(&all, "cards").filter_map(headset).collect(),
        outputs,
        output,
        input,
    })
}

fn fake() -> Option<PathBuf> {
    std::env::var_os("ANDALUS_AUDIO_FAKE").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Everything, as it is now. Takes a few hundredths of a second: not for the window's thread.
pub fn read() -> Result<Audio, Fault> {
    if let Some(d) = fake() {
        let of = |f: &str| std::fs::read_to_string(d.join(f)).ok();
        return put_together(&of("list.json").ok_or(Fault::Missing)?, &of("info.json").ok_or(Fault::Silent)?, of("pinned.txt").as_deref(), &Names::read(&d));
    }
    if !crate::system::have("pactl") {
        return Err(Fault::Missing);
    }
    let ask = |a: &[&str]| crate::system::output_c("pactl", a, 5).ok_or(Fault::Silent);
    let all = ask(&["-f", "json", "list"])?;
    let info = ask(&["-f", "json", "info"])?;
    let pins = if crate::system::have("pw-metadata") { crate::system::output_c("pw-metadata", &["-n", "default"], 5) } else { None };
    put_together(&all, &info, pins.as_deref(), &Names::read(Path::new("/")))
}

/// Start the sound service again. Whether that worked; the person's own service, no password.
/// (Standing in: noted, and `woken.json` is the service's answer from then on.)
pub fn restart() -> bool {
    if let Some(d) = fake() {
        note(&d, "restart");
        std::thread::sleep(std::time::Duration::from_millis(1500));
        return std::fs::copy(d.join("woken.json"), d.join("info.json")).is_ok();
    }
    matches!(crate::trouble::run_user("audio", "restart"), Ok((0, _)))
}

/// What would have been done.
fn note(d: &Path, what: &str) -> bool {
    let f = std::fs::OpenOptions::new().create(true).append(true).open(d.join("asked.txt"));
    f.and_then(|mut f| writeln!(f, "{what}")).is_ok()
}

// ------------------------------------------------------------------------------------- setting

/// Something a person set. [`set`] says it.
#[derive(Debug, Clone, PartialEq)]
pub enum Set {
    /// the output (`mic`: the microphone) the PC uses
    Use { mic: bool, id: String },
    Loud { mic: bool, id: String, level: f64, mix: Mix },
    Mute { mic: bool, id: String, on: bool },
    /// all streams of a program
    ProgramLoud(Program, f64),
    ProgramMute(Program, bool),
    /// to an output; to the chosen one: it follows the PC again
    ProgramTo(Program, String),
    /// another setting of a sound card (a socket, call mode)
    Card { card: String, profile: String },
}

impl Set {
    /// What a later wish replaces: only the last loudness of a slider that is dragged is said.
    fn about(&self) -> String {
        match self {
            Set::Use { mic, .. } => format!("use {mic}"),
            Set::Loud { mic, id, .. } => format!("loud {mic} {id}"),
            Set::Mute { mic, id, .. } => format!("mute {mic} {id}"),
            Set::ProgramLoud(p, _) => format!("ploud {}", p.key),
            Set::ProgramMute(p, _) => format!("pmute {}", p.key),
            Set::ProgramTo(p, _) => format!("pto {}", p.key),
            Set::Card { card, .. } => format!("card {card}"),
        }
    }

    fn commands(&self) -> Vec<Vec<String>> {
        let one = |a: &[&str]| vec![a.iter().map(|s| s.to_string()).collect::<Vec<_>>()];
        let yes = |on: bool| if on { "1" } else { "0" };
        let what = |mic: bool| if mic { "source" } else { "sink" };
        let loud = |cmd: &str, id: &str, mix: &Mix, level: f64| {
            let mut a = vec![cmd.to_string(), id.to_string()];
            a.extend(mix.at(level).iter().map(u32::to_string));
            a
        };
        match self {
            Set::Use { mic, id } => one(&[&format!("set-default-{}", what(*mic)), id]),
            Set::Loud { mic, id, level, mix } if !mix.0.is_empty() => vec![loud(&format!("set-{}-volume", what(*mic)), id, mix, *level)],
            Set::Loud { .. } => vec![],
            Set::Mute { mic, id, on } => one(&[&format!("set-{}-mute", what(*mic)), id, yes(*on)]),
            Set::ProgramLoud(p, level) => p.streams.iter().filter(|s| !s.mix.0.is_empty()).map(|s| loud("set-sink-input-volume", &s.index.to_string(), &s.mix, *level)).collect(),
            Set::ProgramMute(p, on) => p.streams.iter().map(|s| vec!["set-sink-input-mute".into(), s.index.to_string(), yes(*on).into()]).collect(),
            Set::ProgramTo(p, id) => p.streams.iter().map(|s| vec!["move-sink-input".into(), s.index.to_string(), id.clone()]).collect(),
            Set::Card { card, profile } => one(&["set-card-profile", card, profile]),
        }
    }

    fn run(&self) -> bool {
        // (one stream may have ended meanwhile: the others are still said)
        self.commands().iter().fold(true, |ok, a| {
            if let Some(d) = fake() {
                return note(&d, &a.join(" ")) && ok;
            }
            let a: Vec<&str> = a.iter().map(String::as_str).collect();
            crate::system::output_c("pactl", &a, 5).is_some() && ok
        })
    }
}

type Then = Box<dyn FnOnce(bool) + Send>;

/// What waits to be said, and whether a thread is saying it.
#[derive(Default)]
struct Wishes {
    list: Vec<(Set, Then)>,
    busy: bool,
}

impl Wishes {
    /// A newer wish about the same thing takes the older one's place in the line.
    fn add(&mut self, s: Set, then: Then) {
        match self.list.iter_mut().find(|w| w.0.about() == s.about()) {
            Some(w) => *w = (s, then),
            None => self.list.push((s, then)),
        }
    }
}

static WISHES: Mutex<Wishes> = Mutex::new(Wishes { list: vec![], busy: false });

/// Say it, one after another and off this thread. `then` hears whether it was taken; a wish that a
/// newer one replaced before its turn is not heard of again.
pub fn set(s: Set, then: impl FnOnce(bool) + Send + 'static) {
    let mut w = WISHES.lock().unwrap_or_else(|e| e.into_inner());
    w.add(s, Box::new(then));
    if std::mem::replace(&mut w.busy, true) {
        return;
    }
    drop(w);
    std::thread::spawn(|| loop {
        let (s, then) = {
            let mut w = WISHES.lock().unwrap_or_else(|e| e.into_inner());
            if w.list.is_empty() {
                w.busy = false;
                return;
            }
            w.list.remove(0)
        };
        then(s.run());
    });
}

// ------------------------------------------------------------------------------------- hearing of changes

/// Does a line of `pactl subscribe` change what is shown? (Not what records, not who is connected.)
fn matters(line: &str) -> bool {
    [" on sink #", " on source #", " on server", " on card #", " on sink-input #"].iter().any(|k| line.contains(k))
}

/// Tells of changes until it is dropped: one program that sleeps until something happens.
pub struct Watch(Child);

impl Watch {
    /// `f` is called on a thread of its own, once per change (they come in bunches). None: there is no
    /// `pactl`, or a fake stands in for it.
    pub fn start(f: impl Fn() + Send + 'static) -> Option<Watch> {
        if fake().is_some() {
            return None;
        }
        let mut c = Command::new("pactl").arg("subscribe").env("LC_ALL", "C").env_remove("LANGUAGE").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let out = c.stdout.take()?;
        std::thread::spawn(move || {
            for l in std::io::BufReader::new(out).lines() {
                match l {
                    Ok(l) if matters(&l) => f(),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            // (it ended: the sound service went away, and that is a change too)
            f();
        });
        Some(Watch(c))
    }

    /// The sound service went away, and this with it: start another.
    pub fn ended(&mut self) -> bool {
        self.0.try_wait().ok().flatten().is_some()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The outputs of `a` a program can be kept at: all but the chosen one, which would not keep it.
pub fn elsewhere(a: &Audio) -> Vec<&Device> {
    a.outputs.iter().filter(|d| d.id != a.output && d.there).collect()
}

/// Whether two devices need their second line to be told apart.
pub fn twins(v: &[Device]) -> BTreeSet<&str> {
    let mut n: BTreeMap<(&str, Option<Place>), Vec<&str>> = BTreeMap::new();
    for d in v {
        n.entry((&d.name, d.name.is_empty().then_some(d.place))).or_default().push(&d.id);
    }
    n.into_values().filter(|l| l.len() > 1).flatten().collect()
}

#[cfg(test)]
#[path = "audio_tests.rs"]
mod tests;
