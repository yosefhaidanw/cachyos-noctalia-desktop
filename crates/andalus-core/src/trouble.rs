//! Troubleshooting tools (data/troubleshoot): a manifest of small bash scripts that diagnose and
//! fix common problems, and the parser for what they print.
//!
//! Every tool is `data/troubleshoot/<id>.sh` and takes one argument:
//!
//! - `detect`: exit 0 when the tool applies to this PC, 3 when it does not (nothing is changed);
//! - `check`: a read-only diagnosis;
//! - one of the tool's actions (manifest `[[tool.action]]`): a fix. Actions marked `root` run as
//!   root through the helper ([`crate::job::RootOp::Troubleshoot`]), never through a shell
//!   string: the helper only takes a tool id and an action id that this manifest lists.
//!
//! The scripts print plain output (shown under "Details") and lines the app understands, fields
//! separated by tabs:
//!
//! - `@status <level> <msg-key> [arg…]`: a finding in words (`[msg.<key>]` in the manifest, `{}`
//!   for the arguments); level is ok, info, warn, fail or done;
//! - `@fact <msg-key> <value>`: a short fact (the driver, the sound server…);
//! - `@offer <action>`: a fix that applies to what was found: an action of this tool, or a step of
//!   [`crate::symptom`] that another tool or page does;
//! - `@item <action> <text> [detail]`: what that action would remove or install (the
//!   confirmation lists it; for package actions the text is the package name).
use crate::l10n::Lang;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A text in both languages.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct L {
    pub en: String,
    #[serde(default)]
    pub ar: String,
}

impl L {
    pub fn get(&self, lang: Lang) -> &str {
        match lang {
            Lang::Ar if !self.ar.is_empty() => &self.ar,
            _ => &self.en,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: String,
    pub icon: String,
    pub name: L,
    pub desc: L,
}

/// How an action runs.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// the tool's script with the action id (as the user, or as root when `root`)
    #[default]
    Script,
    /// remove the packages that `check` listed as items (pacman -Rns through the helper, which
    /// refuses protected packages)
    RemovePackages,
    /// install the packages that `check` listed as items (with the full update where it is needed: never a partial
    /// upgrade)
    InstallPackages,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub name: L,
    pub desc: L,
    #[serde(default)]
    pub root: bool,
    /// removes something: the app asks first and lists the items
    #[serde(default)]
    pub destructive: bool,
    /// the question in the confirmation (destructive actions)
    #[serde(default)]
    pub confirm: Option<L>,
    #[serde(default)]
    pub kind: Kind,
    /// only offered when `check` printed `@offer <id>` (else always)
    #[serde(default)]
    pub on_offer: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub id: String,
    pub group: String,
    pub icon: String,
    pub name: L,
    pub desc: L,
    /// its check asks a server: it runs only when the person asks for this very check
    #[serde(default)]
    pub net: bool,
    #[serde(default)]
    pub action: Vec<Action>,
}

impl Tool {
    pub fn action(&self, id: &str) -> Option<&Action> {
        self.action.iter().find(|a| a.id == id)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub group: Vec<Group>,
    pub tool: Vec<Tool>,
    #[serde(default)]
    pub msg: BTreeMap<String, L>,
}

pub fn dir() -> PathBuf {
    crate::data::dir().join("troubleshoot")
}

/// Tool and action ids: lowercase letters, digits and dashes (they name files and arguments).
pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !s.starts_with('-')
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, String> {
        let m: Manifest = crate::data::parse_toml(text, "troubleshoot/manifest.toml")?;
        m.check()?;
        Ok(m)
    }

    pub fn load() -> Result<Manifest, String> {
        let p = dir().join("manifest.toml");
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        Manifest::parse(&t)
    }

    /// Structural checks: unique valid ids, known groups, no action named like a script verb.
    pub fn check(&self) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for g in &self.group {
            if !valid_id(&g.id) || !seen.insert(format!("g:{}", g.id)) {
                return Err(format!("bad or repeated group id {:?}", g.id));
            }
        }
        for t in &self.tool {
            if !valid_id(&t.id) || !seen.insert(format!("t:{}", t.id)) {
                return Err(format!("bad or repeated tool id {:?}", t.id));
            }
            if !self.group.iter().any(|g| g.id == t.group) {
                return Err(format!("tool {}: unknown group {}", t.id, t.group));
            }
            let mut acts = std::collections::HashSet::new();
            for a in &t.action {
                if !valid_id(&a.id) || matches!(a.id.as_str(), "detect" | "check") || !acts.insert(a.id.as_str()) {
                    return Err(format!("tool {}: bad or repeated action id {:?}", t.id, a.id));
                }
                if a.destructive && a.confirm.is_none() {
                    return Err(format!("tool {}: destructive action {} needs a confirm text", t.id, a.id));
                }
                if a.kind != Kind::Script && !a.root {
                    return Err(format!("tool {}: package action {} must be root", t.id, a.id));
                }
                if a.kind == Kind::RemovePackages && !a.destructive {
                    return Err(format!("tool {}: removing packages ({}) is destructive", t.id, a.id));
                }
            }
        }
        Ok(())
    }

    pub fn tool(&self, id: &str) -> Option<&Tool> {
        self.tool.iter().find(|t| t.id == id)
    }

    /// A message in words: `{}` replaced by the arguments in order (the key itself when unknown).
    pub fn text(&self, key: &str, args: &[String], lang: Lang) -> String {
        let Some(t) = self.msg.get(key) else { return format!("{key} {}", args.join(" ")).trim().to_string() };
        fill(t.get(lang), args)
    }
}

pub fn fill(template: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut it = args.iter();
    let mut rest = template;
    while let Some(p) = rest.find("{}") {
        out.push_str(&rest[..p]);
        out.push_str(it.next().map(String::as_str).unwrap_or(""));
        rest = &rest[p + 2..];
    }
    out.push_str(rest);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Done,
    Info,
    Warn,
    Fail,
}

