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
//! - `@offer <action>`: a fix that applies to what was found;
//! - `@item <action> <text> [detail]`: what that action would remove or install (the
//!   confirmation lists it; for package actions the text is the package name).
use crate::l10n::Lang;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// A text in both languages.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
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
    /// install the packages that `check` listed as items (a full update first: never a partial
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
        let m: Manifest = toml::from_str(text).map_err(|e| format!("troubleshoot manifest: {e}"))?;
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
    let o = Command::new("bash")
        .arg(&p)
        .arg(arg)
        .env("LC_ALL", "C.UTF-8")
        .env("ANDALUS_TROUBLESHOOT", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("bash: {e}"))?;
    let mut text = String::from_utf8_lossy(&o.stdout).to_string();
    let err = String::from_utf8_lossy(&o.stderr);
    if !err.trim().is_empty() {
        text.push('\n');
        text.push_str(&err);
    }
    Ok((o.status.code().unwrap_or(1), parse(&text)))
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
        let lib = std::fs::read_to_string(dir().join("lib.sh")).expect("lib.sh");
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
        for e in std::fs::read_dir(dir()).expect("data/troubleshoot").flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "sh") {
                let o = Command::new("bash").arg("-n").arg(&p).output().expect("bash -n");
                assert!(o.status.success(), "{}: {}", p.display(), String::from_utf8_lossy(&o.stderr));
                n += 1;
            }
        }
        assert!(n > 10);
    }
}
