//! Temperatures and fans: a headline, a tile per important part, the fans, then every sensor.
//! Read only (andalus_core::sensors has the rules); the reading stops when the page is left.
use crate::engine::Level;
use crate::i18n::{tr, trf, trn, try_tr};
use crate::pages::dashinfo::{short_cpu, short_gpu};
use crate::studio::Studio;
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::sensors::{heat, laptop, overall, Device, Group, Heat, Input, Kind, Monitor, Now, Overall, State, Why};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// Points of a tile's line: two minutes, one every two seconds.
const POINTS: usize = 60;

thread_local! {
    static CSS: Cell<bool> = const { Cell::new(false) };
}

fn load_css() {
    if CSS.with(|c| c.replace(true)) {
        return;
    }
    let Some(d) = gdk::Display::default() else { return };
    let p = gtk::CssProvider::new();
    p.load_from_string(include_str!("../sensors.css"));
    gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 12);
}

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

/// The tiles, one per important part: its (device, input), several for the memory modules (which
/// of them sits in which slot is not known).
fn tiles(all: &[Now]) -> Vec<Vec<(usize, usize)>> {
    let mut v: Vec<Vec<(usize, usize)>> = vec![];
    for (d, n) in all.iter().enumerate() {
        if !matches!(n.device.group, Group::Cpu | Group::Gpu | Group::Memory | Group::Drive) || matches!(n.state, State::Avoided(Why::Driver | Why::Disk)) {
            continue;
        }
        // (several: an old processor without a sensor for the whole)
        let main: Vec<_> = n.device.inputs.iter().enumerate().filter(|(_, i)| i.main && i.kind == Kind::Temp).map(|(i, _)| (d, i)).collect();
        match v.last_mut() {
            _ if main.is_empty() => {}
            Some(l) if n.device.group == Group::Memory && all[l[0].0].device.group == Group::Memory => l.extend(main),
            _ => v.push(main),
        }
    }
    v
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

/// A tile's last values; None = a break.
type Line = Rc<RefCell<VecDeque<Option<f64>>>>;

/// What outlives a rebuild (a device came or went): the lines and the opened rows.
#[derive(Default)]
struct Kept {
    lines: BTreeMap<PathBuf, Line>,
    open: Rc<RefCell<BTreeSet<PathBuf>>>,
}

struct Tile {
    at: Vec<(usize, usize)>,
    name: gtk::Label,
    /// the part's own name; the reason while it is not read
    sub: gtk::Label,
    own: String,
    value: gtk::Label,
    peak: gtk::Label,
    line: gtk::DrawingArea,
    points: Line,
}

struct Row {
    device: usize,
    input: usize,
    value: gtk::Label,
    row: adw::ActionRow,
    /// the fans' own list explains a fan that stands still
    fan_list: bool,
}

/// The widgets of one set of devices.
struct View {
    devices: Vec<Arc<Device>>,
    head: gtk::Label,
    head_sub: gtk::Label,
    head_icon: gtk::Image,
    /// the row for a board's connectors that read zero
    zeros: adw::ActionRow,
    tiles: Vec<Tile>,
    rows: Vec<Row>,
    /// per device: its row among all sensors and the word at its end
    parts: Vec<(adw::ExpanderRow, gtk::Label)>,
}

/// The last two minutes as a thin line; the scale is the same for every part (20 °C to its limit).
fn sparkline(points: &Line, top: f64) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::new();
    a.add_css_class("sn-line");
    a.set_content_height(34);
    a.set_hexpand(true);
    a.set_accessible_role(gtk::AccessibleRole::Presentation);
    let p = points.clone();
    a.set_draw_func(move |a, c, w, h| {
        let (w, h) = (w as f64, h as f64);
        let ink = a.color();
        let rtl = a.direction() == gtk::TextDirection::Rtl;
        let p = p.borrow();
        let step = w / (POINTS - 1) as f64;
        let from = POINTS.saturating_sub(p.len());
        c.set_line_width(1.5);
        c.set_line_join(gtk::cairo::LineJoin::Round);
        c.set_source_rgba(ink.red() as f64, ink.green() as f64, ink.blue() as f64, 0.7);
        let mut pen = false;
        for (i, v) in p.iter().enumerate() {
            let Some(v) = v else {
                pen = false;
                continue;
            };
            // time runs with the reading direction
            let x = (from + i) as f64 * step;
            let x = if rtl { w - x } else { x };
            let y = h - 2.0 - ((v - 20.0) / (top - 20.0)).clamp(0.0, 1.0) * (h - 4.0);
            if pen {
                c.line_to(x, y);
            } else {
                c.move_to(x, y);
            }
            pen = true;
        }
        let _ = c.stroke();
    });
    a
}

