//! A part's own page: the machine with this part lit in the court, and beside it how much of it is in
//! use (water, and over two minutes where that says something), how warm it is (a mark on its scale),
//! what belongs to it alone, and the pages where one can do something about it. Values are readings or
//! say that there is none.
use super::machine::{self, celsius, disk_name, found, installed, memory, part_name, percent, space, speed, Update};
use super::perf;
use super::sensors::name_text;
use crate::basins::Vessel;
use crate::court::{Areas, Plan, Pool, Track, GAP};
use crate::engine;
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, trn};
use crate::kit::{fact_row, group, link_row, links, FactRow, Group, Level, Row, Sign, To};
use crate::measure::Gauge;
use crate::order::THING;
use crate::stage::Stage;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live::{self, MemoryUser, Temp, Values, Whose};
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

/// How much is in use: the water, its per cent large beside it, and under that what it is of.
struct Use {
    basin: Vessel,
    value: gtk::Label,
    of: gtk::Label,
    more: gtk::Label,
}

impl Use {
    fn new(col: &gtk::Box, name: &str) -> Use {
        let basin = Vessel::new(name);
        basin.least(10.0, 6.4);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.add_css_class("pt-words");
        words.set_valign(gtk::Align::Center);
        words.set_hexpand(true);
        let (value, of, more) = (label("", &["pt-n"]), label("", &["pt-of"]), label("", &["k-what"]));
        for l in [&value, &of, &more] {
            words.append(l);
        }
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("room");
        root.add_css_class("pt-use");
        root.append(&basin);
        root.append(&words);
        col.append(&root);
        Use { basin, value, of, more }
    }

    /// `used`: per cent. None: there is no reading, and the basin is dry.
    fn set(&self, used: Option<f64>, of: &str, more: &str) {
        self.basin.set(used.map(|u| u / 100.0), false);
        self.value.set_text(&used.map_or_else(|| tr("mach.no_reading").into(), percent));
        self.value.set_css_classes(if used.is_some() { &["pt-n"] } else { &["pt-w"] });
        for (l, t) in [(&self.of, of), (&self.more, more)] {
            l.set_text(t);
            l.set_visible(!t.is_empty());
        }
    }

    /// A word in place of the number ("Asleep").
    fn word(&self, w: &str, why: &str) {
        self.set(None, why, "");
        self.value.set_text(w);
    }
}

/// How warm it is: the mark on its scale, the degrees, and what that means.
struct Warm {
    group: Group,
    gauge: Gauge,
    words: Gauge,
    value: gtk::Label,
}

impl Warm {
    fn new(col: &gtk::Box, name: &str) -> Warm {
        let group = group(tr("pt.heat"), "");
        let value = gtk::Label::new(None);
        value.add_css_class("ht-value");
        group.beside(&value);
        let (gauge, words) = (Gauge::new(name), Gauge::words());
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&gauge);
        b.append(&words);
        group.add_free(&b);
        group.root.set_visible(false);
        col.append(&group.root);
        Warm { group, gauge, words, value }
    }

    fn set(&self, t: Option<&Temp>) {
        // (its place is kept while a reading is missing for a moment)
        self.group.root.set_visible(self.group.root.get_visible() || t.is_some());
        self.value.set_text(&t.map_or_else(|| "–".into(), celsius));
        let scale = t.and_then(|t| Some((t.celsius, t.warm.or(t.limit)?, t.limit?)));
        for g in [&self.gauge, &self.words] {
            g.set_visible(scale.is_some());
        }
        if let Some((c, w, h)) = scale {
            self.gauge.set(Some((c, None)), w, h);
        }
    }
}

/// Rows that only say something; the group is hidden while it has none.
struct Facts {
    group: Group,
    now: RefCell<Vec<(String, FactRow)>>,
}

impl Facts {
    fn new(col: &gtk::Box, name: &str) -> Facts {
        let group = group(name, "");
        group.root.set_visible(false);
        col.append(&group.root);
        Facts { group, now: RefCell::default() }
    }

