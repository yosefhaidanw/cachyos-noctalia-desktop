use super::*;
use gdk::Key;

#[test]
fn keys_go_in_whole_steps_and_never_past_the_ends() {
    assert_eq!(step(Key::Right, 0.80, false), Some(0.82));
    assert_eq!(step(Key::Right, 0.80, true), Some(0.78));
    assert_eq!(step(Key::Up, 0.80, true), Some(0.82));
    assert_eq!(step(Key::Page_Up, 0.95, false), Some(1.0));
    assert_eq!(step(Key::Page_Down, 0.05, false), Some(0.0));
    // from above 100 % the first step leads into the range
    assert_eq!(step(Key::Up, 1.3, false), Some(1.0));
    assert_eq!(step(Key::Down, 1.3, false), Some(0.98));
    assert_eq!(step(Key::a, 0.5, false), None);
}

fn wait(ms: u64) {
    let done = Rc::new(Cell::new(false));
    let d = done.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || d.set(true));
    while !done.get() {
        glib::MainContext::default().iteration(true);
    }
}

/// The dial in a room, by day and night, in both languages and two sizes; and what it does with a hand,
/// with the page's own news, and with mute. ANDALUS_DIAL_PICTURES=<folder>, on a private screen.
#[test]
#[ignore = "needs a private screen: ANDALUS_DIAL_PICTURES=<folder>"]
fn pictures_and_behaviour() {
    let Some(to) = std::env::var_os("ANDALUS_DIAL_PICTURES").map(std::path::PathBuf::from) else { return };
    adw::init().unwrap();
    crate::theme::start();
    crate::widgets::load_css();
    crate::theme::set_scale(1.0);

    let said = Rc::new(RefCell::new(vec![]));
    let s = said.clone();
    let d = Dial::new(move |x| s.borrow_mut().push(x));
    let win = gtk::Window::builder().default_width(700).default_height(200).child(&d.widget).build();
    win.present();
    wait(400);
    let take = || std::mem::take(&mut *said.borrow_mut());
    d.show("Sample Cloud", 0.8, false);
    assert!(take().is_empty(), "news from outside are not said back");
    // the ends and the middle of the groove, in both directions
    for (dir, quiet, full) in [(gtk::TextDirection::Ltr, 0.0, 1.0), (gtk::TextDirection::Rtl, 1.0, 0.0)] {
        d.groove.set_direction(dir);
        let w = f64::from(d.groove.width());
        assert_eq!((d.groove.value_at(0.0), d.groove.value_at(w), d.groove.value_at(w / 2.0)), (quiet, full, 0.5));
    }
    d.groove.set_direction(gtk::TextDirection::Ltr);
    d.groove.hold(true);
    d.groove.hand(0.4);
    d.show("Sample Cloud", 0.9, false);
    assert_eq!(take(), [Said::Loud(0.4)]);
    assert_eq!(d.groove.imp().value.get(), 0.4, "what comes from outside waits while the hand is on it");
    d.groove.hold(false);
    // mute keeps the value; a hand on it lets the sound be heard again
    d.mute.set_active(true);
    assert_eq!((take(), d.end.visible_child_name().unwrap().as_str()), (vec![Said::Mute(true)], "off"));
    d.show("Sample Cloud", 0.4, true);
    assert!(take().is_empty());
    d.groove.hand(0.5);
    assert_eq!(take(), [Said::Mute(false), Said::Loud(0.5)]);
    assert!(!d.mute.is_active());
    // louder than normal: shown as it is, and one press leads back
    d.show("Sample Cloud", 1.3, false);
    assert!(d.loud.is_visible() && crate::widgets::plain(&d.number.text()) == "130\u{a0}%");
    d.groove.hand(1.0);
    assert_eq!(take(), [Said::Loud(1.0)]);
    assert!(!d.loud.is_visible());
    // nothing moves when the number changes
    wait(100);
    let w = d.groove.width();
    for (v, m) in [(0.0, false), (0.07, false), (1.0, false), (0.3, true)] {
        d.show("Sample Cloud", v, m);
        wait(60);
        assert_eq!(d.groove.width(), w, "{v} {m}");
    }
    win.close();

    {
        for ar in [false, true] {
            crate::i18n::set_arabic(ar);
            gtk::Widget::set_default_direction(if ar { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr });
            for (size, scale, width) in [("1440", 1.0, 900), ("860", 0.86, 560)] {
                crate::theme::set_scale(scale);
                for dark in [false, true] {
                    adw::StyleManager::default().set_color_scheme(if dark { adw::ColorScheme::ForceDark } else { adw::ColorScheme::ForceLight });
                    let all = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(1.0));
                    for m in [gtk::Widget::set_margin_top, gtk::Widget::set_margin_bottom, gtk::Widget::set_margin_start, gtk::Widget::set_margin_end] {
                        m(all.upcast_ref(), theme::rem(1.2));
                    }
                    let mut keep = vec![];
                    for (v, m) in [(0.8, false), (0.08, false), (0.8, true), (1.3, false)] {
                        let d = Dial::new(|_| {});
                        d.show("Sample Cloud", v, m);
                        let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
                        room.add_css_class("room");
                        room.append(&d.widget);
                        all.append(&room);
                        keep.push(d);
                    }
                    let wide = |d: &Rc<Dial>| d.groove.width();
                    let win = adw::Window::builder().default_width(width).content(&all).build();
                    win.present();
                    wait(500);
                    assert!(keep.iter().all(|d| wide(d) == wide(&keep[0])), "muted from the start stands as the others do");
                    let f = to.join(format!("dial-{size}-{}-{}.png", if ar { "ar" } else { "en" }, if dark { "night" } else { "day" }));
                    crate::shot::capture(win.upcast_ref(), &f.to_string_lossy()).unwrap();
                    win.destroy();
                }
            }
        }
    }
}
