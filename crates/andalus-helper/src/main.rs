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
use andalus_core::{data, hosts, journal};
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

/// This run's own journal, on disk before each change ([`andalus_core::journal`]): the window may
/// die while we work, and what we change must stay undoable.
static JOURNAL: std::sync::OnceLock<journal::RootJournal> = std::sync::OnceLock::new();
/// (kind, key) the op now running has changed
static CHANGED: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(vec![]);

/// Note the state before a change: here first, then to the window. An error means: do not change it.
fn before(run_id: &str, index: usize, kind: &str, key: &str, value: Option<String>, active: Option<bool>) -> Result<(), String> {
    if let Some(j) = JOURNAL.get() {
        j.add(&journal::Entry { active, ..journal::Entry::new(run_id, kind, key, value.clone()) })
            .map_err(|e| format!("not changed, because its state could not be saved for undo: {e}"))?;
    }
    if let Ok(mut c) = CHANGED.lock() {
        c.push((kind.into(), key.into()));
    }
    emit(&Event::Before { index, kind: kind.into(), key: key.into(), value, active });
    Ok(())
}

/// The hash of a file from before the run, for [`journal::standing`] (its copy is for root only).
fn note_old_file(run_id: &str, path: &str) {
    if let (Some(j), Ok(b)) = (JOURNAL.get(), std::fs::read(path)) {
        let _ = j.written(&journal::Written { run: run_id.into(), kind: journal::FILE_BEFORE.into(), key: path.into(), now: Some(tweaks::task_hash(&b)) });
    }
}

/// After an op: what it left behind, for undo to compare with.
fn note_written(run_id: &str) {
    let changed = CHANGED.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default();
    let Some(j) = JOURNAL.get() else { return };
    for (kind, key) in changed {
        // the greeter adds keys of its own to its files; RestoreFile knows how to compare those
        if kind == "file" && greeter_of(&key).is_some() {
            continue;
        }
        if let Some(now) = journal::live_with(&kind, &key, &|p, a| capture(p, a)) {
            let _ = j.written(&journal::Written { run: run_id.into(), kind, key, now });
        }
    }
}

/// Folders and files we and our children create must not depend on the caller's umask (pkexec hands
/// it on): 000 would make them writable by everyone.
fn plain_umask() {
    unsafe extern "C" {
        safe fn umask(mask: u32) -> u32;
    }
    umask(0o022);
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

/// The id of the user who asked (pkexec sets PKEXEC_UID; sudo sets SUDO_UID).
fn caller_uid() -> Option<u32> {
    std::env::var("PKEXEC_UID").or_else(|_| std::env::var("SUDO_UID")).ok()?.parse().ok()
}

/// The user who asked. Never a name from the job.
fn caller() -> Option<String> {
    let uid = caller_uid()?.to_string();
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?;
    passwd.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() > 2 && f[2] == uid && uid != "0").then(|| f[0].to_string())
    })
}

/// Run a command with a clean environment, streaming its output as log events.
fn run(index: usize, prog: &str, args: &[&str]) -> Result<(), String> {
    run_lines(index, prog, args).map(|_| ())
}

/// Where programs are looked for: the system's own folders only.
#[cfg(not(test))]
fn search_path() -> String {
    "/usr/bin:/usr/sbin:/bin:/sbin".into()
}

/// In a test only the stand-ins of that test: never the pacman of the PC it runs on.
#[cfg(test)]
fn search_path() -> String {
    tests::BIN.with_borrow(|b| b.clone())
}

/// [`run`], giving back what it printed.
fn run_lines(index: usize, prog: &str, args: &[&str]) -> Result<Vec<String>, String> {
    emit(&Event::Log { index, line: format!("$ {prog} {}", args.join(" ")) });
    let mut child = Command::new(prog)
        .args(args)
        .env_clear()
        .env("PATH", search_path())
        .env("LANG", "C.UTF-8")
        .env("TERM", "dumb")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{prog}: {e}"))?;
    let err = child.stderr.take().unwrap();
    // (its own words for what went wrong are the reason; the rest is in the log)
    let t = std::thread::spawn(move || {
        let mut said = vec![];
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            if l.starts_with("error: ") && said.len() < 12 {
                said.push(l.clone());
            }
            emit(&Event::Log { index, line: l });
        }
        said
    });
    let mut out = vec![];
    for l in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        emit(&Event::Log { index, line: l.clone() });
        out.push(l);
    }
    let mut said = t.join().unwrap_or_default();
    let st = child.wait().map_err(|e| e.to_string())?;
    if st.success() {
        return Ok(out);
    }
    said.push(format!("{prog} failed ({st})"));
    Err(said.join("\n"))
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
        .env("PATH", search_path())
        .env("LANG", "C.UTF-8")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Free bytes on the file system of `path`.
