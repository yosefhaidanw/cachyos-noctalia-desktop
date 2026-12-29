//! Power and sleep: what the computer does when nobody uses it, and what its power button and lid do,
//! with a drawing of what happens one after the other. With a battery: how long it lasts, and a table
//! with a column for each source of power.
use super::canvas::Canvas;
use super::live::{flip, pair, pick_alone, pick_saying, Live};
use super::machine;
use crate::court::{Areas, Plan, Track, GAP};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::kit::{self, *};
use crate::pic::Scene;
use crate::studio::Studio;
use crate::theme::{self, rem, Width};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::idle::{self, act, Awake, On, Power, Rest};
use andalus_core::live::{self as sensed, Battery};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Where the search leads: the place, its name, further words.
pub const PLACES: &[(&str, &str, &str)] = &[
    ("rest-sleep", "ev.sleep_tab", "power options sleep suspend hibernate screen off dim timeout never energy طاقة سكون نوم إطفاء الشاشة تعتيم مهلة"),
    ("rest-mode", "pw.mode_at", "power mode profile performance battery saver plugged in unplug وضع الطاقة أداء توفير البطارية شاحن"),
    ("rest-after", "ev.sleeps", "idle timer مؤقت خمول"),
    ("rest-lid", "ev.lid", "lid close laptop clamshell غطاء إغلاق لابتوب"),
    ("rest-button", "ev.button", "power button shut down زر الطاقة إيقاف التشغيل"),
];

/// "30 seconds", "5 minutes"
fn span(secs: u32) -> String {
    if secs < 60 || !secs.is_multiple_of(60) { trn("ev.secs", secs as usize, &[]) } else { trn("ev.mins", (secs / 60) as usize, &[]) }
}

fn act_name(a: u32) -> &'static str {
    tr(match a {
        act::NOTHING => "ev.a_nothing",
        act::SLEEP => "ev.a_sleep",
        act::HIBERNATE => "ev.a_hibernate",
        act::SHUT_DOWN => "ev.a_off",
        act::ASK => "ev.a_ask",
        act::LOCK => "ev.a_lock",
        act::SCREEN_OFF => "ev.a_screen",
        act::TOGGLE_SCREEN => "ev.a_toggle",
        _ => "ev.own",
    })
}

/// What happens one after the other when nobody is there: (seconds, 0 dims / 1 screen off / 2 the rest).
fn story(r: &Rest, can_dim: bool) -> Vec<(u32, u8)> {
    let mut v = vec![];
    // (dimming after the screen is off is nothing one sees; asleep nothing more happens)
    let end = (r.idle != act::NOTHING && r.sleep_secs > 0).then_some(r.sleep_secs as u32);
    let off = r.off.get().filter(|t| end.is_none_or(|e| *t < e));
    if let Some(t) = r.dim.get().filter(|t| can_dim && off.is_none_or(|o| *t < o) && end.is_none_or(|e| *t < e)) {
        v.push((t, 0));
    }
    v.extend(off.map(|t| (t, 1)));
    v.extend(end.map(|t| (t, 2)));
    v
}

/// How the steps lie in the room there is, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Steps {
    /// the middle of the first step, and from one to the next
    first: f64,
    gap: f64,
    /// one source of power
    each: f64,
    /// the size of the screens (1: 48 wide)
    z: f64,
    /// what the words have: their width, and how many lines
    words: Option<(f64, i32)>,
}

/// Four steps at most, always in the same places: only the one that is changed moves. `u`: a rem;
/// `one`: the width of the longest words, `two`: the same on two lines; `line`: the height of a line.
fn steps(w: f64, h: f64, sources: usize, u: f64, one: f64, two: f64, line: f64) -> Steps {
    let lead = if sources > 1 { 2.8 * u } else { 0.0 };
    let (slot, room) = (((w - lead) / 4.0).min(9.0 * u).max(1.0), 0.6 * u);
    let each = (h / sources as f64).min(8.5 * u);
    // (words that would lie on each other are left out: the table says the times too)
    let words = [(one, 1), (two, 2)].into_iter().find(|(need, n)| need + room <= slot && f64::from(*n) * line + 2.4 * u <= each);
    let under = words.map_or(0.0, |(_, n)| f64::from(n) * line + 0.3 * u);
    let z = ((slot - room) / 48.0).min((each - under - 0.5 * u) / 36.0).clamp(0.2, 1.5 * u / 16.0);
    Steps { first: lead + slot / 2.0, gap: slot, each, z, words: words.map(|(_, n)| (slot - room, n)) }
}

