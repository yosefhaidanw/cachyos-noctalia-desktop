//! A part's own page beside the machine (its values, the last minutes, what one can do, where to
//! look when something is wrong) and the overview of all parts. Values are readings or say that
//! there is none; what is offered is what the PC's own services do.
use super::machine::{celsius, disk_name, found, installed, line, memory, part_icon, part_name, parts, percent, power_word, space, speed, Update};
use super::sensors::name_text;
use crate::chart::Chart;
use crate::column::Foot;
use crate::engine;
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, trn};
use crate::stage::Stage;
use crate::studio::{Studio, TOP};
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{self, MemoryUser, Point, Values, Whose, HISTORY};
use andalus_core::sensors::{Heat, State};
use andalus_core::shape::Part;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// How often the list of memory users is read anew while its page is open (it costs 0.1 s of
/// processor time).
const USERS_EVERY: Duration = Duration::from_secs(10);

/// The system monitors we know, first one installed wins.
const MONITORS: [&str; 4] = ["org.kde.plasma-systemmonitor.desktop", "io.missioncenter.MissionCenter.desktop", "net.nokyan.Resources.desktop", "org.gnome.SystemMonitor.desktop"];

fn scroller(col: &gtk::Box) -> gtk::Widget {
    col.add_css_class("side");
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(col).vexpand(true).build();
    sc.set_margin_top(TOP);
    sc.upcast()
}

fn heading(col: &gtk::Box, text: &str) {
    let l = label(text, &["part-h"]);
    l.set_accessible_role(gtk::AccessibleRole::Heading);
    col.append(&l);
}

/// A row that opens something: name, a line under it, a chevron (or the "outside" sign).
fn way(st: &Rc<Studio>, title: &str, sub: &str, icon: &'static str, f: impl Fn(&Rc<Studio>) + 'static) -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.append(&label(title, &["need-title"]));
    if !sub.is_empty() {
        t.append(&label(sub, &["need-sub"]));
    }
    b.append(&t);
    b.append(&Glyph::new(icon, 18));
    let r = gtk::Button::builder().child(&b).build();
    r.add_css_class("way-row");
    r.update_property(&[gtk::accessible::Property::Label(title), gtk::accessible::Property::Description(sub)]);
    let w = Rc::downgrade(st);
    r.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            f(&st);
        }
    });
    r
}

/// To one of the repair tools, which then checks at once.
fn repair(st: &Rc<Studio>, title: &str, sub: &str, tool: &'static str) -> gtk::Button {
    way(st, title, sub, "chev", move |st| st.go_at("troubleshoot", Some(tool.into())))
}

fn hair() -> gtk::Separator {
    gtk::Separator::new(gtk::Orientation::Horizontal)
}

/// A row that only says something.
fn fact(title: &str, value: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.add_css_class("fine");
    let t = label(title, &[]);
    t.set_hexpand(true);
    b.append(&t);
    let v = label(value, &["row-word"]);
    v.set_xalign(1.0);
    b.append(&v);
    b
}

fn quiet(col: &gtk::Box, text: &str) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.add_css_class("part-quiet");
    b.set_margin_top(20);
    let g = Glyph::new("shield", 18);
    g.set_valign(gtk::Align::Start);
    b.append(&g);
    let l = label(text, &[]);
    l.set_hexpand(true);
    b.append(&l);
    col.append(&b);
}

/// The three values under the name.
struct Vals(Vec<(gtk::Label, gtk::Label)>);

impl Vals {
    fn new(col: &gtk::Box) -> Vals {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        row.set_homogeneous(true);
        row.set_margin_top(18);
        // (the values stand on one line; the row itself takes no spare height)
        row.set_vexpand(false);
        let v = (0..3)
            .map(|_| {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
                let (n, k) = (label("", &["val-n"]), label("", &["val-k"]));
                n.set_valign(gtk::Align::End);
                n.set_vexpand(true);
                b.append(&n);
                b.append(&k);
                row.append(&b);
                (n, k)
            })
            .collect();
        col.append(&row);
        Vals(v)
    }

