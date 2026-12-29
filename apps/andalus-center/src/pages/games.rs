//! The place Games: which page an address means, and "While you play": what works for every Steam
//! game (at once, with nothing to paste), and for one game the line one copies into it. Only what
//! this PC can do is offered; what helps one game in a hundred is folded.
use super::gameready::nth_row;
use super::launch::{self, Act, Here, Opts, Overlay};
use crate::engine::{Ctx, TState};
use crate::i18n::{tr, trf, trn};
use crate::kit::setting::NowOrLater;
use crate::kit::*;
use crate::shelf::Head;
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::label;
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// My games, or (`while`, `while-<a setting>`, `while-where`) While you play.
pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let at = st.take_at();
    match at.as_deref() {
        Some(a) if a == "while" || a.starts_with("while-") => play(st, a.strip_prefix("while-").map(String::from)),
        Some("lab") if st.settings.borrow().lab.on => super::lab::build(st, &Head::new(&[], |_| {})),
        _ => super::library::build(st, at),
    }
}

/// The frame limits offered on a screen of this speed: a few, and its own.
fn limits(hz: Option<i32>) -> Vec<u32> {
    let hz = hz.map_or(120, |h| h.max(60) as u32 + 1);
    let high: Vec<u32> = [90, 120, 144, 165, 240].into_iter().filter(|l| *l <= hz).collect();
    let mut v = vec![0, 30, 60];
    v.extend(&high[high.len().saturating_sub(2)..]);
    v
}

/// Says something anew for what is chosen.
type Says = Box<dyn Fn(&Opts)>;

/// The line for one game, and what shows it.
struct Line {
    st: std::rc::Weak<Studio>,
    o: RefCell<Opts>,
    text: gtk::Label,
    copy: gtk::Button,
    /// a sentence, or the line with its button: there is nothing to copy before something was chosen
    either: gtk::Stack,
    /// what is to be said anew when something was chosen
    after: RefCell<Vec<Says>>,
    /// a picture shows an example: it is not remembered
    example: bool,
}

impl Line {
    fn change(&self, f: impl FnOnce(&mut Opts)) {
        f(&mut self.o.borrow_mut());
        self.show();
        if let Some(st) = self.st.upgrade().filter(|_| !self.example) {
            st.settings.borrow_mut().game_line = self.o.borrow().clone();
            st.settings.borrow().save();
        }
    }

    fn show(&self) {
        let o = self.o.borrow();
        let none = launch::is_empty(&o);
        self.text.set_label(&if none { String::new() } else { launch::compose(&o) });
        self.either.set_visible_child_name(if none { "none" } else { "line" });
        for f in self.after.borrow().iter() {
            f(&o);
        }
    }

    fn after(&self, f: impl Fn(&Opts) + 'static) {
        self.after.borrow_mut().push(Box::new(f));
    }
}

/// A choice that is a part of the line.
fn part(l: &Rc<Line>, name: &str, what: &str, on: bool, set: fn(&mut Opts, bool)) -> SwitchRow {
    let s = switch_row(Sign::None, name, what, on);
    let w = Rc::downgrade(l);
    s.on_change(move |on| {
        if let Some(l) = w.upgrade() {
            l.change(|o| set(o, on));
        }
    });
    s
}

/// Its program is not here: "Install", which goes through the review as every app does.
fn missing(st: &Rc<Studio>, name: &str, what: &str, app: &'static str) -> Row {
    let r = do_row(Sign::None, name, what, tr("g7.install"));
    let (w, title) = (Rc::downgrade(st), name.to_string());
    r.on_press(move || {
        if let Some(st) = w.upgrade() {
            st.review(andalus_core::profile::Profile { name: title.clone(), apps: vec![app.to_string()], ..Default::default() }, title.clone());
        }
    });
    r.row
}

/// Says at a fold how many of what is in it are chosen.
fn counts(l: &Rc<Line>, f: &Fold, what: &'static str, n: fn(&Opts) -> usize) {
    let r = f.row.downgrade();
    l.after(move |o| {
        if let Some(r) = r.upgrade() {
            let n = n(o);
            r.set_what(&if n > 0 { trn("g7.chosen", n, &[]) } else { tr(what).to_string() });
        }
    });
}

