//! Where the sound goes, for Resonance's sound card (card.rs): the default output (its short
//! name, how it is connected, the volume, muted or not), the microphone's state, and the format
//! the output device runs at. Read with `wpctl get-volume` / `wpctl inspect` (WirePlumber) and
//! the ALSA `hw_params` files in /proc/asound. Asked every 2 s, only while the card is shown; the
//! `wpctl` calls run again only after PipeWire reports a change (`pactl subscribe`, one idle
//! process while the card is shown) or every 30 s; the ALSA format is a file read every time.
use std::io::BufRead;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    /// "Studio Headphones" (the node's nick, else its description)
    pub name: String,
    /// "USB", "Bluetooth", "HDMI", "Built-in" or ""
    pub link: String,
    /// 0..1.5 (WirePlumber allows more than 100 %)
    pub volume: f64,
    pub muted: bool,
    /// the microphone: volume and muted; None when there is none
    pub mic: Option<(f64, bool)>,
    /// "48 kHz · 24-bit" while the device is open, else ""
    pub format: String,
}

fn run(args: &[&str]) -> Option<String> {
    let o = Command::new("wpctl").args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}

/// "Volume: 0.62 [MUTED]" → (0.62, true)
pub fn parse_volume(s: &str) -> Option<(f64, bool)> {
    let rest = s.trim().strip_prefix("Volume:")?;
    let v: f64 = rest.split_whitespace().next()?.parse().ok()?;
    Some((v, rest.contains("[MUTED]")))
}

/// `key = "value"` from `wpctl inspect` (lines may start with "*").
pub fn prop(inspect: &str, key: &str) -> Option<String> {
    inspect.lines().find_map(|l| {
        let l = l.trim().trim_start_matches('*').trim();
        let (k, v) = l.split_once(" = ")?;
        (k == key).then(|| v.trim().trim_matches('"').to_string())
    })
}

/// How the output is connected, from its node properties.
pub fn link(inspect: &str) -> String {
    let bus = prop(inspect, "device.bus").unwrap_or_default();
    let api = prop(inspect, "device.api").unwrap_or_default();
    let name = prop(inspect, "node.name").unwrap_or_default().to_lowercase();
    if api == "bluez5" || bus == "bluetooth" || name.starts_with("bluez") {
        "Bluetooth".into()
    } else if bus == "usb" || name.contains("usb") {
        "USB".into()
    } else if name.contains("hdmi") || name.contains("displayport") {
        "HDMI".into()
    } else if bus == "pci" || name.contains("pci") {
        "Built-in".into()
    } else {
        String::new()
    }
}

/// "rate: 48000 (48000/1)" + "format: S24_3LE" → "48 kHz · 24-bit"
pub fn format_of(hw_params: &str) -> Option<String> {
    let rate: f64 = hw_params.lines().find_map(|l| l.strip_prefix("rate:"))?.split_whitespace().next()?.parse().ok()?;
    let fmt = hw_params.lines().find_map(|l| l.strip_prefix("format:")).unwrap_or("").trim().to_string();
    let bits = ["S32", "S24", "S16", "U8", "FLOAT"].iter().find(|b| fmt.starts_with(**b)).map(|b| match *b {
        "S32" => "32-bit",
        "S24" => "24-bit",
        "S16" => "16-bit",
        "U8" => "8-bit",
        _ => "32-bit float",
    });
    let khz = rate / 1000.0;
    let r = if (khz - khz.round()).abs() < 0.05 { format!("{khz:.0} kHz") } else { format!("{khz:.1} kHz") };
    Some(match bits {
        Some(b) => format!("{r} · {b}"),
        None => r,
    })
}

/// The format the playback device of ALSA card `card` runs at (first open stream).
fn alsa_format(card: &str) -> String {
    let dir = format!("/proc/asound/card{card}");
    let Ok(rd) = std::fs::read_dir(&dir) else { return String::new() };
    let mut pcms: Vec<_> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("pcm") && n.ends_with('p')).collect();
    pcms.sort();
    for p in pcms {
        if let Ok(t) = std::fs::read_to_string(Path::new(&dir).join(&p).join("sub0/hw_params")) {
            if let Some(f) = format_of(&t) {
                return f;
            }
        }
    }
    String::new()
}

