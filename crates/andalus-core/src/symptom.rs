//! What a person sees ("no sound", "the laptop does not wake up"), what is looked at for it and what
//! helps, in order (data/troubleshoot/symptoms.toml); and how a sentence typed in everyday words
//! finds it (data/troubleshoot/words.toml). Nothing is run from here.
//!
//! The words are kept by meaning, not by sentence: "الصوت ما يشتغل" says *sound* and *dead*, and so do
//! "no audio" and "معنديش الصوت". A symptom lists the meanings that together point to it. When a thing
//! is named, it counts more than how badly it does: "the update hung" is about the update.
use crate::trouble::{Level, Manifest, Report, Status, L};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

/// A symptom needs so many points before it is shown.
const ENOUGH: f32 = 2.4;
/// A symptom's own word counts as much as two meanings.
const OWN: f32 = 4.0;
/// What each thing that was said and is not part of the symptom takes away, as a share of its weight.
const LEFT_OUT: f32 = 0.5;

/// What stays after a step.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Undo {
    /// nothing stays changed
    #[default]
    None,
    /// one press back
    Back,
    /// a copy of the old is kept
    Kept,
    /// something is deleted
    Gone,
    /// packages change
    Update,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// `tool.action`, or one of [`OTHERS`]
    #[serde(default, rename = "do")]
    pub run: Option<String>,
    /// the findings it answers
    #[serde(default)]
    pub when: Vec<String>,
    /// of a test: the step that comes next when it went well
    #[serde(default)]
    pub yes: Option<String>,
    /// `tool.action` that takes it back
    #[serde(default)]
    pub back: Option<String>,
    /// a hands-on test
    #[serde(default)]
    pub test: Option<String>,
    /// a part of the app, `part` or `part:place`
    #[serde(default)]
    pub go: Option<String>,
    /// something the person does
    #[serde(default)]
    pub tell: bool,
    #[serde(default)]
    pub undo: Undo,
    pub en: String,
    pub ar: String,
    #[serde(default)]
    pub why: Option<L>,
}

