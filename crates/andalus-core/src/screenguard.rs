//! Changing the screens so that a wrong setup is never the end of it.
//!
//! 1. The whole present setup is written down (`screens/trial.json`).
//! 2. A one-time systemd timer of the user is started that puts it back: it lives outside our
//!    window and outside its process, so it also works when the window hangs, crashes or is killed.
//! 3. Only then the change, in one command, and it is read back. That can take some seconds, so the
//!    first timer has time ([`ARMED`]); once the change is in effect a second, nearer one ([`SOON`]) is
//!    started in its place: nobody waits longer than needed when the window is gone.
//! 4. The window asks on every screen that is on; [`keep`] takes the timers away. Anything else goes
//!    back: "Go back", silence ([`ASK`] seconds), or, without us, the timer.
//!
//! Who acts (keep, go back, the timer) first takes the note away by renaming it, which only one can
//! do: a late "Keep" never meets a return on its way.
//!
//! A PC that is switched off in between comes back with the new setup (KDE has saved it) and without
//! the timer: the note is still there then ([`left_over`]), and the window offers to go back.
use crate::journal::{self, Entry};
use crate::screens::{self, Layout, Setup};
use crate::{apply, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// So long the question is on the screens.
pub const ASK: u32 = 15;
/// The timer: the question, and the time the change itself may take before it.
pub const ARMED: u32 = 28;
/// The second timer, from the moment the change is in effect.
pub const SOON: u32 = 19;
/// The argument that makes the program put the setup from before a run back and end ([`from_timer`]).
pub const FLAG: &str = "--screens-back";

/// A change that nobody has said yes to yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    pub run: String,
    pub since: u64,
    /// the set it is about, and the names of its screens ([`screens::journal_key`])
    pub key: String,
    pub before: Setup,
    pub after: Setup,
    /// the run it takes back, when it is an undo
    #[serde(default)]
    pub undoes: Option<String>,
    /// when the first of the timers goes off
    #[serde(default)]
    pub until: u64,
}

/// Why a change did not happen or did not stay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// nothing was changed
    Refused(String),
    /// tried, not taken by the screens: the old setup is back
    Back(String),
    /// tried, and the old setup could not be brought back completely either
    Stuck(String),
    /// the return has already begun
    TooLate,
}

const NOTE: &str = "trial.json";
const GOING: &str = "trial.going.json";

