//! andalus-helper — the only part of Andalus Center that runs as root.
//!
//! Started by the user side through `pkexec /usr/lib/andalus/andalus-helper` (polkit action
//! `org.andalus.center.apply`, one authentication per run). Reads one JSON [`Job`] on stdin, checks
//! every op (see `andalus_core::job`) and runs them in order. It keeps going after a failed op
//! (but skips installs after a failed update, and removals after a failed update or install:
//! `andalus_core::job::Guard`) and writes JSON-line [`Event`]s on stdout.
//!
//!   andalus-helper            run the job on stdin (root only, installed copy only)
//!   andalus-helper --check    validate the job on stdin and print what would run (any user)
//!
//! When run as root the helper:
//!
//! - only accepts its installed copy in /usr/lib/andalus;
//! - only reads its data from /usr/share/andalus, which must be root-owned and not writable by
//!   group or others;
//! - clears the environment of every command it starts;
//! - never takes a shell string from anyone.
use andalus_core::job::{Event, Job, RootOp, BACKUP_DIR, HELPER_PATH};
use andalus_core::tweaks::{self, Action, Tweak, UnitState};
use andalus_core::data;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const DATA: &str = "/usr/share/andalus";
const MAX_JOB: u64 = 1 << 20;

fn emit(e: &Event) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{}", serde_json::to_string(e).unwrap_or_default());
    let _ = o.flush();
}

/// Effective uid from /proc (no libc dependency).
fn euid() -> Option<u32> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    s.lines().find_map(|l| l.strip_prefix("Uid:")).and_then(|v| v.split_whitespace().nth(1)).and_then(|v| v.parse().ok())
}

fn root_only(c: &Path) -> Result<(), String> {
    let m = std::fs::symlink_metadata(c).map_err(|e| format!("{}: {e}", c.display()))?;
    if m.uid() != 0 || m.mode() & 0o022 != 0 {
        return Err(format!("{} must be owned by root and not writable by others", c.display()));
    }
    Ok(())
}

/// root-owned and not writable by group/others: the (canonical) path, every parent up to /, and
/// for a directory everything below it (the helper reads tweaks, catalog and files from there)
fn trusted(p: &Path) -> Result<(), String> {
    let p = p.canonicalize().map_err(|e| format!("{}: {e}", p.display()))?;
    let mut cur = Some(p.as_path());
    while let Some(c) = cur {
        root_only(c)?;
        cur = c.parent();
    }
    let mut stack = vec![p.clone()];
    while let Some(d) = stack.pop() {
        if !d.is_dir() {
            continue;
        }
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))?.flatten() {
            let ep = e.path();
            root_only(&ep)?;
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(ep);
            }
        }
    }
    Ok(())
}

/// The user who asked (pkexec sets PKEXEC_UID; sudo sets SUDO_UID). Never a name from the job.
fn caller() -> Option<String> {
    let uid = std::env::var("PKEXEC_UID").or_else(|_| std::env::var("SUDO_UID")).ok()?;
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() > 2 && f[2] == uid && uid != "0").then(|| f[0].to_string())
    })
}

/// Run a command with a clean environment, streaming its output as log events.
fn run(index: usize, prog: &str, args: &[&str]) -> Result<(), String> {
    emit(&Event::Log { index, line: format!("$ {prog} {}", args.join(" ")) });
    let mut child = Command::new(prog)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/usr/sbin:/bin:/sbin")
        .env("LANG", "C.UTF-8")
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{prog}: {e}"))?;
    let err = child.stderr.take().unwrap();
    let t = std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            emit(&Event::Log { index, line: l });
        }
    });
    for l in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        emit(&Event::Log { index, line: l });
    }
    let _ = t.join();
    let st = child.wait().map_err(|e| e.to_string())?;
    if st.success() { Ok(()) } else { Err(format!("{prog} failed ({st})")) }
}

/// `run`, returning the exit code instead of failing on a non-zero one.
fn run_code(index: usize, prog: &str, args: &[&str]) -> Result<i32, String> {
    match run(index, prog, args) {
        Ok(()) => Ok(0),
        Err(e) => e.rsplit_once("exit status: ").and_then(|(_, c)| c.trim_end_matches(')').parse().ok()).ok_or(e),
    }
}