    /// (value, what it is, the value is a word)
    fn set(&self, v: [(String, &str, bool); 3]) {
        for ((n, k), (value, name, word)) in self.0.iter().zip(v) {
            n.set_text(&value);
            k.set_text(name);
            n.set_css_classes(if word { &["val-w"] } else { &["val-n"] });
            if let Some(b) = n.parent() {
                b.set_opacity(if value.is_empty() { 0.0 } else { 1.0 });
            }
        }
    }
}

fn read_or(v: Option<String>) -> (String, bool) {
    v.map_or_else(|| (tr("mach.no_reading").into(), true), |v| (v, false))
}

fn points(h: &[Point]) -> Vec<(f64, Option<f64>)> {
    h.iter().map(|p| (p.ago.as_secs_f64(), p.value)).collect()
}

/// The last two minutes of a temperature; not there while there is nothing to draw (a sleeping
/// card, no sensor).
struct HeatChart(gtk::Label, Chart);

impl HeatChart {
    fn set(&self, h: &[Point]) {
        let any = h.iter().any(|p| p.value.is_some());
        self.0.set_visible(any);
        self.1.set_visible(any);
        if any {
            self.1.set(points(h), HISTORY.as_secs_f64(), None);
        }
    }
}

fn heat_chart(col: &gtk::Box) -> HeatChart {
    let l = label(tr("part.chart_heat"), &["part-h"]);
    col.append(&l);
    let c = Chart::new(tr("part.chart_heat"), 30.0, 90.0, "°", (tr("part.two_min"), tr("part.now")));
    c.set_margin_top(6);
    col.append(&c);
    HeatChart(l, c)
}

pub fn page(st: &Rc<Studio>, p: Part, first: &Values) -> (gtk::Widget, Update) {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let up = widgets::up_button();
    let w = Rc::downgrade(st);
    up.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go_up();
        }
    });
    col.append(&up);
    let title = label(part_name(p), &["part-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    col.append(&title);
    let model = label("", &["part-model"]);
    col.append(&model);
    let body: Box<dyn Fn(&Values) -> String> = match p {
        Part::Cpu => cpu(st, &col),
        Part::Gpu => gpu(st, &col, first),
        Part::Ram => ram(st, &col),
        Part::Disk => disk(st, &col),
        Part::Fans => fans(st, &col),
        Part::Battery => battery(st, &col),
    };
    let update = move |v: &Values| {
        let m = body(v);
        model.set_visible(!m.is_empty());
        model.set_text(&m);
    };
    (scroller(&col), Box::new(update))
}

fn ways(col: &gtk::Box, name: &str, rows: Vec<gtk::Button>) {
    if rows.is_empty() {
        return;
    }
    heading(col, name);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("ways");
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            let h = hair();
            r.bind_property("visible", &h, "visible").sync_create().build();
            b.append(&h);
        }
        b.append(r);
    }
    col.append(&b);
}

type Body = Box<dyn Fn(&Values) -> String>;

fn cpu(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let vals = Vals::new(col);
    let chart = heat_chart(col);
    let (wide, tight) = (st.power.switch(st, false), st.power.switch(st, true));
    wide.add_css_class("slim");
    tight.add_css_class("slim");
    let h = label(tr("part.mode"), &["part-h"]);
    // the switch hides itself where the PC has no power modes; its heading goes with it
    wide.bind_property("visible", &h, "visible").sync_create().build();
    let modes = Foot::new(&wide, &tight, None);
    modes.set_margin_top(6);
    col.append(&h);
    col.append(&modes);
    ways(col, tr("part.do"), vec![way(st, tr("part.tune_cpu"), tr("part.tune_cpu_d"), "chev", |st| st.go_at("tweaks", Some("performance".into())))]);
    ways(col, tr("part.wrong"), vec![repair(st, tr("part.stutter"), tr("part.stutter_d"), "shader-cache")]);
    quiet(col, tr("part.cpu_quiet"));
    Box::new(move |v| {
        let c = &v.cpu;
        let (t, tw) = if c.frozen { (tr("mach.no_reading").into(), true) } else { read_or(c.temp.as_ref().map(celsius)) };
        let (l, lw) = read_or(c.load.map(percent));
        let (g, gw) = read_or(c.ghz.map(|g| stat_text(&format!("{g:.1} GHz"))));
        vals.set([(t, tr("part.temp"), tw), (l, tr("part.load"), lw), (g, tr("part.clock"), gw)]);
        chart.set(&c.history);
        c.name.as_deref().map(ltr).unwrap_or_default()
    })
}

