//! Two panels of the picker, in English or Arabic (i18n.rs):
//! - the taskbar settings (the settings popover's Taskbar page): how the Noctalia taskbar behaves
//!   with every taskbar style, applied at once (bars.rs `tune`);
//! - the keyboard shortcuts card: shown the first time the picker opens, then on `?` / F1 or from
//!   the settings. Lists the three global shortcuts and the keys inside the picker, and offers to
//!   take Win+Alt+L back from KDE's keyboard layout switcher when it has it.
use crate::i18n::{direction, is_arabic, t, tn};
use crate::{bars, paths, settings, shortcuts};
use gtk::{gio, glib, prelude::*};
use std::cell::RefCell;
use std::rc::Rc;

pub const CSS: &str = r#"
.andalus-card { background-color: rgba(20, 20, 26, 0.97); color: #ececf1; border-radius: 24px; padding: 30px 34px;
                border: 1px solid rgba(255, 255, 255, 0.10); box-shadow: 0 24px 64px rgba(0, 0, 0, 0.55); }
.andalus-card label { color: #ececf1; }
.andalus-card .card-title { font-size: 22px; font-weight: 800; }
.andalus-card .card-head { font-size: 12px; font-weight: 700; letter-spacing: 1px; color: rgba(236, 236, 241, 0.55);
                           margin-top: 14px; }
.andalus-card .card-what { font-size: 15px; }
.andalus-card .card-note, .andalus-card .tb-note { font-size: 13px; color: rgba(236, 236, 241, 0.62); }
.andalus-card .card-warn { font-size: 13.5px; background-color: rgba(255, 255, 255, 0.07); border-radius: 12px;
                           padding: 10px 14px; }
.andalus-card .key, .andalus-tb .key { font-size: 13px; font-weight: 700; background-color: rgba(255, 255, 255, 0.09);
                border: 1px solid rgba(255, 255, 255, 0.18); border-bottom-width: 2px; border-radius: 8px;
                padding: 2px 9px; min-width: 14px; }
.andalus-card .plus { color: rgba(236, 236, 241, 0.45); margin: 0 4px; }
.andalus-card button.suggested-action { border-radius: 12px; padding: 6px 22px; font-weight: 700;
                background: #f4f4f6; color: #111114; }
.andalus-card button.suggested-action label { color: #111114; }
.andalus-tb .tb-head { font-weight: 700; margin-top: 8px; }
.andalus-tb .tb-note { font-size: 12.5px; opacity: 0.65; }
"#;

/// Give a built panel the UI language's direction, all the way down (GTK does not pass a
/// direction on to children added later). Key chips (class "ltr") stay left to right.
pub fn set_direction_deep(w: &gtk::Widget) {
    set_direction_deep_to(w, direction());
}

pub fn set_direction_deep_to(w: &gtk::Widget, d: gtk::TextDirection) {
    if w.has_css_class("ltr") {
        return;
    }
    w.set_direction(d);
    let mut c = w.first_child();
    while let Some(ch) = c {
        set_direction_deep_to(&ch, d);
        c = ch.next_sibling();
    }
}

/// "Win + Alt + W" as key chips.
fn key_chips(keys: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("ltr"); // keys read left to right in both languages
    for (i, k) in keys.split(" + ").enumerate() {
        if i > 0 {
            let p = gtk::Label::new(Some("+"));
            p.add_css_class("plus");
            row.append(&p);
        }
        let l = gtk::Label::new(Some(k));
        l.add_css_class("key");
        row.append(&l);
    }
    row
}

fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class(class);
    l.set_xalign(0.0);
    l.set_wrap(true);
    l
}

fn marker() -> std::path::PathBuf {
    paths::state_dir().join("shortcuts-card-seen")
}

/// Shown on the first open (until "Don't show this again" is left ticked).
pub fn card_due() -> bool {
    !marker().exists() && std::env::var_os("ANDALUS_NO_CARD").is_none()
}

/// The keyboard shortcuts card. `close` is called when it is dismissed.
pub fn shortcuts_card(close: impl Fn() + 'static) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("andalus-card");
    card.set_direction(direction());
    card.set_halign(gtk::Align::Center);
    card.set_valign(gtk::Align::Center);
    card.set_width_request(560);
    card.append(&label(t("Keyboard shortcuts", "اختصارات لوحة المفاتيح"), "card-title"));
    card.append(&label(&tn("Open {} from anywhere:", "افتح {} من أي مكان:"), "card-note"));
    let grid = gtk::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(22);
    grid.set_margin_top(4);
    for (i, s) in shortcuts::SPECS.iter().enumerate() {
        grid.attach(&key_chips(&shortcuts::display(s.keys)), 0, i as i32, 1, 1);
        grid.attach(&label(if is_arabic() { s.ar } else { s.en }, "card-what"), 1, i as i32, 1, 1);
    }
    card.append(&grid);
    // filled in once the shortcuts were checked (D-Bus, off the UI thread)
    let notice = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.append(&notice);
    fill_notice(&notice);

    card.append(&label(t("IN THE PICKER", "داخل المنتقي"), "card-head"));
    let keys: &[(&str, &str, &str)] = &[
        ("← →", "browse", "التنقل"),
        ("Enter", "apply and close", "تطبيق وإغلاق"),
        ("Space", "apply, stay open", "تطبيق مع البقاء"),
        ("P", "hold to peek", "اضغط مطولًا للمعاينة"),
        ("1 2 3", "switch page", "تبديل الصفحة"),
        ("4  E", "change and arrange widgets", "تعديل الودجتس وترتيبها"),
        ("M", "choose the screen", "اختيار الشاشة"),
        ("S", "settings", "الإعدادات"),
        ("?", "this card", "هذه البطاقة"),
        ("Esc", "close", "إغلاق"),
    ];
    let kg = gtk::Grid::new();
    kg.set_row_spacing(8);
    kg.set_column_spacing(14);
    for (i, (k, en, ar)) in keys.iter().enumerate() {
        let (r, c) = ((i / 2) as i32, (i % 2) as i32 * 2);
        let chip = key_chips(k);
        chip.set_halign(gtk::Align::Start);
        kg.attach(&chip, c, r, 1, 1);
        let l = label(t(en, ar), "card-what");
        l.set_margin_end(18);
        kg.attach(&l, c + 1, r, 1, 1);
    }
    card.append(&kg);

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    foot.set_margin_top(18);
    let again = gtk::CheckButton::with_label(t("Don't show this again", "لا تعرض هذا مجددًا"));
    again.set_active(true);
    again.set_hexpand(true);
    foot.append(&again);
    let ok = gtk::Button::with_label(t("Got it", "حسنًا"));
    ok.add_css_class("suggested-action");
    foot.append(&ok);
    card.append(&foot);
    card.append(&label(
        t("Show it again with  ?  or from the settings.", "اعرضها مجددًا بالضغط على  ?  أو من الإعدادات."),
        "card-note",
    ));
    set_direction_deep(card.upcast_ref());
    let close = Rc::new(close);
    ok.connect_clicked(move |_| {
        let _ = std::fs::create_dir_all(paths::state_dir());
        if again.is_active() {
            let _ = std::fs::write(marker(), b"1\n");
        } else {
            let _ = std::fs::remove_file(marker());
        }
        close();
    });
    card
}

/// Under the list: a shortcut that does not work yet, or one KDE uses for something else (with a
/// button to take it).
fn fill_notice(notice: &gtk::Box) {
    let nb = notice.downgrade();
    glib::spawn_future_local(async move {
        let states = gio::spawn_blocking(|| shortcuts::SPECS.iter().map(shortcuts::check).collect::<Vec<_>>()).await;
        let (Ok(states), Some(notice)) = (states, nb.upgrade()) else { return };
        while let Some(c) = notice.first_child() {
            notice.remove(&c);
        }
        for (s, st) in shortcuts::SPECS.iter().zip(states) {
            let keys = shortcuts::display(s.keys);
            match st {
                shortcuts::State::Taken { name, .. } => {
                    let row = gtk::Box::new(gtk::Orientation::Vertical, 8);
                    row.add_css_class("card-warn");
                    let text = if is_arabic() {
                        format!("‏{keys}‏ مستخدم في KDE لـ «{name}».")
                    } else {
                        format!("{keys} is used by KDE for “{name}”.")
                    };
                    row.append(&label(&text, "card-what"));
                    let b = gtk::Button::with_label(&tn("Use it for {}", "استخدمه لفتح {}"));
                    b.set_halign(gtk::Align::Start);
                    let idx = shortcuts::SPECS.iter().position(|x| x.launcher == s.launcher).unwrap_or(0);
                    let rw = row.downgrade();
                    b.connect_clicked(move |b| {
                        b.set_sensitive(false);
                        let rw = rw.clone();
                        glib::spawn_future_local(async move {
                            let ok = gio::spawn_blocking(move || shortcuts::claim(&shortcuts::SPECS[idx])).await.unwrap_or(false);
                            if let Some(r) = rw.upgrade() {
                                while let Some(c) = r.first_child() {
                                    r.remove(&c);
                                }
                                r.append(&label(
                                    &if ok { tn("Done: the shortcut opens {} now.", "تم: صار الاختصار يفتح {}.") } else { t("That did not work: change it in System Settings › Shortcuts.", "لم ينجح ذلك: غيّره من إعدادات النظام › الاختصارات.").to_string() },
                                    "card-what",
                                ));
                            }
                        });
                    });
                    row.append(&b);
                    set_direction_deep(row.upcast_ref());
                    notice.append(&row);
                }
                shortcuts::State::Broken(_) => {
                    let text = if is_arabic() {
                        format!("‏{keys}‏ لا يعمل بعد: سيعمل بعد تسجيل الخروج والدخول مرة واحدة.")
                    } else {
                        format!("{keys} does not work yet: it will after you log out and in once.")
                    };
                    let l = label(&text, "card-what");
                    l.add_css_class("card-warn");
                    l.set_direction(direction());
                    notice.append(&l);
                }
                shortcuts::State::Custom(_) => {
                    let text = if is_arabic() {
                        format!("‏{keys}‏ غيّرته إلى مفتاح آخر في إعدادات النظام.")
                    } else {
                        format!("{keys}: you set another key in System Settings.")
                    };
                    notice.append(&label(&text, "card-note"));
                }
                _ => {}
            }
        }
    });
}

/// One setting: a label and a dropdown of (value, English, Arabic).
fn choice(grid: &gtk::Grid, row: i32, title: (&'static str, &'static str), opts: &'static [(&'static str, &'static str, &'static str)], cur: &str, set: impl Fn(&str) + 'static) -> gtk::DropDown {
    let l = gtk::Label::new(Some(t(title.0, title.1)));
    l.set_xalign(0.0);
    grid.attach(&l, 0, row, 1, 1);
    let names: Vec<&str> = opts.iter().map(|o| t(o.1, o.2)).collect();
    let dd = gtk::DropDown::from_strings(&names);
    dd.set_selected(opts.iter().position(|o| o.0 == cur).unwrap_or(0) as u32);
    dd.set_hexpand(true);
    dd.connect_selected_notify(move |d| set(opts[d.selected() as usize].0));
    grid.attach(&dd, 1, row, 1, 1);
    dd
}

