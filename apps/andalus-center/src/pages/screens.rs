//! Screens (the first tab of Devices): how the screen runs and what one sets on it, drawn as it would
//! be before it is tried. A change of the picture goes through [`screens_ask`], which asks on the
//! screens and otherwise goes back. Only the brightness and the main screen change at once: with them
//! one sees everything all the time.
use super::live::{self, Newest};
use super::screen_head::{Drawing, Look};
use super::screens_ask::{self as ask, Job};
use super::screens_wall::{little, Wall};
use crate::engine;
use crate::i18n::{tr, trf, trn};
use crate::kit::{self, ask as question, button, group, link_row, links, main_button, quiet_button, small_button, thing_list, thing_row, void, Amount, Ask, Choice, Level, Row, Sign, Status, To, TryBar, Void};
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::brightness::{self, Panel};
use andalus_core::screenguard;
use andalus_core::screens::{self, Finding, Layout, Own, Preset, Screen, Setup, Trouble, Turn, Vrr, Want};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------------------------- words

/// "144 Hz"; two that would look the same get their decimals.
pub(super) fn hz(v: f64, exact: bool) -> String {
    ltr(&if exact { format!("{v:.2} Hz") } else { format!("{v:.0} Hz") })
}

pub(super) fn size(w: i32, h: i32) -> String {
    ltr(&format!("{w} × {h}"))
}

/// A line that may begin with a name or a number: it still runs in the language's direction.
pub(super) fn line(s: String) -> String {
    if crate::i18n::is_arabic() { format!("\u{200f}{s}") } else { s }
}

pub(super) fn percent(v: f64) -> String {
    super::machine::percent(v * 100.0)
}

fn turn_name(t: Turn, tall: bool) -> &'static str {
    match (t, tall) {
        (Turn::None, false) | (Turn::Right, true) => tr("scr.wide"),
        (Turn::Inverted, false) | (Turn::Left, true) => tr("scr.wide2"),
        (Turn::Left, false) | (Turn::None, true) => tr("scr.tall"),
        (Turn::Right, false) | (Turn::Inverted, true) => tr("scr.tall2"),
        _ => tr("scr.as_is"),
    }
}

fn vrr_name(v: Vrr) -> &'static str {
    match v {
        Vrr::Automatic => tr("scr.vrr_auto"),
        Vrr::Always => tr("scr.vrr_always"),
        Vrr::Never => tr("scr.vrr_never"),
    }
}

/// A saved setup in one line (the History): "DELL S2721DGF 2560 × 1440, 60 Hz, 100%".
pub(crate) fn words(json: &str) -> String {
    let Ok(s) = Setup::parse(json) else { return String::new() };
    let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
    let mut on: Vec<&Want> = s.screens.iter().filter(|w| w.on).collect();
    on.sort_by_key(|w| w.place);
    line(on.iter().map(|w| format!("{} {}{sep}{}{sep}{}", ltr(&w.name), size(w.w, w.h), hz(w.hz, false), percent(w.scale))).collect::<Vec<_>>().join(" · "))
}

/// What a screen is called: a laptop's own has only a maker's code nobody knows.
pub(super) fn called(s: &Screen) -> String {
    if s.panel { tr("in.panel").to_string() } else { ltr(&s.title()) }
}

/// How the screens stand: the page's heading, the line under it, the same in short for Home, and
/// whether it needs a look.
pub(crate) fn state(l: &Layout) -> (String, String, String, bool) {
    let found = screens::check(l);
    let bad = found.iter().find(|f| f.matters());
    let on = l.screens.iter().filter(|s| s.on).count();
    let name = called;
    if l.screens.len() > 1 {
        let main = l.main().map(name).unwrap_or_default();
        let title = if on == 1 { trf("in.one_of", &[&main]) } else { trn("in.n_screens", on, &[&main]) };
        return (title, tr("in.pick_one").into(), trn("in.n_screens_s", on, &[]), bad.is_some());
    }
    let Some(s) = l.screens.first() else { return Default::default() };
    let mut sub = vec![];
    if let Some(i) = s.inches() {
        sub.push(trf("scr.inches", &[&ltr(&format!("{i:.0}"))]));
    }
    if let Some(m) = s.now() {
        sub.push(size(m.w, m.h));
    }
    sub.push(if s.panel { tr("scr.built_in").into() } else { ltr(&s.name) });
    let (title, short) = match bad {
        Some(Finding::Slow { now, best, .. }) => (trf("in.scr_slow", &[&name(s), &hz(*now, false), &hz(*best, false)]), trf("in.scr_slow_s", &[&format!("{now:.0}"), &hz(*best, false)])),
        Some(Finding::NotNative { .. }) => (trf("in.scr_blurry", &[&name(s)]), tr("in.scr_blurry_s").into()),
        Some(_) => (trf("in.scr_port", &[&name(s)]), tr("in.scr_port_s").into()),
        None => (trf("in.scr_good", &[&name(s)]), s.now().map(|m| hz(m.hz, false)).unwrap_or_default()),
    };
    (line(title), line(sub.join(" · ")), short, bad.is_some())
}

