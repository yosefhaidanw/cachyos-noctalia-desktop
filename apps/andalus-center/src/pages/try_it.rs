//! "Try it" for the mouse and the touchpad: a small page to scroll, which says how many lines it went,
//! and a field that says what a press was. Only GTK's own events inside our window: no device is
//! read and nothing is kept.
use crate::i18n::{tr, trf, trn};
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const LINES: usize = 60;
/// Two clicks further apart than this were not meant as one.
const TWO: u32 = 1600;
/// So long after the last movement a turn of the wheel is over.
const STILL: Duration = Duration::from_millis(260);

/// What a press was, in the desktop's words: the buttons are named by what they do, so it is right
/// for a left-handed mouse too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Said {
    Click,
    Double,
    /// two clicks that were too slow for a double-click, so many ms apart
    Apart(u32),
    Right,
    Middle,
    Other,
}

/// The clicks so far.
#[derive(Default)]
struct Clicks {
    last: Cell<Option<u32>>,
}

impl Clicks {
    /// `n`: GTK's count of quick clicks in the same place; `at`: the event's time (ms).
    fn press(&self, button: u32, n: i32, at: u32) -> Said {
        let before = self.last.take();
        match button {
            1 if n % 2 == 0 => Said::Double,
            1 => {
                self.last.set(Some(at));
                before.map(|b| at.wrapping_sub(b)).filter(|d| *d <= TWO && n == 1).map_or(Said::Click, Said::Apart)
            }
            2 => Said::Middle,
            3 => Said::Right,
            _ => Said::Other,
        }
    }
}

fn words(s: Said) -> String {
    match s {
        Said::Click => tr("in.click").into(),
        Said::Double => tr("in.double").into(),
        Said::Apart(ms) => trf("in.apart", &[&ltr(&format!("{:.1}", f64::from(ms) / 1000.0))]),
        Said::Right => tr("in.right").into(),
        Said::Middle => tr("in.middle").into(),
        Said::Other => tr("in.other").into(),
    }
}

/// How many lines a way of `px` is, with its arrow; none for less than half a line.
fn moved(px: f64, line: f64) -> Option<(bool, usize)> {
    let n = (px.abs() / line.max(1.0)).round() as usize;
    (n > 0).then_some((px > 0.0, n))
}

/// The room's content. `slower`: leads to "More time to double-click".
pub fn build(slower: impl Fn() + 'static) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("try-it");
    b.set_homogeneous(true);
    b.set_vexpand(false);
    b.append(&page());
    b.append(&field(slower));
    b
}

fn page() -> gtk::Box {
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for i in 1..=LINES {
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        r.add_css_class("try-line");
        let n = label(&ltr(&i.to_string()), &["try-n"]);
        n.set_width_chars(3);
        r.append(&n);
        // (lines of text, not text: there is nothing to read here)
        let ink = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        ink.add_css_class("try-ink");
        ink.set_valign(gtk::Align::Center);
        ink.set_size_request(crate::theme::rem([7.5, 9.0, 6.0, 8.2, 4.6][i % 5]), -1);
        r.append(&ink);
        text.append(&r);
    }
    let s = gtk::ScrolledWindow::builder().child(&text).hscrollbar_policy(gtk::PolicyType::Never).hexpand(true).build();
    s.add_css_class("try-page");
    s.update_property(&[gtk::accessible::Property::Label(tr("in.try_page"))]);
    let said = label(tr("in.try_scroll"), &["try-said"]);
    said.set_wrap(true);
    said.set_valign(gtk::Align::Center);
    said.set_width_chars(9);
    said.set_max_width_chars(9);
    let a = s.vadjustment();
    // (from the middle it goes both ways; at the first frame, when it has its size)
    let placed = Rc::new(Cell::new(false));
    let p2 = placed.clone();
    s.add_tick_callback(move |s, _| {
        let a = s.vadjustment();
        if a.upper() <= a.page_size() || a.page_size() < 1.0 {
            return glib::ControlFlow::Continue;
        }
        a.set_value(((a.upper() - a.page_size()) / 2.0).round());
        p2.set(true);
        glib::ControlFlow::Break
    });
    let from: Rc<Cell<Option<f64>>> = Rc::default();
    let last = Rc::new(Cell::new(f64::NAN));
    let end: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let (w, l2) = (said.downgrade(), last.clone());
    a.connect_value_changed(move |a| {
        let was = l2.replace(a.value());
        if !placed.get() || was.is_nan() {
            return;
        }
        let start = from.get().unwrap_or(was);
        from.set(Some(start));
        if let (Some(l), Some((down, n))) = (w.upgrade(), moved(a.value() - start, a.upper() / LINES as f64)) {
            l.set_label(&format!("{} {}", if down { "↓" } else { "↑" }, trn("in.lines", n, &[])));
        }
        let (f, e) = (from.clone(), end.clone());
        if let Some(t) = end.replace(Some(glib::timeout_add_local_once(STILL, move || {
            f.set(None);
            e.take();
        }))) {
            t.remove();
        }
    });
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.append(&s);
    b.append(&said);
    b
}

