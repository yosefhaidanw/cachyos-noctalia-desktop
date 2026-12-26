//! Temperatures and fans: whether all is well, every sensor by part, and the fans beside them. (The
//! parts' last two minutes are on the Performance pages.)
//! Read only (andalus_core::sensors has the rules); the reading stops when the page is left.
use crate::engine::Level;
use crate::i18n::{tr, trf, trn, try_tr};
use crate::pages::dashinfo::{short_cpu, short_gpu};
use super::home::heading;
use crate::studio::Studio;
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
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
        Group::Cpu => ltr(&short_cpu(&d.title)),
        Group::Gpu => ltr(&short_gpu(&d.title)),
        _ => ltr(&d.title),
    }
}

/// A part in a sentence: by its own name when there is more than one of its kind.
fn part(all: &[Now], d: usize) -> String {
    let dev = &all[d].device;
    if dev.group == Group::Drive || all.iter().filter(|n| n.device.group == dev.group).count() > 1 && dev.group != Group::Memory {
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

fn heat_class(h: Heat) -> &'static str {
    match h {
        Heat::Normal => "",
        Heat::Warm => "level-warn",
        Heat::Hot => "level-fail",
    }
}

fn paint(l: &impl IsA<gtk::Widget>, h: Heat) {
    for c in ["level-warn", "level-fail"] {
        l.remove_css_class(c);
    }
    if h != Heat::Normal {
        l.add_css_class(heat_class(h));
    }
}

/// A reading: its name with a word about it, and its value at the end of the line.
struct Row {
    device: usize,
    input: usize,
    value: gtk::Label,
    root: gtk::Box,
    note: gtk::Label,
    /// the fans' own list explains a fan that stands still
    fan_list: bool,
}

impl Row {
    fn new(i: &Input, device: usize, input: usize, fan_list: bool) -> Row {
        let (root, note) = line(&input_name(i), "");
        let v = label(&value(i, None), &["numeric", "sn-value"]);
        v.set_wrap(false);
        root.append(&v);
        Row { device, input, value: v, root, note, fan_list }
    }

    fn say(&self, text: &str) {
        self.note.set_label(text);
        self.note.set_visible(!text.is_empty());
    }
}

/// A line of a list: its name, and what is said about it under it.
fn line(name: &str, note: &str) -> (gtk::Box, gtk::Label) {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    root.add_css_class("sn-row");
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.append(&label(name, &["know-t"]));
    let n = label(note, &["know-d"]);
    n.set_visible(!note.is_empty());
    t.append(&n);
    root.append(&t);
    (root, n)
}

/// A part among the sensors: its state in a word (nothing while it is read), and what it is.
struct Part {
    state: gtk::Label,
    sub: gtk::Label,
}

/// The widgets of one set of devices.
struct View {
    devices: Vec<Arc<Device>>,
    /// the line for a board's connectors that read zero
    zeros: gtk::Box,
    rows: Vec<Row>,
    parts: Vec<Part>,
}

/// Where the page says whether all is well.
struct Head {
    icon: gtk::Image,
    title: gtk::Label,
    sub: gtk::Label,
}

fn build_view(body: &gtk::Box, room: &gtk::Box, all: &[Now]) -> View {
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
            b.append(&r.root);
            rows.push(r);
        }
        // (a board that only has fans has them in the room)
        if n.device.inputs.iter().any(|i| i.kind == Kind::Temp) || n.device.inputs.is_empty() {
            cols.append(&b);
        }
        parts.push(Part { state, sub });
    }
    body.append(&cols);

    // the fans
    widgets::clear(room);
    room.append(&heading(tr("sn.fans")));
    let mut board_fan = false;
    for (d, n) in all.iter().enumerate() {
        for (i, inp) in n.device.inputs.iter().enumerate().filter(|(_, i)| i.kind != Kind::Temp) {
            board_fan |= n.device.group != Group::Gpu;
            let r = Row::new(inp, d, i, true);
            room.append(&r.root);
            rows.push(r);
        }
    }
    let (zeros, _) = line("", tr("sn.zeros_d"));
    room.append(&zeros);
    if !board_fan && all.iter().any(|n| n.device.group == Group::Cpu) {
        let (a, b) = if laptop() { ("sn.nofan_laptop", "sn.nofan_laptop_d") } else { ("sn.nofan", "sn.nofan_d") };
        room.append(&line(tr(a), tr(b)).0);
    }
    room.append(&label(tr("sn.readonly"), &["know-d", "sn-only"]));
    View { devices: all.iter().map(|n| n.device.clone()).collect(), zeros, rows, parts }
}

impl View {
    fn fits(&self, all: &[Now]) -> bool {
        self.devices.len() == all.len() && self.devices.iter().zip(all).all(|(a, b)| Arc::ptr_eq(a, &b.device))
    }