/// What `w` changes on this screen, in a few words: "144 Hz, 125 %".
fn differs(was: &Want, w: &Want, tall: bool) -> String {
    let mut v = vec![];
    if was.on != w.on {
        v.push(tr(if w.on { "in.goes_on" } else { "in.goes_off" }).to_string());
    }
    if (was.w, was.h) != (w.w, w.h) {
        v.push(size(w.w, w.h));
    }
    if (was.hz - w.hz).abs() > 0.005 {
        v.push(hz(w.hz, was.hz.round() == w.hz.round()));
    }
    if (was.scale - w.scale).abs() > 0.005 {
        v.push(trf("in.is", &[&tr("in.size_all"), &percent(w.scale)]));
    }
    if was.turn != w.turn {
        v.push(turn_name(w.turn, tall).into());
    }
    if let Some(x) = w.vrr.filter(|_| was.vrr != w.vrr) {
        v.push(trf("in.is", &[&tr("scr.vrr"), &vrr_name(x)]));
    }
    if let Some(x) = w.hdr.filter(|_| was.hdr != w.hdr) {
        v.push(trf("in.is", &[&"HDR", &tr(if x { "in.on" } else { "in.off" })]));
    }
    v.join(if crate::i18n::is_arabic() { "، " } else { ", " })
}

// ------------------------------------------------------------------------------------- the page

/// Everything that is read, off the window's thread.
struct Facts {
    layout: Result<Layout, Trouble>,
    panel: Option<Panel>,
    own: Vec<Own>,
    /// how it was before the game setup that is in effect
    before_game: Option<Setup>,
    /// how it was before a change nobody answered (the PC went off meanwhile)
    left: Option<Setup>,
}

fn facts() -> Facts {
    let layout = screens::read();
    let l = layout.as_ref().ok();
    Facts {
        own: l.map(screens::own).unwrap_or_default(),
        before_game: l.and_then(screens::before_game),
        left: l.and_then(andalus_core::screenguard::left_over),
        panel: l.filter(|l| l.screens.iter().any(|s| s.panel && s.on)).and_then(|_| brightness::built_in()),
        layout,
    }
}

struct Page {
    st: Weak<Studio>,
    me: RefCell<Weak<Page>>,
    root: gtk::Box,
    paper: kit::Page,
    status: Rc<Status>,
    /// what is chosen and not tried yet, at the lower edge
    bar: TryBar,
    /// the screen whose options are shown
    chosen: RefCell<String>,
    /// how the screens are now, and how they would be with what was chosen here
    now: RefCell<Rc<Layout>>,
    draft: RefCell<Setup>,
    /// where the chosen screen's groups stand
    rooms: RefCell<Option<gtk::Box>>,
    own: RefCell<Rc<Vec<Own>>>,
    before_game: RefCell<Option<Setup>>,
    drawing: RefCell<Option<Drawing>>,
    /// the notice's button: the page's main one while nothing is chosen
    fix: glib::WeakRef<gtk::Button>,
    panel: RefCell<Option<Panel>>,
    slider: RefCell<Option<kit::SlideRow>>,
    moved: Cell<Option<Instant>>,
    dim: Rc<Newest<(Panel, u32)>>,
    asking: Cell<bool>,
    /// the option the search was after
    at: RefCell<Option<String>>,
}

pub fn build(st: &Rc<Studio>, over: &crate::shelf::Head, at: Option<&str>) -> gtk::Widget {
    over.root.set_visible(false);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let status = kit::status(st);
    let paper = kit::page(st, &status);
    // (the bar lies over the page: nothing under the pointer moves when it comes)
    let over = gtk::Overlay::builder().child(&paper.widget()).vexpand(true).build();
    root.append(&over);
    let bar = kit::try_bar("", tr("in.try_15"), tr("in.leave_it"));
    bar.root.add_css_class("scr-bar");
    bar.root.set_visible(false);
    bar.root.set_valign(gtk::Align::End);
    over.add_overlay(&bar.root);
    paper.wide(&kit::loading(5));
    let w = Rc::downgrade(st);
    let p = Rc::new(Page {
        st: Rc::downgrade(st),
        me: RefCell::default(),
        root: root.clone(),
        paper,
        status,
        bar,
        chosen: RefCell::default(),
        now: RefCell::default(),
        draft: RefCell::new(Layout::default().setup()),
        rooms: RefCell::default(),
        own: RefCell::default(),
        before_game: RefCell::default(),
        drawing: RefCell::default(),
        fix: glib::WeakRef::new(),
        panel: RefCell::default(),
        slider: RefCell::default(),
        moved: Cell::new(None),
        dim: Newest::new(Duration::from_millis(60), |(p, v): (Panel, u32)| if brightness::set(&p, v) { Ok(()) } else { Err(String::new()) }, move |_| {
            if let Some(st) = w.upgrade() {
                st.toast(tr("in.no_bright"));
            }
        }),
        asking: Cell::new(false),
        at: RefCell::new(at.map(String::from)),
    });
    p.me.replace(Rc::downgrade(&p));
    st.keep(p.clone());
    p.status.say(tr("dev.screens"), "");
    p.bar.on_keep(p.on(|p| {
        let to = p.draft.borrow().clone();
        p.attempt(to, None);
    }));
    p.bar.on_back(p.on(|p| {
        let now = p.now.borrow().setup();
        p.draft.replace(now);
        p.fill();
    }));
    p.load();
    live::hear(st, "org.kde.ScreenBrightness", None, "org.kde.ScreenBrightness", "BrightnessChanged", p.on(Page::look_bright));
    // a screen is plugged in or out while the page is open
    if let Some(m) = gdk::Display::default().map(|d| d.monitors()) {
        let w = Rc::downgrade(&p);
        let id = m.connect_items_changed(move |_, _, _, _| {
            let w = w.clone();
            glib::timeout_add_local_once(Duration::from_millis(700), move || {
                if let Some(p) = w.upgrade().filter(|p| !p.asking.get() && p.root.root().is_some()) {
                    p.load();
                }
            });
        });
        let id = RefCell::new(Some(id));
        root.connect_destroy(move |_| {
            if let Some(id) = id.take() {
                m.disconnect(id);
            }
        });
    }
    if let (Ok(what), Some(p)) = (std::env::var("ANDALUS_CENTER_SCREENS_TRY"), p.me.borrow().upgrade()) {
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let preset = match what.as_str() {
                "right" => Preset::Right,
                "left" => Preset::Left,
                "mirror" => Preset::Mirror,
                _ => Preset::Game,
            };
            let l = p.now.borrow().clone();
            p.attempt(screens::preset(&l, &preset), (preset == Preset::Game).then_some(true));
        });
    }
    root.upcast()
}

