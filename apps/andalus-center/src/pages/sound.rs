//! Sound: how loud it is and where it comes from, first and largest; the programs that play; the
//! microphone; and behind "More" what is rarely needed. Everything works at once and is a control of
//! the moment: no history, no Undo. How it is read and set: andalus_core::audio.
//!
//! The microphone is opened by its test alone, and only while that runs.
use super::bare::{bare, beside, narrow, two};
use crate::audio::{self, Ear};
use crate::dial::{Dial, Said};
use crate::glance;
use crate::i18n::{tr, trf};
use crate::kit::*;
use crate::pages::machine::percent;
use crate::pages::ttests::{self, Mic, Run};
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::label;
use adw::prelude::*;
use andalus_core::audio::{Audio, Fault, Program, Set};
use andalus_core::ttest::{self as tt, Side};
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// o: how loud and where, p: the programs, m: the microphone and the rest.
fn plan(w: Width) -> &'static crate::court::Plan {
    use crate::court::{Plan, Track};
    use Track::{Auto, Fr, Rem};
    const ONE: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["o"], &["p"], &["m"]] };
    const TWO: Plan = Plan { cols: &[Fr(1.0), Rem(25.0)], rows: &[Auto, Fr(1.0)], map: &[&["o", "m"], &["p", "m"]] };
    // (a slider of a metre is no better one)
    const WIDE: Plan = Plan { cols: &[Rem(52.0), Rem(30.0), Fr(1.0)], rows: &[Auto, Fr(1.0)], map: &[&["o", "m", "."], &["p", "m", "."]] };
    match w {
        Width::Small => &ONE,
        Width::Normal => &TWO,
        Width::Wide | Width::Widest => &WIDE,
    }
}

pub fn load_css() {
    crate::theme::sheet(include_str!("../sound7.css"), 16);
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let s = status(st);
    let p = Rc::new(page(st, &s));
    let ear = audio::ear(st);
    p.last(&links("", &[
        link_row(st, Sign::None, tr("so.effects"), tr("so.effects_d"), To::Page("center-apps", Some("easyeffects"))),
        link_row(st, Sign::None, tr("so.kde"), tr("so.kde_d"), To::Kde("kcm_pulseaudio")),
    ]));
    let hold = gtk::Box::new(gtk::Orientation::Vertical, 0);
    p.wide(&hold);
    // what stands there: all of it, or why it does not
    let shows = Cell::new("");
    let (w, h) = (Rc::downgrade(st), hold.downgrade());
    let (s2, e) = (Rc::downgrade(&s), Rc::downgrade(&ear));
    ear.follow(&hold, move |a| {
        let (Some(st), Some(hold), Some(s), Some(ear)) = (w.upgrade(), h.upgrade(), s2.upgrade(), e.upgrade()) else { return };
        say(&s, a);
        let what = match a {
            Ok(a) if a.out().is_some() || a.mic().is_some() => "all",
            Ok(_) => "none",
            Err(Fault::Silent) => "down",
            Err(Fault::Missing) => "missing",
        };
        if shows.replace(what) == what {
            return;
        }
        crate::widgets::clear(&hold);
        hold.append(&match what {
            "all" => all(&st, &ear),
            "none" => {
                let w = Rc::downgrade(&st);
                let b = bare("headset", tr("so.none_t"), tr("so.none_d"), tr("so.none_go"));
                b.on_press(move || {
                    if let Some((st, (_, p))) = w.upgrade().zip(crate::order::by_id("bluetooth")) {
                        st.go_part(p);
                    }
                });
                let help = beside(tr("so.h_where"), &[Row::new(Sign::Glyph("speaker"), tr("so.h_socket"), tr("so.h_socket_d")), Row::new(Sign::Glyph("both"), tr("so.h_screen"), tr("so.h_screen_d")), by_steps(&st)]);
                help.append(&audio::switched_off(&st));
                two(&b.root, &help).upcast()
            }
            "down" => down(&st),
            _ => {
                let w = Rc::downgrade(&st);
                let b = bare("warn", tr("so.missing_t"), tr("so.missing_d"), tr("so.missing_go"));
                b.on_press(move || {
                    if let Some(st) = w.upgrade() {
                        crate::kdepages::open(&st, "kcm_pulseaudio");
                    }
                });
                narrow(&b.root).upcast()
            }
        });
    });
    arrive(st, &p);
    st.keep(p.clone());
    p.widget()
}

