//! What can be done with an app of "Top apps": a small panel in the middle of its card, with Close, Pause and
//! Force close.
//!
//! - **Close** is what the window's ✕ does: KWin is asked to close the app's windows, so an app with
//!   something unsaved can ask about it. An app without a window (in the tray, in the background) is
//!   asked to end (SIGTERM). Is there a KWin that does not answer, nothing is done and it is said.
//! - **Pause** stops it where it is (SIGSTOP); **Resume** lets it go on.
//! - **Force close** (SIGKILL) needs a second press, after a warning.
//!
//! The panel lies on a surface over the screen that darkens the card under it, and the rest a little:
//! it is seen at once that it is above them. A press beside it, Esc or its ✕ leave
//! it, and nothing under it is pressed by that. Which processes are meant, and why no other one can
//! be hit: `procs::signal`.
use crate::procs::{self, Do, Id};
use crate::{noctalia, screens};
use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const WIDTH: i32 = 340;
const GAP: i32 = 14;
/// How dark the screen gets under the panel, and the card on top of that.
const SHADE: (f64, f64) = (0.22, 0.48);

const CSS: &str = r#"
window.andalus-app-menu { background: none; font-family: "Inter Display", "Inter", "Noto Sans Arabic", sans-serif; font-size: 15px; }
@keyframes app-menu-in { from { opacity: 0; } to { opacity: 1; } }
.andalus-app-menu .shade, .app-menu { animation: app-menu-in 140ms ease-out; }
.app-menu { background-color: alpha(@window_bg_color, 0.975); color: @window_fg_color; border-radius: 22px; border: 1px solid alpha(@window_fg_color, 0.12);
            box-shadow: 0 14px 40px alpha(black, 0.45); padding: 14px; }