impl Page {
    fn load(&self) {
        let (Some(st), w) = (self.st.upgrade(), self.me.borrow().clone()) else { return };
        st.spawn(async move {
            let f = engine::bg(facts).await;
            if let Some(p) = w.upgrade() {
                p.show(f);
            }
        });
    }

    /// Do something with the page from a signal of one of its widgets.
    fn on(&self, f: impl Fn(&Rc<Page>) + 'static) -> impl Fn() + 'static {
        let w = self.me.borrow().clone();
        move || {
            if let Some(p) = w.upgrade() {
                f(&p);
            }
        }
    }

    fn show(self: &Rc<Self>, f: Facts) {
        let l = match f.layout {
            Ok(l) if !l.screens.is_empty() => Rc::new(l),
            other => return self.trouble(other.err()),
        };
        // (what stands in the page is new: the place one had scrolled to stays)
        let down = self.paper.root.vadjustment().value();
        self.now.replace(l.clone());
        self.draft.replace(l.setup());
        self.own.replace(Rc::new(f.own));
        self.before_game.replace(f.before_game);
        self.panel.replace(f.panel);
        if l.screen(&self.chosen.borrow()).is_none() {
            // the one there is most to say about, else the main one
            let first = screens::check(&l).iter().find_map(|f| match f {
                Finding::Slow { key, .. } | Finding::NotNative { key, .. } => Some(key.clone()),
                _ => None,
            });
            self.chosen.replace(first.or_else(|| l.main().map(|m| m.key.clone())).unwrap_or_else(|| l.screens[0].key.clone()));
        }
        let (title, sub, _, bad) = state(&l);
        self.status.say(&title, &sub);
        self.status.level(Some(if bad { Level::Warn } else { Level::Ok }));
        self.paper.clear();
        self.fix.set(None);
        if let Some(to) = f.left {
            self.left(to);
        }
        self.notices(&l);
        if l.screens.len() > 1 {
            let g = group("", "");
            let w = Wall::new(&l, &self.chosen.borrow(), {
                let me = self.me.borrow().clone();
                move |key| {
                    if let Some(p) = me.upgrade() {
                        // (what was chosen for the other one and not tried is taken back)
                        p.chosen.replace(key.to_string());
                        let now = p.now.borrow().setup();
                        p.draft.replace(now);
                        p.fill();
                    }
                }
            });
            g.add_free(&w);
            self.paper.wide(&g.root);
        }
        let rooms = gtk::Box::new(gtk::Orientation::Vertical, 0);
        self.paper.wide(&rooms);
        self.rooms.replace(Some(rooms));
        self.fill();
        if let Some(st) = self.st.upgrade() {
            self.paper.last(&links("", &[link_row(&st, Sign::None, tr(if l.screens.len() > 1 { "scr.kde" } else { "scr.kde_one" }), "", To::Kde("kcm_kscreen"))]));
        }
        // (room for the bar, always: the page is not longer when it comes, and all of it can be reached)
        let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
        room.add_css_class("scr-room");
        self.paper.last(&room);
        if let Some(at) = self.at.take() {
            kit::arrive_at(&self.paper.root, &at);
        } else {
            let s = self.paper.root.clone();
            glib::idle_add_local_once(move || s.vadjustment().set_value(down));
        }
    }

    fn trouble(self: &Rc<Self>, t: Option<Trouble>) {
        self.paper.clear();
        self.bar.root.set_visible(false);
        self.status.level(None);
        self.status.say(tr("dev.screens"), "");
        let again = || -> Option<Box<dyn Fn()>> { Some(Box::new(self.on(|p| p.load()))) };
        let b = match &t {
            // (another desktop stays another desktop: nothing to try again)
            Some(Trouble::NotKde) => void(Void::NotHere, tr("scr.no_kde"), tr("scr.no_kde_d"), None),
            Some(Trouble::NotWayland) => void(Void::NotHere, tr("scr.no_wayland"), tr("scr.no_wayland_d"), None),
            Some(Trouble::NoTool) => void(Void::NotHere, tr("scr.no_tool"), tr("scr.no_tool_d"), again().map(|f| (tr("scr.again"), f))),
            Some(Trouble::Failed(e)) => {
                eprintln!("andalus-center: screens: {e}");
                kit::failed(tr("scr.failed"), tr("scr.failed_d"), e, again())
            }
            None => kit::failed(tr("scr.none"), tr("scr.failed_d"), "", again()),
        };
        self.paper.wide(&b);
    }

    /// Try a setup: the question follows, then everything is read again.
    fn attempt(self: &Rc<Self>, after: Setup, game: Option<bool>) {
        let Some(st) = self.st.upgrade() else { return };
        if self.asking.replace(true) {
            return;
        }
        self.root.set_sensitive(false);
        let p = self.clone();
        ask::run(&st, Job { after, undoes: None, game }, move |_| {
            p.asking.set(false);
            p.root.set_sensitive(true);
            p.load();
        });
    }

    // --------------------------------------------------------------------------- what needs a look

    /// A change nobody answered, because the PC went off meanwhile.
    fn left(self: &Rc<Self>, to: Setup) {
        let g = group("", "");
        let r = Row::new(Sign::Glyph("warn"), tr("scr.left"), tr("scr.left_d"));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, crate::theme::rem(0.6));
        for (x, back) in [(button(tr("scr.ask_back")), true), (button(tr("scr.ask_keep")), false)] {
            let to = to.clone();
            let f = self.on(move |p| {
                screenguard::forget_left_over();
                if back { p.attempt(to.clone(), None) } else { p.load() }
            });
            x.connect_clicked(move |_| f());
            row.append(&x);
        }
        r.end_named(&row, None);
        g.add(&r);
        self.paper.wide(&g.root);
    }