/// What was asked for and not said to PipeWire yet, and whether a thread is saying it.
static WANT: Mutex<(Option<f64>, Option<bool>, bool)> = Mutex::new((None, None, false));

/// Set the volume of the default output (0..1, never above 100 %), or turn its sound off or on:
/// what the volume keys do. A bar that is dragged asks often: only the last of it is said.
pub fn set(volume: Option<f64>, muted: Option<bool>) {
    let mut w = WANT.lock().unwrap_or_else(|e| e.into_inner());
    (w.0, w.1) = (volume.or(w.0), muted.or(w.1));
    if std::mem::replace(&mut w.2, true) {
        return;
    }
    std::thread::spawn(|| loop {
        let (v, m) = {
            let mut w = WANT.lock().unwrap_or_else(|e| e.into_inner());
            if w.0.is_none() && w.1.is_none() {
                w.2 = false;
                return;
            }
            (w.0.take(), w.1.take())
        };
        if let Some(v) = v.filter(|v| v.is_finite()) {
            let _ = run(&["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &format!("{:.2}", v.clamp(0.0, 1.0))]);
        }
        if let Some(m) = m {
            let _ = run(&["set-mute", "@DEFAULT_AUDIO_SINK@", if m { "1" } else { "0" }]);
        }
        DIRTY.store(true, Ordering::SeqCst);
    });
}

fn sample_now() -> Option<(Output, String)> {
    let (volume, muted) = parse_volume(&run(&["get-volume", "@DEFAULT_AUDIO_SINK@"])?)?;
    let inspect = run(&["inspect", "@DEFAULT_AUDIO_SINK@"]).unwrap_or_default();
    let name = prop(&inspect, "node.nick").filter(|s| !s.is_empty()).or_else(|| prop(&inspect, "node.description")).unwrap_or_else(|| "Speakers".into());
    let mic = run(&["get-volume", "@DEFAULT_AUDIO_SOURCE@"]).as_deref().and_then(parse_volume);
    let card = prop(&inspect, "api.alsa.pcm.card").unwrap_or_default();
    let format = if card.is_empty() { String::new() } else { alsa_format(&card) };
    Some((Output { name, link: link(&inspect), volume, muted, mic, format }, card))
}

/// Does a `pactl subscribe` line mean the output, the microphone or the default device changed?
/// ("Event 'change' on sink #56", "Event 'new' on source #60", "Event 'change' on server #-1").
/// Streams ("sink-input", "source-output": every app that starts or stops a sound, the sound
/// bars' own recording) change none of what the card shows.
pub fn event_matters(line: &str) -> bool {
    [" on sink #", " on source #", " on server #", " on card #"].iter().any(|k| line.contains(k))
}

/// The last sample and whether PipeWire changed something since (set by the watcher).
struct Cache {
    last: Option<(Instant, Option<Output>, String)>,
    /// the running `pactl subscribe` (its generation, so a reader that ends late never touches a newer one)
    watcher: Option<(u64, Child)>,
    gen: u64,
    /// pactl is missing or the watcher ended: sample every time, as before
    no_watcher: bool,
}

static CACHE: Mutex<Cache> = Mutex::new(Cache { last: None, watcher: None, gen: 0, no_watcher: false });
static DIRTY: AtomicBool = AtomicBool::new(true);
const RESAMPLE: Duration = Duration::from_secs(30);

fn start_watcher(c: &mut Cache) {
    if c.watcher.is_some() || c.no_watcher {
        return;
    }
    let child = Command::new("pactl").arg("subscribe").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else {
        c.no_watcher = true;
        return;
    };
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        c.no_watcher = true;
        return;
    };
    c.gen += 1;
    let gen = c.gen;
    c.watcher = Some((gen, child));
    DIRTY.store(true, Ordering::SeqCst);
    let started = Instant::now();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            if event_matters(&line) {
                DIRTY.store(true, Ordering::SeqCst);
            }
        }
        // pactl ended (stopped by `stop`, or PipeWire went away): sample every time until restarted
        DIRTY.store(true, Ordering::SeqCst);
        let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if c.watcher.as_ref().is_some_and(|w| w.0 == gen) {
            if let Some((_, mut ch)) = c.watcher.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
            // it could not even start (no PipeWire-Pulse): do not respawn it every 2 s
            if started.elapsed() < Duration::from_secs(5) {
                c.no_watcher = true;
            }
        }
    });
}

