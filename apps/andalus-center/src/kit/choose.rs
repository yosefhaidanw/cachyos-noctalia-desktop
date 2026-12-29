//! What one chooses with: switch, tick box, segments, radio rows, list, slider.
use super::{tone, Level, Row, Sign, Told};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::pages::live::Soon;
use crate::theme::rem;
use crate::widgets::label;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

// ---------------------------------------------------------------------------------- switch

/// On or off, at once.
#[derive(Clone)]
pub struct SwitchRow {
    pub row: Row,
    pub switch: gtk::Switch,
    said: Rc<RefCell<(String, String)>>,
    s: Rc<Told<bool>>,
}

pub fn switch_row(sign: Sign, name: &str, what: &str, on: bool) -> SwitchRow {
    let row = Row::new(sign, name, what);
    let sw = gtk::Switch::builder().valign(gtk::Align::Center).active(on).build();
    sw.add_css_class("sw");
    row.end(&sw);
    let w = sw.downgrade();
    row.on_press(move || {
        if let Some(s) = w.upgrade() {
            s.grab_focus();
            s.set_active(!s.is_active());
        }
    });
    let r = SwitchRow { row, switch: sw, said: Rc::default(), s: Told::new(on) };
    r.words(tr("kit.on"), tr("kit.off"));
    let (row, said, s) = (r.row.downgrade(), r.said.clone(), r.s.clone());
    r.switch.connect_active_notify(move |sw| {
        if let Some(row) = row.upgrade() {
            show(&row, &said.borrow(), sw.is_active());
        }
        s.has(sw.is_active());
    });
    r
}

fn show(row: &Row, said: &(String, String), on: bool) {
    row.lit(on);
    row.state(if on { &said.0 } else { &said.1 }, if on { Level::Ok } else { Level::Info });
}

impl SwitchRow {
    pub fn set(&self, on: bool) {
        self.s.quietly(|| self.switch.set_active(on));
    }

    pub fn on(&self) -> bool {
        self.switch.is_active()
    }

    /// Other words than "On" and "Off".
    pub fn words(&self, on: &str, off: &str) {
        self.said.replace((on.into(), off.into()));
        self.row.words(&[(on, None, Level::Ok), (off, None, Level::Info)]);
        show(&self.row, &self.said.borrow(), self.on());
    }

    pub fn on_change(&self, f: impl Fn(bool) + 'static) {
        self.s.hear(move |v| f(*v));
    }
}

// ---------------------------------------------------------------------------------- tick box

/// How a setting stands that waits for the review.
#[derive(Debug, Clone, PartialEq)]
pub enum Stand {
    Off,
    /// it will be turned on by the review
    Chosen,
    On,
    /// only the review can tell
    Unsure,
    /// not on this PC, and why
    Never(String),
}

/// The words and the box, for a row and for a card's foot.
#[derive(Clone)]
struct Tick {
    ends: gtk::Stack,
    check: gtk::CheckButton,
    off: gtk::Button,
    stand: Rc<RefCell<Stand>>,
    words: Rc<RefCell<[String; 3]>>,
    s: Rc<Told<bool>>,
}

impl Tick {
    fn new() -> Tick {
        let check = gtk::CheckButton::builder().halign(gtk::Align::End).valign(gtk::Align::Center).build();
        check.add_css_class("k-tick");
        let off = super::small_button(tr("kit.turn_off"));
        let ends = gtk::Stack::builder().hhomogeneous(false).vhomogeneous(true).build();
        ends.add_named(&check, Some("tick"));
        ends.add_named(&off, Some("off"));
        let words = [tr("kit.off"), tr("kit.will_on"), tr("kit.on")].map(String::from);
        Tick { ends, check, off, stand: Rc::new(RefCell::new(Stand::Off)), words: Rc::new(RefCell::new(words)), s: Told::new(false) }
    }