.app-menu .name { font-size: 17px; font-weight: 700; }
.app-menu .about { font-size: 13px; color: alpha(@window_fg_color, 0.66); }
.app-menu .letter { min-width: 38px; min-height: 38px; border-radius: 11px; background-color: alpha(@accent_bg_color, 0.85); color: @accent_fg_color; font-weight: 700; }
.app-menu button { background-image: none; background-color: alpha(@window_fg_color, 0.06); color: @window_fg_color; border: 1px solid transparent; box-shadow: none; text-shadow: none; }
.app-menu button:hover { background-color: alpha(@window_fg_color, 0.13); }
.app-menu button:focus-visible { outline: 2px solid @accent_color; outline-offset: 1px; }
.app-menu button.act { border-radius: 14px; padding: 9px 12px; min-height: 40px; }
.app-menu button.act .what { font-weight: 650; }
.app-menu button.act.danger image, .app-menu button.act.danger .what { color: mix(#e5484d, @window_fg_color, 0.35); }
.app-menu button.leave { background-color: transparent; border-radius: 99px; min-width: 30px; min-height: 30px; padding: 0; }
.app-menu button.leave:hover { background-color: alpha(@window_fg_color, 0.10); }
.app-menu button.answer { min-height: 42px; border-radius: 14px; font-weight: 650; }
.app-menu button.destructive-action { background-color: #C6393F; color: white; }
.app-menu button.destructive-action:hover { background-color: #B12F35; }
.app-menu .warning { font-size: 14.5px; }
"#;

/// Where the panel opens, and what for.
pub struct At {
    /// the screen's connector
    pub on: String,
    /// the card on that screen, and how round its corners are
    pub card: [f64; 4],
    pub round: f64,
    pub arabic: bool,
}

thread_local! {
    static OPEN: RefCell<Option<gtk::Window>> = const { RefCell::new(None) };
    /// apps that were asked to close, and when: a second look says so
    static ASKED: RefCell<Vec<(String, i64)>> = const { RefCell::new(vec![]) };
}

/// Was this app asked to close a moment ago?
pub fn closing(key: &str) -> bool {
    asked_within(key, 6_000_000)
}

fn asked_within(key: &str, us: i64) -> bool {
    ASKED.with(|a| a.borrow().iter().any(|(k, at)| k == key && glib::monotonic_time() - at < us))
}

fn leave() {
    if let Some(w) = OPEN.with(|o| o.borrow_mut().take()) {
        // (not from within its own signal)
        glib::idle_add_local_once(move || w.destroy());
    }
}

/// Where a panel of this size stands: in the middle of the card, and on the screen in any case.
pub fn middle(card: [f64; 4], (w, h): (i32, i32), screen: (i32, i32)) -> (i32, i32) {
    let on = |from: f64, long: f64, size: i32, all: i32| ((from + long / 2.0) as i32 - size / 2).clamp(GAP, (all - size - GAP).max(GAP));
    (on(card[0], card[2], w, screen.0), on(card[1], card[3], h, screen.1))
}

fn words(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class(class);
    l.set_xalign(0.0);
    l.set_wrap(true);
    l
}

fn act(icon: &str, what: &str, how: &str) -> gtk::Button {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&gtk::Image::from_icon_name(icon));
    let two = gtk::Box::new(gtk::Orientation::Vertical, 1);
    two.append(&words(what, "what"));
    let how_l = words(how, "about");
    how_l.set_max_width_chars(34);
    two.append(&how_l);
    row.append(&two);
    let b = gtk::Button::new();
    b.set_child(Some(&row));
    b.add_css_class("act");
    b.update_property(&[gtk::accessible::Property::Label(what), gtk::accessible::Property::Description(how)]);
    b
}

fn picture(a: &procs::App) -> gtk::Widget {
    let img = if a.icon.starts_with('/') {
        gdk::Texture::from_filename(&a.icon).ok().map(|t| gtk::Image::from_paintable(Some(&t)))
    } else {
        gdk::Display::default().filter(|d| !a.icon.is_empty() && gtk::IconTheme::for_display(d).has_icon(&a.icon)).map(|_| gtk::Image::from_icon_name(&a.icon))
    };
    match img {
        Some(i) => {
            i.set_pixel_size(38);
            i.upcast()
        }
        None => {
            let l = gtk::Label::new(Some(&a.name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect::<String>()));
            l.add_css_class("letter");
            l.set_valign(gtk::Align::Center);
            l.upcast()
        }
    }
}

/// "4 processes", "عمليتان".
fn count(n: usize, ar: bool) -> String {
    match (ar, n) {
        (false, 1) => "1 process".into(),
        (false, _) => format!("{n} processes"),
        (true, 1) => "عملية واحدة".into(),
        (true, 2) => "عمليتان".into(),
        (true, 3..=10) => format!("{n} عمليات"),
        _ => format!("{n} عملية"),
    }
}

/// The panel's content; `leave` closes it, `todo` does what was pressed.
fn panel(a: &procs::App, ar: bool, asked: bool, leave: Rc<dyn Fn()>, todo: Rc<dyn Fn(Do)>) -> (gtk::Box, gtk::Stack) {
    let t = |en: &'static str, a: &'static str| if ar { a } else { en };
    let p = gtk::Box::new(gtk::Orientation::Vertical, 12);
    p.add_css_class("app-menu");
    p.set_width_request(WIDTH);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    head.append(&picture(a));
    let two = gtk::Box::new(gtk::Orientation::Vertical, 1);
    two.set_hexpand(true);
    two.set_valign(gtk::Align::Center);
    let name = words(&a.name, "name");
    name.set_wrap(false);
    name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    two.append(&name);
    let mut about = format!("{}  ·  \u{2066}{}\u{2069}", count(a.procs.len(), ar), crate::widgets::memory_text(a.mem));
    if a.paused {
        about = format!("{}  ·  {about}", t("Paused", "متوقف مؤقتًا"));
    }
    two.append(&words(&about, "about"));
    head.append(&two);
    let x = gtk::Button::from_icon_name("window-close-symbolic");
    x.add_css_class("leave");
    x.set_valign(gtk::Align::Start);
    x.set_tooltip_text(Some(t("Leave  (Esc)", "خروج  (Esc)")));
    x.update_property(&[gtk::accessible::Property::Label(t("Leave", "خروج"))]);
    x.connect_clicked(move |_| leave());
    head.append(&x);
    p.append(&head);

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(120);
    let acts = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if asked {
        let n = words(t("It was asked to close and is still open: it may be asking you something, or it stays in the tray.", "طُلب منه الإغلاق وما زال مفتوحًا: ربما يسألك عن شيء، أو يبقى في شريط النظام."), "about");
        n.set_margin_bottom(4);
        n.set_max_width_chars(40);
        acts.append(&n);
    }
    let close = act("window-close-symbolic", t("Close", "إغلاق"), t("As its own ✕ does; it can ask you to save", "مثل زر ✕ في نافذته، ويمكنه أن يسألك عن الحفظ"));
    let (pause, on_pause) = if a.paused {
        (act("media-playback-start-symbolic", t("Resume", "متابعة"), t("It goes on where it stopped", "يكمل من حيث توقف")), Do::Resume)
    } else {
        (act("media-playback-pause-symbolic", t("Pause", "إيقاف مؤقت"), t("It stands still until you resume it", "يتجمد مكانه حتى تتابعه")), Do::Pause)
    };
    let force = act("process-stop-symbolic", t("Force close…", "إغلاق إجباري…"), t("For an app that no longer answers", "لتطبيق لم يعد يستجيب"));
    force.add_css_class("danger");
    for (b, what) in [(&close, Do::End), (&pause, on_pause)] {
        let todo = todo.clone();
        b.connect_clicked(move |_| todo(what));
    }
    for b in [&close, &pause, &force] {
        acts.append(b);
    }
    stack.add_named(&acts, Some("acts"));

    let sure = gtk::Box::new(gtk::Orientation::Vertical, 14);
    sure.set_valign(gtk::Align::Center);
    let w = words(&t("Force close {}? What is not saved in it is lost.", "إغلاق {} إجباريًا؟ كل ما لم تحفظه فيه سيضيع.").replace("{}", &format!("\u{2068}{}\u{2069}", a.name)), "warning");
    w.set_max_width_chars(36);
    sure.append(&w);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_homogeneous(true);
    let (yes, no) = (gtk::Button::with_label(t("Force close", "إغلاق إجباري")), gtk::Button::with_label(t("Back", "رجوع")));
    yes.add_css_class("destructive-action");
    for b in [&yes, &no] {
        b.add_css_class("answer");
        row.append(b);
    }
    sure.append(&row);
    stack.add_named(&sure, Some("sure"));
    let (s, back) = (stack.clone(), no.clone());
    force.connect_clicked(move |_| {
        s.set_visible_child_name("sure");
        // (Enter twice is not "yes")
        back.grab_focus();
    });
    let (s, f) = (stack.clone(), force.clone());
    no.connect_clicked(move |_| {
        s.set_visible_child_name("acts");
        f.grab_focus();
    });
    yes.connect_clicked(move |_| todo(Do::Kill));
    p.append(&stack);
    p.set_direction(if ar { gtk::TextDirection::Rtl } else { gtk::TextDirection::Ltr });
    crate::panels::set_direction_deep_to(p.upcast_ref(), p.direction());
    (p, stack)
}

fn css_once() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let p = gtk::CssProvider::new();
        p.load_from_string(CSS);
        if let Some(d) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        }
    });
}

