//! What stands beside the desktop in small: the settings of each part of the look. What one tells
//! apart by its picture is a card (looked at first); what a word says is a row that works by itself.
//! What is hard to tell from another, or only for those who know it, is folded, and never while it
//! is the one in use, waits, or was looked for.
use super::{name_of, same, side, why_not, OptionCard, Picks, Ui};
use crate::engine::{Ctx, TState};
use crate::i18n::{lang, tr, trf};
use crate::kit::{self, group, setting_choice, setting_row, Amount, Choice, Group, Sign, To};
use crate::lookdata::LOGIN_MATCH;
use crate::order::Part;
use crate::pic::Pic;
use crate::shelf::{Card, Shelf};
use crate::studio::Studio;
use crate::{mock, now, widgets};
use andalus_core::tweaks::Tweak;
use gtk::prelude::*;
use std::rc::Rc;

/// Folded, by group (what a group has and is in no list here is folded, too).
const FOLDED: [(&str, &[&str]); 9] = [
    ("colors", &["darkly", "klassy-dark", "nord"]),
    ("button-layout", &["windows-plain"]),
    ("window-switcher", &["sidebar", "flip"]),
    ("icons", &["win11", "fluent", "qogir", "colloid"]),
    ("cursor", &["bibata-original", "capitaine", "adwaita"]),
    ("ui-font", &["adwaita"]),
    ("arabic-font", &["vazirmatn", "cairo", "tajawal"]),
    ("login-screen", &["breeze"]),
    ("terminal-theme", &["adwaita", "tokyonight"]),
];

fn is_folded(group: &str, id: &str) -> bool {
    // ("look-icons-win11": what follows the second hyphen)
    FOLDED.iter().find(|f| f.0 == group).is_some_and(|f| id.splitn(3, '-').nth(2).is_some_and(|x| f.1.contains(&x)))
}

/// What the desktop shows for a part nothing was chosen in yet.
pub(super) fn first(part: &str) -> &'static str {
    match part {
        "taskbar" => "taskbar-style",
        "windows-look" => "button-layout",
        "icons" => "icons",
        "fonts" => "ui-font",
        "inside" => "app-style",
        "login" => "login-screen",
        _ => "",
    }
}

/// How things are, in the heading's words.
pub(super) fn heading(ui: &Ui, st: &Studio) -> (String, String) {
    let name = |g: &str| ui.now(g).and_then(|id| ui.ctx.tweak(&id).map(name_of)).unwrap_or_else(|| tr("lk7.by_hand").into());
    let part = ui.open.get().id;
    let title = match part {
        "colors" => {
            let light = ui.now("colors").and_then(|id| ui.ctx.tweak(&id)).and_then(|t| mock::value(Some(t), "scheme")).or_else(|| ui.lc().currents.get("colors").and_then(|c| c.value.clone())).is_some_and(|s| crate::desktop::is_bright(&ui.lc(), &s));
            let how = tr(if light { "lk7.light" } else { "lk7.dark" });
            match ui.looks().into_iter().find(|p| ui.is_used(&ui.options(st, &p.id))) {
                Some(p) => trf("lk7.h_look", &[&how, &super::look_name(p)]),
                None => trf("lk7.h_own", &[&how]),
            }
        }
        "taskbar" if !has_bar(ui) && !ui.lc().plasma => tr("lk7.h_bar_not").into(),
        "taskbar" if !has_bar(ui) => tr(if ui.brings() { "lk7.h_bar_wait" } else { "lk7.h_bar_kde" }).into(),
        "taskbar" if ui.now("taskbar-style").is_none() => tr("lk7.h_bar_own").into(),
        "taskbar" => trf("lk7.h_bar", &[&name("taskbar-style")]),
        "windows-look" if !ui.lc().currents.contains_key("klassy-style") => trf("lk7.h_wins1", &[&name("button-layout")]),
        "windows-look" => {
            let how = if ui.now("decoration").as_deref() == Some("look-deco-breeze") { name("decoration") } else { name("klassy-style") };
            trf("lk7.h_wins", &[&name("button-layout"), &how])
        }
        "icons" => trf("lk7.h_icons", &[&name("icons"), &name("cursor")]),
        "fonts" => trf("lk7.h_text", &[&size_word(ui), &name("ui-font")]),
        "access" => tr("lk7.h_access").into(),
        "inside" => trf("lk7.h_inside", &[&name("app-style")]),
        _ => tr(match ui.now("login-screen").as_deref() {
            Some(LOGIN_MATCH) => "lk7.h_login_match",
            Some("look-login-breeze") => "lk7.h_login_other",
            _ => "lk7.h_login_stock",
        })
        .into(),
    };
    let sub = match part {
        "colors" => "lk7.h_look_d",
        "taskbar" if !has_bar(ui) && !ui.lc().plasma => "lk7.h_bar_not_d",
        "taskbar" if !has_bar(ui) => if ui.brings() { "lk7.h_bar_wait_d" } else { "lk7.h_bar_kde_d" },
        "taskbar" if ui.now("taskbar-style").is_none() => "lk7.h_bar_own_d",
        "taskbar" => "lk7.h_bar_d",
        "windows-look" => "lk7.h_wins_d",
        "icons" => "lk7.h_icons_d",
        "fonts" => "lk7.h_text_d",
        "access" => "lk7.h_access_d",
        "inside" => "lk7.h_inside_d",
        _ => "lk7.h_login_d",
    };
    (title, tr(sub).into())
}