    fn word(&self) -> (String, Level) {
        let w = self.words.borrow();
        match &*self.stand.borrow() {
            Stand::Off => (w[0].clone(), Level::Info),
            Stand::Chosen => (w[1].clone(), Level::Ok),
            Stand::On => (w[2].clone(), Level::Ok),
            Stand::Unsure => (tr("kit.unsure").into(), Level::Info),
            Stand::Never(_) => (String::new(), Level::Info),
        }
    }

    fn set(&self, s: Stand) {
        self.s.quietly(|| self.check.set_active(s == Stand::Chosen));
        self.ends.set_visible_child_name(if s == Stand::On { "off" } else { "tick" });
        self.ends.set_visible(!matches!(s, Stand::Never(_)));
        self.stand.replace(s);
    }

    /// `show` after the box was ticked or not.
    fn follow(&self, show: impl Fn() + 'static) {
        let (stand, s) = (self.stand.clone(), self.s.clone());
        let was_unsure = Cell::new(false);
        self.check.connect_active_notify(move |c| {
            if !s.quiet.get() {
                let before = stand.borrow().clone();
                if c.is_active() {
                    was_unsure.set(before == Stand::Unsure);
                }
                stand.replace(if c.is_active() { Stand::Chosen } else if was_unsure.get() { Stand::Unsure } else { Stand::Off });
                show();
            }
            s.has(c.is_active());
        });
    }
}

/// On or off, after the review.
#[derive(Clone)]
pub struct TickRow {
    pub row: Row,
    t: Tick,
}

pub fn tick_row(sign: Sign, name: &str, what: &str, s: Stand) -> TickRow {
    let r = TickRow { row: Row::new(sign, name, what), t: Tick::new() };
    r.row.end_named(&r.t.ends, Some(r.t.check.upcast_ref()));
    r.t.off.update_property(&[gtk::accessible::Property::Label(&format!("{} {name}", tr("kit.turn_off")))]);
    r.all_words();
    let (check, stand) = (r.t.check.downgrade(), r.t.stand.clone());
    r.row.on_press(move || {
        if let Some(c) = check.upgrade().filter(|_| !matches!(*stand.borrow(), Stand::On | Stand::Never(_))) {
            c.grab_focus();
            c.set_active(!c.is_active());
        }
    });
    let (row, t) = (r.row.downgrade(), (r.t.stand.clone(), r.t.words.clone()));
    r.t.follow(move || {
        if let Some(row) = row.upgrade() {
            let on = *t.0.borrow() == Stand::Chosen;
            let w = t.1.borrow();
            paint(&row, &t.0.borrow(), if on { &w[1] } else if *t.0.borrow() == Stand::Unsure { tr("kit.unsure") } else { &w[0] });
        }
    });
    r.set(s);
    r
}

fn paint(row: &Row, s: &Stand, word: &str) {
    row.lit(matches!(s, Stand::Chosen | Stand::On));
    row.state(word, if matches!(s, Stand::Chosen | Stand::On) { Level::Ok } else { Level::Info });
    if *s == Stand::Chosen { row.add_css_class("waits") } else { row.remove_css_class("waits") }
    if matches!(s, Stand::On | Stand::Never(_)) { row.remove_css_class("press") } else { row.add_css_class("press") }
}

impl TickRow {
    fn all_words(&self) {
        let w = self.t.words.borrow();
        self.row.words(&[(&w[0], None, Level::Info), (&w[1], Some("clock"), Level::Ok), (&w[2], Some("check"), Level::Ok)]);
    }

    pub fn set(&self, s: Stand) {
        self.row.why_not(if let Stand::Never(why) = &s { Some(why) } else { None });
        self.t.set(s);
        self.row.set_end_there(!matches!(*self.t.stand.borrow(), Stand::Never(_)));
        paint(&self.row, &self.t.stand.borrow(), &self.t.word().0);
    }

    pub fn stand(&self) -> Stand {
        self.t.stand.borrow().clone()
    }

