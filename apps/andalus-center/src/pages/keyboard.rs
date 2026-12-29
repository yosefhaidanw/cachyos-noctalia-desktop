//! The keyboard: which languages it writes and what switches between them, with a field to try it and
//! the letters on a drawing; what its keys do; the shortcuts; the light behind it. What KDE keeps
//! itself works at once, each change a run of its own with an Undo; the settings that install
//! something wait for the review like every tweak.
use super::add_language;
use super::home::{heading, room};
use super::key_board::{Board, Mark};
use super::live::{self, flip, one, pick, slide, Live, Newest};
use super::tweaks::Shortcuts;
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine::{self, Ctx};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::keymap;
use crate::kit::{self, group, link_row, links, quiet_button, seg, small_button, thing_list, thing_row, void, Amount, Ask, Group, Level, Row, Sign, Status, To, Void};
use crate::pic::Pic;
use crate::shelf::Head;
use crate::studio::Studio;
use crate::theme::{self, rem, Width};
use crate::widgets::{label, ltr};
use adw::prelude::*;
use andalus_core::hardware::Facts;
use andalus_core::keyboard::{self as kb, Family, Keyboard, Known, Layout, Share, SWITCH};
use andalus_core::keylight::{self, Light, Rgb};
use andalus_core::langkeys::{self, Pair};
use gtk::{gdk, glib, graphene};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// The page's parts: what one opens it at, their name, and words the search knows them by.
pub const PLACES: &[(&str, &str, &str)] = &[
    ("languages", "kb.t_lang", "language layout arabic english switch per app window لغة عربي انجليزي تخطيط تبديل"),
    ("add", "kb.add", "add language layout new install إضافة لغة تخطيط جديد"),
    ("keys", "kb.easy", "caps lock ctrl esc swap alt win compose remap أزرار تبديل كابس"),
    ("repeat", "kb.repeat", "repeat speed delay hold تكرار سرعة تأخير"),
    ("shortcuts", "tk.keys", "shortcuts windows hotkeys اختصارات ويندوز"),
    ("light", "kb.t_light", "backlight light colour color brightness rgb إضاءة لون سطوع"),
];

const TABS: [(&str, &str); 4] = [("languages", "kb.t_lang"), ("keys", "kb.t_keys"), ("shortcuts", "kb.t_short"), ("light", "kb.t_light")];

fn tab_of(at: &str) -> &str {
    match at {
        "repeat" => "keys",
        "add" => "languages",
        "languages" | "keys" | "light" => at,
        // the group itself, and its other settings
        _ => "shortcuts",
    }
}

// ------------------------------------------------------------------------------- the page

/// What is read before the page can be shown.
struct Found {
    keyboard: Keyboard,
    facts: Facts,
    glow: Glow,
    /// KDE can colour the keys
    kde_can: bool,
    known: Vec<Known>,
    /// what the two pairs do already, where something else has them
    taken: [Option<String>; 2],
    current: Option<usize>,
}

fn look(lang: &str) -> Found {
    let facts = andalus_core::hardware::read(&andalus_core::live::root());
    Found { keyboard: Keyboard::read(), glow: Glow::of(&facts.lights), facts, kde_can: keylight::kde_can(), known: kb::known(lang), taken: Pair::ALL.map(langkeys::taken), current: kb::in_use() }
}

/// The colour of the keys, and whether KDE chooses it.
#[derive(Debug, Clone, PartialEq)]
struct Glow {
    colour: Option<Rgb>,
    kde: bool,
}

impl Glow {
    fn of(l: &[Light]) -> Glow {
        Glow { colour: l.iter().find_map(|l| l.colour), kde: keylight::kde_owns() }
    }

    fn set(&self, was: &Glow) -> Result<Option<String>, String> {
        match self.colour {
            _ if self.kde && !was.kde => keylight::give_to_kde().map(Some),
            Some(c) => keylight::choose(c).map(Some),
            None => Ok(None),
        }
    }
}

fn rgba(c: Rgb) -> gdk::RGBA {
    gdk::RGBA::new(f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0, 1.0)
}

pub(super) struct Page {
    pub st: Weak<Studio>,
    ctx: Rc<Ctx>,
    pub live: Rc<Live<Keyboard>>,
    glow: Rc<Live<Glow>>,
    paper: Rc<kit::Page>,
    status: Rc<Status>,
    open: RefCell<String>,
    pic: Pic,
    board: Rc<RefCell<Board>>,
    lights: Vec<Light>,
    /// how bright they are, 0 to 1
    bright: Cell<f64>,
    brighter: Rc<Newest<f64>>,
    facts: Facts,
    kde_can: bool,
    pub known: Vec<Known>,
    pub taken: [Option<String>; 2],
    /// the place of the language in use now
    current: Cell<Option<usize>>,
    plasma: bool,
    shortcuts: RefCell<Option<Shortcuts>>,
    field: glib::WeakRef<gtk::Entry>,
}

