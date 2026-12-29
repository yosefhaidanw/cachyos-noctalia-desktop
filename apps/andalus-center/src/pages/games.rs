//! Games: one line for a game in Steam. The court has the line, its Copy button, where it goes and
//! the switches that make it (only those that work on this PC); the rooms beside it have the way
//! into the anti-cheat guide (its first question, answered here) and MangoHud's keys.
use super::home::{heading, room};
use super::launch::{self, Act, Here, Mango, Opts, Overlay};
use crate::court::{Areas, Plan, Track, GAP};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::shelf::{Head, Shelf};
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// c: the line and its switches, e: anti-cheat, k: MangoHud.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0)], rows: &[Auto, Auto, Auto], map: &[&["c"], &["e"], &["k"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(22.0)], rows: &[Auto, Fr(1.0)], map: &[&["c", "e"], &["c", "k"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(26.0)], rows: &[Auto, Fr(1.0)], map: &[&["c", "e"], &["c", "k"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

/// How wide the court is in a window of this width: the light falls on it.
pub fn court(window: i32) -> i32 {
    plan(crate::theme::width()).lit(window, GAP)
}

const LIMITS: &[u32] = &[0, 30, 60, 75, 90, 120, 144, 165, 240];

/// The line and what shows it.
struct Line {
    o: RefCell<Opts>,
    text: gtk::Label,
    /// Copy; there is nothing to copy before something was chosen
    copy: gtk::Button,
    /// what needs MangoHud, which does not stand inside gamescope
    with_mango: RefCell<Vec<gtk::Widget>>,
}

impl Line {
    fn change(&self, f: impl FnOnce(&mut Opts)) {
        f(&mut self.o.borrow_mut());
        let o = self.o.borrow();
        let none = launch::is_empty(&o);
        // (a sentence in the app's language, or a line that begins on the left)
        let own = if none && crate::i18n::is_arabic() { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr };
        self.text.set_direction(own);
        self.text.set_label(&if none { tr("g7.line_none").to_string() } else { launch::compose(&o) });
        self.text.set_selectable(!none);
        if none { self.text.add_css_class("lo-none") } else { self.text.remove_css_class("lo-none") }
        self.copy.set_sensitive(!none);
        for w in self.with_mango.borrow().iter() {
            w.set_sensitive(!o.gamescope);
        }
    }
}

/// One option: its name, a few words, what changes it.
fn option(name: &str, what: &str, end: &(impl IsA<gtk::Widget> + IsA<gtk::Accessible>)) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("opt");
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    words.append(&label(name, &["opt-name"]));
    words.append(&label(what, &["opt-what"]));
    b.append(&words);
    end.set_valign(gtk::Align::Center);
    end.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(what)]);
    b.append(end);
    b
}

/// A list as wide as its longest word: nothing beside it moves when another is chosen.
fn list_of(names: &[&str]) -> gtk::DropDown {
    let d = gtk::DropDown::from_strings(names);
    let all: Vec<String> = names.iter().map(ToString::to_string).collect();
    d.connect_map(move |d| {
        let Some(l) = super::live::first_label(d.upcast_ref()) else { return };
        let wide = |t: &str| l.create_pango_layout(Some(t)).pixel_size().0;
        let now = d.selected_item().and_downcast::<gtk::StringObject>().map_or(0, |s| wide(&s.string()));
        d.set_size_request(-1, -1);
        let has = d.measure(gtk::Orientation::Horizontal, -1).1;
        d.set_size_request(has - now + all.iter().map(|t| wide(t)).max().unwrap_or(0) + 1, -1);
    });
    d
}

