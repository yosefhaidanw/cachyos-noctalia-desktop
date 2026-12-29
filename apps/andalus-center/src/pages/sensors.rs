//! Heat and fans: whether something is too hot, each part that matters as a mark on the same scale,
//! the last two minutes and the fans beside them, and every sensor in a fold at the end.
//! Read only (andalus_core::sensors has the rules); the reading stops when the page is left.
use crate::court::{Areas, Plan, Track, GAP};
use crate::kit::{self, do_row, fact_row, fold, group, status, FactRow, Fold, Sign, Status};
use crate::measure::{place, Gauge, Trace};
use crate::theme::{self, Width};
use crate::i18n::{tr, trf, trn, try_tr};
use andalus_core::live::{cpu_name, gpu_name};
use super::home::heading;
use crate::studio::Studio;
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{Point, Temp};
use andalus_core::sensors::{heat, laptop, overall, Device, Group, Heat, Input, Kind, Monitor, Now, Overall, State, Why};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

fn group_name(g: Group) -> &'static str {
    match g {
        Group::Cpu => tr("sn.g_cpu"),
        Group::Gpu => tr("sn.g_gpu"),
        Group::Memory => tr("sn.g_memory"),
        Group::Drive => tr("sn.g_drive"),
        Group::Board => tr("sn.g_board"),
        Group::Network => tr("sn.g_network"),
        Group::Other => tr("sn.g_other"),
    }
}

fn group_icon(g: Group) -> &'static str {
    match g {
        Group::Cpu => "studio-cpu-symbolic",
        Group::Gpu => "studio-gpu-symbolic",
        Group::Memory => "studio-layers-symbolic",
        Group::Drive => "studio-drive-harddisk-symbolic",
        Group::Board => "studio-computer-symbolic",
        Group::Network => "studio-network-wired-symbolic",
        Group::Other => "studio-temperature-symbolic",
    }
}

fn input_name(i: &Input) -> String {
    name_text(&i.name)
}

/// A reading's name in the window's language.
pub fn name_text(n: &andalus_core::sensors::Name) -> String {
    let arg = if n.key == "raw" { ltr(&n.arg) } else { n.arg.clone() };
    let t = try_tr(&format!("sn.{}", n.key)).unwrap_or("{}");
    t.replacen("{}", &arg, 1).trim().to_string()
}

fn degrees(v: f64) -> String {
    stat_text(&format!("{v:.0} °C"))
}

fn value(i: &Input, v: Option<f64>) -> String {
    match (i.kind, v) {
        (_, None) => "–".into(),
        (Kind::Temp, Some(v)) => degrees(v),
        (Kind::Fan | Kind::FanPercent, Some(v)) if v < 1.0 => tr("sn.stopped").into(),
        (Kind::FanPercent, Some(v)) => stat_text(&format!("{v:.0} %")),
        (Kind::Fan, Some(v)) => trf("sn.rpm", &[&format!("{v:.0}")]),
    }
}

/// Why a device shows no value.
fn why(s: State) -> &'static str {
    match s {
        State::Asleep => tr("sn.asleep_d"),
        State::Avoided(Why::Driver) => tr("sn.avoided_driver"),
        State::Avoided(Why::Disk) => tr("sn.avoided_disk"),
        State::Avoided(Why::Battery) => tr("sn.avoided_battery"),
        _ => "",
    }
}

/// A part's own name: the drive's model, the processor, the graphics card.
fn title(d: &Device) -> String {
    match d.group {
        _ if d.title.is_empty() => ltr(&d.driver),
        Group::Cpu => ltr(&cpu_name(&d.title)),
        Group::Gpu => ltr(&gpu_name(&d.title)),
        _ => ltr(&d.title),
    }
}

/// A part in a sentence: by its own name when there is more than one of its kind.
fn part(all: &[Now], d: usize) -> String {
    let dev = &all[d].device;
    if all.iter().filter(|n| n.device.group == dev.group).count() > 1 && dev.group != Group::Memory {
        title(dev)
    } else {
        group_name(dev.group).into()
    }
}