/// Is the taskbar of Andalus here?
pub(super) fn has_bar(ui: &Ui) -> bool {
    ui.lc().look.options("taskbar-style", &ui.ctx.tweaks).iter().any(|t| !matches!(ui.ctx.state(&t.id), TState::Unavailable(_)))
}

fn size_word(ui: &Ui) -> String {
    match ui.now("ui-font-size").and_then(|id| ui.ctx.tweak(&id)) {
        Some(t) => name_of(t),
        None => ui.lc().currents.get("ui-font-size").and_then(|c| c.value.clone()).filter(|v| !v.is_empty()).map_or_else(|| tr("lk7.by_hand").into(), |v| trf("lk7.t_pt", &[&v])),
    }
}

/// How wide a card likes to be, and the least (rem).
type Wide = (f64, f64);
const SMALL: Wide = (9.5, 6.4);
const LARGE: Wide = (13.0, 9.0);

/// A shelf whose lines are even. (In a small window the cards are smaller, so that a whole question is
/// seen at once.)
fn even_shelf((wide, least): Wide) -> Shelf {
    let small = crate::theme::width() == crate::theme::Width::Small;
    let s = if small { Shelf::new(wide.min(7.0), least.min(5.6)) } else { Shelf::new(wide, least) };
    s.set_even();
    s
}

struct Make<'a> {
    ui: &'a Rc<Ui>,
    st: &'a Rc<Studio>,
    at: Option<&'a str>,
}

pub(super) fn fill(ui: &Rc<Ui>, st: &Rc<Studio>, p: &'static Part, at: Option<&str>) {
    let m = Make { ui, st, at };
    match p.id {
        "colors" => m.overall(p),
        "taskbar" => m.taskbar(p),
        "windows-look" => m.windows(p),
        "icons" => m.icons(p),
        "fonts" => m.text(),
        "access" => m.easier(p),
        "inside" => m.inside(p),
        _ => m.sign_in(),
    }
}