/// Does this layout type a to z?
pub(super) fn latin(l: &Layout) -> bool {
    keymap::latin(&l.code, &l.variant)
}

impl Page {
    fn draw(&self) {
        let k = self.live.want.borrow();
        let mark = match self.open.borrow().as_str() {
            "languages" if self.plasma && k.layouts.len() > 1 => Mark::Switching,
            "keys" => Mark::Changed,
            _ => Mark::None,
        };
        {
            let mut b = self.board.borrow_mut();
            b.set(&WidgetExt::display(&self.pic), &k, mark);
            let c = self.glow.want.borrow().colour.unwrap_or([255, 244, 214]);
            b.glow = (!self.lights.is_empty() && self.bright.get() > 0.0).then(|| (rgba(c), self.bright.get() as f32));
        }
        let names: Vec<String> = k.layouts.iter().map(|l| self.name(l)).collect();
        self.pic.update_property(&[gtk::accessible::Property::Label(&trf("kb.board", &[&names.join(if is_arabic() { "، " } else { ", " })]))]);
        self.pic.queue_draw();
    }

    /// The letters on the drawing come from KWin's keymap, which arrives a moment after a change.
    fn draw_soon(self: &Rc<Self>) {
        for ms in [350, 1200] {
            let w = Rc::downgrade(self);
            glib::timeout_add_local_once(Duration::from_millis(ms), move || {
                if let Some(p) = w.upgrade() {
                    p.draw();
                }
            });
        }
    }

    pub fn name(&self, l: &Layout) -> String {
        self.known.iter().find(|k| k.code == l.code && k.variant == l.variant).map_or_else(|| if l.variant.is_empty() { l.code.clone() } else { format!("{} ({})", l.code, l.variant) }, |k| k.name.clone())
    }

    /// The language alone: "English (US)" is English.
    pub fn language(&self, code: &str) -> String {
        let n = self.name(&Layout::new(code, ""));
        n.split(" (").next().unwrap_or(&n).to_string()
    }

    /// Take away a language or give it another keyboard; first a question, when no keyboard with a
    /// to z would be left.
    pub fn may_lose_latin(self: &Rc<Self>, f: impl Fn(&mut Keyboard) + 'static) {
        let was = self.live.want.borrow().clone();
        let mut new = was.clone();
        f(&mut new);
        if !new.loses_latin(&was, latin) {
            return self.live.change(f);
        }
        let Some(st) = self.st.upgrade() else { return };
        let w = Rc::downgrade(self);
        kit::ask(&st, Ask { title: tr("in.no_latin").into(), text: tr("in.no_latin_d").into(), verb: tr("in.no_latin_go").into(), danger: true }, move |_| {
            if let Some(p) = w.upgrade() {
                p.live.change(f);
            }
        });
    }

    /// The language is there: say so, and let one write in it.
    pub fn try_it(&self) {
        if let Some(e) = self.field.upgrade() {
            e.grab_focus();
        }
    }
}

/// A short sign for a language: the letters KDE's panel shows, or ع for Arabic.
fn sign(l: &Layout) -> String {
    if l.label.is_empty() && l.code == "ara" { "ع".into() } else { l.short() }
}

fn tag(text: &str) -> gtk::Label {
    let t = gtk::Label::new(Some(text));
    t.add_css_class("in-tag");
    t.set_valign(gtk::Align::Center);
    t.set_ellipsize(gtk::pango::EllipsizeMode::End);
    t.set_max_width_chars(4);
    t
}

/// What a pair of keys is called, as the keys say it.
fn pair_name(option: &str) -> String {
    let t = tr(match option {
        "grp:alt_shift_toggle" => "kb.sw_alt_shift",
        "grp:win_space_toggle" => "kb.sw_win_space",
        "grp:ctrl_shift_toggle" => "kb.sw_ctrl_shift",
        "grp:rctrl_toggle" => "kb.sw_rctrl",
        _ => "kb.sw_caps",
    });
    if t.is_ascii() { ltr(t) } else { t.into() }
}

// ---------------------------------------------------------------- languages