    /// Other words than "Off", "Will be turned on", "On" (something done once: "Not done", "Will
    /// be done", "Done").
    pub fn words(&self, off: &str, chosen: &str, on: &str) {
        self.t.words.replace([off.into(), chosen.into(), on.into()]);
        self.all_words();
        self.set(self.stand());
    }

    /// It was chosen (true) or taken back.
    pub fn on_choose(&self, f: impl Fn(bool) + 'static) {
        self.t.s.hear(move |v| f(*v));
    }

    /// "Turn off…" of one that is on.
    pub fn on_off(&self, f: impl Fn() + 'static) {
        self.t.off.connect_clicked(move |_| f());
    }

    /// Another verb than "Turn off…" (something done once: "Undo…").
    pub fn off_word(&self, verb: &str) {
        self.t.off.set_label(verb);
        self.t.off.update_property(&[gtk::accessible::Property::Label(&format!("{verb} {}", self.row.name()))]);
    }

    pub(super) fn can_turn_off(&self, on: bool) {
        self.t.off.set_sensitive(on);
    }
}

/// The same for the foot of a card: the word and the box.
#[derive(Clone)]
pub struct TickFoot {
    pub root: gtk::Box,
    word: gtk::Label,
    clock: Glyph,
    t: Tick,
}

pub fn tick_foot(name: &str, s: Stand) -> TickFoot {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("card-foot");
    root.add_css_class("k-foot");
    let clock = Glyph::new("clock", 15);
    let word = label("", &["card-word"]);
    word.set_wrap(false);
    word.set_ellipsize(gtk::pango::EllipsizeMode::End);
    word.set_hexpand(true);
    let t = Tick::new();
    t.check.update_property(&[gtk::accessible::Property::Label(name)]);
    t.off.update_property(&[gtk::accessible::Property::Label(&format!("{} {name}", tr("kit.turn_off")))]);
    // (the word takes the clock's place when there is none)
    let says = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    says.add_css_class("k-says");
    says.set_hexpand(true);
    says.append(&clock);
    says.append(&word);
    root.append(&says);
    root.append(&t.ends);
    let f = TickFoot { root, word, clock, t };
    let (w, c, stand, words) = (f.word.downgrade(), f.clock.downgrade(), f.t.stand.clone(), f.t.words.clone());
    f.t.follow(move || {
        if let (Some(w), Some(c)) = (w.upgrade(), c.upgrade()) {
            let s = stand.borrow();
            foot(&w, &c, &s, &words.borrow());
        }
    });
    f.set(s);
    f
}

fn foot(w: &gtk::Label, clock: &Glyph, s: &Stand, words: &[String; 3]) {
    let (t, l) = match s {
        Stand::Off => (words[0].as_str(), Level::Info),
        Stand::Chosen => (words[1].as_str(), Level::Ok),
        Stand::On => (words[2].as_str(), Level::Ok),
        Stand::Unsure => (tr("kit.unsure"), Level::Info),
        Stand::Never(why) => (why.as_str(), Level::Info),
    };
    w.set_text(t);
    w.set_tooltip_text(Some(t));
    tone(w, l);
    clock.set_visible(*s == Stand::Chosen);
}

impl TickFoot {
    pub fn set(&self, s: Stand) {
        self.t.set(s);
        foot(&self.word, &self.clock, &self.t.stand.borrow(), &self.t.words.borrow());
    }

    pub fn words(&self, off: &str, chosen: &str, on: &str) {
        self.t.words.replace([off.into(), chosen.into(), on.into()]);
        let s = self.t.stand.borrow().clone();
        self.set(s);
    }

    pub fn on_choose(&self, f: impl Fn(bool) + 'static) {
        self.t.s.hear(move |v| f(*v));
    }

    pub fn on_off(&self, f: impl Fn() + 'static) {
        self.t.off.connect_clicked(move |_| f());
    }

    /// Another verb than "Turn off…".
    pub fn off_word(&self, verb: &str, name: &str) {
        self.t.off.set_label(verb);
        self.t.off.update_property(&[gtk::accessible::Property::Label(&format!("{verb} {name}"))]);
    }