/// The overlay's keys, as its settings file has them on this PC.
fn keys(m: &launch::Mango) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // (a key for one limit only does nothing)
    let acts = [(Act::Toggle, "lo.k_toggle"), (Act::Position, "lo.k_position"), (Act::Limit, "lo.k_limit"), (Act::Log, "lo.k_log"), (Act::Reload, "lo.k_reload")];
    for (act, what) in acts.into_iter().filter(|(a, _)| *a != Act::Limit || m.limits) {
        let names: Vec<String> = m.keys(act).into_iter().map(launch::key_name).map(|(left, k)| match left {
            Some(true) => trf("g7.key_l", &[&k]),
            Some(false) => trf("g7.key_r", &[&k]),
            None => k,
        }).collect();
        let r = Row::new(Sign::None, tr(what), "");
        r.add_css_class("k-fact");
        r.end_named(&caps(&names.iter().map(String::as_str).collect::<Vec<_>>()), None);
        b.append(&r);
    }
    b
}

/// Keys as keycaps; read left to right in Arabic too.
fn caps(combo: &[&str]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("caps");
    b.set_valign(gtk::Align::Center);
    b.set_direction(gtk::TextDirection::Ltr);
    for k in combo {
        let c = gtk::Label::new(Some(k));
        c.add_css_class("cap");
        b.append(&c);
    }
    b.update_property(&[gtk::accessible::Property::Label(&combo.join(" + "))]);
    b
}

/// Steam's own number for every game; without Steam, the way to it.
fn frame_rate(st: &Rc<Studio>, steam: bool) -> Row {
    if !steam {
        let r = do_row(Sign::Glyph("game"), tr("g7.no_steam"), tr("g7.no_steam_d"), tr("g7.get_steam"));
        let w = Rc::downgrade(st);
        r.on_press(move || {
            if let Some(st) = w.upgrade() {
                st.go_at("center-apps", Some("steam".into()));
            }
        });
        return r.row;
    }
    let r = do_row(Sign::Glyph("perf"), tr("g7.fps"), tr("g7.fps_d"), tr("g7.open_steam"));
    let w = Rc::downgrade(st);
    r.on_press(move || {
        if let Some(st) = w.upgrade() {
            super::eac::open_uri(&st, "steam://settings/ingame");
        }
    });
    r.row
}