/// The steps with the time under each, for one source of power or two. `w` wide, `h` high.
fn paint_sleep(s: &Scene, p: &Power, w: f64, h: f64) {
    let k = s.k;
    let u = f64::from(rem(1.0));
    let lines: Vec<(&Rest, bool)> = [Some((&p.mains, false)), p.battery.as_ref().map(|b| (b, true))].into_iter().flatten().collect();
    // as large as the words beside it, and never larger; the longest there are decide, so that a
    // choice moves nothing
    let size = 0.92 * u;
    let mut all: Vec<String> = idle::DIM.iter().chain(&idle::OFF).chain(&idle::SLEEP).map(|t| span(*t)).collect();
    all.extend(lines.iter().flat_map(|(r, _)| story(r, p.can.dim)).map(|x| span(x.0)));
    all.push(tr("pw.now").into());
    let widest = |v: &mut dyn Iterator<Item = &str>| v.map(|t| s.size_of(t, FONT, size).0).fold(0.0, f64::max);
    let one = widest(&mut all.iter().map(String::as_str));
    let two = widest(&mut all.iter().flat_map(|t| t.split(' ')));
    let l = steps(w, h, lines.len(), u, one, two, s.size_of("0", FONT, size).1);
    let side = |x: f64| if is_arabic() { w - x } else { x };
    // (beside the table's head, also where the room goes on below)
    let top = ((h - l.each * lines.len() as f64) / 2.0).min(1.2 * u);
    let under = l.words.map_or(0.0, |(_, n)| f64::from(n) * s.size_of("0", FONT, size).1 + 0.3 * u);
    for (i, (r, battery)) in lines.iter().enumerate() {
        // (the middle of the screens: with their foot and the words they stand in the middle of the line)
        let y = top + l.each * (i as f64 + 0.5) - under / 2.0;
        // where the power comes from
        if lines.len() > 1 {
            let (x, d) = (side(1.0 * u), u / 16.0);
            if *battery {
                s.rect(x - 14.0 * d, y - 8.0 * d, 26.0 * d, 16.0 * d, 4.0 * d, k.on_desk);
                s.rect(x + 13.0 * d, y - 3.5 * d, 3.0 * d, 7.0 * d, 1.5 * d, k.on_desk);
                s.rect(x - 11.0 * d, y - 5.0 * d, 13.0 * d, 10.0 * d, 2.0 * d, k.lit);
            } else {
                s.line(&format!("M{} {}v{a}M{} {}v{a}M{x} {}v{}", x - 5.0 * d, y - 5.0 * d, x + 5.0 * d, y - 5.0 * d, y + 6.0 * d, 9.0 * d, a = -8.0 * d), 3.0 * d, k.on_desk);
                s.fill(&format!("M{} {}h{}v{}a{} {} 0 0 1{} 0Z", x - 10.0 * d, y - 6.0 * d, 20.0 * d, 4.0 * d, 10.0 * d, 9.0 * d, -20.0 * d), k.on_desk);
            }
        }
        let z = l.z;
        let steps = story(r, p.can.dim);
        let at = |i: usize| side(l.first + l.gap * i as f64);
        s.line(&format!("M{} {y}H{}", at(0), at(steps.len())), 2.5 * u / 16.0, k.on_desk);
        let text = |x: f64, t: &str| {
            if let Some((width, _)) = l.words {
                s.lines(x, y + 18.0 * z + 0.3 * u, width, t, FONT, size, k.on_desk);
            }
        };
        screen(s, at(0), y, z, 0);
        text(at(0), tr("pw.now"));
        for (i, (secs, what)) in steps.iter().enumerate() {
            let x = at(i + 1);
            if *what == 2 {
                s.dot(x, y, 18.0 * z, "#1d343f");
                let d = |v: f64| v * z * 1.05;
                if r.idle == act::SHUT_DOWN {
                    s.line(&format!("M{} {}a{r} {r} 0 1 0 {} 0M{x} {}v{}", x - d(5.0), y - d(5.0), d(10.0), y - d(9.0), d(9.0), r = d(7.0)), d(2.2), "#efe2cf");
                } else {
                    s.fill(&format!("M{} {}a{r} {r} 0 1 0 {} {} {q} {q} 0 0 1{} {}Z", x + d(1.0), y - d(9.0), d(8.0), d(12.0), d(-8.0), d(-12.0), r = d(9.0), q = d(7.0)), "#efe2cf");
                }
            } else {
                screen(s, x, y, z, what + 1);
            }
            text(x, &span(*secs));
        }
    }
}