    pub fn can_turn_off(&self, on: bool) {
        self.t.off.set_sensitive(on);
    }
}

// ---------------------------------------------------------------------------------- one of several

type Enable = Rc<dyn Fn(&str, bool, &str)>;
type Count = Rc<dyn Fn(&str, Option<usize>)>;

/// One of several, by its id; the same for segments, radio rows and lists.
#[derive(Clone)]
pub struct Choice {
    root: gtk::Widget,
    row: Option<Row>,
    put: Rc<dyn Fn(&str)>,
    enable: Enable,
    count: Count,
    s: Rc<Told<String>>,
}

impl Choice {
    /// What goes on the page.
    pub fn widget(&self) -> &gtk::Widget {
        self.row.as_ref().map_or(&self.root, |r| r.upcast_ref())
    }

    /// The row it stands in, if it has one.
    pub fn row(&self) -> Option<&Row> {
        self.row.as_ref()
    }

    /// The control itself.
    pub fn control(&self) -> &gtk::Widget {
        &self.root
    }

    pub fn set(&self, id: &str) {
        self.s.quietly(|| (self.put)(id));
        self.s.now.replace(id.into());
    }

    pub fn now(&self) -> String {
        self.s.now.borrow().clone()
    }

    /// One of them cannot be chosen now, and why.
    pub fn enable(&self, id: &str, on: bool, why: &str) {
        (self.enable)(id, on, why);
    }

    /// A number behind a word (segments): how many there are of it.
    pub fn count(&self, id: &str, n: Option<usize>) {
        (self.count)(id, n);
    }

    pub fn on_change(&self, f: impl Fn(&str) + 'static) {
        self.s.hear(move |v| f(v));
    }
}

/// One of 2 to 4 with short words, all to be seen: a groove with the chosen stone in it. Also for
/// the inner views of a page.
pub fn seg(name: &str, choices: &[(&str, &str)], now: &str) -> Choice {
    let g = adw::ToggleGroup::builder().homogeneous(true).can_shrink(false).valign(gtk::Align::Center).halign(gtk::Align::Start).build();
    g.add_css_class("k-seg");
    g.update_property(&[gtk::accessible::Property::Label(name)]);
    let mut numbers = HashMap::new();
    for (id, word) in choices {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.set_halign(gtk::Align::Center);
        let l = gtk::Label::new(Some(word));
        let n = gtk::Label::new(None);
        n.add_css_class("k-n");
        n.set_visible(false);
        n.set_valign(gtk::Align::Center);
        b.append(&l);
        b.append(&n);
        g.add(adw::Toggle::builder().name(*id).child(&b).build());
        numbers.insert(id.to_string(), n);
    }
    if now.is_empty() { g.set_active(gtk::INVALID_LIST_POSITION) } else { g.set_active_name(Some(now)) };
    one_stop(&g);
    let s = Told::new(now.to_string());
    let s2 = s.clone();
    g.connect_active_name_notify(move |g| {
        stops(g);
        // (pressed by the person: the keys go on from there)
        if !s2.quiet.get() {
            if let Some(t) = toggles(g).get(g.active() as usize) {
                t.grab_focus();
            }
        }
        if let Some(n) = g.active_name() {
            s2.has(n.into());
        }
    });
    let (g1, g2) = (g.clone(), g.clone());
    Choice {
        root: g.upcast(),
        row: None,
        put: Rc::new(move |id| g1.set_active_name(Some(id).filter(|i| g1.toggle_by_name(i).is_some()))),
        enable: Rc::new(move |id, on, why| {
            if let Some(t) = g2.toggle_by_name(id) {
                t.set_enabled(on);
                t.set_tooltip(if on { "" } else { why });
            }
        }),
        count: Rc::new(move |id, n| {
            if let Some(l) = numbers.get(id) {
                l.set_text(&n.map(|n| n.to_string()).unwrap_or_default());
                l.set_visible(n.is_some());
            }
        }),
        s,
    }
}