/// An option that is on or off; pressing its words turns it too.
fn switch(l: &Rc<Line>, name: &str, what: &str, on: bool, set: fn(&mut Opts, bool)) -> (gtk::Box, gtk::Switch) {
    let s = gtk::Switch::builder().active(on).build();
    s.add_css_class("sw");
    let b = option(name, what, &s);
    let l = l.clone();
    s.connect_active_notify(move |s| l.change(|o| set(o, s.is_active())));
    if let Some(words) = b.first_child() {
        let c = gtk::GestureClick::new();
        let s = s.downgrade();
        c.connect_released(move |_, _, _, _| {
            if let Some(s) = s.upgrade() {
                s.set_active(!s.is_active());
            }
        });
        words.add_controller(c);
    }
    (b, s)
}

/// An option whose program is not here: Install (reviewed like every app).
fn missing(st: &Rc<Studio>, name: &str, what: &str, app: &'static str) -> gtk::Box {
    let b = gtk::Button::with_label(tr("lo.install"));
    b.add_css_class("ledge");
    let w = Rc::downgrade(st);
    let title = name.to_string();
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            let p = andalus_core::profile::Profile { name: title.clone(), apps: vec![app.to_string()], ..Default::default() };
            st.review(p, title.clone());
        }
    });
    option(name, what, &b)
}

/// The three steps in Steam, in one line where there is room for it, and the picture of them.
fn steps(st: &Rc<Studio>, l: &Rc<Line>) -> gtk::Box {
    let b = adw::WrapBox::new();
    b.add_css_class("line-steps");
    b.set_child_spacing(crate::theme::rem(1.4));
    b.set_line_spacing(crate::theme::rem(0.3));
    b.set_hexpand(true);
    b.set_valign(gtk::Align::Center);
    for (n, k) in ["g7.p1", "g7.p2", "g7.p3"].into_iter().enumerate() {
        let s = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let num = gtk::Label::new(Some(&(n + 1).to_string()));
        num.add_css_class("nth");
        num.set_valign(gtk::Align::Center);
        s.append(&num);
        s.append(&label(tr(k), &["line-step"]));
        b.append(&s);
    }
    let r = gtk::Box::new(gtk::Orientation::Horizontal, crate::theme::rem(1.0));
    r.add_css_class("line-under");
    r.append(&b);
    let see = gtk::Button::with_label(tr("g7.where"));
    see.add_css_class("ledge");
    see.set_valign(gtk::Align::Center);
    let (w, l) = (Rc::downgrade(st), l.clone());
    see.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            super::propwin::open(&st, &l.o.borrow(), "steam");
        }
    });
    r.append(&see);
    r
}

/// The line in its box: monospace, left to right in Arabic too, selectable; Copy beside it.
fn line_box(st: &Rc<Studio>, l: &Rc<Line>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("line-box");
    // (the line begins on the left, whatever the language)
    b.set_direction(gtk::TextDirection::Ltr);
    l.text.set_hexpand(true);
    l.text.set_tooltip_text(Some(tr("lo.order")));
    // (it gets longer with every option: room for three lines, more of them scroll, and what stands
    // under it stays where it is)
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&l.text).hexpand(true).build();
    sc.add_css_class("line-room");
    b.append(&sc);
    let copy = &l.copy;
    copy.set_label(tr("lo.copy"));
    copy.add_css_class("basket-go");
    copy.add_css_class("line-copy");
    copy.set_valign(gtk::Align::Center);
    // (weak: the line holds this button)
    let (w, l) = (Rc::downgrade(st), Rc::downgrade(l));
    copy.connect_clicked(move |c| {
        let (Some(st), Some(l)) = (w.upgrade(), l.upgrade()) else { return };
        c.clipboard().set_text(&launch::compose(&l.o.borrow()));
        st.toast(tr("g7.copied"));
        // the first time, where it goes is shown without being asked for
        if !st.settings.borrow().paste_shown {
            st.settings.borrow_mut().paste_shown = true;
            st.settings.borrow().save();
            super::propwin::open(&st, &l.o.borrow(), "steam");
        }
    });
    b.append(copy);
    b
}