fn capture(prog: &str, args: &[&str]) -> Option<String> {
    Command::new(prog)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/usr/sbin:/bin:/sbin")
        .env("LANG", "C.UTF-8")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn pacman_free() -> Result<(), String> {
    if Path::new("/var/lib/pacman/db.lck").exists() {
        return Err("pacman is busy (another update is running, or /var/lib/pacman/db.lck is left over)".into());
    }
    Ok(())
}

fn ufw_args<'a>(verb: &'a [&'a str], ports: &'a str, proto: &'a str, from: &'a str) -> Vec<Vec<&'a str>> {
    // ufw needs a protocol for port ranges: "any" + a range = one rule per protocol
    let protos: Vec<&str> = if proto == "any" && ports.contains(':') { vec!["tcp", "udp"] } else { vec![proto] };
    protos
        .into_iter()
        .map(|p| {
            let mut a: Vec<&str> = verb.to_vec();
            a.extend(["from", from, "to", "any", "port", ports]);
            if p != "any" {
                a.extend(["proto", p]);
            }
            a
        })
        .collect()
}

/// Copy `target` to the run's backup dir (if it exists); returns whether it existed.
fn backup(run: &str, target: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(target) {
        Ok(m) if m.file_type().is_symlink() => Err(format!("{} is a symbolic link: not replacing it", target.display())),
        Ok(_) => {
            let dst = Path::new(BACKUP_DIR).join(run).join(target.strip_prefix("/").unwrap_or(target));
            if let Some(d) = dst.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                let _ = std::fs::set_permissions(Path::new(BACKUP_DIR), std::fs::Permissions::from_mode(0o700));
            }
            if !dst.exists() {
                std::fs::copy(target, &dst).map_err(|e| format!("backup of {}: {e}", target.display()))?;
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Written {
    path: String,
    existed: bool,
    mode: Option<u32>,
    hash: String,
    /// a greeter file: [`andalus_core::login::greeter_fingerprint`] of what was written (the
    /// greeter adds keys of its own when it starts; those do not count as a change)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    keys: Option<Vec<String>>,
}

fn manifest_path(run: &str) -> PathBuf {
    Path::new(BACKUP_DIR).join(run).join("manifest.jsonl")
}

fn manifest_add(run: &str, w: &Written) -> Result<(), String> {
    let p = manifest_path(run);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        let _ = std::fs::set_permissions(Path::new(BACKUP_DIR), std::fs::Permissions::from_mode(0o700));
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).map_err(|e| e.to_string())?;
    writeln!(f, "{}", serde_json::to_string(w).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn manifest(run: &str) -> Vec<Written> {
    std::fs::read_to_string(manifest_path(run)).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn write_atomic(target: &Path, bytes: &[u8], mode: u32) -> Result<(), String> {
    let dir = target.parent().ok_or("no parent directory")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!(".{}.andalus-{}", target.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", target.display())
    })
}

/// uid and gid of a system user (from /etc/passwd).
fn user_ids(name: &str) -> Result<(u32, u32), String> {
    let passwd = std::fs::read_to_string("/etc/passwd").map_err(|e| e.to_string())?;
    passwd
        .lines()
        .find_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            (f.len() > 3 && f[0] == name).then(|| Some((f[2].parse().ok()?, f[3].parse().ok()?))).flatten()
        })
        .ok_or_else(|| format!("no system user '{name}'"))
}

/// A real directory (not a symbolic link), created owned by `ids` when it is missing.
fn real_dir(p: &Path, ids: (u32, u32)) -> Result<(), String> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.file_type().is_dir() => Ok(()),
        Ok(_) => Err(format!("{} is not a plain directory: not writing into it", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(p).map_err(|e| format!("{}: {e}", p.display()))?;
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
            std::os::unix::fs::chown(p, Some(ids.0), Some(ids.1)).map_err(|e| format!("{}: {e}", p.display()))
        }
        Err(e) => Err(e.to_string()),
    }
}

/// The greeter user owning a login-screen file (its home is under /var/lib/<user>).
fn greeter_of(path: &str) -> Option<&'static str> {
    use andalus_core::login::Manager;
    [Manager::Sddm, Manager::PlasmaLogin].into_iter().find(|m| path.starts_with(&format!("{}/", m.home()))).map(|m| m.user())
}

