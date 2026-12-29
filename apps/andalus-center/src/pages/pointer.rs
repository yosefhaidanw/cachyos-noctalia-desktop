//! The mouse and the touchpad: how fast, which way the page goes, what a tap does. Each device has its
//! own settings, as KDE keeps them ([`andalus_core::pointer`]), and all of them work at once.
use super::live::{self, flip, slide, words, Live};
use super::try_it;
use super::ways::{self, Way};
use crate::i18n::{tr, trf};
use crate::kit::{group, link_row, links, list_row, seg, void, Amount, Choice, Group, Page as Paper, Sign, Status, To, Void};
use crate::shelf::Head;
use crate::studio::Studio;
use crate::widgets::ltr;
use adw::prelude::*;
use andalus_core::pointer::{self, Click, Device, Profile, SCROLL};
use std::cell::Cell;
use std::rc::Rc;

type Page = Live<Vec<Device>>;

/// Where the search leads: the place, its name, further words.
pub const PLACES: &[(&str, &str, &str)] = &[
    ("mouse", "ev.mouse_tab", "mouse touchpad trackpad pointer cursor ماوس فأرة لوحة اللمس تاتش باد مؤشر"),
    ("mouse-speed", "ev.speed", "mouse pointer speed sensitivity dpi fast slow سرعة المؤشر الماوس الفأرة حساسية بطيء سريع"),
    ("mouse-acceleration", "ev.accel", "acceleration enhance pointer precision raw flat gaming aim تسارع تحسين دقة المؤشر"),
    ("mouse-scroll", "ev.scroll", "scroll wheel lines speed عجلة التمرير سرعة"),
    ("mouse-natural", "ev.natural", "natural reverse scrolling direction inverted mac اتجاه التمرير معكوس طبيعي"),
    ("mouse-left", "ev.left", "left handed swap buttons أعسر تبديل الأزرار اليد اليسرى"),
    ("mouse-touchpad", "ev.touchpad", "touchpad trackpad tap to click two finger right click typing palm تاتش باد نقر إصبعين كتابة"),
];

#[allow(clippy::ptr_arg)] // (as Live asks for it)
fn write(new: &Vec<Device>, was: &Vec<Device>) -> Result<Option<String>, String> {
    // (one control is one device: the others are as they were)
    match new.iter().zip(was).find(|(n, w)| n != w) {
        Some((n, w)) => pointer::change(n, w),
        None => Ok(None),
    }
}

/// How a speed is called: 0 is KDE's own, 1 and -1 are the ends.
fn speed_word(v: f64) -> &'static str {
    tr(match v {
        v if v <= -0.6 => "in.much_slower",
        v if v < -0.02 => "in.slower",
        v if v >= 0.6 => "in.much_faster",
        v if v > 0.02 => "in.faster",
        _ => "in.usual_speed",
    })
}

fn speed(v: f64) -> String {
    if v.abs() < 0.02 { tr("ev.usual").into() } else { ltr(&format!("{}{:.0} %", if v > 0.0 { "+" } else { "−" }, v.abs() * 100.0)) }
}

/// `2`: "× 2"
fn times(v: f64) -> String {
    if (v - 1.0).abs() < 0.001 { tr("ev.usual").into() } else { ltr(&format!("× {v}")) }
}

/// The place of a scrolling speed among those KDE offers (one that is set elsewhere: the nearest).
fn step(v: f64) -> f64 {
    let far = |x: &f64| (x / v.max(0.01)).ln().abs();
    SCROLL.iter().enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map_or(3.0, |x| x.0 as f64)
}

fn scroll_at(x: f64) -> f64 {
    SCROLL[(x.round().max(0.0) as usize).min(SCROLL.len() - 1)]
}

/// What the device does now, in one line.
fn says(d: &Device) -> String {
    let s = &d.set;
    if d.touchpad {
        return tr(if s.tap == Some(true) { "in.pad_tap" } else { "in.pad_press" }).into();
    }
    let speed = speed_word(s.speed.unwrap_or(0.0));
    match s.profile {
        Some(Profile::Adaptive) => trf("in.mouse_with", &[&speed]),
        Some(Profile::Flat) => trf("in.mouse_without", &[&speed]),
        _ => trf("in.mouse_is", &[&speed]),
    }
}

struct Show {
    page: Rc<Page>,
    paper: Rc<Paper>,
    status: Rc<Status>,
    at: Cell<usize>,
}