fn heat_word(h: Heat) -> &'static str {
    match h {
        Heat::Normal => "",
        Heat::Warm => tr("sn.w_warm"),
        Heat::Hot => tr("sn.w_hot"),
    }
}

/// A reading: its name with a word about it, and its value at the end of the line.
struct Row {
    device: usize,
    input: usize,
    line: FactRow,
    /// the fans' own list explains a fan that stands still
    fan_list: bool,
}

impl Row {
    fn new(i: &Input, device: usize, input: usize, fan_list: bool) -> Row {
        Row { device, input, line: fact_row(&input_name(i), &value(i, None)), fan_list }
    }

    /// A word about it, in the colour of how it is.
    fn say(&self, text: &str, h: Heat) {
        self.line.row.what_is(text, match h {
            Heat::Normal => kit::Level::Info,
            Heat::Warm => kit::Level::Warn,
            Heat::Hot => kit::Level::Fail,
        });
    }
}

/// A part among the sensors: its state in a word (nothing while it is read), and what it is.
struct Part {
    state: gtk::Label,
    sub: gtk::Label,
}

/// The input that stands for a part: the one that is warm, else its main one.
fn stands(n: &Now) -> Option<usize> {
    let temps = || n.device.inputs.iter().enumerate().filter(|(i, x)| x.kind == Kind::Temp && n.values.get(*i).copied().flatten().is_some());
    let warm = |i: usize| n.heat.get(i).copied().unwrap_or(Heat::Normal);
    let on = |i: usize| {
        let x = &n.device.inputs[i];
        n.values[i].zip(x.warm.or(x.hot)).zip(x.hot).map_or(0.0, |((v, w), h)| place(v, w, h))
    };
    temps().filter(|(i, _)| warm(*i) > Heat::Normal).max_by_key(|(i, _)| warm(*i)).or_else(|| temps().find(|(_, x)| x.main)).or_else(|| temps().filter(|(_, x)| x.hot.is_some()).max_by(|a, b| on(a.0).total_cmp(&on(b.0)))).map(|x| x.0)
}

/// Parts that always have a row; the others only while they are warm.
fn always(n: &Now) -> bool {
    matches!(n.device.group, Group::Cpu | Group::Gpu | Group::Drive)
}

/// The heading and its line; and whether something is at its limit that should not be.
fn verdict(all: &[Now]) -> (String, String, bool) {
    let at = |d: usize, i: usize| all[d].values.get(i).copied().flatten().map(degrees).unwrap_or_default();
    let hot = |d: usize| all[d].device.inputs.iter().find_map(|i| i.hot).map(degrees).unwrap_or_default();
    match overall(all) {
        // (such a processor is meant to work there)
        Overall::Hot(d, i) | Overall::Warm(d, i) if all[d].device.by_design => (tr("ht.works").into(), trf("ht.works_d", &[&at(d, i), &hot(d)]), false),
        Overall::Hot(d, i) => (trf("ht.hot", &[&part(all, d)]), trf("ht.hot_d", &[&at(d, i)]), true),
        Overall::Warm(d, _) => (trf("ht.warm", &[&part(all, d)]), tr("ht.warm_d").into(), false),
        Overall::Rising => (tr("ht.fine").into(), tr("ht.rising_d").into(), false),
        Overall::NoCpu => (tr("sn.nocpu").into(), tr("sn.nocpu_d").into(), false),
        Overall::Frozen => (tr("sn.frozen").into(), tr("sn.frozen_d").into(), false),
        Overall::Silent(d) => (trf("sn.silent", &[&part(all, d)]), tr("sn.silent_d").into(), false),
        Overall::NoLimits => (tr("sn.nolimits").into(), tr("sn.nolimits_d").into(), false),
        Overall::Normal => {
            let most = all.iter().enumerate().filter(|(_, n)| always(n)).filter_map(|(d, n)| stands(n).and_then(|i| Some((d, n.values[i]?)))).max_by(|a, b| a.1.total_cmp(&b.1));
            (tr("ht.fine").into(), most.map_or_else(|| tr("sn.sub").to_string(), |(d, v)| trf("ht.warmest", &[&part(all, d), &degrees(v)])), false)
        }
    }
}

