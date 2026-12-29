//! "State in short" of sound, Bluetooth, what is connected, printers, the internet and the phone: a few words for a door on
//! Home and for the page's own heading, and whether it needs a look.
//!
//! Each `fn …(st) -> Option<(String, bool)>` answers at once with what was read last and never waits.
//! Is that older than [`OLD`], it is read anew in the background, and who [`follow`]s hears when it
//! became another. None: there is nothing to tell (no Bluetooth here, no printer, not read yet). Nothing
//! is started for it: a BlueZ or CUPS that does not run is not asked.
use crate::bluez::{self, Blue, Radio, State};
use crate::i18n::{tr, trf, trn};
use crate::pages::machine::percent;
use crate::pages::gear;
use crate::studio::Studio;
use andalus_core::audio::{self, Audio, Place};
use andalus_core::gear::{Battery, Charge, Device, Left, Level, Link};
use andalus_core::nightlight;
use andalus_core::printing::{self, Printer};
use gtk::{gio, glib, prelude::*};
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub type Short = Option<(String, bool)>;

const OLD: Duration = Duration::from_secs(5);
/// A battery at or below this asks to be charged.
const LOW: u8 = 15;

#[derive(Default, Clone)]
struct Last {
    said: Short,
    at: Option<Instant>,
    /// being read now
    busy: bool,
}

type Heard = (glib::WeakRef<gtk::Widget>, Rc<dyn Fn()>);

thread_local! {
    static LAST: RefCell<[Last; 9]> = RefCell::default();
    static HEARD: RefCell<Vec<Heard>> = const { RefCell::new(vec![]) };
}

/// Hear when one of the answers became another, while `w` lives.
pub fn follow(w: &impl IsA<gtk::Widget>, f: impl Fn() + 'static) {
    HEARD.with_borrow_mut(|l| l.push((w.as_ref().downgrade(), Rc::new(f))));
}

fn last<F: Future<Output = Short> + 'static>(st: &Rc<Studio>, i: usize, read: impl FnOnce() -> F) -> Short {
    let (said, due) = LAST.with_borrow_mut(|l| {
        let x = &mut l[i];
        let due = !x.busy && x.at.is_none_or(|t| t.elapsed() > OLD);
        x.busy |= due;
        (x.said.clone(), due)
    });
    if due {
        let read = read();
        st.spawn(async move {
            let new = read.await;
            let other = LAST.with_borrow_mut(|l| {
                let was = std::mem::replace(&mut l[i], Last { said: new.clone(), at: Some(Instant::now()), busy: false });
                was.said != new
            });
            if other {
                HEARD.with_borrow_mut(|l| l.retain(|(w, _)| w.upgrade().is_some()));
                let l: Vec<_> = HEARD.with_borrow(|l| l.iter().map(|h| h.1.clone()).collect());
                l.iter().for_each(|f| f());
            }
        });
    }
    said
}

pub fn sound(st: &Rc<Studio>) -> Short {
    last(st, 0, || async { say_sound(crate::engine::bg(audio::read).await.ok().as_ref()) })
}

pub fn bluetooth(st: &Rc<Studio>) -> Short {
    last(st, 1, || async {
        let bus = gio::bus_get_future(gio::BusType::System).await.ok()?;
        say_bluetooth(&Blue::once(&bus).await)
    })
}

/// What is connected now, by whatever way.
pub fn mine(st: &Rc<Studio>) -> Short {
    last(st, 2, || async { say_mine(&gear::read().await?) })
}

pub fn printers(st: &Rc<Studio>) -> Short {
    last(st, 3, || async { say_printers(&crate::engine::bg(printing::read).await?) })
}

/// "Warm until 06:12"; asked of KWin, which is there anyway.
pub fn night(st: &Rc<Studio>) -> Short {
    last(st, 6, || async {
        crate::engine::bg(|| {
            let n = nightlight::Night::read();
            let now = nightlight::now()?;
            let (_, short, look) = crate::pages::night::state(&n, &now, crate::pages::night_day::minute() as u32);
            Some((short, look))
        })
        .await
    })
}

/// "144 Hz", "60 Hz, could do 144 Hz", "2 screens".
#[allow(dead_code)] // (for the door "screens" at Home, pages/hand.rs, which shows only its name so far)
pub fn screens(st: &Rc<Studio>) -> Short {
    last(st, 7, || async {
        let l = crate::engine::bg(|| andalus_core::screens::read().ok()).await.filter(|l| !l.screens.is_empty())?;
        let (_, _, short, look) = crate::pages::screens::state(&l);
        Some((short, look))
    })
}

/// "3 programs": what of the person's own starts with the PC.
pub fn startup(st: &Rc<Studio>) -> Short {
    last(st, 8, || async {
        let n = crate::engine::bg(|| andalus_core::startup::starting(crate::i18n::lang()).ok()).await?;
        Some((if n == 0 { tr("h7.no_start").into() } else { trn("h7.start", n, &[]) }, false))
    })
}

/// The internet: over what, or what is wrong with it.
pub fn net(st: &Rc<Studio>) -> Short {
    last(st, 4, crate::pages::net::short)
}

/// The phone that is connected, with its battery.
pub fn phone(st: &Rc<Studio>) -> Short {
    last(st, 5, crate::pages::phone::short)
}

/// A name from outside inside our words: it keeps its own direction and turns nothing around it.
pub fn own(name: &str) -> String {
    if crate::i18n::is_arabic() { format!("\u{2068}{name}\u{2069}") } else { name.to_string() }
}

/// What a sound device is called on our pages.
pub fn sound_name(d: &audio::Device) -> String {
    if !d.name.is_empty() { own(&d.name) } else { place(d.place).to_string() }
}