const FONT: &str = "IBM Plex Sans, IBM Plex Sans Arabic";

/// 0: in use, 1: dimmed, 2: off
fn screen(s: &Scene, x: f64, y: f64, z: f64, how: u8) {
    s.rect(x - 24.0 * z, y - 18.0 * z, 48.0 * z, 32.0 * z, 4.0 * z, "#2a2f33");
    s.rect(x - 21.0 * z, y - 15.0 * z, 42.0 * z, 26.0 * z, 2.0 * z, ["#fffaf1", "#8d877c", "#11161a"][how as usize]);
    if how < 2 {
        s.line(&format!("M{l} {}h{}M{l} {}h{}M{l} {}h{}", y - 8.0 * z, 16.0 * z, y - 2.0 * z, 26.0 * z, y + 4.0 * z, 22.0 * z, l = x - 15.0 * z), 2.4 * z, ["#17707c", "#4d5a58"][how as usize]);
    }
    s.rect(x - 8.0 * z, y + 14.0 * z, 16.0 * z, 3.0 * z, 1.5 * z, s.k.case);
}

fn after(list: &[u32]) -> Vec<(Option<u32>, String)> {
    list.iter().map(|s| (Some(*s), span(*s))).chain([(None, tr("ev.never").to_string())]).collect()
}

type Page = Rc<Live<Power>>;

/// What one can choose for one source of power.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Mode,
    Dim,
    Off,
    Sleep,
    Button,
    Lid,
}

fn name_of(w: What, now: &Power) -> String {
    match w {
        What::Mode => tr("pw.mode_at").into(),
        What::Dim => tr("ev.dim").into(),
        What::Off => tr("ev.screen_off").into(),
        // sleep; or what is chosen elsewhere in its place ("Shuts down after"), if it is the same everywhere
        What::Sleep => match now.mains.idle {
            a if a != act::NOTHING && a != act::SLEEP && now.battery.as_ref().is_none_or(|b| b.idle == a) => trf("ev.other_after", &[&act_name(a)]),
            _ => tr("ev.sleeps").into(),
        },
        What::Button => tr("ev.button").into(),
        What::Lid => tr("ev.lid").into(),
    }
}

type Get<V> = Box<dyn Fn(&Power) -> V>;
type Put<V> = Box<dyn Fn(&mut Power, V)>;

type Times = (Vec<(Option<u32>, String)>, Get<Option<u32>>, Put<Option<u32>>);

/// The time after which something happens: how it is read and set.
fn time(w: What, on: On, now: &Power) -> Times {
    match w {
        What::Dim => (after(&idle::DIM), Box::new(move |p| p.of(on).dim.get()), Box::new(move |p, v| p.of_mut(on).dim.set(v))),
        What::Off => (after(&idle::OFF), Box::new(move |p| p.of(on).off.get()), Box::new(move |p, v| p.of_mut(on).off.set(v))),
        _ => {
            let first = now.of(on).idle;
            let again = if first == act::NOTHING { act::SLEEP } else { first };
            let get = move |p: &Power| Some(p.of(on).sleep_secs).filter(|s| p.of(on).idle != act::NOTHING && *s > 0).map(|s| s as u32);
            let set = move |p: &mut Power, v: Option<u32>| {
                let r = p.of_mut(on);
                match v {
                    Some(s) => (r.idle, r.sleep_secs) = (again, i64::from(s)),
                    None => r.idle = act::NOTHING,
                }
            };
            (after(&idle::SLEEP), Box::new(get), Box::new(set))
        }
    }
}

fn deed(w: What, on: On, now: &Power) -> (Vec<(u32, String)>, Get<u32>, Put<u32>) {
    let (_, buttons, lids) = idle::choices(now.can);
    let named = |v: Vec<u32>| v.into_iter().map(|a| (a, act_name(a).to_string())).collect::<Vec<_>>();
    if w == What::Lid {
        (named(lids), Box::new(move |p| p.of(on).lid), Box::new(move |p, a| p.of_mut(on).lid = a))
    } else {
        (named(buttons), Box::new(move |p| p.of(on).button), Box::new(move |p, a| p.of_mut(on).button = a))
    }
}

