//! The home page's column, beside the machine: one headline, what waits for the user (numbered as
//! on the drawing) with its button, and the last change with Undo. Everything else is one step
//! away in "All checks" (pages/dashboard.rs, which also does the checking).
use super::dashboard::{self, Act, Board, Check};
use crate::engine::{self, Level};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf, trn};
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::live::{Temp, Values};
use andalus_core::sensors::Heat;
use andalus_core::shape::Part;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Moves the hot box's bar.
type Move = Box<dyn Fn(&Temp)>;

/// What is told about the checks elsewhere: the numbers on the drawing.
pub type Marks = Rc<dyn Fn(&[(Part, u32)])>;

/// What the headline is made of.
#[derive(Default)]
struct Says {
    /// the checks have begun
    ready: bool,
    needs: usize,
    failed: bool,
    pending: bool,
    /// a check could not be done
    unsure: bool,
    at: String,
}

impl Says {
    fn title(&self, hot: bool) -> String {
        match self.needs {
            // "your PC is fine, one thing…" only when that is known
            n if n > 0 && !self.failed && (hot || self.unsure) => trn("dash6.attention", n, &[]),
            n if n > 0 => trn(if self.failed { "home.attention" } else { "home.waiting" }, n, &[]),
            _ if self.pending => tr("home.checking").into(),
            _ if self.unsure => tr("home.unsure").into(),
            _ => tr("home.fine").into(),
        }
    }

    fn sub(&self) -> String {
        if self.unsure {
            return tr("home.unsure_d").into();
        }
        let when = if self.at.is_empty() { String::new() } else { trf("home.checked", &[&ltr(&self.at)]) };
        [tr("home.fine_d"), &when].join(" ")
    }
}

/// Where on the machine a check belongs.
fn part_of(id: &str) -> Option<Part> {
    match id {
        "0-restart" | "1-updates-imp" | "7-microcode" => Some(Part::Cpu),
        "3-snapshots" | "4-disk" => Some(Part::Disk),
        "6-drivers" => Some(Part::Gpu),
        _ => None,
    }
}

/// The numbered diamond, as on the drawing.
fn mark(n: usize) -> gtk::Widget {
    let l = gtk::Label::new(Some(&n.to_string()));
    l.add_css_class("mark-n");
    let b = gtk::CenterBox::new();
    b.set_center_widget(Some(&l));
    b.add_css_class("mark");
    b.set_size_request(24, 24);
    b.set_valign(gtk::Align::Start);
    b.set_halign(gtk::Align::Center);
    b.upcast()
}

/// One thing that waits. `roomy`: the button under the text, else beside it; `short`: the title
/// only (the rest is in "All checks" and in the tooltip).
fn need(board: &Rc<Board>, n: usize, c: &Check, roomy: bool, short: bool) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    r.add_css_class("need");
    r.append(&mark(n));
    let t = gtk::Box::new(gtk::Orientation::Vertical, 2);
    t.set_hexpand(true);
    t.append(&label(&c.title, &["need-title"]));
    let button = c.act.as_ref().and_then(|a| board.button(a));
    if let Some(b) = &button {
        b.set_valign(gtk::Align::Center);
        if n == 1 {
            b.add_css_class("suggested-action");
        }
    }
    let sub = label(&c.sub, &["need-sub"]);
    sub.set_visible(!short && !c.sub.trim().is_empty());
    if short {
        r.set_tooltip_text(Some(&c.sub));
    }
    sub.set_hexpand(true);
    t.append(&sub);
    r.append(&t);
    if let Some(b) = button {
        if roomy {
            b.set_halign(gtk::Align::Start);
            b.set_margin_top(8);
            t.append(&b);
        } else {
            r.append(&b);
        }
    }
    r
}

/// A line without a number: fine, or just to know.
fn quiet(icon: &str, title: &str, sub: &str) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    r.add_css_class("fine");
    let g = Glyph::new(icon, 21);
    g.set_valign(gtk::Align::Start);
    r.append(&g);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.append(&label(title, &[]));
    if !sub.is_empty() {
        t.append(&label(sub, &["need-sub"]));
    }
    r.append(&t);
    r
}

