//! "At hand" on Home: what one opens often, and how it stands, without a press. A press always opens
//! its part. Which six: the first there are on this PC, or the person's own choice ("Change…").
use super::home::{heading, room, short};
use crate::glance::{self, Short};
use crate::glyph::Glyph;
use crate::i18n::tr;
use crate::kit::*;
use crate::order::Part;
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

/// How many there is room for.
const SIX: usize = 6;
/// So often it is asked again while it can be seen (glance reads only what is old).
const AGAIN: Duration = Duration::from_secs(10);
/// After this long, no answer is an answer.
const PATIENCE: Duration = Duration::from_secs(4);

type Ask = fn(&Rc<Studio>) -> Short;

/// Something that can be at hand.
struct Door {
    /// the part it opens (order.rs)
    id: &'static str,
    icon: &'static str,
    /// how it stands, and the words for when that is not known. None: only its name.
    state: Option<(Ask, &'static str)>,
}

const fn door(id: &'static str, icon: &'static str, state: Option<(Ask, &'static str)>) -> Door {
    Door { id, icon, state }
}

// (start: with its page)
static DOORS: [Door; 9] = [
    door("sound", "speaker", Some((glance::sound, "h7.unknown"))),
    door("net", "net", Some((glance::net, "h7.unknown"))),
    door("bluetooth", "headset", Some((glance::bluetooth, "h7.no_bluetooth"))),
    door("night", "moon", Some((glance::night, "h7.unknown"))),
    door("mine", "mouse", Some((glance::mine, "h7.nothing_connected"))),
    door("phone", "phone", Some((glance::phone, "h7.no_phone"))),
    door("screens", "look", Some((glance::screens, "h7.unknown"))),
    door("printers", "print", Some((glance::printers, "h7.no_printer"))),
    door("startup", "bolt", None),
];

const DESK: [&str; 9] = ["sound", "net", "bluetooth", "night", "mine", "phone", "screens", "printers", "startup"];
const LAPTOP: [&str; 9] = ["sound", "net", "bluetooth", "screens", "night", "phone", "mine", "printers", "startup"];

/// Every door in the order for this kind of PC.
fn order(laptop: bool) -> &'static [&'static str; 9] {
    if laptop { &LAPTOP } else { &DESK }
}

/// Those shown: the chosen ones, else the first six there are.
fn shown(chosen: &[String], laptop: bool, there: impl Fn(&str) -> bool) -> Vec<&'static str> {
    let all = order(laptop).iter().copied();
    let own: Vec<_> = all.clone().filter(|id| chosen.iter().any(|c| c == id)).take(SIX).collect();
    if own.is_empty() { all.filter(|id| there(id)).take(SIX).collect() } else { own }
}

/// Is there Bluetooth here, also when it is switched off? (All the others are there on any PC.)
fn there(id: &str) -> bool {
    let any = |dir: &str, f: &dyn Fn(&std::path::Path) -> bool| std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| f(&e.path()));
    id != "bluetooth" || fake().is_some() || any("/sys/class/bluetooth", &|_| true) || any("/sys/class/rfkill", &|p| std::fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim() == "bluetooth"))
}

fn laptop() -> bool {
    super::machine::found().battery
}

/// For pictures: ANDALUS_HOME_FAKE = {"sound": ["Speakers, 62 %", false], …}
fn fake() -> Option<BTreeMap<String, (String, bool)>> {
    serde_json::from_str(&std::env::var("ANDALUS_HOME_FAKE").ok()?).ok()
}

fn part(id: &str) -> Option<&'static Part> {
    crate::order::all().map(|x| x.1).find(|p| p.id == id)
}

/// A door on the page, and what tells it how things stand.
type Tell = Box<dyn Fn(&Rc<Studio>, bool)>;