/// The power modes this computer offers, for one source, and to leave it alone.
fn modes(on: On, now: &Power) -> (Vec<(Option<String>, String)>, Get<Option<String>>, Put<Option<String>>) {
    let all = crate::power::MODES.iter().filter(|m| now.modes.iter().any(|x| x == m.0)).map(|m| (Some(m.0.to_string()), tr(m.1).to_string()));
    let all = std::iter::once((None, tr("pw.mode_as").to_string())).chain(all).collect();
    (all, Box::new(move |p| p.of(on).mode.clone()), Box::new(move |p, v| p.of_mut(on).mode = v))
}

/// One that is set and not offered here.
fn say_mode(v: &Option<String>) -> String {
    let v = v.as_deref().unwrap_or_default();
    crate::power::MODES.iter().find(|m| m.0 == v).map_or_else(|| ltr(v), |m| tr(m.1).to_string())
}

fn say_time(v: &Option<u32>) -> String {
    v.map_or(tr("ev.never").to_string(), span)
}

/// The sentence under a time: what it means, or why it never comes to it.
fn sentence(w: What, p: &Power) -> String {
    let lost = |r: &Rest| {
        let s = story(r, p.can.dim);
        match w {
            What::Dim => r.dim.get().is_some() && !s.iter().any(|x| x.1 == 0),
            What::Off => r.off.get().is_some() && !s.iter().any(|x| x.1 == 1),
            _ => false,
        }
    };
    let (usual, no) = match w {
        What::Dim => ("pw.dim_d", "pw.dim_no"),
        What::Off => ("pw.off_d", "pw.off_no"),
        What::Sleep => ("pw.sleep_d", ""),
        What::Mode => return tr("pw.mode_at_d").into(),
        _ => return String::new(),
    };
    match (lost(&p.mains), p.battery.as_ref().map(lost)) {
        (true, None | Some(true)) => tr(no).into(),
        (true, _) => format!("{}: {}", tr("ev.mains"), tr(no)),
        (_, Some(true)) => format!("{}: {}", tr("ev.battery"), tr(no)),
        _ => tr(usual).into(),
    }
}

/// The two columns of the table are as wide as their widest list.
struct Table {
    mains: gtk::SizeGroup,
    battery: gtk::SizeGroup,
}

impl Table {
    fn new() -> Table {
        let g = || gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        Table { mains: g(), battery: g() }
    }

    fn cells(&self, row: &Row, name: &str, a: &gtk::Widget, b: &gtk::Widget) {
        let both = gtk::Box::new(gtk::Orientation::Horizontal, rem(0.8));
        for (w, group, on) in [(a, &self.mains, "ev.mains"), (b, &self.battery, "ev.battery")] {
            let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            w.set_hexpand(true);
            if w.is::<gtk::Switch>() {
                w.set_halign(gtk::Align::Start);
            }
            cell.append(w);
            group.add_widget(&cell);
            if !name.is_empty() {
                w.update_property(&[gtk::accessible::Property::Label(&format!("{name}, {}", tr(on)))]);
            }
            both.append(&cell);
        }
        row.end_named(&both, None);
    }

    /// What the columns are, over them.
    fn head(&self) -> Row {
        let r = Row::new(Sign::None, " ", "");
        r.add_css_class("pw-head");
        let word = |t: &'static str| {
            let l = label(tr(t), &["k-h"]);
            l.set_wrap(false);
            l.upcast::<gtk::Widget>()
        };
        self.cells(&r, "", &word("ev.mains"), &word("ev.battery"));
        r
    }
}

/// What the strip with the Undo says: "The screen dims after 30 seconds · On battery".
fn says<V: Never>(w: What, on: Option<On>, name: &str) -> impl Fn(&V, &str) -> String + 'static {
    let name = name.to_string();
    move |v, said| {
        let text = match w {
            What::Dim if v.never() => tr("pw.no_dim").into(),
            What::Off if v.never() => tr("pw.no_off").into(),
            What::Sleep if v.never() => tr("pw.no_sleep").into(),
            What::Dim | What::Off | What::Sleep => trf("pw.after", &[&name, &said]),
            _ => pair(&name, said),
        };
        match on {
            Some(on) => trf("pw.for", &[&text, &source(on)]),
            None => text,
        }
    }
}

