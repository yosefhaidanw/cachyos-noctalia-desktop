//! The night light: when the screen gets warmer, and how warm. The day with its warm hours is drawn
//! beside the choice ([`super::night_day`]), and the screen itself shows the warmth while it is chosen.
use super::live::{self, one, pick, pick_alone, slide, Live, Newest};
use super::night_day::{minute, Scenery, Today, Warm};
use crate::i18n::{is_arabic, tr, trf};
use crate::kit::{group, link_row, links, list_is, quiet_button, void, Amount, Page as Paper, Row, Sign, Status, To, Void};
use crate::shelf::Head;
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{label, ltr};
use adw::prelude::*;
use andalus_core::cities::{self, City};
use andalus_core::nightlight::{self, Night, Now, Place, When, USUAL};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Where the search leads: the place, its name, further words.
pub const PLACES: &[(&str, &str, &str)] = &[
    ("rest-night", "ev.night", "night light blue light warm eyes redshift flux temperature sunset ضوء ليلي ضوء أزرق راحة العين دافئ الغروب"),
];

/// The slider goes from pale to warm; KDE's numbers (kelvin) run the other way.
const TURN: f64 = (nightlight::WARMTH.0 + nightlight::WARMTH.1) as f64;

fn clock(m: u32) -> String {
    ltr(&format!("{:02}:{:02}", m / 60 % 24, m % 60))
}

/// Sunrise and sunset there today, in minutes of the local day. None: the sun does not do both.
fn sun(p: Place) -> Option<(u32, u32)> {
    let (lat, lon) = if let Place::At(a, b) = p { (a, b) } else { home() };
    let d = glib::DateTime::now_local().ok()?;
    let off = d.utc_offset().as_seconds() as f64 / 60.0;
    let (up, down) = nightlight::sun(lat, lon, d.day_of_year())?;
    let here = |m: f64| (m + off).rem_euclid(1440.0).round() as u32 % 1440;
    Some((here(up), here(down)))
}

/// From when to when it is warm today. None: not at all, all day, or only KDE knows.
fn hours(n: &Night) -> Option<(u32, u32)> {
    match n.when() {
        When::Off | When::Always => None,
        When::Times => Some((n.evening, n.morning)),
        When::Sun if n.place == Place::Kde => None,
        When::Sun => sun(n.place).map(|(up, down)| (down, up)),
    }
}

/// Is `m` between the two, over midnight too?
fn within(m: u32, (from, to): (u32, u32)) -> bool {
    (m + 1440 - from) % 1440 < (to + 1440 - from) % 1440
}

fn today(n: &Night) -> Today {
    let day = sun(n.place);
    let (up, down) = day.unwrap_or((360, 1080));
    let two = |a: u32, b: u32| (f64::from(a), f64::from(b));
    let warm = match n.when() {
        When::Off => Warm::Would(f64::from(down), f64::from(up)),
        When::Always => Warm::AllDay,
        When::Times => Warm::From(f64::from(n.evening), f64::from(n.morning)),
        When::Sun => Warm::From(f64::from(down), f64::from(up)),
    };
    Today { sun: day.map(|(a, b)| two(a, b)), warm, kelvin: f64::from(n.warmth), now: minute() }
}

/// How it stands: the page's heading, the same in short for Home, and whether that needs a look.
pub(crate) fn state(n: &Night, now: &Now, minute: u32) -> (String, String, bool) {
    let say = |long: &'static str, short: &'static str, look: bool| (tr(long).to_string(), tr(short).to_string(), look);
    if !now.available {
        return say("in.night_cannot", "in.night_cannot_s", false);
    }
    if !n.on {
        return say("in.night_off", "in.off", false);
    }
    if now.paused {
        return say("in.night_paused", "in.night_paused_s", false);
    }
    if n.always {
        return say("in.day_all", "in.night_all_s", false);
    }
    let next = || now.next.and_then(|t| glib::DateTime::from_unix_local(t).ok()).map(|d| (d.hour() * 60 + d.minute()) as u32);
    let (warm, at) = match hours(n) {
        Some(h) => (within(minute, h), Some(if within(minute, h) { h.1 } else { h.0 })),
        None => (!now.day, next()),
    };
    match at {
        Some(t) => {
            let (long, short) = if warm { ("in.night_until", "in.night_until_s") } else { ("in.night_from", "in.night_from_s") };
            (trf(long, &[&clock(t)]), trf(short, &[&clock(t)]), false)
        }
        None => say("in.night_on", "in.on", false),
    }
}