    fn update(&self, all: &[Now], head: &Head) {
        // "Hottest spot: 108 °C." when it is not the one in the tile
        let at = |d: usize, i: usize| {
            let (n, inp) = (&all[d], &all[d].device.inputs[i]);
            if inp.main { String::new() } else { format!("{}: {}. ", input_name(inp), value(inp, n.values.get(i).copied().flatten())) }
        };
        const OK: (&str, &str) = ("studio-status-ok-symbolic", "level-ok");
        const INFO: (&str, &str) = ("studio-status-info-symbolic", "level-info");
        const WARM: (&str, &str) = ("studio-status-attention-symbolic", "level-warn");
        const HOT: (&str, &str) = ("studio-status-problem-symbolic", "level-fail");
        let ((icon, class), title_, sub) = match overall(all) {
            Overall::Hot(d, i) => (HOT, trf("sn.hot", &[&part(all, d)]), at(d, i) + tr(if all[d].device.by_design { "sn.hot_amd" } else { "sn.hot_d" })),
            Overall::Warm(d, i) => (WARM, trf("sn.warm", &[&part(all, d)]), at(d, i) + tr("sn.warm_d")),
            Overall::Rising => (INFO, tr("sn.rising").into(), tr("sn.rising_d").into()),
            Overall::NoCpu => (INFO, tr("sn.nocpu").into(), tr("sn.nocpu_d").into()),
            Overall::Frozen => (WARM, tr("sn.frozen").into(), tr("sn.frozen_d").into()),
            Overall::Silent(d) => (INFO, trf("sn.silent", &[&part(all, d)]), tr("sn.silent_d").into()),
            Overall::NoLimits => (INFO, tr("sn.nolimits").into(), tr("sn.nolimits_d").into()),
            Overall::Normal => (OK, tr("sn.fine").into(), String::new()),
        };
        head.title.set_label(&title_);
        head.sub.set_label(if sub.is_empty() { tr("sn.sub") } else { &sub });
        head.icon.set_visible(true);
        head.icon.set_icon_name(Some(icon));
        for c in ["level-ok", "level-info", "level-warn", "level-fail"] {
            head.icon.remove_css_class(c);
        }
        head.icon.add_css_class(class);

        let mut zeros = 0;
        let on_laptop = laptop();
        let is_warm = |n: &Now| n.device.inputs.iter().zip(&n.values).any(|(i, v)| v.is_some_and(|v| heat(i, v) > Heat::Normal));
        for r in &self.rows {
            let n = &all[r.device];
            let i = &n.device.inputs[r.input];
            let v = n.values.get(r.input).copied().flatten();
            let h = n.heat.get(r.input).copied().unwrap_or(Heat::Normal);
            r.value.set_label(&value(i, v));
            paint(&r.value, h);
            if !r.fan_list {
                // (most NVIDIA cards never tell the temperature of their memory)
                r.root.set_visible(v.is_some() || i.main || !n.values.iter().any(Option::is_some));
                r.say(heat_word(h));
                continue;
            }
            let idle = v.is_some_and(|v| v < 1.0);
            // the part this fan cools is warm right now
            let g = if i.name.key == "gpu_fan" { Group::Gpu } else { Group::Cpu };
            let warm = all.iter().filter(|x| if n.device.group == Group::Gpu { x.device.dir == n.device.dir } else { x.device.group == g }).any(is_warm);
            let known = i.name.key != "fan";
            r.say(match n.state {
                State::Asleep | State::Avoided(_) => why(n.state),
                _ if !idle => "",
                _ if warm && (known || on_laptop) => tr("sn.still_warm"),
                _ if n.device.group == Group::Gpu => tr("sn.gpu_stopped"),
                _ if on_laptop => tr("sn.still_cool"),
                _ => tr("sn.still"),
            });
            if idle && warm && (known || on_laptop) {
                paint(&r.value, Heat::Warm);
            }
            // a board's chip lists every connector: those without a name that read zero are one row
            let empty = n.device.connectors && !known && n.peak.get(r.input).copied().flatten() == Some(0.0);
            r.root.set_visible(!empty);
            zeros += usize::from(empty);
        }
        self.zeros.set_visible(zeros > 0);
        if let Some(l) = self.zeros.first_child().and_then(|t| t.first_child()).and_downcast::<gtk::Label>() {
            l.set_label(&trn("sn.zeros", zeros, &[]));
        }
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

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    // the heading is the answer
    let top = super::title(tr("page.sensors"), tr("sn.reading"));
    let (page, c, room) = super::court_and_room(&top);
    let icon = widgets::level_icon(Level::Ok);
    icon.set_visible(false);
    let (Some(t), Some(sub)) = (top.first_child().and_downcast::<gtk::Label>(), top.last_child().and_downcast::<gtk::Label>()) else { return page.upcast() };
    top.remove(&t);
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    h.add_css_class("answer-line");
    h.append(&icon);
    h.append(&t);
    top.prepend(&h);
    let head = Head { icon, title: t, sub };
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&content);
    page.put("r", &room);
    room.set_visible(false);

    let view: RefCell<Option<View>> = RefCell::default();
    let monitor = Monitor::start();
    let weak = content.downgrade();
    let win = st.win.downgrade();
    let ticks = Cell::new(0u32);
    let said_none = Cell::new(false);
    let page_weak = c.downgrade();
    // the monitor stops when this closure goes: at the first tick after the page has gone
    glib::timeout_add_local(Duration::from_millis(500), move || {
        let Some(content) = weak.upgrade() else { return glib::ControlFlow::Break };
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
            // (without one device the monitor goes on waiting for the first)
            if (!monitor.pending() || t > 5) && (v.is_some() || !said_none.replace(true)) {
                *v = None;
                widgets::clear(&content);
                room.set_visible(false);
                head.icon.set_visible(false);
                head.title.set_label(tr("sn.none"));
                head.sub.set_label(tr("sn.none_d"));
            }
            return glib::ControlFlow::Continue;
        }
        if !v.as_ref().is_some_and(|v| v.fits(&all)) {
            // the same place on the page afterwards
            let at = page_weak.upgrade().and_then(|c| c.ancestor(gtk::ScrolledWindow::static_type())).and_downcast::<gtk::ScrolledWindow>().map(|p| (p.vadjustment().value(), p));
            widgets::clear(&content);
            *v = Some(build_view(&content, &room, &all));
            room.set_visible(true);
            if let Some((y, p)) = at.filter(|(y, _)| *y > 0.0) {
                glib::idle_add_local_once(move || p.vadjustment().set_value(y));
            }
        }
        if let Some(v) = v.as_ref() {
            v.update(&all, &head);
        }
        glib::ControlFlow::Continue
    });
    page.upcast()
}
