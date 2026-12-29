//! What the computer does when nobody uses it, and what its power button and lid do, with a drawing
//! of what happens one after the other.
use super::home::{heading, room};
use super::keyboard::{rooms, says};
use super::live::{self, board, flip, kde_link, pick, Live};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::pic::{Pic, Scene};
use crate::shelf::Head;
use crate::studio::Studio;
use crate::widgets::label;
use adw::prelude::*;
use andalus_core::idle::{self, act, On, Power, Rest};
use std::cell::RefCell;
use std::rc::Rc;

/// Where the search leads: the place, its name, further words.
pub const PLACES: &[(&str, &str, &str)] = &[
    ("rest-sleep", "ev.sleep_tab", "power options sleep suspend hibernate screen off dim timeout never energy طاقة سكون نوم إطفاء الشاشة تعتيم مهلة"),
    ("rest-lid", "ev.lid", "lid close laptop clamshell غطاء إغلاق لابتوب"),
    ("rest-button", "ev.button", "power button shut down زر الطاقة إيقاف التشغيل"),
];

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

fn sleep(st: &Rc<Studio>, body: &gtk::Box, pic: &Pic, draw: &Rc<RefCell<Power>>, now: Power) -> Rc<dyn std::any::Any> {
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
        draw.replace(w.clone());
        if let Some(p) = pic.upgrade() {
            p.queue_draw();
        }
    });
    p.sync();
    p
}

// ------------------------------------------------------------------------------- the page

pub fn build(st: &Rc<Studio>, _: &Rc<Head>, _: Option<&str>) -> gtk::Widget {
    live::when_read(st, Power::read, put, || {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.append(&says(tr("ev.no_kwin"), tr("ev.no_power_d")));
        b
    })
}

fn put(st: &Rc<Studio>, holder: &gtk::Box, now: Power) {
    let draw = Rc::new(RefCell::new(now.clone()));
    let d2 = draw.clone();
    let pic = board(Box::new(move |sn, of, w, h| paint_sleep(&Scene::on(sn, of), &d2.borrow(), w, h)), 160.0);
    pic.update_property(&[gtk::accessible::Property::Label(tr("ev.pic_sleep"))]);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_vexpand(true);
    let part = sleep(st, &body, &pic, &draw, now);
    holder.append(&live::pictured(&pic, &body));
    st.keep(Rc::new(part));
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
}