/// g: the parts on their scales, t: the last two minutes, f: the fans, a: all sensors.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["g"], &["r"], &["a"]] };
    // (what stands beside them is as high as it is: the second row takes what is left)
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(24.0)], rows: &[Auto, Fr(1.0)], map: &[&["g", "r"], &["a", "r"]] };
    const X: Plan = Plan { cols: &[Fr(1.0), Rem(34.0)], rows: &[Auto, Fr(1.0)], map: &[&["g", "r"], &["a", "r"]] };
    match w {
        Width::Small => &S,
        Width::Widest => &X,
        _ => &N,
    }
}

/// t: the last two minutes, where there is room for them; f: the fans.
fn side_plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto], map: &[&["f"]] };
    const N: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto], map: &[&["t"], &["f"]] };
    if w == Width::Small { &S } else { &N }
}

/// n: the part's name, g: its scale, v: its temperature.
fn row_plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0), Rem(6.0)], rows: &[Auto, Auto], map: &[&["n", "v"], &["g", "g"]] };
    const N: Plan = Plan { cols: &[Rem(15.0), Fr(1.0), Rem(5.5)], rows: &[Rem(2.6)], map: &[&["n", "g", "v"]] };
    if w == Width::Small { &S } else { &N }
}

/// The words under the last scale: only as high as they are.
fn words_plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const N: Plan = Plan { cols: &[Rem(15.0), Fr(1.0), Rem(5.5)], rows: &[Auto], map: &[&["n", "g", "v"]] };
    if w == Width::Small { row_plan(w) } else { &N }
}

/// A part on its scale.
struct Scale {
    root: Areas,
    gauge: Gauge,
    what: gtk::Label,
    value: gtk::Label,
}

impl Scale {
    fn new(all: &[Now], d: usize) -> Scale {
        let n = &all[d];
        let name = part(all, d);
        let root = Areas::new(0.3, row_plan);
        root.add_css_class("ht-row");
        let own = title(&n.device);
        let w = gtk::Box::new(gtk::Orientation::Vertical, 0);
        w.set_valign(gtk::Align::Center);
        let (l, what) = (label(&name, &["k-name"]), label(if own == name { "" } else { &own }, &["k-what"]));
        what.set_visible(own != name);
        for l in [&l, &what] {
            w.append(l);
            l.set_wrap(false);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            l.set_tooltip_text(Some(&own));
        }
        w.set_margin_end(theme::rem(1.0));
        let gauge = Gauge::new(&name);
        gauge.set_valign(gtk::Align::Center);
        let value = gtk::Label::new(None);
        value.add_css_class("ht-value");
        value.set_xalign(1.0);
        root.put("n", &w);
        root.put("g", &gauge);
        root.put("v", &value);
        Scale { root, gauge, what, value }
    }