/// The heading: how it is.
fn say(s: &Status, a: &Result<Audio, Fault>) {
    let (title, bad) = match a {
        Err(Fault::Silent) => (tr("so.down").to_string(), true),
        Err(Fault::Missing) => (tr("so.missing").to_string(), true),
        Ok(a) => match a.out() {
            None => (tr("so.none").into(), true),
            Some(d) if d.muted => (tr("so.is_muted").into(), false),
            Some(d) => (trf("so.from", &[&glance::sound_name(d)]), false),
        },
    };
    let sub = a.as_ref().ok().map(|a| {
        if let Some((_, d)) = a.headset().filter(|h| h.in_call).zip(a.out()) {
            return trf("so.sub_call", &[&glance::sound_name(d)]);
        }
        match a.mic() {
            None => tr("so.sub_no_mic").into(),
            Some(m) if m.name.is_empty() => tr(if m.muted { "so.sub_mic_muted" } else { "so.sub_mic_on" }).into(),
            Some(m) => trf(if m.muted { "so.sub_mic_off" } else { "so.sub_mic" }, &[&glance::sound_name(m)]),
        }
    });
    s.say(&title, &sub.unwrap_or_default());
    s.level(bad.then_some(Level::Warn));
}

/// The sound service does not answer: the way out first, and what helps when that does not.
fn down(st: &Rc<Studio>) -> gtk::Widget {
    let b = bare("sound-off", tr("so.down_t"), tr("so.down_d"), tr("so.restart"));
    let w = Rc::downgrade(st);
    b.run(tr("so.restarting"), tr("so.restart_again"), move || {
        let w = w.clone();
        async move {
            let Some(st) = w.upgrade() else { return Err(String::new()) };
            if audio::restart(&st).await {
                // (the page shows the sound itself by now)
                st.toast(tr("so.restarted"));
                Ok(tr("so.restarted").into())
            } else {
                Err(tr("so.restart_bad").into())
            }
        }
    });
    let pc = do_row(Sign::Glyph("undo"), tr("so.h_pc"), tr("so.h_pc_d"), tr("so.h_pc_go"));
    let w = Rc::downgrade(st);
    pc.on_press(move || {
        if let Some(st) = w.upgrade() {
            crate::restart::ask(&st);
        }
    });
    two(&b.root, &beside(tr("so.not_yet"), &[pc.row, by_steps(st)])).upcast()
}

/// To Help's visit for "No sound".
fn by_steps(st: &Rc<Studio>) -> Row {
    let r = do_row(Sign::Glyph("tool"), tr("so.h_steps"), tr("so.h_steps_d"), tr("so.h_steps_go"));
    let w = Rc::downgrade(st);
    r.on_press(move || {
        if let Some(st) = w.upgrade() {
            st.go_at("troubleshoot", Some("no-sound".into()));
        }
    });
    r.row
}

fn all(st: &Rc<Studio>, ear: &Rc<Ear>) -> gtk::Widget {
    let a = crate::court::Areas::new(1.2, plan);
    a.add_css_class("so-court");
    a.put("o", &loud(st, ear));
    a.put("p", &programs(ear));
    let m = gtk::Box::new(gtk::Orientation::Vertical, 0);
    m.add_css_class("so-side");
    m.append(&microphone(st, ear));
    m.append(&more(st, ear));
    a.put("m", &m);
    a.upcast()
}

// ------------------------------------------------------------------------------------- how loud, and where

fn loud(st: &Rc<Studio>, ear: &Rc<Ear>) -> gtk::Box {
    let g = group("", "");
    let e = Rc::downgrade(ear);
    let dial = Dial::new(move |s| {
        let Some((ear, d)) = e.upgrade().and_then(|e| e.audio()?.out().cloned().map(|d| (e, d))) else { return };
        match s {
            Said::Loud(v) => ear.loud(false, &d.id, v),
            Said::Mute(on) => ear.set(Set::Mute { mic: false, id: d.id, on }),
        }
    });
    let free = gtk::Box::new(gtk::Orientation::Vertical, 0);
    free.add_css_class("so-dial");
    free.append(&dial.widget);
    g.add(&free);
    let d = Rc::downgrade(&dial);
    ear.follow(&dial.widget, move |a| {
        if let (Some(d), Some(o)) = (d.upgrade(), a.as_ref().ok().and_then(|a| a.out())) {
            d.show(&glance::sound_name(o), o.volume.level(), o.muted);
        }
    });
    // (the widget is not the instrument: that lives as long as the page)
    free.connect_destroy(move |_| {
        let _held = &dial;
    });
    g.add(&audio::outputs_room(st));
    g.add(&sides(ear));
    g.root
}