impl Step {
    pub fn name(&self) -> L {
        L { en: self.en.clone(), ar: self.ar.clone() }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    #[serde(default)]
    pub en: Vec<String>,
    #[serde(default)]
    pub ar: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Symptom {
    pub id: String,
    /// a group of the manifest
    pub thing: String,
    pub name: L,
    /// one sentence more, for those that stand large on the page
    #[serde(default)]
    pub what: Option<L>,
    /// only on a PC that has it
    #[serde(default)]
    pub needs: Option<String>,
    #[serde(default)]
    pub say: Vec<String>,
    #[serde(default)]
    pub words: Words,
    /// checks; `net:` in front: it uses the internet
    #[serde(default)]
    pub look: Vec<String>,
    pub steps: Vec<String>,
    #[serde(default)]
    pub near: Vec<String>,
    /// comes and goes: the PC knows the most right after it happened
    #[serde(default)]
    pub fleeting: bool,
}

impl Symptom {
    /// The tools that look, and whether each uses the internet.
    pub fn looks(&self) -> impl Iterator<Item = (&str, bool)> {
        self.look.iter().map(|l| l.strip_prefix("net:").map_or((l.as_str(), false), |t| (t, true)))
    }

    /// The steps, and whether each needs a finding to be there at all.
    pub fn all_steps(&self) -> impl Iterator<Item = (&str, bool)> {
        self.steps.iter().map(|x| x.strip_suffix('?').map_or((x.as_str(), false), |x| (x, true)))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Symptoms {
    pub symptom: Vec<Symptom>,
    pub step: BTreeMap<String, Step>,
}

/// What a step may do that is not an action of a tool: other pages of the app do these.
pub const OTHERS: [&str; 10] = ["app.start", "update.everything", "undo.before-update", "games.does-not-start", "sound.output", "sound.bt-best", "network.portal", "speed.mode", "undo.start-sheet", "restart"];

/// What a symptom may need.
pub const NEEDS: [&str; 5] = ["battery", "wifi", "bluetooth", "games", "wake"];

fn read(name: &str) -> Result<String, String> {
    let p = crate::trouble::dir().join(name);
    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
}

impl Symptoms {
    pub fn parse(text: &str) -> Result<Symptoms, String> {
        crate::data::parse_toml(text, "troubleshoot/symptoms.toml")
    }

    pub fn load() -> Result<Symptoms, String> {
        Symptoms::parse(&read("symptoms.toml")?)
    }

    pub fn get(&self, id: &str) -> Option<&Symptom> {
        self.symptom.iter().find(|s| s.id == id)
    }

    /// The symptom behind an address: its own id, a tool's or a group's (the links of older versions).
    pub fn at(&self, address: &str) -> Option<&Symptom> {
        let does = |s: &Symptom| s.all_steps().filter_map(|(x, _)| self.step.get(x)?.run.as_deref()?.split_once('.')).any(|(t, _)| t == address);
        self.get(address)
            .or_else(|| self.symptom.iter().find(|s| s.looks().any(|(t, _)| t == address)))
            .or_else(|| self.symptom.iter().find(|s| does(s)))
            .or_else(|| self.symptom.iter().find(|s| s.thing == address))
    }

    /// Everything that is named is there, and every tool of the manifest belongs to a symptom.
    pub fn check(&self, m: &Manifest) -> Result<(), String> {
        let mut seen = HashSet::new();
        let mut used = BTreeSet::new();
        for s in &self.symptom {
            let bad = |what: &str, x: &str| Err(format!("symptom {}: {what} {x:?}", s.id));
            if !crate::trouble::valid_id(&s.id) || !seen.insert(&s.id) {
                return bad("bad or repeated id", &s.id);
            }
            if !m.group.iter().any(|g| g.id == s.thing) {
                return bad("unknown thing", &s.thing);
            }
            if let Some(n) = s.needs.as_deref().filter(|n| !NEEDS.contains(n)) {
                return bad("unknown need", n);
            }
            if let Some((t, _)) = s.looks().find(|(t, _)| m.tool(t).is_none()) {
                return bad("unknown tool", t);
            }
            if let Some((t, _)) = s.looks().find(|(t, net)| !net && m.tool(t).is_some_and(|t| t.net)) {
                return bad("without net: in front,", t);
            }
            if let Some(n) = s.near.iter().find(|n| **n == s.id || self.get(n).is_none()) {
                return bad("unknown neighbour", n);
            }
            if s.steps.is_empty() || s.look.is_empty() {
                return bad("nothing to look at or to do for", &s.id);
            }
            for (x, _) in s.all_steps() {
                if !self.step.contains_key(x) {
                    return bad("unknown step", x);
                }
                used.insert(x);
            }
        }
        for (id, s) in &self.step {
            if !used.contains(id.as_str()) {
                return Err(format!("step {id} is used by no symptom"));
            }
            if s.yes.as_ref().is_some_and(|y| s.test.is_none() || !self.step.contains_key(y)) {
                return Err(format!("step {id}: \"yes\" is for a test and names a step"));
            }
            if let Some(k) = s.when.iter().find(|k| !m.msg.contains_key(*k)) {
                return Err(format!("step {id}: unknown finding {k}"));
            }
            if [s.run.is_some(), s.test.is_some(), s.go.is_some(), s.tell].iter().filter(|x| **x).count() != 1 {
                return Err(format!("step {id} needs one of do, test, go and tell"));
            }
            if let Some(d) = s.run.as_deref().filter(|d| !OTHERS.contains(d)) {
                let Some(a) = d.split_once('.').and_then(|(t, a)| m.tool(t)?.action(a)) else {
                    return Err(format!("step {id}: unknown action {d}"));
                };
                if s.back.as_deref().is_some_and(|b| b.split_once('.').and_then(|(t, a)| m.tool(t)?.action(a)).is_none()) {
                    return Err(format!("step {id}: unknown way back"));
                }
                // (three dots promise a question, and a question needs them)
                if a.confirm.is_some() != s.en.ends_with('…') || s.en.ends_with('…') != s.ar.ends_with('…') {
                    return Err(format!("step {id}: {d} asks first, or does not, and the name says otherwise"));
                }
            }
        }
        match m.tool.iter().find(|t| self.symptom.iter().all(|s| s.looks().all(|(l, _)| l != t.id)) && !self.symptom.iter().flat_map(|s| s.all_steps()).filter_map(|(x, _)| self.step.get(x)?.run.as_deref()?.split_once('.')).any(|(x, _)| x == t.id)) {
            Some(t) => Err(format!("tool {} belongs to no symptom", t.id)),
            None => Ok(()),
        }
    }
}

// ------------------------------------------------------------------------------- one visit

/// A step of a visit, and the finding it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Next {
    pub step: String,
    pub found: Option<Status>,
}

/// The ten that most people come with: they stand large on the page, always in this order (a list that
/// moves cannot be learnt). What a PC cannot have is replaced from the second list.
const TEN: [&str; 10] = ["no-sound", "no-internet", "game-start", "game-slow", "update-fails", "app-crash", "slow-pc", "freeze", "no-wake", "black-flicker"];
const INSTEAD: [&str; 6] = ["battery", "wifi", "printer", "bt-pair", "keyboard", "disk-full"];

/// What this PC has of [`NEEDS`]. Reads a few files.
pub fn has(root: &Path) -> BTreeSet<&'static str> {
    let dir = |p: &str| std::fs::read_dir(root.join(p)).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let text = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let mut v = BTreeSet::new();
    // (a mouse has a battery too: that one is "Device")
    if dir("sys/class/power_supply").iter().any(|p| text(&p.join("type")).trim() == "Battery" && text(&p.join("scope")).trim() != "Device") {
        v.insert("battery");
    }
    if dir("sys/class/net").iter().any(|p| p.join("wireless").exists()) {
        v.insert("wifi");
    }
    if !dir("sys/class/bluetooth").is_empty() {
        v.insert("bluetooth");
    }
    let menu = ["steam", "net.lutris.Lutris", "com.valvesoftware.Steam", "com.heroicgameslauncher.hgl", "heroic", "heroic-games-launcher"];
    if ["usr/share/applications", "var/lib/flatpak/exports/share/applications"].iter().any(|d| menu.iter().any(|m| root.join(d).join(format!("{m}.desktop")).exists())) {
        v.insert("games");
    }
    let virt = text(&root.join("proc/cpuinfo")).lines().find(|l| l.starts_with("flags")).is_some_and(|l| l.split(' ').any(|f| f == "hypervisor"));
    if !virt && text(&root.join("sys/power/state")).split_whitespace().any(|w| w == "mem") {
        v.insert("wake");
    }
    v
}

impl Symptoms {
    /// Can this PC have it? `fits`: is that tool for this PC?
    pub fn possible(&self, s: &Symptom, has: &BTreeSet<&str>, fits: &dyn Fn(&str) -> bool) -> bool {
        s.needs.as_deref().is_none_or(|n| has.contains(n)) && s.looks().any(|(t, _)| fits(t))
    }

    /// The ten for this PC.
    pub fn ten(&self, has: &BTreeSet<&str>, fits: &dyn Fn(&str) -> bool) -> Vec<&Symptom> {
        let can = |id: &str| self.get(id).filter(|s| self.possible(s, has, fits));
        let mut other = INSTEAD.iter().filter_map(|id| can(id));
        TEN.iter().filter_map(|id| can(id).or_else(|| other.next())).collect()
    }

    /// The tools a visit asks, in order, and whether each uses the internet: those that look, then those
    /// whose repairs stand only where they are needed.
    pub fn asks<'a>(&'a self, s: &'a Symptom, m: &'a Manifest) -> Vec<(&'a str, bool)> {
        let mut v: Vec<(&str, bool)> = s.looks().collect();
        for (x, _) in s.all_steps() {
            let Some((t, a)) = self.step.get(x).and_then(|x| x.run.as_deref()).and_then(|r| r.split_once('.')) else { continue };
            if m.tool(t).and_then(|t| t.action(a)).is_some_and(|a| a.on_offer) && !v.iter().any(|(x, _)| *x == t) {
                v.push((t, m.tool(t).is_some_and(|t| t.net)));
            }
        }
        v
    }

    /// What to do, one after the other: what answers a finding first (the worst before), then the rest
    /// from easy to thorough. What is not needed is not there.
    pub fn plan(&self, s: &Symptom, m: &Manifest, fits: &dyn Fn(&str) -> bool, seen: &BTreeMap<String, Report>) -> Vec<Next> {
        let mut v = vec![];
        // (what another trouble's tool says is not said here)
        let mine: BTreeSet<&str> = self.asks(s, m).into_iter().map(|x| x.0).collect();
        let seen: BTreeMap<&str, &Report> = seen.iter().filter(|(t, _)| mine.contains(t.as_str())).map(|(t, r)| (t.as_str(), r)).collect();
        for (id, only) in s.all_steps() {
            let Some(x) = self.step.get(id) else { continue };
            let found = seen.values().flat_map(|r| &r.statuses).filter(|f| x.when.contains(&f.key)).max_by_key(|f| f.level).cloned();
            let named = seen.values().any(|r| r.offers.iter().any(|o| o == id));
            if only && found.is_none() && !named {
                continue;
            }
            if let Some((t, a)) = x.run.as_deref().filter(|r| !OTHERS.contains(r)).and_then(|r| r.split_once('.')) {
                let offered = seen.get(t).is_some_and(|r| r.offers.iter().any(|o| o == a));
                if !fits(t) || m.tool(t).and_then(|t| t.action(a)).is_none_or(|a| a.on_offer && !offered) {
                    continue;
                }
            }
            v.push(Next { step: id.into(), found });
        }
        v.sort_by_key(|n| std::cmp::Reverse(n.found.as_ref().map(|f| f.level)));
        v
    }

    /// The worst that was found for this trouble: what a step answers first; else what its own tool
    /// says and no step of any trouble answers ("it did not come back from sleep").
    pub fn finding(&self, s: &Symptom, plan: &[Next], seen: &BTreeMap<String, Report>) -> Option<Status> {
        let bad = |f: &&Status| f.level >= Level::Warn;
        let own = || {
            let (t, _) = s.looks().next()?;
            seen.get(t)?.statuses.iter().filter(bad).filter(|f| !self.step.values().any(|x| x.when.contains(&f.key))).max_by_key(|f| f.level)
        };
        plan.iter().filter_map(|n| n.found.as_ref()).filter(bad).max_by_key(|f| f.level).or_else(own).cloned()
    }
}

// ----------------------------------------------------------------------------------- the words

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Meaning {
    #[serde(default = "two")]
    weight: f32,
    #[serde(default)]
    thing: bool,
    #[serde(default)]
    fault: bool,
    #[serde(default)]
    broken: bool,
    #[serde(default)]
    en: Vec<String>,
    #[serde(default)]
    ar: Vec<String>,
    #[serde(default)]
    gulf: Vec<String>,
    #[serde(default)]
    egy: Vec<String>,
    #[serde(default)]
    lev: Vec<String>,
    #[serde(default)]
    mag: Vec<String>,
}

fn two() -> f32 {
    2.0
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Dictionary {
    meaning: BTreeMap<String, Meaning>,
}

type Word = Vec<char>;

/// The words of a text in one spelling: small letters, the Arabic letters people type either way made
/// one, no vowel signs, "doesn't" as "doesnt".
pub fn words(text: &str) -> Vec<String> {
    let mut v = vec![];
    let mut w = String::new();
    let mut it = text.chars().flat_map(char::to_lowercase).peekable();
    while let Some(c) = it.next() {
        let c = match c {
            '\'' | '’' | '´' | '`' | '\u{064B}'..='\u{0652}' | '\u{0640}' | '\u{0670}' | '\u{200E}' | '\u{200F}' | '\u{2066}'..='\u{2069}' => continue,
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' | 'ئ' => 'ي',
            'ة' => 'ه',
            'ؤ' => 'و',
            // (2.5 is one word)
            '.' | ',' if w.ends_with(|c: char| c.is_ascii_digit()) && it.peek().is_some_and(char::is_ascii_digit) => {
                w.push('.');
                continue;
            }
            c => c,
        };
        if c.is_alphanumeric() {
            w.push(c);
        } else if !w.is_empty() {
            v.push(std::mem::take(&mut w));
        }
    }
    if !w.is_empty() {
        v.push(w);
    }
    v
}

/// Without the article and what is written together with it.
fn bare(w: &[char]) -> &[char] {
    for p in ["وبال", "وعال", "ولل", "فلل", "وال", "بال", "عال", "فال", "كال", "لل", "ال"] {
        let n = p.chars().count();
        if w.len() >= n + 2 && p.chars().eq(w[..n].iter().copied()) {
            return &w[n..];
        }
    }
    w
}

/// Is it this word, with or without what is written together with it (بالطابعة, وطابعه, لطابعه)?
fn is(w: &[char], q: &[char]) -> bool {
    w == q || bare(w) == q || w.len() > 3 && matches!(w[0], 'و' | 'ب' | 'ف' | 'ل' | 'ك') && (&w[1..] == q || bare(&w[1..]) == q)
}

/// Are they the same but for so many slips of the finger (a letter changed, missing, too many, or two
/// swapped)?
fn slip(a: &[char], b: &[char], most: usize) -> bool {
    if a.len().abs_diff(b.len()) > most {
        return false;
    }
    let (mut before, mut last): (Vec<usize>, Vec<usize>) = (vec![], (0..=b.len()).collect());
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let mut v = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(before[j - 2] + 1);
            }
            row.push(v);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()] <= most
}