fn words(v: f64) -> String {
    tr(match (TURN - v) as u32 {
        0..=2999 => "ev.warm_4",
        3000..=3999 => "ev.warm_3",
        4000..=4999 => "ev.warm_2",
        5000..=5999 => "ev.warm_1",
        _ => "ev.warm_0",
    })
    .into()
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

/// (the city of the computer's own time zone)
fn home() -> (f64, f64) {
    let c = cities::here().or_else(|| cities::find("makkah"));
    c.map_or((21.42, 39.83), |c| (c.4, c.5))
}

// ------------------------------------------------------------------------------- the page

pub fn build(st: &Rc<Studio>, head: &Rc<Head>, _: Option<&str>) -> gtk::Widget {
    live::page(st, head, 4, || nightlight::now().map(|now| (Night::read(), now)), fill, |s| {
        s.say(tr("ev.night"), "");
        void(Void::NotHere, tr("ev.no_kwin"), tr("ev.no_night_d"), None)
    })
}

fn fill(st: &Rc<Studio>, paper: &Rc<Paper>, status: &Rc<Status>, (n, now): (Night, Now)) {
    let p: Rc<Live<Night>> = Live::new(st, n, || Some(Night::read()), nightlight::change);
    let first = p.has.borrow().clone();
    let can = now.available;
    let now = Rc::new(RefCell::new(now));

    let a = group(tr("in.when"), "");
    let ways = [
        (When::Off, tr("ev.off"), ""),
        (When::Sun, tr("ev.sun"), tr("ev.sun_d")),
        (When::Times, tr("ev.times"), ""),
        (When::Always, tr("ev.always"), ""),
    ];
    let h = home();
    one(&p, &a, tr("in.when"), &ways, Night::when, move |n, w| n.choose(w, h));
    let mut all: Vec<(At, String)> = cities::CITIES.iter().map(|c| (At::City(c.0), city_name(c))).collect();
    all.sort_by(|x, y| x.1.cmp(&y.1));
    if first.place == Place::Kde {
        all.insert(0, (At::Kde, tr("ev.city_kde").into()));
    }
    let own = first.place;
    let city = pick(
        &p,
        &a,
        tr("ev.city"),
        if first.place == Place::Kde { tr("ev.city_kde_d") } else { "" },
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
    // (both lines are always there and only one of them counts: nothing moves when one chooses)
    let times = Row::new(Sign::None, tr("in.hours"), "");
    let two = gtk::Box::new(gtk::Orientation::Horizontal, crate::theme::rem(0.5));
    let halves = || (0..48).map(|i| (i * 30, clock(i * 30))).collect::<Vec<_>>();
    let says = |end: &'static str| move |_: &u32, said: &str| live::pair(tr("in.hours"), &format!("{} {said}", tr(end)));
    let from = pick_alone(&p, "from", halves(), |m| clock(*m), says("ev.from"), |n: &Night| n.evening, |n, m| n.evening = m);
    let to = pick_alone(&p, "to", halves(), |m| clock(*m), says("ev.to"), |n: &Night| n.morning, |n, m| n.morning = m);
    list_is(&from, tr("ev.from"));
    list_is(&to, tr("ev.to"));
    two.append(&from);
    two.append(&label("–", &["k-what"]));
    two.append(&to);
    times.end_named(&two, None);
    a.add(&times);
    p.remember(move |n| {
        for (r, on) in [(&city, n.when() == When::Sun), (&times, n.when() == When::Times)] {
            r.set_sensitive(on);
        }
    });

    let b = group(tr("ev.warmth"), "");
    let warmth = nightlight::WARMTH;
    let bar = slide(
        &p,
        &b,
        tr("ev.warm"),
        Amount::new(f64::from(warmth.0), f64::from(warmth.1), 100.0).mark(TURN - f64::from(USUAL)),
        (tr("in.a_little"), tr("in.a_lot")),
        words,
        |n: &Night| TURN - f64::from(n.warmth),
        |n, v| n.warmth = (TURN - v) as u32,
    );
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let tell = label(tr("in.shows_it"), &["k-what"]);
    tell.set_hexpand(true);
    tell.set_valign(gtk::Align::Center);
    line.append(&tell);
    // (its place is kept: nothing moves when it comes)
    let usual = quiet_button(tr("in.usual"));
    let w = Rc::downgrade(&p);
    usual.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            p.say_of(tr("ev.warm"), live::pair(tr("ev.warm"), tr("in.as_usual")));
            p.change(|n| n.warmth = USUAL);
        }
    });
    line.append(&usual);
    b.add_free(&line);
    let scene = Scenery::new(today(&first), 10.0);
    let c2 = scene.canvas.downgrade();
    crate::theme::follow(&scene.canvas, move |w| {
        if let Some(c) = c2.upgrade() {
            c.set_height(if w == Width::Small { 10.6 } else { 10.0 });
        }
    });
    b.add_free(&scene.canvas);
    shown_on_the_screen(&bar, &scene);
    let cols = live::columns(paper);
    for g in [&a, &b] {
        // (a card that cannot do it: the switch would change nothing)
        g.root.set_sensitive(can);
        cols.append(&g.root);
    }
    paper.last(&links("", &[link_row(st, Sign::None, tr("in.bright_at"), "", To::Page("devices", Some("screens"))), live::kde_link(st, "kcm_nightlight")]));

    let (s2, now2, status) = (scene.clone(), now.clone(), status.clone());
    p.remember(move |n| {
        usual.set_opacity(f64::from(u8::from(n.warmth != USUAL)));
        usual.set_sensitive(n.warmth != USUAL);
        let none = n.when() != When::Times && sun(n.place).is_none();
        s2.no_sunset(none);
        s2.show(today(n));
        let mut sub = tr(if none && n.when() == When::Sun { "in.no_sunset" } else { "in.night_d" }).to_string();
        if n.theme_follows {
            sub = format!("{sub} {}", tr("ev.theme_follows"));
        }
        status.say(&state(n, &now2.borrow(), minute() as u32).0, &sub);
    });
    // KWin has its next time a moment after a change; it is also paused from its own panel
    let soon = Rc::new(Cell::new(false));
    let w = Rc::downgrade(&p);
    let again = move || {
        if soon.replace(true) {
            return;
        }
        let (w, now, soon) = (w.clone(), now.clone(), soon.clone());
        glib::spawn_future_local(async move {
            glib::timeout_future(Duration::from_millis(400)).await;
            soon.set(false);
            let new = crate::engine::bg(nightlight::now).await.unwrap_or_default();
            let other = |a: &Now, b: &Now| (a.available, a.on, a.paused, a.next, a.day) != (b.available, b.on, b.paused, b.next, b.day);
            if other(&now.replace(new.clone()), &new) {
                if let Some(p) = w.upgrade() {
                    p.sync();
                }
            }
        });
    };
    p.afterwards(again.clone());
    live::hear(st, "org.kde.KWin", Some("/org/kde/KWin/NightLight"), "org.freedesktop.DBus.Properties", "PropertiesChanged", again);
    p.sync();
    st.keep(scene);
    st.keep(p);
}