/// One device's settings in the page.
fn open(show: &Rc<Show>, i: usize) {
    let p = &show.page;
    let Some(st) = p.st.upgrade() else { return };
    let Some(d) = p.want.borrow().get(i).cloned() else { return };
    show.at.set(i);
    p.forget();
    show.paper.clear();
    let s = &d.set;
    let cols = live::columns(&show.paper);
    let g = group(tr("ev.move"), "");
    if s.speed.is_some() {
        let r = slide(p, &g, tr("in.speed"), Amount::new(-1.0, 1.0, 0.05).mark(0.0), (tr("in.slower"), tr("in.faster")), speed, move |v| v[i].set.speed.unwrap_or(0.0), move |v, x| v[i].set.speed = Some(x));
        r.row.at("speed");
    }
    if s.profile.is_some() {
        let r = flip(p, &g, tr("ev.accel"), if d.touchpad { "" } else { tr("in.accel_d") }, move |v| v[i].set.profile == Some(Profile::Adaptive), move |v, on| v[i].set.profile = Some(if on { Profile::Adaptive } else { Profile::Flat }));
        if s.profile == Some(Profile::Other) {
            r.set_what(tr("ev.accel_own"));
        }
        r.at("acceleration");
    }
    if d.touchpad {
        if s.typing.is_some() {
            flip(p, &g, tr("ev.typing"), "", move |v| v[i].set.typing == Some(true), move |v, on| v[i].set.typing = Some(on));
        }
        if s.with_mouse.is_some() {
            flip(p, &g, tr("ev.with_mouse"), "", move |v| v[i].set.with_mouse == Some(true), move |v, on| v[i].set.with_mouse = Some(on));
        }
        if let Some(t) = taps(p, i, &d) {
            cols.append(&t.root);
        }
        cols.append(&g.root);
        // (under both, its two settings side by side: all of the touchpad is seen at once)
        if let Some(w) = scrolling(p, i, &d) {
            show.paper.wide(&w.root);
        }
    } else {
        cols.append(&g.root);
        let w = scrolling(p, i, &d).unwrap_or_else(|| group(tr("ev.wheel"), ""));
        main_button(p, &w, i, &d);
        cols.append(&w.root);
    }
    let t = group(tr("in.try"), "");
    let w = Rc::downgrade(&st);
    t.add_free(&try_it::build(move || {
        if let Some(st) = w.upgrade() {
            st.go_at("tweaks", Some("slow-double-click".into()));
        }
    }));
    show.paper.wide(&t.root);
    show.paper.last(&links("", &[
        link_row(&st, Sign::None, tr("in.dbl_time"), "", To::Page("tweaks", Some("slow-double-click"))),
        link_row(&st, Sign::None, tr("in.ptr_size"), "", To::Page("center-look", Some("icons"))),
        link_row(&st, Sign::None, tr("in.dpi"), "", To::Page("devices", Some("mine"))),
        live::kde_link(&st, if d.touchpad { "kcm_touchpad" } else { "kcm_mouse" }),
    ]));
    let status = Rc::downgrade(&show.status);
    p.remember(move |v| {
        if let (Some(s), Some(d)) = (status.upgrade(), v.get(i)) {
            let two = d.touchpad && if d.set.tap == Some(true) { d.set.two_is_middle == Some(false) } else { d.set.click == Some(Click::Fingers) };
            s.say(&says(d), tr(if two { "in.pad_two" } else { "in.at_once" }));
        }
    });
    p.sync();
}

/// Which way the page goes, and how far.
fn scrolling(p: &Rc<Page>, i: usize, d: &Device) -> Option<Group> {
    let s = &d.set;
    if s.natural.is_none() && s.scroll.is_none() {
        return None;
    }
    let g = group(tr(if d.touchpad { "in.scrolling" } else { "ev.wheel" }), "");
    let halves = gtk::Box::new(if d.touchpad { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical }, 0);
    halves.set_homogeneous(d.touchpad);
    if d.touchpad {
        halves.add_css_class("pad-halves");
    }
    g.add(&halves);
    // (each in a box of its own: no line between two that are not one under the other)
    let half = |w: &gtk::Widget| {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(w);
        halves.append(&b);
    };
    if let Some(natural) = s.natural {
        let row = crate::kit::Row::new(Sign::None, tr(if d.touchpad { "in.fingers_up" } else { "in.wheel_down" }), "").at("natural");
        // (the way most people know stands first)
        let cards = if d.touchpad {
            [(Way::Fingers { with: true }, tr("in.with_fingers"), tr("in.like_phone")), (Way::Fingers { with: false }, tr("in.other_way"), tr("in.like_wheel"))]
        } else {
            [(Way::Wheel { down: true }, tr("in.page_down"), tr("in.like_most")), (Way::Wheel { down: false }, tr("in.page_up"), tr("in.like_phone"))]
        };
        let pad = d.touchpad;
        let w = Rc::downgrade(p);
        let (name, says) = (row.name(), cards.map(|c| c.1));
        let ways = ways::build(&row.name(), cards, natural == pad, move |first| {
            if let Some(p) = w.upgrade() {
                p.say_of(&name, live::pair(&name, says[usize::from(!first)]));
                p.change(|v| v[i].set.natural = Some(first == pad));
            }
        });
        row.under(&ways.root);
        if d.touchpad { half(row.upcast_ref()) } else { halves.append(&row) }
        p.remember(move |v| ways.set(v[i].set.natural.unwrap_or(false) == pad));
    }
    if s.scroll.is_some() {
        let into = if d.touchpad { gtk::Box::new(gtk::Orientation::Vertical, 0) } else { halves.clone() };
        let r = slide(p, &into, tr("ev.scroll"), Amount::new(0.0, (SCROLL.len() - 1) as f64, 1.0).mark(3.0), (tr("in.slower"), tr("in.faster")), |x| times(scroll_at(x)), move |v| step(v[i].set.scroll.unwrap_or(1.0)), move |v, x| v[i].set.scroll = Some(scroll_at(x)));
        r.row.at("scroll");
        if d.touchpad {
            half(into.upcast_ref());
        }
    }
    Some(g)
}