/// Execute one validated op. `Ok(true)` = done, `Ok(false)` = nothing to do (skipped).
fn exec(i: usize, op: &RootOp, run_id: &str, tw: &[Tweak], dry: bool) -> Result<bool, String> {
    if dry {
        emit(&Event::Log { index: i, line: format!("would: {}", op.describe()) });
        return Ok(true);
    }
    match op {
        RootOp::Snapshot { description } => {
            if !Path::new("/etc/snapper/configs/root").exists() || capture("snapper", &["--version"]).is_none() {
                emit(&Event::Log { index: i, line: "snapper is not set up for / : no snapshot".into() });
                return Ok(false);
            }
            run(i, "snapper", &["-c", "root", "create", "-t", "single", "-c", "number", "--print-number", "-d", description])?;
        }
        RootOp::Upgrade => {
            pacman_free()?;
            run(i, "pacman", &["-Syu", "--noconfirm"])?;
        }
        RootOp::Install { packages } => {
            pacman_free()?;
            let mut a = vec!["-S", "--needed", "--noconfirm", "--"];
            a.extend(packages.iter().map(String::as_str));
            run(i, "pacman", &a)?;
        }
        RootOp::Remove { packages } => {
            pacman_free()?;
            let present: Vec<&str> = packages.iter().map(String::as_str).filter(|p| capture("pacman", &["-Qq", p]).is_some_and(|o| !o.is_empty())).collect();
            if present.is_empty() {
                return Ok(false);
            }
            // -s also takes dependencies nothing else needs: look at the whole set first
            let mut q = vec!["-Rs", "--print", "--print-format", "%n", "--"];
            q.extend(present.iter().copied());
            let set = capture("pacman", &q).unwrap_or_default();
            if let Some(p) = set.split_whitespace().find(|p| andalus_core::job::protected(p)) {
                return Err(format!("removing these would also remove the protected package '{p}': refused"));
            }
            let mut a = vec!["-Rns", "--noconfirm", "--"];
            a.extend(present);
            run(i, "pacman", &a)?;
        }
        RootOp::Flatpak { apps } => {
            run(i, "flatpak", &["remote-add", "--system", "--if-not-exists", "flathub", "https://dl.flathub.org/repo/flathub.flatpakrepo"])?;
            let mut a = vec!["install", "--system", "-y", "--noninteractive", "flathub"];
            a.extend(apps.iter().map(String::as_str));
            run(i, "flatpak", &a)?;
        }
        RootOp::Drivers => {
            pacman_free()?;
            run(i, "chwd", &["--autoconfigure"])?;
        }
        RootOp::Service { unit, state } => {
            let before = capture("systemctl", &["is-enabled", unit]).unwrap_or_default();
            emit(&Event::Before { index: i, kind: "service".into(), key: unit.clone(), value: Some(before.clone()) });
            let verb = match state {
                UnitState::Enabled if matches!(before.as_str(), "enabled" | "static" | "alias") => return Ok(false),
                UnitState::Enabled => {
                    if before.starts_with("masked") {
                        run(i, "systemctl", &["unmask", unit])?;
                    }
                    "enable"
                }
                UnitState::Disabled if matches!(before.as_str(), "disabled" | "" | "not-found") => return Ok(false),
                UnitState::Disabled => "disable",
                UnitState::Masked if before.starts_with("masked") => return Ok(false),
                UnitState::Masked => "mask",
            };
            run(i, "systemctl", &[verb, "--now", unit])?;
        }
        RootOp::TweakFile { tweak, index } => {
            let t = tw.iter().find(|t| &t.id == tweak).ok_or("unknown tweak")?;
            let Some(Action::File { path, source, mode }) = t.actions.get(*index) else { return Err("not a file action".into()) };
            let root = data::files_root().canonicalize().map_err(|e| e.to_string())?;
            let src = root.join(source).canonicalize().map_err(|e| format!("{source}: {e}"))?;
            if !src.starts_with(&root) {
                return Err(format!("{source} leaves the data directory"));
            }
            let bytes = std::fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
            let target = PathBuf::from(path);
            if std::fs::read(&target).is_ok_and(|b| b == bytes) {
                return Ok(false);
            }
            let existed = backup(run_id, &target)?;
            emit(&Event::Before { index: i, kind: "file".into(), key: path.clone(), value: existed.then(|| run_id.to_string()) });
            let old_mode = std::fs::metadata(&target).map(|m| m.mode() & 0o7777).ok();
            let m = mode.as_deref().map(|m| u32::from_str_radix(m, 8).unwrap_or(0o644)).unwrap_or(0o644);
            write_atomic(&target, &bytes, m)?;
            manifest_add(run_id, &Written { path: path.clone(), existed, mode: old_mode, hash: andalus_core::tweaks::task_hash(&bytes), keys: None })?;
            emit(&Event::Log { index: i, line: format!("wrote {path}") });
        }
        RootOp::RestoreFile { run: r, path, .. } => {
            // only files this helper wrote in that run (its manifest), never anything else
            let w = manifest(r).into_iter().rev().find(|w| &w.path == path).ok_or_else(|| format!("run {r} did not write {path}: refused"))?;
            let target = PathBuf::from(path);
            let now = std::fs::read(&target).ok();
            let same_keys = || {
                let text = String::from_utf8_lossy(now.as_deref().unwrap_or_default()).to_string();
                w.keys.as_deref().is_some_and(|k| andalus_core::login::greeter_unchanged(path, &text, k))
            };
            if now.as_deref().map(andalus_core::tweaks::task_hash).as_deref() != Some(w.hash.as_str()) && now.is_some() && !same_keys() {
                return Err(format!("{path} was changed since run {r}: not touching it"));
            }
            if w.existed {
                let src = Path::new(BACKUP_DIR).join(r).join(path.trim_start_matches('/'));
                let bytes = std::fs::read(&src).map_err(|e| format!("no saved copy {}: {e}", src.display()))?;
                write_atomic(&target, &bytes, w.mode.unwrap_or(0o644))?;
                // the greeter's own files go back to the greeter user
                if let Some(u) = greeter_of(path) {
                    let ids = user_ids(u)?;
                    std::os::unix::fs::chown(&target, Some(ids.0), Some(ids.1)).map_err(|e| format!("{path}: {e}"))?;
                }
            } else if now.is_some() {
                std::fs::remove_file(&target).map_err(|e| e.to_string())?;
            } else {
                return Ok(false);
            }
        }
        RootOp::PowerProfile { profile } => {
            // the saved choice, not a temporary hold (GameMode): see andalus_core::tweaks::PPD_STATE
            let saved = std::fs::read_to_string(andalus_core::tweaks::PPD_STATE).ok().and_then(|t| andalus_core::tweaks::saved_power_profile(&t));
            let before = saved.or_else(|| capture("powerprofilesctl", &["get"])).unwrap_or_default();
            if before == *profile {
                return Ok(false);
            }
            // the plan leaves it out where the hardware lacks it (a VM: balanced + power-saver only)
            let offered = andalus_core::tweaks::power_profiles(&capture("powerprofilesctl", &["list"]).unwrap_or_default());
            if !offered.is_empty() && !offered.contains(profile) {
                emit(&Event::Log { index: i, line: format!("power profile '{profile}' is not available on this hardware ({}): left as {before}", offered.join(", ")) });
                return Ok(false);
            }
            emit(&Event::Before { index: i, kind: "power_profile".into(), key: "power_profile".into(), value: Some(before) });
            run(i, "powerprofilesctl", &["set", profile])?;
        }
        RootOp::UfwAllow { ports, proto, from, comment } => {
            for mut a in ufw_args(&["allow"], ports, proto, from) {
                if !comment.is_empty() {
                    a.extend(["comment", comment]);
                }
                run(i, "ufw", &a)?;
            }
        }
        RootOp::UfwEnable => {
            if std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|t| t.lines().any(|l| l.trim() == "ENABLED=yes")) {
                return Ok(false);
            }
            // for undo: the firewall was off before this run
            emit(&Event::Before { index: i, kind: "ufw_state".into(), key: "ufw".into(), value: Some("disabled".into()) });
            run(i, "ufw", &["--force", "enable"])?;
        }
        RootOp::UfwDisable => {
            if !std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|t| t.lines().any(|l| l.trim() == "ENABLED=yes")) {
                return Ok(false);
            }
            run(i, "ufw", &["disable"])?;
        }
        RootOp::UfwDelete { ports, proto, from } => {
            for a in ufw_args(&["delete", "allow"], ports, proto, from) {
                run(i, "ufw", &a)?;
            }
        }
        RootOp::LoginScreen { theme, sync, reset, keys } => {
            use andalus_core::login;
            let mgr = login::manager_in(Path::new("/")).ok_or("the login screen is not SDDM or Plasma Login Manager: nothing to change")?;
            // validated already; filtered again so nothing else can reach the greeter's files
            let keys: Vec<login::LoginKey> = keys.iter().filter(|k| login::valid_key(k)).cloned().collect();
            let (changes, notes) = login::login_changes(Path::new("/"), mgr, theme, *sync, *reset, &keys)?;
            for n in notes {
                emit(&Event::Log { index: i, line: n });
            }
            let ids = user_ids(mgr.user())?;
            let mut changed = false;
            for c in changes {
                let target = PathBuf::from(&c.path);
                let now = std::fs::read(&target).ok();
                if now.as_deref() == c.content.as_deref().map(str::as_bytes) {
                    continue;
                }
                if c.owner.is_some() {
                    // the greeter's home and its ~/.config: plain directories, never links
                    real_dir(Path::new(mgr.home()), ids).map_err(|e| format!("{e} (is {} set up?)", mgr.name()))?;
                    real_dir(&Path::new(mgr.home()).join(".config"), ids)?;
                }
                let existed = backup(run_id, &target)?;
                emit(&Event::Before { index: i, kind: "file".into(), key: c.path.clone(), value: existed.then(|| run_id.to_string()) });
                let old_mode = std::fs::metadata(&target).map(|m| m.mode() & 0o7777).ok();
                let hash = andalus_core::tweaks::task_hash(c.content.as_deref().unwrap_or("").as_bytes());
                match &c.content {
                    Some(t) => {
                        write_atomic(&target, t.as_bytes(), 0o644)?;
                        if c.owner.is_some() {
                            std::os::unix::fs::chown(&target, Some(ids.0), Some(ids.1)).map_err(|e| format!("{}: {e}", c.path))?;
                        }
                        emit(&Event::Log { index: i, line: format!("wrote {}", c.path) });
                    }
                    None => {
                        std::fs::remove_file(&target).map_err(|e| format!("{}: {e}", c.path))?;
                        emit(&Event::Log { index: i, line: format!("removed {}", c.path) });
                    }
                }
                let keys = andalus_core::login::greeter_fingerprint(&c.path, c.content.as_deref().unwrap_or(""));
                manifest_add(run_id, &Written { path: c.path.clone(), existed, mode: old_mode, hash, keys })?;
                changed = true;
            }
            if !changed {
                return Ok(false);
            }
            emit(&Event::Log { index: i, line: format!("{}: shown at the next login screen", mgr.name()) });
        }
        RootOp::PlymouthTheme { theme } => {
            use andalus_core::login;
            let root = Path::new("/");
            login::plymouth_in_use(root)?;
            if !login::plymouth_theme_installed(root, theme) {
                return Err(format!("the boot splash theme '{theme}' is not installed in /usr/share/plymouth/themes"));
            }
            let before = login::plymouth_current(root).unwrap_or_default();
            if before == *theme {
                return Ok(false);
            }
            emit(&Event::Before { index: i, kind: "plymouth".into(), key: "theme".into(), value: Some(before) });
            // Plymouth's own tool: plymouthd.conf, then the distribution's initramfs generator
            run(i, "plymouth-set-default-theme", &[theme, "--rebuild-initrd"])?;
        }
        RootOp::Troubleshoot { tool, action } => {
            // validated against the root-owned manifest; the script is in the trusted data dir
            let script = Path::new(DATA).join("troubleshoot").join(format!("{tool}.sh"));
            if !script.is_file() {
                return Err(format!("{} is missing", script.display()));
            }
            let s = script.to_string_lossy().to_string();
            // exit 3: nothing to do here
            match run_code(i, "/usr/bin/bash", &[&s, action])? {
                0 => {}
                3 => return Ok(false),
                c => return Err(format!("{tool} {action} failed (exit {c})")),
            }
        }
        RootOp::EacRemove => {
            use andalus_core::eac;
            pacman_free()?;
            // the firmware entry is the person's to delete (efibootmgr, shown in the Center):
            // with it still there, GRUB would list it again and the firmware would start nothing
            if capture("efibootmgr", &[]).is_some_and(|o| o.lines().any(|l| l.starts_with("Boot") && l.contains(eac::EAC_LABEL))) {
                return Err(format!("the \"{}\" firmware boot entry still exists: delete it first (efibootmgr -b <number> -B)", eac::EAC_LABEL));
            }
            let mounts = std::fs::read_to_string("/proc/self/mounts").map_err(|e| e.to_string())?;
            let installed: Vec<String> = capture("pacman", &["-Qq"]).unwrap_or_default().lines().map(str::to_string).collect();
            let machine_id = std::fs::read_to_string("/etc/machine-id").unwrap_or_default();
            let plan = eac::removal(Path::new("/"), &mounts, &installed, &machine_id);
            if plan.is_empty() {
                return Ok(false);
            }
            if !plan.packages.is_empty() {
                // -s also takes dependencies nothing else needs: nothing protected may be among them
                let mut q = vec!["-Rs", "--print", "--print-format", "%n", "--"];
                q.extend(plan.packages.iter().map(String::as_str));
                let set = capture("pacman", &q).unwrap_or_default();
                if let Some(p) = set.split_whitespace().find(|p| !eac::eac_package(p) && andalus_core::job::protected(p)) {
                    return Err(format!("removing these would also remove the protected package '{p}': refused"));
                }
                let mut a = vec!["-Rns", "--noconfirm", "--"];
                a.extend(plan.packages.iter().map(String::as_str));
                run(i, "pacman", &a)?;
            }
            let esp = eac::esp_mount(&mounts).unwrap_or_default();
            for p in &plan.paths {
                if !eac::removable(p, &esp) {
                    return Err(format!("{p}: not an Easy Anti-Cheat file: refused"));
                }
                let target = Path::new(p);
                match std::fs::symlink_metadata(target) {
                    Ok(m) if m.file_type().is_symlink() => return Err(format!("{p} is a symbolic link: not touching it")),
                    Ok(m) if m.is_dir() => std::fs::remove_dir_all(target).map_err(|e| format!("{p}: {e}"))?,
                    Ok(_) => std::fs::remove_file(target).map_err(|e| format!("{p}: {e}"))?,
                    // gone with the packages
                    Err(_) => continue,
                }
                emit(&Event::Log { index: i, line: format!("removed {p}") });
            }
            if plan.grub_menu {
                run(i, "grub-mkconfig", &["-o", "/boot/grub/grub.cfg"])?;
            }
        }
        RootOp::EacStatus => {
            let prog = Path::new("/usr/bin/eac-status");
            root_only(prog).map_err(|e| format!("eac-status (cachyos-settings): {e}"))?;
            // read-only; exit 1 only means it found problems, which its lines say
            let c = run_code(i, "/usr/bin/eac-status", &[])?;
            emit(&Event::Log { index: i, line: format!("exit {c}") });
        }
        RootOp::GroupAdd { group } => {
            let user = caller().ok_or("cannot tell which user asked (run through pkexec)")?;
            let line = capture("getent", &["group", group]).unwrap_or_default();
            if line.is_empty() {
                return Err(format!("group '{group}' does not exist (is its package installed?)"));
            }
            if line.rsplit(':').next().is_some_and(|m| m.split(',').any(|u| u == user)) {
                return Ok(false);
            }
            run(i, "gpasswd", &["-a", &user, group])?;
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check_only = args.iter().any(|a| a == "--check");
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{}", include_str!("main.rs").lines().take_while(|l| l.starts_with("//!")).map(|l| l.trim_start_matches("//!").trim_start_matches(' ')).collect::<Vec<_>>().join("\n"));
        return ExitCode::SUCCESS;
    }
    let root = euid() == Some(0);
    if root {
        // installed copy only, data only from the root-owned package directory
        let me = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
        if me.as_deref() != Some(Path::new(HELPER_PATH)) {
            eprintln!("andalus-helper: as root only {HELPER_PATH} may run (this is {:?})", me);
            return ExitCode::from(2);
        }
        for p in [Path::new(HELPER_PATH), Path::new(DATA)] {
            if let Err(e) = trusted(p) {
                eprintln!("andalus-helper: {e}");
                return ExitCode::from(2);
            }
        }
        data::force_dir(PathBuf::from(DATA));
    } else if !check_only {
        eprintln!("andalus-helper: needs root (it is started by `andalus apply` through pkexec); use --check to validate a job");
        return ExitCode::from(2);
    }
    let mut buf = String::new();
    if let Err(e) = std::io::stdin().take(MAX_JOB).read_to_string(&mut buf) {
        eprintln!("andalus-helper: reading the job: {e}");
        return ExitCode::from(2);
    }
    let job: Job = match serde_json::from_str(&buf) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("andalus-helper: not a valid job: {e}");
            return ExitCode::from(2);
        }
    };
    // tweaks + the setup actions of catalog apps, from the (root-owned) data directory
    let tw = match tweaks::load().and_then(|t| andalus_core::catalog::Catalog::load().map(|c| tweaks::with_apps(t, &c))) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("andalus-helper: tweaks: {e}");
            return ExitCode::from(2);
        }
    };
    if let Err(e) = job.validate(&tw) {
        eprintln!("andalus-helper: refused: {e}");
        return ExitCode::from(3);
    }
    // one helper at a time (backups, manifests and the journal stay in order)
    let _lock = if root {
        match std::fs::OpenOptions::new().create(true).truncate(false).write(true).open("/run/andalus-helper.lock") {
            Ok(f) => match f.try_lock() {
                Ok(()) => Some(f),
                Err(_) => {
                    eprintln!("andalus-helper: another Andalus run is in progress");
                    return ExitCode::from(4);
                }
            },
            Err(e) => {
                eprintln!("andalus-helper: /run/andalus-helper.lock: {e}");
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };
    let total = job.ops.len();
    let (mut ok, mut failed, mut skipped) = (0, 0, 0);
    // installing on top of a failed full upgrade would be a partial upgrade; removing after a
    // failed installation could leave the PC without the app that replaces the removed one
    let mut guard = andalus_core::job::Guard::default();
    for (i, op) in job.ops.iter().enumerate() {
        emit(&Event::Start { index: i, total, what: op.describe() });
        let r = match guard.skip(op) {
            Some(why) => Err(why.to_string()),
            None => exec(i, op, &job.run, &tw, check_only),
        };
        guard.done(op, r.is_ok());
        match r {
            Ok(true) => {
                ok += 1;
                emit(&Event::Done { index: i, ok: true, skipped: false, error: None });
            }
            Ok(false) => {
                skipped += 1;
                emit(&Event::Done { index: i, ok: true, skipped: true, error: None });
            }
            Err(e) => {
                failed += 1;
                emit(&Event::Done { index: i, ok: false, skipped: false, error: Some(e) });
            }
        }
    }
    emit(&Event::Finished { ok, failed, skipped });
    if failed == 0 { ExitCode::SUCCESS } else { ExitCode::from(1) }
}
