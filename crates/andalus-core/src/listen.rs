//! "Open it and show what it says": starts a program from its menu entry and reads what it writes.
//! It runs under systemd as every other program of the desktop does, so it stays open when this app
//! is closed, and its words are in the log. Only entries of the menu are started, never a line that
//! came from elsewhere.
use crate::system::output_c;
use std::path::Path;
use std::process::{Command, Stdio};

/// So many of its lines are shown.
const LINES: &str = "40";
/// What it needs to know of this session.
const ENV: [&str; 6] = ["WAYLAND_DISPLAY", "DISPLAY", "XAUTHORITY", "XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE", "LANG"];

/// A program that was started here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    unit: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    /// the last lines it wrote
    pub lines: Vec<String>,
    pub runs: bool,
    /// it ended with a fault
    pub failed: bool,
}

/// The command of a menu entry, without the places for files (`%U`).
fn command(entry: &str) -> Option<Vec<String>> {
    let main = entry.split("\n[").find(|p| p.trim_start_matches('[').starts_with("Desktop Entry]"))?;
    let line = |k: &str| main.lines().find_map(|l| l.strip_prefix(k)?.trim_start().strip_prefix('=').map(str::trim));
    if line("Terminal") == Some("true") {
        return None;
    }
    let v: Vec<String> = crate::startup::words(line("Exec")?).into_iter().filter(|w| !(w.len() == 2 && w.starts_with('%') && w != "%%")).map(|w| w.replace("%%", "%")).collect();
    (!v.is_empty()).then_some(v)
}

fn args(unit: &str, command: &[String], env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    // (ExitType: some programs only start another one and leave)
    let mut a: Vec<String> = ["--user", "--quiet", "--collect", "--slice=app.slice", "--service-type=exec", "--property=ExitType=cgroup"].map(String::from).to_vec();
    a.push(format!("--unit={unit}"));
    a.extend(ENV.iter().filter_map(|k| env(k).filter(|v| !v.is_empty()).map(|v| format!("--setenv={k}={v}"))));
    a.push("--".into());
    a.extend_from_slice(command);
    a
}

/// Start the program of this menu entry (a .desktop file).
pub fn start(entry: &Path) -> Result<Heard, String> {
    if entry.extension().is_none_or(|x| x != "desktop") {
        return Err(format!("{} is no menu entry", entry.display()));
    }
    let text = std::fs::read_to_string(entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    let command = command(&text).ok_or_else(|| format!("{} starts nothing with a window", entry.display()))?;
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let unit = format!("app-andalus-heard-{at}.service");
    let o = Command::new("systemd-run").args(args(&unit, &command, |k| std::env::var(k).ok())).stdin(Stdio::null()).output().map_err(|e| format!("systemd-run: {e}"))?;
    if o.status.success() { Ok(Heard { unit }) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

impl Heard {
    /// What it has said so far. Asks the log: not for the window's own thread.
    pub fn said(&self) -> Said {
        let state = output_c("systemctl", &["--user", "show", "-p", "ActiveState", "--value", "--", &self.unit], 5).unwrap_or_default();
        let runs = ["active", "activating"].contains(&state.trim());
        let log = |what: &[&str]| output_c("journalctl", &[&["--user", "-q", "--no-pager", "-o", "cat", "-n", LINES], what].concat(), 5).unwrap_or_default();
        // (its own words; what systemd says of it is another thing)
        let own = format!("_SYSTEMD_USER_UNIT={}", self.unit);
        let lines = log(&[&own]).lines().map(String::from).collect();
        let failed = !runs && (state.trim() == "failed" || log(&["-u", &self.unit]).contains("Failed with result"));
        Said { lines, runs, failed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_entrys_own_command() {
        let e = "[Desktop Entry]\nName=X\nExec=env A=1 \"/opt/my app/run\" --new %U --at=50%%\n\n[Desktop Action new]\nExec=other\n";
        assert_eq!(command(e).unwrap(), ["env", "A=1", "/opt/my app/run", "--new", "--at=50%"]);
        assert_eq!(command("[Desktop Entry]\nName=X\n\n[Desktop Action new]\nExec=other\n"), None);
        assert_eq!(command("[Desktop Entry]\nExec=top\nTerminal=true\n"), None, "nothing to see without a terminal");
        assert!(start(Path::new("/bin/sh")).is_err());
        let a = args("u.service", &["x".into(), "--quiet".into()], |k| (k == "DISPLAY").then(|| ":0".into()));
        let cut = a.iter().position(|x| x == "--").unwrap();
        assert_eq!(a[cut + 1..], ["x", "--quiet"]);
        assert!(a[..cut].contains(&"--setenv=DISPLAY=:0".to_string()) && a[..cut].contains(&"--unit=u.service".to_string()));
    }
}