fn gpu(st: &Rc<Studio>, col: &gtk::Box, first: &Values) -> Body {
    let vals = Vals::new(col);
    let chart = heat_chart(col);
    let more = gtk::Box::new(gtk::Orientation::Vertical, 0);
    more.set_margin_top(14);
    col.append(&more);
    let mut checks = vec![repair(st, tr("part.driver"), tr("part.driver_d"), "gpu")];
    checks.push(repair(st, tr("part.stutter"), tr("part.stutter_d"), "shader-cache"));
    ways(col, tr("part.wrong"), checks);
    if first.main_gpu().is_some_and(|g| g.separate != Some(false)) {
        quiet(col, tr("part.gpu_quiet"));
    }
    let shown = RefCell::new(vec![]);
    Box::new(move |v| {
        let Some(g) = v.main_gpu() else {
            vals.set([(tr("mach.no_reading").into(), "", true), (String::new(), "", false), (String::new(), "", false)]);
            return String::new();
        };
        let asleep = g.state == State::Asleep;
        let (t, tw) = read_or(g.temp.as_ref().map(celsius));
        let t = if asleep { (tr("sn.asleep").into(), tr("mach.asleep_d"), true) } else { (t, tr("part.temp"), tw) };
        let l = g.load.map_or((String::new(), "", false), |l| (percent(l), tr("part.load"), false));
        let f = match g.fan {
            Some(s) if s.stopped() => (tr("sn.stopped").to_string(), if g.temp.as_ref().is_none_or(|t| t.heat == Heat::Normal) { tr("part.fans_cool") } else { tr("part.fans") }, true),
            Some(live::Speed::Rpm(r)) => (stat_text(&format!("{r:.0}")), tr("part.fans_rpm"), false),
            Some(live::Speed::Percent(p)) => (percent(p), tr("part.fans"), false),
            None => (String::new(), "", false),
        };
        vals.set([t, l, f]);
        chart.set(&g.history);
        // its memory, and the other graphics of this PC
        let mut rows: Vec<(String, String)> = vec![];
        if let (Some(u), Some(t), true) = (g.vram_used, g.vram_total, g.separate != Some(false)) {
            rows.push((tr("sn.gpu_mem").into(), trf("part.of", &[&memory(u), &memory(t)])));
        }
        for o in v.gpus.iter().filter(|o| o.id != g.id) {
            let name = if o.separate == Some(false) { tr("part.gpu_inside").to_string() } else { o.name.as_deref().map(ltr).unwrap_or_else(|| tr("part.gpu").into()) };
            let value = if o.state == State::Asleep { tr("sn.asleep").to_string() } else { o.temp.as_ref().map(celsius).unwrap_or_default() };
            rows.push((name, value));
        }
        if *shown.borrow() != rows {
            widgets::clear(&more);
            for (k, v) in &rows {
                more.append(&fact(k, v));
            }
            shown.replace(rows);
        }
        if g.separate == Some(false) { tr("mach.in_cpu").into() } else { g.name.as_deref().map(ltr).unwrap_or_default() }
    })
}

/// The program's name and picture as its desktop file has them.
fn user_row(u: &MemoryUser, most: u64) -> gtk::Widget {
    let app = u.desktop.as_ref().and_then(|d| gio::DesktopAppInfo::new(&format!("{d}.desktop")));
    let name = app.as_ref().map(|a| a.display_name().to_string()).unwrap_or_else(|| ltr(&u.name));
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.add_css_class("fine");
    let i = gtk::Image::new();
    i.set_pixel_size(22);
    match app.as_ref().and_then(|a| a.icon()) {
        Some(icon) => i.set_from_gicon(&icon),
        None => i.set_icon_name(Some("application-x-executable-symbolic")),
    }
    b.append(&i);
    let l = gtk::Label::new(Some(&name));
    l.set_xalign(0.0);
    l.set_width_chars(12);
    l.set_max_width_chars(12);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_tooltip_text(Some(&trn("part.processes", u.processes, &[])));
    b.append(&l);
    let bar = gtk::LevelBar::new();
    bar.add_css_class("use");
    for o in ["low", "high", "full"] {
        bar.remove_offset_value(Some(o));
    }
    bar.set_hexpand(true);
    bar.set_valign(gtk::Align::Center);
    bar.set_value(u.bytes as f64 / most.max(1) as f64);
    bar.set_accessible_role(gtk::AccessibleRole::Presentation);
    b.append(&bar);
    // shared memory is counted in full for programs of other users: "about"
    let v = gtk::Label::new(Some(&if u.exact { memory(u.bytes) } else { stat_text(&format!("≈ {}", memory(u.bytes).trim_matches('\u{200e}'))) }));
    v.set_width_chars(9);
    v.set_xalign(1.0);
    b.append(&v);
    b.upcast()
}

