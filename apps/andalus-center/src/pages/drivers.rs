//! Drivers: whether every device has one. Only what lacks one has a row with something to do; the
//! drivers' own names and versions stand behind a fold. Nothing here changes how a graphics card runs.
use super::tweaks;
use crate::engine::{self, TState};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::kit::{self, *};
use crate::studio::Studio;
use crate::widgets::ltr;
use adw::prelude::*;
use andalus_core::drivers::{Device, Kind, Line, Report, State};
use std::rc::Rc;
use std::time::Duration;

/// What asks CachyOS for the drivers that fit.
const TWEAK: &str = "drivers";
/// Something that was just plugged in has its driver a moment later.
const AGAIN: Duration = Duration::from_secs(3);

fn kind_name(k: Kind) -> &'static str {
    tr(match k {
        Kind::Graphics => "part.gpu",
        Kind::Wifi => "dr.wifi",
        Kind::Cable => "dr.cable",
        Kind::Sound => "dr.sound",
        Kind::Bluetooth => "dr.bluetooth",
        Kind::Camera => "dr.camera",
    })
}

fn sign(k: Kind) -> Sign {
    Sign::Glyph(match k {
        Kind::Graphics => "gpu",
        Kind::Wifi => "net",
        Kind::Cable => "globe",
        Kind::Sound => "sound",
        Kind::Bluetooth | Kind::Camera => "dev",
    })
}

/// "Realtek RTL8922AE", or the numbers the shops and forums know it by.
fn name(d: &Device) -> String {
    ltr(if d.name.is_empty() { &d.id } else { &d.name })
}

/// With two that draw: which one is for what. Else the name alone.
fn role(d: &Device, two: bool) -> String {
    match d.separate.filter(|_| two) {
        Some(own) => trf(if own { "dr.for_games" } else { "dr.saves" }, &[&name(d)]),
        None => name(d),
    }
}

/// A card of its own beside the graphics in the processor.
fn two_cards(r: &Report) -> bool {
    [true, false].iter().all(|own| r.devices.iter().any(|d| d.kind == Kind::Graphics && d.separate == Some(*own)))
}

fn waits_for_restart(r: &Report) -> bool {
    r.restart || r.nvidia.as_ref().is_some_and(|n| n.restart)
}

/// The heading, the line under it, and its sign.
fn verdict(r: &Report) -> (String, String, Option<Level>) {
    if waits_for_restart(r) {
        return (tr("dr.restart").into(), tr("dr.restart_d").into(), Some(Level::Warn));
    }
    let bad: Vec<&Device> = r.missing().collect();
    match bad[..] {
        [] if r.devices.is_empty() => (tr("dr.none").into(), tr("dr.none_d").into(), None),
        [] => (tr("dr.fine").into(), tr("dr.fine_d").into(), Some(Level::Ok)),
        [d] => {
            // («للشبكة»: the article melts into the word before it)
            let n = kind_name(d.kind);
            let for_it = n.strip_prefix("ال").filter(|_| is_arabic()).map_or_else(|| format!("لـ{n}"), |r| format!("لل{r}"));
            let n = if is_arabic() && d.state == State::NoDriver { &for_it } else { n };
            (trf(if d.state == State::NoDriver { "dr.no_driver" } else { "dr.not_started" }, &[&n]), tr("dr.rest_d").into(), Some(Level::Warn))
        }
        _ => (trn("dr.many", bad.len(), &[]), tr("dr.rest_d").into(), Some(Level::Warn)),
    }
}

/// The button that has CachyOS install what fits: it goes to the review, where one sees it first.
fn install(st: &Rc<Studio>, main: bool) -> gtk::Button {
    let b = if main { main_button(tr("dr.install")) } else { small_button(tr("dr.install")) };
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            tweaks::review(&st, vec![TWEAK.into()], tr("dr.install_t"));
        }
    });
    b
}

/// What there is to do, each a row: a device that lacks something, or a driver CachyOS offers.
fn to_do(st: &Rc<Studio>, r: &Report, offered: bool) -> Option<gtk::Box> {
    let g = group("", "");
    let mut any = false;
    let mut main = true;
    let nouveau = r.devices.iter().any(|d| d.kind == Kind::Graphics && d.driver.as_deref() == Some("nouveau"));
    for d in r.missing() {
        let what = match (d.state, offered) {
            (State::NoDriver, true) => tr("dr.can_d"),
            (State::NoDriver, _) => tr("dr.unknown_d"),
            _ => tr("dr.not_started_d"),
        };
        let row = Row::new(sign(d.kind), &format!("{}: {}", kind_name(d.kind), name(d)), what);
        if offered && d.state == State::NoDriver {
            row.end_named(&install(st, std::mem::take(&mut main)), None);
        } else {
            row.end_named(&copy_button(&name(d), &format!("{} ({})", d.name, d.id)), None);
        }
        g.add(&row);
        any = true;
    }
    if !any && offered {
        let (a, b) = if nouveau { ("dr.nvidia_own", "dr.nvidia_own_d") } else { ("dr.set", "dr.set_d") };
        let row = Row::new(sign(Kind::Graphics), tr(a), tr(b));
        row.end_named(&install(st, false), None);
        g.add(&row);
        any = true;
    }
    any.then_some(g.root)
}