/// What makes the line: the choices one meets often, the others folded, and the line itself.
fn one_game(st: &Rc<Studio>, l: &Rc<Line>, here: &Here) -> (Group, Vec<NowOrLater>) {
    let g = group(tr("g7.one"), tr("g7.one_d"));
    let mut rows = vec![];
    g.add(&nth_row(1, tr("g7.one_1"), ""));
    let first = l.o.borrow().clone();
    // ---- the frame limit
    if here.mangohud {
        let all = limits(here.screen.map(|s| s.2));
        let names: Vec<(String, String)> = all.iter().map(|n| (n.to_string(), if *n == 0 { tr("g7.hud_0").to_string() } else { n.to_string() })).collect();
        let c = seg_row(tr("g7.limit"), tr("g7.limit_d"), &names.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), &first.limit.to_string());
        let w = Rc::downgrade(l);
        c.on_change(move |id| {
            if let Some(l) = w.upgrade() {
                l.change(|o| o.limit = id.parse().unwrap_or(0));
            }
        });
        g.add(c.widget());
        let r = c.row().map(|r| r.downgrade());
        l.after(move |o| {
            if let Some(r) = r.as_ref().and_then(|r| r.upgrade()) {
                r.why_not(o.gamescope.then(|| tr("g7.not_scope")));
            }
        });
        st.keep(Rc::new(c));
    } else {
        g.add(&missing(st, tr("g7.limit"), tr("g7.limit_need"), "mangohud"));
    }
    // ---- HDR: one way at a time
    let hdr = here.hdr_screen.then(|| {
        let s = part(l, "HDR", &format!("{} {}", tr("g7.hdr_d"), tr("g7.no_input")), first.hdr, |o, v| {
            o.hdr = v;
            o.gamescope &= !v;
        });
        g.add(&s.row);
        s
    });
    // ---- the overlay
    if here.mangohud {
        let c = seg_row(tr("g7.hud"), tr("g7.hud_d"), &[("off", tr("g7.hud_0")), ("number", tr("g7.hud_1")), ("all", tr("g7.hud_2"))], match first.overlay {
            Overlay::Off => "off",
            Overlay::Number => "number",
            Overlay::All => "all",
        });
        let w = Rc::downgrade(l);
        c.on_change(move |id| {
            if let Some(l) = w.upgrade() {
                l.change(|o| {
                    o.overlay = match id {
                        "number" => Overlay::Number,
                        "all" => Overlay::All,
                        _ => Overlay::Off,
                    }
                });
            }
        });
        if let Some(r) = c.row() {
            r.clone().at("overlay");
        }
        g.add(c.widget());
        let r = c.row().map(|r| r.downgrade());
        l.after(move |o| {
            if let Some(r) = r.as_ref().and_then(|r| r.upgrade()) {
                r.why_not(o.gamescope.then(|| tr("g7.not_scope")));
            }
        });
        st.keep(Rc::new(c));
    } else {
        g.add(&missing(st, tr("g7.hud"), tr("g7.hud_need"), "mangohud"));
    }
    // ---- the line, and where it goes. What follows are more choices for it: they stand under it, so
    // that it is seen with the choices most people make, and nothing above moves when one is opened
    g.add(&nth_row(2, tr("g7.one_2"), ""));
    g.add_free(&line_box(st, l));
    let see = button(tr("g7.show_me"));
    let (w, l2) = (Rc::downgrade(st), Rc::downgrade(l));
    see.connect_clicked(move |_| {
        if let (Some(st), Some(l)) = (w.upgrade(), l2.upgrade()) {
            super::propwin::open(&st, &l.o.borrow(), "steam");
        }
    });
    let r = nth_row(3, tr("g7.one_3"), tr("g7.one_3d"));
    r.end_named(&see, None);
    g.add(&r);
    let m = label(tr("g7.one_more"), &["g7-sub"]);
    m.set_accessible_role(gtk::AccessibleRole::Heading);
    g.add(&m);
    // ---- what a newer Proton can do
    let f = g.fold(tr("g7.proton"), "");
    f.row.clone().at("proton");
    if here.nvidia {
        f.add(&part(l, tr("lo.o_dlss"), tr("lo.o_dlss_d"), first.dlss, |o, v| o.dlss = v).row);
    }
    if here.amd {
        f.add(&part(l, tr("lo.o_fsr4"), tr("g7.fsr4_d"), first.fsr4, |o, v| o.fsr4 = v).row);
    }
    f.add(&part(l, tr("lo.o_fsr1"), tr("lo.o_fsr1_d"), first.fsr1, |o, v| o.fsr1 = v).row);
    f.add(&part(l, tr("lo.o_wayland"), &format!("{}. {}", tr("lo.o_wayland_d"), tr("g7.no_input")), first.wayland, |o, v| o.wayland = v).row);
    f.add(&part(l, tr("lo.o_cache"), tr("lo.o_cache_d"), first.cache, |o, v| o.cache = v).row);
    counts(l, &f, "g7.proton_d", |o| [o.dlss, o.fsr4, o.fsr1, o.wayland, o.cache].iter().filter(|x| **x).count());
    // ---- what only helps a game that has the problem
    let f = g.fold(tr("g7.broken"), "");
    f.row.clone().at("broken");
    f.add(&part(l, tr("g7.s_a"), tr("g7.s_a_d"), first.no_ntsync, |o, v| o.no_ntsync = v).row);
    f.add(&part(l, tr("g7.s_b"), tr("g7.s_b_d"), first.wined3d, |o, v| o.wined3d = v).row);
    if let Some(hdr) = hdr.filter(|_| here.gamescope && here.screen.is_some()) {
        let gs = part(l, tr("g7.s_hdr"), tr("g7.s_hdr_d"), first.gamescope, |o, v| {
            o.gamescope = v;
            o.hdr &= !v;
        });
        f.add(&gs.row);
        let both = Rc::new((hdr, gs));
        let w = Rc::downgrade(&both);
        l.after(move |o| {
            if let Some(b) = w.upgrade() {
                b.0.set(o.hdr);
                b.1.set(o.gamescope);
            }
        });
        st.keep(both);
    }
    f.add(&part(l, tr("g7.s_c"), tr("g7.s_c_d"), first.log, |o, v| o.log = v).row);
    counts(l, &f, "g7.broken_d", |o| [o.no_ntsync, o.wined3d, o.gamescope, o.log].iter().filter(|x| **x).count());
    // ---- mods, other shops, the second card
    let f = g.fold(tr("g7.more"), "");
    f.row.clone().at("more");
    f.add(&part(l, tr("g7.dll"), tr("g7.dll_d"), first.dll, |o, v| o.dll = v).row);
    if !here.power().is_empty() {
        let p = here.power();
        let s = switch_row(Sign::None, tr("g7.other_power"), tr("g7.other_power_d"), !first.perf.is_empty());
        let w = Rc::downgrade(l);
        s.on_change(move |on| {
            if let Some(l) = w.upgrade() {
                l.change(|o| o.perf = if on { p.into() } else { String::new() });
            }
        });
        f.add(&s.row);
    }
    if here.prime {
        f.add(&part(l, tr("g7.prime"), tr("g7.prime_d"), first.prime, |o, v| o.prime = v).row);
    }
    counts(l, &f, "g7.more_d", |o| [o.dll, !o.perf.is_empty(), o.prime].iter().filter(|x| **x).count());
    // ---- the overlay's own
    if here.mangohud {
        let f = g.fold(tr("g7.hud_own"), tr("g7.hud_own_d"));
        let k = keys(&here.mango);
        k.update_property(&[gtk::accessible::Property::Label(tr("g7.keys"))]);
        f.add(&k);
        if let Some(r) = setting_row(st, "mangohud-config") {
            f.add(r.row());
            rows.push(r);
        }
    }
    (g, rows)
}