fn ram(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let vals = Vals::new(col);
    heading(col, tr("part.ram_top"));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.append(&widgets::spinner_box(tr("common.loading")));
    col.append(&list);
    if let Some(app) = MONITORS.iter().find_map(|m| gio::DesktopAppInfo::new(m)) {
        ways(
            col,
            tr("part.do"),
            vec![way(st, tr("part.ram_show"), &trf("part.ram_show_d", &[&ltr(&app.display_name())]), "ext", move |st| {
                if let Err(e) = app.launch(&[], gio::AppLaunchContext::NONE) {
                    st.toast(&e.to_string());
                }
            })],
        );
    }
    quiet(col, tr("part.ram_quiet"));
    let weak = list.downgrade();
    glib::spawn_future_local(async move {
        loop {
            let Some(list) = weak.upgrade() else { break };
            let seen = list.is_mapped() && list.root().and_downcast::<gtk::Window>().is_some_and(|w| !w.is_suspended());
            drop(list);
            if seen {
                let top = engine::bg(|| live::top_memory(5)).await;
                let Some(list) = weak.upgrade() else { break };
                widgets::clear(&list);
                let most = top.first().map_or(1, |u| u.bytes);
                if top.is_empty() {
                    list.append(&label(tr("mach.no_reading"), &["row-word"]));
                }
                for u in &top {
                    list.append(&user_row(u, most));
                }
            }
            glib::timeout_future(if seen { USERS_EVERY } else { Duration::from_millis(200) }).await;
        }
    });
    Box::new(move |v| {
        let m = &v.memory;
        let total = installed(m);
        let (u, uw) = read_or(m.used.map(memory));
        let (t, tw) = read_or(total.map(memory));
        let swap = match (m.swap_total, m.swap_used) {
            (Some(0), _) => (tr("part.swap_none").to_string(), tr("part.swap"), true),
            (_, Some(s)) => (memory(s), if m.zram.is_some() { tr("part.swap_zram") } else { tr("part.swap") }, false),
            _ => (String::new(), "", false),
        };
        vals.set([(u, tr("part.in_use"), uw), (t, tr("part.total"), tw), swap]);
        m.installed
            .as_ref()
            .map(|i| {
                let kind = i.kind.as_deref().unwrap_or_default();
                let speed = i.speed.map(|s| format!(" {s} MT/s")).unwrap_or_default();
                stat_text(format!("{}x {} {kind}{speed}", i.modules.len(), i.modules.first().map(|b| format!("{} GB", b >> 30)).unwrap_or_default()).trim())
            })
            .filter(|_| m.installed.as_ref().is_some_and(|i| i.modules.windows(2).all(|w| w[0] == w[1]) && !i.modules.is_empty()))
            .unwrap_or_default()
    })
}