fn source(on: On) -> &'static str {
    tr(if on == On::Mains { "ev.mains" } else { "ev.battery" })
}

/// Is this value "never"?
trait Never {
    fn never(&self) -> bool;
}

impl<X> Never for Option<X> {
    fn never(&self) -> bool {
        self.is_none()
    }
}

impl Never for u32 {
    fn never(&self) -> bool {
        false
    }
}

/// One setting: a row with one list, or with two where there is a battery.
fn setting(p: &Page, t: Option<&Table>, into: &Group, w: What) -> Row {
    let now = p.has.borrow().clone();
    let name = name_of(w, &now);
    let timed = matches!(w, What::Dim | What::Off | What::Sleep);
    let row = match t {
        None => {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            if timed {
                let (o, get, set) = time(w, On::Mains, &now);
                pick_saying(p, &b, &name, &sentence(w, &now), o, say_time, says(w, None, &name), get, set);
            } else {
                let (o, get, set) = deed(w, On::Mains, &now);
                pick_saying(p, &b, &name, "", o, |a| act_name(*a).into(), says(w, None, &name), get, set);
            }
            // (`pick` puts it into a box; here it stands among the group's rows)
            let row = b.first_child().and_downcast::<Row>().unwrap_or_else(|| Row::new(Sign::None, &name, ""));
            b.remove(&row);
            row
        }
        Some(t) => {
            let one = |on: On| {
                let key = format!("{w:?} {on:?}");
                if w == What::Mode {
                    let (o, get, set) = modes(on, &now);
                    pick_alone(p, &key, o, say_mode, says(w, Some(on), &name), get, set)
                } else if timed {
                    let (o, get, set) = time(w, on, &now);
                    pick_alone(p, &key, o, say_time, says(w, Some(on), &name), get, set)
                } else {
                    let (o, get, set) = deed(w, on, &now);
                    pick_alone(p, &key, o, |a| act_name(*a).into(), says(w, Some(on), &name), get, set)
                }
            };
            let row = Row::new(Sign::None, &name, &sentence(w, &now));
            t.cells(&row, &name, one(On::Mains).upcast_ref(), one(On::Battery).upcast_ref());
            row
        }
    };
    into.add(&row);
    if timed {
        let r = row.downgrade();
        p.remember(move |now| {
            if let Some(r) = r.upgrade() {
                r.set_what(&sentence(w, now));
            }
        });
    }
    row
}

/// Whether the lid does nothing while another screen is connected.
fn lid_rests(p: &Page, t: Option<&Table>, into: &Group) {
    let Some(t) = t else {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        flip(p, &b, tr("ev.lid_rests"), "", |w| w.mains.lid_rests, |w, v| w.mains.lid_rests = v);
        return into.add(&b);
    };
    let one = |on: On| {
        let s = gtk::Switch::builder().valign(gtk::Align::Center).active(p.has.borrow().of(on).lid_rests).build();
        s.add_css_class("sw");
        let w = Rc::downgrade(p);
        s.connect_active_notify(move |s| {
            if let Some(p) = w.upgrade() {
                let text = trf(if s.is_active() { "un.on" } else { "un.off" }, &[&tr("ev.lid_rests")]);
                p.say_of(&format!("rests {on:?}"), trf("pw.for", &[&text, &source(on)]));
                p.change(|t| t.of_mut(on).lid_rests = s.is_active());
            }
        });
        let s2 = s.clone();
        p.remember(move |t| s2.set_active(t.of(on).lid_rests));
        s
    };
    let row = Row::new(Sign::None, tr("ev.lid_rests"), "");
    t.cells(&row, tr("ev.lid_rests"), one(On::Mains).upcast_ref(), one(On::Battery).upcast_ref());
    into.add(&row);
}