impl Make<'_> {
    fn put(&self, g: &Group) {
        self.ui.rooms.append(&g.root);
    }

    fn ctx(&self) -> &Rc<Ctx> {
        &self.ui.ctx
    }

    /// Is this group part of this desktop?
    fn there(&self, g: &str) -> bool {
        let lc = self.ui.lc();
        lc.look.choice(g).is_some_and(|c| andalus_core::look::shown(&c.desktops, lc.plasma))
    }

    /// The options of a group on this desktop; a day and its night are one.
    fn options(&self, g: &str) -> Vec<Tweak> {
        let lc = self.ui.lc();
        let light = self.ui.light(self.st);
        let all: Vec<&Tweak> = if self.there(g) { lc.look.options(g, &self.ctx().tweaks).into_iter().filter(|t| andalus_core::look::shown(&t.desktops, lc.plasma)).collect() } else { vec![] };
        let mut v: Vec<Tweak> = vec![];
        for t in &all {
            if !v.iter().any(|x| same(&x.id, &t.id)) {
                v.push(all.iter().find(|x| x.id == side(&t.id, light)).unwrap_or(t).to_owned().clone());
            }
        }
        v
    }

    /// The one in use, one that waits, or the one that was looked for: never folded away.
    fn matters(&self, g: &str, id: &str) -> bool {
        let is = |x: Option<&str>| x.is_some_and(|x| same(x, id));
        is(self.ui.now(g).as_deref()) || is(self.st.waiting.borrow().look.get(g).map(String::as_str)) || is(self.at)
    }

    fn card(&self, picks: Picks, shown: &Tweak, wide: bool) -> Card {
        let ui = self.ui;
        let face = gtk::Button::new();
        let pic = Pic::free(Box::new(|_, _, _, _| {}), 92.0);
        pic.show(mock::option(&ui.lc(), shown, &self.ctx().tweaks));
        let card = Card::new(&face, &pic, &name_of(shown), None);
        let tip = shown.description_in(lang());
        face.set_tooltip_text(Some(tip).filter(|d| !d.is_empty()));
        if let Some(why) = picks.iter().filter_map(|(_, id)| self.ctx().tweak(id)).find_map(|t| why_not(self.ctx(), t)) {
            card.set_sensitive(false);
            face.set_tooltip_text(Some(&why));
        }
        card.in_words(false, "kit.waiting");
        if !wide {
            card.one_line();
        }
        card.set_widget_name(&kit::at_name(&picks[0].1));
        let (u, p) = (Rc::downgrade(ui), picks.clone());
        face.connect_clicked(move |_| {
            if let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                // (the half for the day or the night, as it is now)
                let light = u.light(&st);
                u.press(&p.iter().map(|(g, id)| (g.clone(), side(id, light).to_string())).collect());
            }
        });
        ui.cards.borrow_mut().push(OptionCard { picks, card: card.clone(), pic });
        card
    }

    /// Cards of these options, and how many there are.
    fn shelf(&self, g: &str, options: &[Tweak], (wide, least): Wide) -> Shelf {
        let s = even_shelf((wide, least));
        s.set_gaps(0.7, 0.7);
        for t in options {
            s.put(&self.card(vec![(g.to_string(), t.id.clone())], t, true));
        }
        s
    }

    /// The options of a group as cards in `room`, the lesser ones folded under them.
    fn cards(&self, room: &Group, g: &str, more: &str, wide: Wide) {
        let (less, main): (Vec<Tweak>, Vec<Tweak>) = self.options(g).into_iter().partition(|t| is_folded(g, &t.id) && !self.matters(g, &t.id));
        if main.is_empty() {
            return;
        }
        self.by_hand(room, g);
        room.add_free(&self.shelf(g, &main, wide));
        if !less.is_empty() {
            let says = less.iter().map(name_of).collect::<Vec<_>>().join(if crate::i18n::is_arabic() { "، " } else { ", " });
            // (one alone is called by its name)
            let (more, says) = if less.len() == 1 { (says.as_str(), "") } else { (more, says.as_str()) };
            room.fold(more, says).add(&free(&self.shelf(g, &less, wide)));
        }
    }

    /// What is set is none of ours: say what it is.
    fn by_hand(&self, room: &Group, g: &str) {
        let v = self.ui.lc().currents.get(g).and_then(|c| c.value.clone()).filter(|v| !v.is_empty());
        if let (None, Some(v)) = (self.ui.now(g), v) {
            room.add(&kit::fact_row(tr("kit.in_use"), &widgets::value_name(&v)).row);
        }
    }

    /// A choice in words: it works by itself where it can.
    fn choice(&self, g: &'static str, make: impl FnOnce(&[(String, String)], &str) -> Choice) -> Option<Rc<Choice>> {
        let all = self.options(g);
        if all.is_empty() {
            return None;
        }
        let words: Vec<(String, String)> = all.iter().map(|t| (t.id.clone(), name_of(t))).collect();
        let c = make(&words, "");
        let ids: Vec<&str> = words.iter().map(|w| w.0.as_str()).collect();
        let c = setting_choice(self.st, c, &ids);
        let u = Rc::downgrade(self.ui);
        c.choice.on_change(move |id| {
            if let Some(u) = u.upgrade() {
                u.about_group(g, id);
            }
        });
        if let Some(r) = c.choice.row() {
            r.set_widget_name(&kit::at_name(g));
        }
        for t in &all {
            if let Some(why) = why_not(self.ctx(), t) {
                c.choice.enable(&t.id, false, &why);
            }
        }
        let u = Rc::downgrade(self.ui);
        let c2 = c.clone();
        let show: Rc<dyn Fn()> = Rc::new(move || {
            c2.sync();
            // (nothing is set: what the desktop does then)
            if let Some(id) = u.upgrade().filter(|_| c2.choice.now().is_empty()).and_then(|u| u.now(g)) {
                c2.choice.set(&id);
            }
        });
        show();
        let s = Rc::downgrade(&show);
        now::listen(self.st, c.choice.widget(), move || {
            if let Some(s) = s.upgrade() {
                s();
            }
        });
        self.ui.rows.borrow_mut().push(show);
        Some(c.choice)
    }

    fn segments(&self, room: &impl Room, g: &'static str, name: &str) -> Option<Rc<Choice>> {
        let c = self.choice(g, |w, now| kit::seg_row(name, "", &w.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), now))?;
        room.row(c.widget());
        Some(c)
    }

    fn list(&self, room: &impl Room, g: &'static str, name: &str) -> Option<kit::Row> {
        let c = self.choice(g, |w, now| kit::list_row(name, "", w.to_vec(), now))?;
        room.row(c.widget());
        c.row().cloned()
    }

    /// Settings of ours that belong here.
    fn settings(&self, room: &impl Room, ids: &[&str]) {
        for r in ids.iter().filter_map(|id| setting_row(self.st, id)) {
            room.row(r.row().upcast_ref());
            self.ui.rows.borrow_mut().push(Rc::new(move || r.sync()));
        }
    }

    fn link(&self, sign: &'static str, name: &str, what: &str, to: To) -> gtk::Button {
        kit::link_row(self.st, Sign::Glyph(sign), name, what, to)
    }

    fn links(&self, all: &[gtk::Button]) {
        self.ui.rooms.append(&kit::links("", all));
    }

    // ------------------------------------------------------------------------------ the parts

    fn overall(&self, p: &Part) {
        let (ui, st) = (self.ui, self.st);
        let g = group("", "");
        // (in a small window it is beside the desktop: see `lay_out`)
        let colors = self.there("colors");
        if colors {
            let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
            g.add(&slot);
            ui.slot.replace(Some(slot));
        }
        if colors && kde_turns() {
            g.add(&self.link("moon", tr("lk7.turn_kde_link"), "", To::Kde("kcm_lookandfeel")));
        }
        let pic = crate::desktop::wall_card(&ui.lc(), ui.light(st)).sized(5.6, 3.5);
        pic.add_css_class("look-wall");
        let (u, wall, day) = (Rc::downgrade(ui), pic.clone(), std::cell::Cell::new(ui.light(st)));
        ui.rows.borrow_mut().push(Rc::new(move || {
            let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
            let light = u.light(&st);
            if day.replace(light) != light {
                wall.show(crate::desktop::wall_card(&u.lc(), light));
            }
        }));
        let studio = self.ctx().studio;
        g.add(&kit::link_row(st, Sign::Pic(pic.upcast()), tr("lk7.wall"), tr(if studio { "lk7.wall_d" } else { "lk7.wall_kde" }), if studio { To::App("andalus-desktop") } else { To::Kde("kcm_wallpaper") }));
        g.add(&self.link("page", tr("lk7.size"), &size_word(ui), To::Page("center-look", Some("ui-font-size"))));
        self.put(&g);
        let g = group(tr("lk7.colors"), tr("lk7.colors_d"));
        self.cards(&g, "colors", tr("lk7.more_colors"), SMALL);
        if colors {
            self.put(&g);
        }
        let g = group(tr("lk7.whole"), "");
        self.settings(&g, &p.tweaks[..1]);
        let f = g.fold(tr("lk7.whole_more"), tr("lk7.whole_more_d"));
        self.settings(&f, &p.tweaks[1..]);
        self.put(&g);
    }

    fn taskbar(&self, p: &Part) {
        let here = has_bar(self.ui);
        if !here {
            if self.ui.lc().plasma {
                self.which_bar();
            }
        } else {
            let g = group(tr("lk7.bar_style"), tr("lk7.bar_larger"));
            self.cards(&g, "taskbar-style", "", LARGE);
            self.put(&g);
            let g = group(tr("lk7.bar_rest"), "");
            self.list(&g, "taskbar-position", tr("lk7.bar_place"));
            self.segments(&g, "taskbar-visibility", tr("lk7.bar_room"));
            self.segments(&g, "taskbar-size", tr("lk7.bar_size"));
            self.put(&g);
        }
        // (what makes up the taskbar is no question of its own: it is behind the first one)
        let own = |id: &&str| matches!(*id, "noctalia-shell" | "desktop-menu");
        let g = group(tr("lk7.menus"), "");
        self.settings(&g, &p.tweaks.iter().copied().filter(|t| !own(t)).collect::<Vec<_>>());
        if self.ui.lc().plasma {
            let f = g.fold(tr("lk7.bar_parts"), tr("lk7.bar_parts_d"));
            self.settings(&f, &p.tweaks.iter().copied().filter(own).collect::<Vec<_>>());
        }
        self.put(&g);
        if here {
            self.links(&[self.link("undo", tr("lk7.bar_back"), tr("lk7.bar_back_d"), To::Page("history", None))]);
        }
    }

    /// The first question where Andalus' taskbar is not set up: which one?
    fn which_bar(&self) {
        let ui = self.ui;
        let g = group(tr("lk7.bar_which"), "");
        let s = Shelf::new(LARGE.0, LARGE.1);
        s.set_gaps(0.7, 0.7);
        let lc = ui.lc();
        let Some(glass) = self.ctx().tweak("look-bar-glass-pill") else { return };
        let mut both = vec![];
        for (id, name, pic) in [("bar-plasma", tr("lk7.bar_plasma"), crate::desktop::plasma_bar(&lc)), ("bar-andalus", tr("lk7.bar_andalus"), crate::desktop::option_card(&lc, glass, &self.ctx().tweaks))] {
            let face = gtk::Button::new();
            let card = Card::new(&face, &pic, name, None);
            card.in_words(false, "kit.waiting");
            card.set_widget_name(&kit::at_name(id));
            let (u, andalus) = (Rc::downgrade(ui), id == "bar-andalus");
            face.connect_clicked(move |_| {
                let Some(u) = u.upgrade() else { return };
                if andalus {
                    u.press(&vec![("taskbar-style".into(), "look-bar-glass-pill".into())]);
                } else {
                    u.end_look();
                }
            });
            s.put(&card);
            both.push(card);
        }
        let u = Rc::downgrade(ui);
        ui.rows.borrow_mut().push(Rc::new(move || {
            if let Some(u) = u.upgrade() {
                both[0].stands(true, false, false);
                both[1].stands(false, u.brings(), !u.tried.borrow().is_empty());
            }
        }));
        g.add_free(&s);
        self.put(&g);
    }

    fn windows(&self, p: &Part) {
        if self.there("button-layout") {
            let g = group(tr("lk7.w_which"), tr("lk7.w_which_d"));
            self.cards(&g, "button-layout", tr("lk7.more_buttons"), LARGE);
            self.settings(&g, p.tweaks);
            self.put(&g);
        }
        if self.there("klassy-style") {
            let g = group(tr("lk7.w_how"), "");
            self.by_hand(&g, "decoration");
            let s = even_shelf(LARGE);
            s.set_gaps(0.7, 0.7);
            // (three are drawn by Klassy, one by Plasma itself: two groups, one question)
            for t in self.options("klassy-style") {
                s.put(&self.card(vec![("decoration".into(), "look-deco-klassy".into()), ("klassy-style".into(), t.id.clone())], &t, true));
            }
            for t in self.options("decoration").iter().filter(|t| t.id != "look-deco-klassy") {
                s.put(&self.card(vec![("decoration".into(), t.id.clone())], t, true));
            }
            g.add_free(&s);
            self.put(&g);
        }
        if self.there("window-switcher") {
            let g = group(tr("lk7.w_tab"), tr("lk7.w_tab_d"));
            self.cards(&g, "window-switcher", tr("lk7.more_tab"), LARGE);
            self.segments(&g, "switcher-windows", tr("lk7.w_scope"));
            self.put(&g);
        }
        let g = group(tr("lk7.w_move"), "");
        self.segments(&g, "translucency", tr("lk7.w_blur"));
        if let Some(c) = self.segments(&g, "minimize-animation", tr("lk7.w_min")) {
            let u = Rc::downgrade(self.ui);
            self.ui.rows.borrow_mut().push(Rc::new(move || {
                if let (Some(u), Some(r)) = (u.upgrade(), c.row()) {
                    // (still to be chosen: it is there when the motion is)
                    r.set_what(if matches!(u.ctx.state("less-motion"), TState::Applied) { tr("lk7.w_still") } else { "" });
                }
            }));
        }
        if self.there("titlebar-height") {
            let f = g.fold(tr("lk7.w_rare"), tr("lk7.w_rare_d"));
            if let Some(c) = self.segments(&f, "titlebar-height", tr("lk7.w_height")) {
                let u = Rc::downgrade(self.ui);
                self.ui.rows.borrow_mut().push(Rc::new(move || {
                    if let (Some(u), Some(r)) = (u.upgrade(), c.row()) {
                        r.why_not((u.now("decoration").as_deref() == Some("look-deco-breeze")).then(|| tr("lk7.w_height_no")));
                    }
                }));
            }
            self.segments(&f, "switcher-highlight", tr("lk7.w_front"));
        }
        if self.there("translucency") {
            self.put(&g);
        }
        let term = self.link("window", tr("lk7.to_term"), "", To::Page("center-look", Some("terminal-opacity")));
        if self.ui.lc().plasma {
            self.links(&[term, self.link("gear", tr("lk7.w_kde"), "", To::Kde("kcm_kwindecoration"))]);
        } else {
            self.links(&[term]);
        }
    }

    fn icons(&self, p: &Part) {
        let g = group(tr("lk7.i_icons"), "");
        self.cards(&g, "icons", tr("lk7.i_more"), LARGE);
        self.put(&g);
        let g = group(tr("lk7.i_pointer"), "");
        self.segments(&g, "cursor-size", tr("lk7.p_size"));
        self.cards(&g, "cursor", tr("lk7.i_more_p"), SMALL);
        self.put(&g);
        let g = group(tr("lk7.i_apps"), "");
        self.settings(&g, p.tweaks);
        self.put(&g);
    }

    fn text(&self) {
        let ui = self.ui;
        let g = group(tr("lk7.size"), "");
        self.size(&g);
        g.add(&self.link("look", tr("lk7.t_all"), tr("lk7.t_all_d"), To::Page("devices", Some("screens"))));
        self.put(&g);
        let menus = || {
            let g = group(tr("lk7.t_menus"), "");
            self.cards(&g, "ui-font", tr("lk7.t_more"), LARGE);
            let now = ui.now("mono-font").and_then(|id| self.ctx().tweak(&id).map(name_of)).unwrap_or_default();
            let code = self.options("mono-font");
            if !code.is_empty() {
                g.fold(tr("lk7.t_code"), &now).add(&free(&self.shelf("mono-font", &code, LARGE)));
            }
            self.put(&g);
        };
        let arabic = || {
            let g = group(tr("lk7.t_arabic"), "");
            self.cards(&g, "arabic-font", tr("lk7.t_more_ar"), LARGE);
            self.put(&g);
        };
        if crate::i18n::is_arabic() {
            arabic();
            menus();
        } else {
            menus();
            arabic();
        }
    }

    /// The size of the text: a line that has it, and a slider over the sizes there are.
    fn size(&self, g: &Group) {
        let ui = self.ui;
        let mut all: Vec<(f64, String, String)> = self.options("ui-font-size").iter().filter_map(|t| Some((mock::value(Some(t), "size")?.parse().ok()?, t.id.clone(), name_of(t)))).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        if all.is_empty() {
            return;
        }
        let all: Rc<[(f64, String, String)]> = all.into();
        let sample = widgets::label(tr("lk7.t_sample"), &["look-sample"]);
        // (points as the desktop counts them, whatever size this window is drawn in)
        let draw = {
            let (l, u) = (sample.downgrade(), Rc::downgrade(ui));
            move |pt: f64| {
                let (Some(l), Some(u)) = (l.upgrade(), u.upgrade()) else { return };
                let dpi = gtk::Settings::default().map_or(96.0, |s| f64::from(s.gtk_xft_dpi()) / 1024.0);
                let dpi = if dpi > 30.0 { dpi } else { 96.0 };
                let mut f = gtk::pango::FontDescription::new();
                f.set_family(&crate::preview::ui_family(&u.lc(), &u.ctx.tweaks));
                f.set_absolute_size(pt * dpi / 72.0 * f64::from(gtk::pango::SCALE));
                let a = gtk::pango::AttrList::new();
                a.insert(gtk::pango::AttrFontDesc::new(&f));
                l.set_attributes(Some(&a));
            }
        };
        // (its place is as high as the largest)
        draw(all.last().map_or(14.0, |x| x.0));
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("look-sample-room");
        sample.set_vexpand(true);
        sample.set_valign(gtk::Align::Center);
        b.append(&sample);
        b.append(&widgets::label(tr("lk7.t_real"), &["group-note"]));
        b.set_size_request(-1, sample.measure(gtk::Orientation::Vertical, -1).1 + crate::theme::rem(2.6));
        g.add_free(&b);
        let most = (all.len() - 1) as f64;
        let a2 = all.clone();
        let s = kit::slide_row(Sign::None, tr("lk7.size"), Amount::new(0.0, most, 1.0), ("", ""), 1.0, move |v| a2.get(v as usize).map_or(String::new(), |x| x.2.clone()));
        s.row.set_widget_name(&kit::at_name("ui-font-size"));
        let (a2, d2) = (all.clone(), draw.clone());
        s.on_move(move |v| {
            if let Some(x) = a2.get(v as usize) {
                d2(x.0);
            }
        });
        let (a2, u) = (all.clone(), Rc::downgrade(ui));
        s.on_rest(move |v| {
            let (Some(u), Some(x)) = (u.upgrade(), a2.get(v as usize)) else { return };
            let Some(st) = u.st.upgrade() else { return };
            u.about_group("ui-font-size", &x.1);
            if now::can_be_now(&st, &x.1) { now::do_now(&st, std::slice::from_ref(&x.1), true) } else { u.choose([("ui-font-size", x.1.as_str())]) }
        });
        g.add(&s.row);
        let u = Rc::downgrade(ui);
        ui.rows.borrow_mut().push(Rc::new(move || {
            let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
            let own = u.kept(&st, "ui-font-size").map(|t| t.id.clone());
            let at = own.as_ref().and_then(|id| all.iter().position(|x| x.1 == *id));
            let by_hand = u.lc().currents.get("ui-font-size").and_then(|c| c.value.clone()).and_then(|v| v.parse::<f64>().ok());
            // (a size of one's own: the nearest step, and what it is)
            let near = |v: f64| all.iter().enumerate().min_by(|a, b| (a.1 .0 - v).abs().total_cmp(&(b.1 .0 - v).abs())).map(|x| x.0);
            let i = at.or_else(|| by_hand.and_then(near)).unwrap_or(1.min(all.len() - 1));
            let pt = if at.is_some() { all[i].0 } else { by_hand.unwrap_or(all[i].0) };
            s.set(i as f64);
            s.row.set_what(&if at.is_some() { trf("lk7.t_pt", &[&pt]) } else { format!("{}: {}", tr("lk7.by_hand"), trf("lk7.t_pt", &[&pt])) });
            draw(pt);
        }));
    }

    fn easier(&self, p: &Part) {
        let has = |id: &str| p.tweaks.contains(&id);
        let g = group(tr("lk7.a_see"), "");
        g.add(&self.link("page", tr("lk7.size"), &size_word(self.ui), To::Page("center-look", Some("ui-font-size"))));
        if let Some(r) = self.list(&g, "colour-help", tr("lk7.a_colour")) {
            r.with_sign(Sign::Glyph("look"));
        }
        if let Some((near, back)) = zoom_keys() {
            let r = kit::Row::new(Sign::Glyph("find"), tr("lk7.a_zoom"), "");
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            for k in [near, back] {
                b.append(&widgets::label(&widgets::ltr(&k), &["look-key"]));
            }
            r.end(&b);
            g.add(&r);
        }
        self.settings(&g, &["less-motion"]);
        self.put(&g);
        let g = group(tr("lk7.a_point"), "");
        let size = self.ui.now("cursor-size").and_then(|id| self.ctx().tweak(&id).map(name_of)).unwrap_or_else(|| tr("lk7.by_hand").into());
        g.add(&self.link("mouse", tr("lk7.p_size"), &size, To::Page("center-look", Some("cursor-size"))));
        self.settings(&g, &["find-pointer", "slow-double-click"]);
        self.put(&g);
        let g = group(tr("lk7.a_type"), "");
        self.settings(&g, &["sticky-keys"]);
        // (a new one, until it has a place above)
        self.settings(&g, &p.tweaks.iter().copied().filter(|t| has(t) && !["less-motion", "find-pointer", "slow-double-click", "sticky-keys"].contains(t)).collect::<Vec<_>>());
        g.add(&self.link("info", tr("lk7.a_more"), "", To::Kde("kcm_access")));
        self.put(&g);
    }

    /// One of the folds of a part whose settings few people need.
    fn door(&self, g: &Group, name: &str, what: &str, tech: &str, groups: &[&str]) -> kit::Fold {
        let f = g.fold(name, what);
        f.row.tech(tech);
        if self.at.is_some_and(|a| groups.contains(&a)) {
            f.open(true);
        }
        f
    }

    fn inside(&self, p: &Part) {
        let g = group("", "");
        let sub = |f: &kit::Fold, name: &str, grp: &str, wide| {
            let all = self.options(grp);
            if all.is_empty() {
                return;
            }
            if !name.is_empty() {
                let h = widgets::label(name, &["k-h", "look-in"]);
                h.set_accessible_role(gtk::AccessibleRole::Heading);
                f.add(&h);
            }
            f.add(&free(&self.shelf(grp, &all, wide)));
        };
        if self.there("app-style") {
            let f = self.door(&g, tr("lk7.n_kde"), tr("lk7.n_kde_d"), tr("lk7.x_app"), &["app-style", "kvantum-theme"]);
            sub(&f, "", "app-style", LARGE);
            let on = |g: &str, id: &str| self.matters(g, id);
            if on("app-style", "look-style-kvantum") || self.at.is_some_and(|a| a.contains("kvantum")) {
                sub(&f, tr("lk7.n_kvantum"), "kvantum-theme", LARGE);
            }
        }
        if self.there("plasma-style") {
            let f = self.door(&g, tr("lk7.n_panels"), tr("lk7.n_panels_d"), tr("lk7.x_plasma"), &["plasma-style"]);
            sub(&f, "", "plasma-style", LARGE);
        }
        let f = self.door(&g, tr("lk7.n_other"), tr("lk7.n_other_d"), tr("lk7.x_gtk"), &["gtk-theme"]);
        sub(&f, "", "gtk-theme", LARGE);
        let f = self.door(&g, tr("lk7.n_term"), tr("lk7.n_term_d"), "Ghostty, Konsole", &["terminal-opacity", "terminal-padding", "terminal-theme", "konsole-profile", "fastfetch"]);
        self.segments(&f, "terminal-opacity", tr("lk7.n_glass"));
        self.segments(&f, "terminal-padding", tr("lk7.n_room"));
        sub(&f, tr("lk7.n_ghostty"), "terminal-theme", SMALL);
        if self.is_there("konsole", "konsole-profile") {
            sub(&f, tr("lk7.n_konsole"), "konsole-profile", SMALL);
        }
        if self.is_there("fastfetch", "fastfetch") {
            sub(&f, tr("lk7.n_fetch"), "fastfetch", LARGE);
        }
        self.settings(&f, &["desktop-dotfiles"]);
        let f = self.door(&g, tr("lk7.n_files"), tr("lk7.n_files_d"), "", &["file-manager"]);
        sub(&f, "", "file-manager", LARGE);
        self.settings(&f, &p.tweaks.iter().copied().filter(|t| *t != "desktop-dotfiles").collect::<Vec<_>>());
        self.put(&g);
    }

    /// Is the program there, or was its setting looked for?
    fn is_there(&self, program: &str, g: &str) -> bool {
        andalus_core::system::have(program) || self.options(g).iter().any(|t| self.at == Some(t.id.as_str())) || self.at == Some(g)
    }

    fn sign_in(&self) {
        let g = group(tr("lk7.l_in"), tr("lk7.l_pass"));
        let r = kit::Row::new(Sign::Glyph("info"), tr("lk7.l_old"), tr("lk7.l_old_d"));
        let b = kit::small_button(tr("lk7.l_new"));
        r.end(&b);
        let u = Rc::downgrade(self.ui);
        b.connect_clicked(move |_| {
            if let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                st.waiting.borrow_mut().look.insert("login-screen".into(), LOGIN_MATCH.into());
                u.sync();
            }
        });
        g.add(&r);
        let u = Rc::downgrade(self.ui);
        self.ui.rows.borrow_mut().push(Rc::new(move || {
            if let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                r.set_visible(u.again("login-screen"));
                b.set_sensitive(!st.waiting.borrow().look.contains_key("login-screen"));
            }
        }));
        self.cards(&g, "login-screen", tr("lk7.more_tab"), LARGE);
        self.put(&g);
        let g = group(tr("lk7.l_start"), tr("lk7.l_pass"));
        self.cards(&g, "boot-splash", "", LARGE);
        self.put(&g);
        if self.there("splash") {
            let g = group(tr("lk7.l_after"), "");
            self.cards(&g, "splash", "", LARGE);
            self.put(&g);
        }
    }
}