/// Of a stem of three letters also "who does it" and "what it was done to": قطع, قاطع, مقطوع.
fn stem_or_part(w: &[char], s: &[char]) -> bool {
    stem(w, s) || matches!(s, [a, b, c] if w[0] != 'م' && stem(w, &[*a, 'ا', *b, *c]) || stem(w, &['م', *a, *b, 'و', *c]))
}

/// Words for a stretch of time that one waits.
const SPAN: [&str; 7] = ["minute", "minutes", "min", "mins", "دقيقه", "دقيقتين", "دقايق"];
/// "after five minutes" is when, not how long.
const WHEN: [&str; 14] = ["after", "every", "within", "last", "past", "for", "in", "بعد", "كل", "خلال", "اخر", "قبل", "بين", "ago"];

/// "it takes 5 minutes", "ياخذ خمس دقايق": so long is slow.
fn takes_long(t: &[Word]) -> bool {
    let is = |w: &Word, l: &[&str]| l.iter().any(|x| x.chars().eq(bare(w).iter().copied()));
    (0..t.len()).any(|i| is(&t[i], &SPAN) && !t[i.saturating_sub(3)..i].iter().chain(t.get(i + 1)).any(|w| is(w, &WHEN)))
}

/// An Arabic stem with what people put before and after it.
fn stem(w: &[char], stem: &[char]) -> bool {
    (0..=4).any(|n| {
        let Some(after) = w.get(n..).and_then(|r| r.strip_prefix(stem)) else { return false };
        let (first, rest) = w[..n].split_at(usize::from(n > 0 && matches!(w[0], 'و' | 'ف')));
        let front = |r: &[char]| r.len() <= 3 && r.iter().all(|c| "اتيبكنمهعس".contains(*c));
        (front(rest) || first.is_empty() && front(&w[..n])) && after.len() <= 4 && after.iter().all(|c| "اوهتيشنكم".contains(*c))
    })
}