    fn set(&self, n: &Now) {
        let i = stands(n);
        let v = i.and_then(|i| n.values[i]);
        let input = i.map(|i| &n.device.inputs[i]);
        let h = i.and_then(|i| n.heat.get(i)).copied().unwrap_or(Heat::Normal);
        self.root.set_visible(always(n) || h > Heat::Normal);
        let word = match n.state {
            State::Asleep => tr("sn.asleep"),
            State::Stuck => tr("sn.stuck"),
            State::Avoided(_) => tr("sn.avoided"),
            _ => "–",
        };
        self.value.set_text(&v.map_or_else(|| word.to_string(), degrees));
        if v.is_some() { self.value.remove_css_class("word") } else { self.value.add_css_class("word") }
        self.root.set_tooltip_text(Some(why(n.state)).filter(|w| !w.is_empty()));
        if let Some(x) = input.filter(|x| !x.main && h > Heat::Normal) {
            self.what.set_text(&input_name(x));
            self.what.set_visible(true);
        }
        match v.zip(input.and_then(|x| Some((x.warm.or(x.hot)?, x.hot?)))) {
            // (without known limits there is no scale to stand on)
            Some((v, (w, h))) => {
                self.gauge.set(Some((v, i.and_then(|i| n.peak.get(i).copied().flatten()))), w, h);
                self.gauge.set_opacity(1.0);
            }
            None => {
                self.gauge.set(None, 1.0, 2.0);
                self.gauge.set_opacity(0.0);
            }
        }
    }
}

/// The widgets of one set of devices.
struct View {
    devices: Vec<Arc<Device>>,
    /// the line for a board's connectors that read zero
    zeros: kit::Row,
    rows: Vec<Row>,
    parts: Vec<Part>,
    scales: Vec<(usize, Scale)>,
}

/// Where the page says whether all is well.
struct Head {
    says: Rc<Status>,
    /// shown while something is at its limit
    quiet: gtk::Box,
    quiet_do: gtk::Button,
}

fn build_view(list: &gtk::Box, every: &Fold, room: &kit::Group, all: &[Now]) -> View {
    widgets::clear(list);
    let mut scales: Vec<(usize, Scale)> = vec![];
    for want in [Group::Cpu, Group::Gpu, Group::Drive, Group::Memory, Group::Network, Group::Board, Group::Other] {
        for (d, _) in all.iter().enumerate().filter(|(_, n)| n.device.group == want) {
            let s = Scale::new(all, d);
            list.append(&s.root);
            scales.push((d, s));
        }
    }
    let words = Areas::new(0.3, words_plan);
    words.add_css_class("ht-words");
    // (the cells without anything in them keep the scale's place)
    words.put("n", &gtk::Box::new(gtk::Orientation::Vertical, 0));
    words.put("g", &Gauge::words());
    words.put("v", &gtk::Box::new(gtk::Orientation::Vertical, 0));
    list.append(&words);

    // every sensor, by part
    let cols = crate::column::Cols::with(270, 4, 13);
    let (mut rows, mut parts) = (vec![], vec![]);
    for (d, n) in all.iter().enumerate() {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("sn-part");
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        h.append(&widgets::sym(group_icon(n.device.group)));
        let t = heading(group_name(n.device.group));
        t.set_hexpand(true);
        h.append(&t);
        let state = label("", &["know-d"]);
        state.set_wrap(false);
        h.append(&state);
        b.append(&h);
        let sub = label(&title(&n.device), &["know-d", "sn-what"]);
        b.append(&sub);
        for (i, inp) in n.device.inputs.iter().enumerate().filter(|(_, i)| i.kind == Kind::Temp) {
            let r = Row::new(inp, d, i, false);
            b.append(&r.line.row);
            rows.push(r);
        }
        // (a board that only has fans has them in the room)
        if n.device.inputs.iter().any(|i| i.kind == Kind::Temp) || n.device.inputs.is_empty() {
            cols.append(&b);
        }
        parts.push(Part { state, sub });
    }
    every.clear();
    every.add(&cols);
    let temps: Vec<&Input> = all.iter().filter(|n| !n.device.inputs.is_empty()).flat_map(|n| n.device.inputs.iter()).filter(|i| i.kind == Kind::Temp).collect();
    // (a label like "AUXTIN2" is a connector on the board's chip, not a name)
    let nameless = all.iter().flat_map(|n| n.device.inputs.iter().filter(move |i| i.kind == Kind::Temp && (i.name.key == "sensor" || i.name.key == "raw" && n.device.group == Group::Board))).count();
    let count = trn("ht.readings", temps.len(), &[]);
    every.says(&if nameless > 0 { trf("ht.some", &[&count, &trn("ht.nameless", nameless, &[])]) } else { count });

    // the fans
    room.clear();
    let mut board_fan = false;
    for (d, n) in all.iter().enumerate() {
        for (i, inp) in n.device.inputs.iter().enumerate().filter(|(_, i)| i.kind != Kind::Temp) {
            board_fan |= n.device.group != Group::Gpu;
            let r = Row::new(inp, d, i, true);
            room.add(&r.line.row);
            rows.push(r);
        }
    }
    let zeros = kit::Row::new(Sign::None, " ", tr("sn.zeros_d"));
    room.add(&zeros);
    if !board_fan && all.iter().any(|n| n.device.group == Group::Cpu) {
        let (a, b) = if laptop() { ("sn.nofan_laptop", "sn.nofan_laptop_d") } else { ("sn.nofan", "sn.nofan_d") };
        room.add(&kit::Row::new(Sign::None, tr(a), tr(b)));
    }
    room.add_free(&label(tr("sn.readonly"), &["know-d"]));
    View { devices: all.iter().map(|n| n.device.clone()).collect(), zeros, rows, parts, scales }
}

