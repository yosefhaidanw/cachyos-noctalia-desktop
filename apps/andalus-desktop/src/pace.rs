//! Keeps the picker and the transitions smooth on slow machines, quietly. The frames of our own
//! movements are timed; when too many come late the picture gets simpler (`Governor`), step by
//! step and for this session only. A machine that keeps up never sees any of it. The same timings
//! feed `andalus-desktop trace` (trace.rs).
//!
//! What each step leaves out (each one keeps what the ones before it left out):
//! 1. the backdrop's film grain; the backdrop and the screen-size picture wait longer for the
//!    browsing to stop;
//! 2. the backdrop's cross-fade and the faint line around the cards; wallpaper changes fade instead of playing an effect;
//! 3. the backdrop's picture (its mean colour stays) and the fine scaling of the cards.
use gtk::gdk;
use std::cell::{Cell, RefCell};

/// Give the free memory in the heap back to the system: what big pictures were decoded in stays with
/// the process otherwise, for as long as it lives. (On a thread: a hundred megabytes take a moment.)
pub fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    std::thread::spawn(|| {
        // SAFETY: glibc's malloc_trim only releases free heap pages
        unsafe { libc::malloc_trim(0) }
    });
}

pub const MAX: u8 = 3;
/// Frames looked at together, and how many of them late make the picture simpler: more than a burst
/// of pictures arriving on a machine that is fast enough, and still found within half a second.
const WINDOW: usize = 24;
const LATE: usize = 9;
/// After a step nothing is counted for a few frames (new pictures are uploaded).
const GRACE: u32 = 4;
/// Smooth frames in a row before the step before is tried again: doubled each time that fails…
const GOOD: u32 = 360;
/// …and after this many failures it is left alone for the session.
const TRIES: u8 = 3;

/// Late: a frame that missed its turn on the screen. Below 14 ms (71 a second) a frame is never
/// late, so a fast monitor alone does not cost a machine its picture.
pub fn is_late(dt_us: i64, refresh_us: i64) -> bool {
    let r = if refresh_us > 0 { refresh_us } else { 16_667 };
    dt_us > (r * 8 / 5).max(14_000)
}

/// Decides from the times between frames how simple the picture has to be.
#[derive(Default)]
pub struct Governor {
    level: u8,
    seen: Vec<bool>,
    grace: u32,
    good: u32,
    /// how often leaving a level (by index) for the better one has failed
    failed: [u8; MAX as usize + 1],
    /// this level is a try: a step back down counts as failed
    trying: bool,
}

impl Governor {
    /// One frame `dt` µs after the one before. The new level, when it changed.
    pub fn frame(&mut self, dt_us: i64, refresh_us: i64) -> Option<u8> {
        if self.grace > 0 {
            self.grace -= 1;
            return None;
        }
        let late = is_late(dt_us, refresh_us);
        if self.seen.len() == WINDOW {
            self.seen.remove(0);
        }
        self.seen.push(late);
        if self.seen.iter().filter(|l| **l).count() >= LATE && self.level < MAX {
            if self.trying {
                self.failed[self.level as usize + 1] += 1;
            }
            return Some(self.go(self.level + 1, false));
        }
        // (a single late frame does not start the count again: a picture just arrived)
        self.good = if late { self.good.saturating_sub(60) } else { self.good + 1 };
        if self.good >= GOOD {
            self.trying = false; // it holds
        }
        let failed = self.failed[self.level as usize];
        if self.level > 0 && failed < TRIES && self.good >= GOOD << failed {
            return Some(self.go(self.level - 1, true));
        }
        None
    }

    fn go(&mut self, level: u8, trying: bool) -> u8 {
        self.level = level;
        self.trying = trying;
        self.seen.clear();
        self.good = 0;
        self.grace = GRACE;
        level
    }
}

/// The wallpaper transitions: an effect that came out choppy is replaced by a plain fade for the
/// next ones; now and then the effect gets another chance, more seldom each time.
#[derive(Default)]
struct Changes {
    fades_left: u32,
    slow: u32,
}

impl Changes {
    /// The next one should be a plain fade.
    fn next_is_plain(&mut self) -> bool {
        let plain = self.fades_left > 0;
        self.fades_left = self.fades_left.saturating_sub(1);
        plain
    }

    /// `longest`: the longest time between two frames, µs.
    fn played(&mut self, frames: usize, late: usize, longest: i64) {
        if longest > 500_000 {
            return; // covered by windows (the compositor then sends no frames): says nothing
        }
        // (over a second long: a handful of frames is slow, too)
        if frames < WINDOW || late * WINDOW >= LATE * frames {
            self.slow = (self.slow + 1).min(4);
            self.fades_left = 4 << self.slow;
        } else {
            self.slow = 0;
        }
    }
}

thread_local! {
    static GOV: RefCell<Governor> = RefCell::default();
    static CHANGES: RefCell<Changes> = RefCell::default();
    static LEVEL: Cell<u8> = const { Cell::new(0) };
    /// the last frame counted: two movements at once (cards and backdrop) share their frames
    static COUNTED: Cell<i64> = const { Cell::new(0) };
    static TOLD: RefCell<Vec<Box<dyn Fn()>>> = RefCell::default();
}