#[derive(Debug)]
enum Form {
    Row(Vec<Word>),
    Begins(Word),
    Stem(Word),
}

#[derive(Debug)]
struct Entry {
    form: Form,
    /// only behind a "not" (true), only without one (false)
    not: Option<bool>,
}

const NOT: [&str; 24] = ["لا", "ما", "لم", "لن", "مش", "مو", "مب", "موش", "ولا", "وما", "ومش", "ومو", "not", "wont", "dont", "doesnt", "cant", "cannot", "didnt", "never", "no", "isnt", "refuses", "refuse"];

/// ما تطفيش, مبيطفيش: the "not" that is part of the word.
fn not_inside(w: &[char]) -> bool {
    w.len() >= 5 && w[0] == 'م' && "ابيتن".contains(w[1]) && w[w.len() - 1] == 'ش'
}

fn negated(t: &[Word], i: usize) -> bool {
    t[i.saturating_sub(3)..i].iter().any(|w| NOT.iter().any(|n| n.chars().eq(w.iter().copied()))) || not_inside(&t[i])
}

impl Entry {
    fn new(e: &str) -> Entry {
        let (not, e) = match (e.strip_prefix("no "), e.strip_prefix("yes ")) {
            (Some(r), _) => (Some(true), r),
            (_, Some(r)) => (Some(false), r),
            _ => (None, e),
        };
        let row = |e: &str| -> Vec<Word> { words(e).iter().map(|w| w.chars().collect()).collect() };
        let one = |e: &str| row(e).concat();
        let form = match (e.strip_prefix('~'), e.strip_suffix('*')) {
            (Some(s), _) => Form::Stem(one(s)),
            (_, Some(p)) => Form::Begins(one(p)),
            _ => Form::Row(row(e).iter().map(|w| bare(w).to_vec()).collect()),
        };
        Entry { form, not }
    }