/// "Try it": something is heard on one side, on the output in use.
fn sides(ear: &Rc<Ear>) -> Row {
    let row = Row::new(Sign::None, tr("so.try"), tr("so.try_d"));
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("k-ends-row");
    // left is left, in Arabic too
    b.set_direction(gtk::TextDirection::Ltr);
    let runs: Rc<RefCell<Option<Run>>> = Rc::default();
    for (side, key) in [(Side::Left, "tt.left"), (Side::Both, "tt.both"), (Side::Right, "tt.right")] {
        let x = small_button(tr(key));
        x.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("so.try"), tr(key)))]);
        let (e, row, all, runs) = (Rc::downgrade(ear), row.downgrade(), b.downgrade(), runs.clone());
        x.connect_clicked(move |x| {
            let to = e.upgrade().and_then(|e| e.audio()).map(|a| a.output);
            let run = Run::default();
            // (the last one is cut off)
            if let Some(old) = runs.replace(Some(run.clone())) {
                old.stop();
            }
            for c in std::iter::successors(all.upgrade().and_then(|b| b.first_child()), |c| c.next_sibling()) {
                c.remove_css_class("so-on");
            }
            x.add_css_class("so-on");
            let (x, row) = (x.downgrade(), row.clone());
            let r2 = run.clone();
            glib::spawn_future_local(async move {
                let ok = crate::engine::bg(move || {
                    if ttests::fake() {
                        return run.nap(900);
                    }
                    tt::speaker_sample(side).ok().and_then(|f| tt::play_cmd(&f, to.as_deref())).is_some_and(|c| run.spawn(c, false).is_ok() && run.wait())
                })
                .await;
                if r2.stopped() {
                    return;
                }
                if let (Some(x), Some(row)) = (x.upgrade(), row.upgrade()) {
                    x.remove_css_class("so-on");
                    row.what_is(tr(if ok { "so.try_d" } else { "so.try_bad" }), if ok { Level::Info } else { Level::Fail });
                }
            });
        });
        b.append(&x);
    }
    b.connect_destroy(move |_| {
        if let Some(r) = runs.take() {
            r.stop();
        }
    });
    row.end_named(&b, None);
    row
}

// ------------------------------------------------------------------------------------- the programs

/// One program: its picture and name, where it is heard, and how loud.
struct Playing {
    key: String,
    row: Row,
    slide: SlideRow,
    place: RefCell<Option<Choice>>,
    /// the outputs the list was made of
    places: RefCell<Vec<(String, String)>>,
    now: Rc<RefCell<Program>>,
}

/// Its own icon, where its desktop file is known and the icon is there.
fn program_sign(p: &Program) -> Sign {
    let there = |i: &str| i.starts_with('/') && std::path::Path::new(i).is_file() || gtk::gdk::Display::default().is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(i));
    if let Some(id) = p.steam {
        let icon = format!("steam_icon_{id}");
        return if there(&icon) { Sign::Icon(icon) } else { Sign::Glyph("game") };
    }
    let app = p.desktop.as_ref().and_then(|d| gio::DesktopAppInfo::new(&if d.ends_with(".desktop") { d.clone() } else { format!("{d}.desktop") }));
    match app.and_then(|a| a.icon()).and_then(|i| i.to_string()) {
        Some(i) if there(&i) => Sign::Icon(i.into()),
        _ => Sign::Glyph("window"),
    }
}