/// Like every group of choices: Tab stops once, at the chosen one; the arrows choose. (The widget of
/// libadwaita stops at each of them, and its arrows only move the focus.)
fn one_stop(g: &adw::ToggleGroup) {
    let k = gtk::EventControllerKey::new();
    k.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = g.downgrade();
    k.connect_key_pressed(move |_, key, _, m| {
        use gtk::gdk::Key;
        let Some(g) = w.upgrade().filter(|_| m.is_empty()) else { return glib::Propagation::Proceed };
        let rtl = g.direction() == gtk::TextDirection::Rtl;
        let n = g.n_toggles();
        let now = g.active();
        let from = if now == gtk::INVALID_LIST_POSITION { 0 } else { now };
        let on = |i: &u32| g.toggle(*i).is_some_and(|t| t.is_enabled());
        let to = match key {
            Key::Left | Key::KP_Left if rtl => (from + 1..n).find(on),
            Key::Right | Key::KP_Right if rtl => (0..from).rev().find(on),
            Key::Left | Key::KP_Left | Key::Up => (0..from).rev().find(on),
            Key::Right | Key::KP_Right | Key::Down => (from + 1..n).find(on),
            Key::Home => (0..n).find(on),
            Key::End => (0..n).rev().find(on),
            _ => return glib::Propagation::Proceed,
        };
        if let Some(i) = to {
            g.set_active(i);
            if let Some(t) = toggles(&g).get(i as usize) {
                t.grab_focus();
            }
        }
        glib::Propagation::Stop
    });
    g.add_controller(k);
    g.connect_map(stops);
}

fn toggles(g: &adw::ToggleGroup) -> Vec<gtk::Widget> {
    std::iter::successors(g.first_child(), |c| c.next_sibling()).filter(|c| c.css_name() == "toggle").collect()
}

fn stops(g: &adw::ToggleGroup) {
    let now = g.active();
    for (i, t) in toggles(g).iter().enumerate() {
        t.set_focusable(i as u32 == now || now == gtk::INVALID_LIST_POSITION && i == 0);
    }
}

pub fn seg_row(name: &str, what: &str, choices: &[(&str, &str)], now: &str) -> Choice {
    let mut c = seg(name, choices, now);
    let row = Row::new(Sign::None, name, what);
    row.end(&c.root);
    c.row = Some(row);
    c
}

/// One of 2 to 5 that need a sentence each.
pub fn radio_rows(name: &str, choices: &[(&str, &str, &str)], now: &str) -> Choice {
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).accessible_role(gtk::AccessibleRole::RadioGroup).build();
    b.add_css_class("k-radios");
    b.update_property(&[gtk::accessible::Property::Label(name)]);
    let s = Told::new(now.to_string());
    let mut all: HashMap<String, (gtk::CheckButton, gtk::Label, String)> = HashMap::new();
    // (never shown: a button alone in its group would be drawn as a tick)
    let first = gtk::CheckButton::new();
    for (id, name, what) in choices {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.append(&label(name, &["k-name"]));
        let w = label(what, &["k-what"]);
        w.set_visible(!what.is_empty());
        v.append(&w);
        let c = gtk::CheckButton::builder().child(&v).build();
        c.add_css_class("k-radio");
        c.set_group(Some(&first));
        c.set_active(*id == now);
        c.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(what)]);
        let (s2, id2) = (s.clone(), id.to_string());
        c.connect_toggled(move |c| {
            if c.is_active() {
                s2.has(id2.clone());
            }
        });
        b.append(&c);
        all.insert(id.to_string(), (c, w, what.to_string()));
    }
    let all = Rc::new(all);
    let a2 = all.clone();
    Choice {
        root: b.upcast(),
        row: None,
        put: Rc::new(move |id| match all.get(id) {
            Some((c, ..)) => c.set_active(true),
            // (what is set elsewhere is none of these)
            None => first.set_active(true),
        }),
        enable: Rc::new(move |id, on, why| {
            if let Some((c, l, what)) = a2.get(id) {
                c.set_sensitive(on);
                let t = if on { what.as_str() } else { why };
                l.set_text(t);
                l.set_visible(!t.is_empty());
                c.update_property(&[gtk::accessible::Property::Description(t)]);
            }
        }),
        count: Rc::new(|_, _| {}),
        s,
    }
}

