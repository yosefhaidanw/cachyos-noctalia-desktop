//! The mouse and the touchpad: how fast, which way the wheel turns, what a tap does. Each device has
//! its own settings, as KDE keeps them ([`andalus_core::pointer`]).
use super::home::{heading, room};
use super::keyboard::{link, rooms, says};
use super::live::{self, board, flip, kde_link, pick, slide, Live};
use crate::court::{Areas, Plan, Track, GAP};
use crate::i18n::{tr, trf};
use crate::pic::{Pic, Scene};
use crate::shelf::{self, Head};
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::pointer::{self, Click, Device, Profile, Set, SCROLL};
use std::cell::RefCell;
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

// ---------------------------------------------------------------- the picture

/// How the pointer moves for the same move of the hand, which button is the main one, which way the
/// page goes, and what a touchpad's corner and taps do.
fn paint(s: &Scene, d: &Device, w: f64, h: f64) {
    let (k, set) = (s.k, &d.set);
    let x0 = (w - 340.0) / 2.0;
    let y0 = (h - 150.0) / 2.0;
    let (px, py) = (x0 + 4.0, y0 + 22.0);
    let left = set.left_handed == Some(true);
    if d.touchpad {
        s.rect(px, py + 4.0, 132.0, 106.0, 10.0, "rgba(20,30,34,.22)");
        s.rect(px, py, 132.0, 106.0, 10.0, k.key);
        // where a press is the other button
        match set.click {
            Some(Click::Corner) => {
                let x = if left { px } else { px + 66.0 };
                s.rect(x + 4.0, py + 78.0, 58.0, 24.0, 7.0, k.lit);
            }
            Some(Click::Fingers) => {
                s.dot(px + 80.0, py + 84.0, 8.0, k.lit);
                s.dot(px + 102.0, py + 80.0, 8.0, k.lit);
            }
            _ => {}
        }
        let (fx, fy) = (px + 40.0, py + 40.0);
        if set.tap == Some(true) {
            s.line(&circle(fx, fy, 20.0), 2.0, k.acc);
            s.line(&circle(fx, fy, 28.0), 1.3, k.acc);
        }
        s.dot(fx, fy, 11.0, k.case);
        s.line(&format!("M{} {}h28", fx + 34.0, fy), 3.0, k.acc);
        s.line(&format!("M{} {}l7 6-7 6", fx + 57.0, fy - 6.0), 3.0, k.acc);
    } else {
        let (mx, my) = (px + 24.0, py + 2.0);
        s.rect(mx + 2.0, my + 5.0, 66.0, 102.0, 32.0, "rgba(20,30,34,.22)");
        s.rect(mx, my, 66.0, 102.0, 32.0, k.key);
        // the main button
        let button = if left { format!("M{} {}v-10a32 32 0 0 0-32-32v42Z", mx + 66.0, my + 42.0) } else { format!("M{mx} {}v-10a32 32 0 0 1 32-32v42Z", my + 42.0) };
        s.fill(&button, k.lit);
        s.line(&format!("M{mx} {}h66M{} {my}v42", my + 42.0, mx + 33.0), 1.4, k.key_side);
        s.rect(mx + 28.0, my + 12.0, 10.0, 22.0, 5.0, k.case);
        // the finger pulls the wheel down
        s.line(&format!("M{} {}v28M{} {}l6 7 6-7", mx + 86.0, my + 10.0, mx + 80.0, my + 32.0), 3.0, k.on_desk);
    }
    // the screen: the way of the pointer
    let (sx, sy, sw) = (x0 + 166.0, y0 + 14.0, 172.0);
    s.window(sx, sy, sw, 112.0, 9.0);
    s.rect(sx + 68.0, sy + 114.0, 36.0, 6.0, 3.0, k.case);
    let speed = set.speed.unwrap_or(0.0);
    let far = 34.0 + (speed + 1.0) / 2.0 * 66.0;
    let (ax, ay) = (sx + 16.0, sy + 84.0);
    let at = |t: f64| (ax + far * t, ay - far * 0.5 * t);
    for i in 0..6 {
        // evenly, or further and further
        let t = f64::from(i) / 6.0;
        let (x, y) = at(if set.profile == Some(Profile::Adaptive) { t * t } else { t });
        s.dot(x, y, 2.6, k.acc);
    }
    let (x, y) = at(1.0);
    s.fill(&format!("M{x} {y}l0 21 5-5 4 8 4-2-4-8 7-1Z"), "#2b1d12");
    // a page, and which way it goes when the finger moves down
    let (gx, gy) = (sx + sw - 40.0, sy + 16.0);
    s.rect(gx, gy, 26.0, 78.0, 4.0, k.soft);
    s.line(&format!("M{} {}h14M{} {}h10M{} {}h14M{} {}h8", gx + 6.0, gy + 10.0, gx + 6.0, gy + 18.0, gx + 6.0, gy + 60.0, gx + 6.0, gy + 68.0), 2.2, k.line);
    let m = gx + 13.0;
    let d = if set.natural == Some(true) { format!("M{m} {}v22M{} {}l6 7 6-7", gy + 28.0, m - 6.0, gy + 44.0) } else { format!("M{m} {}v-22M{} {}l6-7 6 7", gy + 50.0, m - 6.0, gy + 34.0) };
    s.line(&d, 3.0, k.acc);
}