impl Playing {
    fn new(ear: &Rc<Ear>, p: &Program) -> Playing {
        let name = if p.name.is_empty() { tr("so.program").to_string() } else { glance::own(&p.name) };
        let row = Row::new(program_sign(p), &name, "");
        row.add_css_class("so-program");
        let slide = slide_line(Sign::Glyph("sound"), &trf("so.volume_of", &[&name]), Amount::new(0.0, 100.0, 1.0), p.level * 100.0, percent);
        let now = Rc::new(RefCell::new(p.clone()));
        let (e, n) = (Rc::downgrade(ear), now.clone());
        slide.row.sign_button(&format!("{}: {name}", tr("so.mute")), move || {
            if let Some(e) = e.upgrade() {
                let p = n.borrow().clone();
                e.set(Set::ProgramMute(p.clone(), !p.muted));
            }
        });
        let (e, n) = (Rc::downgrade(ear), now.clone());
        slide.on_move(move |v| {
            if let Some(e) = e.upgrade() {
                e.set(Set::ProgramLoud(n.borrow().clone(), v / 100.0));
            }
        });
        // (while it is moved, what comes back is left aside)
        slide.on_rest(|_| {});
        row.under(&slide.row);
        Playing { key: p.key.clone(), row, slide, place: RefCell::default(), places: RefCell::default(), now }
    }

    fn show(&self, ear: &Rc<Ear>, p: &Program, a: &Audio) {
        self.now.replace(p.clone());
        self.row.set_what(if p.paused { tr("so.paused") } else { "" });
        self.slide.set(p.level.min(1.0) * 100.0);
        self.slide.mute(p.muted, tr("so.muted"));
        self.slide.row.set_glyph(if p.muted { "sound-off" } else { "sound" });
        self.slide.row.set_sensitive(true);
        // where it is heard: only with another output to choose
        let mut to: Vec<(String, String)> = vec![("".into(), tr("so.same").into())];
        to.extend(andalus_core::audio::elsewhere(a).iter().map(|d| (d.id.clone(), glance::sound_name(d))));
        let kept = p.kept.clone().filter(|k| *k != a.output).unwrap_or_default();
        if *self.places.borrow() != to {
            self.places.replace(to.clone());
            self.place.take();
            self.row.set_end_there(false);
            if to.len() > 1 {
                let c = list(to, &kept);
                list_is(c.control(), &trf("so.where", &[&self.row.name()]));
                let (e, n) = (Rc::downgrade(ear), self.now.clone());
                c.on_change(move |id| {
                    if let Some(e) = e.upgrade() {
                        let to = if id.is_empty() { e.audio().map(|a| a.output).unwrap_or_default() } else { id.to_string() };
                        e.set(Set::ProgramTo(n.borrow().clone(), to));
                    }
                });
                self.row.end_named(c.control(), None);
                self.place.replace(Some(c));
            }
        }
        if let Some(c) = self.place.borrow().as_ref() {
            c.set(&kept);
        }
    }

    /// It plays no more: it keeps its place until the page is left, so that nothing jumps.
    fn end(&self) {
        self.row.set_what(tr("so.ended"));
        self.slide.row.set_sensitive(false);
        self.row.set_end_there(false);
        self.places.take();
        self.place.take();
    }
}

fn programs(ear: &Rc<Ear>) -> gtk::Box {
    let g = group(tr("so.playing"), "");
    let none = label(tr("so.playing_none"), &["k-what"]);
    let empty = gtk::Box::new(gtk::Orientation::Vertical, 0);
    empty.add_css_class("k-free");
    empty.append(&none);
    g.add(&empty);
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    g.add(&rows);
    let all: RefCell<Vec<Playing>> = RefCell::default();
    let (e, w, no) = (Rc::downgrade(ear), rows.downgrade(), empty.downgrade());
    ear.follow(&rows, move |a| {
        let (Ok(a), Some(ear), Some(rows), Some(no)) = (a, e.upgrade(), w.upgrade(), no.upgrade()) else { return };
        let mut all = all.borrow_mut();
        for p in &a.programs {
            if !all.iter().any(|x| x.key == p.key) {
                let x = Playing::new(&ear, p);
                rows.append(&x.row);
                all.push(x);
            }
        }
        for x in all.iter() {
            match a.programs.iter().find(|p| p.key == x.key) {
                Some(p) => x.show(&ear, p, a),
                None => x.end(),
            }
        }
        no.set_visible(all.is_empty());
    });
    g.root
}

// ------------------------------------------------------------------------------------- the microphone