fn languages(p: &Rc<Page>) {
    let cols = live::columns(&p.paper);
    let g = group(tr("kb.t_lang"), "");
    let add = small_button(tr("kb.add"));
    let w = Rc::downgrade(p);
    add.connect_clicked(move |_| {
        if let Some(p) = w.upgrade() {
            add_language::open(&p, None);
        }
    });
    g.beside(&add);
    let list = Rc::new(thing_list(tr("kb.t_lang")));
    g.add(&list.root);
    let full = label(tr("kb.full"), &["k-what", "in-note"]);
    g.add_free(&full);
    let (w, l2) = (Rc::downgrade(p), list.clone());
    let rows = move |k: &Keyboard| {
        let Some(p) = w.upgrade() else { return };
        let n = k.layouts.len();
        let all: Vec<(String, (usize, Layout))> = k.layouts.iter().enumerate().map(|(i, l)| (format!("{i} {} {} {n}", l.code, l.variant), (i, l.clone()))).collect();
        l2.renew(&all, |_, (i, l)| language(&p, l, *i, n), |r, (i, _)| {
            let now = n > 1 && p.current.get() == Some(*i);
            r.row.lit(now);
            r.say(if now { tr("in.now_on") } else if *i == 0 && n > 1 { tr("kb.first") } else { "" }, if now { Level::Ok } else { Level::Info });
        });
    };
    let r2 = rows.clone();
    p.live.remember(move |k| {
        add.set_sensitive(k.layouts.len() < kb::MOST);
        full.set_visible(k.layouts.len() >= kb::MOST);
        r2(k);
    });
    digits(p, &g);
    suggested(p, &g);
    g.add_free(&field(p, rows));
    cols.append(&g.root);
    cols.append(&switching(p).root);
    let sh = group(tr("kb.share"), "");
    let mut all = vec![(Share::All, tr("kb.share_all"), tr("kb.share_all_d")), (Share::App, tr("kb.share_app"), tr("kb.share_app_d")), (Share::Window, tr("kb.share_win"), "")];
    if p.live.has.borrow().share == Share::Desktop {
        all.push((Share::Desktop, tr("kb.share_desk"), ""));
    }
    one(&p.live, &sh, tr("kb.share"), &all, |k| k.share, |k, s| k.share = s);
    cols.append(&sh.root);
    // (one language is the same everywhere)
    p.live.remember(move |k| sh.root.set_visible(k.layouts.len() > 1));
    let b = group(tr("in.letters"), "");
    b.add_free(&p.pic);
    p.paper.wide(&b.root);
}

/// One language: its sign, its name, whether it is the one in use, the rest behind it.
fn language(p: &Rc<Page>, l: &Layout, i: usize, n: usize) -> kit::ThingRow {
    let r = thing_row(Sign::Pic(tag(&sign(l)).upcast()), &p.name(l), "", Level::Info);
    let kinds = p.known.iter().filter(|k| k.code == l.code).count() > 1;
    let mut items: Vec<(&str, &str, bool)> = vec![];
    if i > 0 {
        items.push(("first", tr("in.make_first"), false));
    }
    if kinds {
        items.push(("kind", tr("in.other_kind"), false));
    }
    if n > 1 {
        items.push(("out", tr("in.remove"), true));
    }
    if items.is_empty() {
        return r;
    }
    let w = Rc::downgrade(p);
    r.more(&items, move |id| {
        let Some(p) = w.upgrade() else { return };
        match id {
            "first" => p.live.change(|k| {
                for j in (1..=i).rev() {
                    k.earlier(j);
                }
            }),
            "kind" => add_language::open(&p, Some(i)),
            _ => p.may_lose_latin(move |k| {
                k.remove(i);
            }),
        }
    });
    r
}

/// 123 or ١٢٣ while one writes Arabic.
fn digits(p: &Rc<Page>, into: &Group) {
    let c = kit::seg_row(tr("in.digits"), tr("in.digits_d"), &[("0", "123"), ("1", "١٢٣")], "");
    into.add(c.widget());
    let w = Rc::downgrade(p);
    c.on_change(move |id| {
        let Some(p) = w.upgrade() else { return };
        p.live.change(|k| {
            for i in 0..k.layouts.len() {
                if let Some(v) = k.layouts[i].with_digits(id == "1") {
                    k.set_variant(i, v);
                }
            }
        });
    });
    p.live.remember(move |k| {
        let now = k.layouts.iter().find_map(Layout::eastern);
        c.widget().set_visible(now.is_some());
        c.set(now.map_or("", |e| if e { "1" } else { "0" }));
    });
}

/// The system speaks a language that has no keyboard yet: offered quietly, and put away for good.
fn suggested(p: &Rc<Page>, into: &Group) {
    let locales = kb::locales();
    let r = thing_row(Sign::None, "", "", Level::Info);
    let what: Rc<RefCell<Option<Layout>>> = Rc::default();
    let (w, w2) = (Rc::downgrade(p), what.clone());
    r.act(tr("in.add"), move || {
        if let (Some(p), Some(l)) = (w.upgrade(), w2.borrow().clone()) {
            add_language::add(&p, l, true);
        }
    });
    let (w, w2) = (Rc::downgrade(p), what.clone());
    let row = r.row.clone();
    r.more(&[("away", tr("in.not_offer"), false)], move |_| {
        if let (Some(st), Some(l)) = (w.upgrade().and_then(|p| p.st.upgrade()), w2.borrow().as_ref()) {
            let mut s = st.settings.borrow_mut();
            s.suggest.away.push(format!("language-{}", l.code));
            s.save();
            row.set_visible(false);
        }
    });
    into.add(&r.row);
    let w = Rc::downgrade(p);
    p.live.remember(move |k| {
        let Some((p, st)) = w.upgrade().and_then(|p| p.st.upgrade().map(|st| (p, st))) else { return };
        let away = &st.settings.borrow().suggest.away;
        let new = kb::suggested(&k.layouts, locales.iter().map(String::as_str), latin).filter(|l| !away.contains(&format!("language-{}", l.code)));
        r.row.set_visible(new.is_some());
        if let Some(l) = &new {
            r.row.set_name(&trf("in.suggested", &[&p.language(&l.code)]));
        }
        what.replace(new);
    });
}