/// So many entries, and the list has a field to search in.
const MANY: usize = 11;

/// One of 5 and more: a list that opens. `choices`: ids with their words. A value that is not among
/// them is shown as set elsewhere and is not lost.
pub fn list_row(name: &str, what: &str, choices: Vec<(String, String)>, now: &str) -> Choice {
    let row = Row::new(Sign::None, name, what);
    let c = list(choices, now);
    row.end(&c.root);
    let w = c.root.downgrade();
    row.on_press(move || {
        if let Some(d) = w.upgrade() {
            d.grab_focus();
            d.activate();
        }
    });
    Choice { row: Some(row), ..c }
}

/// The same without a row of its own: two of them in one row, a table.
pub fn list(choices: Vec<(String, String)>, now: &str) -> Choice {
    let model = gtk::StringList::new(&choices.iter().map(|c| c.1.as_str()).collect::<Vec<_>>());
    let d = gtk::DropDown::new(Some(model.clone()), gtk::Expression::NONE);
    d.add_css_class("k-list");
    if choices.len() >= MANY {
        d.set_enable_search(true);
        d.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
        d.set_expression(Some(gtk::PropertyExpression::new(gtk::StringObject::static_type(), gtk::Expression::NONE, "string")));
    }
    steady(&d, &model);
    let ids = Rc::new(RefCell::new(choices.into_iter().map(|c| c.0).collect::<Vec<String>>()));
    let s = Told::new(now.to_string());
    let (i2, s2) = (ids.clone(), s.clone());
    let d2 = d.clone();
    let put: Rc<dyn Fn(&str)> = Rc::new(move |id| {
        let at = ids.borrow().iter().position(|i| i == id);
        let at = at.unwrap_or_else(|| {
            ids.borrow_mut().push(id.into());
            model.append(&trf("kit.own", &[&crate::widgets::ltr(id)]));
            ids.borrow().len() - 1
        });
        if d2.selected() != at as u32 {
            d2.set_selected(at as u32);
        }
    });
    put(now);
    d.connect_selected_notify(move |d| {
        list_says(d);
        let v = i2.borrow().get(d.selected() as usize).cloned();
        if let Some(v) = v {
            s2.has(v);
        }
    });
    let d3 = d.clone();
    Choice { root: d.upcast(), row: None, put, enable: Rc::new(move |_, on, _| d3.set_sensitive(on)), count: Rc::new(|_, _| {}), s }
}

/// What the list is for, said with the choice it shows (its button has the focus and takes the name
/// of the list).
pub fn list_is(list: &gtk::Widget, name: &str) {
    let Some(d) = list.downcast_ref::<gtk::DropDown>() else { return };
    // (GTK names it after the choice alone; the widget's own name keeps ours for the next choice)
    d.reset_relation(gtk::AccessibleRelation::LabelledBy);
    d.set_widget_name(name);
    list_says(d);
}

fn list_says(d: &gtk::DropDown) {
    let (name, now) = (d.widget_name(), d.selected_item().and_downcast::<gtk::StringObject>().map(|s| s.string()).unwrap_or_default());
    if name != "GtkDropDown" {
        d.update_property(&[gtk::accessible::Property::Label(&crate::widgets::plain(&format!("{name}: {now}")))]);
    }
}

