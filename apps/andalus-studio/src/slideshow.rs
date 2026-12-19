//! Slideshow = a systemd user timer that runs `andalus-studio wall random --slideshow` every
//! 20 minutes; it picks from the filter/folder last used in the picker.
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const UNIT: &str = "andalus-slideshow";

fn unit_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("systemd/user")
}

fn systemctl(args: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn write_units() -> bool {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("andalus-studio"));
    let dir = unit_dir();
    let svc = format!(
        "[Unit]\nDescription=Andalus Studio slideshow: next wallpaper\n\n[Service]\nType=oneshot\nExecStart={} wall random --slideshow\n",
        exe.display()
    );
    let tmr = "[Unit]\nDescription=Andalus Studio slideshow timer\n\n[Timer]\nOnActiveSec=20min\nOnUnitActiveSec=20min\n\n[Install]\nWantedBy=timers.target\n";
    fs::create_dir_all(&dir).is_ok()
        && fs::write(dir.join(format!("{UNIT}.service")), svc).is_ok()
        && fs::write(dir.join(format!("{UNIT}.timer")), tmr).is_ok()
        && systemctl(&["daemon-reload"])
}

pub fn is_active() -> bool {
    systemctl(&["is-active", "--quiet", &format!("{UNIT}.timer")])
}

pub fn set(on: bool) -> bool {
    if on {
        write_units() && systemctl(&["enable", "--now", &format!("{UNIT}.timer")])
    } else {
        systemctl(&["disable", "--now", &format!("{UNIT}.timer")])
    }
}