fn tile(name: &str, sub: &str, top: f64, at: Vec<(usize, usize)>, points: Line) -> (gtk::Box, Tile) {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.add_css_class("card");
    b.add_css_class("stat");
    b.set_hexpand(true);
    let n = label(name, &["stat-label"]);
    b.append(&n);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let v = label("–", &["stat-value", "numeric"]);
    v.set_wrap(false);
    v.set_hexpand(false);
    line.append(&v);
    let l = sparkline(&points, top);
    l.set_valign(gtk::Align::Center);
    line.append(&l);
    b.append(&line);
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let s = label(sub, &["sn-foot"]);
    s.set_wrap(false);
    s.set_ellipsize(gtk::pango::EllipsizeMode::End);
    s.set_hexpand(true);
    s.set_tooltip_text(Some(&widgets::plain(sub)));
    foot.append(&s);
    let peak = label("", &["sn-foot", "numeric"]);
    peak.set_wrap(false);
    peak.set_tooltip_text(Some(tr("sn.peak_tip")));
    foot.append(&peak);
    b.append(&foot);
    (b, Tile { at, name: n, sub: s, own: sub.to_string(), value: v, peak, line: l, points })
}

fn build_view(body: &gtk::Box, all: &[Now], keep: &mut Kept) -> View {
    // the headline
    let card = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    card.add_css_class("card");
    card.add_css_class("sn-head");
    let head_icon = widgets::level_icon(Level::Ok);
    head_icon.set_pixel_size(22);
    card.append(&head_icon);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 2);
    t.set_hexpand(true);
    let head = label("", &["sn-headline"]);
    let head_sub = label("", &["sn-foot"]);
    t.append(&head);
    t.append(&head_sub);
    card.append(&t);
    body.append(&card);

    // the important parts
    let flow = gtk::FlowBox::new();
    flow.add_css_class("stats");
    flow.set_homogeneous(true);
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_max_children_per_line(4);
    flow.set_column_spacing(12);
    flow.set_row_spacing(12);
    let mut ts = vec![];
    for at in tiles(all) {
        let (d, i) = at[0];
        let dev = &all[d].device;
        let top = dev.inputs[i].hot.unwrap_or(95.0) + 5.0;
        let sub = if at.len() > 1 && dev.group == Group::Memory { tr("sn.ram_hottest").to_string() } else { title(dev) };
        let points = keep.lines.entry(dev.dir.clone()).or_default().clone();
        let (w, t) = tile(group_name(dev.group), &sub, top, at, points);
        let c = gtk::FlowBoxChild::new();
        c.set_focusable(false);
        c.set_child(Some(&w));
        flow.append(&c);
        ts.push(t);
    }
    if !ts.is_empty() {
        body.append(&flow);
    }

    let cols = crate::column::Cols::new();
    let air = gtk::Box::new(gtk::Orientation::Vertical, 24);
    cols.append(&air);
    body.append(&cols);
    // the fans
    let mut rows = vec![];
    let reading = |i: &Input, name: String, device: usize, input: usize, fan_list: bool| {
        let r = widgets::action_row(&name, "");
        let v = label(&value(i, None), &["numeric"]);
        v.set_wrap(false);
        r.add_suffix(&v);
        Row { device, input, value: v, row: r, fan_list }
    };
    let fans = widgets::group(tr("sn.fans"), "");
    let mut board_fan = false;
    let mut any_fan = false;
    for (d, n) in all.iter().enumerate() {
        for (i, inp) in n.device.inputs.iter().enumerate().filter(|(_, i)| i.kind != Kind::Temp) {
            board_fan |= n.device.group != Group::Gpu;
            any_fan = true;
            let r = reading(inp, input_name(inp), d, i, true);
            fans.add(&r.row);
            rows.push(r);
        }
    }
    let zeros = widgets::action_row("", tr("sn.zeros_d"));
    fans.add(&zeros);
    if any_fan {
        air.append(&fans);
    }
    if !board_fan && all.iter().any(|n| n.device.group == Group::Cpu) {
        let (a, b) = if laptop() { ("sn.nofan_laptop", "sn.nofan_laptop_d") } else { ("sn.nofan", "sn.nofan_d") };
        air.append(&widgets::notice(Level::Info, tr(a), tr(b)));
    }

    // everything
    let g = widgets::group(tr("sn.all"), tr("sn.readonly"));
    let mut parts = vec![];
    for (d, n) in all.iter().enumerate() {
        let e = adw::ExpanderRow::new();
        e.set_use_markup(false);
        e.set_title(group_name(n.device.group));
        e.set_subtitle(&title(&n.device));
        let dir = n.device.dir.clone();
        e.set_expanded(keep.open.borrow().contains(&dir));
        let open = keep.open.clone();
        e.connect_expanded_notify(move |e| {
            if e.is_expanded() {
                open.borrow_mut().insert(dir.clone());
            } else {
                open.borrow_mut().remove(&dir);
            }
        });
        e.add_prefix(&widgets::sym(group_icon(n.device.group)));
        let v = label("", &["numeric"]);
        v.set_wrap(false);
        e.add_suffix(&v);
        for (i, inp) in n.device.inputs.iter().enumerate() {
            let r = reading(inp, input_name(inp), d, i, false);
            e.add_row(&r.row);
            rows.push(r);
        }
        g.add(&e);
        parts.push((e, v));
    }
    cols.append(&g);
    View { devices: all.iter().map(|n| n.device.clone()).collect(), head, head_sub, head_icon, zeros, tiles: ts, rows, parts }
}