fn circle(x: f64, y: f64, r: f64) -> String {
    format!("M{} {y}a{r} {r} 0 1 0 {} 0a{r} {r} 0 1 0 {} 0", x - r, 2.0 * r, -2.0 * r)
}

// ---------------------------------------------------------------- the rooms

fn percent(v: f64) -> String {
    ltr(&format!("{:.0} %", (v + 1.0) * 50.0))
}

/// `2`: "2 times"
fn times(v: f64) -> String {
    if (v - 1.0).abs() < 0.001 { tr("ev.usual").into() } else { ltr(&format!("× {v}")) }
}

/// Beside each other; in a small window the taps have a line of their own (Tab goes a, b, c).
fn three(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const SMALL: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto, Auto], map: &[&["a", "b"], &["c", "c"]] };
    const WIDE: Plan = Plan { cols: &[Fr(1.0), Fr(1.0), Fr(1.0)], rows: &[Auto], map: &[&["a", "b", "c"]] };
    if w == Width::Small { &SMALL } else { &WIDE }
}

struct Show {
    page: Rc<Page>,
    body: gtk::Box,
    pic: Pic,
    shown: Rc<RefCell<Device>>,
}

fn open(show: &Rc<Show>, i: usize) {
    let p = &show.page;
    let Some(st) = p.st.upgrade() else { return };
    let Some(d) = p.want.borrow().get(i).cloned() else { return };
    p.forget();
    widgets::clear(&show.body);
    let s = d.set.clone();

    let a = room();
    a.append(&heading(tr("ev.move")));
    let (pic, shown) = (show.pic.downgrade(), show.shown.clone());
    let draw = move |f: &dyn Fn(&mut Device)| {
        f(&mut shown.borrow_mut());
        if let Some(p) = pic.upgrade() {
            p.queue_draw();
        }
    };
    if s.speed.is_some() {
        let draw = draw.clone();
        slide(p, &a, tr("ev.speed"), (-1.0, 1.0, 0.05), percent, move |v| v[i].set.speed.unwrap_or(0.0), move |v, x| v[i].set.speed = Some(x), move |x| draw(&|d| d.set.speed = Some(x)));
    }
    if s.speed.is_some() {
        let usual = link(tr("ev.speed_usual"));
        let w = Rc::downgrade(p);
        usual.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.change(|v| v[i].set.speed = Some(0.0));
            }
        });
        a.append(&usual);
        p.remember(move |v| usual.set_sensitive(v[i].set.speed.is_some_and(|x| x.abs() > 0.001)));
    }
    if s.profile.is_some() {
        if s.profile == Some(Profile::Other) {
            a.append(&label(tr("ev.accel_own"), &["opt-what"]));
        }
        flip(p, &a, tr("ev.accel"), tr("ev.accel_d"), move |v| v[i].set.profile == Some(Profile::Adaptive), move |v, on| v[i].set.profile = Some(if on { Profile::Adaptive } else { Profile::Flat }));
    }

    let b = room();
    b.append(&heading(tr(if d.touchpad { "ev.scrolling" } else { "ev.wheel" })));
    if s.scroll.is_some() {
        pick(p, &b, tr("ev.scroll"), "", SCROLL.iter().map(|v| (*v, times(*v))).collect(), |v| times(*v), move |v: &Vec<Device>| v[i].set.scroll.unwrap_or(1.0), move |v, x| v[i].set.scroll = Some(x));
    }
    if s.natural.is_some() {
        flip(p, &b, tr("ev.natural"), tr("ev.natural_d"), move |v| v[i].set.natural == Some(true), move |v, on| v[i].set.natural = Some(on));
    }
    if s.left_handed.is_some() {
        flip(p, &b, tr("ev.left"), tr(if d.touchpad { "ev.left_pad" } else { "ev.left_d" }), move |v| v[i].set.left_handed == Some(true), move |v, on| v[i].set.left_handed = Some(on));
    }

    let c = d.touchpad.then(|| taps(p, i, &s));
    let more = kde_link(&st, if d.touchpad { "kcm_touchpad" } else { "kcm_mouse" });
    b.append(&more);
    match c {
        None => show.body.append(&rooms(&a, &b, None)),
        Some(c) => {
            let g = Areas::new(GAP, three);
            for (n, r) in [("a", &a), ("b", &b), ("c", &c)] {
                g.put(n, r);
            }
            show.body.append(&g);
        }
    }
    p.remember(move |v| draw(&|d| d.clone_from(&v[i])));
    let name = trf(if d.touchpad { "ev.pic_pad" } else { "ev.pic_mouse" }, &[&ltr(d.name())]);
    show.pic.update_property(&[gtk::accessible::Property::Label(&name)]);
    p.sync();
}