const STYLE: (&str, &str, &str) = ("", "As the taskbar style does", "كما يفعل نمط الشريط");

/// The Taskbar page of the settings popover. It follows settings.json: `bar tune` and Andalus
/// Center change these settings too.
pub fn taskbar_page() -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    page.add_css_class("andalus-tb");
    page.set_direction(direction());
    let shown = Rc::new(RefCell::new(settings::load().taskbar));
    fill_taskbar_page(&page, &shown);
    let file = gio::File::for_path(crate::paths::settings_file());
    if let Ok(mon) = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, None::<&gio::Cancellable>) {
        let w = page.downgrade();
        mon.connect_changed(move |_, _, _, _| {
            let Some(page) = w.upgrade() else { return };
            let now = settings::load().taskbar;
            if *shown.borrow() != now {
                *shown.borrow_mut() = now;
                while let Some(c) = page.first_child() {
                    page.remove(&c);
                }
                fill_taskbar_page(&page, &shown);
            }
        });
        page.connect_destroy(move |_| {
            mon.cancel();
        });
    }
    page
}

/// `shown`: the settings the page shows.
fn fill_taskbar_page(page: &gtk::Box, shown: &Rc<RefCell<settings::Taskbar>>) {
    let grid = gtk::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(14);
    let head = |text: &str| {
        let l = gtk::Label::new(Some(text));
        l.add_css_class("heading");
        l.set_xalign(0.0);
        l
    };
    page.append(&head(t("Taskbar", "شريط المهام")));
    page.append(&label(
        t(
            "For every taskbar style, applied at once to the one in use.",
            "لكل أنماط شريط المهام، ويُطبَّق فورًا على الشريط الحالي.",
        ),
        "tb-note",
    ));
    page.append(&grid);
    // save, then re-apply the taskbar in use (debounced: dropdowns fire while moving). Only the
    // setting that was touched is written, into the file as it is now.
    let pending = Rc::new(std::cell::Cell::new(0u32));
    let changed = {
        let (shown, pending) = (shown.clone(), pending.clone());
        Rc::new(move |key: &str, value: &str| {
            let _ = shown.borrow_mut().set(key, value);
            let r = settings::edit(|s| {
                let _ = s.taskbar.set(key, value);
            });
            settings::say_not_saved(r.map_err(|e| e.to_string()));
            let l = crate::screens::list();
            crate::screens::update(|st| st.tuned(&crate::screens::Scope::All, key, value, &l));
            let n = pending.get() + 1;
            pending.set(n);
            let pending = pending.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                if pending.get() == n {
                    bars::reapply_async();
                }
            });
        })
    };
    let tb = shown.borrow().clone();
    let mut row = 0;
    macro_rules! pick {
        ($title:expr, $opts:expr, $cur:expr, $key:literal) => {{
            let changed = changed.clone();
            let d = choice(&grid, row, $title, $opts, &$cur, move |v: &str| changed($key, v));
            row += 1;
            d
        }};
    }
    static VIS: [(&str, &str, &str); 4] = [
        STYLE,
        ("always", "Always visible", "ظاهر دائمًا"),
        ("smart", "Hide while windows are open", "يختفي عند وجود نوافذ مفتوحة"),
        ("auto", "Always hide until needed", "مخفي دائمًا حتى تحتاجه"),
    ];
    let vis = pick!(("When windows are open", "عند فتح النوافذ"), &VIS, tb.visibility, "visibility");
    static SPACE: [(&str, &str, &str); 3] = [
        STYLE,
        ("reserve", "Windows stop at the taskbar", "تتوقف النوافذ عند الشريط"),
        ("overlap", "Windows can go under it", "يمكن للنوافذ أن تمر تحته"),
    ];
    let space = pick!(("Room for windows", "مساحة النوافذ"), &SPACE, tb.space, "space");
    static DELAY: [(&str, &str, &str); 4] = [
        STYLE,
        ("0", "Hide at once", "يختفي فورًا"),
        ("350", "Hide after a moment", "يختفي بعد لحظة"),
        ("1000", "Hide after a second", "يختفي بعد ثانية"),
    ];
    let delay = pick!(("Hiding", "الإخفاء"), &DELAY, tb.delay_ms.map(|d| d.to_string()).unwrap_or_default(), "delay_ms");
    static POS: [(&str, &str, &str); 5] = [
        STYLE,
        ("bottom", "Bottom", "أسفل"),
        ("top", "Top", "أعلى"),
        ("left", "Left", "يسار"),
        ("right", "Right", "يمين"),
    ];
    pick!(("Position", "الموضع"), &POS, tb.position, "position");
    static RAIL: [(&str, &str, &str); 2] = [("left", "Left edge", "الحافة اليسرى"), ("right", "Right edge", "الحافة اليمنى")];
    let rail = pick!(("Side Rail edge", "حافة الشريط الجانبي"), &RAIL, tb.rail_side, "rail_side");
    rail.set_tooltip_text(Some(t(
        "Which side the Side Rail style sits on (a Position other than the style's own wins)",
        "الجانب الذي يظهر عليه نمط الشريط الجانبي (يتقدّم عليه اختيار «الموضع» إن غيّرته)",
    )));
    static SIZE: [(&str, &str, &str); 3] = [STYLE, ("compact", "Compact", "مدمج"), ("large", "Large", "كبير")];
    pick!(("Size", "الحجم"), &SIZE, tb.size, "size");
    static SHAPE: [(&str, &str, &str); 3] = [
        STYLE,
        ("floating", "Floating, away from the edge", "عائم بعيدًا عن الحافة"),
        ("attached", "Attached to the edge", "ملتصق بالحافة"),
    ];
    pick!(("Shape", "الشكل"), &SHAPE, tb.shape, "shape");
    static OPACITY: [(&str, &str, &str); 5] = [
        STYLE,
        ("1.0", "Solid", "معتم"),
        ("0.85", "85 %", "85 %"),
        ("0.7", "70 %", "70 %"),
        ("0.5", "50 %", "50 %"),
    ];
    pick!(("Background", "الخلفية"), &OPACITY, tb.opacity.map(|o| format!("{o:?}")).unwrap_or_default(), "opacity");
    static SCREENS: [(&str, &str, &str); 2] = [("all", "On every screen", "على كل الشاشات"), ("primary", "On the main screen only", "على الشاشة الرئيسية فقط")];
    pick!(("Screens", "الشاشات"), &SCREENS, tb.screens, "screens");

    type Check = (&'static str, &'static str, bool, &'static str);
    let checks: [Check; 3] = [
        ("Make room for it only while it is shown", "أفسح له المكان فقط وهو ظاهر", tb.reserve_while_shown, "reserve_while_shown"),
        ("Show it for a moment when switching desktops", "أظهره لحظة عند التبديل بين أسطح المكتب", tb.show_on_workspace_switch, "show_on_workspace_switch"),
        ("Keep it above full-screen apps", "أبقِه فوق التطبيقات بملء الشاشة", tb.above_fullscreen, "above_fullscreen"),
    ];
    let mut hide_checks = vec![];
    for (i, (en, ar, on, key)) in checks.into_iter().enumerate() {
        let c = gtk::CheckButton::with_label(t(en, ar));
        c.set_active(on);
        let changed = changed.clone();
        c.connect_toggled(move |c| changed(key, if c.is_active() { "true" } else { "false" }));
        grid.attach(&c, 0, row, 2, 1);
        row += 1;
        if i < 2 {
            hide_checks.push(c);
        }
    }
    page.append(&label(
        t(
            "A hidden taskbar comes back when the pointer touches its edge of the screen.",
            "يعود الشريط المخفي عندما يلمس المؤشر حافة الشاشة التي هو عليها.",
        ),
        "tb-note",
    ));
    // what applies to what: room for windows with a visible bar, hiding options with a hiding one
    let sync = {
        let (space, delay) = (space.clone(), delay.clone());
        let checks = hide_checks.clone();
        move |vis: &str| {
            let hiding = vis != "always";
            space.set_sensitive(vis == "always" || vis.is_empty());
            delay.set_sensitive(hiding);
            for c in &checks {
                c.set_sensitive(hiding);
            }
        }
    };
    sync(&tb.visibility);
    vis.connect_selected_notify(move |d| sync(VIS[d.selected() as usize].0));
    let reset = gtk::Button::with_label(t("Use each style's own behaviour", "استخدم سلوك كل نمط كما هو"));
    reset.set_halign(gtk::Align::Start);
    reset.set_margin_top(6);
    {
        let grid = grid.downgrade();
        reset.connect_clicked(move |_| {
            // (also what only a file or the command line can say, like an opacity of 0.42)
            settings::say_not_saved(settings::edit(|s| s.taskbar = settings::Taskbar::default()).map_err(|e| e.to_string()));
            crate::screens::update(|st| st.tune.clear());
            bars::reapply_async();
            // setting the widgets back saves and re-applies through their handlers
            let Some(grid) = grid.upgrade() else { return };
            let mut w = grid.first_child();
            while let Some(c) = w {
                if let Some(d) = c.downcast_ref::<gtk::DropDown>() {
                    d.set_selected(0);
                } else if let Some(cb) = c.downcast_ref::<gtk::CheckButton>() {
                    let label = cb.label().unwrap_or_default();
                    cb.set_active(label == t("Show it for a moment when switching desktops", "أظهره لحظة عند التبديل بين أسطح المكتب"));
                }
                w = c.next_sibling();
            }
        });
    }
    page.append(&reset);
    set_direction_deep(page.upcast_ref());
}