/// The output now (off the UI thread).
pub fn sample() -> Option<Output> {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    start_watcher(&mut c);
    let watching = c.watcher.is_some();
    if let Some((at, out, card)) = c.last.as_ref() {
        if watching && !DIRTY.load(Ordering::SeqCst) && at.elapsed() < RESAMPLE {
            // nothing changed: only the device format can (a stream opened or closed it)
            let mut out = out.clone();
            if let Some(o) = out.as_mut().filter(|_| !card.is_empty()) {
                o.format = alsa_format(card);
            }
            return out;
        }
    }
    DIRTY.store(false, Ordering::SeqCst);
    let now = sample_now();
    let (out, card) = match now {
        Some((o, card)) => (Some(o), card),
        None => (None, String::new()),
    };
    c.last = Some((Instant::now(), out.clone(), card));
    out
}

/// The card is gone: stop watching PipeWire.
pub fn stop() {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, mut ch)) = c.watcher.take() {
        let _ = ch.kill();
        let _ = ch.wait();
    }
    c.last = None;
    c.no_watcher = false;
    DIRTY.store(true, Ordering::SeqCst);
}

/// A fixed output for screenshots (ANDALUS_VISUAL_DEMO).
pub fn demo() -> Output {
    Output { name: "Studio Headphones".into(), link: "USB".into(), volume: 0.62, muted: false, mic: Some((0.8, false)), format: "48 kHz · 24-bit".into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_and_alsa() {
        assert_eq!(parse_volume("Volume: 0.62\n"), Some((0.62, false)));
        assert_eq!(parse_volume("Volume: 1.00 [MUTED]\n"), Some((1.0, true)));
        assert_eq!(parse_volume("nothing"), None);
        let i = "id 56, type PipeWire:Interface:Node\n    device.bus = \"usb\"\n  * node.nick = \"Studio Headphones\"\n  * node.name = \"alsa_output.usb-Studio\"\n    api.alsa.pcm.card = \"2\"\n";
        assert_eq!(prop(i, "node.nick").as_deref(), Some("Studio Headphones"));
        assert_eq!(prop(i, "api.alsa.pcm.card").as_deref(), Some("2"));
        assert_eq!(link(i), "USB");
        assert_eq!(link("  * node.name = \"bluez_output.AA_BB\"\n"), "Bluetooth");
        assert_eq!(link("  * node.name = \"alsa_output.pci-0000_0a.hdmi-stereo\"\n"), "HDMI");
        assert_eq!(format_of("access: MMAP_INTERLEAVED\nformat: S24_3LE\nrate: 48000 (48000/1)\n").as_deref(), Some("48 kHz · 24-bit"));
        assert_eq!(format_of("format: S16_LE\nrate: 44100 (44100/1)\n").as_deref(), Some("44.1 kHz · 16-bit"));
        assert_eq!(format_of("closed\n"), None);
        assert!(event_matters("Event 'change' on sink #56"));
        assert!(event_matters("Event 'change' on server #-1"));
        assert!(event_matters("Event 'new' on source #60"));
        assert!(!event_matters("Event 'new' on client #12"));
        assert!(!event_matters("Event 'new' on sink-input #812"));
        assert!(!event_matters("Event 'change' on source-output #90"));
        assert!(event_matters("Event 'change' on card #47"));
    }
}