pub fn column(st: &Rc<Studio>, marks: Marks) -> (gtk::Widget, super::machine::Update) {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.add_css_class("side");
    let title = label(tr("home.checking"), &["home-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    let sub = label("", &["home-sub"]);
    sub.set_visible(false);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // an overheated part comes before everything else
    let alarm = gtk::Box::new(gtk::Orientation::Vertical, 0);
    alarm.set_visible(false);
    let more = gtk::Button::builder().label(tr("home.all")).halign(gtk::Align::Start).build();
    more.add_css_class("flat");
    more.add_css_class("more-link");
    let w = Rc::downgrade(st);
    more.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("status");
        }
    });
    let last = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    last.add_css_class("last");
    last.set_vexpand(true);
    last.set_valign(gtk::Align::End);
    last.set_visible(false);
    // until what is installed is known (or the error, when it cannot be read)
    let load = gtk::Box::new(gtk::Orientation::Vertical, 0);
    title.set_visible(false);
    more.set_visible(false);
    for x in [alarm.upcast_ref::<gtk::Widget>(), load.upcast_ref(), title.upcast_ref(), sub.upcast_ref(), rows.upcast_ref(), more.upcast_ref(), last.upcast_ref()] {
        col.append(x);
    }
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&col).build();
    sc.set_margin_top(crate::studio::TOP);

    // one headline at a time: beside "very hot" nothing is called fine
    let hot = Rc::new(Cell::new(false));
    let say: Rc<RefCell<Says>> = Rc::default();
    let head: Rc<dyn Fn()> = {
        let (title, sub, hot, say) = (title.clone(), sub.clone(), hot.clone(), say.clone());
        Rc::new(move || {
            let (s, hot) = (say.borrow(), hot.get());
            title.set_text(&s.title(hot));
            title.set_visible(s.ready && !(hot && s.needs == 0));
            title.set_css_classes(if hot { &["home-title", "second"] } else { &["home-title"] });
            sub.set_text(&s.sub());
            sub.set_visible(s.ready && s.needs == 0 && !s.pending && !hot);
        })
    };
    let (w, tell) = (Rc::downgrade(st), head.clone());
    let show = move |board: &Rc<Board>, checks: &BTreeMap<&'static str, Check>| {
        let Some(st) = w.upgrade() else { return };
        let mut v: Vec<(&&str, &Check)> = checks.iter().collect();
        v.sort_by_key(|(_, c)| dashboard::place(c));
        let needs: Vec<_> = v.iter().filter(|(_, c)| c.waits()).collect();
        let pending = v.iter().any(|(_, c)| c.level.is_none());
        let n = needs.len();
        let failed = needs.iter().any(|(_, c)| c.level == Some(Level::Fail));
        let unsure = v.iter().any(|(_, c)| c.unsure);
        say.replace(Says { ready: true, needs: n, failed, pending, unsure, at: board.checked_at() });
        tell();
        widgets::clear(&rows);
        let small = st.win.width() > 0 && (st.win.width() < crate::column::NARROW || st.win.height() < 760);
        let mut on: Vec<(Part, u32)> = vec![];
        for (i, (id, c)) in needs.iter().enumerate() {
            rows.append(&need(board, i + 1, c, n <= 3 && !small, small));
            if let Some(p) = part_of(id) {
                on.push((p, i as u32 + 1));
            }
        }
        for (id, c) in &v {
            let updates = **id == "1-updates" && c.act == Some(Act::Update);
            if updates && !c.waits() {
                let r = quiet("clock", &c.title, &c.sub);
                if let Some(b) = board.button(&Act::Update) {
                    b.set_valign(gtk::Align::Center);
                    r.append(&b);
                }
                rows.append(&r);
            } else if c.unsure {
                rows.append(&quiet("help", &c.title, &c.sub));
            } else if n == 0 && c.level == Some(Level::Ok) {
                rows.append(&quiet("check", &c.title, ""));
            }
        }
        marks(&on);
        st.set_needs(n);
    };
    let st2 = st.clone();
    let hold = gtk::Box::new(gtk::Orientation::Vertical, 0);
    hold.append(&sc);
    sc.set_vexpand(true);
    // the context first (what is installed, the drivers), then the checks
    let links = more.clone();
    st.fill_when_ready(&load, move |st, ctx, _| {
        links.set_visible(true);
        let b = dashboard::checks(st, ctx, Box::new(show));
        st.keep(b);
    });
    last_change(&st2, &last);
    let (w, shown) = (Rc::downgrade(st), Cell::new(None::<Part>));
    let bar: RefCell<Option<Move>> = RefCell::default();
    let update = move |v: &Values| {
        let Some(st) = w.upgrade() else { return };
        let gpu = v.main_gpu().and_then(|g| g.temp.as_ref());
        let now = [(Part::Gpu, gpu), (Part::Cpu, v.cpu.temp.as_ref())].into_iter().find_map(|(p, t)| t.filter(|t| t.heat == Heat::Hot).map(|t| (p, *t)));
        let part = now.as_ref().map(|(p, _)| *p);
        if part != shown.replace(part) {
            widgets::clear(&alarm);
            alarm.set_visible(part.is_some());
            hot.set(part.is_some());
            head();
            bar.replace(now.as_ref().map(|(p, t)| hot_box(&st, *p, t, v.cpu.name.as_deref().unwrap_or_default(), &alarm)));
        }
        if let (Some(f), Some((_, t))) = (bar.borrow().as_ref(), &now) {
            f(t);
        }
    };
    (hold.upcast(), Box::new(update))
}