/// A field to write in; it says which language is on, and the drawing shows the key.
fn field(p: &Rc<Page>, rows: impl Fn(&Keyboard) + 'static) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("in-field");
    let e = gtk::Entry::builder().placeholder_text(tr("in.write_here")).max_length(200).hexpand(true).build();
    e.update_property(&[gtk::accessible::Property::Label(tr("in.write_here"))]);
    b.append(&e);
    let t = tag("");
    b.append(&t);
    p.field.set(Some(&e));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let hold = |p: &Weak<Page>, code: u32, down: bool| {
        let (Some(p), Ok(code)) = (p.upgrade(), u16::try_from(code.saturating_sub(8))) else { return };
        let other = { let d = &mut p.board.borrow_mut().down; if down { d.insert(code) } else { d.remove(&code) } };
        if other {
            p.pic.queue_draw();
        }
    };
    let w = Rc::downgrade(p);
    keys.connect_key_pressed(move |_, _, code, _| {
        hold(&w, code, true);
        glib::Propagation::Proceed
    });
    let w = Rc::downgrade(p);
    keys.connect_key_released(move |_, _, code, _| hold(&w, code, false));
    // (a key let go in another window is not heard of here)
    let w = Rc::downgrade(p);
    let focus = gtk::EventControllerFocus::new();
    focus.connect_leave(move |_| {
        if let Some(p) = w.upgrade() {
            p.board.borrow_mut().down.clear();
            p.pic.queue_draw();
        }
    });
    e.add_controller(keys);
    e.add_controller(focus);
    p.live.remember({
        let (w, t) = (Rc::downgrade(p), t.downgrade());
        move |k| {
            let (Some(p), Some(t)) = (w.upgrade(), t.upgrade()) else { return };
            let now = p.current.get().and_then(|i| k.layouts.get(i));
            t.set_label(&now.map(sign).unwrap_or_default());
            t.set_visible(now.is_some());
            t.update_property(&[gtk::accessible::Property::Label(&now.map(|l| p.language(&l.code)).unwrap_or_default())]);
            rows(k);
        }
    });
    b
}

fn switching(p: &Rc<Page>) -> Group {
    let g = group(tr("kb.switch"), "");
    let hint = label(tr("in.with_two"), &["k-what", "in-note"]);
    g.add_free(&hint);
    let mut more = None;
    let rare = p.live.has.borrow();
    let rare = &SWITCH[2..].iter().filter(|o| rare.switches(o)).map(|o| pair_name(o)).collect::<Vec<_>>();
    for (i, o) in SWITCH.iter().enumerate() {
        let o = *o;
        let what = if i == 0 { tr("in.left_alt") } else { "" };
        let r = if i < 2 {
            flip(&p.live, &g, &pair_name(o), what, move |k| k.switches(o), move |k, on| k.set_switch(o, on))
        } else {
            let f = more.get_or_insert_with(|| g.fold(tr("in.more_keys"), ""));
            flip(&p.live, &*f, &pair_name(o), what, move |k| k.switches(o), move |k, on| k.set_switch(o, on))
        };
        let taken = p.taken.get(i).cloned().flatten();
        p.live.remember(move |k| {
            let on = k.switches(o);
            let why = match &taken {
                _ if k.layouts.len() < 2 && !on => Some(String::new()),
                _ if !k.can_switch(o) => Some(tr("kb.sw_kde").to_string()),
                Some(t) if !on => Some(trf("in.taken", &[&t])),
                _ => None,
            };
            r.set_what(if k.old_way(o) { tr("in.old_way") } else { what });
            r.why_not(why.as_deref());
        });
    }
    if let Some(f) = more {
        f.open(!rare.is_empty());
        p.live.remember(move |k| {
            let on: Vec<String> = SWITCH[2..].iter().filter(|o| k.switches(o)).map(|o| pair_name(o)).collect();
            let all: Vec<String> = SWITCH[2..].iter().map(|o| pair_name(o)).collect();
            let list = |v: &[String]| v.join(if is_arabic() { "، " } else { ", " });
            f.says(&if on.is_empty() { list(&all) } else { trf("in.these_on", &[&list(&on)]) });
        });
    }
    p.live.remember(move |k| hint.set_visible(k.layouts.len() < 2));
    g
}

