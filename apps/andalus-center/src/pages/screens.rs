//! Screens (a tab of Devices): the screens as they stand, what could be better, ready setups, and
//! beside them everything one can set on the chosen screen. Nothing here changes a screen by itself:
//! a change goes through [`screens_ask`], which asks on the screens and otherwise goes back.
use super::home::{heading, room, short};
use super::screens_ask::{self as ask, Job};
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine::{self, Level};
use crate::glyph::Glyph;
use crate::i18n::{tr, trf};
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::theme::Width;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use adw::subclass::prelude::*;
use andalus_core::screens::{self, Finding, Layout, Own, Preset, Screen, Setup, Trouble, Turn, Vrr, Want};
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// c: the screens and what could be better, r: the chosen one's options, p: ready setups.
fn plan(w: Width) -> &'static Plan {
    use Track::{Auto, Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0), Rem(21.0)], rows: &[Auto, Fr(1.0)], map: &[&["c", "r"], &["p", "r"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(26.0)], rows: &[Auto, Fr(1.0)], map: &[&["c", "r"], &["p", "r"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(32.0)], rows: &[Auto, Fr(1.0)], map: &[&["c", "r"], &["p", "r"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

pub fn court(window: i32) -> i32 {
    plan(crate::theme::width()).lit(window, GAP)
}

// ------------------------------------------------------------------------------------- words

/// "144 Hz"; two that would look the same get their decimals.
fn hz(v: f64, exact: bool) -> String {
    ltr(&if exact { format!("{v:.2} Hz") } else { format!("{v:.0} Hz") })
}

fn size(w: i32, h: i32) -> String {
    ltr(&format!("{w} × {h}"))
}

/// A line that may begin with a name or a number: it still runs in the language's direction.
fn line(s: String) -> String {
    if crate::i18n::is_arabic() { format!("\u{200f}{s}") } else { s }
}

fn percent(v: f64) -> String {
    crate::i18n::percent((v * 100.0).round() as u32)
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

// ------------------------------------------------------------------------------------- the picture

/// Where each screen is drawn, in the desktop's own measure: those that are on where they stand,
/// those that are off or repeat another beside them.
fn rects(l: &Layout, s: &Setup) -> Vec<(String, [f64; 4])> {
    let mut v: Vec<(String, [f64; 4])> = s
        .placed()
        .map(|w| {
            let (a, b) = w.size();
            (w.key.clone(), [w.x, w.y, a, b].map(f64::from))
        })
        .collect();
    let right = v.iter().map(|(_, r)| r[0] + r[2]).fold(0.0, f64::max);
    let deep = v.iter().map(|(_, r)| r[1] + r[3]).fold(0.0, f64::max).max(1.0);
    let mut x = right + deep * 0.12;
    for w in s.screens.iter().filter(|w| !w.placed()) {
        let (a, b) = l.screen(&w.key).and_then(Screen::native).unwrap_or((1920, 1080));
        let k = deep * 0.6 / f64::from(b.max(1));
        v.push((w.key.clone(), [x, deep * 0.4, f64::from(a) * k, deep * 0.6]));
        x += f64::from(a) * k + deep * 0.12;
    }
    v
}

/// The scale and the free edges to draw `rects` in the middle of w x h.
fn fitted(r: &[(String, [f64; 4])], w: f64, h: f64) -> (f64, f64, f64) {
    let (a, b) = r.iter().fold((1.0f64, 1.0f64), |(a, b), (_, r)| (a.max(r[0] + r[2]), b.max(r[1] + r[3])));
    let k = (w / a).min(h / b);
    (k, (w - a * k) / 2.0, (h - b * k) / 2.0)
}

mod imp {
    use super::*;

    /// Lines under each other in the middle; those that do not fit whole are left out, the last first.
    #[derive(Default)]
    pub struct Lines;

    #[glib::object_subclass]
    impl ObjectSubclass for Lines {
        const NAME: &'static str = "AndalusLines";
        type Type = super::Lines;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Lines {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl Lines {
        fn all(&self) -> Vec<gtk::Widget> {
            std::iter::successors(self.obj().first_child(), gtk::Widget::next_sibling).collect()
        }
    }

    impl WidgetImpl for Lines {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let each = self.all().into_iter().map(|c| c.measure(o, -1).1);
            (0, if o == gtk::Orientation::Horizontal { each.max().unwrap_or(0) } else { each.sum() }, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let all: Vec<_> = self.all().into_iter().map(|c| (c.measure(gtk::Orientation::Vertical, -1).1, c)).collect();
            let mut deep = 0;
            let n = all.iter().take_while(|(x, _)| { deep += x; deep <= h }).count();
            let mut y = (h - all[..n].iter().map(|x| x.0).sum::<i32>()) / 2;
            for (i, (x, c)) in all.iter().enumerate() {
                c.set_child_visible(i < n);
                if i < n {
                    let _ = c.measure(gtk::Orientation::Horizontal, -1);
                    c.size_allocate(&gtk::Allocation::new(0, y, w, *x), -1);
                    y += x;
                }
            }
        }
    }

    /// The screens, each a button, to scale and where they stand (left is left in Arabic too).
    #[derive(Default)]
    pub struct Wall {
        pub rects: RefCell<Vec<(String, [f64; 4])>>,
        pub buttons: RefCell<Vec<(String, gtk::ToggleButton)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Wall {
        const NAME: &'static str = "AndalusWall";
        type Type = super::Wall;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("wall");
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Wall {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Wall {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, w: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (crate::theme::rem(8.0), crate::theme::rem(30.0), -1, -1);
            }
            // as high as the arrangement needs at this width, within reason
            let r = self.rects.borrow();
            let (k, _, _) = fitted(&r, f64::from(if w > 0 { w } else { crate::theme::rem(30.0) }), 1e9);
            let deep = r.iter().map(|(_, r)| r[1] + r[3]).fold(1.0, f64::max);
            let most = if crate::theme::width() == Width::Small { 12.0 } else { 17.0 };
            let h = ((deep * k) as i32).clamp(crate::theme::rem(6.0), crate::theme::rem(most));
            (h, h, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let r = self.rects.borrow();
            let (k, ox, oy) = fitted(&r, f64::from(w), f64::from(h));
            // (the gap between two screens: their rings do not touch)
            let gap = 3.0;
            for (key, b) in self.buttons.borrow().iter() {
                let Some((_, r)) = r.iter().find(|x| x.0 == *key) else { continue };
                let (x, y) = (ox + r[0] * k + gap, oy + r[1] * k + gap);
                let (bw, bh) = ((r[2] * k - 2.0 * gap).max(1.0) as i32, (r[3] * k - 2.0 * gap).max(1.0) as i32);
                let least = (b.measure(gtk::Orientation::Horizontal, -1).0, b.measure(gtk::Orientation::Vertical, -1).0);
                b.size_allocate(&gtk::Allocation::new(x as i32, y as i32, bw.max(least.0), bh.max(least.1)), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Wall(ObjectSubclass<imp::Wall>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

glib::wrapper! {
    pub struct Lines(ObjectSubclass<imp::Lines>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// What stands on a screen in the picture; what has no room is left out, its tooltip has it all.
fn face(s: &Screen, main: bool, several: bool) -> gtk::Widget {
    let b: Lines = glib::Object::new();
    let mut lines = vec![(s.title(), "scr-name")];
    match s.now().filter(|_| s.on) {
        Some(m) => lines.extend([(size(m.w, m.h), "scr-what"), (hz(m.hz, false), "scr-what")]),
        None => lines.push((tr("scr.is_off").into(), "scr-what")),
    }
    if s.mirrors.is_some() {
        lines.push((tr("scr.repeats").into(), "scr-main"));
    } else if main && several {
        lines.push((tr("scr.main").into(), "scr-main"));
    }
    for (t, class) in lines {
        let l = short(&t, class);
        l.set_xalign(0.5);
        l.set_parent(&b);
    }
    b.upcast()
}

/// All that is known about a screen, for its tooltip and a screen reader.
fn about(l: &Layout, s: &Screen) -> String {
    let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
    let mut v = vec![ltr(&s.title())];
    if let Some(i) = s.inches() {
        v.push(trf("scr.inches", &[&ltr(&format!("{i:.0}"))]));
    }
    match s.now().filter(|_| s.on) {
        Some(m) => v.extend([size(m.w, m.h), hz(m.hz, false), percent(s.scale)]),
        None => v.push(tr("scr.is_off").into()),
    }
    if s.mirrors.is_some() {
        v.push(tr("scr.repeats").into());
    } else if l.main().is_some_and(|m| m.key == s.key) {
        v.push(tr("scr.main").into());
    }
    v.push(ltr(&s.name));
    line(v.join(sep))
}

impl Wall {
    fn new(l: &Layout, chosen: &str, pick: impl Fn(&str) + 'static) -> Wall {
        let o: Wall = glib::Object::new();
        o.update_property(&[gtk::accessible::Property::Label(tr("dev.screens"))]);
        let pick = Rc::new(pick);
        let main = l.main().map(|m| m.key.clone());
        let mut first: Option<gtk::ToggleButton> = None;
        // (Tab goes from left to right)
        let r = rects(l, &l.setup());
        let mut order: Vec<&Screen> = l.screens.iter().collect();
        order.sort_by_key(|s| r.iter().find(|x| x.0 == s.key).map_or(0, |x| x.1[0] as i64));
        for s in order {
            let b = gtk::ToggleButton::builder().child(&face(s, main.as_ref() == Some(&s.key), l.screens.len() > 1)).build();
            b.add_css_class("scr");
            if !s.on {
                b.add_css_class("off");
            }
            let words = about(l, s);
            b.set_tooltip_text(Some(&words));
            b.update_property(&[gtk::accessible::Property::Label(&words)]);
            b.set_group(first.as_ref());
            first.get_or_insert_with(|| b.clone());
            b.set_active(s.key == chosen);
            let (key, pick) = (s.key.clone(), pick.clone());
            b.connect_toggled(move |b| if b.is_active() { pick(&key) });
            b.set_parent(&o);
            o.imp().buttons.borrow_mut().push((s.key.clone(), b));
        }
        o.imp().rects.replace(r);
        o
    }
}

/// A setup as a small picture; the main screen is filled.
fn little(l: &Rc<Layout>, s: Setup) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::new();
    a.add_css_class("setup-pic");
    a.set_hexpand(true);
    a.set_accessible_role(gtk::AccessibleRole::Presentation);
    let l = l.clone();
    a.set_draw_func(move |a, c, w, h| {
        let ink = a.color();
        let r: Vec<_> = rects(&l, &s).into_iter().filter(|(k, _)| s.get(k).is_some_and(|w| w.on)).collect();
        let (k, ox, oy) = fitted(&r, f64::from(w), f64::from(h));
        for (key, r) in &r {
            let main = s.main().is_some_and(|m| m.key == *key);
            let same = s.get(key).is_some_and(|w| w.mirrors.is_some());
            c.set_source_rgba(ink.red().into(), ink.green().into(), ink.blue().into(), if main || same { 1.0 } else { 0.35 });
            c.rectangle(ox + r[0] * k + 1.5, oy + r[1] * k + 1.5, (r[2] * k - 3.0).max(1.0), (r[3] * k - 3.0).max(1.0));
            let _ = c.fill();
        }
    });
    a
}

// ------------------------------------------------------------------------------------- the page

/// Everything that is read, off the window's thread.
struct Facts {
    layout: Result<Layout, Trouble>,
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
        layout,
    }
}

struct Page {
    st: Weak<Studio>,
    me: RefCell<Weak<Page>>,
    root: gtk::Box,
    /// the screen whose options are shown
    chosen: RefCell<String>,
    /// how the screens are now, and how they would be with what was chosen here
    now: RefCell<Rc<Layout>>,
    draft: RefCell<Setup>,
    ready: RefCell<Vec<gtk::Button>>,
    asking: Cell<bool>,
    /// the option the search was after
    at: RefCell<Option<String>>,
}

pub fn build(st: &Rc<Studio>, at: Option<&str>) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let p = Rc::new(Page {
        st: Rc::downgrade(st),
        me: RefCell::default(),
        root: root.clone(),
        chosen: RefCell::default(),
        now: RefCell::default(),
        draft: RefCell::new(Layout::default().setup()),
        ready: RefCell::default(),
        asking: Cell::new(false),
        at: RefCell::new(at.map(String::from)),
    });
    p.me.replace(Rc::downgrade(&p));
    st.keep(p.clone());
    let spin = widgets::spinner_box(tr("common.looking"));
    spin.add_css_class("pg");
    root.append(&spin);
    p.load();
    // a screen is plugged in or out while the page is open
    if let Some(m) = gdk::Display::default().map(|d| d.monitors()) {
        let w = Rc::downgrade(&p);
        let id = m.connect_items_changed(move |_, _, _, _| {
            let w = w.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(700), move || {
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
        glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || {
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
        let down = self.root.first_child().and_downcast::<gtk::ScrolledWindow>().map(|s| s.vadjustment().value());
        self.now.replace(l.clone());
        self.draft.replace(l.setup());
        if l.screen(&self.chosen.borrow()).is_none() {
            // the one there is most to say about, else the main one
            let first = screens::check(&l).iter().find_map(|f| match f {
                Finding::Slow { key, .. } | Finding::NotNative { key, .. } => Some(key.clone()),
                _ => None,
            });
            self.chosen.replace(first.or_else(|| l.main().map(|m| m.key.clone())).unwrap_or_else(|| l.screens[0].key.clone()));
        }
        let page = Areas::new(GAP, plan);
        page.add_css_class("dev-body");
        let r = room();
        r.add_css_class("scr-room");
        r.set_valign(gtk::Align::Start);
        self.options(&r);
        page.put("c", &self.picture(&l, f.left, &r));
        page.put("p", &self.setups(&l, f.own, f.before_game));
        page.put("r", &r);
        let sc = super::scrolls(&page);
        sc.set_vexpand(true);
        widgets::clear(&self.root);
        self.root.append(&sc);
        if let (Some(y), Some(s)) = (down, sc.downcast_ref::<gtk::ScrolledWindow>().cloned()) {
            glib::idle_add_local_once(move || s.vadjustment().set_value(y));
        }
    }

    fn trouble(self: &Rc<Self>, t: Option<Trouble>) {
        let (title, text) = match &t {
            Some(Trouble::NotKde) => ("scr.no_kde", "scr.no_kde_d"),
            Some(Trouble::NotWayland) => ("scr.no_wayland", "scr.no_wayland_d"),
            Some(Trouble::NoTool) => ("scr.no_tool", "scr.no_tool_d"),
            Some(Trouble::Failed(e)) => {
                eprintln!("andalus-center: screens: {e}");
                ("scr.failed", "scr.failed_d")
            }
            None => ("scr.none", "scr.failed_d"),
        };
        widgets::clear(&self.root);
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("pg");
        let r = room();
        r.set_valign(gtk::Align::Start);
        r.append(&heading(tr(title)));
        r.append(&label(tr(text), &["basket-sub"]));
        // (another desktop stays another desktop: nothing to try again)
        if !matches!(t, Some(Trouble::NotKde | Trouble::NotWayland)) {
            let again = gtk::Button::with_label(tr("scr.again"));
            again.add_css_class("ledge");
            again.set_halign(gtk::Align::Start);
            let f = self.on(|p| p.load());
            again.connect_clicked(move |_| f());
            r.append(&again);
        }
        b.append(&r);
        self.root.append(&b);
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

    // --------------------------------------------------------------------------- picture and checks

    fn picture(self: &Rc<Self>, l: &Rc<Layout>, left: Option<Setup>, r: &gtk::Box) -> gtk::Box {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        if let Some(to) = left {
            let n = widgets::notice(Level::Warn, tr("scr.left"), tr("scr.left_d"));
            n.add_css_class("scr-left");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, crate::theme::rem(0.7));
            for (key, class, back) in [("scr.ask_back", "basket-go", true), ("scr.ask_keep", "ledge", false)] {
                let x = gtk::Button::with_label(tr(key));
                x.add_css_class(class);
                x.set_valign(gtk::Align::Center);
                let to = to.clone();
                let f = self.on(move |p| {
                    andalus_core::screenguard::forget_left_over();
                    if back { p.attempt(to.clone(), None) } else { p.load() }
                });
                x.connect_clicked(move |_| f());
                row.append(&x);
            }
            n.append(&row);
            b.append(&n);
        }
        let (me, r) = (self.me.borrow().clone(), r.downgrade());
        b.append(&Wall::new(l, &self.chosen.borrow(), move |key| {
            if let (Some(p), Some(r)) = (me.upgrade(), r.upgrade()) {
                // (what was chosen for the other one and not tried is taken back)
                p.chosen.replace(key.to_string());
                let now = p.now.borrow().setup();
                p.draft.replace(now);
                p.options(&r);
            }
        }));
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        foot.add_css_class("wall-foot");
        let id = gtk::Button::with_label(tr("scr.identify"));
        id.add_css_class("ledge");
        id.set_tooltip_text(Some(tr("scr.identify_d")));
        let f = self.on(Page::identify);
        id.connect_clicked(move |_| f());
        // (one screen is that one)
        let several = l.screens.len() > 1;
        if several {
            foot.append(&id);
        }
        // KDE's own page moves screens freely
        let kde = gtk::Button::with_label(tr(if several { "scr.kde" } else { "scr.kde_one" }));
        kde.add_css_class("flat");
        kde.add_css_class("more-link");
        kde.set_tooltip_text(Some(tr("scr.kde_d")));
        let f = self.on(|p| if let Some(st) = p.st.upgrade() { widgets::launch_with(&st, "systemsettings", &["kcm_kscreen"]) });
        kde.connect_clicked(move |_| f());
        foot.append(&kde);
        b.append(&foot);
        b.append(&self.checks(l));
        b
    }

    fn checks(self: &Rc<Self>, l: &Rc<Layout>) -> gtk::Box {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("scr-checks");
        b.append(&heading(tr("scr.checks")));
        let found = screens::check(l);
        let row = |icon: &str, class: &str, text: &str, more: &str, fix: Option<(String, Setup)>| {
            let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            r.add_css_class("scr-check");
            if !class.is_empty() {
                r.add_css_class(class);
            }
            let g = Glyph::new(icon, 22);
            g.set_valign(gtk::Align::Center);
            r.append(&g);
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.set_hexpand(true);
            v.set_valign(gtk::Align::Center);
            v.append(&label(text, &["know-t"]));
            if !more.is_empty() {
                v.append(&label(more, &["know-d"]));
            }
            r.append(&v);
            if let Some((name, s)) = fix {
                let x = gtk::Button::with_label(&name);
                x.add_css_class("ledge");
                x.set_valign(gtk::Align::Center);
                x.update_property(&[gtk::accessible::Property::Description(text)]);
                let f = self.on(move |p| p.attempt(s.clone(), None));
                x.connect_clicked(move |_| f());
                r.append(&x);
            }
            b.append(&r);
        };
        if !found.iter().any(Finding::matters) {
            row("check", "good", tr("scr.good"), "", None);
        }
        let name = |k: &str| l.screen(k).map(|s| ltr(&s.title())).unwrap_or_default();
        let with = |key: &str, f: &dyn Fn(&mut Want)| {
            let mut s = l.setup();
            s.change(key, |w| f(w));
            s
        };
        for f in &found {
            let class = if f.matters() { "need" } else { "" };
            let icon = if f.matters() { "warn" } else { "help" };
            match f {
                Finding::Slow { key, now, best } => {
                    let s = with(key, &|w| w.hz = *best);
                    row(icon, class, &trf("scr.f_slow", &[&name(key), &hz(*best, false), &hz(*now, false)]), tr("scr.f_slow_d"), Some((trf("scr.set_to", &[&hz(*best, false)]), s)));
                }
                Finding::NotNative { key, now, native } => {
                    let best = l.screen(key).and_then(|s| s.speeds(native.0, native.1).first().copied());
                    let s = with(key, &|w| (w.w, w.h, w.hz) = (native.0, native.1, best.unwrap_or(w.hz)));
                    row(icon, class, &trf("scr.f_size", &[&name(key), &size(native.0, native.1), &size(now.0, now.1)]), tr("scr.f_size_d"), Some((trf("scr.set_to", &[&size(native.0, native.1)]), s)));
                }
                Finding::WrongPort { key } => row(icon, class, &trf("scr.f_port", &[&name(key)]), tr("scr.f_port_d"), None),
                Finding::Scale { key, now, good } => {
                    let s = with(key, &|w| w.scale = *good);
                    row(icon, class, &trf(if good > now { "scr.f_small" } else { "scr.f_large" }, &[&name(key)]), &trf("scr.f_scale_d", &[&percent(*now), &percent(*good)]), Some((trf("scr.set_to", &[&percent(*good)]), s)));
                }
                Finding::VrrOff { key } => {
                    let s = with(key, &|w| w.vrr = Some(Vrr::Automatic));
                    row(icon, class, &trf("scr.f_vrr", &[&name(key)]), tr("scr.f_vrr_d"), Some((tr("scr.turn_on").into(), s)));
                }
                Finding::HdrOn { key } => {
                    let s = with(key, &|w| set_hdr(w, false));
                    row(icon, class, &trf("scr.f_hdr", &[&name(key)]), tr("scr.f_hdr_d"), Some((tr("scr.turn_off").into(), s)));
                }
                Finding::MixedScales => row(icon, class, tr("scr.f_mixed"), tr("scr.f_mixed_d"), None),
                Finding::Twins => row(icon, class, tr("scr.f_twins"), tr("scr.f_twins_d"), None),
            }
        }
        b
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

    // --------------------------------------------------------------------------- ready setups

    fn setups(self: &Rc<Self>, l: &Rc<Layout>, own: Vec<Own>, before_game: Option<Setup>) -> gtk::Box {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.set_valign(gtk::Align::Start);
        let h = heading(tr("scr.setups"));
        h.add_css_class("opt-h");
        b.append(&h);
        let shelf = Shelf::new(12.5, 9.0);
        let now = l.setup();
        let card = |name: &str, what: &str, s: Setup, game: Option<bool>| {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.append(&little(l, s.clone()));
            let n = short(name, "setup-name");
            v.append(&n);
            let is = s.same(&now);
            v.append(&short(if is { tr("scr.is_now") } else { what }, "setup-what"));
            let x = gtk::Button::builder().child(&v).build();
            x.add_css_class("ledge");
            x.add_css_class("setup");
            x.set_sensitive(!is);
            x.set_tooltip_text(Some(what).filter(|w| !w.is_empty()));
            x.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(if is { tr("scr.is_now") } else { what })]);
            let f = self.on(move |p| p.attempt(s.clone(), game));
            x.connect_clicked(move |_| f());
            x
        };
        // for games, and back
        match before_game {
            Some(s) => shelf.put(&card(tr("scr.p_ungame"), tr("scr.p_ungame_d"), s, Some(false))),
            None => shelf.put(&card(tr("scr.p_game"), tr(if l.screens.len() > 1 { "scr.p_game_d" } else { "scr.p_game_one" }), screens::preset(l, &Preset::Game), Some(true))),
        }
        for p in screens::presets(l) {
            let (name, what) = match &p {
                Preset::Right => (tr("scr.p_right").to_string(), tr("scr.p_right_d")),
                Preset::Left => (tr("scr.p_left").to_string(), tr("scr.p_left_d")),
                Preset::Mirror => (tr("scr.p_mirror").to_string(), tr("scr.p_mirror_d")),
                Preset::Only(k) => (trf("scr.p_only", &[&ltr(&l.screen(k).map(|s| if s.twin { s.name.clone() } else { s.title() }).unwrap_or_default())]), tr("scr.p_only_d")),
                Preset::Tv => (tr("scr.p_tv").to_string(), tr("scr.p_tv_d")),
                Preset::Game => continue,
            };
            shelf.put(&card(&name, what, screens::preset(l, &p), None));
        }
        let names: Vec<String> = own.iter().map(|o| o.name.clone()).collect();
        for o in own {
            let over = gtk::Overlay::new();
            over.set_child(Some(&card(&o.name, tr("scr.p_own"), o.setup.fit(l), None)));
            let x = gtk::Button::builder().child(&Glyph::new("win-close", 20)).halign(gtk::Align::End).valign(gtk::Align::Start).build();
            x.add_css_class("setup-forget");
            let forget = trf("scr.forget", &[&o.name]);
            x.set_tooltip_text(Some(&forget));
            x.update_property(&[gtk::accessible::Property::Label(&forget)]);
            let name = o.name.clone();
            let f = self.on(move |p| p.forget(&name));
            x.connect_clicked(move |_| f());
            over.add_overlay(&x);
            shelf.put(&over);
        }
        b.append(&shelf);
        let save = gtk::Button::with_label(tr("scr.save"));
        save.add_css_class("flat");
        save.add_css_class("more-link");
        save.set_halign(gtk::Align::Start);
        let f = self.on(move |p| p.save(&names));
        save.connect_clicked(move |_| f());
        b.append(&save);
        b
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

    // --------------------------------------------------------------------------- the chosen screen

    /// Something was chosen: is there anything to try?
    fn changed(&self) {
        let differs = !self.draft.borrow().same(&self.now.borrow().setup());
        for b in self.ready.borrow().iter() {
            b.set_sensitive(differs);
        }
    }

    fn set(&self, f: impl FnOnce(&mut Want)) {
        let key = self.chosen.borrow().clone();
        self.draft.borrow_mut().change(&key, f);
        self.changed();
    }

    fn options(self: &Rc<Self>, r: &gtk::Box) {
        widgets::clear(r);
        self.ready.borrow_mut().clear();
        let l = self.now.borrow().clone();
        let Some(s) = l.screen(&self.chosen.borrow()).cloned() else { return };
        let s = Rc::new(s);
        let w = s.want();
        let h = heading(&s.title());
        r.append(&h);
        let mut facts = vec![];
        if let Some(i) = s.inches() {
            facts.push(trf("scr.inches", &[&ltr(&format!("{i:.0}"))]));
        }
        facts.push(trf(if s.panel { "scr.built_in" } else { "scr.plugged" }, &[&ltr(&s.name)]));
        if let Some(b) = s.best_hz() {
            facts.push(trf("scr.up_to", &[&hz(b, false)]));
        }
        r.append(&label(&line(facts.join(" · ")), &["basket-sub"]));
        let mut places: Vec<(&str, gtk::Widget)> = vec![];

        if l.screens.len() > 1 {
            let others = l.screens.iter().any(|o| o.on && o.key != s.key);
            let (row, on) = toggle(tr("scr.on"), tr("scr.on_d"), s.on);
            // (the last one stays on; a built-in one may not be able to go off)
            on.set_sensitive(!s.on || others && s.can_disable);
            let p = self.clone_weak();
            on.connect_active_notify(move |x| {
                if let Some(p) = p.upgrade() {
                    let on = x.is_active();
                    let l = p.now.borrow().clone();
                    p.set(|w| w.on = on);
                    if on && l.screen(&p.chosen.borrow()).is_some_and(|s| s.on) {
                        p.draft.borrow_mut().stand_as(&l.setup());
                        p.changed();
                    }
                }
            });
            r.append(&row);
            let is_main = l.main().is_some_and(|m| m.key == s.key);
            let (row, main) = toggle(tr("scr.main"), tr("scr.main_d"), is_main);
            main.set_sensitive(s.on && !is_main && s.mirrors.is_none());
            let p = self.clone_weak();
            main.connect_active_notify(move |x| {
                let Some(p) = p.upgrade() else { return };
                let was = p.now.borrow().main().map(|m| m.key.clone()).unwrap_or_default();
                let key = if x.is_active() { p.chosen.borrow().clone() } else { was };
                p.draft.borrow_mut().set_main(&key);
                p.changed();
            });
            r.append(&row);
        }

        if !s.modes.is_empty() {
            // the speeds and the good scale depend on the size
            let speeds: Rc<RefCell<Vec<f64>>> = Rc::default();
            let quiet = Rc::new(Cell::new(false));
            let speed = gtk::DropDown::from_strings(&[]);
            let scale = gtk::DropDown::from_strings(&[]);
            let mut steps: Vec<f64> = (4..=12).map(|q| f64::from(q) / 4.0).filter(|v| *v <= 3.0).collect();
            if !steps.iter().any(|v| (v - w.scale).abs() < 0.005) {
                steps.push(w.scale);
                steps.sort_by(f64::total_cmp);
            }
            let steps = Rc::new(steps);
            let fill = {
                let (s, speeds, quiet, speed, scale, steps) = (s.clone(), speeds.clone(), quiet.clone(), speed.downgrade(), scale.downgrade(), steps.clone());
                move |w: &Want| {
                    let (Some(speed), Some(scale)) = (speed.upgrade(), scale.upgrade()) else { return };
                    quiet.set(true);
                    let v = s.speeds(w.w, w.h);
                    let names: Vec<String> = v.iter().map(|x| hz(*x, v.iter().filter(|y| y.round() == x.round()).count() > 1)).collect();
                    speed.set_model(Some(&gtk::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>())));
                    let at = v.iter().enumerate().min_by(|a, b| (a.1 - w.hz).abs().total_cmp(&(b.1 - w.hz).abs())).map_or(0, |x| x.0);
                    speed.set_selected(at as u32);
                    speeds.replace(v);
                    let good = s.good_scale_at(w.w, w.h);
                    let names: Vec<String> = steps.iter().map(|x| if good == Some(*x) { trf("scr.good_one", &[&percent(*x)]) } else { percent(*x) }).collect();
                    scale.set_model(Some(&gtk::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>())));
                    let at = steps.iter().position(|v| (v - w.scale).abs() < 0.005).unwrap_or(0);
                    scale.set_selected(at as u32);
                    quiet.set(false);
                }
            };
            fill(&w);
            let (p, q) = (self.clone_weak(), quiet.clone());
            speed.connect_selected_notify(move |d| {
                if let (Some(p), Some(v), false) = (p.upgrade(), speeds.borrow().get(d.selected() as usize).copied(), q.get()) {
                    p.set(|w| w.hz = v);
                }
            });
            let (p, q) = (self.clone_weak(), quiet);
            scale.connect_selected_notify(move |d| {
                if let (Some(p), Some(v), false) = (p.upgrade(), steps.get(d.selected() as usize).copied(), q.get()) {
                    p.set(|w| w.scale = v);
                }
            });
            r.append(&listed(tr("scr.speed"), tr("scr.speed_d"), &speed));

            let sizes = s.sizes();
            let native = s.native();
            let names: Vec<String> = sizes.iter().map(|x| if native == Some(*x) { trf("scr.own_one", &[&size(x.0, x.1)]) } else { size(x.0, x.1) }).collect();
            let d = drop_down(&names, sizes.iter().position(|x| *x == (w.w, w.h)).unwrap_or(0));
            let (p, s2) = (self.clone_weak(), s.clone());
            d.connect_selected_notify(move |d| {
                let (Some(p), Some((a, b))) = (p.upgrade(), sizes.get(d.selected() as usize).copied()) else { return };
                // (the speed it had, when this size has it too, else the best)
                let v = s2.speeds(a, b);
                p.set(|w| {
                    let hz = v.iter().find(|x| (*x - w.hz).abs() < 1.0).or(v.first()).copied().unwrap_or(w.hz);
                    (w.w, w.h, w.hz) = (a, b, hz);
                });
                let want = p.draft.borrow().get(&p.chosen.borrow()).cloned();
                if let Some(w) = want {
                    fill(&w);
                }
            });
            r.append(&listed(tr("scr.size"), tr("scr.size_d"), &d));
            r.append(&listed(tr("scr.scale"), tr("scr.scale_d"), &scale));
            places.extend([("speed", speed.upcast()), ("size", d.upcast()), ("scale", scale.upcast())]);
        }

        let mut turns = Turn::OFFERED.to_vec();
        if !turns.contains(&w.turn) {
            turns.push(w.turn);
        }
        let tall = s.native().is_some_and(|(a, b)| b > a);
        let names: Vec<String> = turns.iter().map(|t| turn_name(*t, tall).to_string()).collect();
        let d = drop_down(&names, turns.iter().position(|t| *t == w.turn).unwrap_or(0));
        let p = self.clone_weak();
        d.connect_selected_notify(move |d| {
            if let (Some(p), Some(t)) = (p.upgrade(), turns.get(d.selected() as usize).copied()) {
                p.set(|w| w.turn = t);
            }
        });
        // (the names differ in length: the list keeps its width)
        d.set_size_request(crate::theme::rem(11.0), -1);
        r.append(&listed(tr("scr.turn"), tr("scr.turn_d"), &d));
        places.push(("turn", d.upcast()));

        if let Some(v) = w.vrr {
            let names: Vec<String> = Vrr::ALL.iter().map(|v| vrr_name(*v).to_string()).collect();
            let d = drop_down(&names, Vrr::ALL.iter().position(|x| *x == v).unwrap_or(0));
            let p = self.clone_weak();
            d.connect_selected_notify(move |d| {
                if let (Some(p), Some(v)) = (p.upgrade(), Vrr::ALL.get(d.selected() as usize).copied()) {
                    p.set(|w| w.vrr = Some(v));
                }
            });
            r.append(&listed(tr("scr.vrr"), tr("scr.vrr_d"), &d));
            places.push(("vrr", d.upcast()));
        }
        if let Some(v) = w.hdr {
            let (row, x) = toggle(tr("scr.hdr"), tr("scr.hdr_d"), v);
            let p = self.clone_weak();
            x.connect_active_notify(move |x| {
                if let Some(p) = p.upgrade() {
                    let on = x.is_active();
                    p.set(|w| set_hdr(w, on));
                }
            });
            r.append(&row);
            places.push(("hdr", x.upcast()));
        }
        // what it cannot do is said once, quietly
        let cannot = match (w.vrr.is_some(), w.hdr.is_some()) {
            (true, true) => "",
            (true, false) => tr("scr.no_hdr"),
            (false, true) => tr("scr.no_vrr"),
            (false, false) => tr("scr.no_both"),
        };
        if !cannot.is_empty() {
            let c = label(cannot, &["opt-what"]);
            c.set_margin_top(crate::theme::rem(0.5));
            r.append(&c);
        }

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("buttons");
        let go = gtk::Button::with_label(tr("scr.try"));
        go.add_css_class("basket-go");
        go.set_hexpand(true);
        let f = self.on(|p| {
            let to = p.draft.borrow().clone();
            p.attempt(to, None);
        });
        go.connect_clicked(move |_| f());
        let no = gtk::Button::with_label(tr("scr.discard"));
        no.add_css_class("ledge");
        let (f, r2) = (self.clone_weak(), r.downgrade());
        no.connect_clicked(move |_| {
            if let (Some(p), Some(r)) = (f.upgrade(), r2.upgrade()) {
                let now = p.now.borrow().setup();
                p.draft.replace(now);
                p.options(&r);
            }
        });
        row.append(&go);
        row.append(&no);
        r.append(&row);
        r.append(&label(tr("scr.try_d"), &["opt-what", "try-d"]));
        self.ready.replace(vec![go, no]);
        self.changed();

        // what the search was after
        if let Some(x) = self.at.take().and_then(|at| places.into_iter().find(|p| p.0 == at)) {
            glib::idle_add_local_once(move || {
                if x.1.root().is_some() {
                    x.1.grab_focus();
                    crate::shelf::show(&x.1);
                }
            });
        }
    }

    fn clone_weak(&self) -> Weak<Page> {
        self.me.borrow().clone()
    }
}

/// HDR and its wide colours belong together (KDE's own page sets both).
fn set_hdr(w: &mut Want, on: bool) {
    w.hdr = Some(on);
    if w.wcg.is_some() {
        w.wcg = Some(on);
    }
}

fn drop_down(names: &[String], at: usize) -> gtk::DropDown {
    let d = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
    d.set_selected(at as u32);
    d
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

/// An option with a list: what it says stands under both, so that a longer choice never breaks it into
/// more lines.
fn listed(name: &str, what: &str, d: &gtk::DropDown) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("opt");
    b.add_css_class("listed");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let n = label(name, &["opt-name"]);
    n.set_hexpand(true);
    top.append(&n);
    d.set_valign(gtk::Align::Center);
    d.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(what)]);
    top.append(d);
    b.append(&top);
    b.append(&label(what, &["opt-what"]));
    b
}

/// An option that is on or off: its row and its switch.
fn toggle(name: &str, what: &str, on: bool) -> (gtk::Box, gtk::Switch) {
    let s = gtk::Switch::builder().active(on).build();
    s.add_css_class("sw");
    (option(name, what, &s), s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_to_scale_and_whole() {
        let r = vec![("a".to_string(), [0.0, 0.0, 2560.0, 1440.0]), ("b".to_string(), [2560.0, 360.0, 1920.0, 1080.0])];
        let (k, x, y) = fitted(&r, 448.0, 500.0);
        assert_eq!((k, x, y), (0.1, 0.0, 178.0));
        // a low place: the height decides
        let (k, x, y) = fitted(&r, 1000.0, 144.0);
        assert_eq!((k, y), (0.1, 0.0));
        assert_eq!(x, 276.0);
    }
}
