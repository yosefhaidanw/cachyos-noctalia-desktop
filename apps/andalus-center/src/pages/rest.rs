//! Light and sleep: the night light, and what the computer does when nobody uses it. Two parts, each
//! with a drawing of what is chosen.
use super::home::{heading, room};
use super::keyboard::{link, rooms, says};
use super::live::{self, board, flip, kde_link, one, pick, slide, Live};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::pic::{Pic, Scene};
use crate::shelf::{self, Head};
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::cities::{self, City};
use andalus_core::idle::{self, act, On, Power, Rest};
use andalus_core::nightlight::{self, Night, Now, Place, When, USUAL};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// Where the search leads: the place, its name, further words.
pub const PLACES: &[(&str, &str, &str)] = &[
    ("rest-night", "ev.night", "night light blue light warm eyes redshift flux temperature sunset ضوء ليلي ضوء أزرق راحة العين دافئ الغروب"),
    ("rest-sleep", "ev.sleep_tab", "power options sleep suspend hibernate screen off dim timeout never energy طاقة سكون نوم إطفاء الشاشة تعتيم مهلة"),
    ("rest-lid", "ev.lid", "lid close laptop clamshell غطاء إغلاق لابتوب"),
    ("rest-button", "ev.button", "power button shut down زر الطاقة إيقاف التشغيل"),
];

// ------------------------------------------------------------------------------- night light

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

