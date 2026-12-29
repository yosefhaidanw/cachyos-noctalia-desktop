//! The night light: when the screen gets warmer, and how warm, with a drawing of it.
use super::home::{heading, room};
use super::keyboard::{link, rooms, says};
use super::live::{self, board, kde_link, one, pick, slide, Live};
use crate::i18n::{is_arabic, tr, trf};
use crate::pic::{Pic, Scene};
use crate::shelf::Head;
use crate::studio::Studio;
use crate::widgets::{label, ltr};
use adw::prelude::*;
use andalus_core::cities::{self, City};
use andalus_core::nightlight::{self, Night, Now, Place, When, USUAL};
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// Where the search leads: the place, its name, further words.
pub const PLACES: &[(&str, &str, &str)] = &[
    ("rest-night", "ev.night", "night light blue light warm eyes redshift flux temperature sunset ضوء ليلي ضوء أزرق راحة العين دافئ الغروب"),
];

/// The colour a white page has at this warmth (6500: white), between a few known ones.
fn tint(kelvin: f64) -> (f64, f64, f64) {
    const AT: [(f64, f64, f64); 6] = [(1000.0, 0.22, 0.0), (2000.0, 0.54, 0.09), (3000.0, 0.71, 0.42), (4000.0, 0.83, 0.65), (5000.0, 0.91, 0.82), (6500.0, 1.0, 1.0)];
    let i = AT.windows(2).position(|p| kelvin <= p[1].0).unwrap_or(AT.len() - 2);
    let (a, b) = (AT[i], AT[i + 1]);
    let t = ((kelvin - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    (1.0, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn css(c: (f64, f64, f64)) -> String {
    let n = |x: f64| (x * 255.0).round() as u8;
    format!("rgb({},{},{})", n(c.0), n(c.1), n(c.2))
}

fn clock(m: u32) -> String {
    ltr(&format!("{:02}:{:02}", m / 60 % 24, m % 60))
}

/// From when to when it is warm today, in minutes of the local day. None: not at all, or all day.
fn hours(n: &Night) -> Option<(u32, u32)> {
    match n.when() {
        When::Off | When::Always => None,
        When::Times => Some((n.evening, n.morning)),
        When::Sun => {
            let Place::At(lat, lon) = n.place else { return None };
            let d = glib::DateTime::now_local().ok()?;
            let off = d.utc_offset().as_seconds() as f64 / 60.0;
            let (up, down) = nightlight::sun(lat, lon, d.day_of_year())?;
            let here = |m: f64| (m + off).rem_euclid(1440.0).round() as u32 % 1440;
            Some((here(down), here(up)))
        }
    }
}

/// A screen with the chosen warmth, and the day from noon to noon with its warm hours.
fn paint_night(s: &Scene, n: &Night, w: f64) {
    let k = s.k;
    let x0 = (w - 420.0) / 2.0;
    let when = n.when();
    // the screen, by day and warm
    let day = "rgb(255,255,255)".to_string();
    let warm = css(tint(f64::from(n.warmth)));
    let (sx, sy) = (x0 + 140.0, 8.0);
    s.rect(sx, sy + 3.0, 140.0, 84.0, 7.0, "rgba(20,30,34,.25)");
    s.rect(sx, sy, 140.0, 84.0, 7.0, "#2a2f33");
    s.rect(sx + 5.0, sy + 5.0, 130.0, 74.0, 4.0, if when == When::Off { &day } else { &warm });
    s.line(&format!("M{} {}h54M{} {}h98M{} {}h86M{} {}h92", sx + 18.0, sy + 21.0, sx + 18.0, sy + 36.0, sx + 18.0, sy + 49.0, sx + 18.0, sy + 62.0), 3.6, "rgba(43,29,18,.42)");
    s.rect(sx + 52.0, sy + 86.0, 36.0, 5.0, 2.5, k.case);
    // the day; in Arabic it runs the other way
    let (bx, by, bw) = (x0 + 34.0, 116.0, 352.0);
    let at = |m: f64| {
        let t = (m - 720.0).rem_euclid(1440.0) / 1440.0;
        bx + bw * if is_arabic() { 1.0 - t } else { t }
    };
    s.rect(bx, by, bw, 14.0, 7.0, if when == When::Always { &warm } else { "#ffffff" });
    if let Some((from, to)) = hours(n) {
        let (a, b) = (at(f64::from(from)), at(f64::from(to)));
        // (over noon: only with odd times of the person's own)
        let parts = if (a < b) != is_arabic() { vec![(a.min(b), a.max(b))] } else { vec![(bx, a.min(b)), (a.max(b), bx + bw)] };
        for (l, r) in parts {
            s.rect(l, by, (r - l).max(2.0), 14.0, 7.0, &warm);
            s.rect(l, by, (r - l).max(2.0), 14.0, 7.0, "rgba(190,90,20,.28)");
        }
        for (x, m) in [(a, from), (b, to)] {
            s.text(x, by + 26.0, &format!("{:02}:{:02}", m / 60, m % 60), "IBM Plex Sans", 13.0, k.on_desk);
        }
    }
    // noon at both ends, midnight in the middle
    for x in [bx - 17.0, bx + bw + 17.0] {
        s.dot(x, by + 7.0, 6.0, "#e0962c");
    }
    let m = bx + bw / 2.0;
    s.fill(&format!("M{} {}a6.5 6.5 0 1 0 6 9 5.2 5.2 0 0 1-6-9Z", m, by - 14.5), k.on_desk);
}

fn words(v: f64) -> String {
    tr(match v as u32 {
        0..=2999 => "ev.warm_4",
        3000..=3999 => "ev.warm_3",
        4000..=4999 => "ev.warm_2",
        5000..=5999 => "ev.warm_1",
        _ => "ev.warm_0",
    })
    .into()
}

/// What KWin does now, in a sentence.
fn said(n: &Night, now: Option<&Now>) -> String {
    let Some(now) = now else { return String::new() };
    if !now.available {
        return tr("ev.night_cannot").into();
    }
    if !n.on {
        return tr("ev.night_off_now").into();
    }
    if now.paused {
        return tr("ev.night_paused").into();
    }
    if n.always {
        return tr("ev.night_all_now").into();
    }
    let at = now.next.and_then(|t| glib::DateTime::from_unix_local(t).ok()).map(|d| clock((d.hour() * 60 + d.minute()) as u32));
    match (at, now.day) {
        (Some(t), true) => trf("ev.night_from", &[&t]),
        (Some(t), false) => trf("ev.night_until", &[&t]),
        _ => String::new(),
    }
}

fn city_name(c: &City) -> String {
    if is_arabic() { c.3.into() } else { c.2.into() }
}

/// What the list of cities has: KDE's own way (only where it is chosen), a city, or a place that is
/// none of them.
#[derive(Clone, PartialEq)]
enum At {
    Unset,
    Kde,
    City(&'static str),
    Else,
}

fn place_of(p: Place) -> At {
    match p {
        Place::Unset => At::Unset,
        Place::Kde => At::Kde,
        Place::At(a, b) => cities::at(a, b).map_or(At::Else, |c| At::City(c.0)),
    }
}

/// (`home`: the city of the computer's own time zone)
fn home() -> (f64, f64) {
    let c = cities::here().or_else(|| cities::find("makkah"));
    c.map_or((21.42, 39.83), |c| (c.4, c.5))
}

fn night(st: &Rc<Studio>, body: &gtk::Box, pic: &Pic, draw: &Rc<RefCell<Night>>, (n, now): (Night, Now)) -> Rc<dyn std::any::Any> {
    let p: Rc<Live<Night>> = Live::new(st, n, || Some(Night::read()), nightlight::change);
    let first = p.has.borrow().clone();
    let a = room();
    a.append(&heading(tr("ev.when")));
    let mut ways = vec![(When::Off, tr("ev.off"), tr("ev.off_d")), (When::Sun, tr("ev.sun"), tr("ev.sun_d")), (When::Times, tr("ev.times"), tr("ev.times_d"))];
    if first.when() == When::Always {
        ways.push((When::Always, tr("ev.always"), tr("ev.always_d")));
    }
    let h = home();
    one(&p, &a, &ways, Night::when, move |n, w| n.choose(w, h));

    // the city or the times, in the same place
    let more = gtk::Stack::new();
    more.set_vhomogeneous(true);
    let none = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let sun = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let mut all: Vec<(At, String)> = cities::CITIES.iter().map(|c| (At::City(c.0), city_name(c))).collect();
    all.sort_by(|x, y| x.1.cmp(&y.1));
    if first.place == Place::Kde {
        all.insert(0, (At::Kde, tr("ev.city_kde").into()));
    }
    let own = first.place;
    let d = pick(
        &p,
        &sun,
        tr("ev.city"),
        tr(if first.place == Place::Kde { "ev.city_kde_d" } else { "ev.city_d" }),
        all,
        |v| if *v == At::Unset { "–".into() } else { tr("ev.city_own").into() },
        |n: &Night| place_of(n.place),
        move |n, v| match v {
            At::City(id) => {
                if let Some(c) = cities::find(id) {
                    n.place = Place::At(c.4, c.5);
                }
            }
            At::Kde => n.place = Place::Kde,
            At::Else => n.place = own,
            At::Unset => {}
        },
    );
    d.set_enable_search(true);
    d.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    d.set_expression(Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string")));
    let times = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let halves = || (0..48).map(|i| (i * 30, clock(i * 30))).collect::<Vec<_>>();
    pick(&p, &times, tr("ev.from"), "", halves(), |m| clock(*m), |n: &Night| n.evening, |n, m| n.evening = m);
    pick(&p, &times, tr("ev.to"), "", halves(), |m| clock(*m), |n: &Night| n.morning, |n, m| n.morning = m);
    for (name, w) in [("none", &none), ("sun", &sun), ("times", &times)] {
        more.add_named(w, Some(name));
    }
    a.append(&more);
    p.remember(move |n| {
        more.set_visible_child_name(match n.when() {
            When::Sun => "sun",
            When::Times => "times",
            _ => "none",
        });
    });

    let b = room();
    b.append(&heading(tr("ev.warmth")));
    let (pic2, draw2) = (pic.downgrade(), draw.clone());
    let show = move |f: &dyn Fn(&mut Night)| {
        f(&mut draw2.borrow_mut());
        if let Some(p) = pic2.upgrade() {
            p.queue_draw();
        }
    };
    let show2 = show.clone();
    // (warm at the end one pulls it to: the numbers of KDE run the other way)
    let bar = slide(
        &p,
        &b,
        tr("ev.warm"),
        (f64::from(nightlight::WARMTH.0), f64::from(nightlight::WARMTH.1), 100.0),
        |v| words(7500.0 - v),
        |n: &Night| 7500.0 - f64::from(n.warmth),
        |n, v| n.warmth = (7500.0 - v) as u32,
        move |v| {
            show2(&|n| n.warmth = (7500.0 - v) as u32);
        },
    );
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let usual = link(tr("ev.warm_usual"));
    let w = Rc::downgrade(&p);
    usual.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            p.change(|n| n.warmth = USUAL);
        }
    });
    let attempt = link(tr("ev.try"));
    let ends: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let ends2 = ends.clone();
    let bar2 = bar.downgrade();
    attempt.connect_clicked(move |b| {
        if let Some(t) = ends2.take() {
            t.remove();
            b.set_label(tr("ev.try"));
            glib::spawn_future_local(crate::engine::bg(nightlight::stop_preview));
            return;
        }
        let k = bar2.upgrade().map_or(USUAL, |s| (7500.0 - s.value()) as u32);
        b.set_label(tr("ev.try_end"));
        glib::spawn_future_local(crate::engine::bg(move || {
            let _ = nightlight::preview(k);
        }));
        // KWin ends it by itself after 15 seconds
        let (b2, e2) = (b.downgrade(), ends2.clone());
        ends2.replace(Some(glib::timeout_add_local_once(Duration::from_secs(8), move || {
            e2.take();
            if let Some(b) = b2.upgrade() {
                b.set_label(tr("ev.try"));
            }
            glib::spawn_future_local(crate::engine::bg(nightlight::stop_preview));
        })));
    });
    // (the page goes: so does the attempt)
    attempt.connect_unrealize(move |_| {
        if let Some(t) = ends.take() {
            t.remove();
            glib::spawn_future_local(crate::engine::bg(nightlight::stop_preview));
        }
    });
    attempt.set_sensitive(now.available);
    line.append(&attempt);
    line.append(&usual);
    b.append(&line);
    p.remember(move |n| usual.set_sensitive(n.warmth != USUAL));
    let state = label("", &["know-d", "ev-state"]);
    b.append(&state);
    if first.theme_follows {
        b.append(&label(tr("ev.theme_follows"), &["know-d"]));
    }
    b.append(&kde_link(st, "kcm_nightlight"));

    let now = Rc::new(RefCell::new(Some(now)));
    let (now2, state2) = (now.clone(), state.clone());
    p.remember(move |n| {
        state2.set_label(&said(n, now2.borrow().as_ref()));
        show(&|d| d.clone_from(n));
    });
    // KWin has its next time a moment after the change
    let w = Rc::downgrade(&p);
    p.afterwards(move || {
        let (w, now) = (w.clone(), now.clone());
        glib::spawn_future_local(async move {
            glib::timeout_future(Duration::from_millis(400)).await;
            now.replace(crate::engine::bg(nightlight::now).await);
            if let Some(p) = w.upgrade() {
                p.sync();
            }
        });
    });
    body.append(&rooms(&a, &b, None));
    p.sync();
    p
}

// ------------------------------------------------------------------------------- the page

pub fn build(st: &Rc<Studio>, _: &Rc<Head>, _: Option<&str>) -> gtk::Widget {
    live::when_read(st, || nightlight::now().map(|now| (Night::read(), now)), put, || {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&says(tr("ev.no_kwin"), tr("ev.no_night_d")));
        b
    })
}

fn put(st: &Rc<Studio>, holder: &gtk::Box, found: (Night, Now)) {
    let draw = Rc::new(RefCell::new(found.0.clone()));
    let d2 = draw.clone();
    let pic = board(Box::new(move |sn, of, w, _| paint_night(&Scene::on(sn, of), &d2.borrow(), w)), 160.0);
    pic.update_property(&[gtk::accessible::Property::Label(tr("ev.pic_night"))]);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_vexpand(true);
    let part = night(st, &body, &pic, &draw, found);
    holder.append(&live::pictured(&pic, &body));
    st.keep(Rc::new(part));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmer_is_redder() {
        assert_eq!(tint(6500.0), (1.0, 1.0, 1.0));
        let (a, b) = (tint(4500.0), tint(2500.0));
        assert!(a.1 > b.1 && a.2 > b.2);
        assert_eq!(css(tint(1000.0)), "rgb(255,56,0)");
    }

    #[test]
    fn a_place_in_the_list() {
        assert!(place_of(Place::At(24.71, 46.68)) == At::City("riyadh") && place_of(Place::At(0.0, 0.0)) == At::Else);
    }
}