fn options(st: &Rc<Studio>, l: &Rc<Line>, here: &Here) -> Shelf {
    let s = Shelf::new(24.0, 17.0);
    s.set_gaps(1.8, 0.0);
    let sect = |k: &'static str, sub: &str| {
        let h = heading(tr(k));
        h.add_css_class("opt-h");
        h.set_tooltip_text(Some(sub).filter(|x| !x.is_empty()));
        s.put_line(&h);
    };
    sect("g7.line", "");
    if here.mangohud {
        let d = list_of(&[tr("g7.hud_0"), tr("g7.hud_1"), tr("g7.hud_2")]);
        let l2 = l.clone();
        d.connect_selected_notify(move |d| l2.change(|o| o.overlay = [Overlay::Off, Overlay::Number, Overlay::All].get(d.selected() as usize).copied().unwrap_or_default()));
        let hud = option(tr("g7.hud"), tr("g7.hud_d"), &d);
        s.put(&hud);
        let names: Vec<String> = LIMITS.iter().map(|l| if *l == 0 { tr("lo.o_limit_off").to_string() } else { format!("{l} FPS") }).collect();
        let d = list_of(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let l2 = l.clone();
        d.connect_selected_notify(move |d| l2.change(|o| o.limit = LIMITS.get(d.selected() as usize).copied().unwrap_or(0)));
        let limit = option(tr("lo.o_limit"), tr("g7.limit_d"), &d);
        s.put(&limit);
        l.with_mango.borrow_mut().extend([hud.upcast(), limit.upcast()]);
    } else {
        s.put(&missing(st, tr("g7.hud"), tr("g7.hud_d"), "mangohud"));
    }
    if here.game_performance {
        s.put(&switch(l, tr("lo.o_perf"), tr("lo.o_perf_cachy"), false, |o, v| o.perf = if v { "game-performance".into() } else { String::new() }).0);
    } else if here.gamemode {
        s.put(&switch(l, tr("lo.o_perf"), tr("lo.o_perf_gamemode"), false, |o, v| o.perf = if v { "gamemoderun".into() } else { String::new() }).0);
    } else {
        s.put(&missing(st, tr("lo.o_perf"), tr("lo.o_perf_gamemode"), "gamemode"));
    }
    // what needs a newer Proton: said once
    sect("lo.proton", tr("lo.proton_d"));
    let hdr_d = if here.hdr_screen { tr("lo.o_hdr_d") } else { tr("lo.o_hdr_noscreen") };
    // (Proton's Wayland driver has no Steam Input: its overlay cannot reach the window)
    let hdr_d = format!("{hdr_d}. {}", tr("g7.no_input"));
    let (hdr_row, hdr) = switch(l, tr("lo.o_hdr"), &hdr_d, false, |o, v| o.hdr = v);
    s.put(&hdr_row);
    if here.amd {
        s.put(&switch(l, tr("lo.o_fsr4"), tr("g7.fsr4_d"), false, |o, v| o.fsr4 = v).0);
    }
    if here.nvidia {
        s.put(&switch(l, tr("lo.o_dlss"), tr("lo.o_dlss_d"), false, |o, v| o.dlss = v).0);
    }
    s.put(&switch(l, tr("lo.o_wayland"), &format!("{}. {}", tr("lo.o_wayland_d"), tr("g7.no_input")), false, |o, v| o.wayland = v).0);
    s.put(&switch(l, tr("lo.o_fsr1"), &format!("{} · {}", tr("lo.o_fsr1_d"), tr("lo.ge_only")), false, |o, v| o.fsr1 = v).0);
    s.put(&switch(l, tr("lo.o_cache"), &format!("{} · {}", tr("lo.o_cache_d"), tr("lo.cachy_only")), false, |o, v| o.cache = v).0);
    // what only helps a game that has the problem
    sect("lo.repair", "");
    s.put(&switch(l, tr("g7.dll"), tr("g7.dll_d"), false, |o, v| o.dll = v).0);
    s.put(&switch(l, tr("lo.r_ntsync"), tr("lo.r_ntsync_d"), false, |o, v| o.no_ntsync = v).0);
    s.put(&switch(l, tr("lo.r_wined3d"), tr("lo.r_wined3d_d"), false, |o, v| o.wined3d = v).0);
    if here.gamescope && here.screen.is_some() {
        let (row, gs) = switch(l, tr("lo.r_hdr_gs"), tr("lo.r_hdr_gs_d"), false, |o, v| o.gamescope = v);
        s.put(&row);
        // one way to HDR at a time
        let h2 = hdr.clone();
        gs.connect_active_notify(move |g| if g.is_active() { h2.set_active(false) });
        let g2 = gs.downgrade();
        hdr.connect_active_notify(move |h| if let (true, Some(g)) = (h.is_active(), g2.upgrade()) { g.set_active(false) });
    }
    s.put(&switch(l, tr("lo.r_log"), tr("lo.r_log_d"), false, |o, v| o.log = v).0);
    s
}