/// Light or dark, and what it does.
pub(super) fn light_or_dark(ui: &Rc<Ui>) -> (gtk::Widget, Rc<dyn Fn()>) {
    let c = Rc::new(kit::seg_row(tr("lk7.lightdark"), "", &[("light", tr("lk7.light")), ("dark", tr("lk7.dark"))], ""));
    c.widget().set_widget_name(&kit::at_name("light-dark"));
    let u = Rc::downgrade(ui);
    c.on_change(move |id| {
        if let Some(u) = u.upgrade() {
            u.turn_to(id == "light");
        }
    });
    let (u, w, kde) = (Rc::downgrade(ui), c.widget().clone(), kde_turns());
    let show = move || {
        let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
        let light = u.light(&st);
        c.set(if light { "light" } else { "dark" });
        let why = u.turned(&st, !light).is_none().then(|| trf("lk7.one_side", &[&u.shown(&st, "colors").map_or_else(|| tr("lk7.by_hand").into(), name_of)]));
        // (KDE would turn it back at its next hour: two programs, one switch)
        let why = if kde { Some(tr("lk7.turn_kde").to_string()) } else { why };
        for (id, l) in [("light", true), ("dark", false)] {
            c.enable(id, l == light || why.is_none(), why.as_deref().unwrap_or(""));
        }
        // what a press does, before it is pressed
        if let Some(r) = c.row() {
            let new = u.turned(&st, !light).unwrap_or_default();
            let at_once = new.iter().all(|(_, id)| now::can_be_now(&st, id));
            let waits = st.waiting.borrow().look.contains_key("colors");
            r.set_what(tr(if kde { "lk7.turn_kde" } else if why.is_some() { "lk7.turn_not" } else if waits { "lk7.waits" } else if at_once { "lk7.turn_now" } else { "lk7.turn_later" }));
        }
    };
    (w, Rc::new(show))
}