    /// What makes the picture worse than it could be, each with the way to put it right.
    fn notices(self: &Rc<Self>, l: &Rc<Layout>) {
        let g = group("", "");
        let mut any = false;
        let several = l.screens.len() > 1;
        let name = |k: &str| l.screen(k).map(called).unwrap_or_default();
        let mut add = |text: String, more: &str, fix: Option<(String, Setup)>| {
            let r = Row::new(Sign::Glyph("warn"), &text, more);
            if let Some((verb, s)) = fix {
                let first = self.fix.upgrade().is_none();
                let x = if first { main_button(&verb) } else { button(&verb) };
                if first {
                    self.fix.set(Some(&x));
                }
                let f = self.on(move |p| p.attempt(s.clone(), None));
                x.connect_clicked(move |_| f());
                r.end_named(&x, None);
            }
            g.add(&r);
            any = true;
        };
        for f in screens::check(l).iter().filter(|f| f.matters()) {
            let mut s = l.setup();
            match f {
                Finding::Slow { key, now, best } => {
                    s.change(key, |w| w.hz = *best);
                    let text = if several { trf("scr.f_slow", &[&name(key), &hz(*best, false), &hz(*now, false)]) } else { trf("in.smoother", &[&hz(*best, false)]) };
                    add(text, if several { tr("scr.f_slow_d") } else { "" }, Some((trf("scr.set_to", &[&hz(*best, false)]), s)));
                }
                Finding::NotNative { key, now, native } => {
                    let best = l.screen(key).and_then(|s| s.speeds(native.0, native.1).first().copied());
                    s.change(key, |w| (w.w, w.h, w.hz) = (native.0, native.1, best.unwrap_or(w.hz)));
                    let own = size(native.0, native.1);
                    let text = if several { trf("scr.f_size", &[&name(key), &own, &size(now.0, now.1)]) } else { trf("in.sharper", &[&own]) };
                    add(text, if several { tr("scr.f_size_d") } else { "" }, Some((trf("scr.set_to", &[&own]), s)));
                }
                Finding::WrongPort { key } => add(trf("scr.f_port", &[&name(key)]), tr("scr.f_port_d"), None),
                _ => {}
            }
        }
        if any {
            self.paper.wide(&g.root);
        }
    }

    /// KWin writes each screen's name on it for a moment.
    fn identify(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let st2 = st.clone();
        st.spawn(async move {
            let ok = !screens::is_fake()
                && engine::bg(|| {
                    let (at, path, what) = ("org.kde.KWin", "/org/kde/KWin/Effect/OutputLocator1", "org.kde.KWin.Effect.OutputLocator1.show");
                    andalus_core::system::output("gdbus", &["call", "--session", "--timeout", "3", "--dest", at, "--object-path", path, "--method", what], 5).is_some()
                })
                .await;
            if !ok {
                st2.toast(tr("scr.no_identify"));
            }
        });
    }

    // --------------------------------------------------------------------------- the chosen screen

    /// Something was chosen, or taken back.
    fn changed(&self) {
        let (l, d) = (self.now.borrow().clone(), self.draft.borrow());
        let was = l.setup();
        let new = !d.same(&was);
        if let (Some(a), Some(b), Some(s)) = (was.get(&self.chosen.borrow()), d.get(&self.chosen.borrow()), l.screen(&self.chosen.borrow())) {
            let tall = s.native().is_some_and(|(a, b)| b > a);
            if new {
                let what = differs(a, b, tall);
                self.bar.say(&if l.screens.len() > 1 { line(trf("in.is", &[&called(s), &what])) } else { what });
            }
            if let Some(x) = self.drawing.borrow().as_ref() {
                x.show(Look::of(s, (b.w, b.h), b.scale, b.turn.sideways()));
            }
        }
        self.bar.root.set_visible(new);
        // one filled button on the page: that of the bar comes first
        if let Some(x) = self.fix.upgrade() {
            x.set_css_classes(if new { &["k-btn"] } else { &["k-main"] });
        }
    }

    fn set(&self, f: impl FnOnce(&mut Want)) {
        let key = self.chosen.borrow().clone();
        self.draft.borrow_mut().change(&key, f);
        self.changed();
    }