/// The heading of a computer without a battery: when it sleeps, and what the screen does before.
fn heading(p: &Power) -> (String, String) {
    let r = &p.mains;
    let s = story(r, false);
    let off = s.iter().find(|x| x.1 == 1).map(|x| span(x.0));
    match s.iter().find(|x| x.1 == 2) {
        Some((t, _)) => (
            trf(match r.idle {
                act::HIBERNATE => "pw.hibernates",
                act::SHUT_DOWN => "pw.shuts",
                _ => "pw.sleeps",
            }, &[&span(*t)]),
            off.map_or(tr("pw.until").to_string(), |o| trf("pw.first", &[&o])),
        ),
        None => (tr(if p.can.sleep { "pw.never" } else { "pw.cannot" }).into(), off.map_or(tr("pw.lit").to_string(), |o| trf("pw.off", &[&o]))),
    }
}

/// "3 hours and 10 minutes": to ten minutes, it is a guess.
fn long(d: Duration) -> String {
    let m = d.as_secs().div_ceil(60);
    let m = if m > 20 { (m + 5) / 10 * 10 } else { m.max(1) };
    let mins = |n: u64| trn("ev.mins", n as usize, &[]);
    match (m / 60, m % 60) {
        (0, m) => mins(m),
        (h, 0) => trn("pw.hours", h as usize, &[]),
        (h, m) => trf("pw.and", &[&trn("pw.hours", h as usize, &[]), &mins(m)]),
    }
}

/// … and with one: how full it is and how long that lasts; how much it still holds.
pub(super) fn of_battery(b: &Battery) -> (String, String) {
    use sensed::Power::{Charging, Full};
    let n = b.percent.map(|p| format!("{p:.0}"));
    let title = match (n, b.power, b.left) {
        (_, Some(Full), _) => tr("pw.full").to_string(),
        (Some(n), Some(Charging), Some(t)) => trf("pw.full_in", &[&n, &long(t)]),
        (Some(n), _, Some(t)) => trf("pw.left", &[&n, &long(t)]),
        (Some(n), Some(w), None) => trf("pw.is", &[&n, &machine::power_word(w).to_lowercase()]),
        (Some(n), None, None) => format!("{n} %"),
        (None, w, _) => w.map_or(tr("ev.battery"), machine::power_word).to_string(),
    };
    let holds = b.health.map(|h| trf("pw.holds", &[&machine::percent(h)]));
    let stops = b.limit.filter(|l| b.limits && *l < 100).map(|l| trf("pw.stops", &[&l.to_string()]));
    (title, [holds, stops].into_iter().flatten().collect::<Vec<_>>().join(" "))
}

// ------------------------------------------------------------------------------- who keeps it awake

/// The name in the desktop file of a program that called itself so ("brave", "/usr/bin/x").
fn program(who: &str) -> (String, Option<gio::Icon>) {
    let short = who.rsplit('/').next().unwrap_or(who);
    let app = gio::DesktopAppInfo::new(&format!("{short}.desktop")).or_else(|| {
        gio::AppInfo::all().into_iter().filter(|a| a.should_show()).find(|a| a.executable().file_name().is_some_and(|f| f.to_string_lossy() == short)).and_downcast::<gio::DesktopAppInfo>()
    });
    match app {
        Some(a) => (a.display_name().to_string(), a.icon().filter(super::part::has_picture)),
        None => (ltr(short), None),
    }
}

/// The programs that keep it awake; the group is there only while there are any.
fn awake(st: &Rc<Studio>) -> gtk::Box {
    let g = group(tr("pw.awake"), "");
    g.root.set_visible(false);
    let shown: Rc<RefCell<Vec<Awake>>> = Rc::default();
    let look = {
        // (the timer below holds the group, until it has left the page)
        let (st, g) = (Rc::downgrade(st), g.clone());
        Rc::new(move || {
            let (Some(st), g, shown) = (st.upgrade(), g.clone(), shown.clone()) else { return };
            st.spawn(async move {
                let now = crate::engine::bg(idle::awake).await;
                if *shown.borrow() == now {
                    return;
                }
                g.clear();
                for a in &now {
                    let (name, icon) = program(&a.who);
                    let i: gtk::Widget = match icon {
                        Some(i) => gtk::Image::builder().gicon(&i).pixel_size(rem(1.7)).build().upcast(),
                        None => widgets::monogram(&name, 27).upcast(),
                    };
                    g.add(&Row::new(Sign::Pic(i), &name, tr(if a.screen { "pw.awake_screen" } else { "pw.awake_sleep" })));
                }
                g.root.set_visible(!now.is_empty());
                shown.replace(now);
            });
        })
    };
    look();
    // (looked at again only while the page is on the screen)
    let page = g.root.downgrade();
    let win = st.win.downgrade();
    glib::timeout_add_local(Duration::from_secs(5), move || {
        let Some(p) = page.upgrade().filter(|p| p.parent().is_some()) else { return glib::ControlFlow::Break };
        if p.parent().is_some_and(|p| p.is_mapped()) && win.upgrade().is_some_and(|w| !w.is_suspended()) {
            look();
        }
        glib::ControlFlow::Continue
    });
    g.root
}

