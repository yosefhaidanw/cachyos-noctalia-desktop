//! System-audio analysis for the music visual: what is playing (any app) is read from PipeWire's
//! default output monitor (`pw-record` with stream.capture.sink, raw f32 stereo to a pipe), mixed
//! to mono and analysed with an FFT on a worker thread. Nothing is stored or sent anywhere; the
//! capture runs only while a visual is subscribed and stops when the last one drops its handle.
//!
//! Output (`Spectrum`): BANDS log-spaced bands from 40 Hz to 12 kHz, each 0..1 after an automatic
//! gain (slowly adapting peak), plus bass / mid / treble energies and a silence flag. The UI
//! side smooths it per frame (fast attack, slow release) so motion stays fluid at 180 Hz.
use rustfft::{num_complex::Complex, FftPlanner};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub const BANDS: usize = 48;
const RATE: f32 = 48_000.0;
const N: usize = 2048; // FFT size (~43 ms window)
const HOP: usize = 512; // a new analysis every ~10.7 ms

#[derive(Clone, Default)]
pub struct Spectrum {
    pub bands: Vec<f32>,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
    pub silent: bool,
}

struct Shared {
    spec: Mutex<Spectrum>,
    users: AtomicUsize,
    /// bumped by every start/stop: a reader thread runs only while the generation is its own,
    /// so a quick stop+start can never leave two readers or stop the new one
    gen: AtomicUsize,
    child: Mutex<Option<Child>>,
}

fn shared() -> &'static Arc<Shared> {
    static S: OnceLock<Arc<Shared>> = OnceLock::new();
    S.get_or_init(|| {
        Arc::new(Shared {
            spec: Mutex::new(Spectrum { bands: vec![0.0; BANDS], silent: true, ..Default::default() }),
            users: AtomicUsize::new(0),
            gen: AtomicUsize::new(0),
            child: Mutex::new(None),
        })
    })
}

/// Keeps the capture running while alive.
pub struct Handle;

impl Drop for Handle {
    fn drop(&mut self) {
        let s = shared();
        if s.users.fetch_sub(1, Ordering::SeqCst) == 1 {
            stop();
        }
    }
}

pub fn subscribe() -> Handle {
    let s = shared();
    if s.users.fetch_add(1, Ordering::SeqCst) == 0 {
        start();
    }
    Handle
}

pub fn latest() -> Spectrum {
    shared().spec.lock().map(|g| g.clone()).unwrap_or_default()
}

pub fn stop() {
    let s = shared();
    s.gen.fetch_add(1, Ordering::SeqCst);
    if let Some(mut c) = s.child.lock().ok().and_then(|mut g| g.take()) {
        let _ = c.kill();
        let _ = c.wait();
    }
}