    /// Is it there at word `i`? The number of words it takes, and how surely it is meant.
    fn at(&self, t: &[Word], i: usize) -> Option<(usize, f32)> {
        let w = &t[i][..];
        if w.is_empty() || self.not.is_some_and(|n| n != negated(t, i)) {
            return None;
        }
        let b = bare(w);
        match &self.form {
            Form::Stem(s) => (stem_or_part(b, s) || stem_or_part(w, s)).then_some((1, 1.0)),
            Form::Begins(p) if w.starts_with(p) => Some((1, 1.0)),
            Form::Begins(p) => (p.len() >= 5 && w[0] == p[0] && slip(&w[..w.len().min(p.len())], p, 1)).then_some((1, 0.8)),
            Form::Row(q) if q.len() == 1 => {
                let q = &q[0][..];
                if is(w, q) {
                    return Some((1, 1.0));
                }
                // (a plural is no slip: "every few seconds" is not "the second screen")
                let more = b.strip_suffix(&['s']) == Some(q) || q.strip_suffix(&['s']) == Some(b);
                (!more && q.len().min(b.len()) >= 5 && q[0] == b[0] && slip(b, q, if q.len() >= 8 { 2 } else { 1 })).then_some((1, 0.8))
            }
            Form::Row(q) => (!q.is_empty() && t.len() >= i + q.len() && is(w, &q[0]) && q.iter().zip(&t[i..]).skip(1).all(|(q, w)| bare(w) == &q[..])).then_some((q.len(), 1.0)),
        }
    }
}