fn one(st: &Rc<Studio>, d: &'static Door, p: &'static Part) -> (gtk::Button, gtk::Box, Tell) {
    // (the phone's whole name would leave no room for which phone, and how full it is)
    let name = tr(if d.id == "phone" { "h7.phone" } else { p.name });
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.append(&Glyph::new(d.icon, 20));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.add_css_class("hand-words");
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    words.append(&short(name, "thing-title"));
    let fake = fake();
    let state = (d.state.is_some() || fake.is_some()).then(|| {
        let l = short("", "hand-state");
        l.set_hexpand(true);
        // (a number stands at the end: a long name gives way before it)
        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        words.append(&l);
        l
    });
    line.append(&words);
    let b = gtk::Button::builder().child(&line).build();
    b.add_css_class("hand-door");
    b.update_property(&[gtk::accessible::Property::Label(name)]);
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go_part(p);
        }
    });
    let b2 = b.downgrade();
    let tell = move |st: &Rc<Studio>, patient: bool| {
        let (Some(b), Some(l)) = (b2.upgrade(), &state) else { return };
        let (said, none) = match (&fake, d.state) {
            (Some(f), _) => (f.get(d.id).cloned(), "h7.unknown"),
            (None, Some((ask, none))) => (ask(st), none),
            (None, None) => return,
        };
        let (text, look) = said.unwrap_or_else(|| (if patient { "" } else { tr(none) }.into(), false));
        l.set_text(&text);
        l.set_tooltip_text(Some(&text));
        if look { l.add_css_class("look") } else { l.remove_css_class("look") }
        b.update_property(&[gtk::accessible::Property::Description(&widgets::plain(&text))]);
    };
    (b, words, Box::new(tell))
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let r = room();
    r.add_css_class("hand");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let h = heading(tr("h7.hand"));
    h.set_hexpand(true);
    top.append(&h);
    let change = gtk::Button::with_label(tr("h7.change"));
    change.add_css_class("flat");
    change.add_css_class("more-link");
    change.set_valign(gtk::Align::Center);
    top.append(&change);
    r.append(&top);
    let g = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).homogeneous(true).vexpand(true).build();
    g.set_activate_on_single_click(false);
    let all: Rc<RefCell<Vec<(gtk::Box, Tell)>>> = Rc::default();
    let patient = Rc::new(Cell::new(true));

    let me = g.downgrade();
    let lay: Rc<dyn Fn(Width)> = {
        let all = all.clone();
        Rc::new(move |w| {
            let Some(g) = me.upgrade() else { return };
            let small = w == Width::Small;
            let n = if small { 3 } else { 1 };
            g.set_max_children_per_line(n);
            g.set_min_children_per_line(n);
            // (in a small window beside the name: two lines for each would push the last room out)
            for (words, _) in all.borrow().iter() {
                words.set_orientation(if small { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical });
            }
        })
    };
    let (w, all2, patient2) = (Rc::downgrade(st), all.clone(), patient.clone());
    let tell = Rc::new(move || {
        if let Some(st) = w.upgrade() {
            all2.borrow().iter().for_each(|(_, f)| f(&st, patient2.get()));
        }
    });
    let (me, w, tell2, lay2) = (g.downgrade(), Rc::downgrade(st), tell.clone(), lay.clone());
    let fill: Rc<dyn Fn()> = Rc::new(move || {
        let (Some(g), Some(st)) = (me.upgrade(), w.upgrade()) else { return };
        g.remove_all();
        all.borrow_mut().clear();
        for id in shown(&st.settings.borrow().hand, laptop(), there) {
            let (Some(d), Some(p)) = (DOORS.iter().find(|d| d.id == id), part(id)) else { continue };
            let (b, words, f) = one(&st, d, p);
            g.append(&b);
            if let Some(c) = b.parent() {
                c.set_focusable(false);
            }
            all.borrow_mut().push((words, f));
        }
        lay2(theme::width());
        tell2();
    });
    fill();
    theme::follow(&g, move |w| lay(w));
    let f = tell.clone();
    glance::follow(&g, move || f());
    let (f, me) = (tell.clone(), g.downgrade());
    glib::timeout_add_local_once(PATIENCE, move || {
        patient.set(false);
        if me.upgrade().is_some() {
            f();
        }
    });
    let me = g.downgrade();
    glib::timeout_add_local(AGAIN, move || {
        let Some(g) = me.upgrade() else { return glib::ControlFlow::Break };
        if g.is_mapped() {
            tell();
        }
        glib::ControlFlow::Continue
    });
    let w = Rc::downgrade(st);
    let open = move || {
        if let Some(st) = w.upgrade() {
            choose(&st, fill.clone());
        }
    };
    // (for pictures)
    if std::env::var("ANDALUS_CENTER_OPEN").is_ok_and(|v| v == "hand") {
        glib::timeout_add_local_once(Duration::from_secs(1), open.clone());
    }
    change.connect_clicked(move |_| open());
    r.append(&g);
    r.upcast()
}