/// The way into the anti-cheat guide: its first question.
fn anti_cheat(st: &Rc<Studio>) -> gtk::Box {
    let r = room();
    r.append(&heading(tr("games.eac")));
    r.append(&label(tr("games.eac_d"), &["basket-sub"]));
    for (id, k, icon) in [("eac", "eac.q_game_eac", "shield"), ("proton", "eac.q_game_other", "game")] {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.append(&Glyph::new(icon, 22));
        let t = label(tr(k), &["need-title"]);
        t.set_hexpand(true);
        b.append(&t);
        b.append(&Glyph::new("chev", 16));
        let row = gtk::Button::builder().child(&b).build();
        row.add_css_class("way-row");
        row.add_css_class("way-in");
        let w = Rc::downgrade(st);
        row.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                super::eac::play(id);
                st.go("eac");
            }
        });
        r.append(&row);
    }
    r
}

/// Keys as keycaps; read left to right in Arabic too.
pub fn caps(combo: &[&str]) -> gtk::Box {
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

/// MangoHud while one plays: the keys its settings file has on this PC, and the way to its look.
fn overlay(st: &Rc<Studio>, m: &Mango) -> gtk::Box {
    let r = room();
    r.append(&heading(tr("lo.overlay")));
    r.append(&label(tr("g7.keys"), &["basket-sub"]));
    // (a key for one limit only does nothing)
    let acts = [(Act::Toggle, "lo.k_toggle"), (Act::Position, "lo.k_position"), (Act::Limit, "lo.k_limit"), (Act::Log, "lo.k_log"), (Act::Reload, "lo.k_reload")];
    for (i, (act, what)) in acts.into_iter().filter(|(a, _)| *a != Act::Limit || m.limits).enumerate() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("key-row");
        if i == 0 {
            row.add_css_class("none");
        }
        let t = label(tr(what), &[]);
        t.set_hexpand(true);
        row.append(&t);
        let names: Vec<String> = m.keys(act).into_iter().map(launch::key_name).map(|(left, k)| match left {
            Some(true) => trf("g7.key_l", &[&k]),
            Some(false) => trf("g7.key_r", &[&k]),
            None => k,
        }).collect();
        row.append(&caps(&names.iter().map(String::as_str).collect::<Vec<_>>()));
        r.append(&row);
    }
    let b = gtk::Button::with_label(tr("g7.look"));
    b.add_css_class("ledge");
    b.add_css_class("room-end");
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go_at("tweaks", Some("gaming".into()));
        }
    });
    r.append(&b);
    r
}