fn microphone(st: &Rc<Studio>, ear: &Rc<Ear>) -> gtk::Box {
    let g = group(tr("so.mic"), "");
    let none = gtk::Box::new(gtk::Orientation::Vertical, 0);
    none.add_css_class("k-free");
    none.append(&label(tr("so.sub_no_mic"), &["k-what"]));
    g.add(&none);
    g.add(&audio::devices(st, true));
    let slide = slide_line(Sign::Glyph("mic"), &trf("so.volume_of", &[&tr("so.mic")]), Amount::new(0.0, 100.0, 1.0), 0.0, percent);
    let mic = {
        let e = Rc::downgrade(ear);
        move || e.upgrade().and_then(|e| e.audio()?.mic().cloned().map(|d| (e, d)))
    };
    let m = mic.clone();
    slide.row.sign_button(&format!("{}: {}", tr("so.mute"), tr("so.mic")), move || {
        if let Some((e, d)) = m() {
            e.set(Set::Mute { mic: true, id: d.id, on: !d.muted });
        }
    });
    slide.on_move(move |v| {
        if let Some((e, d)) = mic() {
            e.loud(true, &d.id, v / 100.0);
        }
    });
    slide.on_rest(|_| {});
    g.add(&slide.row);
    let test = mic_test(ear);
    g.add(&test);
    let s = slide;
    // (the room holds the ear, and the ear the slider: not the slider the ear)
    ear.follow(&g.root, move |a| {
        let Ok(a) = a else { return };
        let (n, t, row) = (&none, &test, &s.row);
        n.set_visible(a.mic().is_none());
        row.set_visible(a.mic().is_some());
        t.set_visible(a.mic().is_some());
        if let Some(d) = a.mic() {
            s.set(d.volume.level().min(1.0) * 100.0);
            s.mute(d.muted, tr("so.muted"));
            row.set_glyph(if d.muted { "mic-off" } else { "mic" });
        }
    });
    g.root
}

/// Five seconds of speaking, a level that moves with it, then one's own voice and what to make of it.
fn mic_test(ear: &Rc<Ear>) -> Row {
    let row = Row::new(Sign::None, tr("so.mic_try"), tr("so.mic_try_d"));
    let go = small_button(tr("so.mic_start"));
    go.update_property(&[gtk::accessible::Property::Label(tr("so.mic_try"))]);
    row.end_named(&go, None);
    let bar = gtk::LevelBar::for_interval(0.0, 1.0);
    for o in ["low", "high", "full"] {
        bar.remove_offset_value(Some(o));
    }
    bar.add_css_class("so-level");
    bar.update_property(&[gtk::accessible::Property::Label(tr("so.mic"))]);
    bar.set_visible(false);
    row.under(&bar);
    let runs: Rc<RefCell<Option<Run>>> = Rc::default();
    let (e, w, b, r) = (Rc::downgrade(ear), row.downgrade(), bar.downgrade(), runs.clone());
    go.connect_clicked(move |go| {
        if let Some(old) = r.take() {
            old.stop();
            return;
        }
        let (run, from) = (Run::default(), e.upgrade().and_then(|e| e.audio()).map(|a| a.input));
        r.replace(Some(run.clone()));
        let (tx, rx) = async_channel::bounded::<Mic>(64);
        let r2 = run.clone();
        std::thread::spawn(move || {
            let m = match ttests::mic_worker(&r2, from.as_deref(), &tx) {
                Ok(p) => Mic::Done(p),
                Err(e) => Mic::Failed(e),
            };
            let _ = tx.send_blocking(m);
        });
        go.set_label(tr("so.mic_stop"));
        let (row, bar, go, runs) = (w.clone(), b.clone(), go.downgrade(), r.clone());
        glib::spawn_future_local(async move {
            let (mut end, mut l) = (tr("so.mic_bad"), Level::Fail);
            while let Ok(m) = rx.recv().await {
                let (Some(row), Some(bar)) = (row.upgrade(), bar.upgrade()) else { return };
                match m {
                    Mic::Level(db, _) => {
                        if !bar.is_visible() {
                            bar.set_visible(true);
                            row.what_is(tr("so.mic_talk"), Level::Ok);
                        }
                        bar.set_value(tt::meter(db));
                    }
                    Mic::Playing => {
                        bar.set_visible(false);
                        row.what_is(tr("so.mic_back"), Level::Ok);
                    }
                    Mic::Done(p) => {
                        (end, l) = match tt::mic_verdict(p) {
                            "heard" => (tr("so.mic_good"), Level::Ok),
                            "quiet" => (tr("so.mic_quiet"), Level::Warn),
                            _ => (tr("so.mic_silent"), Level::Warn),
                        }
                    }
                    Mic::Failed(_) => {}
                }
            }
            if run.stopped() {
                (end, l) = (tr("so.mic_try_d"), Level::Info);
            }
            runs.take();
            if let (Some(row), Some(bar), Some(go)) = (row.upgrade(), bar.upgrade(), go.upgrade()) {
                bar.set_visible(false);
                row.what_is(end, l);
                go.set_label(tr("so.mic_start"));
            }
        });
    });
    go.connect_destroy(move |_| {
        if let Some(r) = runs.take() {
            r.stop();
        }
    });
    row
}

