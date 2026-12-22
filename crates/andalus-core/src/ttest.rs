//! Hands-on tests of the Troubleshoot areas: the pieces that do not need a window (parsers of
//! what `ping`, `iw`, `pactl`, `vulkaninfo` and `bluetoothctl` print, WAV files for the speaker
//! and microphone tests, the disk and CPU tests, the game controller reader). The page that shows
//! them is apps/andalus-center/src/pages/ttests.rs.
//!
//! Nothing here needs root and nothing writes outside `~/.cache/andalus-center` (the sound
//! samples, the recording and the disk test's file, which is removed after the test).
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The download speed test: Cloudflare's public speed test endpoint (what speed.cloudflare.com
/// itself uses). It serves at most just under 100 MB a request, so the test asks for 50 MB
/// [`SPEED_PARTS`] times in a row and stops after [`SPEED_SECS`], whichever comes first.
pub const SPEED_URL: &str = "https://speed.cloudflare.com/__down?bytes=50000000";
pub const SPEED_PARTS: usize = 20;
pub const SPEED_SECS: u64 = 10;
/// The internet host the latency test pings (Cloudflare's public DNS: it answers ping).
pub const PING_INTERNET: &str = "1.1.1.1";
/// Names the DNS test looks up.
pub const DNS_NAMES: &[&str] = &["archlinux.org", "cloudflare.com", "wikipedia.org"];

pub fn have(prog: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

/// `~/.cache/andalus-center` (made when missing).
pub fn cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"));
    let d = base.join("andalus-center");
    let _ = std::fs::create_dir_all(&d);
    d
}

// ---------------------------------------------------------------- network

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ping {
    pub sent: u32,
    pub received: u32,
    pub min_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    /// the spread of the replies (jitter)
    pub mdev_ms: Option<f64>,
}

impl Ping {
    pub fn loss_pct(&self) -> u32 {
        if self.sent == 0 {
            return 100;
        }
        ((self.sent - self.received.min(self.sent)) * 100 + self.sent / 2) / self.sent
    }
}

/// The summary lines of iputils `ping`.
pub fn parse_ping(out: &str) -> Option<Ping> {
    let mut p = Ping::default();
    let mut seen = false;
    for l in out.lines() {
        if l.contains("packets transmitted") {
            let nums: Vec<u32> = l.split(|c: char| !c.is_ascii_digit()).filter_map(|w| w.parse().ok()).collect();
            if nums.len() >= 2 {
                p.sent = nums[0];
                p.received = nums[1];
                seen = true;
            }
        } else if let Some(rest) = l.split_once(" = ").filter(|(k, _)| k.starts_with("rtt") || k.starts_with("round-trip")).map(|(_, r)| r) {
            let v: Vec<f64> = rest.split_whitespace().next().unwrap_or("").split('/').filter_map(|x| x.parse().ok()).collect();
            if v.len() >= 3 {
                p.min_ms = Some(v[0]);
                p.avg_ms = Some(v[1]);
                p.max_ms = Some(v[2]);
                p.mdev_ms = v.get(3).copied();
            }
        }
    }
    seen.then_some(p)
}

/// The default IPv4 gateway from /proc/net/route (hex, little endian).
pub fn parse_gateway(route: &str) -> Option<String> {
    for l in route.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() > 3 && f[1] == "00000000" {
            let g = u32::from_str_radix(f[2], 16).ok()?;
            if g == 0 {
                continue;
            }
            let b = g.to_le_bytes();
            return Some(format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]));
        }
    }
    None
}

pub fn gateway() -> Option<String> {
    parse_gateway(&std::fs::read_to_string("/proc/net/route").ok()?)
}

/// Ping `host` `count` times (0.2 s apart, the shortest a user may ask for). (summary, raw output)
pub fn ping(host: &str, count: u32) -> (Option<Ping>, String) {
    let o = Command::new("ping").args(["-n", "-q", "-c", &count.to_string(), "-i", "0.2", "-W", "2", host]).env("LC_ALL", "C").stdin(Stdio::null()).output();
    match o {
        Ok(o) => {
            let mut t = String::from_utf8_lossy(&o.stdout).to_string();
            t.push_str(&String::from_utf8_lossy(&o.stderr));
            (parse_ping(&t), t)
        }
        Err(e) => (None, format!("ping: {e}")),
    }
}