    fn set(&self, rows: Vec<(String, String)>) {
        self.group.root.set_visible(!rows.is_empty());
        let mut now = self.now.borrow_mut();
        if !now.iter().map(|r| &r.0).eq(rows.iter().map(|r| &r.0)) {
            self.group.clear();
            *now = rows.iter().map(|(n, v)| (n.clone(), fact_row(n, v))).collect();
            now.iter().for_each(|r| self.group.add(&r.1.row));
        }
        for ((_, r), (_, v)) in now.iter().zip(&rows) {
            r.set(v);
        }
    }
}

fn to(st: &Rc<Studio>, name: &str, what: &str, page: &'static str, at: Option<&'static str>) -> gtk::Button {
    link_row(st, Sign::None, name, what, To::Page(page, at))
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

    let alarm = label("", &["pt-need"]);
    alarm.set_visible(false);
    head.insert_child_after(&alarm, Some(&model));

    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    page.put("c", &perf::scene(&head, &stage, false));
    page.put("r", &col);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&page).build();
    let update = move |v: &Values| {
        let m = body(v);
        model.set_visible(!m.is_empty());
        model.set_text(&m);
        let need = perf::need(p, v);
        alarm.set_visible(need.is_some());
        alarm.set_text(&need.unwrap_or_default());
        // (graphics inside the processor have no fans of their own to speak of)
        quiet.set_visible(!promise.is_empty() && (p != Part::Gpu || v.main_gpu().is_some_and(|g| g.separate == Some(true))));
    };
    (sc.upcast(), stage, Box::new(update))
}

type Body = Box<dyn Fn(&Values) -> String>;

fn load(col: &gtk::Box) -> Pool {
    let p = Pool::new(tr("pt.load"), &[tr("pt.load")], "");
    p.read(0, " ", "");
    p.widget.add_css_class("pt-pool");
    p.widget.set_vexpand(true);
    col.append(&p.widget);
    p
}

fn cpu(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let use_ = Use::new(col, part_name(Part::Cpu));
    let water = load(col);
    let warm = Warm::new(col, part_name(Part::Cpu));
    let mode = to(st, tr("pw.mode"), " ", THING, Some("speed"));
    let m = mode.downgrade();
    st.power.watch(move |p| {
        let Some(m) = m.upgrade() else { return false };
        if let Some(r) = m.child().and_downcast::<Row>() {
            r.set_what(p.name());
        }
        true
    });
    col.append(&links("", &[mode, to(st, tr("or.heat"), "", "sensors", None)]));
    Box::new(move |v| {
        let c = &v.cpu;
        let clock = c.ghz.map(|g| trf("pt.clock", &[&stat_text(&format!("{g:.1} GHz"))])).unwrap_or_default();
        use_.set(machine::in_use(Part::Cpu, v), tr("part.in_use"), &clock);
        warm.set(c.temp.as_ref().filter(|_| !c.frozen));
        water.set(vec![perf::waves(&c.loads)]);
        c.name.as_deref().map(ltr).unwrap_or_default()
    })
}