    /// The groups of the chosen screen.
    fn fill(self: &Rc<Self>) {
        let (Some(st), Some(rooms)) = (self.st.upgrade(), self.rooms.borrow().clone()) else { return };
        let l = self.now.borrow().clone();
        let Some(s) = l.screen(&self.chosen.borrow()).cloned().map(Rc::new) else { return };
        widgets::clear(&rooms);
        self.slider.replace(None);
        self.drawing.replace(None);
        let cols = live::columns_in(&rooms);
        let several = l.screens.len() > 1;
        cols.append(&self.screen(&st, &l, &s).root);
        if several {
            cols.append(&self.setups(&l).root);
        }
        if let Some(g) = self.games(&s) {
            cols.append(&g.root);
        }
        let g = group(tr("in.eyes"), "");
        let night = link_row(&st, Sign::None, tr("ev.night"), &crate::glance::night(&st).map(|x| x.0).unwrap_or_default(), To::Page("devices", Some("rest-night")));
        if let Some(r) = night.child().and_downcast::<Row>() {
            let (r2, w) = (r.downgrade(), Rc::downgrade(&st));
            crate::glance::follow(&r, move || {
                if let (Some(r), Some(st)) = (r2.upgrade(), w.upgrade()) {
                    r.set_what(&crate::glance::night(&st).map(|x| x.0).unwrap_or_default());
                }
            });
        }
        g.add(&night);
        g.add(&link_row(&st, Sign::None, tr("in.text_only"), tr("in.text_only_d"), To::Page("center-look", Some("fonts"))));
        cols.append(&g.root);
        if !several {
            let g = group(tr("in.second"), "");
            let r = Row::new(Sign::None, tr("in.connect_it"), "");
            let x = small_button(tr("in.look_again"));
            let f = self.on(|p| {
                p.load();
                if let Some(st) = p.st.upgrade() {
                    let me = p.me.borrow().clone();
                    glib::timeout_add_local_once(Duration::from_millis(1200), move || {
                        if me.upgrade().is_some_and(|p| p.now.borrow().screens.len() < 2) {
                            st.toast(tr("in.none_new"));
                        }
                    });
                }
            });
            x.connect_clicked(move |_| f());
            r.end_named(&x, None);
            g.add(&r);
            cols.append(&g.root);
            cols.append(&self.setups(&l).root);
        }
        self.changed();
    }

    /// The room of one screen.
    fn screen(self: &Rc<Self>, st: &Rc<Studio>, l: &Rc<Layout>, s: &Rc<Screen>) -> kit::Group {
        let w = s.want();
        let several = l.screens.len() > 1;
        let g = group(&if several { called(s) } else { tr("in.the_screen").into() }, "");
        if several {
            let id = quiet_button(tr("scr.identify"));
            id.set_tooltip_text(Some(tr("scr.identify_d")));
            let f = self.on(Page::identify);
            id.connect_clicked(move |_| f());
            g.beside(&id);
            let others = l.screens.iter().any(|o| o.on && o.key != s.key);
            let r = kit::switch_row(Sign::None, tr("scr.on"), tr("scr.on_d"), s.on);
            // (the last one stays on; a built-in one may not be able to go off)
            if s.on && !(others && s.can_disable) {
                r.row.why_not(Some(tr("in.stays_on")));
            }
            let me = self.me.borrow().clone();
            r.on_change(move |on| {
                let Some(p) = me.upgrade() else { return };
                let l = p.now.borrow().clone();
                p.set(|w| w.on = on);
                if on && l.screen(&p.chosen.borrow()).is_some_and(|s| s.on) {
                    p.draft.borrow_mut().stand_as(&l.setup());
                    p.changed();
                }
            });
            g.add(&r.row);
            let r = Row::new(Sign::None, tr("scr.main"), tr("scr.main_d"));
            if l.main().is_some_and(|m| m.key == s.key) {
                r.state(tr("in.it_is"), Level::Ok);
            } else {
                let x = small_button(tr("in.make_main"));
                x.set_sensitive(s.on && s.mirrors.is_none());
                let f = self.on(Page::main);
                x.connect_clicked(move |_| f());
                r.end_named(&x, None);
            }
            g.add(&r);
        } else {
            let look = Look::of(s, (w.w, w.h), w.scale, w.turn.sideways());
            let d = Drawing::new(look, 12.0, &trf("in.drawn", &[&called(s)]));
            let c = d.canvas.downgrade();
            crate::theme::follow(&d.canvas, move |w| {
                if let Some(c) = c.upgrade() {
                    c.set_height(if w == Width::Small { 8.0 } else { 12.0 });
                }
            });
            g.add_free(&d.canvas);
            self.drawing.replace(Some(d));
        }
        if !s.on {
            return g;
        }
        if let Some(b) = self.panel.borrow().as_ref().filter(|_| s.panel) {
            let r = kit::slide_row(Sign::None, tr("in.bright"), Amount::new(f64::from(brightness::LEAST), 100.0, 1.0), (tr("in.dark"), tr("in.light")), f64::from(b.percent()), super::machine::percent);
            let (me, b) = (self.me.borrow().clone(), b.clone());
            r.on_move(move |v| {
                if let Some(p) = me.upgrade() {
                    p.moved.set(Some(Instant::now()));
                    p.dim.go((b.clone(), v.round() as u32));
                }
            });
            g.add(&r.row.clone().at("bright"));
            self.slider.replace(Some(r));
        } else if !s.panel {
            let r = link_row(st, Sign::None, tr("in.bright"), tr("in.bright_far"), To::Kde("kcm_kscreen"));
            if let Some(r) = r.child() {
                r.set_widget_name(&kit::at_name("bright"));
            }
            g.add(&r);
        }
        if !s.modes.is_empty() {
            // the speeds and the good scale depend on the size: those rows are made anew with it
            let (a, b) = (self.scales(s, &w), self.speeds(s, &w));
            g.add(a.widget());
            g.add(b.widget());
            let sizes = s.sizes();
            let native = s.native();
            let id = |x: &(i32, i32)| format!("{}x{}", x.0, x.1);
            let names = sizes.iter().map(|x| (id(x), if native == Some(*x) { trf("scr.own_one", &[&size(x.0, x.1)]) } else { size(x.0, x.1) })).collect();
            let c = kit::list_row(tr("scr.size"), tr("scr.size_d"), names, &id(&(w.w, w.h)));
            named(&c, "size");
            g.add(c.widget());
            let (me, s2, rows) = (self.me.borrow().clone(), s.clone(), RefCell::new([a, b].map(|c| c.widget().downgrade())));
            c.on_change(move |i| {
                let (Some(p), Some((a, b))) = (me.upgrade(), sizes.iter().find(|x| id(x) == i).copied()) else { return };
                // (the speed it had, when this size has it too, else the best)
                let v = s2.speeds(a, b);
                p.set(|w| {
                    let hz = v.iter().find(|x| (*x - w.hz).abs() < 1.0).or(v.first()).copied().unwrap_or(w.hz);
                    (w.w, w.h, w.hz) = (a, b, hz);
                });
                let Some(w) = p.draft.borrow().get(&p.chosen.borrow()).cloned() else { return };
                let new = [p.scales(&s2, &w), p.speeds(&s2, &w)];
                let old = rows.replace(new.clone().map(|c| c.widget().downgrade()));
                for (old, new) in old.iter().zip(&new) {
                    if let Some((old, home)) = old.upgrade().and_then(|o| Some((o.clone(), o.parent().and_downcast::<gtk::Box>()?))) {
                        let was = live::height(&old);
                        if let (Some(old), Some(new)) = (old.downcast_ref::<Row>(), new.row()) {
                            new.lies_as(old);
                        }
                        home.insert_child_after(new.widget(), Some(&old));
                        home.remove(&old);
                        live::at_least(new.widget(), was, home.width());
                    }
                }
            });
        }
        let mut turns = Turn::OFFERED.to_vec();
        if !turns.contains(&w.turn) {
            turns.push(w.turn);
        }
        let tall = s.native().is_some_and(|(a, b)| b > a);
        let at = turns.iter().position(|t| *t == w.turn).unwrap_or(0);
        let c = kit::list_row(tr("scr.turn"), "", turns.iter().enumerate().map(|(i, t)| (i.to_string(), turn_name(*t, tall).to_string())).collect(), &at.to_string());
        named(&c, "turn");
        let me = self.me.borrow().clone();
        c.on_change(move |i| {
            if let (Some(p), Some(t)) = (me.upgrade(), i.parse::<usize>().ok().and_then(|i| turns.get(i).copied())) {
                p.set(|w| w.turn = t);
            }
        });
        g.add(c.widget());
        g
    }

