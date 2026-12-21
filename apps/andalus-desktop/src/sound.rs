//! Where the sound goes, for Resonance's sound card (card.rs): the default output (its short
//! name, how it is connected, the volume, muted or not), the microphone's state, and the format
//! the output device runs at. Read-only: `wpctl get-volume` / `wpctl inspect` (WirePlumber) and
//! the ALSA `hw_params` files in /proc/asound. Sampled every 2 s, only while the card is shown.
use std::path::Path;
use std::process::Command;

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

pub fn sample() -> Option<Output> {
    let (volume, muted) = parse_volume(&run(&["get-volume", "@DEFAULT_AUDIO_SINK@"])?)?;
    let inspect = run(&["inspect", "@DEFAULT_AUDIO_SINK@"]).unwrap_or_default();
    let name = prop(&inspect, "node.nick").filter(|s| !s.is_empty()).or_else(|| prop(&inspect, "node.description")).unwrap_or_else(|| "Speakers".into());
    let mic = run(&["get-volume", "@DEFAULT_AUDIO_SOURCE@"]).as_deref().and_then(parse_volume);
    let format = prop(&inspect, "api.alsa.pcm.card").map(|c| alsa_format(&c)).unwrap_or_default();
    Some(Output { name, link: link(&inspect), volume, muted, mic, format })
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
    }
}