/// The tabs: the line, whether a game runs at all (pages/library.rs), and the lab where it was
/// turned on (pages/lab.rs). The other pages are made when they are opened.
pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    const NAMES: [&str; 3] = ["line", "library", "lab"];
    let tabs = if st.settings.borrow().lab.on { &["gl.t_line", "gl.t_mine", "lab.tab"][..] } else { &["gl.t_line", "gl.t_mine"] };
    let at = st.take_at();
    let both = gtk::Stack::builder().transition_type(gtk::StackTransitionType::None).build();
    // (the page that is not seen does not make this one higher)
    both.set_vhomogeneous(false);
    let heads: Rc<RefCell<Vec<Rc<Head>>>> = Rc::default();
    let turn: Rc<dyn Fn(usize)> = {
        let (w, stack, heads) = (Rc::downgrade(st), both.downgrade(), Rc::downgrade(&heads));
        Rc::new(move |i| {
            let (Some(st), Some(stack), Some(heads)) = (w.upgrade(), stack.upgrade(), heads.upgrade()) else { return };
            let (Some(h), Some(name)) = (heads.borrow().get(i).cloned(), NAMES.get(i)) else { return };
            if stack.child_by_name(name).is_none() {
                let page = if i == 1 {
                    let again = stack.downgrade();
                    let lit = Rc::downgrade(&heads);
                    let line: Rc<dyn Fn()> = Rc::new(move || {
                        if let (Some(s), Some(h)) = (again.upgrade(), lit.upgrade()) {
                            h.borrow()[0].light(0);
                            s.set_visible_child_name("line");
                        }
                    });
                    super::library::build(&st, &h, line)
                } else {
                    super::lab::build(&st, &h)
                };
                stack.add_named(&page, Some(name));
            }
            h.light(i);
            stack.set_visible_child_name(name);
        })
    };
    for _ in tabs {
        let t = turn.clone();
        heads.borrow_mut().push(Head::new(&tabs.iter().map(|k| (tr(k).to_string(), None)).collect::<Vec<_>>(), move |i| t(i)));
    }
    let first = heads.borrow()[0].clone();
    first.light(0);
    both.add_named(&line_page(st, &first, at.clone()), Some("line"));
    st.keep(heads);
    if let Some(i) = NAMES.iter().position(|n| at.as_deref() == Some(*n)).filter(|i| *i > 0) {
        turn(i);
    }
    both.upcast()
}

fn line_page(st: &Rc<Studio>, head: &Rc<Head>, at: Option<String>) -> gtk::Widget {
    let page = Areas::new(GAP, plan);
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.add_css_class("games");
    head.say(tr("g7.w_head"), tr("g7.w_sub"));
    c.append(&head.root);
    let spin = widgets::spinner_box(tr("common.looking"));
    c.append(&spin);
    page.put("c", &c);
    page.put("e", &anti_cheat(st));
    let w = super::scrolls(&page);
    let st2 = st.clone();
    st.spawn(async move {
        let here = crate::engine::bg(launch::probe).await;
        c.remove(&spin);
        let text = label("", &["lo-cmd"]);
        text.set_selectable(true);
        text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        text.set_xalign(0.0);
        text.set_direction(gtk::TextDirection::Ltr);
        // (nothing is chosen at first: most games need nothing)
        let mut first = Opts { hdr_wsi: launch::wants_hdr_wsi(&here), mango: here.mango.clone(), screen: here.screen, ..Default::default() };
        // "where", "where-heroic", "where-lutris": the picture of where it goes, with an example
        let shown = at.as_deref().and_then(|a| a.strip_prefix("where")).map(|w| w.trim_start_matches('-').to_string());
        if shown.is_some() {
            first.overlay = Overlay::All;
            first.limit = 60;
        }
        let l = Rc::new(Line { o: RefCell::new(first), text, copy: gtk::Button::new(), with_mango: RefCell::default() });
        l.change(|_| {});
        c.append(&line_box(&st2, &l));
        c.append(&steps(&st2, &l));
        c.append(&options(&st2, &l, &here));
        if here.mangohud {
            let k = overlay(&st2, &here.mango);
            k.set_valign(gtk::Align::Start);
            page.put("k", &k);
        }
        if let Some(w) = shown {
            super::propwin::open(&st2, &l.o.borrow(), if w.is_empty() { "steam" } else { &w });
        }
    });
    w
}