/// While the slider moves, the whole screen has the warmth, also by day and while it is off; a moment
/// after it stands still, and when the page goes, the screen is as it was.
fn shown_on_the_screen(bar: &crate::kit::SlideRow, scene: &Rc<Scenery>) {
    let show = Newest::new(Duration::from_millis(100), |k: Option<u32>| {
        match k {
            Some(k) => {
                nightlight::preview(k);
            }
            None => nightlight::stop_preview(),
        }
        Ok(())
    }, |_| {});
    let ends: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let (s, e) = (show.clone(), ends.clone());
    let w = Rc::downgrade(scene);
    bar.on_move(move |v| {
        let k = (TURN - v) as u32;
        if let Some(scene) = w.upgrade() {
            scene.tint(f64::from(k));
        }
        s.go(Some(k));
        let (s, e2) = (s.clone(), e.clone());
        if let Some(t) = e.replace(Some(glib::timeout_add_local_once(Duration::from_millis(2000), move || {
            e2.take();
            s.go(None);
        }))) {
            t.remove();
        }
    });
    bar.scale.connect_unmap(move |_| {
        if let Some(t) = ends.take() {
            t.remove();
            show.go(None);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn night(w: When) -> Night {
        let mut n = Night { on: false, always: false, by_times: false, place: Place::At(24.71, 46.68), evening: 1200, morning: 420, warmth: 4500, theme_follows: false };
        n.choose(w, (0.0, 0.0));
        n
    }

    #[test]
    fn a_place_in_the_list() {
        assert!(place_of(Place::At(24.71, 46.68)) == At::City("riyadh") && place_of(Place::At(0.0, 0.0)) == At::Else);
    }

    #[test]
    fn the_heading_says_until_when() {
        let now = Now { available: true, on: true, day: true, ..Now::default() };
        let at = |w, m| state(&night(w), &now, m).0;
        assert_eq!(at(When::Times, 720), trf("in.night_from", &[&clock(1200)]));
        assert_eq!(at(When::Times, 1300), trf("in.night_until", &[&clock(420)]));
        assert_eq!(at(When::Times, 60), trf("in.night_until", &[&clock(420)]), "after midnight");
        assert_eq!(at(When::Off, 60), tr("in.night_off"));
        assert_eq!(at(When::Always, 60), tr("in.day_all"));
        assert_eq!(state(&night(When::Times), &Now { paused: true, ..now.clone() }, 60).0, tr("in.night_paused"));
        assert_eq!(state(&night(When::Times), &Now { available: false, ..now }, 60).0, tr("in.night_cannot"));
    }

    #[test]
    fn the_scene_shows_the_hours_that_count() {
        assert_eq!(today(&night(When::Times)).warm, Warm::From(1200.0, 420.0));
        assert_eq!(today(&night(When::Always)).warm, Warm::AllDay);
        assert!(matches!(today(&night(When::Off)).warm, Warm::Would(a, b) if a > b));
    }
}