/// "The graphics card is very hot", how near its limit it is, and what helps. Returns what moves
/// the bar with the next readings.
fn hot_box(st: &Rc<Studio>, p: Part, t: &Temp, cpu: &str, into: &gtk::Box) -> Move {
    let title = label(tr(if p == Part::Gpu { "hot.gpu" } else { "hot.cpu" }), &["home-title", "hot-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    into.append(&title);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.add_css_class("hot-box");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let g = Glyph::new("warn", 24);
    g.set_valign(gtk::Align::Start);
    head.append(&g);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let line = label("", &["need-title"]);
    words.append(&line);
    // the processors that are built to run at their limit under full load
    let by_design = p == Part::Cpu && cpu.contains("Ryzen");
    words.append(&label(tr(if by_design { "sn.hot_amd" } else { "sn.hot_d" }), &["need-sub"]));
    head.append(&words);
    b.append(&head);
    let bar = gtk::LevelBar::new();
    bar.add_css_class("heat");
    for o in ["low", "high", "full"] {
        bar.remove_offset_value(Some(o));
    }
    b.append(&bar);
    let acts = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let q = gtk::Button::with_label(tr("hot.quiet"));
    q.add_css_class("suggested-action");
    let w = Rc::downgrade(st);
    q.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.power.set(&st, "power-saver");
        }
    });
    acts.append(&q);
    // there while it would change something: it goes when the service has really switched
    let q = q.downgrade();
    st.power.watch(move |p| {
        let Some(q) = q.upgrade() else { return false };
        q.set_visible(p.offers("power-saver") && p.active() != "power-saver");
        true
    });
    let f = gtk::Button::with_label(tr("part.fans"));
    let w = Rc::downgrade(st);
    f.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("part-fans");
        }
    });
    acts.append(&f);
    b.append(&acts);
    into.append(&b);
    let show = move |t: &Temp| {
        let deg = |v: f64| widgets::stat_text(&format!("{v:.0} °C"));
        line.set_text(&match t.limit {
            Some(l) => trf("hot.at_of", &[&deg(t.celsius), &deg(l)]),
            None => trf("hot.at", &[&deg(t.celsius)]),
        });
        bar.set_visible(t.limit.is_some());
        if let Some(l) = t.limit {
            bar.set_value(((t.celsius - 30.0) / (l + 5.0 - 30.0)).clamp(0.0, 1.0));
            bar.update_property(&[gtk::accessible::Property::Label(&line.text())]);
        }
    };
    show(t);
    Box::new(show)
}

/// "Last change, 2 hours ago" with Undo: the newest run that is still in effect.
fn last_change(st: &Rc<Studio>, b: &gtk::Box) {
    let (st, b) = (st.clone(), b.clone());
    st.clone().spawn(async move {
        let (runs, journal, (undos, undone)) = engine::bg(|| (apply::runs(), apply::read_journal(), apply::undo_records())).await;
        let Some(run) = runs.into_iter().find(|r| !undos.contains(r) && !undone.contains(r)) else { return };
        let n = journal.iter().filter(|e| e.run == run).count();
        if n == 0 {
            return;
        }
        let secs = run.parse::<i64>().ok().map(|t| (gtk::glib::real_time() / 1_000_000 - t).max(0));
        let when = secs.map(dashboard::ago).unwrap_or_else(|| widgets::date(&run));
        let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
        t.set_hexpand(true);
        t.append(&label(&trf("home.last", &[&when]), &["need-sub"]));
        t.append(&label(&trn("home.changes", n, &[]), &[]));
        b.append(&t);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.append(&Glyph::new("undo", 17));
        inner.append(&gtk::Label::new(Some(tr("home.undo"))));
        let u = gtk::Button::builder().child(&inner).valign(gtk::Align::Center).build();
        u.add_css_class("pill");
        u.update_property(&[gtk::accessible::Property::Label(tr("home.undo"))]);
        let w = Rc::downgrade(&st);
        u.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                super::center::confirm_undo(&st, run.clone());
            }
        });
        b.append(&u);
        b.set_visible(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fine_is_only_said_when_it_is_known() {
        let fine = tr("home.fine");
        assert_eq!(Says { ready: true, ..Says::default() }.title(false), fine);
        assert_ne!(Says { ready: true, unsure: true, ..Says::default() }.title(false), fine);
        assert_eq!(Says { ready: true, unsure: true, at: "11:02".into(), ..Says::default() }.sub(), tr("home.unsure_d"), "no time of a check that failed");
        // "Your PC is fine, one thing needs you" neither beside a hot part nor after a failed check
        let calm = Says { ready: true, needs: 1, ..Says::default() }.title(false);
        for (hot, unsure) in [(true, false), (false, true)] {
            assert_ne!(Says { ready: true, needs: 1, unsure, ..Says::default() }.title(hot), calm);
        }
    }
}