// ---------------------------------------------------------------- keys

fn choice(p: &Rc<Page>, into: &Group, family: Family, name: &str, what: &str, names: &[&'static str]) {
    let options = family.choices().iter().map(|o| o.to_string()).zip(names.iter().map(|n| tr(n).to_string())).collect();
    // (an option of the person's own that is not offered here is shown, not lost)
    pick(&p.live, into, &if name.is_ascii() { ltr(name) } else { name.into() }, what, options, |o| trf("kb.own", &[&ltr(o)]), move |k: &Keyboard| k.chosen(family).to_string(), move |k, o| k.choose(family, &o));
}

fn seconds(ms: f64) -> String {
    trf("in.sec", &[&format!("{:.2}", ms / 1000.0)])
}

fn keys(p: &Rc<Page>) {
    let b = group("", "");
    b.add_free(&p.pic);
    p.paper.wide(&b.root);
    let cols = live::columns(&p.paper);
    let g = group(tr("kb.easy"), "");
    choice(p, &g, Family::Caps, tr("kb.caps"), tr("kb.caps_d"), &["kb.caps_0", "kb.caps_ctrl", "kb.caps_swap", "kb.caps_esc", "kb.caps_back", "kb.caps_none"]);
    choice(p, &g, Family::AltWin, tr("kb.alt"), tr("kb.alt_d"), &["kb.caps_0", "kb.alt_both", "kb.alt_left"]);
    choice(p, &g, Family::Compose, tr("kb.comp"), tr("kb.comp_d"), &["kb.comp_0", "kb.comp_ralt", "kb.comp_menu", "kb.comp_rctrl"]);
    cols.append(&g.root);

    let g = group(tr("kb.repeat"), "");
    let l = &p.live;
    let has = l.has.borrow().clone();
    let mut parts: Vec<gtk::Widget> = vec![];
    if !has.repeats {
        // (KDE's own page can switch it off, or show letters with accents instead)
        let r = flip(l, &g, tr("in.repeats"), tr("kb.no_repeat"), |k| k.repeats, |k, on| k.repeats |= on);
        l.remember(move |k| {
            r.set_what(if k.repeats { "" } else { tr("kb.no_repeat") });
            r.set_sensitive(!k.repeats);
        });
    }
    let (d, r) = (f64::from(has.delay), has.rate);
    parts.push(slide(l, &g, tr("kb.delay"), Amount::new(150f64.min(d), 1000f64.max(d), 10.0).mark(f64::from(kb::DELAY)), ("", ""), seconds, |k| f64::from(k.delay), |k, v| k.delay = v as u32).row.at("repeat").upcast());
    parts.push(slide(l, &g, tr("kb.rate"), Amount::new(5f64.min(r), 60f64.max(r), 1.0).mark(kb::RATE), (tr("in.slower"), tr("in.faster")), |v| trf("kb.per_s", &[&(v as i64)]), |k| k.rate, |k, v| k.rate = v).row.upcast());
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("in-field");
    let e = gtk::Entry::builder().placeholder_text(tr("kb.try")).max_length(200).hexpand(true).build();
    e.update_property(&[gtk::accessible::Property::Label(tr("kb.try"))]);
    line.append(&e);
    let usual = quiet_button(tr("in.usual"));
    let w = Rc::downgrade(l);
    usual.connect_clicked(move |_| {
        if let Some(l) = w.upgrade() {
            l.change(|k| (k.delay, k.rate) = (kb::DELAY, kb::RATE));
        }
    });
    line.append(&usual);
    g.add_free(&line);
    parts.push(line.upcast());
    l.remember(move |k| {
        let own = k.delay != kb::DELAY || k.rate != kb::RATE;
        usual.set_opacity(f64::from(u8::from(own)));
        usual.set_sensitive(own);
        parts.iter().for_each(|w| w.set_visible(k.repeats));
    });
    cols.append(&g.root);
}

// ---------------------------------------------------------------- light

const COLOURS: [(&str, Rgb); 8] = [
    ("kb.c_white", [255, 255, 255]),
    ("kb.c_warm", [255, 180, 90]),
    ("kb.c_red", [255, 0, 0]),
    ("kb.c_orange", [255, 90, 0]),
    ("kb.c_green", [0, 255, 40]),
    ("kb.c_teal", [0, 220, 200]),
    ("kb.c_blue", [0, 70, 255]),
    ("kb.c_violet", [150, 0, 255]),
];

fn light(p: &Rc<Page>) {
    let hp = p.facts.colours_out_of_reach();
    if p.lights.is_empty() {
        let (t, d) = if hp { ("kb.hp", "kb.hp_d") } else { ("kb.no_light", "kb.no_light_d") };
        p.paper.wide(&void(Void::NotHere, tr(t), tr(d), None));
        return;
    }
    let b = group("", "");
    b.add_free(&p.pic);
    p.paper.wide(&b.root);
    let cols = live::columns(&p.paper);
    let g = group(tr("in.keylight"), "");
    // as many steps as the light has, at most a hundred
    let steps = f64::from(p.lights.iter().map(|l| l.max).max().unwrap_or(1).clamp(1, 100));
    let mut a = Amount::new(0.0, steps, 1.0);
    if steps <= 10.0 {
        a = (0..=steps as i32).fold(a, |a, i| a.mark(f64::from(i)));
    }
    let r = kit::slide_row(Sign::None, tr("kb.bright"), a, ("", ""), (p.bright.get() * steps).round(), move |x| if x < 0.5 { tr("kb.light_off").into() } else { super::machine::percent(x / steps * 100.0) });
    let w = Rc::downgrade(p);
    r.on_move(move |x| {
        if let Some(p) = w.upgrade() {
            p.bright.set(x / steps);
            p.brighter.go(x / steps);
            p.say();
            p.draw();
        }
    });
    g.add(&r.row);
    cols.append(&g.root);
    if p.glow.want.borrow().colour.is_none() {
        let (t, d) = if hp { ("kb.hp", "kb.hp_d") } else { ("kb.one_colour", "kb.one_colour_d") };
        g.add(&Row::new(Sign::None, tr(t), tr(d)));
        return;
    }
    let c = group(tr("kb.colour"), tr("kb.colour_d"));
    let wrap = adw::WrapBox::new();
    wrap.add_css_class("kb-colours");
    let mut dots = vec![];
    let paint = |p: &Weak<Page>, c: Rgb| {
        if let Some(p) = p.upgrade() {
            p.glow.change(|g| *g = Glow { colour: Some(c), kde: false });
        }
    };
    for (name, rgb) in COLOURS {
        let dot = Pic::free(Box::new(move |sn, _, w, h| sn.append_color(&rgba(rgb), &graphene::Rect::new(0.0, 0.0, w as f32, h as f32))), 10.0).sized(2.6, 2.0);
        dot.add_css_class("kb-dot");
        let b = gtk::ToggleButton::builder().child(&dot).tooltip_text(tr(name)).build();
        b.add_css_class("flat");
        b.add_css_class("kb-colour");
        b.update_property(&[gtk::accessible::Property::Label(tr(name))]);
        let w = Rc::downgrade(p);
        b.connect_clicked(move |_| paint(&w, rgb));
        wrap.append(&b);
        dots.push((rgb, b));
    }
    c.add_free(&wrap);
    let more = quiet_button(tr("kb.more"));
    let w = Rc::downgrade(p);
    more.connect_clicked(move |_| {
        let Some((p, st)) = w.upgrade().and_then(|p| p.st.upgrade().map(|st| (p, st))) else { return };
        let first = rgba(p.glow.want.borrow().colour.unwrap_or([255; 3]));
        let w = w.clone();
        glib::spawn_future_local(async move {
            let d = gtk::ColorDialog::builder().title(tr("kb.more")).with_alpha(false).modal(true).build();
            if let Ok(c) = d.choose_rgba_future(Some(&st.win), Some(&first)).await {
                paint(&w, [c.red(), c.green(), c.blue()].map(|x| (x * 255.0).round() as u8));
            }
        });
    });
    c.beside(&more);
    if p.kde_can || p.glow.has.borrow().kde {
        // (off: the keys keep the colour they have, now as the person's own)
        flip(&p.glow, &c, tr("kb.colour_kde"), tr("kb.colour_kde_d"), |g| g.kde, |g, on| g.kde = on);
    }
    p.glow.remember(move |g| {
        for (rgb, b) in &dots {
            b.set_active(!g.kde && g.colour == Some(*rgb));
        }
    });
    cols.append(&c.root);
}

// ---------------------------------------------------------------- putting it together

impl Page {
    /// The heading: how the keyboard is, for the part that is open.
    fn say(&self) {
        let k = self.live.want.borrow();
        let once = tr("in.at_once");
        let (title, sub) = match self.open.borrow().as_str() {
            "languages" => {
                let n: Vec<String> = k.layouts.iter().map(|l| self.language(&l.code)).collect();
                let title = match &n[..] {
                    [] => tr("dev.keyboard").to_string(),
                    [a] => trf("in.write_in", &[a]),
                    [a, b] => trf("in.two_langs", &[a, b]),
                    _ => trn("in.n_langs", n.len(), &[]),
                };
                let by = SWITCH.iter().find(|o| k.switches(o)).map(|o| trf("in.switches", &[&pair_name(o)]));
                let by = if n.len() < 2 { String::new() } else { by.unwrap_or_else(|| tr("in.no_keys").into()) };
                (title, format!("{by} {once}").trim().to_string())
            }
            "keys" => (tr(if [Family::Caps, Family::AltWin, Family::Compose].iter().any(|f| !k.chosen(*f).is_empty()) { "in.keys_changed" } else { "in.keys_plain" }).into(), once.into()),
            "light" if !self.lights.is_empty() => (if self.bright.get() > 0.0 { trf("in.light_on", &[&super::machine::percent(self.bright.get() * 100.0)]) } else { tr("in.light_off").into() }, once.into()),
            "light" => (tr("in.keylight").into(), String::new()),
            _ => (tr("kb.t_short").into(), tr("kb.now_short").into()),
        };
        self.status.say(&title, &sub);
    }
}

fn open(p: &Rc<Page>, tab: &str) {
    let Some(st) = p.st.upgrade() else { return };
    p.open.replace(tab.into());
    p.live.forget();
    p.glow.forget();
    p.shortcuts.replace(None);
    p.field.set(None);
    if let Some(b) = p.pic.parent().and_downcast::<gtk::Box>() {
        b.remove(&p.pic);
    }
    p.paper.clear();
    // (what works at once has nothing to do with the bar for what waits)
    st.set_sill(tab == "shortcuts");
    let mut ways = vec![link_row(&st, Sign::None, tr("kb.test"), "", To::Page("troubleshoot", Some("input")))];
    match tab {
        "languages" | "keys" if !p.plasma => p.paper.wide(&void(Void::NotHere, tr("kb.no_kde"), tr("kb.no_kde_d"), None)),
        "languages" => {
            languages(p);
            ways.push(link_row(&st, Sign::None, tr("ev.more_kde"), "", To::Kde("kcm_keyboard")));
        }
        "keys" => {
            keys(p);
            ways.push(link_row(&st, Sign::None, tr("ev.more_kde"), "", To::Kde("kcm_keyboard")));
        }
        "light" => light(p),
        _ => {
            let s = Shortcuts::new(&st, &p.ctx);
            p.paper.wide(&s.shelf);
            p.shortcuts.replace(Some(s));
            ways = vec![link_row(&st, Sign::None, tr("in.all_shortcuts"), "", To::Kde("kcm_keys"))];
        }
    }
    p.paper.last(&links("", &ways));
    let w = Rc::downgrade(p);
    let show = move || {
        if let Some(p) = w.upgrade() {
            p.say();
            p.draw();
        }
    };
    let s2 = show.clone();
    p.live.remember(move |_| s2());
    p.glow.remember(move |_| show());
    p.live.sync();
    p.glow.sync();
    if let Some(s) = p.shortcuts.borrow().as_ref() {
        s.sync();
    }
}

pub fn build(st: &Rc<Studio>, over: &Rc<Head>, at: Option<&str>) -> gtk::Widget {
    over.root.set_visible(false);
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = at.map(str::to_string);
    let status = kit::status(st);
    let paper = Rc::new(kit::page(st, &status));
    paper.wide(&holder);
    let w = Rc::downgrade(&paper);
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        st.waiting_from_env(ctx);
        let lang = if is_arabic() { "ar" } else { "en" };
        let (ctx, w, status) = (ctx.clone(), w.clone(), status.clone());
        holder.append(&kit::when_read(st, 5, move || Some(look(lang)), move |st, _, f| {
            if let Some(paper) = w.upgrade() {
                fill(st, &ctx, &paper, &status, f, at.as_deref());
            }
        }, || gtk::Box::new(gtk::Orientation::Vertical, 0)));
    });
    let w = paper.widget();
    st.keep(paper);
    w
}