    /// "Size of everything", with the one that suits the screen marked.
    fn scales(&self, s: &Screen, w: &Want) -> Choice {
        let mut steps: Vec<f64> = (4..=12).map(|q| f64::from(q) / 4.0).collect();
        if !steps.iter().any(|v| (v - w.scale).abs() < 0.005) {
            steps.push(w.scale);
            steps.sort_by(f64::total_cmp);
        }
        let good = s.good_scale_at(w.w, w.h);
        let at = steps.iter().position(|v| (v - w.scale).abs() < 0.005).unwrap_or(0);
        let names = steps.iter().enumerate().map(|(i, x)| (i.to_string(), if good == Some(*x) { trf("scr.good_one", &[&percent(*x)]) } else { percent(*x) })).collect();
        let c = kit::list_row(tr("in.size_all"), tr("in.size_all_d"), names, &at.to_string());
        named(&c, "scale");
        let me = self.me.borrow().clone();
        c.on_change(move |i| {
            if let (Some(p), Some(v)) = (me.upgrade(), i.parse::<usize>().ok().and_then(|i| steps.get(i).copied())) {
                p.set(|w| w.scale = v);
            }
        });
        c
    }

    fn speeds(&self, s: &Screen, w: &Want) -> Choice {
        let mut v = s.speeds(w.w, w.h);
        v.sort_by(f64::total_cmp);
        let at = v.iter().enumerate().min_by(|a, b| (a.1 - w.hz).abs().total_cmp(&(b.1 - w.hz).abs())).map_or(0, |x| x.0).to_string();
        let twice = |x: f64| v.iter().filter(|y| y.round() == x.round()).count() > 1;
        // a few plain numbers stand side by side, but only where the size in use has them so: with
        // another size the row may become a list (and keeps its height), never the other way round
        let few = |v: &[f64]| (2..=4).contains(&v.len()) && !v.iter().any(|x| v.iter().filter(|y| y.round() == x.round()).count() > 1);
        let c = if few(&v) && few(&s.speeds(s.want().w, s.want().h)) {
            let all: Vec<(String, String)> = v.iter().enumerate().map(|(i, x)| (i.to_string(), format!("{x:.0}"))).collect();
            kit::seg_row(tr("in.rate"), tr("scr.speed_d"), &all.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>(), &at)
        } else {
            kit::list_row(tr("in.rate"), tr("scr.speed_d"), v.iter().enumerate().rev().map(|(i, x)| (i.to_string(), hz(*x, twice(*x)))).collect(), &at)
        };
        named(&c, "speed");
        let me = self.me.borrow().clone();
        c.on_change(move |i| {
            if let (Some(p), Some(x)) = (me.upgrade(), i.parse::<usize>().ok().and_then(|i| v.get(i).copied())) {
                p.set(|w| w.hz = x);
            }
        });
        c
    }