/// As wide as its longest word, in the letters it has here: nothing beside it moves when another is
/// chosen.
fn steady(d: &gtk::DropDown, model: &gtk::StringList) {
    d.set_size_request(rem(9.0), -1);
    let all = model.clone();
    let fit = Rc::new(move |d: &gtk::DropDown| {
        let Some(l) = first_label(d.upcast_ref()) else { return };
        let wide = |t: &str| l.create_pango_layout(Some(t)).pixel_size().0;
        let longest = (0..all.n_items()).filter_map(|i| all.string(i)).map(|t| wide(&t)).max().unwrap_or(0);
        let now = d.selected_item().and_downcast::<gtk::StringObject>().map_or(0, |s| wide(&s.string()));
        d.set_size_request(-1, -1);
        let has = d.measure(gtk::Orientation::Horizontal, -1).1;
        d.set_size_request(rem(9.0).max(has - now + longest + 1).min(rem(22.0)), -1);
    });
    let last = Rc::new(Cell::new(0));
    let (f2, l2) = (fit.clone(), last.clone());
    d.connect_map(move |d| {
        l2.set(rem(1.0));
        f2(d);
    });
    let d2 = d.downgrade();
    crate::theme::follow(d, move |_| {
        if let Some(d) = d2.upgrade().filter(|d| d.is_mapped() && last.get() != rem(1.0)) {
            last.set(rem(1.0));
            fit(&d);
        }
    });
}

/// The first label in `w` (a list's own word).
pub fn first_label(w: &gtk::Widget) -> Option<gtk::Label> {
    let mut c = w.first_child();
    while let Some(x) = c {
        if let Some(l) = x.downcast_ref::<gtk::Label>().cloned().or_else(|| first_label(&x)) {
            return Some(l);
        }
        c = x.next_sibling();
    }
    None
}

// ---------------------------------------------------------------------------------- slider

/// From where to where, in which steps, and what is marked on the way (the usual value).
#[derive(Clone)]
pub struct Amount {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub marks: Vec<f64>,
}

impl Amount {
    pub fn new(min: f64, max: f64, step: f64) -> Amount {
        Amount { min, max, step, marks: vec![] }
    }

    pub fn mark(mut self, at: f64) -> Amount {
        self.marks.push(at);
        self
    }

    fn even(&self, v: f64) -> f64 {
        ((v - self.min) / self.step).round() * self.step + self.min
    }
}

type Say = Rc<dyn Fn(f64) -> String>;
type Moves = Rc<RefCell<Vec<Rc<dyn Fn(f64)>>>>;

/// An amount, at once.
#[derive(Clone)]
pub struct SlideRow {
    pub row: Row,
    pub scale: gtk::Scale,
    value: gtk::Label,
    a: Rc<Amount>,
    say: Say,
    quiet: Rc<Cell<bool>>,
    soon: Soon,
    moves: Moves,
    rests: Moves,
}

/// `ends`: what the two ends mean, where that is not obvious ("" otherwise).
pub fn slide_row(sign: Sign, name: &str, a: Amount, ends: (&str, &str), now: f64, say: impl Fn(f64) -> String + 'static) -> SlideRow {
    let r = slider(Row::new(sign, name, ""), name, a, now, say);
    r.row.end_named(&r.value, None);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.append(&r.scale);
    if ends != ("", "") {
        let l = gtk::CenterBox::new();
        l.add_css_class("k-ends");
        l.set_start_widget(Some(&label(ends.0, &[])));
        l.set_end_widget(Some(&label(ends.1, &[])));
        v.append(&l);
    }
    r.row.under(&v);
    r
}

/// The same on one line: sign, slider, value (volume in a list). `name` is for screen readers.
pub fn slide_line(sign: Sign, name: &str, a: Amount, now: f64, say: impl Fn(f64) -> String + 'static) -> SlideRow {
    let r = slider(Row::new(sign, "", ""), name, a, now, say);
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("k-line");
    r.scale.set_hexpand(true);
    b.append(&r.scale);
    b.append(&r.value);
    r.row.end_named(&b, None);
    r.row.stretch();
    r
}