fn disk(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let vals = Vals::new(col);
    let use_text = label("", &["part-h"]);
    col.append(&use_text);
    let bar = gtk::LevelBar::new();
    bar.add_css_class("use");
    for o in ["low", "high", "full"] {
        bar.remove_offset_value(Some(o));
    }
    bar.set_margin_top(6);
    col.append(&bar);
    let others = gtk::Box::new(gtk::Orientation::Vertical, 0);
    others.set_margin_top(12);
    col.append(&others);
    let mut acts = vec![way(st, tr("part.disk_what"), tr("part.disk_what_d"), "chev", |st| st.go_at("troubleshoot", Some("disk-space".into())))];
    // (the first readings may still be on their way: what depends on the disk comes with them)
    let trim = way(st, tr("part.trim"), tr("part.trim_d"), "chev", |st| st.go_at("troubleshoot", Some("trim".into())));
    trim.set_visible(false);
    acts.push(trim.clone());
    if super::dashboard::has_snapshots_app() {
        acts.push(way(st, tr("dash6.snaps"), tr("part.snaps_d"), "ext", super::dashboard::open_snapshots));
    }
    ways(col, tr("part.do"), acts);
    let health = gtk::Box::new(gtk::Orientation::Vertical, 0);
    health.set_visible(false);
    ways(&health, tr("part.wrong"), vec![repair(st, tr("part.fs"), tr("part.fs_d"), "btrfs")]);
    col.append(&health);
    let shown = RefCell::new(vec![]);
    Box::new(move |v| {
        let sys = v.system_disk();
        let s = sys.and_then(|d| d.spaces.first());
        trim.set_visible(sys.is_some_and(|d| d.ssd == Some(true)));
        health.set_visible(s.is_some_and(|s| s.fs == "btrfs"));
        use_text.set_visible(s.is_some());
        bar.set_visible(s.is_some());
        // a live system, say: "/" is on no disk
        let Some(d) = sys else {
            vals.set([(tr("mach.no_reading").into(), "", true), (String::new(), "", false), (String::new(), "", false)]);
            return String::new();
        };
        let (f, fw) = read_or(s.map(|s| space(s.available)));
        let (t, tw) = read_or(d.temp.as_ref().map(celsius));
        vals.set([(f, tr("part.free"), fw), (t, tr("part.temp"), tw), (String::new(), "", false)]);
        if let Some(s) = s {
            use_text.set_text(&trf("part.space_of", &[&space(s.used), &space(s.size)]));
            bar.set_value((s.used as f64 / s.size.max(1) as f64).clamp(0.0, 1.0));
            bar.update_property(&[gtk::accessible::Property::Label(&use_text.text())]);
        }
        let rows: Vec<(String, String)> = d
            .spaces
            .iter()
            .skip(1)
            .map(|s| (ltr(&s.mount), s))
            .chain(v.disks.iter().filter(|o| o.dev != d.dev).flat_map(|o| o.spaces.iter().map(|s| (o.model.as_deref().map(disk_name).unwrap_or_else(|| ltr(&s.mount)), s))))
            // the boot partition and the like say nothing to anybody
            .filter(|(_, s)| s.size > 5_000_000_000)
            .map(|(n, s)| (n, trf("part.free_of", &[&space(s.available), &space(s.size)])))
            .collect();
        if *shown.borrow() != rows {
            widgets::clear(&others);
            for (k, v) in &rows {
                others.append(&fact(k, v));
            }
            shown.replace(rows);
        }
        d.model.as_deref().map(disk_name).unwrap_or_default()
    })
}

/// Why there is no line for the board's fans.
#[derive(Clone, Copy, PartialEq)]
enum Untold {
    No,
    /// no readings at all
    Nothing,
    /// every connector reads 0
    Zero,
}