fn taps(p: &Rc<Page>, i: usize, s: &Set) -> gtk::Box {
    let r = room();
    r.append(&heading(tr("ev.taps")));
    if s.tap.is_some() {
        flip(p, &r, tr("ev.tap"), tr("ev.tap_d"), move |v| v[i].set.tap == Some(true), move |v, on| v[i].set.tap = Some(on));
    }
    if s.two_is_middle.is_some() {
        flip(p, &r, tr("ev.two"), tr("ev.two_d"), move |v| v[i].set.two_is_middle == Some(false), move |v, on| v[i].set.two_is_middle = Some(!on));
    }
    if s.click.is_some() {
        pick(p, &r, tr("ev.click"), tr("ev.click_d"), vec![(Click::Corner, tr("ev.corner").to_string()), (Click::Fingers, tr("ev.fingers").to_string())], |_| tr("ev.own").into(), move |v: &Vec<Device>| v[i].set.click.unwrap_or(Click::Other), move |v, c| v[i].set.click = Some(c));
    }
    if s.typing.is_some() {
        flip(p, &r, tr("ev.typing"), tr("ev.typing_d"), move |v| v[i].set.typing == Some(true), move |v, on| v[i].set.typing = Some(on));
    }
    if s.with_mouse.is_some() {
        flip(p, &r, tr("ev.with_mouse"), "", move |v| v[i].set.with_mouse == Some(true), move |v, on| v[i].set.with_mouse = Some(on));
    }
    r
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

pub fn build(st: &Rc<Studio>, _: &Rc<Head>, at: Option<&str>) -> gtk::Widget {
    let at = at.map(str::to_string);
    live::when_read(st, pointer::read, move |st, holder, all| fill(st, holder, all, at.as_deref()), || says(tr("ev.no_kwin"), tr("ev.no_kwin_d")))
}

fn fill(st: &Rc<Studio>, holder: &gtk::Box, all: Vec<Device>, at: Option<&str>) {
    if all.is_empty() {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("dev-body");
        b.add_css_class("pg");
        b.append(&says(tr("ev.no_mouse"), tr("ev.no_mouse_d")));
        holder.append(&b);
        return;
    }
    // (someone who asks for the mouse's speed means the mouse, where there is one)
    let first = match at {
        Some("touchpad") | None => 0,
        Some(_) => all.iter().position(|d| !d.touchpad).unwrap_or(0),
    };
    let tabs: Vec<(String, Option<usize>)> = names(&all).into_iter().map(|n| (n, None)).collect();
    let shown = Rc::new(RefCell::new(all[first].clone()));
    let s2 = shown.clone();
    let pic = board(
        Box::new(move |sn, of, w, h| paint(&Scene::on(sn, of), &s2.borrow(), w, h)),
        160.0,
    );
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_vexpand(true);
    let show = Rc::new(Show { page: Live::new(st, all, pointer::read, write), body, pic, shown });
    let w = Rc::downgrade(&show);
    let head = Head::new(&tabs, move |i| {
        if let Some(s) = w.upgrade() {
            open(&s, i);
        }
    });
    head.only_tabs();
    head.root.set_visible(tabs.len() > 1);
    head.light(first);
    let inside = gtk::Box::new(gtk::Orientation::Vertical, 0);
    inside.append(&show.pic);
    inside.append(&show.body);
    let page = shelf::page(&head.root, &inside);
    page.set_vexpand(true);
    holder.append(&page);
    open(&show, first);
    st.keep(head);
    st.keep(show);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_of_a_kind_go_by_their_names() {
        let d = |n: &str, touchpad| Device { vendor: 1, product: 2, names: vec![n.into()], touchpad, set: Set::default() };
        let is = |v: &[Device]| names(v);
        assert_eq!(is(&[d("a", true), d("b", false)]), [tr("ev.touchpad"), tr("ev.mouse")]);
        let two = is(&[d("Example Mouse", false), d("Another Mouse With A Very Long Name Indeed", false)]);
        assert!(two[0].contains("Example Mouse") && two[1].contains('…') && !two[1].contains("Indeed"), "{two:?}");
    }

    #[test]
    fn the_drawings_can_be_read() {
        assert!(gtk::gsk::Path::parse(&circle(10.0, 10.0, 4.0)).is_ok());
    }
}