/// ANDALUS_PACE=0…3 holds one level (for tests and pictures).
fn forced() -> Option<u8> {
    thread_local!(static F: Option<u8> = std::env::var("ANDALUS_PACE").ok().and_then(|v| v.parse().ok()).map(|v: u8| v.min(MAX)));
    F.with(|f| *f)
}

/// How simple the picture is now: 0 (everything) to `MAX`.
pub fn level() -> u8 {
    forced().unwrap_or_else(|| LEVEL.with(|l| l.get()))
}

/// `f` runs after the level has changed.
pub fn on_change(f: impl Fn() + 'static) {
    TOLD.with(|t| t.borrow_mut().push(Box::new(f)));
}

/// Wallpaper changes fade instead of playing an effect now. Asked once per change.
pub fn plain_change() -> bool {
    CHANGES.with(|c| c.borrow_mut().next_is_plain()) || level() >= 2
}

/// An effect has been played: its frames, how many of them were late, and the longest (µs).
pub fn change_played(frames: usize, late: usize, longest: i64) {
    CHANGES.with(|c| c.borrow_mut().played(frames, late, longest));
}

/// The refresh interval of the screen a clock belongs to, in µs.
pub fn refresh(clock: &gdk::FrameClock) -> i64 {
    clock.refresh_info(clock.frame_time()).0
}

/// Times one movement of the picker, frame by frame.
#[derive(Default)]
pub struct Meter(Cell<i64>);

impl Meter {
    /// The movement starts (again) with the next frame.
    pub fn reset(&self) {
        self.0.set(0);
    }

    /// A frame of the movement `what` is being made.
    pub fn frame(&self, clock: &gdk::FrameClock, what: &'static str) {
        let now = clock.frame_time();
        let last = self.0.replace(now);
        if last == 0 || now <= last {
            return;
        }
        let r = refresh(clock);
        crate::trace::frame(what, now - last, r);
        if COUNTED.with(|c| c.replace(now)) == now {
            return;
        }
        if let Some(l) = GOV.with(|g| g.borrow_mut().frame(now - last, r)) {
            LEVEL.with(|x| x.set(l));
            if std::env::var_os("ANDALUS_TRACE").is_some() {
                eprintln!("trace: pace {l} ({what})");
            }
            crate::trace::note(format!("picture step {l} during {what}"));
            // (not inside the frame that found it)
            gtk::glib::idle_add_local_once(|| TOLD.with(|t| t.borrow().iter().for_each(|f| f())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: i64 = 16_667;

    fn run(g: &mut Governor, n: u32, dt: impl Fn(u32) -> i64) -> Vec<u8> {
        (0..n).filter_map(|i| g.frame(dt(i), R)).collect()
    }

    #[test]
    fn what_is_late() {
        assert!(!is_late(16_700, R) && !is_late(20_000, R) && is_late(33_000, R));
        // 180 Hz: 90 frames a second are fine, 60 are not
        assert!(!is_late(11_100, 5_555) && is_late(16_700, 5_555));
        assert!(!is_late(16_700, 0) && is_late(33_000, 0), "an unknown rate counts as 60 Hz");
    }

    #[test]
    fn a_fast_machine_keeps_everything() {
        let mut g = Governor::default();
        // a picture arriving now and then costs a frame or two
        assert!(run(&mut g, 5000, |i| if i % 40 < 2 { 60_000 } else { R }).is_empty());
        assert_eq!(g.level, 0);
    }

    #[test]
    fn a_slow_one_steps_down_quickly_and_only_as_far_as_needed() {
        let mut g = Governor::default();
        assert_eq!(run(&mut g, LATE as u32, |_| 50_000), [1]);
        assert_eq!(run(&mut g, 200, |_| 50_000), [2, 3]);
        let mut g = Governor::default();
        assert_eq!(run(&mut g, LATE as u32 + 2, |_| 40_000), [1]);
        assert!(run(&mut g, 100, |_| R).is_empty(), "level 1 is enough");
    }

    #[test]
    fn it_does_not_go_back_and_forth() {
        // smooth at level 1, too slow at level 0
        let mut g = Governor::default();
        let mut steps = vec![];
        for _ in 0..200_000 {
            let dt = if g.level == 0 { 40_000 } else { R };
            steps.extend(g.frame(dt, R));
        }
        assert_eq!(steps, [1, 0, 1, 0, 1, 0, 1], "three tries, then it stays");
    }

    #[test]
    fn it_comes_back_when_the_load_is_gone() {
        let mut g = Governor::default();
        run(&mut g, 100, |_| 50_000);
        assert_eq!(g.level, 3);
        assert_eq!(run(&mut g, 3000, |_| R), [2, 1, 0]);
    }

    #[test]
    fn choppy_effects_become_fades() {
        let mut c = Changes::default();
        assert!(!c.next_is_plain());
        c.played(70, 3, 60_000);
        assert!(!c.next_is_plain());
        c.played(6, 3, 1_200_000); // behind a full-screen window
        assert!(!c.next_is_plain());
        c.played(30, 15, 60_000);
        assert_eq!((0..20).filter(|_| c.next_is_plain()).count(), 8);
        c.played(5, 5, 300_000); // slow again: longer
        assert_eq!((0..40).filter(|_| c.next_is_plain()).count(), 16);
        c.played(80, 0, 17_000);
        assert!(!c.next_is_plain());
    }
}