fn fans(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.set_margin_top(14);
    col.append(&list);
    ways(col, tr("part.do"), vec![way(st, tr("page.sensors"), tr("part.sensors_d"), "chev", |st| st.go("sensors"))]);
    quiet(col, tr("part.fans_quiet"));
    let shown = RefCell::new(None);
    Box::new(move |v| {
        let mut rows: Vec<(String, String, String)> = v
            .fans
            .list
            .iter()
            .filter(|f| !f.maybe_empty)
            .map(|f| {
                let (value, unit) = speed(f);
                let name = if f.whose == Whose::Graphics { tr("part.gpu").to_string() } else { name_text(&f.name) };
                let sub = if f.stopped && f.whose == Whose::Graphics { tr("sn.gpu_stopped") } else { unit };
                (name, sub.to_string(), value)
            })
            .collect();
        rows.dedup();
        // no connector of the board, or all of them say 0 (nothing in them, or a fan at rest)
        let still = v.fans.case_reported == Some(true) && !v.fans.list.iter().any(|f| f.whose != Whose::Graphics && !f.maybe_empty);
        let untold = if v.fans.case_reported == Some(false) { Untold::Nothing } else if still { Untold::Zero } else { Untold::No };
        let now = Some((rows, untold));
        if *shown.borrow() != now {
            widgets::clear(&list);
            let (rows, untold) = now.as_ref().unwrap();
            for (n, s, value) in rows {
                let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                b.add_css_class("fine");
                let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
                t.set_hexpand(true);
                t.append(&label(n, &["need-title"]));
                if !s.is_empty() {
                    t.append(&label(s, &["need-sub"]));
                }
                b.append(&t);
                let vl = label(value, &[if value.chars().any(|c| c.is_ascii_digit()) { "row-num" } else { "row-word" }]);
                vl.set_valign(gtk::Align::Center);
                vl.set_xalign(1.0);
                b.append(&vl);
                list.append(&b);
            }
            if *untold == Untold::Zero {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
                b.add_css_class("fine");
                b.append(&label(tr("part.fans_zero"), &["need-title"]));
                b.append(&label(tr("part.fans_zero_d"), &["need-sub"]));
                list.append(&b);
            }
            if *untold == Untold::Nothing {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
                b.add_css_class("fine");
                let own = found().battery;
                b.append(&label(tr(if own { "sn.nofan_laptop" } else { "part.fans_none" }), &["need-title"]));
                b.append(&label(tr(if own { "sn.nofan_laptop_d" } else { "part.fans_none_d" }), &["need-sub"]));
                if !own {
                    b.append(&label(tr("part.fans_bios"), &["need-sub"]));
                }
                list.append(&b);
            }
            shown.replace(now);
        }
        String::new()
    })
}

fn battery(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let vals = Vals::new(col);
    let h = label(tr("part.chart_bat"), &["part-h"]);
    col.append(&h);
    let chart = Chart::new(tr("part.chart_bat"), 0.0, 100.0, " %", ("", tr("part.now")));
    chart.set_margin_top(6);
    col.append(&chart);
    let limit = gtk::Box::new(gtk::Orientation::Vertical, 0);
    limit.set_margin_top(14);
    col.append(&limit);
    // KDE's own page has the charge limit and what happens on battery
    if glib::find_program_in_path("systemsettings").is_some() && std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().contains("KDE") {
        ways(
            col,
            tr("part.do"),
            vec![way(st, tr("part.bat_set"), tr("part.bat_set_d"), "ext", |st| {
                widgets::launch_with(st, "systemsettings", &["kcm_powerdevilprofilesconfig"]);
            })],
        );
    }
    let shown = Cell::new(None);
    Box::new(move |v| {
        let Some(b) = &v.battery else { return tr("mach.no_reading").into() };
        let (c, cw) = read_or(b.percent.map(percent));
        let hl = b.health.map_or((String::new(), "", false), |h| (percent(h), tr("part.health"), false));
        let left = b.left.map_or((String::new(), "", false), |d| {
            let m = d.as_secs() / 60;
            (stat_text(&format!("{}:{:02}", m / 60, m % 60)), if b.power == Some(live::Power::Charging) { tr("part.until_full") } else { tr("part.left") }, false)
        });
        vals.set([(c, tr("part.charge"), cw), hl, left]);
        let long = b.history.first().map_or(0.0, |p| p.ago.as_secs_f64());
        // a line of a few minutes says nothing about a battery
        let useful = long >= 300.0;
        h.set_visible(useful);
        chart.set_visible(useful);
        if useful {
            chart.set(points(&b.history), long, Some(super::dashboard::ago(long as i64)));
        }
        if shown.replace(Some((b.limits, b.limit))) != Some((b.limits, b.limit)) {
            widgets::clear(&limit);
            if let (true, Some(l)) = (b.limits, b.limit) {
                limit.append(&fact(tr("part.limit"), &if l >= 100 { tr("part.limit_none").to_string() } else { percent(f64::from(l)) }));
            }
        }
        b.power.map(power_word).unwrap_or_default().into()
    })
}

// ------------------------------------------------------------------------------ the overview