impl Level {
    fn parse(s: &str) -> Option<Level> {
        Some(match s {
            "ok" => Level::Ok,
            "done" => Level::Done,
            "info" => Level::Info,
            "warn" => Level::Warn,
            "fail" => Level::Fail,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub level: Level,
    pub key: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub action: String,
    pub text: String,
    pub detail: String,
}

/// What one run printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub statuses: Vec<Status>,
    pub facts: Vec<(String, String)>,
    pub offers: Vec<String>,
    pub items: Vec<Item>,
    /// everything else (and the structured lines too, readable), for "Details"
    pub raw: Vec<String>,
}

impl Report {
    /// The worst level found (Ok when there was nothing to report).
    pub fn worst(&self) -> Level {
        self.statuses.iter().map(|s| s.level).max().unwrap_or(Level::Ok)
    }

    pub fn items_for(&self, action: &str) -> Vec<&Item> {
        self.items.iter().filter(|i| i.action == action).collect()
    }
}

pub fn parse(out: &str) -> Report {
    let mut r = Report::default();
    for line in out.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["@status", lv, key, args @ ..] if Level::parse(lv).is_some() && !key.is_empty() => {
                r.statuses.push(Status { level: Level::parse(lv).unwrap_or(Level::Info), key: key.to_string(), args: args.iter().map(|a| a.to_string()).collect() });
            }
            ["@fact", key, value @ ..] if !key.is_empty() => r.facts.push((key.to_string(), value.join(" "))),
            ["@offer", a] if valid_id(a) => {
                if !r.offers.iter().any(|o| o == a) {
                    r.offers.push(a.to_string());
                }
            }
            ["@item", a, text, rest @ ..] if valid_id(a) && !text.is_empty() => {
                r.items.push(Item { action: a.to_string(), text: text.to_string(), detail: rest.join(" ") });
            }
            [x, ..] if x.starts_with('@') => {}
            _ => r.raw.push(line.to_string()),
        }
    }
    // trailing empty lines say nothing
    while r.raw.last().is_some_and(|l| l.trim().is_empty()) {
        r.raw.pop();
    }
    r
}

pub fn script(id: &str) -> PathBuf {
    dir().join(format!("{id}.sh"))
}

/// Run a tool's script as the user (`detect`, `check` or a user action). Returns the exit code
/// and the parsed output (stderr goes to the raw lines too).
pub fn run_user(tool: &str, arg: &str) -> Result<(i32, Report), String> {
    if !valid_id(tool) || !valid_id(arg) {
        return Err(format!("invalid tool or action {tool:?} {arg:?}"));
    }
    let p = script(tool);
    if !p.exists() {
        return Err(format!("{} is missing", p.display()));
    }
    let mut c = Command::new("bash");
    c.arg(&p).arg(arg).env("LC_ALL", "C.UTF-8").env("ANDALUS_TROUBLESHOOT", "1").stdin(Stdio::null());
    let o = match arg {
        "detect" => answer(c, Duration::from_secs(10))?,
        "check" => answer(c, Duration::from_secs(130))?,
        // (a repair is never cut off half way)
        _ => c.output().map_err(|e| format!("bash: {e}"))?,
    };
    let mut text = String::from_utf8_lossy(&o.stdout).to_string();
    let err = String::from_utf8_lossy(&o.stderr);
    if !err.trim().is_empty() {
        text.push('\n');
        text.push_str(&err);
    }
    Ok((o.status.code().unwrap_or(1), parse(&text)))
}

/// Run what only looks, for so long at most: a device that does not answer must not keep a script
/// (and the programs it started) for ever.
fn answer(mut c: Command, limit: Duration) -> Result<std::process::Output, String> {
    use std::os::unix::process::CommandExt;
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0).spawn().map_err(|e| format!("bash: {e}"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    let read = |from: Option<Box<dyn std::io::Read + Send>>, first: bool| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut v = vec![];
            if let Some(mut f) = from {
                let _ = f.read_to_end(&mut v);
            }
            let _ = tx.send((first, v));
        });
    };
    read(child.stdout.take().map(|o| Box::new(o) as _), true);
    read(child.stderr.take().map(|o| Box::new(o) as _), false);
    let end = Instant::now() + limit;
    let (mut out, mut err) = (vec![], vec![]);
    for _ in 0..2 {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((true, v)) => out = v,
            Ok((false, v)) => err = v,
            Err(_) => {
                // (our own child's group, made above; it is not waited for yet, so its number is still its own)
                let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", child.id())]).stdin(Stdio::null()).stderr(Stdio::null()).status();
                let _ = child.kill();
                let _ = child.wait();
                return Err("no answer in time".into());
            }
        }
    }
    Ok(std::process::Output { status: child.wait().map_err(|e| e.to_string())?, stdout: out, stderr: err })
}

/// Whether the tool applies here (`detect` exits 0).
pub fn applies(tool: &str) -> bool {
    matches!(run_user(tool, "detect"), Ok((0, _)))
}

/// The message keys a script uses (`say <level> <key>`, `fact <key>`), for the tests.
pub fn keys_in_script(text: &str) -> Vec<String> {
    let mut v = vec![];
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        for w in words.windows(3) {
            if w[0] == "say" && Level::parse(w[1]).is_some() {
                v.push(w[2].trim_matches(|c: char| c == '"' || c == ';').to_string());
            }
        }
        for w in words.windows(2) {
            if w[0] == "fact" {
                v.push(w[1].trim_matches(|c: char| c == '"' || c == ';').to_string());
            }
        }
    }
    v.retain(|k| !k.starts_with('$') && !k.is_empty());
    v
}