fn path(n: &str) -> PathBuf {
    screens::dir().join(n)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn load(n: &str) -> Option<Trial> {
    let t: Trial = serde_json::from_str(&std::fs::read_to_string(path(n)).ok()?).ok()?;
    Setup::parse(&t.before.json()).ok()?;
    Some(t)
}

/// The names of the two timers of a run.
fn units(run: &str) -> [String; 2] {
    [format!("andalus-screens-back-{run}"), format!("andalus-screens-soon-{run}")]
}

fn quiet(prog: &str, args: &[&str]) -> bool {
    Command::new(prog).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// What the timer's service needs to know of this session.
const ENV: &[&str] = &["WAYLAND_DISPLAY", "DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE", "KDE_FULL_SESSION", "KDE_SESSION_VERSION", "HOME", "PATH", "XDG_STATE_HOME", "XDG_CONFIG_HOME", "ANDALUS_SCREENS_TOOL"];

/// systemd-run's arguments for the return.
fn timer_args(unit: &str, run: &str, secs: u32, program: &str, env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut a: Vec<String> = ["--user", "--quiet", "--collect", "--service-type=oneshot", "--timer-property=AccuracySec=100ms"].map(String::from).to_vec();
    a.push(format!("--unit={unit}"));
    a.push(format!("--on-active={secs}"));
    a.push("--description=Andalus: the screens go back to how they were".into());
    // (KWin may be busy with the change: more than one try)
    a.extend(["Restart=on-failure", "RestartSec=1", "StartLimitBurst=5", "TimeoutStartSec=40"].map(|p| format!("--property={p}")));
    a.extend(ENV.iter().filter_map(|k| env(k).filter(|v| !v.is_empty()).map(|v| format!("--setenv={k}={v}"))));
    a.extend(["--".into(), program.into(), FLAG.into(), run.into()]);
    a
}

/// Start the timer and see that it runs.
fn arm(unit: &str, run: &str, secs: u32) -> Result<()> {
    if screens::is_fake() {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // (after an update of the package while we run the link says "… (deleted)")
    let exe = exe.to_string_lossy().trim_end_matches(" (deleted)").to_string();
    if !std::path::Path::new(&exe).is_file() {
        return Err("the program was replaced; open the window again".into());
    }
    let args = timer_args(unit, run, secs, &exe, |k| std::env::var(k).ok());
    let out = Command::new("systemd-run").args(&args).stdin(Stdio::null()).output().map_err(|e| format!("systemd-run: {e}"))?;
    if !out.status.success() {
        return Err(format!("systemd-run: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    if quiet("systemctl", &["--user", "--quiet", "is-active", &format!("{unit}.timer")]) { Ok(()) } else { Err("the timer did not start".into()) }
}

fn stop(unit: &str) {
    if !screens::is_fake() {
        quiet("systemctl", &["--user", "--quiet", "stop", &format!("{unit}.timer")]);
    }
}

fn disarm(run: &str) {
    units(run).iter().for_each(|u| stop(u));
}

impl Trial {
    /// For how long the question can be asked: [`ASK`], less when the change itself took so long that
    /// the timer is near.
    pub fn ask(&self) -> u32 {
        ASK.min(u32::try_from(self.until.saturating_sub(now() + 2)).unwrap_or(0))
    }
}

/// Take the note away; only one can.
fn claim(to: &str) -> Option<Trial> {
    let t = load(NOTE)?;
    std::fs::rename(path(NOTE), path(to)).ok()?;
    Some(t)
}

/// Try a setup. On success it is in effect, the return is armed, and [`keep`] or [`go_back`] is due.
/// Starts programs and waits for them: not for the window's own thread.
pub fn begin(after: &Setup, undoes: Option<&str>) -> std::result::Result<Trial, Stop> {
    let no = |e: String| Stop::Refused(e);
    let l = screens::read().map_err(|t| no(format!("{t:?}")))?;
    if [NOTE, GOING].iter().filter_map(|n| load(n)).any(|t| now().saturating_sub(t.since) <= u64::from(ARMED) + 5) {
        return Err(no("another change of the screens is still being asked about".into()));
    }
    // (an old one that never ended must not come back instead of this one)
    forget_left_over();
    let before = l.setup();
    // it has to be readable again, else there is no way back
    if Setup::parse(&before.json()).as_ref() != Ok(&before) {
        return Err(no("the present setup could not be saved".into()));
    }
    let after = after.fit(&l);
    screens::doctor_args(&l, &after).map_err(no)?;
    if after.same(&before) {
        return Err(no("nothing to change".into()));
    }
    let mut t = Trial { run: apply::new_run_id(), since: now(), until: now() + u64::from(ARMED), key: screens::journal_key(&l), before, after, undoes: undoes.map(String::from) };
    screens::write(NOTE, &serde_json::to_string(&t).map_err(|e| no(e.to_string()))?).map_err(no)?;
    if let Err(e) = arm(&units(&t.run)[0], &t.run, ARMED) {
        disarm(&t.run);
        let _ = std::fs::remove_file(path(NOTE));
        return Err(no(e));
    }
    if let Err(e) = screens::apply(&l, &t.after) {
        return Err(match go_back() {
            Ok(()) => Stop::Back(e),
            Err(Stop::TooLate) => Stop::Back(e),
            Err(_) => Stop::Stuck(e),
        });
    }
    // (the first one stays where the second cannot be started; the question is shorter then)
    if arm(&units(&t.run)[1], &t.run, SOON).is_ok() {
        t.until = now() + u64::from(SOON);
        stop(&units(&t.run)[0]);
    }
    Ok(t)
}

/// "Keep": the timer goes away and the change goes into the History. The error is about the History.
pub fn keep(t: &Trial) -> std::result::Result<Result<()>, Stop> {
    let mine = claim("trial.kept.json").filter(|c| c.run == t.run).ok_or(Stop::TooLate)?;
    disarm(&t.run);
    let _ = std::fs::remove_file(path("trial.kept.json"));
    if let Some(r) = &mine.undoes {
        apply::record_undo(r, &t.run, 0);
        return Ok(Ok(()));
    }
    Ok(journal::add(&Entry::new(&t.run, "screens", t.key.clone(), Some(t.before.json()))).map(|()| {
        journal::touched();
        journal::note_written(&t.run, &[("screens".into(), t.key.clone())]);
    }))
}

/// Make this screen the main one, at once and without the question: every picture stays as it is, only
/// the panels move. In the History like every kept change; returns its run, for the Undo.
pub fn main_now(key: &str) -> std::result::Result<String, Stop> {
    let l = screens::read().map_err(|t| Stop::Refused(format!("{t:?}")))?;
    let mut s = l.setup();
    if !s.get(key).is_some_and(|w| w.on && w.mirrors.is_none()) {
        return Err(Stop::Refused("this screen is not in use on its own".into()));
    }
    s.set_main(key);
    let t = begin(&s, None)?;
    match keep(&t)? {
        Ok(()) => Ok(t.run),
        // (without a note there would be no Undo: then rather not)
        Err(e) => {
            let _ = screens::apply(&l, &t.before);
            Err(Stop::Back(e))
        }
    }
}

/// Take [`main_now`] back, a moment later and also without a question.
pub fn undo_now(run: &str) -> Result<()> {
    let u = apply::plan_undo(run);
    let e = u.user.first().ok_or("nothing to put back")?;
    apply::undo_user(run, e)?;
    apply::record_undo(run, &apply::new_run_id(), 0);
    journal::touched();
    Ok(())
}

/// The old setup, as far as its screens are still there; tried more than once.
fn restore(t: &Trial) -> Result<()> {
    let mut err = String::new();
    for i in 0..3 {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(600));
        }
        let l: Layout = match screens::read() {
            Ok(l) if !l.screens.is_empty() => l,
            Ok(_) => return Ok(()),
            Err(e) => {
                err = format!("{e:?}");
                continue;
            }
        };
        let to = t.before.fit(&l);
        if l.setup().same(&to) {
            return Ok(());
        }
        match screens::apply(&l, &to) {
            Ok(()) => return Ok(()),
            Err(e) => err = e,
        }
    }
    Err(err)
}

/// Back to how it was. While this runs the timer stays: should we die on the way, it does the rest.
pub fn go_back() -> std::result::Result<(), Stop> {
    let t = claim(GOING).ok_or(Stop::TooLate)?;
    restore(&t).map_err(Stop::Stuck)?;
    let _ = std::fs::remove_file(path(GOING));
    disarm(&t.run);
    Ok(())
}

/// What the timers of `run` start: go back if nobody said yes, or finish what was begun. A later
/// change is none of their business (it has timers of its own).
pub fn from_timer(run: &str) -> Result<()> {
    let mine = |t: &Trial| t.run == run;
    let Some(t) = load(NOTE).filter(mine).and_then(|_| claim(GOING)).or_else(|| load(GOING).filter(mine)) else { return Ok(()) };
    restore(&t)?;
    let _ = std::fs::remove_file(path(GOING));
    disarm(run);
    Ok(())
}

/// A change nobody answered and no timer took back (the PC was switched off meanwhile): what to go
/// back to. None while a question is still open, or when it is that way already.
pub fn left_over(l: &Layout) -> Option<Setup> {
    let t = load(NOTE).or_else(|| load(GOING))?;
    if now().saturating_sub(t.since) <= u64::from(ARMED) + 45 {
        return None;
    }
    let to = t.before.fit(l);
    let same_set = t.key.split('|').next() == Some(l.set().as_str());
    if !same_set {
        // (other screens now; the note is about those that may come back)
        return None;
    }
    if to.same(&l.setup()) || !t.after.fit(l).same(&l.setup()) {
        forget_left_over();
        return None;
    }
    Some(to)
}

pub fn forget_left_over() {
    for n in [NOTE, GOING] {
        let _ = std::fs::remove_file(path(n));
    }
}

/// Undo a kept change from the journal, without the question (the command line, a whole run): only for
/// the screens it was made with.
pub fn undo(e: &Entry) -> Result<()> {
    let to = Setup::parse(e.before.as_deref().ok_or("bad journal entry")?)?;
    let l = screens::read().map_err(|t| format!("{t:?}"))?;
    if e.key.split('|').next() != Some(l.set().as_str()) {
        return Err("these screens are not connected now".into());
    }
    let to = to.fit(&l);
    if to.same(&l.setup()) { Ok(()) } else { screens::apply(&l, &to) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timer_knows_the_session_and_nothing_else() {
        let a = timer_args("andalus-screens-back-17", "17", 28, "/usr/bin/andalus-center", |k| match k {
            "WAYLAND_DISPLAY" => Some("wayland-0".into()),
            "DISPLAY" => Some(String::new()),
            "HOME" => Some("/home/x y".into()),
            _ => None,
        });
        assert!(a.contains(&"--unit=andalus-screens-back-17".to_string()) && a.contains(&"--on-active=28".to_string()));
        assert_eq!(a.iter().filter(|x| x.starts_with("--setenv=")).collect::<Vec<_>>(), ["--setenv=WAYLAND_DISPLAY=wayland-0", "--setenv=HOME=/home/x y"]);
        assert_eq!(a[a.len() - 4..], ["--", "/usr/bin/andalus-center", "--screens-back", "17"]);
        const { assert!(ARMED > ASK + 10 && SOON > ASK + 2, "the change itself takes up to ten seconds") };
        // the question is over before a timer goes off
        let t = |until| Trial { run: String::new(), since: 0, key: String::new(), before: Setup { v: 1, screens: vec![] }, after: Setup { v: 1, screens: vec![] }, undoes: None, until };
        assert_eq!([t(now() + 19).ask(), t(now() + 9).ask() / 2, t(now()).ask()], [ASK, 3, 0]);
    }
}