fn main_button(p: &Rc<Page>, g: &Group, i: usize, d: &Device) {
    if d.set.left_handed.is_some() {
        words(p, g, tr("in.main_button"), "", &[(false, tr("in.left_one")), (true, tr("in.right_one"))], move |v: &Vec<Device>| v[i].set.left_handed == Some(true), move |v, x| v[i].set.left_handed = Some(x)).at("left");
    }
}

fn taps(p: &Rc<Page>, i: usize, d: &Device) -> Option<Group> {
    let s = &d.set;
    if s.tap.is_none() && s.click.is_none() && s.two_is_middle.is_none() {
        return None;
    }
    let g = group(tr("in.taps"), "");
    if s.tap.is_some() {
        flip(p, &g, tr("ev.tap"), tr("in.tap_d"), move |v| v[i].set.tap == Some(true), move |v, on| v[i].set.tap = Some(on)).at("touchpad");
    }
    if s.click.is_some() {
        let r = words(p, &g, tr("in.right_press"), "", &[(Click::Fingers, tr("in.two_fingers")), (Click::Corner, tr("in.right_corner"))], move |v: &Vec<Device>| v[i].set.click.unwrap_or(Click::Other), move |v, c| v[i].set.click = Some(c));
        if s.click == Some(Click::Other) {
            r.set_what(tr("ev.own"));
        }
    }
    if s.two_is_middle.is_some() {
        let r = words(p, &g, tr("in.two_tap"), "", &[(false, tr("in.right")), (true, tr("in.middle"))], move |v: &Vec<Device>| v[i].set.two_is_middle == Some(true), move |v, x| v[i].set.two_is_middle = Some(x));
        // (without taps it has no effect)
        p.remember(move |v| r.why_not((v[i].set.tap == Some(false)).then(|| tr("in.needs_tap"))));
    }
    main_button(p, &g, i, d);
    Some(g)
}

/// "Touchpad", "Mouse"; several of a kind go by their names.
fn names(all: &[Device]) -> Vec<String> {
    let mice = all.iter().filter(|d| !d.touchpad).count();
    all.iter()
        .map(|d| match (d.touchpad, if d.touchpad { all.len() - mice } else { mice }) {
            (true, 1) => tr("ev.touchpad").to_string(),
            (false, 1) => tr("ev.mouse").to_string(),
            _ => {
                let n: String = d.name().chars().take(26).collect();
                ltr(&if n.len() < d.name().len() { format!("{}…", n.trim_end()) } else { n })
            }
        })
        .collect()
}

pub fn build(st: &Rc<Studio>, head: &Rc<Head>, at: Option<&str>) -> gtk::Widget {
    let at = at.map(str::to_string);
    live::page(st, head, 4, pointer::read, move |st, paper, status, all| fill(st, paper, status, all, at.as_deref()), |s| {
        s.say(tr("ev.mouse_tab"), "");
        void(Void::NotHere, tr("ev.no_kwin"), tr("ev.no_kwin_d"), None)
    })
}