/// The actions a script handles (`case` labels like `  restart)`), for the tests.
pub fn actions_in_script(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim();
            let lab = t.strip_suffix(')')?;
            lab.split('|').all(valid_id).then(|| lab.split('|').map(String::from).collect::<Vec<_>>())
        })
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_that_never_answers_is_given_up() {
        let bash = |s: &str| {
            let mut c = Command::new("bash");
            c.arg("-c").arg(s);
            c
        };
        let t = Instant::now();
        assert!(answer(bash("echo a; sleep 30 & sleep 30"), Duration::from_millis(300)).is_err());
        assert!(t.elapsed() < Duration::from_secs(5));
        let o = answer(bash("echo a; echo b >&2; exit 3"), Duration::from_secs(9)).unwrap();
        assert_eq!((o.status.code(), &*o.stdout, &*o.stderr), (Some(3), &b"a\n"[..], &b"b\n"[..]));
    }

    #[test]
    fn parses_the_protocol() {
        let out = "hello\n@status\twarn\taudio_muted\tSpeakers\n@fact\tts_driver\tbtusb\n@offer\tunmute\n@offer\tunmute\n@item\tclear\t/home/x/.cache/mesa\t12 MB\n@status\tbogus\tx\n@unknown\tz\nraw 2\n\n";
        let r = parse(out);
        assert_eq!(r.statuses, vec![Status { level: Level::Warn, key: "audio_muted".into(), args: vec!["Speakers".into()] }]);
        assert_eq!(r.facts, vec![("ts_driver".to_string(), "btusb".to_string())]);
        assert_eq!(r.offers, vec!["unmute".to_string()]);
        assert_eq!(r.items_for("clear").len(), 1);
        assert_eq!(r.items[0].detail, "12 MB");
        // a bad level is not a status; unknown @ lines are dropped; trailing blank lines too
        assert_eq!(r.raw, vec!["hello".to_string(), "raw 2".to_string()]);
        assert_eq!(r.worst(), Level::Warn);
        assert_eq!(parse("").worst(), Level::Ok);
    }

    #[test]
    fn fills_templates() {
        assert_eq!(fill("{} of {}", &["1".into(), "2".into()]), "1 of 2");
        assert_eq!(fill("{} and {}", &["1".into()]), "1 and ");
        assert_eq!(fill("none", &[]), "none");
    }

    #[test]
    fn ids() {
        assert!(valid_id("audio"));
        assert!(valid_id("reset-state"));
        for bad in ["", "-x", "a b", "A", "../x", "a;b", "x/y"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn manifest_rules() {
        let base = |extra: &str| format!("[[group]]\nid=\"g\"\nicon=\"i\"\nname={{en=\"G\"}}\ndesc={{en=\"d\"}}\n[[tool]]\nid=\"t\"\ngroup=\"g\"\nicon=\"i\"\nname={{en=\"T\"}}\ndesc={{en=\"d\"}}\n{extra}");
        assert!(Manifest::parse(&base("")).is_ok());
        assert!(Manifest::parse(&base("[[tool.action]]\nid=\"check\"\nname={en=\"x\"}\ndesc={en=\"x\"}\n")).is_err(), "reserved verb");
        assert!(Manifest::parse(&base("[[tool.action]]\nid=\"rm\"\nname={en=\"x\"}\ndesc={en=\"x\"}\ndestructive=true\n")).is_err(), "no confirm");
        assert!(Manifest::parse(&base("[[tool.action]]\nid=\"rm\"\nname={en=\"x\"}\ndesc={en=\"x\"}\nkind=\"remove_packages\"\nroot=true\n")).is_err(), "remove is destructive");
        assert!(Manifest::parse(&base("[[tool.action]]\nid=\"in\"\nname={en=\"x\"}\ndesc={en=\"x\"}\nkind=\"install_packages\"\n")).is_err(), "package actions are root");
        assert!(Manifest::parse(&base("").replace("group=\"g\"", "group=\"nope\"")).is_err());
    }

    #[test]
    fn script_scans() {
        let s = "case \"$1\" in\n  detect) x ;;\n  restart|reset-state)\n  say warn audio_muted \"$x\"\n  fact ts_server \"$s\"\n  say ok $dyn\n";
        assert_eq!(keys_in_script(s), vec!["audio_muted".to_string(), "ts_server".to_string()]);
        assert_eq!(actions_in_script(s), vec!["restart".to_string(), "reset-state".to_string()]);
    }

    /// The shipped manifest: valid, every script exists and handles detect, check and its
    /// actions, every message a script prints is translated, every group has a tool.
    #[test]
    fn shipped_tools_are_complete() {
        let m = Manifest::load().expect("data/troubleshoot/manifest.toml");
        assert!(m.tool.len() >= 10);
        for g in &m.group {
            assert!(m.tool.iter().any(|t| t.group == g.id), "group {} has no tool", g.id);
            assert!(!g.name.ar.is_empty() && !g.desc.ar.is_empty(), "group {} needs Arabic", g.id);
        }
        for (k, v) in &m.msg {
            assert!(!v.en.is_empty() && !v.ar.is_empty(), "message {k} needs English and Arabic");
            assert_eq!(v.en.matches("{}").count(), v.ar.matches("{}").count(), "message {k}: placeholders differ");
        }
        let mut lib = std::fs::read_to_string(dir().join("lib.sh")).expect("lib.sh");
        lib.push_str(&std::fs::read_to_string(dir().join("lib/grub-menu.sh")).expect("lib/grub-menu.sh"));
        for t in &m.tool {
            assert!(!t.name.ar.is_empty() && !t.desc.ar.is_empty(), "tool {} needs Arabic", t.id);
            let text = std::fs::read_to_string(script(&t.id)).unwrap_or_else(|_| panic!("{}.sh", t.id));
            let acts = actions_in_script(&text);
            for verb in ["detect", "check"] {
                assert!(acts.iter().any(|a| a == verb), "{}.sh does not handle {verb}", t.id);
            }
            for a in &t.action {
                assert!(!a.name.ar.is_empty() && !a.desc.ar.is_empty(), "{}/{} needs Arabic", t.id, a.id);
                if a.confirm.as_ref().is_some_and(|c| c.ar.is_empty()) {
                    panic!("{}/{}: confirm needs Arabic", t.id, a.id);
                }
                if a.kind == Kind::Script {
                    assert!(acts.iter().any(|x| x == &a.id), "{}.sh does not handle action {}", t.id, a.id);
                }
            }
            for k in keys_in_script(&text).into_iter().chain(keys_in_script(&lib)) {
                assert!(m.msg.contains_key(&k), "{}.sh prints message {k}, which the manifest does not translate", t.id);
            }
        }
    }

    /// `bash -n` on every script.
    #[test]
    fn scripts_parse() {
        if Command::new("bash").arg("-c").arg("true").status().is_err() {
            return;
        }
        let mut n = 0;
        for p in all_scripts() {
            if p.extension().is_some_and(|x| x == "sh") {
                let o = Command::new("bash").arg("-n").arg(&p).output().expect("bash -n");
                assert!(o.status.success(), "{}: {}", p.display(), String::from_utf8_lossy(&o.stderr));
                n += 1;
            }
        }
        assert!(n > 10);
    }

    fn all_scripts() -> Vec<PathBuf> {
        let read = |d: PathBuf| std::fs::read_dir(d).expect("data/troubleshoot").flatten().map(|e| e.path()).collect::<Vec<_>>();
        let mut v = read(dir());
        v.extend(read(dir().join("lib")));
        v.retain(|p| p.extension().is_some_and(|x| x == "sh"));
        v
    }

    /// The commands of a script line that start with `run` or `awake` and whose failure nobody
    /// looks at: neither `run … || …` nor `if run …`.
    fn unchecked(line: &str) -> bool {
        let t = line.trim();
        if t.starts_with('#') {
            return false;
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        words.iter().enumerate().any(|(i, w)| {
            let starts = i == 0 || matches!(words[i - 1], "do" | "then" | "else" | "{" | "&&" | "||" | "!" | "if" | "while" | "until") || words[i - 1].ends_with([';', ')']);
            let asked = words[..i].iter().rev().take_while(|w| !w.ends_with(';') && !matches!(**w, "then" | "do" | "else")).any(|w| matches!(*w, "if" | "while" | "until"));
            // up to the end of this command
            let end = words[i..].iter().position(|w| w.ends_with(';')).map_or(words.len(), |n| i + n + 1);
            matches!(*w, "run" | "awake") && starts && !asked && !words[i..end].contains(&"||")
        })
    }

    #[test]
    fn unchecked_commands_are_seen() {
        for bad in ["run flatpak repair", "  have x && run y z", "if a; then run b; fi", "for u in $l; do run systemctl restart \"$u\"; done", "iwd) run x ;;", "awake pacman -Syu", "run a; run b || exit 1"] {
            assert!(unchecked(bad), "{bad}");
        }
        for good in ["run a || { say fail x; exit 1; }", "if run a && b; then say done x; fi", "if a; then run b || c; fi", "# run a", "run() {", "while run a; do", "echo run x"] {
            assert!(!unchecked(good), "{good}");
        }
    }

    /// No fix may say "done" after a command whose failure nobody looked at.
    #[test]
    fn every_command_of_a_fix_is_checked() {
        for p in all_scripts() {
            // lib.sh defines run and awake themselves
            if p.file_name().is_some_and(|n| n == "lib.sh") {
                continue;
            }
            let text = std::fs::read_to_string(&p).expect("script");
            for (n, l) in text.lines().enumerate() {
                assert!(!unchecked(l), "{}:{}: the failure of this command is not handled (run … || {{ say fail …; exit 1; }}): {l}", p.display(), n + 1);
            }
        }
    }

    #[test]
    fn risky_fixes_ask_first() {
        let m = Manifest::load().expect("manifest");
        for (t, a) in [("boot", "rebuild"), ("boot", "update-menu"), ("network", "restart"), ("wifi", "reload"), ("bluetooth", "reload"), ("btrfs", "balance"), ("pacman-lock", "remove-lock"), ("keyring", "refresh"), ("packages", "reinstall")] {
            assert!(m.tool(t).and_then(|t| t.action(a)).expect("action").confirm.is_some(), "{t} {a}");
        }
        assert!(m.tool("boot").and_then(|t| t.action("rebuild")).expect("rebuild").on_offer, "only after a finding");
    }

    // ---- the boot repairs, against a fake tree with stub commands (never this PC's own)

    struct Fake {
        root: PathBuf,
        bin: PathBuf,
        _base: crate::scratch::Scratch,
    }

    const KERNEL: &str = "### BEGIN /etc/grub.d/10_linux ###\nmenuentry 'Linux' $menuentry_id_option 'gnulinux-simple-AA' {\n\tlinux /boot/vmlinuz-linux root=x\n}\n### END /etc/grub.d/10_linux ###\n";

    fn windows(on: &str, uuid: &str) -> String {
        format!("### BEGIN /etc/grub.d/30_os-prober ###\nmenuentry 'Windows Boot Manager ({on})' --class windows $menuentry_id_option 'osprober-efi-{uuid}' {{\n\tsearch --no-floppy --fs-uuid --set=root {uuid}\n\tchainloader /EFI/Microsoft/Boot/bootmgfw.efi\n}}\n### END /etc/grub.d/30_os-prober ###\n")
    }

    impl Fake {
        fn new(name: &str) -> Fake {
            use std::os::unix::fs::PermissionsExt;
            let base = crate::scratch::Scratch::new(name);
            let f = Fake { root: base.join("root"), bin: base.join("bin"), _base: base };
            std::fs::create_dir_all(&f.bin).unwrap();
            for (n, t) in [
                ("id", "echo 0"),
                ("systemd-inhibit", "while [[ $1 == --* ]]; do shift; done; exec \"$@\""),
                ("stat", "if [ \"$1\" = -f ]; then echo \"${FAKE_FREE:-9000000000} 1\"; else exec /usr/bin/stat \"$@\"; fi"),
                ("grub-mkconfig", "[ \"$1\" = -o ] || exit 9; echo part > \"$2.new\"; [ -z \"${FAKE_FAIL:-}\" ] || exit 1; cat \"$ANDALUS_TEST_ROOT/new.cfg\" > \"$2\"; rm \"$2.new\""),
                ("grub-script-check", "! grep -q BROKEN \"$1\""),
                // like the real one: also for every preset that says something, silent about the others
                ("mkinitcpio", "cd \"$ANDALUS_TEST_ROOT\"; echo new > boot/initramfs-linux.img; for p in etc/mkinitcpio.d/*.preset; do [ -s \"$p\" ] && . \"./$p\" && echo new > \".$default_image\"; done; [ -z \"${FAKE_FAIL:-}\" ]"),
                ("limine-mkinitcpio", "cd \"$ANDALUS_TEST_ROOT\"; echo new > boot/5dca/linux/initramfs; [ -z \"${FAKE_CONF:-}\" ] || printf \"$FAKE_CONF\" > boot/limine.conf"),
                ("sdboot-manage", "cd \"$ANDALUS_TEST_ROOT/boot/loader/entries\" && rm -f *.conf && printf 'title Linux\\nlinux /vmlinuz-linux\\n' > linux.conf"),
                ("systemctl", "echo \"$*\" >> \"$ANDALUS_TEST_ROOT/log\"; case \"$*\" in *--failed*) cat \"$ANDALUS_TEST_ROOT/failed\" ;; *is-failed*) exit 1 ;; *'show -p ExecStart'*night.service) echo 'ExecStart={ path=/usr/bin/systemctl ; argv[]=/usr/bin/systemctl suspend ; }' ;; esac"),
                ("sleep", ""),
                ("efibootmgr", "exit 1"),
                ("pacman", "exit 1"),
            ] {
                let p = f.bin.join(n);
                std::fs::write(&p, format!("#!/bin/bash\n{t}\n")).unwrap();
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            for (n, t) in [("etc/fstab", ""), ("proc/self/mounts", ""), ("boot/vmlinuz-linux", "k"), ("boot/initramfs-linux.img", "old"), ("usr/lib/modules/6.6/pkgbase", "linux"), ("boot/grub/grub.cfg", KERNEL)] {
                f.write(n, t);
            }
            f
        }

        fn write(&self, path: &str, text: &str) {
            let p = self.root.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        fn read(&self, path: &str) -> String {
            std::fs::read_to_string(self.root.join(path)).unwrap_or_default()
        }

        fn run(&self, script: &str, args: &[&str], env: &[(&str, &str)]) -> (i32, Report) {
            let o = Command::new("/usr/bin/bash")
                .arg(dir().join(script))
                .args(args)
                .env_clear()
                .env("PATH", format!("{}:/usr/bin", self.bin.display()))
                .env("ANDALUS_TEST_ROOT", &self.root)
                .envs(env.iter().copied())
                .stdin(Stdio::null())
                .output()
                .expect("bash");
            (o.status.code().unwrap_or(-1), parse(&String::from_utf8_lossy(&o.stdout)))
        }

        /// grub-menu.sh with this new menu: its exit code, and the first finding
        fn menu(&self, new: &str, env: &[(&str, &str)]) -> (i32, String) {
            self.write("new.cfg", new);
            let (c, r) = self.run("lib/grub-menu.sh", &[], env);
            let left = std::fs::read_dir(self.root.join("boot/grub")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("andalus-new"));
            assert!(!left, "the temporary menu stays behind");
            (c, r.statuses.first().map(|s| s.key.clone()).unwrap_or_default())
        }

        fn backups(&self) -> usize {
            std::fs::read_dir(self.root.join("boot/grub")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("grub.cfg.andalus-backup-")).count()
        }
    }

    #[test]
    fn grub_menu_is_written_whole_or_not_at_all() {
        let f = Fake::new("menu");
        let old = format!("{KERNEL}{}", windows("on /dev/sda1", "WW"));
        f.write("boot/grub/grub.cfg", &old);
        let is = |f: &Fake, t: &str| assert_eq!(f.read("boot/grub/grub.cfg"), t);
        // nothing new; a system lost; errors; cut off; no kernel; the tool fails
        assert_eq!(f.menu(&old, &[]), (3, "grub_menu_same".into()));
        assert_eq!(f.menu(KERNEL, &[]), (4, "grub_would_lose".into()));
        assert_eq!(f.menu(&format!("{KERNEL}{}", windows("on /dev/sda1", "OTHER").replace("sda1", "sdb1")), &[]), (4, "grub_would_lose".into()));
        assert_eq!(f.menu(&format!("{old}BROKEN"), &[]), (1, "grub_menu_failed".into()));
        assert_eq!(f.menu(&format!("{old}### BEGIN /etc/grub.d/40_custom ###\n"), &[]), (1, "grub_menu_failed".into()));
        assert_eq!(f.menu(&windows("on /dev/sda1", "WW"), &[]), (1, "grub_no_entries".into()));
        assert_eq!(f.menu("", &[]), (1, "grub_menu_failed".into()));
        assert_eq!(f.menu(KERNEL, &[("FAKE_FAIL", "1")]), (1, "grub_menu_failed".into()));
        is(&f, &old);
        assert_eq!(f.backups(), 0);
        // the same Windows under another device name is not lost; old backups of ours go, others stay
        for d in ["20200101-000000", "20200102-000000", "20200103-000000", "mine"] {
            f.write(&format!("boot/grub/grub.cfg.andalus-backup-{d}"), d);
        }
        let new = format!("{KERNEL}{}", windows("auf /dev/nvme0n1p1", "WW"));
        assert_eq!(f.menu(&new, &[]), (0, "grub_backup".into()));
        is(&f, &new);
        assert_eq!(f.backups(), 4, "three of ours and the one named otherwise");
        assert_eq!(f.read("boot/grub/grub.cfg.andalus-backup-mine"), "mine");
        assert_eq!(f.read("boot/grub/grub.cfg.andalus-backup-20200101-000000"), "");
        // a separate /boot that is not mounted
        f.write("etc/fstab", "UUID=1 /boot vfat defaults 0 2\n");
        assert_eq!(f.menu(KERNEL, &[]), (5, "boot_not_mounted".into()));
        // GRUB's package updated, the one on the boot disk not
        f.write("proc/self/mounts", "/dev/x /boot vfat rw 0 0\n");
        f.write("usr/lib/grub/i386-pc/modinfo.sh", "grub_version=\"2.14\"\n");
        f.write("boot/grub/i386-pc/modinfo.sh", "grub_version=\"2.06\"\n");
        f.write("new.cfg", &old);
        let (c, r) = f.run("boot.sh", &["update-menu"], &[]);
        assert_eq!((c, r.worst()), (0, Level::Warn));
        assert!(r.statuses.iter().any(|s| s.key == "grub_older" && s.args == ["2.14", "2.06"]));
    }

    #[test]
    fn boot_images_are_rebuilt_only_when_it_is_safe() {
        let f = Fake::new("images");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let rebuild = |env: &[(&str, &str)]| {
            f.write("boot/initramfs-linux.img", "old");
            std::fs::File::options().write(true).open(f.root.join("boot/initramfs-linux.img")).unwrap().set_modified(old).unwrap();
            let (c, r) = f.run("boot.sh", &["rebuild"], env);
            (c, r.statuses.last().map(|s| s.key.clone()).unwrap_or_default(), f.read("boot/initramfs-linux.img").trim().to_string())
        };
        let no = |k: &str| (1, k.to_string(), "old".to_string());
        assert_eq!(rebuild(&[]), (0, "boot_rebuilt".into(), "new".into()));
        assert_eq!(rebuild(&[("FAKE_FAIL", "1")]), no("boot_rebuild_failed_restored"));
        assert_eq!(rebuild(&[("FAKE_FREE", "30000000")]), no("boot_no_space"));
        f.write("var/lib/pacman/db.lck", "");
        assert_eq!(rebuild(&[]), no("lock_busy"));
        std::fs::remove_file(f.root.join("var/lib/pacman/db.lck")).unwrap();
        f.write("etc/fstab", "UUID=1 /boot/efi vfat defaults 0 2\n");
        assert_eq!(rebuild(&[]), no("boot_not_mounted"));
        // an EFI partition mounted by hand does not block
        f.write("etc/fstab", "UUID=1 /boot/efi vfat noauto 0 2\n");
        assert_eq!(rebuild(&[]).0, 0);
        f.write("etc/fstab", "");
        for (k, v) in [("type", "Battery"), ("status", "Discharging"), ("capacity", "39")] {
            f.write(&format!("sys/class/power_supply/BAT0/{k}"), v);
        }
        assert_eq!(rebuild(&[]), no("power_low"));
        // a mouse on 3 % is not the PC's battery
        f.write("sys/class/power_supply/BAT0/scope", "Device");
        assert_eq!(rebuild(&[]).0, 0);
        // offered only after a finding
        let offers = |f: &Fake| f.run("boot.sh", &["check"], &[]).1.offers.contains(&"rebuild".to_string());
        assert!(!offers(&f));
        std::fs::remove_file(f.root.join("boot/initramfs-linux.img")).unwrap();
        assert!(offers(&f));
        // Limine on CachyOS: a folder for each kernel; an empty image is found there too
        std::fs::remove_dir_all(f.root.join("boot/grub")).ok();
        f.write("boot/limine.conf", "");
        f.write("etc/machine-id", "5dca\n");
        f.write("boot/5dca/linux/vmlinuz", "k");
        f.write("boot/5dca/linux/initramfs", "i");
        assert!(!offers(&f));
        f.write("boot/5dca/linux/initramfs", "");
        assert!(offers(&f));
    }

    /// The scripts and the core say the same about pacman's lock.
    #[test]
    fn a_lock_is_removed_only_when_nothing_is_at_work() {
        use crate::lock::{lock_in, Lock};
        let f = Fake::new("pacman-lock");
        let now = std::time::SystemTime::now();
        let ago = |s: u64| now - std::time::Duration::from_secs(s);
        let secs = |t: std::time::SystemTime| t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let file = f.root.join("var/lib/pacman/db.lck");
        f.write("proc/stat", &format!("cpu 1\nbtime {}\n", secs(ago(7200))));
        let check = || f.run("pacman-lock.sh", &["check"], &[]).1;
        assert_eq!((check().statuses[0].key.as_str(), lock_in(&f.root)), ("lock_none", Lock::None));
        // (seconds old, program, its user, what it was told; what it is)
        let long = 3600;
        let all: &[(u64, &str, u32, &str, &str)] = &[
            (60, "", 0, "", "lock_fresh"),
            (long, "", 0, "", "lock_stale"),
            (7260, "", 0, "", "lock_stale"),
            (7260, "packagekitd", 0, "", "lock_stale"),
            (7260, "pacman", 0, "-Syu", "lock_in_use"),
            (long, "pacman", 1000, "-Q", "lock_stale"),
            (long, "pacman", 1000, "-Sy --dbpath /x", "lock_stale"),
            (long, "pacman", 0, "-Qkq", "lock_stale"),
            (long, "pacman", 0, "-S --search x", "lock_stale"),
            (long, "pacman", 0, "-S --needed x", "lock_in_use"),
            (long, "pacman", 0, "--noconfirm -Rns x", "lock_in_use"),
            (long, "paru", 1000, "-Qua", "lock_stale"),
            (long, "paru", 1000, "", "lock_in_use"),
            (long, "packagekitd", 0, "", "lock_in_use"),
            (long, "bash", 0, "", "lock_stale"),
        ];
        for (age, comm, uid, args, want) in all {
            f.write("var/lib/pacman/db.lck", "");
            std::fs::File::options().write(true).open(&file).unwrap().set_modified(ago(*age)).unwrap();
            let _ = std::fs::remove_dir_all(f.root.join("proc/77"));
            if !comm.is_empty() {
                f.write("proc/77/comm", &format!("{comm}\n"));
                f.write("proc/77/status", &format!("Name:\t{comm}\nUid:\t{uid}\t{uid}\t{uid}\t{uid}\nGid:\t0\t0\t0\t0\n"));
                f.write("proc/77/cmdline", &std::iter::once(*comm).chain(args.split_whitespace()).map(|a| format!("{a}\0")).collect::<String>());
            }
            let what = format!("{comm} {args} as {uid}, {age} s");
            let r = check();
            assert_eq!(r.statuses[0].key, *want, "{what}");
            let left = *want == "lock_stale";
            assert_eq!(lock_in(&f.root), if left { Lock::LeftOver } else { Lock::AtWork }, "{what}");
            assert_eq!(r.offers.len(), usize::from(left), "{what}");
            // what needs the packages says which of the two it is
            let (c, r) = f.run("boot.sh", &["rebuild"], &[]);
            assert_eq!((c, r.statuses.last().unwrap().key.as_str()), (1, if left { "lock_left" } else { "lock_busy" }), "{what}");
            let (c, r) = f.run("pacman-lock.sh", &["remove-lock"], &[]);
            assert_eq!((c, file.exists(), r.statuses[0].key.as_str()), if left { (0, false, "lock_removed") } else { (1, true, *want) }, "{what}");
        }
        // from the future: the clock was changed, and nothing is known
        std::fs::write(&file, "").unwrap();
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(now + std::time::Duration::from_secs(9000)).unwrap();
        std::fs::remove_dir_all(f.root.join("proc/77")).unwrap();
        assert_eq!((check().statuses[0].key.as_str(), lock_in(&f.root)), ("lock_fresh", Lock::AtWork));
        // a program that has it open
        f.write("proc/78/comm", "shelly\n");
        std::fs::create_dir_all(f.root.join("proc/78/fd")).unwrap();
        std::os::unix::fs::symlink(&file, f.root.join("proc/78/fd/3")).unwrap();
        assert_eq!((check().statuses[0].args.clone(), lock_in(&f.root)), (vec!["shelly".to_string()], Lock::AtWork));
    }

    #[test]
    fn a_rebuild_that_leaves_a_kernel_out_is_no_success() {
        let f = Fake::new("left-out");
        f.write("usr/lib/modules/6.1/pkgbase", "linux-lts");
        f.write("usr/lib/modules/6.1/vmlinuz", "k");
        f.write("boot/vmlinuz-linux-lts", "k");
        let keys = |action: &str, env: &[(&str, &str)]| {
            let (c, r) = f.run("boot.sh", &[action], env);
            (c, r.statuses.iter().map(|s| format!("{} {}", s.key, s.args.first().cloned().unwrap_or_default()).trim().to_string()).collect::<Vec<_>>())
        };
        // no preset and no template: mkinitcpio says nothing about it
        assert_eq!(keys("rebuild", &[]), (1, vec!["boot_no_initramfs linux-lts".to_string(), "boot_kernel_unsafe linux-lts".into()]));
        // meanwhile no menu may be written, nor offered
        assert_eq!(keys("update-menu", &[]), (1, vec!["boot_no_initramfs linux-lts".to_string()]));
        let r = f.run("boot.sh", &["check"], &[]).1;
        assert_eq!(r.offers, ["rebuild"]);
        // an empty preset, and an image from before: not made again
        f.write("etc/mkinitcpio.d/linux-lts.preset", "");
        f.write("boot/initramfs-linux-lts.img", "old");
        let past = std::time::SystemTime::now() - std::time::Duration::from_secs(30);
        std::fs::File::options().write(true).open(f.root.join("boot/initramfs-linux-lts.img")).unwrap().set_modified(past).unwrap();
        assert_eq!(keys("rebuild", &[]), (1, vec!["boot_kernel_unsafe linux-lts".to_string()]));
        assert_eq!(f.read("boot/initramfs-linux-lts.img"), "old");
        // the preset is made from the template, with the kernel it names
        std::fs::remove_file(f.root.join("etc/mkinitcpio.d/linux-lts.preset")).unwrap();
        std::fs::remove_file(f.root.join("boot/vmlinuz-linux-lts")).unwrap();
        f.write("usr/share/mkinitcpio/hook.preset", "ALL_kver=\"/boot/vmlinuz-%PKGBASE%\"\nPRESETS=('default')\ndefault_image=\"/boot/initramfs-%PKGBASE%.img\"\n");
        assert_eq!(keys("rebuild", &[]), (0, vec!["boot_rebuilt".to_string()]));
        assert!(f.read("etc/mkinitcpio.d/linux-lts.preset").contains("/boot/initramfs-linux-lts.img"));
        assert_eq!((f.read("boot/initramfs-linux-lts.img"), f.read("boot/vmlinuz-linux-lts")), ("new\n".into(), "k".into()));
    }

    #[test]
    fn limine_and_systemd_boot_keep_their_entries() {
        let f = Fake::new("limine");
        std::fs::remove_dir_all(f.root.join("boot/grub")).unwrap();
        let ours = "/CachyOS\\n//linux\\nprotocol: linux\\npath: boot():/5dca/linux/vmlinuz#ab12\\n";
        let conf = ours.replace("\\n", "\n");
        f.write("etc/machine-id", "5dca\n");
        for x in ["vmlinuz", "initramfs"] {
            f.write(&format!("boot/5dca/linux/{x}"), "k");
        }
        f.write("boot/limine.conf", &format!("{conf}//linux-old\nprotocol: linux\npath: boot():/5dca/linux-old/vmlinuz#ff\n/Windows\nprotocol: efi\npath: boot():/EFI/Microsoft/Boot/bootmgfw.efi\n"));
        let run = |a: &str, env: &[(&str, &str)]| {
            let (c, r) = f.run("boot.sh", &[a], env);
            (c, r.statuses.first().cloned().expect("a finding"))
        };
        let (c, s) = run("rebuild", &[]);
        assert_eq!((c, s.key.as_str()), (0, "boot_rebuilt"));
        // an old kernel of ours may go, Windows may not go unsaid; the copy stays
        let (c, s) = run("update-menu", &[("FAKE_CONF", ours)]);
        assert_eq!((c, s.key.as_str(), s.args[0].as_str()), (1, "boot_menu_lost", "Windows"));
        assert!(f.read(&format!("{}/1.conf", s.args[1].trim_start_matches('/'))).contains("Windows"));
        // a kernel without its folder is not rebuilt; one without its image stops the menu
        f.write("usr/lib/modules/6.1/pkgbase", "linux-lts");
        assert_eq!(run("rebuild", &[]).1.args, ["linux-lts"]);
        f.write("boot/5dca/linux/initramfs", "");
        assert_eq!(run("update-menu", &[]).1.key, "boot_no_initramfs");

        // systemd-boot: an entry whose file is still there comes back, a dead one does not
        let f = Fake::new("sdboot");
        std::fs::remove_dir_all(f.root.join("boot/grub")).unwrap();
        f.write("boot/EFI/tool.efi", "x");
        for (n, t) in [("linux", "title Linux\nlinux /vmlinuz-linux\n"), ("tool", "title My tool\nefi /EFI/tool.efi\n"), ("dead", "title Dead\nefi /EFI/gone.efi\n")] {
            f.write(&format!("boot/loader/entries/{n}.conf"), t);
        }
        let (c, r) = f.run("boot.sh", &["update-menu"], &[]);
        assert_eq!((c, r.statuses[0].key.as_str(), r.statuses[0].args[0].as_str()), (0, "boot_entries_back", "My tool"));
        assert!(f.read("boot/loader/entries/tool.conf").contains("tool.efi"));
        assert_eq!(f.read("boot/loader/entries/dead.conf"), "");
    }

    #[test]
    fn a_grub_menu_keeps_boot_images_and_lets_removed_systems_go() {
        let f = Fake::new("initrd");
        let with = |i: &str| KERNEL.replace("root=x\n", &format!("root=x\n{i}"));
        let old = with("\tinitrd /boot/amd-ucode.img /boot/initramfs-linux.img\n");
        f.write("boot/grub/grub.cfg", &old);
        assert_eq!(f.menu(&with("\tinitrd /boot/amd-ucode.img\n"), &[]), (1, "grub_no_initrd".into()), "microcode is no boot image");
        assert_eq!(f.menu(KERNEL, &[]), (1, "grub_no_initrd".into()));
        assert_eq!(f.read("boot/grub/grub.cfg"), old);
        // Windows: refused while its disk is there or nothing is known, let go when it is not
        let win = format!("{old}{}", windows("on /dev/sda1", "AB-12"));
        f.write("boot/grub/grub.cfg", &win);
        assert_eq!(f.menu(&old, &[]).0, 4);
        f.write("dev/disk/by-uuid/ab-12", "");
        assert_eq!(f.menu(&old, &[]).0, 4);
        std::fs::remove_file(f.root.join("dev/disk/by-uuid/ab-12")).unwrap();
        f.write("dev/disk/by-uuid/other", "");
        // a locked disk only looks gone
        f.write("boot/grub/grub.cfg", &win.replace("\tsearch", "\tcryptomount -u 77\n\tsearch"));
        assert_eq!(f.menu(&old, &[]).0, 4);
        f.write("boot/grub/grub.cfg", &win);
        let (c, r) = f.run("lib/grub-menu.sh", &[], &[]);
        assert_eq!(c, 0);
        assert!(r.statuses.iter().any(|s| s.key == "grub_gone" && s.args[0].starts_with("Windows")));
        assert_eq!(f.read("boot/grub/grub.cfg"), old);
    }

    #[test]
    fn an_unmounted_boot_is_never_written_to() {
        let f = Fake::new("noauto");
        let code = |options: &str| {
            f.write("etc/fstab", &format!("UUID=1 /boot vfat {options} 0 2\n"));
            f.menu(KERNEL, &[]).0
        };
        // kernels go there: also when it is mounted by hand
        assert_eq!(code("rw,noauto"), 5);
        assert_eq!(code("noauto,x-systemd.automount"), 5);
        assert_eq!(code("rw,nofail"), 5);
    }

    #[test]
    fn a_retry_never_starts_sleep_or_shutdown() {
        let f = Fake::new("units");
        let started = |f: &Fake| f.read("log").lines().filter(|l| l.contains("start ")).map(str::to_string).collect::<Vec<_>>();
        let risky = "systemd-suspend.service systemd-hibernate.service systemd-hybrid-sleep.service systemd-suspend-then-hibernate.service nvidia-suspend.service nvidia-hibernate.service nvidia-resume.service systemd-poweroff.service systemd-reboot.service systemd-halt.service systemd-kexec.service systemd-soft-reboot.service plymouth-poweroff.service systemd-fsck-root.service systemd-cryptsetup@x.service systemd-boot-update.service run-1.scope night.service";
        f.write("failed", &risky.replace(' ', "\n"));
        let r = f.run("failed-units.sh", &["check"], &[]).1;
        assert!(r.offers.is_empty(), "{:?}", r.offers);
        for a in ["retry", "retry-user"] {
            assert_eq!(f.run("failed-units.sh", &[a], &[]).0, 0);
        }
        assert_eq!(started(&f), Vec::<String>::new());
        assert_eq!(f.read("log").matches("reset-failed").count(), 2 * risky.split(' ').count());
        f.write("failed", "systemd-suspend.service\ncups.service\n");
        assert!(f.run("failed-units.sh", &["check"], &[]).1.offers.contains(&"retry".to_string()));
        assert_eq!(f.run("failed-units.sh", &["retry"], &[]).0, 0);
        assert_eq!(started(&f), ["restart cups.service"]);
    }

    /// Only what is certainly left over goes: not what is open, new, a git project, a socket, a lock.
    #[test]
    fn temporary_files_in_use_stay() {
        let f = Fake::new("temp");
        // the real df, find and awk; a made-up "tmpfs"
        f.write("proc/self/mounts", "tmpfs /tmp tmpfs rw 0 0\n");
        f.write("proc/meminfo", "MemTotal: 1000 kB\n");
        for p in ["old/a/b", "old name/x", "run-11/x", "run-12/x", "open/file", "given/x", "work/.git/HEAD", "app.lock", ".X0-lock", "ssh-abc/x"] {
            f.write(&format!("tmp/{p}"), "x");
        }
        f.write("tmp/new/x", "x");
        // inside a folder in use: marked caches go, but not one in use, a changed one, a false mark
        // or what lies beside them
        let tag = "Signature: 8a477f597d28d172789f06886806bc55\n# made by a test\n";
        for p in ["idle", "idle/inner", "my idle", "used", "changed", "gitty"] {
            f.write(&format!("tmp/busy/{p}/CACHEDIR.TAG"), tag);
        }
        f.write("tmp/busy/false/CACHEDIR.TAG", "something else");
        f.write("tmp/busy/work.txt", "x");
        f.write("tmp/busy/gitty/.git/HEAD", "x");
        f.write("tmp/busy/changed/x", "x");
        f.write("tmp/old/cache/CACHEDIR.TAG", tag);
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(f.root.join("tmp/new/x")).unwrap().set_modified(later).unwrap();
        std::fs::File::options().write(true).open(f.root.join("tmp/busy/changed/x")).unwrap().set_modified(later).unwrap();
        let _sock = std::os::unix::net::UnixListener::bind(f.root.join("tmp/sock")).ok();
        std::os::unix::fs::symlink(f.root.join("boot"), f.root.join("tmp/link")).unwrap();
        // one program holds a file open, another was only told a path
        let file = std::fs::File::open(f.root.join("tmp/open/file")).unwrap();
        let mut told = Command::new("/usr/bin/sleep").arg("60").env("SOME_DIR", f.root.join("tmp/given")).env("OTHER", f.root.join("tmp/busy/used/deep")).stdin(Stdio::from(file)).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        // (a change time cannot be made up: here a "day" lies four minutes ahead and an "hour" ten seconds)
        let env = [("ANDALUS_TEST_DAY", "-240")];
        let (c, r) = f.run("temp-files.sh", &["check"], &env);
        assert_eq!(c, 0, "{:?}", r.raw);
        let mut items: Vec<&str> = r.items_for("clean").iter().map(|i| i.text.as_str()).collect();
        items.sort();
        assert_eq!(items, ["/tmp/busy/idle", "/tmp/busy/my idle", "/tmp/link", "/tmp/old", "/tmp/old name", "/tmp/run-*"], "{:?}", r.raw);
        // nothing is old enough on an ordinary day
        let (_, r) = f.run("temp-files.sh", &["check"], &[]);
        assert!(r.offers.iter().all(|o| o != "clean"), "{:?}", r.items);
        let (c, r) = f.run("temp-files.sh", &["clean"], &env);
        let _ = told.kill();
        let _ = told.wait();
        assert_eq!((c, r.worst()), (0, Level::Done), "{:?}", r.raw);
        let mut left: Vec<String> = std::fs::read_dir(f.root.join("tmp")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n != "sock").collect();
        left.sort();
        assert_eq!(left, [".X0-lock", "app.lock", "busy", "given", "new", "open", "ssh-abc", "work"]);
        let mut left: Vec<String> = std::fs::read_dir(f.root.join("tmp/busy")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["changed", "false", "gitty", "used", "work.txt"]);
        assert!(f.root.join("boot/vmlinuz-linux").exists(), "a link goes, not what it leads to");
        // nobody uses anything any more
        let (_, r) = f.run("temp-files.sh", &["check"], &env);
        let mut items: Vec<&str> = r.items_for("clean").iter().map(|i| i.text.as_str()).collect();
        items.sort();
        assert_eq!(items, ["/tmp/busy/used", "/tmp/given", "/tmp/open"], "{:?}", r.raw);
    }
}