/// One row for each kind: "Sound: Realtek …, HyperX Cloud III".
fn devices(r: &Report) -> Group {
    let g = group(tr("dr.devices"), "");
    let two = two_cards(r);
    for k in Kind::ALL {
        let of = |s: State| r.devices.iter().filter(move |d| d.kind == k && d.state == s);
        for s in [State::Works, State::SwitchedOff, State::KeptBack] {
            let names: Vec<String> = of(s).map(|d| role(d, two)).collect();
            if names.is_empty() {
                continue;
            }
            let row = Row::new(sign(k), kind_name(k), &names.join(if is_arabic() { "، " } else { ", " }));
            row.state(
                tr(match s {
                    State::SwitchedOff => "dr.off",
                    State::KeptBack => "dr.kept",
                    _ => "dr.works",
                }),
                if s == State::Works { Level::Ok } else { Level::Info },
            );
            g.add(&row);
        }
    }
    if let Some(n) = &r.nvidia {
        let line = tr(match n.line {
            Line::Newest => "dr.line_new",
            Line::Older => "dr.line_older",
            Line::Last => "dr.line_last",
        });
        g.add(&Row::new(Sign::Glyph("info"), &trf("dr.nvidia", &[&ltr(&n.version)]), line));
    }
    g
}

/// Names and versions, for a forum or a friend who helps.
fn versions(r: &Report, missing: Option<&str>) -> Group {
    let g = group("", "");
    let f = g.fold(tr("dr.versions"), tr("dr.versions_d"));
    for (n, v) in &r.versions {
        let says = match *n {
            "Mesa" => tr("dr.mesa").to_string(),
            "Firmware" => tr("dr.firmware").to_string(),
            n => ltr(n),
        };
        f.add(&fact_row(&says, &ltr(v)).row);
    }
    // (only told: it belongs to the start of the system, which is not touched from here)
    if let Some(p) = missing {
        f.add(&fact_row(tr("dr.ucode"), &trf("dr.ucode_no", &[&ltr(p)])).row);
    }
    for d in &r.devices {
        if let Some(m) = &d.driver {
            f.add(&fact_row(&name(d), &ltr(m)).row);
        }
    }
    g
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let head = status(st);
    head.say(tr("dr.looking"), " ");
    let page = Rc::new(kit::page(st, &head));
    let sc = page.widget();
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.wide(&holder);
    let p = page.clone();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let state = ctx.state(TWEAK);
        // (pictures: ANDALUS_CENTER_DRIVERS=offer)
        let offered = matches!(state, TState::Needed(_)) || std::env::var("ANDALUS_CENTER_DRIVERS").is_ok_and(|v| v == "offer");
        // (pictures: ANDALUS_CENTER_DRIVERS=ucode)
        let fake = std::env::var("ANDALUS_CENTER_DRIVERS").is_ok_and(|v| v == "ucode");
        let missing = ctx.hw.microcode.as_ref().filter(|m| fake || !m.1).map(|m| m.0.clone());
        let wait = loading(5);
        holder.append(&wait);
        let (w, h) = (Rc::downgrade(st), holder.downgrade());
        st.spawn(async move {
            let r = engine::bg(|| {
                let r = Report::read();
                if r.restart || r.missing().next().is_none() {
                    return r;
                }
                std::thread::sleep(AGAIN);
                Report::read()
            })
            .await;
            let (Some(st), Some(holder)) = (w.upgrade(), h.upgrade()) else { return };
            holder.set_visible(false);
            let (title, sub, level) = verdict(&r);
            head.say(&title, &sub);
            head.level(level);
            if waits_for_restart(&r) {
                let b = main_button(tr("dr.restart_do"));
                let w = Rc::downgrade(&st);
                b.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        crate::restart::ask(&st);
                    }
                });
                head.end(&b);
            } else if let Some(b) = to_do(&st, &r, offered) {
                p.wide(&b);
            }
            if !r.devices.is_empty() {
                p.put(&devices(&r).root);
            }
            p.put(&versions(&r, missing.as_deref()).root);
            p.last(&links(
                "",
                &[
                    link_row(&st, Sign::None, tr("dr.check"), "", To::Page("troubleshoot", Some("gpu"))),
                    link_row(&st, Sign::None, tr("dr.printers"), tr("dr.printers_d"), To::Page(crate::order::THING, Some("printers"))),
                ],
            ));
        });
    });
    sc.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(kind: Kind, state: State) -> Device {
        Device { kind, name: "Sample X1".into(), id: "1:2".into(), driver: None, state, separate: None }
    }

    #[test]
    fn one_sentence_says_it() {
        let says = |v: Vec<Device>| verdict(&Report { devices: v, ..Report::default() }).0;
        assert_eq!(says(vec![dev(Kind::Wifi, State::Works), dev(Kind::Sound, State::SwitchedOff)]), "Every device has its driver");
        assert_eq!(says(vec![dev(Kind::Wifi, State::NoDriver)]), "Wi-Fi has no driver");
        assert_eq!(says(vec![dev(Kind::Camera, State::NotStarted)]), "Camera does not start");
        assert_eq!(says(vec![dev(Kind::Wifi, State::NoDriver), dev(Kind::Camera, State::NotStarted)]), "2 devices do not work");
        assert_eq!(verdict(&Report { restart: true, devices: vec![dev(Kind::Wifi, State::NoDriver)], ..Report::default() }).0, "Restart to finish the update");
    }

    #[test]
    fn only_two_cards_are_told_apart() {
        let card = |own| Device { separate: Some(own), ..dev(Kind::Graphics, State::Works) };
        let one = Report { devices: vec![card(true)], ..Default::default() };
        let both = Report { devices: vec![card(true), card(false)], ..Default::default() };
        assert!(!two_cards(&one) && two_cards(&both));
        assert_eq!(role(&card(true), false), "Sample X1");
        assert_eq!([role(&card(true), true), role(&card(false), true)], ["Sample X1 (for games)", "Sample X1 (saves power)"]);
    }
}