/// Which are at hand: works at once.
fn choose(st: &Rc<Studio>, changed: Rc<dyn Fn()>) {
    let d = adw::Dialog::builder().title(tr("h7.hand_title")).content_width(theme::rem(30.0)).build();
    let g = group("", tr("h7.hand_d"));
    let rows: Rc<Vec<(&'static str, SwitchRow)>> = Rc::new(
        order(laptop())
            .iter()
            .filter_map(|id| {
                let (x, p) = (DOORS.iter().find(|d| d.id == *id)?, part(id)?);
                let row = switch_row(Sign::Glyph(x.icon), tr(p.name), "", false);
                // (the switch says it; a word beside it nine times would only repeat)
                row.words("", "");
                g.add(&row.row);
                Some((*id, row))
            })
            .collect(),
    );
    let show: Rc<dyn Fn()> = {
        let (rows, w) = (Rc::downgrade(&rows), Rc::downgrade(st));
        Rc::new(move || {
            let (Some(rows), Some(st)) = (rows.upgrade(), w.upgrade()) else { return };
            let on = shown(&st.settings.borrow().hand, laptop(), there);
            for (id, r) in rows.iter() {
                let is = on.contains(id);
                r.set(is);
                r.row.why_not(match on.len() {
                    SIX.. if !is => Some(tr("h7.hand_six")),
                    1 if is => Some(tr("h7.hand_one")),
                    _ => None,
                });
            }
        })
    };
    show();
    for (id, r) in rows.iter() {
        let (w, show, changed, id) = (Rc::downgrade(st), show.clone(), changed.clone(), *id);
        r.on_change(move |on| {
            let Some(st) = w.upgrade() else { return };
            let mut v: Vec<String> = shown(&st.settings.borrow().hand, laptop(), there).iter().map(|s| s.to_string()).collect();
            v.retain(|x| x != id);
            if on {
                v.push(id.to_string());
            }
            st.settings.borrow_mut().hand = v;
            st.settings.borrow().save();
            changed();
            // (not from inside the switch's own signal)
            let show = show.clone();
            glib::idle_add_local_once(move || show());
        });
    }
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.add_css_class("hand-choose");
    body.append(&g.root);
    let end = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    end.add_css_class("hand-end");
    let first = quiet_button(tr("h7.hand_first"));
    let w = Rc::downgrade(st);
    first.connect_clicked(move |_| {
        let Some(st) = w.upgrade() else { return };
        st.settings.borrow_mut().hand.clear();
        st.settings.borrow().save();
        changed();
        show();
    });
    end.append(&first);
    let gap = label("", &[]);
    gap.set_hexpand(true);
    end.append(&gap);
    let done = main_button(tr("kit.done"));
    let w = d.downgrade();
    done.connect_clicked(move |_| {
        if let Some(d) = w.upgrade() {
            d.close();
        }
    });
    end.append(&done);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&widgets::header(&d));
    tv.set_content(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&body).build()));
    tv.add_bottom_bar(&end);
    d.set_child(Some(&tv));
    // (the rows live as long as the dialog)
    let keep = RefCell::new(Some(rows));
    d.connect_closed(move |_| drop(keep.take()));
    d.present(Some(&st.host));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_that_exist_or_those_chosen() {
        let own = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(shown(&[], false, |_| true), ["sound", "net", "bluetooth", "night", "mine", "phone"]);
        assert_eq!(shown(&[], false, |id| id != "bluetooth"), ["sound", "net", "night", "mine", "phone", "screens"]);
        assert_eq!(shown(&[], true, |_| true), ["sound", "net", "bluetooth", "screens", "night", "phone"]);
        // in their usual order, whatever was pressed first; what is chosen stays, there or not
        assert_eq!(shown(&own(&["printers", "bluetooth", "gone"]), false, |id| id != "bluetooth"), ["bluetooth", "printers"]);
        assert_eq!(shown(&own(&["gone"]), false, |_| true).len(), SIX);
        assert_eq!(shown(&own(&DESK), false, |_| true).len(), SIX);
    }

    #[test]
    fn every_door_leads_to_a_part() {
        for l in [DESK, LAPTOP] {
            for id in l {
                assert!(part(id).is_some() && DOORS.iter().any(|d| d.id == id), "{id}");
            }
        }
    }
}