struct Sense {
    name: String,
    weight: f32,
    thing: bool,
    fault: bool,
    broken: bool,
    entries: Vec<Entry>,
}

struct Rule {
    need: Vec<usize>,
    not: Vec<usize>,
    /// "game>blank": the game is named before the black screen
    before: Vec<(usize, usize)>,
}

/// Finds the symptoms a sentence is about.
pub struct Matcher {
    sense: Vec<Sense>,
    /// for each symptom: its rules and its own words
    symptom: Vec<(String, Vec<Rule>, Vec<Entry>)>,
    /// names of this PC's games that are also everyday words ("Control"): only when nothing else is named
    shy: Vec<Entry>,
    dead: usize,
    slow: usize,
    long: usize,
    game: usize,
    title: usize,
}

impl Matcher {
    pub fn new(dictionary: &str, s: &Symptoms) -> Result<Matcher, String> {
        let d: Dictionary = crate::data::parse_toml(dictionary, "troubleshoot/words.toml")?;
        let sense: Vec<Sense> = d
            .meaning
            .into_iter()
            .map(|(name, m)| Sense { name, weight: m.weight, thing: m.thing, fault: m.fault, broken: m.broken, entries: [m.en, m.ar, m.gulf, m.egy, m.lev, m.mag].iter().flatten().map(|e| Entry::new(e)).collect() })
            .collect();
        let find = |n: &str| sense.iter().position(|m| m.name == n).ok_or_else(|| format!("troubleshoot/words.toml: no meaning {n:?}"));
        let mut symptom = vec![];
        for s in &s.symptom {
            let mut rules = vec![];
            for r in &s.say {
                let (not, need): (Vec<&str>, Vec<&str>) = r.split_whitespace().partition(|w| w.starts_with('!'));
                let before = need.iter().filter_map(|w| w.split_once('>')).map(|(a, b)| Ok((find(a)?, find(b)?))).collect::<Result<_, String>>()?;
                rules.push(Rule { before, need: need.into_iter().flat_map(|w| w.split('>')).map(find).collect::<Result<_, _>>()?, not: not.into_iter().map(|w| find(&w[1..])).collect::<Result<_, _>>()? });
            }
            symptom.push((s.id.clone(), rules, s.words.en.iter().chain(&s.words.ar).map(|e| Entry::new(e)).collect()));
        }
        let (dead, slow, long, game, title) = (find("dead")?, find("slow")?, find("long")?, find("game")?, find("title")?);
        Ok(Matcher { sense, symptom, shy: vec![], dead, slow, long, game, title })
    }