/// The line in its box, left to right in Arabic too, with Copy at its end; before something was
/// chosen a sentence stands there. The place keeps its height, so nothing under it moves.
fn line_box(st: &Rc<Studio>, l: &Rc<Line>) -> gtk::Stack {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("line-box");
    b.add_css_class("g7-place");
    b.set_direction(gtk::TextDirection::Ltr);
    l.text.set_hexpand(true);
    l.text.set_valign(gtk::Align::Center);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&l.text).hexpand(true).build();
    b.append(&sc);
    l.copy.set_valign(gtk::Align::Center);
    b.append(&l.copy);
    let none = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    none.add_css_class("line-box");
    none.add_css_class("g7-place");
    let t = label(tr("g7.line_none"), &["lo-none"]);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    none.append(&t);
    l.either.add_named(&none, Some("none"));
    l.either.add_named(&b, Some("line"));
    // (weak: the line holds this button)
    let (w, l2) = (Rc::downgrade(st), Rc::downgrade(l));
    l.copy.connect_clicked(move |c| {
        let (Some(st), Some(l)) = (w.upgrade(), l2.upgrade()) else { return };
        c.clipboard().set_text(&launch::compose(&l.o.borrow()));
        st.toast(tr("g7.copied"));
        // the first time, where it goes is shown without being asked for
        if !st.settings.borrow().paste_shown {
            st.settings.borrow_mut().paste_shown = true;
            st.settings.borrow().save();
            super::propwin::open(&st, &l.o.borrow(), "steam");
        }
    });
    l.either.clone()
}

/// The settings that wait for the review or concern few: folded; those of another PC say why.
const REST: [&str; 3] = ["ntsync", "gamemode-group", "dual-gpu-games"];

fn fits(ctx: &Ctx, id: &str) -> bool {
    !matches!(ctx.state(id), TState::Unavailable(_) | TState::NotApplicable(_))
}

fn play(st: &Rc<Studio>, at: Option<String>) -> gtk::Widget {
    let s = status(st);
    s.say(tr("g7.w_head"), tr("g7.w_sub"));
    let p = Rc::new(page(st, &s));
    let wait = loading(5);
    p.put(&wait);
    st.keep(p.clone());
    let w = Rc::downgrade(&p);
    st.with_ctx(move |st, _| {
        let st2 = st.clone();
        st.spawn(async move {
            let here = crate::engine::bg(launch::probe).await;
            let Some(ctx) = st2.ctx.borrow().clone() else { return };
            if let Some(p) = w.upgrade() {
                p.clear();
                fill(&st2, &p, &ctx, &here, at);
            }
        });
    });
    p.widget()
}