fn start() {
    let s = shared().clone();
    let my = s.gen.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let child = Command::new("pw-record")
            .args([
                "-P",
                "{ stream.capture.sink=true node.name=andalus-visualizer media.name=\"Andalus visualizer\" }",
                "--format", "f32", "--rate", "48000", "--channels", "2", "--latency", "10ms", "--container", "raw", "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return };
        let Some(mut out) = child.stdout.take() else { return };
        if let Ok(mut g) = s.child.lock() {
            if s.gen.load(Ordering::SeqCst) != my {
                // stopped while starting
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            if let Some(mut old) = g.replace(child) {
                let _ = old.kill();
                let _ = old.wait();
            }
        }
        analyse(&s, &mut out, my);
    });
}

/// Band edges (FFT bins), log-spaced 35 Hz .. 16 kHz, at least one bin wide.
fn band_edges() -> Vec<(usize, usize)> {
    let (lo, hi) = (40f32, 12_000f32);
    let bin = |f: f32| ((f / RATE) * N as f32).round() as usize;
    let mut out = Vec::with_capacity(BANDS);
    let mut prev = bin(lo).max(1);
    for i in 1..=BANDS {
        let f = lo * (hi / lo).powf(i as f32 / BANDS as f32);
        let b = bin(f).max(prev + 1).min(N / 2);
        out.push((prev, b));
        prev = b;
    }
    out
}

fn analyse(s: &Shared, out: &mut impl Read, my: usize) {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
    let window: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (N - 1) as f32).cos()).collect();
    let edges = band_edges();
    let mut ring = vec![0f32; N];
    let mut filled = 0usize;
    let mut buf = vec![0u8; HOP * 8]; // HOP stereo f32 frames
    let mut scratch = vec![Complex::new(0f32, 0f32); N];
    let mut peak = 1e-3f32; // automatic gain
    let mut quiet_frames = 0u32;
    while s.gen.load(Ordering::SeqCst) == my {
        if out.read_exact(&mut buf).is_err() {
            break;
        }
        ring.copy_within(HOP.., 0);
        let mut energy = 0f32;
        for (i, fr) in buf.as_chunks::<8>().0.iter().enumerate() {
            let l = f32::from_le_bytes([fr[0], fr[1], fr[2], fr[3]]);
            let r = f32::from_le_bytes([fr[4], fr[5], fr[6], fr[7]]);
            let m = (l + r) * 0.5;
            energy += m * m;
            ring[N - HOP + i] = m;
        }
        filled = (filled + HOP).min(N);
        if filled < N {
            continue;
        }
        let rms = (energy / HOP as f32).sqrt();
        quiet_frames = if rms < 1e-4 { quiet_frames + 1 } else { 0 };
        for i in 0..N {
            scratch[i] = Complex::new(ring[i] * window[i], 0.0);
        }
        fft.process(&mut scratch);
        let mut bands = Vec::with_capacity(BANDS);
        for &(a, b) in &edges {
            let mut m = 0f32;
            for c in &scratch[a..b] {
                m = m.max(c.norm());
            }
            // perceptual: compress, and lift highs a little (they carry less energy)
            let f = (a as f32 / N as f32) * RATE;
            let tilt = 1.0 + (f / 1000.0).max(0.0).sqrt() * 0.35;
            bands.push((m * tilt).powf(0.6));
        }
        let frame_peak = bands.iter().cloned().fold(0f32, f32::max);
        // gain: rise at once to a louder peak, relax slowly (~3 s) so quiet passages still move
        peak = if frame_peak > peak { frame_peak } else { peak * 0.996 + frame_peak * 0.004 }.max(1e-3);
        for v in bands.iter_mut() {
            *v = (*v / peak).clamp(0.0, 1.0);
        }
        let avg = |r: std::ops::Range<usize>| bands[r.clone()].iter().sum::<f32>() / r.len() as f32;
        let spec = Spectrum {
            bass: avg(0..BANDS / 6),
            mid: avg(BANDS / 6..BANDS * 2 / 3),
            treble: avg(BANDS * 2 / 3..BANDS),
            silent: quiet_frames > 40, // ~0.4 s of silence
            bands,
        };
        if let Ok(mut g) = s.spec.lock() {
            *g = spec;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1 kHz stereo tone must light up the band that contains 1 kHz, and be "not silent".
    #[test]
    fn tone_lands_in_its_band() {
        let frames = N * 6;
        let mut raw = Vec::with_capacity(frames * 8);
        for i in 0..frames {
            let v = (std::f32::consts::TAU * 1000.0 * i as f32 / RATE).sin() * 0.5;
            raw.extend_from_slice(&v.to_le_bytes());
            raw.extend_from_slice(&v.to_le_bytes());
        }
        let s = Shared {
            spec: Mutex::new(Spectrum::default()),
            users: AtomicUsize::new(1),
            gen: AtomicUsize::new(1),
            child: Mutex::new(None),
        };
        analyse(&s, &mut std::io::Cursor::new(raw), 1);
        let spec = s.spec.lock().unwrap().clone();
        assert!(!spec.silent);
        let (best, _) = spec.bands.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap();
        let (a, b) = band_edges()[best];
        let (fa, fb) = (a as f32 * RATE / N as f32, b as f32 * RATE / N as f32);
        assert!(fa <= 1000.0 && 1000.0 <= fb + RATE / N as f32, "peak band {best}: {fa}-{fb} Hz");
        assert!(spec.mid > spec.bass && spec.mid > spec.treble);
    }
}