fn free(path: &str) -> Option<u64> {
    capture("df", &["-B1", "--output=avail", path]).and_then(|t| andalus_core::guard::parse_df(&t))
}

/// Installing from lists that are newer than what is installed would be a partial upgrade, which Arch
/// does not support. (After a full update, and with lists as old as the system, nothing is newer.)
fn in_step() -> Result<(), String> {
    // (it ends with 1 when nothing is newer: what it prints is the answer)
    let o = Command::new("pacman").arg("-Qu").env_clear().env("PATH", search_path()).env("LANG", "C.UTF-8").stdin(Stdio::null()).stderr(Stdio::null()).output().map_err(|e| format!("pacman: {e}"))?;
    if !matches!(o.status.code(), Some(0 | 1)) {
        return Err("not started: pacman does not say whether this system is up to date with its lists".into());
    }
    match andalus_core::instep::behind_in(&String::from_utf8_lossy(&o.stdout)) {
        0 => Ok(()),
        n => Err(format!("not started: {} ({n} packages wait for an update). Update the system first", andalus_core::instep::BEHIND)),
    }
}

/// A change that must not be cut off half-way: is this a good moment for it?
fn good_moment() -> Result<(), String> {
    andalus_core::guard::long_change(Path::new("/"), &free).map_err(|e| format!("not started: {e}"))
}

/// Keeps the PC awake while this lives: no sleep, no lid, no shutdown by accident. It ends with
/// us, however we end (its standard input closes).
struct Awake(Option<std::process::Child>);

impl Awake {
    fn hold() -> Awake {
        Awake(
            Command::new("systemd-inhibit")
                .args(["--what=shutdown:sleep:idle:handle-lid-switch", "--who=Andalus Center", "--why=Installing updates: switching off now could leave the PC unable to start", "--mode=block", "cat"])
                .env_clear()
                .env("PATH", "/usr/bin:/usr/sbin:/bin:/sbin")
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok(),
        )
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 {
            drop(c.stdin.take());
            let _ = c.wait();
        }
    }
}

/// After the drivers: NVIDIA's own module must be there for every installed kernel, else the PC
/// may start to a black screen.
fn check_modules(i: usize) -> Result<(), String> {
    if !tweaks::chwd_installed().unwrap_or_default().iter().any(|p| p.starts_with("nvidia")) {
        return Ok(());
    }
    let missing: Vec<String> = andalus_core::guard::kernels(Path::new("/")).into_iter().filter(|k| capture("modinfo", &["-k", k, "-F", "filename", "nvidia"]).is_none_or(|o| o.is_empty())).collect();
    if missing.is_empty() {
        emit(&Event::Log { index: i, line: "the NVIDIA driver is there for every installed kernel".into() });
        return Ok(());
    }
    // a spare kernel without the driver is no reason to undo it: the one in use is what counts
    let all = andalus_core::guard::kernels(Path::new("/"));
    let running = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().to_string();
    if missing.len() < all.len() && all.contains(&running) && !missing.contains(&running) {
        emit(&Event::Log { index: i, line: format!("WARNING: do not start the kernel {} with this driver: it has no NVIDIA module there. The kernel in use now has it", missing.join(", ")) });
        return Ok(());
    }
    Err(format!("DO NOT RESTART YET: the NVIDIA driver is missing for kernel {}. Run the drivers step again; if that does not help, go back to the snapshot from before this change", missing.join(", ")))
}

/// The package that brings the login screen in use here, whatever its name.
fn login_screen_package() -> Option<String> {
    let unit = std::fs::canonicalize("/etc/systemd/system/display-manager.service").ok()?;
    capture("pacman", &["-Qqo", &unit.to_string_lossy()]).filter(|p| !p.is_empty())
}

/// All that removing these would take (`-s` also takes what nothing else needs), or why it may not be.
fn removal_set(packages: &[&str], named: Option<&[&str]>) -> Result<Vec<String>, String> {
    let mut a = vec!["-Rs", "--print", "--print-format", "%n", "--"];
    a.extend(packages);
    let o = Command::new("pacman").args(&a).env_clear().env("PATH", search_path()).env("LANG", "C.UTF-8").stdin(Stdio::null()).output().map_err(|e| format!("pacman: {e}"))?;
    let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    // (which of the two pacman tells the reason on depends on the message)
    let why = format!("{err}\n{out}");
    andalus_core::job::removal_ok(if o.status.success() { Ok(&out) } else { Err(&why) }, named, login_screen_package().as_deref())
}

fn pacman_free() -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }
    // (said, never removed here: that is a repair of its own, with a question)
    use andalus_core::lock::{self, Lock};
    match lock::lock() {
        Lock::None => Ok(()),
        Lock::AtWork => Err(lock::AT_WORK.into()),
        Lock::LeftOver => Err(lock::LEFT_OVER.into()),
    }
}