// ------------------------------------------------------------------------------------- more

/// How far to one side, in words.
fn side(b: f64) -> String {
    let n = (b.abs() * 100.0).round();
    if n < 1.0 { tr("so.middle").into() } else { trf(if b < 0.0 { "so.to_left" } else { "so.to_right" }, &[&percent(n)]) }
}

fn more(st: &Rc<Studio>, ear: &Rc<Ear>) -> gtk::Box {
    let g = group("", "");
    let f = g.fold(tr("so.more"), "");
    let bal = slide_row(Sign::None, tr("so.balance"), Amount::new(-1.0, 1.0, 0.05).mark(0.0), (tr("tt.left"), tr("tt.right")), 0.0, side);
    // (left is left: the slider is not mirrored)
    let mut c = bal.scale.parent();
    while let Some(w) = c.filter(|w| w.downcast_ref::<Row>().is_none()) {
        w.set_direction(gtk::TextDirection::Ltr);
        for k in std::iter::successors(w.last_child(), |k| k.prev_sibling()) {
            k.set_direction(gtk::TextDirection::Ltr);
        }
        c = w.parent();
    }
    let e = Rc::downgrade(ear);
    bal.on_move(move |b| {
        if let Some((e, d)) = e.upgrade().and_then(|e| e.audio()?.out().cloned().map(|d| (e, d))) {
            e.balance(&d, b);
        }
    });
    bal.on_rest(|_| {});
    f.add(&bal.row);
    let head = seg_row(tr("so.headset"), tr("so.headset_d"), &[("best", tr("so.best")), ("calls", tr("so.calls"))], "best");
    let w = Rc::downgrade(st);
    head.on_change(move |id| {
        let (w, best) = (w.clone(), id == "best");
        glib::spawn_future_local(async move {
            let Some(st) = w.upgrade() else { return };
            if !audio::headset_best(&st, best).await {
                st.toast(tr("so.refused"));
            }
        });
    });
    if let Some(r) = head.row() {
        f.add(r);
    }
    f.add(&setting(st, "headset-sound"));
    let (e, w, f2) = (Rc::downgrade(ear), g.root.downgrade(), f.clone());
    let (named, fresh) = (Cell::new(false), Cell::new(true));
    ear.follow(&g.root, move |a| {
        let (Ok(a), Some(e), Some(root)) = (a, e.upgrade(), w.upgrade()) else { return };
        // (the page opens with a headset in its call sound: the way out of that is in sight)
        if fresh.replace(false) && a.headset().is_some_and(|h| h.in_call) {
            f2.open(true);
        }
        let b = a.out().and_then(|d| if d.volume.balance().is_some() { e.mix(&d.id).balance() } else { None });
        root.set_visible(b.is_some() || a.headset().is_some());
        bal.row.set_visible(b.is_some());
        bal.set(b.unwrap_or(0.0));
        let h = a.headset();
        if let Some(r) = head.row() {
            r.set_visible(h.is_some());
        }
        head.set(if h.is_some_and(|h| h.in_call) { "calls" } else { "best" });
        if named.replace(h.is_some()) != h.is_some() {
            f2.row.set_name(tr(if h.is_some() { "so.more_h" } else { "so.more" }));
        }
        f2.says(&match h {
            Some(h) if h.in_call => tr("so.calls").into(),
            _ => side(b.unwrap_or(0.0)),
        });
    });
    g.root
}

/// The row of a setting, once the system is read; nothing where the system has no use for it.
pub(super) fn setting(st: &Rc<Studio>, id: &'static str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let w = b.downgrade();
    st.with_ctx(move |st, c| {
        if matches!(c.state(id), crate::engine::TState::Unavailable(_)) {
            return;
        }
        if let Some((b, r)) = w.upgrade().zip(setting_row(st, id)) {
            b.append(r.row());
            let r2 = r.clone();
            st.waits(move || r2.sync());
            b.connect_destroy(move |_| {
                let _held = &r;
            });
        }
    });
    b
}