fn field(slower: impl Fn() + 'static) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("try-field");
    b.set_focusable(true);
    b.set_accessible_role(gtk::AccessibleRole::Group);
    b.update_property(&[gtk::accessible::Property::Label(tr("in.press"))]);
    let mid = gtk::Box::new(gtk::Orientation::Vertical, 0);
    mid.set_valign(gtk::Align::Center);
    mid.set_vexpand(true);
    let said = label(tr("in.press"), &["try-word"]);
    said.set_xalign(0.5);
    said.set_justify(gtk::Justification::Center);
    said.set_accessible_role(gtk::AccessibleRole::Status);
    // (what may come under it has its place; over it the same, so that the words are in the middle)
    let over = gtk::Box::new(gtk::Orientation::Vertical, 0);
    mid.append(&over);
    mid.append(&said);
    // (its place is kept: nothing moves when it comes)
    let more = widgets::row_button(tr("in.more_time"));
    more.add_css_class("try-more");
    more.set_halign(gtk::Align::Center);
    more.set_opacity(0.0);
    more.set_sensitive(false);
    more.connect_clicked(move |_| slower());
    mid.append(&more);
    let same = gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical);
    same.add_widget(&over);
    same.add_widget(&more);
    b.append(&mid);

    let clicks = Clicks::default();
    let (l, m, me) = (said.downgrade(), more.downgrade(), b.downgrade());
    let g = gtk::GestureClick::builder().button(0).build();
    g.connect_pressed(move |g, n, _, _| {
        let (Some(l), Some(m), Some(me)) = (l.upgrade(), m.upgrade(), me.upgrade()) else { return };
        me.grab_focus();
        let s = clicks.press(g.current_button(), n, g.current_event_time());
        l.set_label(&words(s));
        let show = matches!(s, Said::Apart(_));
        m.set_opacity(f64::from(u8::from(show)));
        m.set_sensitive(show);
    });
    b.add_controller(g);
    let k = gtk::EventControllerKey::new();
    let l = said.downgrade();
    k.connect_key_pressed(move |_, key, _, _| {
        if matches!(key, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter | gtk::gdk::Key::space) {
            if let Some(l) = l.upgrade() {
                l.set_label(tr("in.for_mouse"));
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    b.add_controller(k);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_press_is_named_by_what_it_does() {
        let c = Clicks::default();
        assert_eq!([c.press(1, 1, 1000), c.press(1, 2, 1200)], [Said::Click, Said::Double]);
        assert_eq!(c.press(1, 1, 1500), Said::Click, "after a double-click it begins anew");
        assert_eq!(c.press(1, 1, 2100), Said::Apart(600), "two slow ones");
        assert_eq!(c.press(1, 1, 9000), Said::Click, "long after");
        assert_eq!([c.press(3, 1, 9100), c.press(2, 1, 9200), c.press(8, 1, 9300)], [Said::Right, Said::Middle, Said::Other]);
        assert_eq!(c.press(1, 1, 9400), Said::Click, "another button lay between");
        // the clock of the events begins again after 49 days
        let c = Clicks::default();
        c.press(1, 1, u32::MAX - 99);
        assert_eq!(c.press(1, 1, 600), Said::Apart(700));
    }

    #[test]
    fn a_turn_of_the_wheel_is_counted_in_lines() {
        assert_eq!([moved(60.0, 20.0), moved(-41.0, 20.0), moved(4.0, 20.0)], [Some((true, 3)), Some((false, 2)), None]);
    }
}
