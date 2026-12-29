//! A part's own page: the machine with this part lit in the court, and beside it the rooms: its
//! readings, what one can do, where to look when something is wrong. Values are readings or say
//! that there is none; what is offered is what the PC's own services do.
use super::home::{heading, room, waves};
use super::machine::{self, celsius, disk_name, found, installed, memory, part_name, percent, power_word, space, speed, Update};
use super::perf;
use super::sensors::name_text;
use crate::court::{Areas, Basin, Plan, Pool, Track, GAP};
use crate::engine;
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, trn};
use crate::stage::Stage;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{self, MemoryUser, Values, Whose};
use andalus_core::sensors::{Heat, State};
use andalus_core::shape::Part;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// How often the list of memory users is read anew while its page is open (it costs 0.1 s of
/// processor time).
const USERS_EVERY: Duration = Duration::from_secs(10);

/// The system monitors we know, first one installed wins.
pub(super) const MONITORS: [&str; 4] = ["org.kde.plasma-systemmonitor.desktop", "io.missioncenter.MissionCenter.desktop", "net.nokyan.Resources.desktop", "org.gnome.SystemMonitor.desktop"];

/// c: the court with the machine, r: the rooms.
fn plan(w: Width) -> &'static Plan {
    use Track::{Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0), Rem(27.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(33.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(38.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const X: Plan = Plan { cols: &[Fr(1.0), Rem(46.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide => &W,
        Width::Widest => &X,
    }
}

pub fn court(window: i32) -> i32 {
    plan(theme::width()).lit(window, GAP)
}

/// A row that opens something: name, a line under it, a chevron (or the "outside" sign).
pub(super) fn way(st: &Rc<Studio>, title: &str, sub: &str, icon: &'static str, f: impl Fn(&Rc<Studio>) + 'static) -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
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

/// A basin with the values beside it.
struct Gauge {
    basin: Basin,
    vals: Vec<(gtk::Box, gtk::Label, gtk::Label)>,
}

impl Gauge {
    fn new(col: &gtk::Box, name: &str) -> Gauge {
        let r = room();
        r.set_orientation(gtk::Orientation::Horizontal);
        r.add_css_class("gauge");
        r.set_vexpand(true);
        let basin = Basin::new(name);
        r.append(&basin);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.set_valign(gtk::Align::Center);
        words.set_hexpand(true);
        let vals = (0..3)
            .map(|_| {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
                b.add_css_class("val");
                let (n, k) = (label("", &["val-n"]), label("", &["val-k"]));
                b.append(&n);
                b.append(&k);
                words.append(&b);
                (b, n, k)
            })
            .collect();
        r.append(&words);
        col.append(&r);
        Gauge { basin, vals }
    }

    /// (value, what it is, the value is a word); an empty one is left out.
    fn set(&self, full: Option<f64>, v: [(String, &str, bool); 3]) {
        self.basin.set(full);
        for ((b, n, k), (value, name, word)) in self.vals.iter().zip(v) {
            b.set_visible(!value.is_empty());
            n.set_text(&value);
            k.set_text(name);
            n.set_css_classes(if word { &["val-w"] } else { &["val-n"] });
        }
    }
}

fn read_or(v: Option<String>) -> (String, bool) {
    v.map_or_else(|| (tr("mach.no_reading").into(), true), |v| (v, false))
}

fn share(a: u64, b: u64) -> Option<f64> {
    (b > 0).then(|| (a as f64 / b as f64).clamp(0.0, 1.0))
}

pub fn build(st: &Rc<Studio>, p: Part) -> (gtk::Widget, Stage, Update) {
    let stage = machine::drawing(st);
    stage.set_focus(Some(stage.place_of(p)));
    let head = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let up = widgets::up_button();
    let w = Rc::downgrade(st);
    up.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go_up();
        }
    });
    let title = label(part_name(p), &["scene-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    let model = label("", &["home-sub"]);
    for x in [up.upcast_ref::<gtk::Widget>(), title.upcast_ref(), model.upcast_ref()] {
        head.append(x);
    }
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.add_css_class("part-rooms");
    let body: Body = match p {
        Part::Cpu => cpu(st, &col),
        Part::Gpu => gpu(st, &col),
        Part::Ram => ram(st, &col),
        Part::Disk => disk(st, &col),
        Part::Fans => fans(st, &col),
        Part::Battery => battery(st, &col),
    };
    // what we leave alone, said once
    let promise = match p {
        Part::Cpu => tr("part.cpu_quiet"),
        Part::Gpu => tr("part.gpu_quiet"),
        Part::Ram => tr("part.ram_quiet"),
        Part::Fans => tr("part.fans_quiet"),
        Part::Disk | Part::Battery => "",
    };
    let quiet = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    quiet.add_css_class("part-quiet");
    let g = Glyph::new("shield", 18);
    g.set_valign(gtk::Align::Start);
    quiet.append(&g);
    let l = label(promise, &[]);
    l.set_hexpand(true);
    quiet.append(&l);
    quiet.set_visible(!promise.is_empty());
    head.append(&quiet);

    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    page.put("c", &perf::scene(&head, &stage, false));
    page.put("r", &col);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&page).build();
    let update = move |v: &Values| {
        let m = body(v);
        model.set_visible(!m.is_empty());
        model.set_text(&m);
        // (graphics inside the processor have no fans of their own to speak of)
        quiet.set_visible(!promise.is_empty() && (p != Part::Gpu || v.main_gpu().is_some_and(|g| g.separate == Some(true))));
    };
    (sc.upcast(), stage, Box::new(update))
}

/// A room with rows that open something.
fn ways(col: &gtk::Box, name: &str, rows: Vec<gtk::Button>) -> Option<gtk::Box> {
    if rows.is_empty() {
        return None;
    }
    let b = room();
    b.append(&heading(name));
    b.add_css_class("ways");
    for r in &rows {
        b.append(r);
    }
    col.append(&b);
    Some(b)
}

/// A room with rows that only say something; hidden while it has none.
struct Facts(gtk::Box, gtk::Box, RefCell<Vec<(String, String)>>);

impl Facts {
    fn new(col: &gtk::Box, name: &str) -> Facts {
        let r = room();
        if !name.is_empty() {
            r.append(&heading(name));
        }
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        r.append(&list);
        r.set_visible(false);
        col.append(&r);
        Facts(r, list, RefCell::default())
    }

    fn set(&self, rows: Vec<(String, String)>) {
        self.0.set_visible(!rows.is_empty());
        if *self.2.borrow() != rows {
            widgets::clear(&self.1);
            for (k, v) in &rows {
                self.1.append(&fact(k, v));
            }
            self.2.replace(rows);
        }
    }
}

type Body = Box<dyn Fn(&Values) -> String>;

fn pool(col: &gtk::Box, name: &str, reads: &[&str]) -> Pool {
    let p = Pool::new(name, reads, true, "");
    p.widget.set_vexpand(true);
    col.append(&p.widget);
    p
}

fn cpu(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let water = pool(col, tr("part.chart_heat"), &[tr("part.temp"), tr("part.load"), tr("part.clock")]);
    // the modes themselves are on the home page
    let mode = way(st, tr("part.mode_way"), " ", "chev", |st| st.go("dashboard"));
    let sub = mode.child().and_then(|b| b.first_child()).and_then(|t| t.last_child()).and_downcast::<gtk::Label>();
    let (m, l) = (mode.downgrade(), sub.map(|l| l.downgrade()));
    st.power.watch(move |p| {
        let (Some(m), Some(l)) = (m.upgrade(), l.as_ref().and_then(|l| l.upgrade())) else { return false };
        let name = p.name();
        m.set_visible(!name.is_empty());
        l.set_text(&trf("part.mode_now", &[&name]));
        true
    });
    ways(col, tr("part.do"), vec![mode, way(st, tr("part.tune_cpu"), tr("part.tune_cpu_d"), "chev", |st| st.go_at("tweaks", Some("performance".into())))]);
    ways(col, tr("part.wrong"), vec![repair(st, tr("part.stutter"), tr("part.stutter_d"), "shader-cache")]);
    Box::new(move |v| {
        let c = &v.cpu;
        water.read(0, &read_or(c.temp.as_ref().filter(|_| !c.frozen).map(celsius)).0, "");
        water.read(1, &read_or(c.load.map(percent)).0, "");
        water.read(2, &c.ghz.map(|g| stat_text(&format!("{g:.1} GHz"))).unwrap_or_default(), "");
        water.set(vec![waves(&c.history), perf::waves(&c.loads)]);
        c.name.as_deref().map(ltr).unwrap_or_default()
    })
}

fn gpu(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let water = pool(col, tr("part.chart_heat"), &[tr("part.temp"), tr("part.load"), tr("part.fans")]);
    let facts = Facts::new(col, "");
    ways(col, tr("part.wrong"), vec![repair(st, tr("part.driver"), tr("part.driver_d"), "gpu"), repair(st, tr("part.stutter"), tr("part.stutter_d"), "shader-cache")]);
    Box::new(move |v| {
        let Some(g) = v.main_gpu() else {
            water.read(0, tr("mach.no_reading"), "");
            water.read(1, "", "");
            water.read(2, "", "");
            return String::new();
        };
        let asleep = g.state == State::Asleep;
        water.read(0, &if asleep { tr("sn.asleep").to_string() } else { read_or(g.temp.as_ref().map(celsius)).0 }, if asleep { tr("mach.asleep_d") } else { "" });
        water.read(1, &g.load.map(percent).unwrap_or_default(), "");
        let cool = g.temp.as_ref().is_none_or(|t| t.heat == Heat::Normal);
        match g.fan {
            Some(s) if s.stopped() => water.read(2, tr("sn.stopped"), if cool { tr("part.cool") } else { "" }),
            Some(live::Speed::Rpm(r)) => water.read(2, &stat_text(&format!("{r:.0}")), tr("mach.rpm")),
            Some(live::Speed::Percent(p)) => water.read(2, &percent(p), ""),
            None => water.read(2, "", ""),
        }
        water.set(vec![waves(&g.history), perf::waves(&g.loads)]);
        // its memory, and the other graphics of this PC
        let mut rows: Vec<(String, String)> = vec![];
        if let (Some(u), Some(t), true) = (g.vram_used, g.vram_total, g.separate != Some(false)) {
            rows.push((tr("sn.gpu_mem").into(), trf("part.of", &[&memory(u), &memory(t)])));
        }
        for o in v.gpus.iter().filter(|o| o.id != g.id) {
            let name = if machine::inside(o) { tr("part.gpu_inside").to_string() } else { o.name.as_deref().map(ltr).unwrap_or_else(|| tr("part.gpu").into()) };
            let value = if o.state == State::Asleep { tr("sn.asleep").to_string() } else { o.temp.as_ref().map(celsius).unwrap_or_default() };
            rows.push((name, value));
        }
        facts.set(rows);
        if machine::inside(g) { tr("mach.in_cpu").into() } else { g.name.as_deref().map(ltr).unwrap_or_default() }
    })
}

pub(super) fn has_picture(icon: &gio::Icon) -> bool {
    let Some(names) = icon.downcast_ref::<gio::ThemedIcon>().map(|t| t.names()) else { return true };
    gtk::gdk::Display::default().is_some_and(|d| names.iter().any(|n| gtk::IconTheme::for_display(&d).has_icon(n)))
}

/// The program's name and picture as its desktop file has them.
fn user_row(u: &MemoryUser, most: u64) -> gtk::Widget {
    let app = u.desktop.as_ref().and_then(|d| gio::DesktopAppInfo::new(&format!("{d}.desktop")));
    let name = app.as_ref().map(|a| a.display_name().to_string()).unwrap_or_else(|| ltr(&u.name));
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.add_css_class("fine");
    b.set_vexpand(true);
    let i: gtk::Widget = match app.as_ref().and_then(|a| a.icon()).filter(has_picture) {
        Some(icon) => {
            let i = gtk::Image::from_gicon(&icon);
            i.set_pixel_size(22);
            i.upcast()
        }
        // (a picture the icon theme does not have would be drawn as a broken one)
        None => widgets::monogram(&name, 22).upcast(),
    };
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
    let gauge = Gauge::new(col, tr("part.ram"));
    let r = room();
    r.append(&heading(tr("part.ram_top")));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("users");
    list.set_homogeneous(true);
    list.set_vexpand(true);
    list.append(&widgets::spinner_box(tr("common.loading")));
    r.append(&list);
    r.append(&way(st, tr("page.startup"), tr("su.way"), "chev", |st| st.go("startup")));
    // the system's own monitor shows the rest
    if let Some(app) = MONITORS.iter().find_map(|m| gio::DesktopAppInfo::new(m)) {
        r.append(&way(st, tr("part.ram_show"), &trf("part.ram_show_d", &[&ltr(&app.display_name())]), "ext", move |st| {
            if let Err(e) = app.launch(&[], gio::AppLaunchContext::NONE) {
                st.toast(&e.to_string());
            }
        }));
    }
    col.append(&r);
    let weak = list.downgrade();
    glib::spawn_future_local(async move {
        loop {
            let Some(list) = weak.upgrade() else { break };
            let seen = list.is_mapped() && list.root().and_downcast::<gtk::Window>().is_some_and(|w| !w.is_suspended());
            drop(list);
            if seen {
                let n = match theme::width() {
                    Width::Small => 5,
                    Width::Normal => 7,
                    _ => 9,
                };
                let top = engine::bg(move || live::top_memory(n)).await;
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
        let swap = match (m.swap_total, m.swap_used) {
            (Some(0), _) => (tr("part.swap_none").to_string(), tr("part.swap"), true),
            (_, Some(s)) => (memory(s), if m.zram.is_some() { tr("part.swap_zram") } else { tr("part.swap") }, false),
            _ => (String::new(), "", false),
        };
        let of = total.map(|t| trf("mach.used_of", &[&memory(t)])).unwrap_or_else(|| tr("part.in_use").into());
        gauge.set(m.used.zip(total).and_then(|(u, t)| share(u, t)), [(u, &of, uw), swap, (String::new(), "", false)]);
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
    col.add_css_class("dense");
    let gauge = Gauge::new(col, tr("part.disk"));
    let others = Facts::new(col, tr("part.disks"));
    let mut acts = vec![way(st, tr("page.space"), tr("sp.way"), "chev", |st| st.go("space")), way(st, tr("part.disk_what"), tr("part.disk_what_d"), "chev", |st| st.go_at("troubleshoot", Some("disk-space".into())))];
    // (the first readings may still be on their way: what depends on the disk comes with them)
    let trim = way(st, tr("part.trim"), tr("part.trim_d"), "chev", |st| st.go_at("troubleshoot", Some("trim".into())));
    trim.set_visible(false);
    acts.push(trim.clone());
    if super::dashboard::has_snapshots_app() {
        acts.push(way(st, tr("dash6.snaps"), tr("part.snaps_d"), "ext", super::dashboard::open_snapshots));
    }
    ways(col, tr("part.do"), acts);
    let health = ways(col, tr("part.wrong"), vec![repair(st, tr("part.fs"), tr("part.fs_d"), "btrfs")]);
    Box::new(move |v| {
        let sys = v.system_disk();
        let s = sys.and_then(|d| d.spaces.first());
        trim.set_visible(sys.is_some_and(|d| d.ssd == Some(true)));
        if let Some(h) = &health {
            h.set_visible(s.is_some_and(|s| s.fs == "btrfs"));
        }
        // a live system, say: "/" is on no disk
        let Some(d) = sys else {
            gauge.set(None, [(tr("mach.no_reading").into(), "", true), (String::new(), "", false), (String::new(), "", false)]);
            return String::new();
        };
        let (f, fw) = read_or(s.map(|s| space(s.available)));
        let (t, tw) = read_or(d.temp.as_ref().map(celsius));
        let used = s.map(|s| trf("mach.used_of", &[&space(s.size)])).unwrap_or_default();
        gauge.set(s.and_then(|s| share(s.used, s.size)), [(s.map(|s| space(s.used)).unwrap_or_default(), &used, false), (f, tr("part.free"), fw), (t, tr("part.temp"), tw)]);
        let rows = d
            .spaces
            .iter()
            .skip(1)
            .map(|s| (ltr(&s.mount), s))
            .chain(v.disks.iter().filter(|o| o.dev != d.dev).flat_map(|o| o.spaces.iter().map(|s| (o.model.as_deref().map(disk_name).unwrap_or_else(|| ltr(&s.mount)), s))))
            // the boot partition and the like say nothing to anybody
            .filter(|(_, s)| s.size > 5_000_000_000)
            .map(|(n, s)| (n, trf("part.free_of", &[&space(s.available), &space(s.size)])))
            .collect();
        others.set(rows);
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

/// What Linux can do with this laptop's fans, power modes and keyboard light. Only said, never done.
fn allows(st: &Rc<Studio>, col: &gtk::Box) {
    use andalus_core::hardware::{self, Answer, What};
    let r = room();
    r.append(&heading(tr("hw.title")));
    r.append(&label(tr("hw.sub"), &["know-d"]));
    // (its room is there from the start: five rows)
    let rows: Vec<(gtk::Label, gtk::Label)> = [What::Speed, What::Modes, What::Full, What::Manual, What::Light]
        .into_iter()
        .map(|w| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            b.add_css_class("fine");
            let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
            t.set_hexpand(true);
            t.append(&label(
                tr(match w {
                    What::Speed => "hw.speed",
                    What::Modes => "hw.modes",
                    What::Full => "hw.full",
                    What::Manual => "hw.manual",
                    What::Light => "hw.light",
                }),
                &["need-title"],
            ));
            let why = label("…", &["need-sub"]);
            t.append(&why);
            b.append(&t);
            let v = label("", &["row-word"]);
            v.set_valign(gtk::Align::Center);
            v.set_wrap(false);
            b.append(&v);
            r.append(&b);
            (why, v)
        })
        .collect();
    col.append(&r);
    st.spawn(async move {
        let lines = crate::engine::bg(|| hardware::read(&live::root()).lines()).await;
        for ((why, v), l) in rows.iter().zip(lines) {
            let key = if l.why == "unknown" { "hw.unknown_d".to_string() } else { format!("hw.{}", l.why) };
            let text = crate::i18n::try_tr(&key).unwrap_or_default();
            why.set_label(&text.replacen("{}", &widgets::ltr(&l.arg), 1));
            v.set_label(tr(match l.answer {
                Answer::Yes => "hw.yes",
                Answer::No => "hw.no",
                Answer::NotHere => "hw.not_here",
                Answer::Unknown => "hw.unknown",
            }));
        }
    });
}

fn fans(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let r = room();
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    r.append(&list);
    col.append(&r);
    if found().shape == andalus_core::shape::Shape::Laptop {
        allows(st, col);
    }
    ways(col, tr("part.do"), vec![way(st, tr("page.sensors"), tr("part.sensors_d"), "chev", |st| st.go("sensors"))]);
    let shown = RefCell::new(None);
    let began = std::time::Instant::now();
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
        // (a PC without a single sensor: nothing is on its way, and nothing will come)
        let none = v.fans.case_reported.is_none() && rows.is_empty() && began.elapsed() > Duration::from_secs(2);
        let untold = if v.fans.case_reported == Some(false) || none { Untold::Nothing } else if still { Untold::Zero } else { Untold::No };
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
                vl.set_wrap(false);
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
                if !own && !matches!(found().why, andalus_core::shape::Why::Virtual) {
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
    let gauge = Gauge::new(col, tr("part.battery"));
    let water = pool(col, tr("part.chart_bat"), &[tr("part.charge")]);
    let limit = Facts::new(col, "");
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
    Box::new(move |v| {
        let Some(b) = &v.battery else {
            gauge.set(None, [(tr("mach.no_reading").into(), "", true), (String::new(), "", false), (String::new(), "", false)]);
            water.widget.set_visible(false);
            return String::new();
        };
        let (c, cw) = read_or(b.percent.map(percent));
        let hl = b.health.map_or((String::new(), "", false), |h| (percent(h), tr("part.health"), false));
        let left = b.left.map_or((String::new(), "", false), |d| {
            let m = d.as_secs() / 60;
            (stat_text(&format!("{}:{:02}", m / 60, m % 60)), if b.power == Some(live::Power::Charging) { tr("part.until_full") } else { tr("part.left") }, false)
        });
        gauge.set(b.percent.map(|p| p / 100.0), [(c, tr("part.charge"), cw), hl, left]);
        let long = b.history.first().map_or(0.0, |p| p.ago.as_secs_f64());
        // a line of a few minutes says nothing about a battery
        water.widget.set_visible(long >= 300.0);
        water.set_span(long, &super::dashboard::ago(long as i64));
        water.set(vec![perf::waves(&b.history)]);
        limit.set(match (b.limits, b.limit) {
            (true, Some(l)) => vec![(tr("part.limit").into(), if l >= 100 { tr("part.limit_none").to_string() } else { percent(f64::from(l)) })],
            _ => vec![],
        });
        b.power.map(power_word).unwrap_or_default().into()
    })
}