    /// What games and films use, as far as this screen can.
    fn games(self: &Rc<Self>, s: &Screen) -> Option<kit::Group> {
        if !s.on {
            return None;
        }
        let w = s.want();
        let g = group(tr("in.films"), "");
        if let Some(v) = w.vrr {
            let ids = ["0", "1", "2"];
            let all: Vec<(&str, &str)> = ids.into_iter().zip(Vrr::ALL.map(vrr_name)).collect();
            let c = kit::seg_row(tr("scr.vrr"), tr("scr.vrr_d"), &all, ids[Vrr::ALL.iter().position(|x| *x == v).unwrap_or(0)]);
            named(&c, "vrr");
            let me = self.me.borrow().clone();
            c.on_change(move |i| {
                if let (Some(p), Some(v)) = (me.upgrade(), i.parse::<usize>().ok().and_then(|i| Vrr::ALL.get(i).copied())) {
                    p.set(|w| w.vrr = Some(v));
                }
            });
            g.add(c.widget());
        }
        if let Some(v) = w.hdr {
            let r = kit::switch_row(Sign::None, tr("scr.hdr"), tr(if v { "scr.f_hdr_d" } else { "scr.hdr_d" }), v);
            r.row.set_widget_name(&kit::at_name("hdr"));
            let me = self.me.borrow().clone();
            r.on_change(move |on| {
                if let Some(p) = me.upgrade() {
                    p.set(|w| set_hdr(w, on));
                }
            });
            g.add(&r.row);
        }
        // what it cannot do is said once, quietly
        let cannot = match (w.vrr.is_some(), w.hdr.is_some()) {
            (true, true) => "",
            (true, false) => tr("scr.no_hdr"),
            (false, true) => tr("scr.no_vrr"),
            (false, false) => tr("scr.no_both"),
        };
        if !cannot.is_empty() {
            g.add_free(&label(cannot, &["k-what"]));
        }
        Some(g)
    }

    /// Make the chosen screen the main one: at once, with an Undo.
    fn main(self: &Rc<Self>) {
        let (Some(st), key, me) = (self.st.upgrade(), self.chosen.borrow().clone(), self.me.borrow().clone()) else { return };
        if self.asking.replace(true) {
            return;
        }
        let done = trf("in.main_done", &[&self.now.borrow().screen(&key).map(called).unwrap_or_default()]);
        let st2 = st.clone();
        st.spawn(async move {
            let r = engine::bg(move || screenguard::main_now(&key)).await;
            let Some(p) = me.upgrade() else { return };
            p.asking.set(false);
            match r {
                Ok(run) => st2.toast_with(&done, tr("kb.undo"), move |st| {
                    let (run, me, st2) = (run.clone(), me.clone(), st.clone());
                    st.spawn(async move {
                        let ok = engine::bg(move || screenguard::undo_now(&run)).await;
                        st2.toast(tr(if ok.is_ok() { "scr.undone" } else { "scr.not_taken" }));
                        if let Some(p) = me.upgrade() {
                            p.load();
                        }
                    });
                }),
                Err(e) => st2.toast(&ask::stop_words(&e)),
            }
            p.load();
        });
    }

    /// Someone else (a key, KDE's slider) changed the brightness.
    fn look_bright(self: &Rc<Self>) {
        let mine = |p: &Page| p.slider.borrow().is_none() || p.moved.get().is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
        let (Some(st), me) = (self.st.upgrade(), self.me.borrow().clone()) else { return };
        if mine(self) {
            return;
        }
        st.spawn(async move {
            let b = engine::bg(brightness::built_in).await;
            if let (Some(p), Some(b)) = (me.upgrade().filter(|p| !mine(p)), b) {
                if let Some(r) = p.slider.borrow().as_ref() {
                    r.set(f64::from(b.percent()));
                }
                p.panel.replace(Some(b));
            }
        });
    }

    // --------------------------------------------------------------------------- ready setups

    /// Whole arrangements to try with one press, and one's own. With one screen there is little to
    /// arrange: folded.
    fn setups(self: &Rc<Self>, l: &Rc<Layout>) -> kit::Group {
        let several = l.screens.len() > 1;
        let g = group(if several { tr("in.arrange") } else { "" }, "");
        let into = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let now = l.setup();
        let mut all: Vec<(String, &str, Setup, Option<bool>)> = vec![match self.before_game.borrow().clone() {
            Some(s) => (tr("scr.p_ungame").into(), tr("scr.p_ungame_d"), s, Some(false)),
            None => (tr("scr.p_game").into(), tr(if several { "scr.p_game_d" } else { "scr.p_game_one" }), screens::preset(l, &Preset::Game), Some(true)),
        }];
        for p in screens::presets(l) {
            let (name, what) = match &p {
                Preset::Right => (tr("scr.p_right").to_string(), tr("scr.p_right_d")),
                Preset::Left => (tr("scr.p_left").to_string(), tr("scr.p_left_d")),
                Preset::Mirror => (tr("scr.p_mirror").to_string(), tr("scr.p_mirror_d")),
                Preset::Only(k) => (trf("scr.p_only", &[&l.screen(k).map(|s| if s.twin && !s.panel { ltr(&s.name) } else { called(s) }).unwrap_or_default()]), tr("scr.p_only_d")),
                Preset::Tv => (tr("scr.p_tv").to_string(), tr("scr.p_tv_d")),
                Preset::Game => continue,
            };
            all.push((name, what, screens::preset(l, &p), None));
        }
        let shelf = kit::looks(14.0, 10.0);
        let rows = thing_list(tr("scr.setups"));
        let own = self.own.borrow().clone();
        for (name, what, s, game) in all {
            // (the game setup may be one of the others: only that one says "In use")
            let is = s.same(&now) && (game.is_none() || !several || !screens::presets(l).iter().any(|p| *p != Preset::Game && screens::preset(l, p).same(&now)));
            let f = self.on({
                let s = s.clone();
                move |p| p.attempt(s.clone(), game)
            });
            if several {
                let c = kit::look_card(&little(l, s), &name);
                c.button.set_tooltip_text(Some(what));
                c.set(if is { kit::Look::InUse } else { kit::Look::None });
                c.on_press(move || {
                    if !is {
                        f();
                    }
                });
                shelf.put(&c.button);
            } else {
                let d = kit::do_row(Sign::None, &name, what, tr("in.try"));
                if is {
                    d.row.why_not(Some(tr("scr.is_now")));
                }
                d.button.connect_clicked(move |_| f());
                into.append(&d.row);
            }
        }
        let list: Vec<(String, Own)> = own.iter().map(|o| (o.name.clone(), o.clone())).collect();
        rows.renew(&list, |_, o| {
            let r = thing_row(Sign::None, &o.name, "", Level::Info);
            let s = o.setup.fit(l);
            r.current(s.same(&now));
            if !s.same(&now) {
                let f = self.on(move |p| p.attempt(s.clone(), None));
                r.act(tr("in.try"), f);
            }
            let (me, name) = (self.me.borrow().clone(), o.name.clone());
            r.more(&[("out", tr("in.delete"), true)], move |_| {
                let Some((p, st)) = me.upgrade().and_then(|p| p.st.upgrade().map(|st| (p, st))) else { return };
                let (p, name) = (Rc::downgrade(&p), name.clone());
                question(&st, Ask { title: trf("scr.forget", &[&name]), text: tr("in.forget_d").into(), verb: tr("in.delete").into(), danger: true }, move |_| {
                    if let Some(p) = p.upgrade() {
                        p.forget(&name);
                    }
                });
            });
            r
        }, |_, _| {});
        let save = quiet_button(tr("scr.save"));
        save.set_halign(gtk::Align::Start);
        let names: Vec<String> = own.iter().map(|o| o.name.clone()).collect();
        let f = self.on(move |p| p.save(&names));
        save.connect_clicked(move |_| f());
        // two that only their sockets tell apart, or of different scale: worth knowing here
        let note = screens::check(l).iter().find_map(|f| match f {
            Finding::Twins => Some("in.twins"),
            Finding::MixedScales => Some("in.mixed"),
            _ => None,
        });
        if several {
            g.add_free(&shelf);
            g.add(&rows.root);
            if let Some(n) = note {
                g.add_free(&label(tr(n), &["k-what"]));
            }
            g.add_free(&save);
        } else {
            let f = g.fold(tr("scr.setups"), tr("in.setups_s"));
            into.append(&rows.root);
            into.append(&save);
            f.add(&into);
        }
        g
    }