fn gpu(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let use_ = Use::new(col, part_name(Part::Gpu));
    let water = load(col);
    let warm = Warm::new(col, part_name(Part::Gpu));
    let facts = Facts::new(col, "");
    col.append(&links("", &[to(st, tr("part.driver"), "", THING, Some("drivers")), to(st, tr("or.heat"), "", "sensors", None)]));
    Box::new(move |v| {
        let Some(g) = v.main_gpu() else {
            use_.set(None, "", "");
            return String::new();
        };
        let asleep = g.state == State::Asleep;
        match machine::in_use(Part::Gpu, v) {
            None if asleep => use_.word(tr("sn.asleep"), tr("mach.asleep_d")),
            u => use_.set(u, if u.is_some() { tr("part.in_use") } else { "" }, ""),
        }
        warm.set(g.temp.as_ref().filter(|_| !asleep));
        water.set(vec![perf::waves(&g.loads)]);
        // its memory and its fan, and the other graphics of this PC
        let mut rows: Vec<(String, String)> = vec![];
        if let (Some(u), Some(t), true) = (g.vram_used, g.vram_total, g.separate != Some(false)) {
            rows.push((tr("sn.gpu_mem").into(), trf("part.of", &[&memory(u), &memory(t)])));
        }
        match g.fan {
            Some(s) if s.stopped() => {
                let cool = g.temp.as_ref().is_none_or(|t| t.heat == Heat::Normal);
                rows.push((tr("pt.fan").into(), if cool { tr("pt.fan_rests") } else { tr("sn.stopped") }.into()));
            }
            Some(live::Speed::Rpm(r)) => rows.push((tr("pt.fan").into(), format!("{} {}", stat_text(&format!("{r:.0}")), tr("mach.rpm")))),
            Some(live::Speed::Percent(p)) => rows.push((tr("pt.fan").into(), percent(p))),
            None => {}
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
    l.set_width_chars(15);
    l.set_max_width_chars(15);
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
    let use_ = Use::new(col, part_name(Part::Ram));
    let r = group(tr("part.ram_top"), "");
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.add_css_class("users");
    list.set_homogeneous(true);
    list.append(&widgets::spinner_box(tr("common.loading")));
    r.add_free(&list);
    // (its rows share their own height, not the column's)
    list.set_vexpand(false);
    r.root.set_vexpand(false);
    col.append(&r.root);
    let ways = [to(st, tr("pt.close"), "", THING, Some("speed")), to(st, tr("page.startup"), tr("su.way"), "startup", None)];
    col.append(&links("", &ways));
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
        let of = m.used.zip(installed(m)).map(|(u, t)| trf("part.of", &[&memory(u), &memory(t)])).unwrap_or_default();
        let free = m.used.zip(m.total).map(|(u, t)| trf("pc.free", &[&memory(t.saturating_sub(u))])).unwrap_or_default();
        use_.set(machine::in_use(Part::Ram, v), &of, &free);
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
    let use_ = Use::new(col, part_name(Part::Disk));
    let warm = Warm::new(col, part_name(Part::Disk));
    let own = Facts::new(col, tr("pt.disk"));
    let others = Facts::new(col, tr("part.disks"));
    let ways = [to(st, tr("page.space"), tr("sp.way"), "space", None), to(st, tr("or.copies"), tr("part.snaps_d"), "safety", None)];
    col.append(&links("", &ways));
    Box::new(move |v| {
        // a live system, say: "/" is on no disk
        let Some(d) = v.system_disk() else {
            use_.set(None, "", "");
            return String::new();
        };
        let s = d.spaces.first();
        let of = s.map(|s| trf("part.of", &[&space(s.used), &space(s.size)])).unwrap_or_default();
        use_.set(machine::in_use(Part::Disk, v), &of, &s.map(|s| trf("pc.free", &[&space(s.available)])).unwrap_or_default());
        warm.set(d.temp.as_ref());
        // (a disk that says nothing of itself has no such room: that is not "healthy")
        let mut says = vec![];
        if let Some(bad) = crate::disks::reports(v).get(&d.dev) {
            says.push((tr("pt.smart").to_string(), tr(if *bad { "pt.fault" } else { "pt.no_fault" }).to_string()));
            says.extend(crate::disks::hours(&d.dev).map(|h| (tr("pt.used").to_string(), trn("pt.hours", h as usize, &[]))));
        }
        own.set(says);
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
    let r = group(tr("hw.title"), tr("hw.sub"));
    // (its room is there from the start: five rows)
    let rows: Vec<Row> = [What::Speed, What::Modes, What::Full, What::Manual, What::Light]
        .into_iter()
        .map(|w| {
            let row = Row::new(
                Sign::None,
                tr(match w {
                    What::Speed => "hw.speed",
                    What::Modes => "hw.modes",
                    What::Full => "hw.full",
                    What::Manual => "hw.manual",
                    What::Light => "hw.light",
                }),
                " ",
            );
            r.add(&row);
            row
        })
        .collect();
    col.append(&r.root);
    // (what more there is for such a laptop: only the way to it, its page says what it takes)
    if hardware::fits(andalus_core::catalog::Fits::HpGaming, &live::root()) {
        col.append(&links("", &[to(st, "Ohman", tr("part.ohman_d"), "center-apps", Some("ohman"))]));
    }
    st.spawn(async move {
        let lines = crate::engine::bg(|| hardware::read(&live::root()).lines()).await;
        for (row, l) in rows.iter().zip(lines) {
            let key = if l.why == "unknown" { "hw.unknown_d".to_string() } else { format!("hw.{}", l.why) };
            let text = crate::i18n::try_tr(&key).unwrap_or_default();
            row.set_what(&text.replacen("{}", &ltr(&l.arg), 1));
            row.state(tr(match l.answer {
                Answer::Yes => "hw.yes",
                Answer::No => "hw.no",
                Answer::NotHere => "hw.not_here",
                Answer::Unknown => "hw.unknown",
            }), Level::Info);
        }
    });
}

fn fans(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let list = group("", "");
    col.append(&list.root);
    if found().shape == andalus_core::shape::Shape::Laptop {
        allows(st, col);
    }
    col.append(&links("", &[to(st, tr("or.heat"), tr("part.sensors_d"), "sensors", None)]));
    let shown = RefCell::new(None);
    let began = std::time::Instant::now();
    Box::new(move |v| {
        // (one that says nothing is left out where others do)
        let told = v.fans.list.iter().any(|f| f.speed.is_some());
        let mut rows: Vec<(String, String, String)> = v
            .fans
            .list
            .iter()
            .filter(|f| !f.maybe_empty && (f.stopped || f.speed.is_some() || !told))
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
            list.clear();
            let (rows, untold) = now.as_ref().unwrap();
            for (n, s, value) in rows {
                let v = fact_row(n, value);
                v.row.set_what(s);
                list.add(&v.row);
            }
            let own = found().battery;
            let (a, b) = match untold {
                Untold::No => ("", ""),
                Untold::Zero => ("part.fans_zero", "part.fans_zero_d"),
                Untold::Nothing if own => ("sn.nofan_laptop", "sn.nofan_laptop_d"),
                Untold::Nothing => ("part.fans_none", "part.fans_none_d"),
            };
            if !a.is_empty() {
                list.add(&Row::new(Sign::None, tr(a), tr(b)));
            }
            if *untold == Untold::Nothing && !own && !matches!(found().why, andalus_core::shape::Why::Virtual) {
                list.add_free(&label(tr("part.fans_bios"), &["k-what"]));
            }
            shown.replace(now);
        }
        String::new()
    })
}

fn battery(st: &Rc<Studio>, col: &gtk::Box) -> Body {
    let use_ = Use::new(col, part_name(Part::Battery));
    let water = load(col);
    let facts = Facts::new(col, "");
    col.append(&links("", &[to(st, tr("or.power"), tr("pt.power_d"), "devices", Some("rest-sleep"))]));
    Box::new(move |v| {
        let Some(b) = &v.battery else {
            use_.set(None, "", "");
            water.widget.set_visible(false);
            return String::new();
        };
        let (title, _) = super::sleep::of_battery(b);
        // (the number stands there already)
        let rest = title.split_once(['،', ',']).map_or(String::new(), |x| x.1.trim().to_string());
        use_.set(b.percent, &rest, "");
        let long = b.history.first().map_or(0.0, |p| p.ago.as_secs_f64());
        // a line of a few minutes says nothing about a battery
        water.widget.set_visible(long >= 300.0);
        water.set_span(long, &super::dashboard::ago(long as i64));
        water.set(vec![perf::waves(&b.history)]);
        let mut rows = vec![];
        if let Some(h) = b.health {
            rows.push((tr("pt.holds").into(), percent(h)));
        }
        if let (true, Some(l)) = (b.limits, b.limit) {
            rows.push((tr("part.limit").into(), if l >= 100 { tr("part.limit_none").to_string() } else { percent(f64::from(l)) }));
        }
        facts.set(rows);
        String::new()
    })
}