/// The panel at its place, in a layer that takes the whole screen.
fn laid(a: &procs::App, at: &At, asked: bool, leave: Rc<dyn Fn()>, todo: Rc<dyn Fn(Do)>) -> (gtk::Overlay, gtk::Stack) {
    css_once();
    let (p, stack) = panel(a, at.arabic, asked, leave.clone(), todo);
    let over = gtk::Overlay::new();
    over.set_direction(gtk::TextDirection::Ltr);
    let ground = gtk::DrawingArea::new();
    ground.add_css_class("shade");
    let (card, round) = (at.card, at.round);
    ground.set_draw_func(move |_, c, _, _| {
        let [x, y, w, h] = card;
        c.set_source_rgba(0.0, 0.0, 0.0, SHADE.0);
        let _ = c.paint();
        let r = round.min(w / 2.0).min(h / 2.0);
        let q = std::f64::consts::FRAC_PI_2;
        c.new_sub_path();
        for (k, (cx, cy)) in [(x + w - r, y + r), (x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r)].into_iter().enumerate() {
            c.arc(cx, cy, r, q * (k as f64 - 1.0), q * k as f64);
        }
        c.close_path();
        c.set_source_rgba(0.0, 0.0, 0.0, SHADE.1);
        let _ = c.fill();
    });
    let g = gtk::GestureClick::new();
    g.set_button(0);
    g.connect_pressed(move |_, _, _, _| leave());
    ground.add_controller(g);
    over.set_child(Some(&ground));
    over.add_overlay(&p);
    over.connect_get_child_position(move |o, w| {
        let pw = WIDTH.max(w.measure(gtk::Orientation::Horizontal, -1).1);
        let ph = w.measure(gtk::Orientation::Vertical, pw).1;
        let (x, y) = middle(card, (pw, ph), (o.width(), o.height()));
        Some(gdk::Rectangle::new(x, y, pw, ph))
    });
    (over, stack)
}