    pub fn load(s: &Symptoms) -> Result<Matcher, String> {
        Matcher::new(&read("words.toml")?, s)
    }

    /// The games of this PC: whoever says "Hades crashes" means a game.
    pub fn with_games<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Matcher {
        for n in names {
            let w = words(n);
            let first = w.first().map_or("", String::as_str);
            // (Steam's own tools stand among the games)
            if first == "proton" || first == "steam" || first == "steamworks" {
                continue;
            }
            match w.len() {
                0 => {}
                1 if first.chars().count() < 4 => {}
                1 => self.shy.push(Entry::new(first)),
                n => {
                    self.sense[self.title].entries.push(Entry::new(&w.join(" ")));
                    // (nobody types all of "The Witcher 3: Wild Hunt")
                    let short = &w[usize::from(first == "the")..];
                    if n > 2 && short.len() > 1 && short[..2].iter().map(|w| w.chars().count()).sum::<usize>() > 6 {
                        self.sense[self.title].entries.push(Entry::new(&short[..2].join(" ")));
                    }
                }
            }
        }
        self
    }

    /// "لايعمل", "مايفتح": two words that people write as one.
    fn cut(&self, t: Vec<String>) -> Vec<Word> {
        let mut out: Vec<Word> = vec![];
        for w in t {
            let mut w: Word = w.chars().collect();
            if ["وما", "ولا", "ولم", "ومش", "ومو", "ولن"].iter().any(|x| x.chars().eq(w.iter().copied())) {
                w.remove(0);
            }
            let not = w.len() >= 6 && matches!((w[0], w[1]), ('ل' | 'م', 'ا')) && "يتنب".contains(w[2]);
            let one = [w];
            if not && !self.sense.iter().flat_map(|s| &s.entries).any(|e| !matches!(e.form, Form::Stem(_)) && e.at(&one, 0).is_some()) {
                out.push(one[0][..2].to_vec());
                out.push(one[0][2..].to_vec());
            } else {
                out.extend(one);
            }
        }
        out
    }