fn night(st: &Rc<Studio>, body: &gtk::Box, pic: &Pic, draw: &Rc<RefCell<Drawn>>, (n, now): (Night, Option<Now>)) -> Rc<dyn std::any::Any> {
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
    let show = move |f: &dyn Fn(&mut Drawn)| {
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
            show2(&|d| {
                if let Drawn::Night(n) = d {
                    n.warmth = (7500.0 - v) as u32;
                }
            });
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
    attempt.set_sensitive(now.as_ref().is_some_and(|n| n.available));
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

    let now = Rc::new(RefCell::new(now));
    let (now2, state2) = (now.clone(), state.clone());
    p.remember(move |n| {
        state2.set_label(&said(n, now2.borrow().as_ref()));
        show(&|d| *d = Drawn::Night(n.clone()));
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

// ------------------------------------------------------------------------------- screen and sleep

/// "30 seconds", "5 minutes"
fn span(secs: u32) -> String {
    if secs < 60 || !secs.is_multiple_of(60) { trn("ev.secs", secs as usize, &[]) } else { trn("ev.mins", (secs / 60) as usize, &[]) }
}

fn act_name(a: u32) -> &'static str {
    tr(match a {
        act::NOTHING => "ev.a_nothing",
        act::SLEEP => "ev.a_sleep",
        act::HIBERNATE => "ev.a_hibernate",
        act::SHUT_DOWN => "ev.a_off",
        act::ASK => "ev.a_ask",
        act::LOCK => "ev.a_lock",
        act::SCREEN_OFF => "ev.a_screen",
        act::TOGGLE_SCREEN => "ev.a_toggle",
        _ => "ev.own",
    })
}

/// What happens one after the other when nobody is there: (seconds, 0 dims / 1 screen off / 2 the rest).
fn story(r: &Rest, can_dim: bool) -> Vec<(u32, u8)> {
    let mut v = vec![];
    // (dimming after the screen is off is nothing one sees; asleep nothing more happens)
    let end = (r.idle != act::NOTHING && r.sleep_secs > 0).then_some(r.sleep_secs as u32);
    let off = r.off.get().filter(|t| end.is_none_or(|e| *t < e));
    if let Some(t) = r.dim.get().filter(|t| can_dim && off.is_none_or(|o| *t < o) && end.is_none_or(|e| *t < e)) {
        v.push((t, 0));
    }
    v.extend(off.map(|t| (t, 1)));
    v.extend(end.map(|t| (t, 2)));
    v
}

fn paint_sleep(s: &Scene, p: &Power, w: f64, h: f64) {
    let k = s.k;
    let lines: Vec<(&Rest, bool)> = [Some((&p.mains, false)), p.battery.as_ref().map(|b| (b, true))].into_iter().flatten().collect();
    let width = 440.0;
    let x0 = (w - width) / 2.0;
    let each = 76.0;
    let y0 = (h - each * lines.len() as f64) / 2.0;
    let side = |x: f64| if is_arabic() { w - x } else { x };
    for (i, (r, battery)) in lines.iter().enumerate() {
        let y = y0 + each * i as f64 + 28.0;
        // where the power comes from
        let x = side(x0 + 18.0);
        if p.battery.is_some() {
            if *battery {
                s.rect(x - 14.0, y - 8.0, 26.0, 16.0, 4.0, k.on_desk);
                s.rect(x + 13.0, y - 3.5, 3.0, 7.0, 1.5, k.on_desk);
                s.rect(x - 11.0, y - 5.0, 13.0, 10.0, 2.0, k.lit);
            } else {
                s.line(&format!("M{} {}v-8M{} {}v-8M{x} {}v9", x - 5.0, y - 5.0, x + 5.0, y - 5.0, y + 6.0), 3.0, k.on_desk);
                s.fill(&format!("M{} {}h20v4a10 9 0 0 1-20 0Z", x - 10.0, y - 6.0), k.on_desk);
            }
        }
        let steps = story(r, p.can.dim);
        let gap = 100.0;
        let at = |i: usize| side(x0 + 76.0 + gap * i as f64);
        let last = at(steps.len());
        s.line(&format!("M{} {y}H{last}", at(0)), 2.5, k.on_desk);
        screen(s, at(0), y, 0);
        for (i, (secs, what)) in steps.iter().enumerate() {
            let x = at(i + 1);
            if *what == 2 {
                s.dot(x, y, 17.0, "#1d343f");
                if r.idle == act::SHUT_DOWN {
                    s.line(&format!("M{} {}a8 8 0 1 0 10 0M{x} {}v9", x - 5.0, y - 5.0, y - 9.0), 2.4, "#efe2cf");
                } else {
                    s.fill(&format!("M{} {}a9 9 0 1 0 8 12 7 7 0 0 1-8-12Z", x + 1.0, y - 9.0), "#efe2cf");
                }
            } else {
                screen(s, x, y, what + 1);
            }
            s.text(x, y + 31.0, &span(*secs), "IBM Plex Sans, IBM Plex Sans Arabic", 13.0, k.on_desk);
        }
    }
}

/// 0: in use, 1: dimmed, 2: off
fn screen(s: &Scene, x: f64, y: f64, how: u8) {
    s.rect(x - 24.0, y - 18.0, 48.0, 32.0, 4.0, "#2a2f33");
    s.rect(x - 21.0, y - 15.0, 42.0, 26.0, 2.0, ["#fffaf1", "#8d877c", "#11161a"][how as usize]);
    if how < 2 {
        s.line(&format!("M{} {}h16M{} {}h26M{} {}h22", x - 15.0, y - 8.0, x - 15.0, y - 2.0, x - 15.0, y + 4.0), 2.4, ["#17707c", "#4d5a58"][how as usize]);
    }
    s.rect(x - 8.0, y + 14.0, 16.0, 3.0, 1.5, s.k.case);
}

fn after(list: &[u32]) -> Vec<(Option<u32>, String)> {
    list.iter().map(|s| (Some(*s), span(*s))).chain([(None, tr("ev.never").to_string())]).collect()
}

fn source(p: &Rc<Live<Power>>, on: On, title: &str) -> gtk::Box {
    let now = p.has.borrow().clone();
    let can = now.can;
    let r = room();
    r.append(&heading(title));
    let say = |v: &Option<u32>| v.map_or(tr("ev.never").to_string(), span);
    if can.dim {
        pick(p, &r, tr("ev.dim"), "", after(&idle::DIM), say, move |w: &Power| w.of(on).dim.get(), move |w, v| w.of_mut(on).dim.set(v));
    }
    pick(p, &r, tr("ev.screen_off"), "", after(&idle::OFF), say, move |w: &Power| w.of(on).off.get(), move |w, v| w.of_mut(on).off.set(v));
    let (idles, buttons, lids) = idle::choices(can);
    // sleep; or what is chosen elsewhere in its place ("Shuts down after")
    let first = now.of(on).idle;
    if can.sleep || first != act::NOTHING {
        let name = match first {
            act::NOTHING | act::SLEEP => tr("ev.sleeps").to_string(),
            a => trf("ev.other_after", &[&act_name(a)]),
        };
        let what = if first == act::NOTHING || idles.contains(&first) { "" } else { tr("ev.own_d") };
        let again = if first == act::NOTHING { act::SLEEP } else { first };
        pick(
            p,
            &r,
            &name,
            what,
            after(&idle::SLEEP),
            say,
            move |w: &Power| Some(w.of(on).sleep_secs).filter(|s| w.of(on).idle != act::NOTHING && *s > 0).map(|s| s as u32),
            move |w, v| {
                let r = w.of_mut(on);
                match v {
                    Some(s) => (r.idle, r.sleep_secs) = (again, i64::from(s)),
                    None => r.idle = act::NOTHING,
                }
            },
        );
    } else {
        r.append(&label(tr("ev.no_sleep"), &["know-d", "ev-state"]));
    }
    let acts = |v: Vec<u32>| v.into_iter().map(|a| (a, act_name(a).to_string())).collect::<Vec<_>>();
    pick(p, &r, tr("ev.button"), "", acts(buttons), |a| act_name(*a).into(), move |w: &Power| w.of(on).button, move |w, a| w.of_mut(on).button = a);
    if can.lid {
        pick(p, &r, tr("ev.lid"), "", acts(lids), |a| act_name(*a).into(), move |w: &Power| w.of(on).lid, move |w, a| w.of_mut(on).lid = a);
        flip(p, &r, tr("ev.lid_rests"), "", move |w| w.of(on).lid_rests, move |w, v| w.of_mut(on).lid_rests = v);
    }
    r
}

fn sleep(st: &Rc<Studio>, body: &gtk::Box, pic: &Pic, draw: &Rc<RefCell<Drawn>>, now: Power) -> Rc<dyn std::any::Any> {
    let laptop = now.battery.is_some();
    let p: Rc<Live<Power>> = Live::new(st, now, Power::read, idle::change);
    let a = source(&p, On::Mains, tr(if laptop { "ev.mains" } else { "ev.alone" }));
    let b = if laptop {
        source(&p, On::Battery, tr("ev.battery"))
    } else {
        says(tr("ev.good"), tr("ev.good_d"))
    };
    if laptop {
        b.append(&label(tr("ev.low"), &["know-d", "ev-state"]));
    }
    b.append(&kde_link(st, "kcm_powerdevilprofilesconfig"));
    body.append(&rooms(&a, &b, None));
    let (pic, draw) = (pic.downgrade(), draw.clone());
    p.remember(move |w| {
        draw.replace(Drawn::Sleep(w.clone()));
        if let Some(p) = pic.upgrade() {
            p.queue_draw();
        }
    });
    p.sync();
    p
}

// ------------------------------------------------------------------------------- the page

enum Drawn {
    Nothing,
    Night(Night),
    Sleep(Power),
}

/// What is asked of KDE before the page can be shown.
type Found = (Night, Option<Now>, Option<Power>);

struct Show {
    st: Weak<Studio>,
    found: RefCell<Option<Found>>,
    body: gtk::Box,
    pic: Pic,
    draw: Rc<RefCell<Drawn>>,
    /// the part that is open
    part: RefCell<Option<Rc<dyn std::any::Any>>>,
    turn: Cell<u32>,
}

fn read() -> Found {
    (Night::read(), nightlight::now(), Power::read())
}

fn open(show: &Rc<Show>, i: usize) {
    let turn = show.turn.get() + 1;
    show.turn.set(turn);
    // what was read for the first part is as old as the page: the next one reads again
    if let Some(f) = show.found.take() {
        fill(show, i, f);
        return;
    }
    let (Some(st), w) = (show.st.upgrade(), Rc::downgrade(show)) else { return };
    st.spawn(async move {
        let f = crate::engine::bg(read).await;
        if let Some(s) = w.upgrade().filter(|s| s.turn.get() == turn) {
            fill(&s, i, f);
        }
    });
}

fn fill(show: &Rc<Show>, i: usize, (night_now, kwin, power): Found) {
    let Some(st) = show.st.upgrade() else { return };
    widgets::clear(&show.body);
    show.part.take();
    let there = if i == 0 { kwin.is_some() } else { power.is_some() };
    show.pic.set_visible(there);
    show.pic.update_property(&[gtk::accessible::Property::Label(tr(if i == 0 { "ev.pic_night" } else { "ev.pic_sleep" }))]);
    let part = match (i, power) {
        (0, _) if there => night(&st, &show.body, &show.pic, &show.draw, (night_now, kwin)),
        (1, Some(p)) => sleep(&st, &show.body, &show.pic, &show.draw, p),
        (0, _) => return show.body.append(&says(tr("ev.no_kwin"), tr("ev.no_night_d"))),
        _ => return show.body.append(&says(tr("ev.no_kwin"), tr("ev.no_power_d"))),
    };
    show.part.replace(Some(part));
}

pub fn build(st: &Rc<Studio>, _: &Rc<Head>, at: Option<&str>) -> gtk::Widget {
    let first = usize::from(matches!(at, Some("sleep" | "lid" | "button")));
    live::when_read(st, || Some(read()), move |st, holder, f| put(st, holder, f, first), || says("", ""))
}

fn put(st: &Rc<Studio>, holder: &gtk::Box, f: Found, first: usize) {
    let draw = Rc::new(RefCell::new(Drawn::Nothing));
    let d2 = draw.clone();
    let pic = board(
        Box::new(move |sn, of, w, h| {
            let s = Scene::on(sn, of);
            match &*d2.borrow() {
                Drawn::Nothing => {}
                Drawn::Night(n) => paint_night(&s, n, w),
                Drawn::Sleep(p) => paint_sleep(&s, p, w, h),
            }
        }),
        160.0,
    );
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_vexpand(true);
    let show = Rc::new(Show { st: Rc::downgrade(st), found: RefCell::new(Some(f)), body, pic, draw, part: RefCell::default(), turn: Cell::new(0) });
    let w = Rc::downgrade(&show);
    // (each is a part of its own place: night light with the screens, sleep with the power)
    let head = Head::new(&[], move |i| {
        if let Some(s) = w.upgrade() {
            open(&s, i);
        }
    });
    head.only_tabs();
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
    use andalus_core::idle::After;

    #[test]
    fn what_happens_in_its_order() {
        let can = idle::Can { dim: true, sleep: true, ..idle::Can::default() };
        let mut r = idle::usual(On::Mains, can);
        assert_eq!(story(&r, true), [(300, 0), (600, 1), (900, 2)]);
        assert_eq!(story(&r, false), [(600, 1), (900, 2)]);
        r.off = After { on: true, secs: 120 };
        assert_eq!(story(&r, true), [(120, 1), (900, 2)], "it is dark before it would dim");
        r.idle = act::NOTHING;
        r.off.set(None);
        assert_eq!(story(&r, true), [(300, 0)]);
    }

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
