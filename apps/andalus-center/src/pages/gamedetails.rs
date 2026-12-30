//! One game: does it run, why, and the one thing to do. The answer stands beside the cover; where it
//! comes from is said for playing alone and online each, because the two sources may disagree.
use super::cover::Cover;
use super::eac::open_uri;
use super::gameknow::{self, medal_name, now, verdict_line, Game, Know};
use super::gameready;
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::anticheat::{self, Status, Verdict, Way};
use andalus_core::gamedb::{Rating, Tier};
use andalus_core::gameword::{self, Medal, Word};
use gtk::glib;
use std::rc::Rc;

/// What a button does.
type Does = Box<dyn Fn(&Rc<Studio>)>;

/// ProtonDB's page for a game, or its search. Opened in the browser when the button is pressed.
fn protondb(steam: Option<u32>, name: &str) -> String {
    match steam {
        Some(id) => format!("https://www.protondb.com/app/{id}"),
        None => format!("https://www.protondb.com/search?q={}", glib::Uri::escape_string(name, None, false)),
    }
}

/// Which button is the filled one, and what stands quietly beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    Play,
    PlayAlone,
    GetGe,
    Copy,
    Guide,
    App,
    Tried,
    Store,
}

/// What to offer: (the button, whether it is the filled one, "Play" beside it).
fn offers(w: Word, mine: bool, ge: bool, option: bool) -> (Option<Do>, bool, bool) {
    match w {
        Word::Step(Way::Guide) => (Some(Do::Guide), true, false),
        Word::Step(Way::App) => (Some(Do::App), true, false),
        _ if !mine => (Some(Do::Store), false, false),
        Word::Step(Way::Proton) if !ge => (Some(Do::GetGe), true, true),
        Word::Step(Way::Line) if option => (Some(Do::Copy), true, true),
        Word::NoOnline | Word::RunsAlone => (Some(Do::PlayAlone), w == Word::RunsAlone, false),
        Word::DoesNotRun => (Some(Do::Tried), false, true),
        _ => (Some(Do::Play), true, false),
    }
}

/// What the players say, with how many of them.
fn alone(r: Option<&Rating>, linux: bool) -> String {
    if linux {
        return tr("g7.a_linux").into();
    }
    let Some(r) = r else { return tr("g7.a_not_asked").into() };
    let name = |m: Medal| medal_name(m).1;
    match (r.tier, gameword::medal(Some(r), false)) {
        (None, _) => tr("g7.a_none").into(),
        (Some(Tier::Pending), _) | (_, None) => tr("g7.a_few").into(),
        (_, Some(m)) => {
            let new = gameword::lately(Some(r), false).map(|n| format!(" · {}", trf("g7.b_new", &[&name(n)]))).unwrap_or_default();
            format!("{} · {}{new}", trf("g7.a_medal", &[&name(m)]), trn("gl.reports", r.reports as usize, &[]))
        }
    }
}

/// The numbered steps of a thing to do in Steam.
pub fn steps(all: &[&str]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("g7-steps");
    for (i, t) in all.iter().enumerate() {
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let n = gtk::Label::new(Some(&(i + 1).to_string()));
        n.add_css_class("nth");
        n.set_valign(gtk::Align::Start);
        r.append(&n);
        let l = label(t, &["g7-step"]);
        l.set_hexpand(true);
        r.append(&l);
        b.append(&r);
    }
    b
}