impl View {
    fn fits(&self, all: &[Now]) -> bool {
        self.devices.len() == all.len() && self.devices.iter().zip(all).all(|(a, b)| Arc::ptr_eq(a, &b.device))
    }

    fn update(&self, all: &[Now], head: &Head) {
        let (title_, sub, quiet) = verdict(all);
        head.says.say(&title_, &sub);
        head.says.level(quiet.then_some(kit::Level::Fail));
        head.quiet.set_visible(quiet && head.quiet_do.get_visible());
        for (d, s) in &self.scales {
            s.set(&all[*d]);
        }
        let mut zeros = 0;
        let on_laptop = laptop();
        let is_warm = |n: &Now| n.device.inputs.iter().zip(&n.values).any(|(i, v)| v.is_some_and(|v| heat(i, v) > Heat::Normal));
        for r in &self.rows {
            let n = &all[r.device];
            let i = &n.device.inputs[r.input];
            let v = n.values.get(r.input).copied().flatten();
            let h = n.heat.get(r.input).copied().unwrap_or(Heat::Normal);
            r.line.set(&value(i, v));
            if !r.fan_list {
                // (most NVIDIA cards never tell the temperature of their memory)
                r.line.row.set_visible(v.is_some() || i.main || !n.values.iter().any(Option::is_some));
                r.say(heat_word(h), h);
                continue;
            }
            let idle = v.is_some_and(|v| v < 1.0);
            // the part this fan cools is warm right now
            let g = if i.name.key == "gpu_fan" { Group::Gpu } else { Group::Cpu };
            let warm = all.iter().filter(|x| if n.device.group == Group::Gpu { x.device.dir == n.device.dir } else { x.device.group == g }).any(is_warm);
            let known = i.name.key != "fan";
            let still = idle && warm && (known || on_laptop);
            r.say(match n.state {
                State::Asleep | State::Avoided(_) => why(n.state),
                _ if !idle => "",
                _ if warm && (known || on_laptop) => tr("sn.still_warm"),
                _ if n.device.group == Group::Gpu => tr("sn.gpu_stopped"),
                _ if on_laptop => tr("sn.still_cool"),
                _ => tr("sn.still"),
            }, if still { Heat::Warm } else { Heat::Normal });
            // a board's chip lists every connector: those without a name that read zero are one row
            let empty = n.device.connectors && !known && n.peak.get(r.input).copied().flatten() == Some(0.0);
            r.line.row.set_visible(!empty);
            zeros += usize::from(empty);
        }
        self.zeros.set_visible(zeros > 0);
        self.zeros.set_name(&trn("sn.zeros", zeros, &[]));
        for (p, n) in self.parts.iter().zip(all) {
            p.state.set_label(match n.state {
                State::Asleep => tr("sn.asleep"),
                State::Stuck => tr("sn.stuck"),
                State::Avoided(_) => tr("sn.avoided"),
                _ => "",
            });
            // the highest its main reading has been; (a board's inputs have nothing in common)
            let peak = n.device.inputs.iter().zip(&n.peak).filter(|(i, _)| i.main && i.kind == Kind::Temp && !matches!(n.device.group, Group::Board | Group::Other)).filter_map(|(_, v)| *v).reduce(f64::max);
            let what = title(&n.device);
            p.sub.set_label(&match (why(n.state), peak) {
                ("", Some(v)) => format!("{what} · {}", trf("sn.peak", &[&degrees(v)])),
                ("", None) => what,
                (w, _) => format!("{what} · {w}"),
            });
        }
    }
}