/// Open it; `gone` is called when it is left, whatever was chosen.
pub fn open(app: &gtk::Application, at: At, a: procs::App, gone: impl Fn() + 'static) {
    leave();
    if a.procs.is_empty() {
        return gone();
    }
    let Some(mon) = screens::monitor(&at.on) else { return gone() };
    let win = gtk::Window::new();
    win.set_application(Some(app));
    win.add_css_class("andalus-app-menu");
    win.init_layer_shell();
    win.set_monitor(Some(&mon));
    win.set_layer(Layer::Overlay);
    win.set_namespace(Some("andalus-app-menu"));
    for e in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        win.set_anchor(e, true);
    }
    win.set_exclusive_zone(-1);
    win.set_keyboard_mode(KeyboardMode::Exclusive);
    let (key, ar) = (a.key.clone(), at.arabic);
    let asked = asked_within(&key, 60_000_000);
    let b = a.clone();
    let todo: Rc<dyn Fn(Do)> = Rc::new(move |what| {
        leave();
        if what == Do::End {
            ASKED.with(|x| {
                let mut x = x.borrow_mut();
                x.retain(|(k, _)| *k != b.key);
                x.push((b.key.clone(), glib::monotonic_time()));
            });
            let b = b.clone();
            // (once this surface is gone: an app that asks to save comes to the front)
            glib::timeout_add_local_once(Duration::from_millis(80), move || close(b, ar));
        } else if procs::signal(&b.procs, what) == 0 {
            failed(&b.name, ar);
        }
    });
    let (over, stack) = laid(&a, &at, asked, Rc::new(leave), todo);
    win.set_child(Some(&over));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(move |_, k, _, _| {
        if k != gdk::Key::Escape {
            return glib::Propagation::Proceed;
        }
        if stack.visible_child_name().as_deref() == Some("sure") {
            stack.set_visible_child_name("acts");
        } else {
            leave();
        }
        glib::Propagation::Stop
    });
    win.add_controller(keys);
    let gone = Cell::new(Some(gone));
    win.connect_destroy(move |_| {
        OPEN.with(|o| {
            o.borrow_mut().take();
        });
        if let Some(f) = gone.take() {
            f();
        }
    });
    win.present();
    OPEN.with(|o| o.borrow_mut().replace(win));
}

fn failed(name: &str, ar: bool) {
    let (a, b) = if ar { ("لم يتم ذلك", "لم يعد التطبيق موجودًا، أو لا يمكن الوصول إليه: {}") } else { ("That did not work", "The app is gone already, or cannot be reached: {}") };
    noctalia::notify("dialog-warning", a, &b.replace("{}", name));
}

// ───────────────────────────── closing, as the window's ✕ does