impl View {
    fn fits(&self, all: &[Now]) -> bool {
        self.devices.len() == all.len() && self.devices.iter().zip(all).all(|(a, b)| Arc::ptr_eq(a, &b.device))
    }

    fn update(&self, all: &[Now], point: bool) {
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
        self.head.set_label(&title_);
        self.head_sub.set_label(&sub);
        self.head_sub.set_visible(!sub.is_empty());
        self.head_icon.set_icon_name(Some(icon));
        for c in ["level-ok", "level-info", "level-warn", "level-fail"] {
            self.head_icon.remove_css_class(c);
        }
        self.head_icon.add_css_class(class);

        for t in &self.tiles {
            let most = |a: Option<f64>, b: Option<f64>| match (a, b) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
            let v = t.at.iter().fold(None, |m, (d, i)| most(m, all[*d].values.get(*i).copied().flatten()));
            let peak = t.at.iter().fold(None, |m, (d, i)| most(m, all[*d].peak.get(*i).copied().flatten()));
            // the whole part's: a card whose hottest spot is at the limit is not fine
            let h = t.at.iter().flat_map(|(d, _)| all[*d].heat.iter()).max().copied().unwrap_or(Heat::Normal);
            let n = &all[t.at[0].0];
            let i = &n.device.inputs[t.at[0].1];
            match n.state {
                State::Asleep => t.value.set_label(tr("sn.asleep")),
                State::Stuck => t.value.set_label(tr("sn.stuck")),
                State::Avoided(_) => t.value.set_label(tr("sn.avoided")),
                _ => t.value.set_label(&value(i, v)),
            }
            paint(&t.value, h);
            t.name.set_label(&match heat_word(h) {
                "" => group_name(n.device.group).to_string(),
                w => format!("{} · {w}", group_name(n.device.group)),
            });
            t.sub.set_label(match why(n.state) {
                "" => &t.own,
                w => w,
            });
            t.peak.set_label(&peak.map(|p| trf("sn.peak", &[&degrees(p)])).unwrap_or_default());
            if point {
                let mut p = t.points.borrow_mut();
                while p.len() >= POINTS {
                    p.pop_front();
                }
                p.push_back(v);
                drop(p);
                t.line.queue_draw();
            }
        }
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
                r.row.set_subtitle(heat_word(h));
                continue;
            }
            let idle = v.is_some_and(|v| v < 1.0);
            // the part this fan cools is warm right now
            let g = if i.name.key == "gpu_fan" { Group::Gpu } else { Group::Cpu };
            let warm = all.iter().filter(|x| if n.device.group == Group::Gpu { x.device.dir == n.device.dir } else { x.device.group == g }).any(is_warm);
            let known = i.name.key != "fan";
            r.row.set_subtitle(match n.state {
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
            r.row.set_visible(!empty);
            zeros += usize::from(empty);
        }
        self.zeros.set_visible(zeros > 0);
        self.zeros.set_title(&trn("sn.zeros", zeros, &[]));
        for ((e, l), n) in self.parts.iter().zip(all) {
            let hottest = n.device.inputs.iter().zip(&n.values).filter(|(i, _)| i.kind == Kind::Temp).filter_map(|(_, v)| *v).fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.max(v))));
            l.set_label(&match n.state {
                State::Asleep => tr("sn.asleep").into(),
                State::Stuck => tr("sn.stuck").into(),
                State::Avoided(_) => tr("sn.avoided").into(),
                // a board's inputs have nothing in common: no "hottest" of them
                _ if matches!(n.device.group, Group::Board | Group::Other) && n.device.inputs.len() > 1 => String::new(),
                _ => hottest.map(degrees).unwrap_or_default(),
            });
            e.set_subtitle(&match why(n.state) {
                "" => title(&n.device),
                w => format!("{} · {w}", title(&n.device)),
            });
        }
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    load_css();
    let (page, body) = widgets::page(tr("page.sensors"), tr("sn.sub"));
    let content = gtk::Box::new(gtk::Orientation::Vertical, 24);
    content.append(&widgets::spinner_box(tr("sn.reading")));
    body.append(&content);

    let view: RefCell<Option<View>> = RefCell::default();
    let kept = RefCell::new(Kept::default());
    let monitor = Monitor::start();
    let weak = content.downgrade();
    let win = st.win.downgrade();
    let ticks = Cell::new(0u32);
    let was_seen = Cell::new(true);
    let said_none = Cell::new(false);
    let page_weak = page.downgrade();
    // the monitor stops when this closure goes: at the first tick after the page has gone
    glib::timeout_add_local(Duration::from_millis(500), move || {
        let Some(content) = weak.upgrade() else { return glib::ControlFlow::Break };
        let t = ticks.get() + 1;
        ticks.set(t);
        // minimised or covered: nobody looks, so nothing is read
        let seen = win.upgrade().is_some_and(|w| w.is_mapped() && !w.is_suspended());
        monitor.set_visible(seen);
        if !seen {
            if was_seen.replace(false) {
                // the line does not run across the time nobody looked
                for l in kept.borrow().lines.values() {
                    l.borrow_mut().push_back(None);
                }
            }
            return glib::ControlFlow::Continue;
        }
        was_seen.set(true);
        let all = monitor.latest();
        // the first devices answer within milliseconds; a PC without any says so after two seconds
        if monitor.pending() && t < 4 {
            return glib::ControlFlow::Continue;
        }
        let mut v = view.borrow_mut();
        if all.is_empty() {
            if !monitor.pending() && (v.is_some() || !said_none.replace(true)) {
                *v = None;
                widgets::clear(&content);
                content.append(&widgets::notice(Level::Info, tr("sn.none"), tr("sn.none_d")));
            }
            return glib::ControlFlow::Continue;
        }
        if !v.as_ref().is_some_and(|v| v.fits(&all)) {
            // the same place on the page afterwards
            let at = page_weak.upgrade().map(|p| (p.vadjustment().value(), p));
            widgets::clear(&content);
            *v = Some(build_view(&content, &all, &mut kept.borrow_mut()));
            if let Some((y, p)) = at.filter(|(y, _)| *y > 0.0) {
                glib::idle_add_local_once(move || p.vadjustment().set_value(y));
            }
        }
        if let Some(v) = v.as_ref() {
            v.update(&all, t.is_multiple_of(4));
        }
        glib::ControlFlow::Continue
    });
    page.upcast()
}