/// Temperatures over time on the part's own scale; nothing without limits.
fn trace(h: &[Point], t: Option<&Temp>) -> Option<crate::court::Wave> {
    let t = t?;
    let hot = t.limit?;
    Some(h.iter().map(|p| (p.ago.as_secs_f64(), p.value.map(|v| place(v, t.warm.unwrap_or(hot), hot)))).collect())
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    // the heading is the answer
    let says = status(st);
    // what one can do at once, while a part is at its limit
    let q = do_row(Sign::Glyph("fan"), tr("ht.quiet"), tr("ht.quiet_d"), tr("ht.quiet_do"));
    let qg = group("", "");
    qg.add(&q.row);
    let quiet = qg.root.clone();
    quiet.add_css_class("ht-quiet");
    quiet.set_visible(false);
    let w = Rc::downgrade(st);
    q.button.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            crate::mode::set(&st, "power-saver");
        }
    });
    let (b, l) = (q.button.downgrade(), q.row.downgrade());
    st.power.watch(move |p| {
        let (Some(b), Some(l)) = (b.upgrade(), l.upgrade()) else { return false };
        // (it stays where it is and says that it is done)
        let on = p.active() == "power-saver";
        b.set_visible(p.offers("power-saver"));
        b.set_sensitive(!on);
        l.set_what(tr(if on { "ht.quiet_on" } else { "ht.quiet_d" }));
        true
    });
    let head = Head { says: says.clone(), quiet: quiet.clone(), quiet_do: q.button };

    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("room");
    list.set_valign(gtk::Align::Start);
    let two_g = group(tr("ht.two_min"), "");
    let two = two_g.root.clone();
    let plot = Trace::new(tr("ht.two_min"));
    two_g.add_free(&plot);
    two.set_visible(false);
    let room = group(tr("sn.fans"), "");
    let every = fold(tr("sn.all"), " ");
    if st.take_at().as_deref() == Some("all") {
        every.open(true);
    }
    let all_room = group("", "");
    all_room.add(&every.row);
    let areas = Areas::new(GAP, plan);
    areas.put("g", &list);
    let side = Areas::new(GAP, side_plan);
    side.set_valign(gtk::Align::Start);
    side.put("t", &two);
    side.put("f", &room.root);
    areas.put("r", &side);
    areas.put("a", &all_room.root);
    areas.set_visible(false);
    let out = kit::page(st, &says);
    out.wide(&quiet);
    out.wide(&areas);
    let sc = out.widget();

    let (p, t2) = (plot.downgrade(), two.downgrade());
    super::machine::follow(st, &sc, move |v| {
        let (Some(p), Some(two)) = (p.upgrade(), t2.upgrade()) else { return };
        let mut lines = vec![];
        if let Some(l) = trace(&v.cpu.history, v.cpu.temp.as_ref()) {
            lines.push((tr("part.cpu").to_string(), l));
        }
        if let Some(l) = v.main_gpu().and_then(|g| trace(&g.history, g.temp.as_ref())) {
            lines.push((tr("part.gpu").to_string(), l));
        }
        // (its place is there before its lines are)
        let scaled = |t: Option<&Temp>| t.is_some_and(|t| t.limit.is_some());
        two.set_visible(two.get_visible() || scaled(v.cpu.temp.as_ref()) || scaled(v.main_gpu().and_then(|g| g.temp.as_ref())));
        p.set(lines);
    });

    let view: RefCell<Option<View>> = RefCell::default();
    let monitor = Monitor::start();
    let weak = list.downgrade();
    let win = st.win.downgrade();
    let ticks = Cell::new(0u32);
    let said_none = Cell::new(false);
    // the monitor stops when this closure goes: at the first tick after the page has gone
    glib::timeout_add_local(Duration::from_millis(500), move || {
        let Some(list) = weak.upgrade() else { return glib::ControlFlow::Break };
        let t = ticks.get() + 1;
        ticks.set(t);
        // minimised or covered: nobody looks, so nothing is read
        let seen = win.upgrade().is_some_and(|w| w.is_mapped() && !w.is_suspended());
        monitor.set_visible(seen);
        if !seen {
            return glib::ControlFlow::Continue;
        }
        let all = monitor.latest();
        // the first devices answer within milliseconds; a PC without any says so after two seconds
        if monitor.pending() && t < 4 {
            return glib::ControlFlow::Continue;
        }
        let mut v = view.borrow_mut();
        if all.is_empty() {
            if (!monitor.pending() || t > 5) && (v.is_some() || !said_none.replace(true)) {
                *v = None;
                areas.set_visible(false);
                head.quiet.set_visible(false);
                head.says.say(tr("sn.none"), tr("sn.none_d"));
                head.says.level(None);
            }
            return glib::ControlFlow::Continue;
        }
        if !v.as_ref().is_some_and(|v| v.fits(&all)) {
            *v = Some(build_view(&list, &every, &room, &all));
            areas.set_visible(true);
        }
        if let Some(v) = v.as_ref() {
            v.update(&all, &head);
        }
        glib::ControlFlow::Continue
    });
    sc
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::sensors::Load;

    fn one(group: Group, by_design: bool, v: f64, h: Heat) -> Now {
        let i = Input { kind: Kind::Temp, file: "temp1_input".into(), name: andalus_core::sensors::Name { key: "cpu", arg: String::new() }, main: true, warm: Some(85.0), hot: Some(95.0) };
        let d = Device { dir: "/x".into(), driver: "x".into(), group, title: "Sample".into(), inputs: vec![i], avoided: None, partial: false, connectors: false, smi: false, by_design, every: Duration::from_secs(1) };
        Now { device: Arc::new(d), state: State::Ok, values: vec![Some(v)], peak: vec![Some(v)], heat: vec![h], frozen: false, load: Load::default() }
    }

    #[test]
    fn the_heading_alarms_only_where_something_is_wrong() {
        let t = |n: Now| {
            let (a, _, c) = verdict(&[n]);
            (a, c)
        };
        assert_eq!(t(one(Group::Cpu, true, 50.0, Heat::Normal)), (tr("ht.fine").into(), false));
        // a short rise does not change it
        assert_eq!(t(one(Group::Cpu, false, 99.0, Heat::Normal)), (tr("ht.fine").into(), false));
        // a Ryzen at its limit works as it should
        assert_eq!(t(one(Group::Cpu, true, 95.0, Heat::Hot)), (tr("ht.works").into(), false));
        assert_eq!(t(one(Group::Cpu, false, 99.0, Heat::Hot)), (trf("ht.hot", &[&tr("sn.g_cpu")]), true));
    }

    #[test]
    fn a_part_without_a_scale_stays_away_while_it_is_cool() {
        assert!(always(&one(Group::Drive, false, 40.0, Heat::Normal)) && !always(&one(Group::Network, false, 40.0, Heat::Normal)));
        assert_eq!(stands(&one(Group::Drive, false, 40.0, Heat::Normal)), Some(0));
    }
}