fn fill(st: &Rc<Studio>, ctx: &Rc<Ctx>, paper: &Rc<kit::Page>, status: &Rc<Status>, f: Found, at: Option<&str>) {
    // a PC without a light and without a word to say about one has no such tab, unless it is asked for
    let lit = !f.facts.lights.is_empty() || f.facts.colours_out_of_reach() || at == Some("light");
    let tabs: Vec<(&str, &str)> = TABS.iter().filter(|t| t.0 != "light" || lit).map(|t| (t.0, tr(t.1))).collect();
    let first = at.map(tab_of).filter(|a| tabs.iter().any(|t| t.0 == *a)).unwrap_or("languages");
    let which = seg(tr("in.parts"), &tabs, first);
    status.end(which.widget());
    let board: Rc<RefCell<Board>> = Rc::default();
    let b2 = board.clone();
    let pic = Pic::free(Box::new(move |sn, of, w, h| b2.borrow().paint(sn, of, w, h)), 150.0);
    pic.set_accessible_role(gtk::AccessibleRole::Img);
    pic.add_css_class("kb-board");
    let p2 = pic.downgrade();
    theme::follow(&pic, move |w| {
        if let Some(p) = p2.upgrade() {
            p.set_size_request(-1, rem(match w {
                Width::Small => 10.0,
                Width::Normal => 14.0,
                Width::Wide | Width::Widest => 16.0,
            }));
        }
    });
    let lights = f.facts.lights.clone();
    let w = Rc::downgrade(st);
    let brighter = Newest::new(Duration::ZERO, keylight::set_brightness, move |e| {
        if let Some(st) = w.upgrade() {
            st.toast(&trf("kb.failed", &[&ltr(&e)]));
        }
    });
    let p = Rc::new(Page {
        st: Rc::downgrade(st),
        ctx: ctx.clone(),
        live: Live::new(st, f.keyboard, || Some(Keyboard::read()), kb::change_to),
        glow: Live::new(st, f.glow, || Some(Glow::of(&keylight::find(&andalus_core::live::root()))), Glow::set),
        paper: paper.clone(),
        status: status.clone(),
        open: RefCell::default(),
        pic,
        board,
        bright: Cell::new(lights.first().map_or(0.0, |l| f64::from(l.brightness) / f64::from(l.max.max(1)))),
        lights,
        brighter,
        facts: f.facts,
        kde_can: f.kde_can,
        known: f.known,
        taken: f.taken,
        current: Cell::new(f.current),
        plasma: andalus_core::tweaks::plasma6(),
        shortcuts: RefCell::default(),
        field: glib::WeakRef::new(),
    });
    let w = Rc::downgrade(&p);
    which.on_change(move |id| {
        if let Some(p) = w.upgrade() {
            open(&p, id);
        }
    });
    let w = Rc::downgrade(&p);
    st.waits(move || {
        if let Some(p) = w.upgrade() {
            if let Some(s) = p.shortcuts.borrow().as_ref() {
                s.sync();
            }
        }
    });
    let w = Rc::downgrade(&p);
    let now = move || {
        let w = w.clone();
        glib::spawn_future_local(async move {
            let i = engine::bg(kb::in_use).await;
            if let Some(p) = w.upgrade().filter(|p| p.current.replace(i) != i) {
                p.live.sync();
            }
        });
    };
    for signal in ["layoutChanged", "layoutListChanged"] {
        live::hear(st, "org.kde.keyboard", Some("/Layouts"), "org.kde.KeyboardLayouts", signal, now.clone());
    }
    let w = Rc::downgrade(&p);
    p.live.afterwards(move || {
        if let Some(p) = w.upgrade() {
            p.draw_soon();
        }
        now();
    });
    open(&p, first);
    if let Some(at) = at {
        match p.shortcuts.borrow().as_ref() {
            Some(s) => s.find(at),
            None => {
                kit::arrive_at(&paper.root, at);
            }
        }
    }
    // (from the search: "Add a language")
    if at == Some("add") && p.plasma {
        let w = Rc::downgrade(&p);
        glib::idle_add_local_once(move || {
            if let Some(p) = w.upgrade().filter(|p| p.live.want.borrow().layouts.len() < kb::MOST) {
                add_language::open(&p, None);
            }
        });
    }
    st.keep(p);
}