/// The KWin script that closes the windows of `pids` and tells `to` (a bus name) how many.
fn script(pids: &[Id], to: &str) -> String {
    let list = pids.iter().map(|p| p.0.to_string()).collect::<Vec<_>>().join(",");
    format!(
        "const pids = [{list}];\nlet n = 0;\nfor (const w of workspace.windowList()) {{\n  if (pids.includes(w.pid) && w.closeable && !w.transient && (w.normalWindow || w.dialog)) {{ n++; w.closeWindow(); }}\n}}\ncallDBus(\"{to}\", \"{PATH}\", \"{IFACE}\", \"Closed\", String(n));\n"
    )
}

const PATH: &str = "/org/andalus/Desktop/AppMenu";
const IFACE: &str = "org.andalus.Desktop.AppMenu";
const XML: &str = r#"<node><interface name="org.andalus.Desktop.AppMenu"><method name="Closed"><arg type="s" direction="in"/></method></interface></node>"#;

/// How many windows KWin closed. Ok(None): there is no KWin. Err: it did not answer.
pub async fn close_windows(pids: Vec<Id>) -> Result<Option<usize>, String> {
    let e = |e: glib::Error| e.to_string();
    let bus = gio::bus_get_future(gio::BusType::Session).await.map_err(e)?;
    let call = |path: String, iface: &'static str, method: &'static str, args: Option<glib::Variant>| {
        let bus = bus.clone();
        async move { bus.call_future(Some("org.kde.KWin"), &path, iface, method, args.as_ref(), None, gio::DBusCallFlags::NO_AUTO_START, 1500).await }
    };
    let there = bus
        .call_future(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", Some(&("org.kde.KWin",).to_variant()), None, gio::DBusCallFlags::NONE, 1500)
        .await
        .map_err(e)?;
    if there.get::<(bool,)>() != Some((true,)) {
        return Ok(None);
    }
    let me = bus.unique_name().ok_or("no name on the bus")?;
    let node = gio::DBusNodeInfo::for_xml(XML).map_err(e)?;
    let iface = node.lookup_interface(IFACE).ok_or("no interface")?;
    let said: Rc<Cell<Option<usize>>> = Rc::default();
    let s = said.clone();
    let kwin = bus.call_future(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetNameOwner", Some(&("org.kde.KWin",).to_variant()), None, gio::DBusCallFlags::NONE, 1500).await.ok().and_then(|v| v.get::<(String,)>()).map(|v| v.0);
    let reg = bus
        .register_object(PATH, &iface)
        .method_call(move |_, from, _, _, _, args, inv| {
            // (only KWin's own word counts)
            if from.map(|f| f.to_string()) == kwin {
                s.set(args.get::<(String,)>().and_then(|a| a.0.parse().ok()));
            }
            inv.return_value(None);
        })
        .build()
        .map_err(e)?;
    let name = format!("andalus-close-{}-{}", std::process::id(), glib::monotonic_time());
    let file = glib::user_runtime_dir().join(format!("{name}.js"));
    let run = async {
        std::fs::write(&file, script(&pids, me.as_str())).map_err(|e| e.to_string())?;
        let id = call("/Scripting".into(), "org.kde.kwin.Scripting", "loadScript", Some((file.display().to_string(), name.as_str()).to_variant())).await.map_err(e)?;
        let id = id.get::<(i32,)>().map(|i| i.0).filter(|i| *i >= 0).ok_or("KWin did not take the script")?;
        call(format!("/Scripting/Script{id}"), "org.kde.kwin.Script", "run", None).await.map_err(e)?;
        for _ in 0..60 {
            if said.get().is_some() {
                break;
            }
            glib::timeout_future(Duration::from_millis(25)).await;
        }
        Ok::<(), String>(())
    }
    .await;
    let _ = call("/Scripting".into(), "org.kde.kwin.Scripting", "unloadScript", Some((name.as_str(),).to_variant())).await;
    let _ = std::fs::remove_file(&file);
    let _ = bus.unregister_object(reg);
    run?;
    said.get().map(Some).ok_or_else(|| "KWin did not answer".into())
}

fn close(a: procs::App, ar: bool) {
    // (a paused app cannot close its windows)
    if a.paused {
        procs::signal(&a.procs, Do::Resume);
    }
    glib::spawn_future_local(async move {
        match close_windows(a.procs.clone()).await {
            Ok(Some(n)) if n > 0 => {}
            Ok(_) => {
                if procs::signal(&a.procs, Do::End) == 0 {
                    failed(&a.name, ar);
                }
            }
            Err(e) => {
                eprintln!("andalus-desktop: closing {}: {e}", a.name);
                let (h, b) = if ar { ("تعذّر الإغلاق", "لم يستجب مدير النوافذ. أغلق {} من نافذته.") } else { ("It could not be closed", "The window manager did not answer. Close {} from its own window.") };
                noctalia::notify("dialog-warning", h, &b.replace("{}", &a.name));
            }
        }
    });
}

/// `render-app-menu <W>x<H> <out.png> [ar] [sure|asked]`: the panel over a list, for
/// checking its look (in a headless compositor).
pub fn render(w: i32, h: i32, out: std::path::PathBuf, args: &[String]) -> Result<(), String> {
    let has = |x: &str| args.iter().any(|a| a == x);
    let (ar, sure, asked) = (has("ar"), has("sure"), has("asked"));
    let app = gtk::Application::builder().application_id("org.andalus.Desktop.RenderAppMenu").flags(gio::ApplicationFlags::NON_UNIQUE).build();
    let result = Rc::new(RefCell::new(Err("not rendered".to_string())));
    let r2 = result.clone();
    app.connect_activate(move |app| {
        let demo = crate::feed::demo().top.unwrap();
        let win = gtk::Window::new();
        win.set_application(Some(app));
        win.set_decorated(false);
        win.set_default_size(w, h);
        let at = At { on: String::new(), card: [w as f64 - 780.0, 20.0, 760.0, h as f64 - 40.0], round: 24.0, arabic: ar };
        let (over, stack) = laid(&demo.apps[1], &at, asked, Rc::new(|| {}), Rc::new(|_| {}));
        if sure {
            stack.set_visible_child_name("sure");
        }
        win.set_child(Some(&over));
        win.present();
        let (app, out, r3) = (app.clone(), out.clone(), r2.clone());
        glib::timeout_add_local_once(Duration::from_millis(1200), move || {
            *r3.borrow_mut() = crate::app::capture(win.upcast_ref(), &out);
            app.quit();
        });
    });
    app.run_with_args(&[std::env::args().next().unwrap_or_default()]);
    let r = result.borrow().clone();
    r
}

/// `close-windows <pid>…`: for the test of the script in a compositor of its own.
pub fn cli(args: &[String]) -> Result<(), String> {
    let pids: Vec<Id> = args.iter().filter_map(|a| Some((a.parse().ok()?, 0))).collect();
    let n = glib::MainContext::default().block_on(close_windows(pids))?;
    println!("{}", n.map_or("no KWin".into(), |n| n.to_string()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_stays_on_the_screen() {
        // the middle of the Dashboard's list
        assert_eq!(middle([1740.0, 390.0, 760.0, 800.0], (340, 300), (2560, 1440)), (1950, 640));
        // a small card in a corner: beside it, never off the screen
        assert_eq!(middle([0.0, 0.0, 100.0, 60.0], (340, 300), (1280, 720)), (GAP, GAP));
        assert_eq!(middle([1200.0, 700.0, 80.0, 20.0], (340, 300), (1280, 720)), (1280 - 340 - GAP, 720 - 300 - GAP));
    }

    #[test]
    fn the_script_names_only_these_processes() {
        let s = script(&[(12, 5), (345, 6)], ":1.7");
        assert!(s.contains("[12,345]") && s.contains("\":1.7\"") && s.contains("!w.transient"));
        assert_eq!([count(1, false), count(3, true), count(12, true)], ["1 process", "3 عمليات", "12 عملية"]);
    }
}