    /// Ask for a name and save how the screens are now.
    fn save(self: &Rc<Self>, names: &[String]) {
        let Some(st) = self.st.upgrade() else { return };
        let d = adw::AlertDialog::new(Some(tr("scr.save")), Some(tr("scr.save_d")));
        let e = gtk::Entry::builder().max_length(screens::NAME as i32).activates_default(true).placeholder_text(tr("scr.save_hint")).build();
        e.update_property(&[gtk::accessible::Property::Label(tr("scr.save_hint"))]);
        d.set_extra_child(Some(&e));
        d.add_response("cancel", tr("common.cancel"));
        d.add_response("save", tr("scr.save_go"));
        d.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        d.set_response_enabled("save", false);
        d.set_default_response(Some("save"));
        d.set_close_response("cancel");
        let (d2, names) = (d.downgrade(), names.to_vec());
        e.connect_changed(move |e| {
            if let Some(d) = d2.upgrade() {
                let t = e.text();
                d.set_response_enabled("save", !t.trim().is_empty());
                // (the same name again: said before, not after)
                d.set_response_label("save", tr(if names.iter().any(|n| n == t.trim()) { "scr.save_over" } else { "scr.save_go" }));
            }
        });
        let me = self.me.borrow().clone();
        let e2 = e.clone();
        d.connect_response(Some("save"), move |_, _| {
            if let Some(p) = me.upgrade() {
                let (l, name) = (p.now.borrow().as_ref().clone(), e2.text().to_string());
                p.shelf(move || screens::save_own(&l, &name), None);
            }
        });
        d.present(Some(&st.host));
        e.grab_focus();
    }

    fn forget(self: &Rc<Self>, name: &str) {
        let (l, n) = (self.now.borrow().as_ref().clone(), name.to_string());
        self.shelf(move || screens::forget_own(&l, &n), Some(trf("scr.forgotten", &[&name])));
    }

    /// Change the saved setups, then show them again.
    fn shelf(&self, f: impl FnOnce() -> andalus_core::Result<()> + Send + 'static, said: Option<String>) {
        let (Some(st), me) = (self.st.upgrade(), self.me.borrow().clone()) else { return };
        let st2 = st.clone();
        st.spawn(async move {
            match engine::bg(f).await {
                Ok(()) => {
                    if let Some(t) = said {
                        st2.toast(&t);
                    }
                }
                Err(e) => {
                    eprintln!("andalus-center: screens: {e}");
                    st2.toast(tr("scr.not_saved"));
                }
            }
            if let Some(p) = me.upgrade() {
                p.load();
            }
        });
    }
}

/// Where the search finds it.
fn named(c: &Choice, id: &str) {
    match c.row() {
        Some(r) => r.set_widget_name(&kit::at_name(id)),
        None => c.widget().set_widget_name(&kit::at_name(id)),
    }
}

/// HDR and its wide colours belong together (KDE's own page sets both).
fn set_hdr(w: &mut Want, on: bool) {
    w.hdr = Some(on);
    if w.wcg.is_some() {
        w.wcg = Some(on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want() -> Want {
        let text = include_str!("../../../../crates/andalus-core/samples/screens/one.json");
        screens::parse_doctor(text, &Default::default()).unwrap().screens[0].want()
    }

    #[test]
    fn the_bar_says_only_what_is_other() {
        let was = want();
        assert_eq!(differs(&was, &was, false), "");
        let mut w = was.clone();
        w.scale = 1.25;
        assert!(differs(&was, &w, false).contains("125"));
        w.hdr = Some(!w.hdr.unwrap_or(false));
        assert_eq!(differs(&was, &w, false).matches(", ").count(), 1);
    }
}