// ---------------------------------------------------------------- for the page of sleep, until it is in the kit's parts

/// Three rooms under the drawing: beside each other where there is room.
fn three(w: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const P: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto, Auto], map: &[&["a", "b"], &["a", "c"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Fr(1.0), Fr(1.0)], rows: &[Auto], map: &[&["a", "b", "c"]] };
    match w {
        Width::Small => &P,
        _ => &W,
    }
}

fn two(_: Width) -> &'static Plan {
    use Track::{Auto, Fr};
    const P: Plan = Plan { cols: &[Fr(1.0), Fr(1.0)], rows: &[Auto], map: &[&["a", "b"]] };
    &P
}

pub(super) fn rooms(a: &gtk::Box, b: &gtk::Box, c: Option<&gtk::Box>) -> gtk::Widget {
    let g = Areas::new(GAP, if c.is_some() { three } else { two });
    for (n, w) in [("a", Some(a)), ("b", Some(b)), ("c", c)] {
        if let Some(w) = w {
            // (as high as each other: Tab goes through them in their order)
            g.put(n, w);
        }
    }
    g.upcast()
}

pub(super) fn says(title: &str, text: &str) -> gtk::Box {
    let r = room();
    r.append(&heading(title));
    r.append(&label(text, &["know-d"]));
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_has_a_tab() {
        for (at, ..) in PLACES {
            assert!(TABS.iter().any(|t| t.0 == tab_of(at)), "{at}");
        }
        assert_eq!((tab_of("numlock-on"), tab_of("input"), tab_of("alt-f4-power")), ("shortcuts", "shortcuts", "shortcuts"));
    }

    #[test]
    fn a_language_has_a_short_sign() {
        assert_eq!([sign(&Layout::new("us", "")), sign(&Layout::new("ara", "digits"))], ["US", "ع"]);
        assert_eq!(sign(&Layout { label: "AR".into(), ..Layout::new("ara", "") }), "AR", "the person's own one");
    }
}