/// Everything about one game, and what to do. `ge`: the Proton-GE that is here.
pub fn open(st: &Rc<Studio>, know: &Rc<Know>, g: &Game, ge: Option<&str>) {
    let s = sheet(&g.name, 40.0);
    let w = know.word(g);
    let option = g.entry.as_ref().and_then(|e| gameword::option_in(&e.notes));
    let table = know.table.borrow().is_some();

    // ---- the answer
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top.add_css_class("g7-top");
    let cover = if g.mine { Cover::new(&g.name, 9.0) } else { Cover::lying(&g.name, 15.0) };
    cover.set(know.picture(g));
    // (it may come while the window is open)
    let (c, k, g2) = (cover.downgrade(), Rc::downgrade(know), g.clone());
    know.hear(move |n| {
        let (Some(c), Some(k)) = (c.upgrade(), k.upgrade()) else { return false };
        if matches!(n, super::gameknow::News::Picture(x) if *x == g2.key()) {
            c.set(k.picture(&g2));
        }
        true
    });
    know.find_picture(g);
    cover.set_valign(gtk::Align::Start);
    cover.set_halign(gtk::Align::Start);
    top.append(&cover);
    let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    t.add_css_class("g7-answer");
    let said = know.said(g);
    let v = said.line();
    v.add_css_class("large");
    t.append(&v);
    if let Some((sign, l, words)) = &said.besides {
        t.append(&verdict_line(sign, *l, words));
    }
    t.append(&label(&know.why(g), &["g7-why"]));
    let from: Vec<&str> = [g.from(), (!g.mine).then(|| tr("gl.not_mine"))].into_iter().flatten().collect();
    if !from.is_empty() {
        t.append(&label(&from.join(" · "), &["g7-fine"]));
    }
    let line = adw::WrapBox::new();
    line.set_child_spacing(crate::theme::rem(0.7));
    line.set_line_spacing(crate::theme::rem(0.6));
    line.add_css_class("g7-do");
    let act = |b: gtk::Button, f: Does| {
        let (w, d) = (Rc::downgrade(st), s.dialog.downgrade());
        b.connect_clicked(move |_| {
            if let Some(d) = d.upgrade() {
                d.close();
            }
            if let Some(st) = w.upgrade() {
                f(&st);
            }
        });
        line.append(&b);
        b
    };
    let play = || {
        let g = g.clone();
        Box::new(move |st: &Rc<Studio>| gameknow::play(st, &g))
    };
    let (what, filled, beside) = offers(w, g.mine, ge.is_some(), option.is_some());
    // (its makers' own launcher, or the app that plays it: from our Apps page)
    let app = anticheat::app_for(&g.name).filter(|_| !g.mine).map(|a| a.0);
    let (what, filled) = if app.is_some() { (Some(Do::App), true) } else { (what, filled) };
    let made = |k: &'static str| if filled { main_button(tr(k)) } else { button(tr(k)) };
    let first = what.map(|x| match x {
        Do::Play => act(made("g7.play"), play()),
        Do::PlayAlone => act(made("g7.play_alone"), play()),
        Do::GetGe => act(made("g7.get_ge"), Box::new(|st| st.go_at("center-apps", Some("protonplus".into())))),
        Do::Guide => act(made("g7.guide"), Box::new(|st| st.go_at("eac", Some("guide".into())))),
        Do::App => {
            let id = app.or_else(|| anticheat::app_for(&g.name).map(|a| a.0)).unwrap_or("sober");
            act(made("g7.see_app"), Box::new(move |st| st.go_at("center-apps", Some(id.into()))))
        }
        Do::Tried => {
            let u = protondb(g.steam, &g.name);
            act(made("g7.tried"), Box::new(move |st| open_uri(st, &u)))
        }
        Do::Store => {
            let u = g.steam.map_or_else(|| protondb(None, &g.name), |i| format!("https://store.steampowered.com/app/{i}"));
            act(made(if g.steam.is_some() { "g7.in_store" } else { "g7.tried" }), Box::new(move |st| open_uri(st, &u)))
        }
        // (the window stays: the steps are in it)
        Do::Copy => {
            let b = made("g7.copy_opt");
            let (o, w) = (option.clone().unwrap_or_default(), Rc::downgrade(st));
            b.connect_clicked(move |b| {
                b.clipboard().set_text(&o);
                if let Some(st) = w.upgrade() {
                    st.toast(tr("g7.copied"));
                }
            });
            line.append(&b);
            b
        }
    });
    if beside {
        act(quiet_button(tr("g7.play")), play());
    }
    t.append(&line);
    top.append(&t);
    s.body.append(&top);

    // ---- the step
    let how: Option<Vec<String>> = match w {
        Word::Step(Way::Proton) => {
            let mut v = vec![];
            if ge.is_none() {
                v.push(tr("g7.ge_1").to_string());
            }
            v.push(tr("g7.ge_2").to_string());
            v.push(trf("g7.ge_3", &[&ltr(ge.unwrap_or("GE-Proton"))]));
            Some(v)
        }
        Word::Step(Way::Line) if option.is_some() => Some(vec![tr("g7.p1").into(), tr("g7.p2").into(), tr("g7.p3").into()]),
        _ => None,
    };
    if let Some(v) = how {
        let g = group(tr("g7.how"), "");
        g.add_free(&steps(&v.iter().map(String::as_str).collect::<Vec<_>>()));
        if let Some(o) = option.as_ref().filter(|_| w == Word::Step(Way::Line)) {
            let t = widgets::tech(o, &["lo-cmd"]);
            t.set_selectable(true);
            g.add_free(&t);
        }
        s.body.append(&g.root);
    }

    // ---- where it comes from
    let f = group("", "");
    if g.steam.is_some() || g.linux {
        f.add(&fact_row(tr("g7.alone"), &alone(know.rating(g).as_ref(), g.linux)).row);
    }
    let online = match (&g.entry, g.verdict) {
        (_, Verdict::Setting(Way::App)) => tr("g7.o_app").to_string(),
        (None, Verdict::Works) => tr("g7.o_works").to_string(),
        (_, Verdict::Setting(Way::Guide)) => tr("g7.v_step").to_string(),
        (Some(e), v) => {
            let word = match (e.status, v) {
                (_, Verdict::Setting(_)) => tr("g7.v_step"),
                (Status::Supported | Status::Running, _) => tr("g7.o_works"),
                (Status::Denied, _) => tr("g7.denied"),
                (Status::Planned, _) => tr("g7.o_plan"),
                (Status::Broken, _) => tr("g7.o_no"),
                (Status::Other, _) => tr("g7.v_unknown"),
            };
            let day = if e.changed.is_empty() { String::new() } else { format!(" · {}", trf("g7.o_day", &[&ltr(&e.changed)])) };
            format!("{word}{day}")
        }
        (None, _) if table => tr("g7.o_clear").to_string(),
        (None, _) => tr("g7.o_table").to_string(),
    };
    f.add(&fact_row(tr("g7.online"), &online).row);
    if let Some(e) = g.entry.as_ref().filter(|e| !e.anticheats.is_empty()) {
        f.add(&fact_row(tr("g7.ac"), &ltr(&e.anticheats.join(", "))).row);
    }
    if let Some(e) = g.entry.as_ref().filter(|e| !e.notes.is_empty()) {
        let notes = f.fold(tr("g7.notes"), tr("g7.notes_d"));
        for n in &e.notes {
            // (in English, whatever the window's language)
            let x = widgets::tech(n, &["g7-note"]);
            x.set_selectable(true);
            x.set_xalign(if is_arabic() { 1.0 } else { 0.0 });
            notes.add(&x);
        }
        notes.open(w == Word::Step(Way::Remark) || w == Word::Step(Way::Line) && option.is_none());
    }
    s.body.append(&f.root);

    // ---- what leads elsewhere
    let leads = |sign: &'static str, name: &str, out: bool, f: Does| {
        let r = Row::new(Sign::Glyph(sign), name, "");
        if out {
            r.end_named(&crate::glyph::Glyph::new("ext", 16), None);
        }
        let b = gtk::Button::builder().child(&r).build();
        b.add_css_class("k-link");
        b.update_property(&[gtk::accessible::Property::Label(name)]);
        let (w, d) = (Rc::downgrade(st), s.dialog.downgrade());
        b.connect_clicked(move |_| {
            if let Some(d) = d.upgrade().filter(|_| !out) {
                d.close();
            }
            if let Some(st) = w.upgrade() {
                f(&st);
            }
        });
        b
    };
    let mut ends = vec![];
    if g.mine {
        let g = g.clone();
        ends.push(leads("tool", tr("g7.l_not"), false, Box::new(move |st| gameready::does_not_start(st, Some(&g)))));
    }
    // (what an app plays is no matter for Proton)
    if anticheat::app_for(&g.name).is_none() {
        let u = protondb(g.steam, &g.name);
        ends.push(leads("globe", tr("g7.l_db"), true, Box::new(move |st| open_uri(st, &u))));
    }
    if let Some(e) = g.entry.as_ref().filter(|e| !e.slug.is_empty()) {
        let u = format!("{}game/{}", anticheat::SITE, e.slug);
        ends.push(leads("shield", tr("g7.l_table"), true, Box::new(move |st| open_uri(st, &u))));
    }
    if !ends.is_empty() {
        s.body.append(&links("", &ends));
    }
    let old = know.rating(g).filter(|r| r.is_old(now()));
    if let Some(r) = old {
        s.body.append(&label(&trf("g7.asked", &[&widgets::date_in(&r.at.to_string())]), &["g7-fine"]));
    }
    if let Some(b) = first {
        s.dialog.set_focus(Some(&b));
    }
    s.dialog.present(Some(&st.host));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_thing_to_do_for_every_answer() {
        // the step comes first, and one can play all the same
        assert_eq!(offers(Word::Step(Way::Proton), true, false, false), (Some(Do::GetGe), true, true));
        assert_eq!(offers(Word::Step(Way::Proton), true, true, false), (Some(Do::Play), true, false), "it is here: the steps stand under it");
        assert_eq!(offers(Word::Step(Way::Line), true, false, true), (Some(Do::Copy), true, true));
        assert_eq!(offers(Word::Step(Way::Line), true, false, false).0, Some(Do::Play), "no option that is clear, no Copy");
        assert_eq!(offers(Word::Step(Way::Guide), false, false, false), (Some(Do::Guide), true, false));
        for w in [Word::Runs, Word::RunsWell, Word::May, Word::Unknown] {
            assert_eq!(offers(w, true, false, false), (Some(Do::Play), true, false));
            assert_eq!(offers(w, false, false, false), (Some(Do::Store), false, false));
        }
        // what does not work is not offered as if it did
        assert!(!offers(Word::DoesNotRun, true, false, false).1 && !offers(Word::NoOnline, true, false, false).1);
    }

    #[test]
    fn a_games_page_is_only_an_address() {
        assert_eq!(protondb(Some(620), "Portal 2"), "https://www.protondb.com/app/620");
        assert_eq!(protondb(None, "Tom & Jerry?x=1#"), "https://www.protondb.com/search?q=Tom%20%26%20Jerry%3Fx%3D1%23");
    }
}