/// Where rows go: a room, or a fold in it.
trait Room {
    fn row(&self, w: &gtk::Widget);
}

impl Room for Group {
    fn row(&self, w: &gtk::Widget) {
        self.add(w);
    }
}

impl Room for kit::Fold {
    fn row(&self, w: &gtk::Widget) {
        self.add(w);
    }
}

fn free(w: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("k-free");
    b.append(w);
    b
}

/// Does KDE change between its light and dark look by itself?
fn kde_turns() -> bool {
    let f = gtk::glib::user_config_dir().join("kdeglobals");
    entry(&std::fs::read_to_string(f).unwrap_or_default(), "KDE", "AutomaticLookAndFeel").as_deref() == Some("true")
}

/// The value of a key in a file of KDE's.
fn entry(text: &str, group: &str, key: &str) -> Option<String> {
    let mut here = false;
    text.lines().find_map(|l| {
        if l.starts_with('[') {
            here = l == format!("[{group}]");
        }
        l.strip_prefix(key).and_then(|r| r.strip_prefix('=')).filter(|_| here).map(str::to_string)
    })
}

/// The keys that bring the screen closer and back, as KDE has them. None: that is turned off.
fn zoom_keys() -> Option<(String, String)> {
    let dir = gtk::glib::user_config_dir();
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
    zoom_of(&read("kglobalshortcutsrc"), &read("kwinrc"))
}