// ------------------------------------------------------------------------------- the page

/// p: the drawing, r: the settings, a: who keeps it awake.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["p"], &["r"], &["a"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(32.0)], rows: &[Auto, Fr(1.0)], map: &[&["r", "p"], &["r", "a"]] };
    const X: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto, Fr(1.0)], map: &[&["r", "p"], &["r", "a"]] };
    match w {
        Width::Small => &S,
        Width::Widest => &X,
        _ => &N,
    }
}

/// With a battery the table needs the width, and says in a small window all that the drawing would.
fn plan_two(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto], map: &[&["r"], &["a"]] };
    if w == Width::Small { &S } else { plan(w) }
}

pub fn build(st: &Rc<Studio>, at: &str) -> gtk::Widget {
    let head = status(st);
    head.say(tr("or.power"), " ");
    let page = Rc::new(kit::page(st, &head));
    let sc = page.widget();
    let (p2, h2, at) = (page.clone(), head.clone(), at.to_string());
    page.wide(&kit::when_read(
        st,
        5,
        Power::read,
        move |st, holder, now| {
            fill(st, &p2, &h2, holder, now);
            kit::arrive_at(&p2.root, &at);
        },
        {
            let head = head.clone();
            move || {
                head.say(tr("or.power"), "");
                void(Void::NotHere, tr("ev.no_kwin"), tr("ev.no_power_d"), None)
            }
        },
    ));
    sc.upcast()
}