fn slider(row: Row, name: &str, a: Amount, now: f64, say: impl Fn(f64) -> String + 'static) -> SlideRow {
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, a.min, a.max, a.step);
    s.set_draw_value(false);
    s.add_css_class("k-scale");
    s.set_increments(a.step, a.step * 10.0);
    s.update_property(&[gtk::accessible::Property::Label(name)]);
    for m in &a.marks {
        s.add_mark(*m, gtk::PositionType::Bottom, None);
    }
    // the wheel over it is the page's
    let all = s.observe_controllers();
    for c in (0..all.n_items()).filter_map(|i| all.item(i)).filter_map(|c| c.downcast::<gtk::EventControllerScroll>().ok()).collect::<Vec<_>>() {
        s.remove_controller(&c);
    }
    let say: Say = Rc::new(say);
    let value = gtk::Label::new(None);
    value.add_css_class("k-value");
    value.set_xalign(1.0);
    // as wide as the longest thing it can say
    let steps = ((a.max - a.min) / a.step).round().max(1.0);
    let n = steps.min(64.0) as usize;
    let longest = (0..=n).map(|i| crate::widgets::plain(&say(a.even(a.min + (a.max - a.min) * i as f64 / n as f64))).chars().count()).max().unwrap_or(0);
    value.set_width_chars(longest as i32);
    let r = SlideRow { row, soon: Soon::new(&s), scale: s, value, a: Rc::new(a), say, quiet: Rc::default(), moves: Rc::default(), rests: Rc::default() };
    r.quiet.set(true);
    r.scale.set_value(now);
    r.word();
    r.quiet.set(false);
    let (say, a, quiet, moves, rests, soon, value) = (r.say.clone(), r.a.clone(), r.quiet.clone(), r.moves.clone(), r.rests.clone(), r.soon.clone(), r.value.downgrade());
    r.scale.connect_value_changed(move |s| {
        let x = a.even(s.value());
        let t = say(x);
        if let Some(v) = value.upgrade() {
            v.set_text(&crate::widgets::stat_text(&t));
        }
        s.update_property(&[gtk::accessible::Property::ValueText(&crate::widgets::plain(&t))]);
        if quiet.get() {
            return;
        }
        let to = moves.borrow().clone();
        to.iter().for_each(|f| f(x));
        let to = rests.borrow().clone();
        if !to.is_empty() {
            soon.set(move || to.iter().for_each(|f| f(x)));
        }
    });
    r
}

impl SlideRow {
    fn word(&self) {
        let t = (self.say)(self.value());
        self.value.set_text(&crate::widgets::stat_text(&t));
        self.scale.update_property(&[gtk::accessible::Property::ValueText(&crate::widgets::plain(&t))]);
    }

    pub fn value(&self) -> f64 {
        self.a.even(self.scale.value())
    }

    /// Show a value. While the person's own change is on its way it is not touched.
    pub fn set(&self, v: f64) {
        if self.soon.waits() {
            return;
        }
        let was = self.quiet.replace(true);
        if (self.scale.value() - v).abs() >= self.a.step / 2.0 {
            self.scale.set_value(v);
        }
        self.word();
        self.quiet.set(was);
    }

    /// Every step on the way: a picture that follows, the volume.
    pub fn on_move(&self, f: impl Fn(f64) + 'static) {
        self.moves.borrow_mut().push(Rc::new(f));
    }

    /// It has been still for half a second, or went out of sight: carry it out.
    pub fn on_rest(&self, f: impl Fn(f64) + 'static) {
        self.rests.borrow_mut().push(Rc::new(f));
    }

    /// It keeps its value but has no effect now ("Muted" in the value's place).
    pub fn mute(&self, on: bool, word: &str) {
        self.row.lit(!on);
        if on {
            self.scale.add_css_class("off");
            self.value.set_text(word);
        } else {
            self.scale.remove_css_class("off");
            self.word();
        }
    }
}