fn ufw_args<'a>(verb: &'a [&'a str], ports: &'a str, proto: &'a str, from: &'a str) -> Vec<(&'a str, Vec<&'a str>)> {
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
            (p, a)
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
                // whole or not at all: half a copy would later be taken for the original
                let part = dst.with_file_name(format!(".{}.part", dst.file_name().unwrap_or_default().to_string_lossy()));
                let copy = || -> std::io::Result<()> {
                    std::fs::copy(target, &part)?;
                    std::fs::File::open(&part)?.sync_all()?;
                    std::fs::rename(&part, &dst)
                };
                copy().map_err(|e| format!("backup of {}: {e}", target.display()))?;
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
    let line = format!("{}\n", serde_json::to_string(w).map_err(|e| e.to_string())?);
    f.write_all(line.as_bytes()).and_then(|()| f.sync_data()).map_err(|e| format!("{}: {e}", p.display()))
}

fn manifest(run: &str) -> Vec<Written> {
    std::fs::read_to_string(manifest_path(run)).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Whole or not at all. `owner`: whose file it becomes (the greeter's). In a folder of theirs
/// nothing may be followed that was put there: the new file is opened only if nothing has its name,
/// and mode and owner are set on the open file, not on a name.
fn write_atomic(target: &Path, bytes: &[u8], mode: u32, owner: Option<(u32, u32)>) -> Result<(), String> {
    let dir = target.parent().ok_or("no parent directory")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!(".{}.andalus-{}", target.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let put = || -> std::io::Result<()> {
        let _ = std::fs::remove_file(&tmp);
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        if let Some((u, g)) = owner {
            std::os::unix::fs::fchown(&f, Some(u), Some(g))?;
        }
        f.set_permissions(std::fs::Permissions::from_mode(mode))?;
        f.sync_all()?;
        std::fs::rename(&tmp, target)
    };
    put().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", target.display())
    })
}

/// Two fixed words into the `hosts:` line of `file`, or out of it again ([`hosts`]). What the file
/// is not known to say is left alone; nothing of the job gets here.
fn printer_names(i: usize, run_id: &str, file: &Path, module: &Path, back: bool) -> Result<bool, String> {
    let m = std::fs::symlink_metadata(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if !m.is_file() || m.len() > MAX_JOB {
        return Err(format!("{} is not a plain file: left as it is", file.display()));
    }
    let old = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let new = if back { hosts::take_out(&old) } else { hosts::insert(&old) };
    let Some(new) = new else {
        return match (back, hosts::of(&old)) {
            // the person's own words since: theirs
            (true, _) | (_, hosts::Names::Ours | hosts::Names::Asked) => Ok(false),
            _ => Err(format!("{} has a hosts line of its own making: left as it is", file.display())),
        };
    };
    if !back {
        if !module.exists() {
            return Err("nss-mdns is not installed, so names in the network cannot be looked up".into());
        }
        before(run_id, i, hosts::KIND, &file.to_string_lossy(), None, None)?;
    }
    write_atomic(file, new.as_bytes(), m.mode() & 0o7777, Some((m.uid(), m.gid())))?;
    Ok(true)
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

/// A unit's state, asked with a clean environment.
fn unit_now(unit: &str) -> Result<tweaks::UnitNow, String> {
    capture("systemctl", &["show", "--property=UnitFileState,ActiveState", "--", unit])
        .filter(|t| t.contains("ActiveState="))
        .map(|t| tweaks::UnitNow::parse(&t))
        .ok_or_else(|| "systemctl does not answer".into())
}

/// Starting a unit stops those its `Conflicts=` names (power-profiles-daemon: TLP, tuned,
/// auto-cpufreq). One of them in use here is the person's choice: then nothing is started.
fn in_the_way(unit: &str) -> Option<String> {
    let names = capture("systemctl", &["show", "--property=Conflicts", "--value", "--", unit])?;
    names.split_whitespace().filter(|u| u.ends_with(".service") && *u != unit).find(|u| unit_now(u).is_ok_and(|n| n.running() || n.enabled.starts_with("enabled"))).map(str::to_string)
}

/// Some programs (keyd) end with an error code when they are told to stop: that is no failure to
/// warn the person about.
fn stopped_is_not_failed(i: usize, unit: &str) {
    if unit_now(unit).is_ok_and(|n| n.active == "failed") {
        let _ = run(i, "systemctl", &["reset-failed", unit]);
    }
}

fn refuse_conflict(unit: &str) -> Result<(), String> {
    match in_the_way(unit) {
        Some(o) => Err(format!("{unit} was left alone: starting it would stop {o}, which is in use here")),
        None => Ok(()),
    }
}

const KEYD_CONF: &str = "/etc/keyd/default.conf";

/// A keyd that runs already does not notice a new file.
fn reload_keyd(i: usize) -> Result<(), String> {
    if unit_now("keyd.service").is_ok_and(|n| n.running()) { run(i, "keyd", &["reload"]) } else { Ok(()) }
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
            good_moment()?;
            run(i, "pacman", &["-Syu", "--noconfirm"])?;
        }
        RootOp::Install { packages } => {
            pacman_free()?;
            in_step()?;
            good_moment()?;
            let mut a = vec!["-S", "--needed", "--noconfirm", "--"];
            a.extend(packages.iter().map(String::as_str));
            run(i, "pacman", &a)?;
        }
        RootOp::Remove { packages } | RootOp::RemoveNamed { packages, .. } => {
            pacman_free()?;
            let named: Option<Vec<&str>> = match op {
                RootOp::RemoveNamed { along, .. } => Some(packages.iter().chain(along).map(String::as_str).collect()),
                _ => None,
            };
            let present: Vec<&str> = packages.iter().map(String::as_str).filter(|p| capture("pacman", &["-Qq", p]).is_some_and(|o| !o.is_empty())).collect();
            if present.is_empty() {
                return Ok(false);
            }
            // -s also takes dependencies nothing else needs: look at the whole set first
            removal_set(&present, named.as_deref())?;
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
        RootOp::FlatpakRemove { apps } => {
            // (never `--delete-data`: what an app kept is the person's)
            let here = capture("flatpak", &["list", "--system", "--app", "--columns=application"]).ok_or("flatpak does not say what is installed")?;
            let here: Vec<&str> = here.lines().map(str::trim).collect();
            let present: Vec<&str> = apps.iter().map(String::as_str).filter(|a| here.contains(a)).collect();
            if present.is_empty() {
                emit(&Event::Log { index: i, line: "not installed for the whole PC: nothing to remove".into() });
                return Ok(false);
            }
            let mut a = vec!["uninstall", "--system", "-y", "--noninteractive", "--app"];
            a.extend(present);
            run(i, "flatpak", &a)?;
        }
        RootOp::Drivers => {
            pacman_free()?;
            good_moment()?;
            let done = run(i, "chwd", &["--autoconfigure"]);
            // noted even when it went wrong: something may have been installed
            before(run_id, i, "drivers", &tweaks::chwd_installed().unwrap_or_default().join(" "), None, None)?;
            done?;
            check_modules(i)?;
        }
        RootOp::Service { unit, state } => {
            let now = unit_now(unit)?;
            let was = now.enabled.as_str();
            let on = matches!(was, "enabled" | "enabled-runtime" | "static" | "alias" | "indirect");
            let failed = now.active == "failed";
            match state {
                UnitState::Enabled if on && !failed => return Ok(false),
                UnitState::Disabled if matches!(was, "disabled" | "") => return Ok(false),
                UnitState::Masked if was.starts_with("masked") => return Ok(false),
                UnitState::Enabled if was.is_empty() => return Err(format!("{unit} does not exist here (is its package installed?)")),
                // masked by hand: someone made sure it never starts
                UnitState::Enabled if was.starts_with("masked") => return Err(format!("{unit} was left alone: it is masked, so someone chose that it must not start (systemctl unmask {unit} takes that back)")),
                UnitState::Enabled => refuse_conflict(unit)?,
                _ => {}
            }
            before(run_id, i, "service", unit, Some(now.enabled.clone()), Some(now.running()))?;
            let verb = match state {
                UnitState::Enabled => "enable",
                UnitState::Disabled => "disable",
                UnitState::Masked => "mask",
            };
            if failed {
                run(i, "systemctl", &["reset-failed", unit])?;
            }
            run(i, "systemctl", &[verb, "--now", unit])?;
            if *state != UnitState::Enabled {
                stopped_is_not_failed(i, unit);
            }
            // "started" is only the first moment: a service that falls over right away is a failure
            if *state == UnitState::Enabled && unit.ends_with(".service") {
                std::thread::sleep(std::time::Duration::from_millis(700));
                if unit_now(unit)?.active == "failed" {
                    return Err(format!("{unit} was switched on, but it stopped with an error (systemctl status {unit})"));
                }
            }
        }
        RootOp::RestoreService { unit, before: was, active } => {
            let now = unit_now(unit)?;
            let verbs = journal::restore_unit(was, *active, &now);
            if verbs.is_empty() {
                return Ok(false);
            }
            if verbs.iter().any(|v| matches!(*v, "enable" | "start")) {
                refuse_conflict(unit)?;
            }
            before(run_id, i, "service", unit, Some(now.enabled.clone()), Some(now.running()))?;
            for v in verbs {
                run(i, "systemctl", &[v, unit])?;
                if v == "stop" {
                    stopped_is_not_failed(i, unit);
                }
            }
        }
        RootOp::TweakFile { tweak, index } => {
            let t = tw.iter().find(|t| &t.id == tweak).ok_or("unknown tweak")?;
            let Some(Action::File { path, source, mode, leave }) = t.actions.get(*index) else { return Err("not a file action".into()) };
            let root = data::files_root().canonicalize().map_err(|e| e.to_string())?;
            let src = root.join(source).canonicalize().map_err(|e| format!("{source}: {e}"))?;
            if !src.starts_with(&root) {
                return Err(format!("{source} leaves the data directory"));
            }
            let bytes = std::fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
            let target = PathBuf::from(path);
            if std::fs::read(&target).is_ok_and(|b| b == bytes || leave.contains(&tweaks::task_hash(&b))) {
                return Ok(false);
            }
            // someone's own keyd settings are not ours to replace
            let keyd = path == KEYD_CONF;
            if let Some(own) = keyd.then(|| tweaks::own_keyd(Path::new("/etc/keyd"))).flatten() {
                return Err(format!("{path} was left alone: {own} holds your own keyd settings"));
            }
            let existed = backup(run_id, &target)?;
            before(run_id, i, "file", path, existed.then(|| run_id.to_string()), None)?;
            note_old_file(run_id, path);
            let old_mode = std::fs::metadata(&target).map(|m| m.mode() & 0o7777).ok();
            let m = mode.as_deref().map(|m| u32::from_str_radix(m, 8).unwrap_or(0o644)).unwrap_or(0o644);
            // the manifest line first: a file we wrote is never without one
            manifest_add(run_id, &Written { path: path.clone(), existed, mode: old_mode, hash: andalus_core::tweaks::task_hash(&bytes), keys: None })?;
            write_atomic(&target, &bytes, m, None)?;
            emit(&Event::Log { index: i, line: format!("wrote {path}") });
            if keyd {
                reload_keyd(i)?;
            }
        }
        RootOp::RestoreFile { run: r, path, .. } => {
            // only files this helper wrote in that run (its manifest), never anything else
            let notes: Vec<Written> = manifest(r).into_iter().filter(|w| &w.path == path).collect();
            // written twice in one run: the first line knows the file from before it
            let w = notes.first().ok_or_else(|| format!("run {r} did not write {path}: refused"))?;
            let target = PathBuf::from(path);
            let now = std::fs::read(&target).ok();
            let hash = now.as_deref().map(andalus_core::tweaks::task_hash);
            let src = Path::new(BACKUP_DIR).join(r).join(path.trim_start_matches('/'));
            let old = if w.existed { Some(std::fs::read(&src).map_err(|e| format!("no saved copy {}: {e}", src.display()))?) } else { None };
            // as before the run already (the note is written before the file: a crash in between)
            if now == old {
                return Ok(false);
            }
            let text = String::from_utf8_lossy(now.as_deref().unwrap_or_default()).to_string();
            let ours = notes.iter().any(|n| hash.as_deref() == Some(n.hash.as_str()) || n.keys.as_deref().is_some_and(|k| andalus_core::login::greeter_unchanged(path, &text, k)));
            if now.is_some() && !ours {
                return Err(format!("{path} was changed since run {r}: not touching it"));
            }
            // the greeter's own files go back to the greeter user, into plain directories only
            let greeter = greeter_of(path).map(user_ids).transpose()?;
            if let (Some(ids), Some(d)) = (greeter, target.parent()) {
                for d in [d.parent(), Some(d)].into_iter().flatten().filter(|d| greeter_of(&format!("{}/x", d.display())).is_some()) {
                    real_dir(d, ids)?;
                }
            }
            if let Some(bytes) = old {
                write_atomic(&target, &bytes, w.mode.unwrap_or(0o644), greeter)?;
            } else if now.is_some() {
                std::fs::remove_file(&target).map_err(|e| e.to_string())?;
            } else {
                return Ok(false);
            }
            // the file is back whatever keyd says
            if let Err(e) = if path == KEYD_CONF { reload_keyd(i) } else { Ok(()) } {
                emit(&Event::Log { index: i, line: format!("keyd did not take the file in yet ({e}): it will after a restart") });
            }
        }
        RootOp::PowerProfile { profile } => {
            // asking it would start it, and starting it stops TLP and its like
            if !unit_now("power-profiles-daemon.service")?.running() {
                refuse_conflict("power-profiles-daemon.service")?;
            }
            // the saved choice, not a temporary hold (GameMode): see andalus_core::tweaks::PPD_STATE
            let saved = std::fs::read_to_string(andalus_core::tweaks::PPD_STATE).ok().and_then(|t| andalus_core::tweaks::saved_power_profile(&t));
            let was = saved.or_else(|| capture("powerprofilesctl", &["get"])).unwrap_or_default();
            if was == *profile {
                return Ok(false);
            }
            // the plan leaves it out where the hardware lacks it (a VM: balanced + power-saver only)
            let offered = andalus_core::tweaks::power_profiles(&capture("powerprofilesctl", &["list"]).unwrap_or_default());
            if !offered.is_empty() && !offered.contains(profile) {
                emit(&Event::Log { index: i, line: format!("power profile '{profile}' is not available on this hardware ({}): left as {was}", offered.join(", ")) });
                return Ok(false);
            }
            before(run_id, i, "power_profile", "power_profile", Some(was), None)?;
            run(i, "powerprofilesctl", &["set", profile])?;
        }
        RootOp::UfwAllow { ports, proto, from, comment } => {
            let mut added = false;
            for (p, mut a) in ufw_args(&["allow"], ports, proto, from) {
                // a rule that is there already is the person's own: undo must not delete it, and a
                // "deny" of theirs must not turn into an "allow"
                let rules = std::fs::read_to_string("/etc/ufw/user.rules").unwrap_or_default();
                match andalus_core::guard::ufw_has(&rules, ports, p, from) {
                    Some("allow") => continue,
                    Some(other) => return Err(format!("the firewall rule for {ports}/{p} was left alone: you have a rule of your own there ({other})")),
                    None => {}
                }
                if !comment.is_empty() {
                    a.extend(["comment", comment]);
                }
                before(run_id, i, "ufw", &format!("{ports}|{p}|{from}"), None, None)?;
                run(i, "ufw", &a)?;
                added = true;
            }
            return Ok(added);
        }
        RootOp::UfwEnable => {
            if std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|t| t.lines().any(|l| l.trim() == "ENABLED=yes")) {
                return Ok(false);
            }
            if unit_now("firewalld.service").is_ok_and(|n| n.running() || n.enabled.starts_with("enabled")) {
                return Err("the firewall was left alone: firewalld is in use here, and two firewalls get in each other's way".into());
            }
            if ["sshd.service", "sshd.socket"].iter().any(|u| unit_now(u).is_ok_and(|n| n.running() || n.enabled.starts_with("enabled")))
            {
                let rules = std::fs::read_to_string("/etc/ufw/user.rules").unwrap_or_default();
                let mut ports = andalus_core::guard::ssh_ports(&capture("/usr/bin/sshd", &["-T"]).unwrap_or_default());
                // started by a socket: its own ports count
                if unit_now("sshd.socket").is_ok_and(|n| n.running() || n.enabled.starts_with("enabled")) {
                    let s = andalus_core::guard::socket_ports(&capture("systemctl", &["show", "--property=Listen", "sshd.socket"]).unwrap_or_default());
                    if !s.is_empty() {
                        ports = s;
                    }
                }
                if let Some(p) = ports.into_iter().find(|p| !andalus_core::guard::ufw_lets_in(&rules, *p)) {
                    return Err(format!("the firewall was left off: this PC accepts SSH connections on port {p}, and it would cut them off. Allow that port first (sudo ufw allow {p}/tcp), then switch it on"));
                }
            }
            // for undo: the firewall was off before this run
            before(run_id, i, "ufw_state", "ufw", Some("disabled".into()), None)?;
            run(i, "ufw", &["--force", "enable"])?;
        }
        RootOp::UfwDisable => {
            if !std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|t| t.lines().any(|l| l.trim() == "ENABLED=yes")) {
                return Ok(false);
            }
            run(i, "ufw", &["disable"])?;
        }
        RootOp::PrinterNames | RootOp::PrinterNamesBack => {
            return printer_names(i, run_id, Path::new(hosts::FILE), Path::new(hosts::MODULE), *op == RootOp::PrinterNamesBack);
        }
        RootOp::UfwDelete { ports, proto, from } => {
            for (_, a) in ufw_args(&["delete", "allow"], ports, proto, from) {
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
                before(run_id, i, "file", &c.path, existed.then(|| run_id.to_string()), None)?;
                note_old_file(run_id, &c.path);
                let old_mode = std::fs::metadata(&target).map(|m| m.mode() & 0o7777).ok();
                let hash = andalus_core::tweaks::task_hash(c.content.as_deref().unwrap_or("").as_bytes());
                let keys = andalus_core::login::greeter_fingerprint(&c.path, c.content.as_deref().unwrap_or(""));
                manifest_add(run_id, &Written { path: c.path.clone(), existed, mode: old_mode, hash, keys })?;
                match &c.content {
                    Some(t) => {
                        write_atomic(&target, t.as_bytes(), 0o644, c.owner.is_some().then_some(ids))?;
                        emit(&Event::Log { index: i, line: format!("wrote {}", c.path) });
                    }
                    None => {
                        std::fs::remove_file(&target).map_err(|e| format!("{}: {e}", c.path))?;
                        emit(&Event::Log { index: i, line: format!("removed {}", c.path) });
                    }
                }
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
            let was = login::plymouth_current(root).unwrap_or_default();
            if was == *theme {
                return Ok(false);
            }
            before(run_id, i, "plymouth", "theme", Some(was), None)?;
            // it builds the boot image again
            good_moment()?;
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
            if ["packages", "keyring", "boot"].contains(&tool.as_str()) {
                good_moment()?;
            }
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
                // the careful way: a new menu replaces the old one only when no other system
                // would vanish from it
                let s = Path::new(DATA).join("troubleshoot/lib/grub-menu.sh");
                match run_code(i, "bash", &[&s.to_string_lossy()])? {
                    0 | 3 => {}
                    c => return Err(format!("the files are gone, but the start menu was left as it was (code {c}): an entry \"CachyOS EAC\" may still be shown there")),
                }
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
        plain_umask();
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
    if root {
        // without it nothing could be undone after a crash: then rather nothing at all
        match journal::RootJournal::open(Path::new(journal::ROOT_DIR), caller_uid().unwrap_or(0), &job.run) {
            Ok(j) => drop(JOURNAL.set(j)),
            Err(e) => {
                eprintln!("andalus-helper: the undo journal: {e}");
                return ExitCode::from(2);
            }
        }
    }
    let total = job.ops.len();
    let (mut ok, mut failed, mut skipped) = (0, 0, 0);
    // installing on top of a failed full upgrade would be a partial upgrade; removing after a
    // failed installation could leave the PC without the app that replaces the removed one
    let mut guard = andalus_core::job::Guard::default();
    let long = |o: &RootOp| matches!(o, RootOp::Upgrade | RootOp::Install { .. } | RootOp::Drivers | RootOp::Remove { .. } | RootOp::RemoveNamed { .. } | RootOp::Flatpak { .. } | RootOp::FlatpakRemove { .. } | RootOp::PlymouthTheme { .. } | RootOp::EacRemove | RootOp::Troubleshoot { .. });
    let _awake = (root && job.ops.iter().any(long)).then(Awake::hold);
    for (i, op) in job.ops.iter().enumerate() {
        emit(&Event::Start { index: i, total, what: op.describe() });
        let r = match guard.skip(op) {
            Some(why) => Err(why.to_string()),
            None => exec(i, op, &job.run, &tw, check_only),
        };
        guard.done(op, r.is_ok());
        note_written(&job.run);
        match r {
            Ok(true) => {
                ok += 1;
                let done = Event::Done { index: i, ok: true, skipped: false, error: None };
                if let (false, Some(j), Some(e)) = (check_only, JOURNAL.get(), journal::entry_of(&job, &done)) {
                    if let Err(e) = j.add(&e) {
                        emit(&Event::Log { index: i, line: format!("the undo journal: {e}") });
                    }
                }
                emit(&done);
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

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::scratch::Scratch;
    use std::os::unix::fs::PermissionsExt;

    thread_local! {
        /// the only folder programs are looked for in
        pub static BIN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    }

    /// Stand-ins for pacman and flatpak. pacman knows `player` (with `codec`, that nothing else
    /// needs), `lib` (`editor` needs it), `ui` (`mesa` goes with it); both write down what they
    /// were told to do.
    fn stand_ins(tag: &str) -> Scratch {
        let d = Scratch::new(tag);
        let put = |name: &str, body: &str| {
            let p = d.join(name);
            std::fs::write(&p, format!("#!/bin/sh\nD='{}'\n{body}", d.display())).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        put(
            "pacman",
            r#"case "$1 $2" in
"-Qq "*) case "$2" in player|lib|ui) echo "$2" ;; *) exit 1 ;; esac ;;
"-Qqo "*) echo my-login ;;
"-Rs --print")
  case "$*" in
  *lib*) echo "error: failed to prepare transaction (could not satisfy dependencies)" >&2; echo ":: removing lib breaks dependency 'lib' required by editor"; exit 1 ;;
  *ui*) echo ui; echo mesa ;;
  *) echo player; echo codec ;;
  esac ;;
"-Rns "*) echo "$*" >> "$D/did" ;;
"-Qu "*) [ -f "$D/newer" ] || exit 1; while read -r l; do echo "$l"; done < "$D/newer" ;;
"-S "*) echo "$*" >> "$D/did" ;;
*) echo "what? $*" >&2; exit 9 ;;
esac
"#,
        );
        put("flatpak", "case \"$1\" in\nlist) echo org.a.App; echo org.b.App ;;\nuninstall) echo \"$*\" >> \"$D/did\" ;;\n*) exit 9 ;;\nesac\n");
        BIN.set(d.display().to_string());
        d
    }

    fn go(op: RootOp) -> Result<bool, String> {
        exec(0, &op, "1", &[], false)
    }

    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn a_removal_takes_what_was_named_and_no_more() {
        let d = stand_ins("remove");
        let did = || std::fs::read_to_string(d.join("did")).unwrap_or_default();
        let named = |p: &[&str], a: &[&str]| go(RootOp::RemoveNamed { packages: v(p), along: v(a) });
        assert!(named(&["player"], &[]).unwrap_err().contains("also remove codec"));
        assert!(named(&["lib"], &[]).unwrap_err().contains("still needed by editor"));
        assert!(named(&["ui"], &[]).unwrap_err().contains("'mesa'"));
        assert!(go(RootOp::Remove { packages: v(&["lib"]) }).unwrap_err().contains("still needed by editor"));
        assert_eq!(did(), "", "a refusal changes nothing");
        assert_eq!(named(&["gone"], &[]), Ok(false));
        assert_eq!(named(&["player", "gone"], &["codec"]), Ok(true));
        assert_eq!(did(), "-Rns --noconfirm -- player\n");
        // without pacman there is no leave either
        BIN.set("/nonexistent".into());
        assert!(removal_set(&["player"], None).is_err());
    }

    #[test]
    fn an_installation_needs_lists_that_fit_the_system() {
        let d = stand_ins("install");
        let did = || std::fs::read_to_string(d.join("did")).unwrap_or_default();
        std::fs::write(d.join("newer"), "mesa 1-1 -> 2-1\n").unwrap();
        let e = in_step().unwrap_err();
        assert!(andalus_core::instep::lists_too_old(&e), "{e}");
        if let Err(e) = go(RootOp::Install { packages: v(&["vlc"]) }) {
            assert!(e.starts_with("not started"), "{e}");
        } else {
            panic!("a partial upgrade");
        }
        assert_eq!(did(), "", "a refusal changes nothing");
        // what the person holds back themself does not count
        std::fs::write(d.join("newer"), "linux 1-1 -> 2-1 [ignored]\n").unwrap();
        assert_eq!(in_step(), Ok(()));
        std::fs::remove_file(d.join("newer")).unwrap();
        assert_eq!(in_step(), Ok(()), "1 and no words: nothing is newer");
    }

    #[test]
    fn a_policy_that_brought_whatsapp_stays_as_it_is() {
        let d = Scratch::new("policy");
        let mut tw = tweaks::load().unwrap();
        tw.retain(|t| t.id == "brave-debloat");
        let p = d.join("andalus-brave.json");
        let Action::File { path, .. } = &mut tw[0].actions[0] else { panic!("a file") };
        *path = p.display().to_string();
        let old = include_str!("../../andalus-core/tests/brave-policy-0.19.json");
        std::fs::write(&p, old).unwrap();
        let op = RootOp::TweakFile { tweak: "brave-debloat".into(), index: 0 };
        assert_eq!(exec(0, &op, "1", &tw, false), Ok(false));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), old);
    }

    #[test]
    fn names_in_the_network_go_in_and_out() {
        let d = Scratch::new("hosts");
        let (f, module) = (d.join("nsswitch.conf"), d.join("libnss"));
        let old = "# mine\npasswd: files\nhosts: mymachines resolve [!UNAVAIL=return] files myhostname dns\n";
        let read = || std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, old).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o640)).unwrap();
        let go = |back| printer_names(0, "1", &f, &module, back);
        assert!(go(false).unwrap_err().contains("nss-mdns"));
        assert_eq!((go(true), read().as_str()), (Ok(false), old), "nothing of ours to take out");
        std::fs::write(&module, "").unwrap();
        assert_eq!(go(false), Ok(true));
        assert_eq!(read(), old.replace("resolve", "mdns_minimal [NOTFOUND=return] resolve"));
        assert_eq!(std::fs::metadata(&f).unwrap().mode() & 0o7777, 0o640);
        assert_eq!(go(false), Ok(false), "never twice");
        assert_eq!((go(true), read().as_str()), (Ok(true), old));
        assert_eq!(std::fs::metadata(&f).unwrap().mode() & 0o7777, 0o640);
        // what we do not know stays, and so does what somebody made of it since
        for (own, back) in [("hosts: files wins dns\n", false), ("hosts: files mdns4_minimal [NOTFOUND=return] dns\n", true)] {
            std::fs::write(&f, own).unwrap();
            assert_eq!(go(back).ok(), back.then_some(false));
            assert_eq!(read(), own);
        }
        // nothing is left lying about, and a link is not followed
        assert_eq!(std::fs::read_dir(&*d).unwrap().count(), 2);
        std::fs::write(&f, old).unwrap();
        let link = d.join("link");
        std::os::unix::fs::symlink(&f, &link).unwrap();
        assert!(printer_names(0, "1", &link, &module, false).is_err());
        assert_eq!(read(), old);
    }

    #[test]
    fn a_flatpak_goes_and_its_data_stays() {
        let d = stand_ins("flatpak");
        assert_eq!(go(RootOp::FlatpakRemove { apps: v(&["org.not.Here"]) }), Ok(false));
        assert_eq!(go(RootOp::FlatpakRemove { apps: v(&["org.a.App", "org.not.Here"]) }), Ok(true));
        let did = std::fs::read_to_string(d.join("did")).unwrap();
        assert_eq!(did, "uninstall --system -y --noninteractive --app org.a.App\n");
        assert!(!did.contains("delete-data"));
    }
}