fn fill(st: &Rc<Studio>, page: &kit::Page, head: &Rc<Status>, holder: &gtk::Box, now: Power) {
    let two = now.battery.is_some();
    let can = now.can;
    let shown = Rc::new(RefCell::new(now.clone()));
    let d2 = shown.clone();
    let pic = Canvas::new(0.0, 7.5, move |sn, of, w, h| paint_sleep(&Scene::on(sn, of), &d2.borrow(), w, h));
    pic.say(tr("ev.pic_sleep"));
    let p2 = pic.downgrade();
    theme::follow(&pic, move |w| {
        if let Some(p) = p2.upgrade() {
            p.set_height(match (w, two) {
                (Width::Small, _) => 5.6,
                (Width::Widest, true) => 15.0,
                (_, true) => 12.0,
                (Width::Widest, _) => 9.0,
                _ => 7.5,
            });
        }
    });

    let p: Page = Live::new(st, now, Power::read, idle::change);
    let t = two.then(Table::new);
    let left = gtk::Box::new(gtk::Orientation::Vertical, rem(GAP));
    let a = group(if two { "" } else { tr("ev.alone") }, "");
    if let Some(t) = &t {
        a.add(&t.head());
    }
    // (the first: it says most about how the computer runs)
    if two && p.has.borrow().modes.len() > 1 {
        setting(&p, t.as_ref(), &a, What::Mode).at("rest-mode");
    }
    if can.dim {
        setting(&p, t.as_ref(), &a, What::Dim);
    }
    setting(&p, t.as_ref(), &a, What::Off);
    let sleeps = |r: &Rest| can.sleep || r.idle != act::NOTHING;
    if sleeps(&p.has.borrow().mains) || p.has.borrow().battery.as_ref().is_some_and(sleeps) {
        setting(&p, t.as_ref(), &a, What::Sleep).at("rest-after");
    }
    if two {
        a.add_free(&label(tr("pw.low"), &["know-d"]));
        let waits = label(tr("pw.mode_waits"), &["know-d"]);
        a.add_free(&waits);
        let w = waits.downgrade();
        st.power.watch(move |p| w.upgrade().map(|w| w.set_visible(p.waits())).is_some());
    }
    left.append(&a.root);
    let b = group(tr(if can.lid { "pw.button_lid" } else { "pw.buttons" }), "");
    if can.lid {
        setting(&p, t.as_ref(), &b, What::Lid).at("rest-lid");
        lid_rests(&p, t.as_ref(), &b);
    }
    setting(&p, t.as_ref(), &b, What::Button).at("rest-button");
    left.append(&b.root);

    let areas = Areas::new(GAP, if two { plan_two } else { plan });
    areas.put("p", &pic);
    areas.put("r", &left);
    areas.put("a", &awake(st));
    holder.append(&areas);

    let mode = link_row(st, Sign::None, tr("pw.mode"), "", To::Page(crate::order::THING, Some("speed")));
    let m = mode.downgrade();
    st.power.watch(move |p| {
        let Some(m) = m.upgrade() else { return false };
        if let Some(r) = m.child().and_downcast::<Row>() {
            r.set_what(p.name());
        }
        true
    });
    page.last(&links("", &[mode, link_row(st, Sign::None, tr("ev.more_kde"), "", To::Kde("kcm_powerdevilprofilesconfig"))]));

    let (pic, h) = (pic.downgrade(), Rc::downgrade(head));
    p.remember(move |w| {
        if let Some(h) = h.upgrade().filter(|_| !two) {
            let (title, sub) = heading(w);
            h.say(&title, &sub);
        }
        shown.replace(w.clone());
        if let Some(p) = pic.upgrade() {
            p.queue_draw();
        }
    });
    p.sync();
    if two {
        // what is left, as water beside the heading
        let water = crate::basins::Vessel::new(tr("ev.battery"));
        water.least(11.0, 3.6);
        head.end(&water);
        let (h, last) = (Rc::downgrade(head), Cell::new(false));
        machine::follow(st, holder, move |v| {
            let Some(h) = h.upgrade() else { return };
            if let Some(b) = &v.battery {
                let (title, sub) = of_battery(b);
                h.say(&title, if sub.is_empty() { " " } else { &sub });
                water.set(b.percent.map(|p| p / 100.0), false);
                last.set(true);
            } else if !last.get() {
                h.say(tr("or.power"), " ");
            }
        });
    }
    st.keep(p);
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::idle::After;

    #[test]
    fn the_steps_fit_wherever_they_are_painted() {
        // ("15 minutes" at 14.7 px, its longer word, a line)
        let (one, two, line) = (74.0, 56.0, 19.0);
        for sources in [1, 2] {
            for w in (120..1400).step_by(20).map(f64::from) {
                for h in (90..700).step_by(20).map(f64::from) {
                    let l = steps(w, h, sources, 16.0, one, two, line);
                    // screens and words keep clear of the next step, and all lies inside
                    assert!(48.0 * l.z <= l.gap && l.z <= 1.5, "{w}x{h}: {l:?}");
                    assert!(l.words.is_none_or(|(room, n)| room < l.gap && room >= if n == 1 { one } else { two }), "{w}x{h}: {l:?}");
                    assert!(l.first + 3.5 * l.gap <= w + 0.1 && l.first - l.gap / 2.0 >= -0.1, "{w}x{h}: {l:?}");
                    assert!(l.each * sources as f64 <= h + 0.1);
                }
            }
        }
        // the owner's window, and a very narrow one
        assert_eq!(steps(330.0, 360.0, 2, 16.0, one, two, line).words.map(|w| w.1), Some(2));
        assert_eq!(steps(200.0, 360.0, 2, 16.0, one, two, line).words, None);
    }

    #[test]
    fn the_time_left_is_rounded() {
        let m = |n: u64| long(Duration::from_secs(n * 60));
        assert_eq!([m(4), m(58), m(60), m(188), m(121)], ["4 minutes", "1 hour", "1 hour", "3 hours and 10 minutes", "2 hours"]);
    }

    #[test]
    fn what_happens_in_its_order() {
        let can = idle::Can { dim: true, sleep: true, ..idle::Can::default() };
        let mut r = idle::usual(On::Mains, can);
        assert_eq!(story(&r, true), [(300, 0), (600, 1), (900, 2)]);
        assert_eq!(story(&r, false), [(600, 1), (900, 2)]);
        r.off = After { on: true, secs: 120 };
        assert_eq!(story(&r, true), [(120, 1), (900, 2)], "it is dark before it would dim");
        r.idle = act::NOTHING;
        r.off.set(None);
        assert_eq!(story(&r, true), [(300, 0)]);
    }
}