    /// The points of each meaning that was said (0: not said), and at which word first.
    fn said(&self, t: &[Word]) -> (Vec<f32>, Vec<usize>) {
        let mut got = vec![0f32; self.sense.len()];
        let mut first = vec![usize::MAX; self.sense.len()];
        let mut t = t.to_vec();
        // the names of games come first and use their words up ("Dead by Daylight" is not dead)
        let mut i = 0;
        while i < t.len() {
            let n = self.sense[self.title].entries.iter().filter_map(|e| e.at(&t, i)).map(|r| r.0).max().unwrap_or(0);
            if n > 0 {
                got[self.game] = self.sense[self.title].weight;
                first[self.game] = first[self.game].min(i);
                t[i..i + n].iter_mut().for_each(Vec::clear);
            }
            i += n.max(1);
        }
        // (a word that is known is no slip of the finger for another: "printer" is not "pointer")
        let sure: Vec<bool> = (0..t.len()).map(|i| self.sense.iter().filter(|s| s.thing).flat_map(|s| &s.entries).any(|e| e.at(&t, i).is_some_and(|r| r.1 == 1.0))).collect();
        for (m, s) in self.sense.iter().enumerate().filter(|(m, _)| *m != self.title) {
            for (i, r) in s.entries.iter().flat_map(|e| (0..t.len()).filter_map(|i| Some((i, e.at(&t, i).filter(|r| r.1 == 1.0 || !sure[i])?)))) {
                got[m] = got[m].max(s.weight * r.1);
                first[m] = first[m].min(i);
            }
        }
        if !self.shy.is_empty() && !got.iter().zip(&self.sense).any(|(g, s)| *g > 0.0 && s.thing) && self.shy.iter().any(|e| (0..t.len()).any(|i| e.at(&t, i).is_some_and(|r| r.1 == 1.0))) {
            got[self.game] = self.sense[self.title].weight;
        }
        if takes_long(&t) {
            for m in [self.slow, self.long] {
                got[m] = got[m].max(self.sense[m].weight);
            }
        }
        if t.iter().any(|w| not_inside(w)) {
            got[self.dead] = got[self.dead].max(self.sense[self.dead].weight);
        }
        (got, first)
    }

    /// The symptoms this is about, the likeliest first, by their ids. `strict`: only when it says that
    /// something is wrong (in the search over everything "sound" is no complaint).
    pub fn rank(&self, text: &str, strict: bool) -> Vec<&str> {
        let t = self.cut(words(text));
        let (said, first) = self.said(&t);
        if strict && !said.iter().zip(&self.sense).any(|(g, s)| *g > 0.0 && s.fault) {
            return vec![];
        }
        let mut got = said.clone();
        if got[self.dead] == 0.0 && said.iter().zip(&self.sense).any(|(g, s)| *g > 0.0 && s.broken) {
            got[self.dead] = 1.0;
        }
        let points = |r: &Rule| {
            if r.not.iter().any(|m| said[*m] > 0.0) || r.need.iter().any(|m| got[*m] == 0.0) || r.before.iter().any(|(a, b)| first[*a] >= first[*b]) {
                return None;
            }
            let sum: f32 = r.need.iter().map(|m| got[*m]).sum();
            let left: f32 = said.iter().enumerate().filter(|(m, _)| self.sense[*m].thing && !r.need.contains(m)).map(|(_, g)| g).sum();
            (sum >= ENOUGH).then_some(sum - LEFT_OUT * left)
        };
        let mut v: Vec<(f32, &str)> = vec![];
        for (id, rules, own) in &self.symptom {
            let own = own.iter().any(|e| (0..t.len()).any(|i| e.at(&t, i).is_some())).then_some(OWN);
            if let Some(p) = rules.iter().filter_map(points).chain(own).max_by(f32::total_cmp) {
                v.push((p, id));
            }
        }
        // (only a thing was named, or nothing known is said of it: then what it can have)
        if v.is_empty() && !strict {
            let thing = |r: &Rule| r.need.iter().filter(|m| self.sense[**m].thing).map(|m| said[*m]).sum::<f32>();
            v.extend(self.symptom.iter().filter_map(|(id, rules, _)| rules.iter().map(thing).max_by(f32::total_cmp).filter(|p| *p > 0.0).map(|p| (p, id.as_str()))));
        }
        // (equally good: in the file's order)
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter().map(|(_, id)| id).collect()
    }
}

#[cfg(test)]
mod tests;