fn zoom_of(keys: &str, kwin: &str) -> Option<(String, String)> {
    if entry(kwin, "Plugins", "zoomEnabled").as_deref() == Some("false") {
        return None;
    }
    let key = |id: &str, stock: &str| -> Option<String> {
        let v = entry(keys, "kwin", id);
        // ("Meta++\tMeta+=,Meta++\tMeta+=,Zoom In": the first of the first)
        let k = v.as_deref().map_or(stock, |v| v.split("\\t").next().unwrap_or(v).split('\t').next().unwrap_or(v).split(',').next().unwrap_or(""));
        (!k.is_empty() && k != "none").then(|| k.replace("Meta", "Win"))
    };
    Some((key("view_zoom_in", "Meta++")?, key("view_actual_size", "Meta+0")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_folded_exists_and_is_never_all() {
        let all = andalus_core::tweaks::load().unwrap();
        for (g, ids) in FOLDED {
            let of: Vec<&Tweak> = all.iter().filter(|t| t.choice.as_deref() == Some(g)).collect();
            let n = of.iter().filter(|t| is_folded(g, &t.id)).count();
            assert_eq!(n, ids.len(), "{g}");
            assert!(n < of.len(), "{g}");
        }
        assert!(!is_folded("arabic-font", "look-arabic-noto-sans"));
    }

    /// The names in words are of options there are.
    #[test]
    fn names_are_of_options() {
        let all = andalus_core::tweaks::load().unwrap();
        for (k, _, _) in crate::strings_more::look7::STRINGS {
            if let Some(id) = k.strip_prefix("lk7.o.") {
                assert!(all.iter().any(|t| t.id == format!("look-{id}")), "{id}");
            }
        }
        assert!(crate::i18n::try_tr("lk7.o.bar-islands").is_some());
    }

    #[test]
    fn the_keys_that_bring_it_closer() {
        assert_eq!(zoom_of("", ""), Some(("Win++".into(), "Win+0".into())));
        assert_eq!(zoom_of("[kwin]\nview_zoom_in=Ctrl+F1\\tMeta+=,Meta++,Zoom In\n", ""), Some(("Ctrl+F1".into(), "Win+0".into())));
        assert_eq!(zoom_of("[kwin]\nview_zoom_in=none,Meta++,Zoom In\n", ""), None);
        assert_eq!(zoom_of("", "[Plugins]\nzoomEnabled=false\n"), None);
    }
}