pub fn overview(st: &Rc<Studio>, first: &Values, stage: Stage) -> (gtk::Widget, Update) {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let title = label(tr("perf.checking"), &["part-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    title.set_margin_top(4);
    col.append(&title);
    let sub = label(tr("perf.sub"), &["part-model"]);
    sub.set_margin_bottom(12);
    col.append(&sub);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("ways");
    col.append(&list);
    let more = gtk::Button::builder().label(tr("perf.sensors")).halign(gtk::Align::Start).build();
    more.add_css_class("flat");
    more.add_css_class("more-link");
    let w = Rc::downgrade(st);
    more.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("sensors");
        }
    });
    col.append(&more);
    let rows: RefCell<Vec<(Part, gtk::Label, gtk::Label)>> = RefCell::default();
    let w = Rc::downgrade(st);
    let update = move |v: &Values| {
        let Some(st) = w.upgrade() else { return };
        title.set_text(&headline(v));
        let have = parts(v, &found());
        if !rows.borrow().iter().map(|r| r.0).eq(have.iter().copied()) {
            widgets::clear(&list);
            rows.replace(have.iter().map(|p| row(&st, *p, &list, &stage)).collect());
        }
        for (p, s, n) in rows.borrow().iter() {
            let l = line(*p, v);
            s.set_visible(!l.sub.is_empty());
            s.set_text(&l.sub);
            n.set_text(&l.value);
            n.set_css_classes(&[if l.word { "row-word" } else { "row-num" }]);
        }
    };
    update(first);
    (scroller(&col), Box::new(update))
}

/// One sentence about the temperatures that were read; none about them without the processor's.
fn headline(v: &Values) -> String {
    let temps = [(Part::Cpu, v.cpu.temp.as_ref()), (Part::Gpu, v.main_gpu().and_then(|g| g.temp.as_ref())), (Part::Disk, v.system_disk().and_then(|d| d.temp.as_ref()))];
    let worst = temps.iter().filter_map(|(p, t)| t.map(|t| (t.heat, *p))).max_by_key(|(h, _)| *h);
    match worst {
        Some((Heat::Hot, p)) => trf("sn.hot", &[&part_name(p)]),
        Some((Heat::Warm, p)) => trf("sn.warm", &[&part_name(p)]),
        _ if v.cpu.temp.as_ref().is_some_and(|t| t.limit.is_some()) && !v.cpu.frozen => tr("home.heat_ok").into(),
        _ => tr("perf.parts").into(),
    }
}

fn row(st: &Rc<Studio>, p: Part, list: &gtk::Box, stage: &Stage) -> (Part, gtk::Label, gtk::Label) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    b.append(&Glyph::new(part_icon(p), 24));
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    t.append(&label(part_name(p), &["need-title"]));
    let sub = label("", &["need-sub"]);
    t.append(&sub);
    b.append(&t);
    let n = gtk::Label::new(None);
    b.append(&n);
    b.append(&Glyph::new("chev", 18));
    let r = gtk::Button::builder().child(&b).height_request(66).build();
    r.add_css_class("way-row");
    let w = Rc::downgrade(st);
    r.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go(&format!("part-{}", p.id()));
        }
    });
    // pointing at a row lights the part in the drawing
    let light = {
        let (stage, on) = (stage.clone(), Rc::new(Cell::new((false, false))));
        move |hover: Option<bool>, focus: Option<bool>| {
            let (h, f) = on.get();
            on.set((hover.unwrap_or(h), focus.unwrap_or(f)));
            let (h, f) = on.get();
            stage.highlight((h || f).then_some(p));
        }
    };
    let m = gtk::EventControllerMotion::new();
    let l = light.clone();
    m.connect_enter(move |_, _, _| l(Some(true), None));
    let l = light.clone();
    m.connect_leave(move |_| l(Some(false), None));
    r.add_controller(m);
    let f = gtk::EventControllerFocus::new();
    let l = light.clone();
    f.connect_enter(move |_| l(None, Some(true)));
    f.connect_leave(move |_| light(None, Some(false)));
    r.add_controller(f);
    if list.first_child().is_some() {
        list.append(&hair());
    }
    list.append(&r);
    (p, sub, n)
}