pub fn place(p: Place) -> &'static str {
    tr(match p {
        Place::Screen => "so.p_screen",
        Place::Usb | Place::Bluetooth | Place::Other => "so.p_other",
        Place::Speakers => "so.p_speakers",
        Place::Headphones => "so.p_headphones",
        Place::Line => "so.p_line",
        Place::Digital => "so.p_digital",
        Place::Mic => "so.p_mic",
        Place::MicFront => "so.p_mic_front",
        Place::MicBack => "so.p_mic_back",
        Place::LineIn => "so.p_line_in",
    })
}

fn say_sound(a: Option<&Audio>) -> Short {
    let Some(d) = a?.out() else { return Some((tr("gl7.no_sound").into(), true)) };
    let how = if d.muted { tr("so.muted").to_string() } else { percent(d.volume.level() * 100.0) };
    Some((trf("gl7.sound", &[&sound_name(d), &how]), !d.there))
}

fn say_bluetooth(s: &State) -> Short {
    let State::Here { radio, devices, .. } = s else { return None };
    if *radio != Radio::On {
        return Some((tr("gl7.off").into(), false));
    }
    let on: Vec<&bluez::Device> = devices.iter().filter(|d| d.connected).collect();
    Some((
        match on[..] {
            [] => tr("gl7.unconnected").into(),
            [d] if !d.name.is_empty() => own(&d.name),
            _ => trn("gl7.connected", on.len(), &[]),
        },
        false,
    ))
}

fn say_mine(v: &[Device]) -> Short {
    if let Some(d) = emptiest(v) {
        return Some((trf("gl7.sound", &[&gear::name(d), &d.battery.map(gear::battery_line).unwrap_or_default()]), true));
    }
    let n = v.iter().filter(|d| d.link != Link::Inside).count();
    (n > 0).then(|| (trn("gl7.connected", n, &[]), false))
}

/// How full its battery is, when it asks to be charged and is not at it.
pub fn needs_charge(d: &Device) -> Option<u8> {
    match d.battery? {
        Battery::Has { charge: Charge::Charging | Charge::Full, .. } => None,
        Battery::Has { left: Left::Percent(p), .. } => (p <= LOW).then_some(p),
        Battery::Has { left: Left::Level(Level::Critical), .. } => Some(5),
        Battery::Has { left: Left::Level(Level::Low), .. } => Some(LOW),
        _ => None,
    }
}

/// Of those that need charging the emptiest.
pub fn emptiest(v: &[Device]) -> Option<&Device> {
    v.iter().filter(|d| d.link != Link::Inside).filter_map(|d| Some((needs_charge(d)?, d))).min_by_key(|x| x.0).map(|x| x.1)
}

fn say_printers(v: &[Printer]) -> Short {
    if let Some(p) = v.iter().find(|p| p.stopped && (p.usual || p.jobs > 0)) {
        return Some((trf("gl7.stopped", &[&own(&p.name)]), true));
    }
    let jobs = v.iter().map(|p| p.jobs).sum::<usize>();
    if jobs > 0 {
        return Some((trn("gl7.waiting", jobs, &[]), false));
    }
    v.iter().find(|p| p.usual).or(v.first()).map(|p| (own(&p.name), false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doors_say_how_things_are() {
        let said = |s: Short| s.unwrap();
        assert_eq!(say_sound(None), None);
        assert_eq!(said(say_sound(Some(&Audio::default()))), ("No speakers found".into(), true));
        assert_eq!(say_bluetooth(&State::NoAdapter), None);
        let dev = |name: &str, connected| bluez::Device { path: name.into(), name: name.into(), kind: bluez::Kind::Other, paired: true, connected, battery: None };
        let here = |radio, devices| State::Here { radio, looking: false, devices };
        assert_eq!(said(say_bluetooth(&here(Radio::Blocked, vec![]))).0, "Off");
        assert_eq!(said(say_bluetooth(&here(Radio::On, vec![dev("a", false)]))).0, "Nothing connected");
        assert_eq!(said(say_bluetooth(&here(Radio::On, vec![dev("a", true), dev("b", false)]))).0, "a");
        assert_eq!(said(say_bluetooth(&here(Radio::On, vec![dev("a", true), dev("b", true)]))).0, "2 connected");
        let mouse = |p, charge, link| {
            let mut d = Device::default();
            (d.name, d.link, d.battery) = ("Mouse X".into(), link, Some(Battery::Has { left: Left::Percent(p), charge }));
            d
        };
        let (low, look) = said(say_mine(&[mouse(60, Charge::Discharging, Link::Receiver), mouse(12, Charge::Discharging, Link::Receiver)]));
        assert_eq!((crate::widgets::plain(&low).replace('\u{a0}', " "), look), ("Mouse X, 12 %".into(), true));
        assert_eq!(said(say_mine(&[mouse(12, Charge::Charging, Link::Receiver)])), ("1 connected".into(), false));
        assert_eq!(say_mine(&[mouse(80, Charge::Full, Link::Inside)]), None);
        let p = |name: &str, stopped, jobs, usual| Printer { id: name.into(), name: name.into(), stopped, usual, jobs };
        assert_eq!(said(say_printers(&[p("A", false, 0, false), p("B", false, 0, true)])).0, "B");
        assert_eq!(said(say_printers(&[p("A", false, 2, true)])).0, "2 print jobs wait");
        assert_eq!(said(say_printers(&[p("A", true, 1, false)])), ("A has stopped".into(), true));
        assert_eq!(say_printers(&[]), None);
    }
}