fn fill(st: &Rc<Studio>, paper: &Rc<Paper>, status: &Rc<Status>, all: Vec<Device>, at: Option<&str>) {
    // (someone who asks for the mouse's speed means the mouse, where there is one)
    let first = match at {
        Some("touchpad") | None => 0,
        Some(_) => all.iter().position(|d| !d.touchpad).unwrap_or(0),
    };
    let show = Rc::new(Show { page: Live::new(st, all, pointer::read, write), paper: paper.clone(), status: status.clone(), at: Cell::new(first) });
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    status.end(&end);
    devices(&show, &end);
    if let Some(at) = at {
        crate::kit::arrive_at(&paper.root, at);
    }
    // one is plugged in or out while the page is open
    for signal in ["deviceAdded", "deviceRemoved"] {
        let (w, end) = (Rc::downgrade(&show), end.clone());
        live::hear(st, "org.kde.KWin", None, "org.kde.KWin.InputDeviceManager", signal, move || {
            let (w, end) = (w.clone(), end.clone());
            gtk::glib::spawn_future_local(async move {
                let now = crate::engine::bg(pointer::read).await.unwrap_or_default();
                let Some(show) = w.upgrade() else { return };
                let of = |v: &[Device]| v.iter().map(|d| d.names.clone()).collect::<Vec<_>>();
                let was = show.page.has.borrow().clone();
                if of(&now) == of(&was) {
                    return;
                }
                let i = was.get(show.at.get()).and_then(|d| now.iter().position(|n| n.names == d.names)).unwrap_or(0);
                show.at.set(i);
                show.page.want.replace(now.clone());
                show.page.has.replace(now);
                devices(&show, &end);
            });
        });
    }
    st.keep(show);
}

/// Which of them, where there are several; then its settings.
fn devices(show: &Rc<Show>, end: &gtk::Box) {
    crate::widgets::clear(end);
    let all = show.page.has.borrow().clone();
    let Some(st) = show.page.st.upgrade() else { return };
    if all.is_empty() {
        show.page.forget();
        show.paper.clear();
        show.status.say(tr("ev.mouse_tab"), "");
        show.paper.wide(&void(Void::Empty, tr("ev.no_mouse"), tr("in.no_mouse_d"), None));
        show.paper.last(&links("", &[live::kde_link(&st, "kcm_mouse")]));
        return;
    }
    if all.len() > 1 {
        let c = which(&names(&all), show.at.get());
        let w = Rc::downgrade(show);
        c.on_change(move |id| {
            if let (Some(s), Ok(i)) = (w.upgrade(), id.parse()) {
                open(&s, i);
            }
        });
        end.append(c.widget());
    }
    open(show, show.at.get());
}

fn which(names: &[String], now: usize) -> Choice {
    let all: Vec<(String, String)> = names.iter().enumerate().map(|(i, n)| (i.to_string(), n.clone())).collect();
    if all.len() > 4 {
        return list_row(tr("in.which"), "", all, &now.to_string());
    }
    seg(tr("in.which"), &all.iter().map(|(i, n)| (i.as_str(), n.as_str())).collect::<Vec<_>>(), &now.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::pointer::Set;

    #[test]
    fn devices_of_a_kind_go_by_their_names() {
        let d = |n: &str, touchpad| Device { vendor: 1, product: 2, names: vec![n.into()], touchpad, set: Set::default() };
        let is = |v: &[Device]| names(v);
        assert_eq!(is(&[d("a", true), d("b", false)]), [tr("ev.touchpad"), tr("ev.mouse")]);
        let two = is(&[d("Example Mouse", false), d("Another Mouse With A Very Long Name Indeed", false)]);
        assert!(two[0].contains("Example Mouse") && two[1].contains('…') && !two[1].contains("Indeed"), "{two:?}");
    }

    #[test]
    fn a_scrolling_speed_has_its_place_on_the_slider() {
        assert!(SCROLL.iter().enumerate().all(|(i, v)| step(*v) == i as f64 && scroll_at(i as f64) == *v));
        assert_eq!((step(1.0), step(1.1), step(9.0)), (3.0, 3.0, 8.0));
        assert_eq!((scroll_at(-1.0), scroll_at(40.0)), (0.3, 5.0));
    }

    #[test]
    fn the_heading_says_how_it_is() {
        let d = |set, touchpad| Device { vendor: 1, product: 2, names: vec!["x".into()], touchpad, set };
        let mouse = says(&d(Set { speed: Some(-0.3), profile: Some(Profile::Flat), ..Set::default() }, false));
        assert_eq!(mouse, trf("in.mouse_without", &[&tr("in.slower")]));
        assert_eq!(says(&d(Set { tap: Some(false), ..Set::default() }, true)), tr("in.pad_press"));
        assert_eq!([speed_word(0.0), speed_word(-1.0), speed_word(0.8)], [tr("in.usual_speed"), tr("in.much_slower"), tr("in.much_faster")]);
    }
}