fn fill(st: &Rc<Studio>, p: &Page, ctx: &Ctx, here: &Here, at: Option<String>) {
    // "where", "where-heroic", "where-lutris": the picture of where it goes, with an example
    let shown = at.as_deref().and_then(|a| a.strip_prefix("where")).map(|w| w.trim_start_matches('-').to_string());
    let kept = if shown.is_some() { Opts { overlay: Overlay::All, limit: 60, ..Default::default() } } else { st.settings.borrow().game_line.clone() };
    let text = label("", &["lo-cmd"]);
    text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    text.set_attributes(Some(&super::propwin::whole()));
    text.set_xalign(0.0);
    text.set_selectable(true);
    text.set_direction(gtk::TextDirection::Ltr);
    let l = Rc::new(Line { st: Rc::downgrade(st), o: RefCell::new(kept.fit(here)), text, copy: main_button(tr("g7.copy")), either: gtk::Stack::builder().transition_type(gtk::StackTransitionType::None).build(), after: RefCell::default(), example: shown.is_some() });
    st.keep(l.clone());
    // ---- every game
    let every = group(tr("g7.every"), "");
    let mut rows: Vec<NowOrLater> = vec![];
    let mut own = |to: &dyn Fn(&Row), id: &str| {
        if let Some(r) = setting_row(st, id) {
            to(r.row());
            rows.push(r);
        }
    };
    own(&|r| every.add(r), "game-power");
    let (front, back): (Vec<&str>, Vec<&str>) = REST.iter().partition(|id| **id == "dual-gpu-games" && fits(ctx, id));
    for id in front {
        own(&|r| every.add(r), id);
    }
    every.add(&frame_rate(st, ctx.installed.contains_key("steam")));
    // ---- the others, last and quiet
    let rest = group("", "");
    let names: Vec<&str> = back.iter().map(|id| match *id {
        "ntsync" => "NTSync",
        "gamemode-group" => "GameMode",
        _ => tr("g7.rest_card"),
    }).collect();
    let f = rest.fold(tr("g7.rest"), &names.join(tr("g7.comma")));
    for id in back {
        own(&|r| f.add(r), id);
    }
    let (one, more) = one_game(st, &l, here);
    rows.extend(more);
    l.show();
    let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left.add_css_class("g7-left");
    left.append(&every.root);
    left.append(&rest.root);
    p.put(&left);
    p.put(&one.root);
    // (in one column they come after everything else)
    let under = gtk::Box::new(gtk::Orientation::Vertical, 0);
    p.wide(&under);
    let (l2, u2, r) = (left.downgrade(), under.downgrade(), rest.root.downgrade());
    crate::theme::follow(&under, move |w| {
        let (Some(left), Some(under), Some(r)) = (l2.upgrade(), u2.upgrade(), r.upgrade()) else { return };
        let to = if w == Width::Small { &under } else { &left };
        if r.parent().as_ref() != Some(to.upcast_ref()) {
            if let Some(p) = r.parent().and_downcast::<gtk::Box>() {
                p.remove(&r);
            }
            to.append(&r);
        }
        under.set_visible(w == Width::Small);
    });
    p.last(&links("", &[
        link_row(st, Sign::Glyph("game"), tr("g7.l_pad"), "", To::Page("devices", Some("mine"))),
        link_row(st, Sign::Glyph("dev"), tr("g7.l_screen"), "", To::Page("devices", Some("screens"))),
        link_row(st, Sign::Glyph("bolt"), tr("g7.l_power"), "", To::Page("tweaks", Some("performance"))),
    ]));
    st.waits(move || rows.iter().for_each(NowOrLater::sync));
    match (at, shown) {
        (_, Some(w)) => super::propwin::open(st, &l.o.borrow(), if w.is_empty() { "steam" } else { &w }),
        (Some(id), _) => {
            arrive_at(&p.root, &id);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_limits_that_the_screen_can_show() {
        assert_eq!(limits(Some(60)), [0, 30, 60]);
        assert_eq!(limits(Some(144)), [0, 30, 60, 120, 144]);
        assert_eq!(limits(Some(165)), [0, 30, 60, 144, 165]);
        assert_eq!(limits(Some(239)), [0, 30, 60, 165, 240], "240 Hz that say 239");
        assert_eq!(limits(None), [0, 30, 60, 90, 120]);
    }
}