/// Look a name up through the system resolver (`getent ahosts`, what programs use). (ms, first
/// address) or the error.
pub fn dns_lookup(name: &str) -> Result<(f64, String), String> {
    let t = Instant::now();
    let o = Command::new("getent").args(["ahosts", name]).stdin(Stdio::null()).output().map_err(|e| format!("getent: {e}"))?;
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    if !o.status.success() {
        return Err(format!("{name}: not found"));
    }
    let addr = String::from_utf8_lossy(&o.stdout).split_whitespace().next().unwrap_or("").to_string();
    Ok((ms, addr))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct WifiLink {
    pub ssid: String,
    pub signal_dbm: i32,
    pub freq_mhz: Option<u32>,
    pub rx_mbit: Option<f64>,
    pub tx_mbit: Option<f64>,
}

/// `iw dev <if> link`.
pub fn parse_iw_link(text: &str) -> Option<WifiLink> {
    if !text.starts_with("Connected") {
        return None;
    }
    let mut w = WifiLink::default();
    let mut sig = None;
    for l in text.lines().map(str::trim) {
        if let Some(v) = l.strip_prefix("SSID: ") {
            w.ssid = v.to_string();
        } else if let Some(v) = l.strip_prefix("signal: ") {
            sig = v.split_whitespace().next().and_then(|x| x.parse().ok());
        } else if let Some(v) = l.strip_prefix("freq: ") {
            w.freq_mhz = v.split_whitespace().next().and_then(|x| x.parse::<f64>().ok()).map(|f| f as u32);
        } else if let Some(v) = l.strip_prefix("rx bitrate: ") {
            w.rx_mbit = v.split_whitespace().next().and_then(|x| x.parse().ok());
        } else if let Some(v) = l.strip_prefix("tx bitrate: ") {
            w.tx_mbit = v.split_whitespace().next().and_then(|x| x.parse().ok());
        }
    }
    w.signal_dbm = sig?;
    Some(w)
}

/// /proc/net/wireless: (interface, signal level in dBm).
pub fn parse_proc_wireless(text: &str) -> Vec<(String, i32)> {
    text.lines()
        .skip(2)
        .filter_map(|l| {
            let (name, rest) = l.split_once(':')?;
            let f: Vec<&str> = rest.split_whitespace().collect();
            let lv: f64 = f.get(2)?.trim_end_matches('.').parse().ok()?;
            Some((name.trim().to_string(), lv as i32))
        })
        .collect()
}

/// The wireless interfaces (those with /sys/class/net/<if>/wireless or phy80211).
pub fn wifi_ifaces() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/sys/class/net")
        .map(|d| d.flatten().filter(|e| e.path().join("wireless").exists() || e.path().join("phy80211").exists()).map(|e| e.file_name().to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// The current link of a wireless interface (iw first, /proc/net/wireless when iw is missing).
pub fn wifi_link(iface: &str) -> Option<WifiLink> {
    if have("iw") {
        let o = Command::new("iw").args(["dev", iface, "link"]).env("LC_ALL", "C").stdin(Stdio::null()).output().ok()?;
        return parse_iw_link(&String::from_utf8_lossy(&o.stdout));
    }
    let t = std::fs::read_to_string("/proc/net/wireless").ok()?;
    parse_proc_wireless(&t).into_iter().find(|(n, _)| n == iface).map(|(_, s)| WifiLink { signal_dbm: s, ..Default::default() })
}

/// A signal in dBm on a 0..1 bar and a word: excellent, good, fair, weak.
pub fn signal_quality(dbm: i32) -> (f64, &'static str) {
    let f = ((dbm as f64 + 90.0) / 60.0).clamp(0.0, 1.0);
    let w = match dbm {
        d if d >= -55 => "excellent",
        d if d >= -67 => "good",
        d if d >= -75 => "fair",
        _ => "weak",
    };
    (f, w)
}

// ---------------------------------------------------------------- sound

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub name: String,
    pub desc: String,
}

/// `pactl -f json list sinks|sources`: the devices (monitors of outputs left out).
pub fn parse_pactl_devices(json: &str) -> Vec<AudioDevice> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|d| {
                    let name = d.get("name")?.as_str()?.to_string();
                    if name.ends_with(".monitor") || d.get("monitor_of_sink").and_then(|m| m.as_str()).is_some_and(|m| !m.is_empty() && m != "n/a") {
                        return None;
                    }
                    let desc = d.get("description").and_then(|x| x.as_str()).unwrap_or(&name).to_string();
                    Some(AudioDevice { name, desc })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The outputs (`input = false`) or inputs, the default first. Empty when pactl is missing.
pub fn audio_devices(input: bool) -> Vec<AudioDevice> {
    if !have("pactl") {
        return vec![];
    }
    let kind = if input { "sources" } else { "sinks" };
    let Ok(o) = Command::new("pactl").args(["-f", "json", "list", kind]).stdin(Stdio::null()).output() else { return vec![] };
    let mut v = parse_pactl_devices(&String::from_utf8_lossy(&o.stdout));
    let def = Command::new("pactl")
        .arg(if input { "get-default-source" } else { "get-default-sink" })
        .stdin(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if let Some(i) = v.iter().position(|d| d.name == def) {
        let d = v.remove(i);
        v.insert(0, d);
    }
    v
}

/// A tiny 16-bit PCM WAV: (rate, channels, interleaved samples).
pub fn read_wav(b: &[u8]) -> Option<(u32, u16, Vec<i16>)> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let (mut rate, mut ch, mut bits) = (0u32, 0u16, 0u16);
    let mut p = 12;
    while p + 8 <= b.len() {
        let id = &b[p..p + 4];
        let len = u32::from_le_bytes(b[p + 4..p + 8].try_into().ok()?) as usize;
        let body = &b[p + 8..(p + 8 + len).min(b.len())];
        if id == b"fmt " && body.len() >= 16 {
            let fmt = u16::from_le_bytes([body[0], body[1]]);
            ch = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
            bits = u16::from_le_bytes([body[14], body[15]]);
            if fmt != 1 && fmt != 0xFFFE {
                return None;
            }
        } else if id == b"data" {
            if bits != 16 || ch == 0 {
                return None;
            }
            let s = body.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
            return Some((rate, ch, s));
        }
        p += 8 + len + (len & 1);
    }
    None
}

pub fn write_wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let data = samples.len() * 2;
    let mut v = Vec::with_capacity(44 + data);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&((36 + data) as u32).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    v.extend_from_slice(&(channels * 2).to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(data as u32).to_le_bytes());
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/// Mono from interleaved samples (the channels averaged).
pub fn to_mono(channels: u16, s: &[i16]) -> Vec<i16> {
    let c = channels.max(1) as usize;
    s.chunks(c).map(|f| (f.iter().map(|&x| x as i32).sum::<i32>() / f.len() as i32) as i16).collect()
}

/// Stereo from mono, each side with its gain (0 = silent).
pub fn stereo(mono: &[i16], left: f32, right: f32) -> Vec<i16> {
    mono.iter().flat_map(|&x| [(x as f32 * left) as i16, (x as f32 * right) as i16]).collect()
}

/// A soft sine tone (fades in and out, no clicks).
pub fn tone(rate: u32, secs: f32, hz: f32) -> Vec<i16> {
    let n = (rate as f32 * secs) as usize;
    let fade = (rate as f32 * 0.03) as usize;
    (0..n)
        .map(|i| {
            let env = (i.min(n - i) as f32 / fade.max(1) as f32).min(1.0);
            ((i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 0.35 * env * i16::MAX as f32) as i16
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Both,
    Right,
}

/// The speaker test's sample for a side, made once in the cache: the "Front left / right /
/// center" voice of alsa-utils when installed (heard on that side only), else a tone.
pub fn speaker_sample(side: Side) -> Result<PathBuf, String> {
    let (name, voice, gains, hz) = match side {
        Side::Left => ("left", "Front_Left.wav", (1.0, 0.0), 440.0),
        Side::Right => ("right", "Front_Right.wav", (0.0, 1.0), 660.0),
        Side::Both => ("both", "Front_Center.wav", (1.0, 1.0), 550.0),
    };
    let out = cache_dir().join(format!("sound-test-{name}.wav"));
    if out.exists() {
        return Ok(out);
    }
    let (rate, mono) = std::fs::read(Path::new("/usr/share/sounds/alsa").join(voice))
        .ok()
        .and_then(|b| read_wav(&b))
        .map(|(r, c, s)| (r, to_mono(c, &s)))
        .unwrap_or_else(|| (48000, tone(48000, 1.0, hz)));
    std::fs::write(&out, write_wav(rate, 2, &stereo(&mono, gains.0, gains.1))).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(out)
}

/// A command that plays a WAV file on a device (None = the default output).
pub fn play_cmd(file: &Path, device: Option<&str>) -> Option<Command> {
    if have("paplay") {
        let mut c = Command::new("paplay");
        if let Some(d) = device {
            c.arg(format!("--device={d}"));
        }
        c.arg(file);
        Some(c)
    } else if have("pw-play") {
        let mut c = Command::new("pw-play");
        if let Some(d) = device {
            c.args(["--target", d]);
        }
        c.arg(file);
        Some(c)
    } else {
        None
    }
}

pub const REC_RATE: u32 = 48000;

/// A command that prints raw mono s16le at [`REC_RATE`] from an input (None = the default).
pub fn record_cmd(device: Option<&str>) -> Option<Command> {
    if have("parec") {
        let mut c = Command::new("parec");
        c.args(["--raw", "--format=s16le", &format!("--rate={REC_RATE}"), "--channels=1", "--latency-msec=30"]);
        if let Some(d) = device {
            c.arg(format!("--device={d}"));
        }
        Some(c)
    } else if have("pw-record") {
        let mut c = Command::new("pw-record");
        c.args(["--rate", &REC_RATE.to_string(), "--channels", "1", "--format", "s16"]);
        if let Some(d) = device {
            c.args(["--target", d]);
        }
        c.arg("-");
        Some(c)
    } else {
        None
    }
}

/// The loudest sample of a block in dBFS (-96 for silence).
pub fn peak_db(s: &[i16]) -> f32 {
    let p = s.iter().map(|&x| (x as i32).unsigned_abs()).max().unwrap_or(0);
    if p == 0 {
        -96.0
    } else {
        20.0 * (p as f32 / 32768.0).log10()
    }
}

/// A level in dBFS on a 0..1 meter (-60 dB and below = empty).
pub fn meter(db: f32) -> f64 {
    ((db as f64 + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// What a recording's loudest moment says: "heard", "quiet" or "silent".
pub fn mic_verdict(peak: f32) -> &'static str {
    if peak < -55.0 {
        "silent"
    } else if peak < -30.0 {
        "quiet"
    } else {
        "heard"
    }
}

// ---------------------------------------------------------------- bluetooth

/// A device line of bluetoothctl ("[NEW] Device AA:BB:… Name" or "Device AA:BB:… Name"), its
/// colour codes removed. (address, name; the address again when it has no name)
pub fn parse_bt_device(line: &str) -> Option<(String, String)> {
    let clean = strip_ansi(line);
    let rest = clean.split_once("Device ")?.1;
    if clean.contains("[DEL]") || clean.contains("[CHG]") {
        return None;
    }
    let (mac, name) = rest.split_once(' ').unwrap_or((rest, ""));
    let mac = mac.trim();
    if mac.len() != 17 || mac.bytes().filter(|&b| b == b':').count() != 5 {
        return None;
    }
    let name = name.trim();
    // nameless devices show their address with dashes
    let name = if name.is_empty() || name.replace('-', ":").eq_ignore_ascii_case(mac) { mac } else { name };
    Some((mac.to_string(), name.to_string()))
}

/// A device seen during a scan that bluetoothctl already knew ("[CHG] Device AA:… RSSI: -60").
pub fn parse_bt_seen(line: &str) -> Option<String> {
    let clean = strip_ansi(line);
    let rest = clean.split_once("[CHG] Device ")?.1;
    let (mac, what) = rest.split_once(' ')?;
    (mac.len() == 17 && what.trim_start().starts_with("RSSI")).then(|| mac.to_string())
}

/// `bluetoothctl show`: is the adapter powered on.
pub fn parse_bt_powered(show: &str) -> Option<bool> {
    show.lines().find_map(|l| l.trim().strip_prefix("Powered:").map(|v| v.trim() == "yes"))
}

pub fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c != '\r' && c != '\x01' && c != '\x02' {
            out.push(c);
        }
    }
    out
}

// ---------------------------------------------------------------- Vulkan

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VkGpu {
    pub name: String,
    /// discrete, integrated, virtual, cpu (a software renderer), other
    pub kind: String,
    pub driver: String,
    pub api: String,
}

/// `vulkaninfo --summary`: the devices.
pub fn parse_vulkan(text: &str) -> Vec<VkGpu> {
    let mut v: Vec<VkGpu> = vec![];
    let mut in_dev = false;
    for l in text.lines() {
        let t = l.trim();
        if t == "Devices:" {
            in_dev = true;
            continue;
        }
        if !in_dev {
            continue;
        }
        if t.starts_with("GPU") && t.ends_with(':') {
            v.push(VkGpu::default());
            continue;
        }
        let Some((k, val)) = t.split_once('=') else { continue };
        let Some(g) = v.last_mut() else { continue };
        let val = val.trim().to_string();
        match k.trim() {
            "deviceName" => g.name = val,
            "apiVersion" => g.api = val,
            "driverInfo" => g.driver = val,
            "driverName" if g.driver.is_empty() => g.driver = val,
            "deviceType" => {
                g.kind = match val.as_str() {
                    "PHYSICAL_DEVICE_TYPE_DISCRETE_GPU" => "discrete",
                    "PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU" => "integrated",
                    "PHYSICAL_DEVICE_TYPE_VIRTUAL_GPU" => "virtual",
                    "PHYSICAL_DEVICE_TYPE_CPU" => "cpu",
                    _ => "other",
                }
                .into()
            }
            _ => {}
        }
    }
    v
}

// ---------------------------------------------------------------- disk

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskPhase {
    Write,
    Read,
}

pub const DISK_TEST_MB: usize = 512;

/// Free bytes where `p` lives (statvfs through `df`, which needs no unsafe code).
pub fn free_bytes(p: &Path) -> Option<u64> {
    let o = Command::new("df").args(["-B1", "--output=avail"]).arg(p).stdin(Stdio::null()).output().ok()?;
    String::from_utf8_lossy(&o.stdout).lines().nth(1)?.trim().parse().ok()
}

/// The disk test's files (`disk-test-<pid>-<n>.bin`) in `dir` that are left over: those of
/// programs no longer running (a Center closed mid-test), and this program's own when `own`
/// (the area or the window is closed: a running test's file is unlinked, its space freed when
/// the test ends).
pub fn clean_disk_tests(dir: &Path, own: bool) {
    let me = std::process::id().to_string();
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(pid) = name.strip_prefix("disk-test-").and_then(|r| r.strip_suffix(".bin")).and_then(|r| r.split('-').next()) else { continue };
        if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if (own && pid == me) || (pid != me && !Path::new("/proc").join(pid).exists()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Removes the test file however the test ends.
struct Remove(PathBuf);
impl Drop for Remove {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Write then read a file of `mb` MiB in `dir` (incompressible data, synced; read back with
/// O_DIRECT so the page cache does not flatter it). (write MB/s, read MB/s). The file is removed
/// afterwards, also when stopped. Never touches a device directly.
pub fn disk_test(dir: &Path, mb: usize, stop: &AtomicBool, progress: &dyn Fn(DiskPhase, f64)) -> Result<(f64, f64), String> {
    use std::os::unix::fs::OpenOptionsExt;
    const CHUNK: usize = 4 << 20;
    // one file a run: a stopped run that is still syncing never meets the next one's file
    static RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    clean_disk_tests(dir, false);
    let path = dir.join(format!("disk-test-{}-{}.bin", std::process::id(), RUN.fetch_add(1, Ordering::Relaxed)));
    let _guard = Remove(path.clone());
    let chunks = (mb << 20) / CHUNK;
    // pseudo-random bytes: btrfs and zstd would compress zeros to nothing
    let mut buf = vec![0u8; CHUNK + 4096];
    let off = 4096 - (buf.as_ptr() as usize % 4096);
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for c in buf[off..off + CHUNK].as_chunks_mut::<8>().0 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        c.copy_from_slice(&x.to_le_bytes());
    }
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let t = Instant::now();
    for i in 0..chunks {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        // vary each chunk a little (deduplication)
        buf[off..off + 8].copy_from_slice(&(i as u64).to_le_bytes());
        f.write_all(&buf[off..off + CHUNK]).map_err(|e| e.to_string())?;
        progress(DiskPhase::Write, (i + 1) as f64 / chunks as f64);
    }
    f.sync_all().map_err(|e| e.to_string())?;
    let w = (chunks * CHUNK) as f64 / 1e6 / t.elapsed().as_secs_f64();
    drop(f);
    // O_DIRECT (0o40000 on Linux): straight from the disk
    const O_DIRECT: i32 = 0o40000;
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_DIRECT)
        .open(&path)
        .or_else(|_| std::fs::File::open(&path))
        .map_err(|e| e.to_string())?;
    let t = Instant::now();
    let mut total = 0usize;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        let n = f.read(&mut buf[off..off + CHUNK]).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        total += n;
        progress(DiskPhase::Read, total as f64 / (chunks * CHUNK) as f64);
    }
    let r = total as f64 / 1e6 / t.elapsed().as_secs_f64().max(1e-6);
    Ok((w, r))
}

// ---------------------------------------------------------------- CPU

/// The CPU temperature in °C from hwmon: k10temp (Tctl) or zenpower on AMD, coretemp's package
/// on Intel, else the first acpitz / cpu_thermal reading.
pub fn cpu_temp() -> Option<f64> {
    let mut best: Option<(u8, f64)> = None;
    for e in std::fs::read_dir("/sys/class/hwmon").ok()?.flatten() {
        let p = e.path();
        let name = std::fs::read_to_string(p.join("name")).unwrap_or_default();
        let rank = match name.trim() {
            "k10temp" | "zenpower" | "coretemp" => 0,
            "cpu_thermal" | "acpitz" => 1,
            _ => continue,
        };
        if let Some(v) = read_temp(&p) {
            if best.is_none_or(|(r, _)| rank < r) {
                best = Some((rank, v));
            }
        }
    }
    best.map(|b| b.1)
}

fn read_temp(dir: &Path) -> Option<f64> {
    // temp1 is Tctl (k10temp) or the package (coretemp)
    let v: f64 = std::fs::read_to_string(dir.join("temp1_input")).ok()?.trim().parse().ok()?;
    Some(v / 1000.0)
}

/// A fixed integer workload on every core for `secs` (or until stopped). Returns (score: millions
/// of rounds per second, threads). `progress` gets the share of the time gone.
pub fn cpu_bench(secs: f64, stop: &AtomicBool, progress: &dyn Fn(f64)) -> (f64, usize) {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let t = Instant::now();
    let rounds: u64 = std::thread::scope(|s| {
        let hs: Vec<_> = (0..n)
            .map(|i| {
                s.spawn(move || {
                    let mut x = 0x2545_F491_4F6C_DD1Du64 ^ i as u64;
                    let mut r = 0u64;
                    while t.elapsed().as_secs_f64() < secs && !stop.load(Ordering::Relaxed) {
                        for _ in 0..200_000 {
                            x ^= x << 13;
                            x ^= x >> 7;
                            x ^= x << 17;
                            x = x.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(5);
                        }
                        r += 1;
                    }
                    std::hint::black_box(x);
                    r
                })
            })
            .collect();
        while hs.iter().any(|h| !h.is_finished()) {
            progress((t.elapsed().as_secs_f64() / secs).min(1.0));
            std::thread::sleep(Duration::from_millis(250));
        }
        hs.into_iter().map(|h| h.join().unwrap_or(0)).sum()
    });
    let el = t.elapsed().as_secs_f64().max(1e-6);
    (rounds as f64 * 0.2 / el, n)
}

// ---------------------------------------------------------------- game controllers

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pad {
    pub name: String,
    /// eventN
    pub event: String,
}

fn has_bit(words: &str, bit: usize) -> bool {
    // hex words, the highest first, 64 bits each (or 32 on 32-bit kernels; 64 here)
    let ws: Vec<&str> = words.split_whitespace().collect();
    let i = bit / 64;
    if i >= ws.len() {
        return false;
    }
    u64::from_str_radix(ws[ws.len() - 1 - i], 16).is_ok_and(|w| w & (1 << (bit % 64)) != 0)
}

/// /proc/bus/input/devices: the game controllers (gamepad or joystick buttons with a stick).
pub fn parse_pads(text: &str) -> Vec<Pad> {
    let mut v = vec![];
    for block in text.split("\n\n") {
        let (mut name, mut handlers, mut keys, mut abs) = ("", "", "", "");
        for l in block.lines() {
            if let Some(x) = l.strip_prefix("N: Name=") {
                name = x.trim_matches('"');
            } else if let Some(x) = l.strip_prefix("H: Handlers=") {
                handlers = x;
            } else if let Some(x) = l.strip_prefix("B: KEY=") {
                keys = x;
            } else if let Some(x) = l.strip_prefix("B: ABS=") {
                abs = x;
            }
        }
        let Some(ev) = handlers.split_whitespace().find(|h| h.starts_with("event")) else { continue };
        // gamepad (BTN_SOUTH 0x130) or joystick (BTN_JOYSTICK 0x120) buttons and a stick (ABS_X);
        // not the joystick handler alone: virtual pointers (keyd) get one too. A mouse button
        // (BTN_LEFT 0x110) rules a device out.
        let pad = (has_bit(keys, 0x130) || has_bit(keys, 0x120)) && has_bit(abs, 0) && !has_bit(keys, 0x110);
        // motion sensors and touchpads of PlayStation pads are separate devices without buttons
        if pad && !name.ends_with("Motion Sensors") && !name.ends_with("Touchpad") {
            v.push(Pad { name: name.to_string(), event: ev.to_string() });
        }
    }
    v
}

pub fn pads() -> Vec<Pad> {
    std::fs::read_to_string("/proc/bus/input/devices").map(|t| parse_pads(&t)).unwrap_or_default()
}

pub const EV_KEY: u16 = 1;
pub const EV_ABS: u16 = 3;

/// One evdev event (struct input_event on 64-bit Linux: 24 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputEvent {
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

pub fn parse_events(b: &[u8]) -> Vec<InputEvent> {
    b.as_chunks::<24>().0.iter().map(|c| InputEvent { kind: u16::from_le_bytes([c[16], c[17]]), code: u16::from_le_bytes([c[18], c[19]]), value: i32::from_le_bytes([c[20], c[21], c[22], c[23]]) }).collect()
}

/// The range of an axis (EVIOCGABS). (min, max)
pub fn abs_range(f: &std::fs::File, axis: u16) -> Option<(i32, i32)> {
    use std::os::fd::AsRawFd;
    extern "C" {
        fn ioctl(fd: i32, req: u64, ...) -> i32;
    }
    let mut info = [0i32; 6];
    // _IOR('E', 0x40 + abs, struct input_absinfo) — 24 bytes
    let req: u64 = (2 << 30) | (24 << 16) | ((b'E' as u64) << 8) | (0x40 + axis as u64);
    // SAFETY: EVIOCGABS fills a 24-byte struct input_absinfo; `info` is that size and lives
    // for the whole call.
    let r = unsafe { ioctl(f.as_raw_fd(), req, info.as_mut_ptr()) };
    (r == 0 && info[2] > info[1]).then_some((info[1], info[2]))
}

/// A controller's events while `stop` is unset: `on` gets each key / axis event (axes scaled to
/// -1..1, triggers 0..1). Err(text) when the device cannot be opened (no permission: the input
/// group or Steam's controller rules give it).
pub fn read_pad(event: &str, stop: &AtomicBool, on: &mut dyn FnMut(InputEvent, f64)) -> Result<(), std::io::Error> {
    use std::os::unix::fs::OpenOptionsExt;
    const O_NONBLOCK: i32 = 0o4000;
    let path = format!("/dev/input/{event}");
    let mut f = std::fs::OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(path)?;
    let mut ranges = std::collections::HashMap::new();
    for a in [0u16, 1, 2, 3, 4, 5, 16, 17] {
        if let Some(r) = abs_range(&f, a) {
            ranges.insert(a, r);
        }
    }
    let mut buf = [0u8; 24 * 64];
    while !stop.load(Ordering::Relaxed) {
        match f.read(&mut buf) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                for e in parse_events(&buf[..n]) {
                    let scaled = match (e.kind, ranges.get(&e.code)) {
                        (EV_ABS, Some(&(lo, hi))) => {
                            let t = (e.value - lo) as f64 / (hi - lo) as f64;
                            // triggers (Z, RZ) from rest at 0; sticks and the hat centred
                            if lo >= 0 && matches!(e.code, 2 | 5) {
                                t
                            } else {
                                t * 2.0 - 1.0
                            }
                        }
                        _ => e.value as f64,
                    };
                    on(e, scaled);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(8)),
            // unplugged
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// A short name for a controller button code.
pub fn pad_button(code: u16) -> Option<&'static str> {
    Some(match code {
        0x130 => "A",
        0x131 => "B",
        0x133 => "X",
        0x134 => "Y",
        0x136 => "LB",
        0x137 => "RB",
        0x138 => "LT",
        0x139 => "RT",
        0x13a => "Back",
        0x13b => "Start",
        0x13c => "Guide",
        0x13d => "LS",
        0x13e => "RS",
        0x220 => "↑",
        0x221 => "↓",
        0x222 => "←",
        0x223 => "→",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ping_summary() {
        let out = "PING 1.1.1.1 (1.1.1.1) 56(84) bytes of data.\n\n--- 1.1.1.1 ping statistics ---\n5 packets transmitted, 4 received, 20% packet loss, time 803ms\nrtt min/avg/max/mdev = 11.201/14.500/19.900/3.100 ms\n";
        let p = parse_ping(out).unwrap();
        assert_eq!((p.sent, p.received), (5, 4));
        assert_eq!(p.avg_ms, Some(14.5));
        assert_eq!(p.mdev_ms, Some(3.1));
        assert_eq!(p.loss_pct(), 20);
        let none = parse_ping("5 packets transmitted, 0 received, 100% packet loss, time 4090ms\n").unwrap();
        assert_eq!(none.avg_ms, None);
        assert_eq!(none.loss_pct(), 100);
        assert!(parse_ping("ping: connect: Network is unreachable").is_none());
    }

    #[test]
    fn gateway_from_route() {
        let t = "Iface\tDestination\tGateway \tFlags\nwlan0\t0064A8C0\t00000000\t0001\nwlan0\t00000000\t0164A8C0\t0003\n";
        assert_eq!(parse_gateway(t).as_deref(), Some("192.168.100.1"));
        assert_eq!(parse_gateway("Iface\tDestination\nlo\t0000007F\t00000000\t0001\n"), None);
    }

    #[test]
    fn wifi() {
        let t = "Connected to 11:22:33:44:55:66 (on wlan0)\n\tSSID: Home\n\tfreq: 5180.0\n\tsignal: -59 dBm\n\trx bitrate: 816.6 MBit/s 160MHz\n\ttx bitrate: 720.6 MBit/s\n";
        let w = parse_iw_link(t).unwrap();
        assert_eq!((w.ssid.as_str(), w.signal_dbm, w.freq_mhz, w.rx_mbit), ("Home", -59, Some(5180), Some(816.6)));
        assert!(parse_iw_link("Not connected.\n").is_none());
        let p = "Inter-| sta-|   Quality        |\n face | tus | link level noise |\n wlan0: 0000   54.  -56.  -256        0      0\n";
        assert_eq!(parse_proc_wireless(p), vec![("wlan0".to_string(), -56)]);
        assert_eq!(signal_quality(-50).1, "excellent");
        assert_eq!(signal_quality(-70).1, "fair");
        assert_eq!(signal_quality(-95), (0.0, "weak"));
    }

    #[test]
    fn pactl_devices() {
        let j = r#"[{"name":"alsa_output.hdmi","description":"HDMI"},{"name":"alsa_input.mic","description":"Mic"},{"name":"alsa_output.hdmi.monitor","description":"Monitor of HDMI","monitor_of_sink":"alsa_output.hdmi"}]"#;
        let d = parse_pactl_devices(j);
        assert_eq!(d.len(), 2);
        assert_eq!(d[1], AudioDevice { name: "alsa_input.mic".into(), desc: "Mic".into() });
        assert!(parse_pactl_devices("garbage").is_empty());
    }

    #[test]
    fn wav_round_trip() {
        let s = tone(8000, 0.1, 440.0);
        let st = stereo(&s, 1.0, 0.0);
        let b = write_wav(8000, 2, &st);
        let (r, c, back) = read_wav(&b).unwrap();
        assert_eq!((r, c), (8000, 2));
        assert_eq!(back, st);
        // the right side is silent, the left is not
        assert!(back.iter().skip(1).step_by(2).all(|&x| x == 0));
        assert!(back.iter().step_by(2).any(|&x| x != 0));
        assert_eq!(to_mono(2, &[10, 20, -4, 4]), vec![15, 0]);
        assert!(read_wav(b"nope").is_none());
    }

    #[test]
    fn levels() {
        assert_eq!(peak_db(&[0, 0]), -96.0);
        assert!((peak_db(&[i16::MIN]) - 0.0).abs() < 0.01);
        assert!((peak_db(&[3277]) + 20.0).abs() < 0.1);
        assert_eq!(meter(-96.0), 0.0);
        assert_eq!(meter(0.0), 1.0);
        assert_eq!(mic_verdict(-70.0), "silent");
        assert_eq!(mic_verdict(-40.0), "quiet");
        assert_eq!(mic_verdict(-10.0), "heard");
    }

    #[test]
    fn bluetooth_lines() {
        assert_eq!(parse_bt_device("\x1b[0;92m[NEW]\x1b[0m Device AA:BB:CC:DD:EE:FF WH-1000XM4"), Some(("AA:BB:CC:DD:EE:FF".into(), "WH-1000XM4".into())));
        assert_eq!(parse_bt_device("Device 11:22:33:44:55:66 11-22-33-44-55-66").map(|x| x.1), Some("11:22:33:44:55:66".into()));
        assert_eq!(parse_bt_device("[CHG] Device AA:BB:CC:DD:EE:FF RSSI: -60"), None);
        assert_eq!(parse_bt_device("Discovery started"), None);
        assert_eq!(parse_bt_seen("[CHG] Device AA:BB:CC:DD:EE:FF RSSI: 0xffffffc4 (-60)").as_deref(), Some("AA:BB:CC:DD:EE:FF"));
        assert_eq!(parse_bt_seen("[CHG] Device AA:BB:CC:DD:EE:FF Connected: yes"), None);
        assert_eq!(parse_bt_powered("Controller X\n\tPowered: no\n"), Some(false));
        assert_eq!(parse_bt_powered("\tPowered: yes"), Some(true));
    }

    #[test]
    fn vulkan_summary() {
        let t = "==========\nVULKANINFO\n==========\nDevices:\n========\nGPU0:\n\tapiVersion         = 1.4.363\n\tdeviceType         = PHYSICAL_DEVICE_TYPE_DISCRETE_GPU\n\tdeviceName         = AMD Radeon RX 9070 XT (RADV GFX1201)\n\tdriverName         = radv\n\tdriverInfo         = Mesa 26.3.2\nGPU1:\n\tapiVersion         = 1.4.318\n\tdeviceType         = PHYSICAL_DEVICE_TYPE_CPU\n\tdeviceName         = llvmpipe (LLVM 21.1.0, 256 bits)\n\tdriverName         = llvmpipe\n";
        let g = parse_vulkan(t);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0], VkGpu { name: "AMD Radeon RX 9070 XT (RADV GFX1201)".into(), kind: "discrete".into(), driver: "Mesa 26.3.2".into(), api: "1.4.363".into() });
        assert_eq!((g[1].kind.as_str(), g[1].driver.as_str()), ("cpu", "llvmpipe"));
        assert!(parse_vulkan("ERROR: no devices").is_empty());
    }

    #[test]
    fn pads_from_proc() {
        let t = "I: Bus=0003\nN: Name=\"Microsoft X-Box 360 pad\"\nH: Handlers=event20 js0\nB: KEY=7cdb000000000000 0 0 0 0\nB: ABS=3003f\n\nI: Bus=0003\nN: Name=\"Logitech Mouse\"\nH: Handlers=mouse0 event9\nB: KEY=1f0000 0 0 0 0\n\nN: Name=\"Sony Wireless Controller\"\nH: Handlers=event21\nB: KEY=7fdb000000000000 0 0 0 0\nB: ABS=3003f\n\nN: Name=\"Sony Wireless Controller Motion Sensors\"\nH: Handlers=event22 js2\n\nN: Name=\"keyd virtual pointer\"\nH: Handlers=event24 js1 mouse3\nB: KEY=ff0000 0 0 0 0\nB: ABS=3\n";
        let p = parse_pads(t);
        assert_eq!(p.iter().map(|p| p.event.as_str()).collect::<Vec<_>>(), vec!["event20", "event21"]);
        assert_eq!(pad_button(0x130), Some("A"));
        assert_eq!(pad_button(0x1), None);
    }

    #[test]
    fn events() {
        let mut b = vec![0u8; 48];
        b[16..18].copy_from_slice(&1u16.to_le_bytes());
        b[18..20].copy_from_slice(&0x130u16.to_le_bytes());
        b[20..24].copy_from_slice(&1i32.to_le_bytes());
        b[40..42].copy_from_slice(&3u16.to_le_bytes());
        b[44..48].copy_from_slice(&(-5i32).to_le_bytes());
        assert_eq!(parse_events(&b), vec![InputEvent { kind: 1, code: 0x130, value: 1 }, InputEvent { kind: 3, code: 0, value: -5 }]);
    }

    #[test]
    fn disk_and_cpu_quick() {
        let d = std::env::temp_dir().join(format!("andalus-ttest-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let stop = AtomicBool::new(false);
        let (w, r) = disk_test(&d, 8, &stop, &|_, _| {}).unwrap();
        assert!(w > 0.0 && r > 0.0);
        // the file is gone
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        stop.store(true, Ordering::Relaxed);
        assert!(disk_test(&d, 8, &stop, &|_, _| {}).is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        // left-over files: a program that is gone (pid 0 never names a running program here)
        // and our own; other names stay
        for n in ["disk-test-0-1.bin", &format!("disk-test-{}-9.bin", std::process::id()), "disk-test-x.bin", "keep.bin"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        clean_disk_tests(&d, false);
        let mut left: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        left.sort();
        assert_eq!(left, vec![format!("disk-test-{}-9.bin", std::process::id()), "disk-test-x.bin".into(), "keep.bin".into()]);
        clean_disk_tests(&d, true);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        std::fs::remove_dir_all(&d).unwrap();
        let stop = AtomicBool::new(false);
        let (score, n) = cpu_bench(0.3, &stop, &|_| {});
        assert!(score > 0.0 && n >= 1);
    }
}
