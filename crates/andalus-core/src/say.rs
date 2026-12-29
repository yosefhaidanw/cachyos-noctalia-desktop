//! Printing when nobody may be listening any more (`andalus history | head -5`): a command that only
//! reads ends quietly then; one that changes something goes on to its end and only stops printing.
use std::fmt::Arguments;
use std::io::{ErrorKind, Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

/// The word that makes `andalus` pass on another's output (see [`go_on`]).
pub const RELAY: &str = "--pass-on-output";

static READS: AtomicBool = AtomicBool::new(false);

/// This command changes nothing so far: with nobody left to read, it may end.
pub fn only_reads() {
    READS.store(true, Ordering::Relaxed);
}

fn put(mut to: impl Write, what: Arguments) {
    let r = to.write_fmt(what).and_then(|()| to.flush());
    if r.is_err_and(|e| e.kind() == ErrorKind::BrokenPipe) && READS.load(Ordering::Relaxed) {
        std::process::exit(0);
    }
}

pub fn out(what: Arguments) {
    put(std::io::stdout().lock(), what);
}

pub fn err(what: Arguments) {
    put(std::io::stderr().lock(), what);
}

/// From here on something changes. The programs and scripts a run starts write to the same place,
/// and a closed pipe would end them in the middle of their work: where the output is a pipe, a
/// second `andalus` stands before it, which reads to the end whoever listens.
pub fn go_on() {
    READS.store(false, Ordering::Relaxed);
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::Relaxed) {
        return;
    }
    let place = |fd: i32| std::fs::read_link(format!("/proc/self/fd/{fd}")).ok().filter(|p| p.to_string_lossy().starts_with("pipe:") || p.to_string_lossy().starts_with("socket:"));
    let (one, two) = (place(1), place(2));
    let _ = std::io::stdout().flush();
    if one.is_some() {
        stand_before(1, if one == two { &[1, 2] } else { &[1] });
    }
    if two.is_some() && one != two {
        stand_before(2, &[2]);
    }
}

fn stand_before(at: i32, fds: &[i32]) {
    use std::os::fd::{AsFd, AsRawFd};
    let to = if at == 1 { std::io::stdout().as_fd().try_clone_to_owned() } else { std::io::stderr().as_fd().try_clone_to_owned() };
    let (Ok(to), Ok(me)) = (to, std::env::current_exe()) else { return };
    let Ok(mut child) = Command::new(me).arg(RELAY).stdin(Stdio::piped()).stdout(to).stderr(Stdio::null()).spawn() else { return };
    let Some(pipe) = child.stdin.take() else { return };
    for fd in fds {
        // SAFETY: both numbers are open files of this process; 1 and 2 stay open all its life
        unsafe { libc::dup2(pipe.as_raw_fd(), *fd) };
    }
}

/// What the second `andalus` does: pass on, and when nobody reads any more, only read.
pub fn relay() {
    let (mut from, mut to) = (std::io::stdin().lock(), Some(std::io::stdout()));
    let mut b = [0u8; 8192];
    loop {
        match from.read(&mut b) {
            Ok(0) => return,
            Ok(n) => {
                if to.as_mut().is_some_and(|t| t.write_all(&b[..n]).and_then(|()| t.flush()).is_err()) {
                    to = None;
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}
