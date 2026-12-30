//! Our own widgets on the desktop: one see-through surface per screen, on the desktop's layer,
//! for the layouts that have widgets of ours (widgets.rs) — the person's page and the presets.
//!
//! It takes clicks only where a widget has something to click (the columns and apps of "Top apps"); all
//! else goes through to the desktop. It is drawn anew every 2 s at most, only when there is
//! something new, and nothing is read while no layout needs it or KWin sends it no frames (KWin 6.8
//! goes on sending them to a surface that windows cover, so that alone does not make it rest).
use crate::look::Wall;
use crate::widgets::{Act, Frame, Hit, Item, Scene};
use crate::{app, feed, layouts, page};
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

/// The boxes of a layout's own widgets in pixels, on a surface of this size.
pub fn place(i: &Item, w: f64, h: f64) -> [f64; 4] {
    let f = layouts::fit(w, h);
    let (bw, bh) = (i.w * f.sx, i.h * f.sy);
    [i.cx * f.sx - bw / 2.0, f.oy + i.cy * f.sy - bh / 2.0, bw, bh]
}

/// Pixels per unit of the design.
pub fn unit(w: f64, h: f64) -> f64 {
    let f = layouts::fit(w, h);
    f.sx.min(f.sy)
}

pub fn texture((px, w, h): (Vec<u8>, u32, u32)) -> gdk::Texture {
    gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8, &glib::Bytes::from_owned(px), w as usize * 3).upcast()
}

/// The time shown: the fixed one of the pictures, or now.
pub fn now() -> glib::DateTime {
    let fixed = std::env::var_os("ANDALUS_VISUAL_DEMO").and_then(|_| glib::DateTime::from_local(2026, 12, 20, 10, 10, 0.0).ok());
    fixed.or_else(|| glib::DateTime::now_local().ok()).unwrap_or_else(|| glib::DateTime::from_unix_utc(0).unwrap())
}

#[derive(Default)]
pub struct DeskImp {
    items: RefCell<Vec<Item>>,
    scene: RefCell<Scene>,
    data: RefCell<feed::Data>,
    hits: RefCell<Vec<Hit>>,
    /// a frame was asked for / painted (µs): asked long ago and not painted = covered
    asked: Cell<i64>,
    painted: Cell<i64>,
    minute: Cell<i64>,
    /// the wallpaper behind it, blurred, and its file
    wall: RefCell<Option<(String, Wall)>>,
    looks: Cell<u32>,
    /// the volume bar that is held
    bar: RefCell<Option<Act>>,
    /// until then the volume shown is the one that was set here (µs): a reading may be older
    own_sound: Cell<i64>,
    /// how far the wheel (or a touchpad) turned
    turned: Cell<f64>,
    /// where the pointer is (a wheel's event does not say)
    pointer: Cell<(f64, f64)>,
}

#[glib::object_subclass]
impl ObjectSubclass for DeskImp {
    const NAME: &'static str = "AndalusDesk";
    type Type = Desk;
    type ParentType = gtk::Widget;
}
impl ObjectImpl for DeskImp {}
impl WidgetImpl for DeskImp {
    fn snapshot(&self, snap: &gtk::Snapshot) {
        self.painted.set(glib::monotonic_time());
        let o = self.obj();
        let (w, h) = (o.width() as f64, o.height() as f64);
        if w < 1.0 || h < 1.0 {
            return;
        }
        let (data, now, wall) = (self.data.borrow(), now(), self.wall.borrow());
        let f = Frame { widget: o.upcast_ref(), data: &data, now: &now, unit: unit(w, h), screen: [0.0, 0.0, w, h], wall: wall.as_ref().map(|w| &w.1), real: true };
        let mut hits = vec![];
        for i in self.items.borrow().iter() {
            hits.extend(self.scene.borrow_mut().draw(snap, &f, i, place(i, w, h)));
        }
        if *self.hits.borrow() != hits {
            self.hits.replace(hits);
            let o = o.downgrade();
            // (the surface is busy painting: right after it)
            glib::idle_add_local_once(move || {
                if let Some(o) = o.upgrade() {
                    o.take_clicks();
                    // (the region counts from the next frame on: not in 2 s, now)
                    o.queue_draw();
                }
            });
        }
    }
}

glib::wrapper! {
    pub struct Desk(ObjectSubclass<DeskImp>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Desk {
    fn new(items: Vec<Item>) -> Desk {
        let d: Desk = glib::Object::new();
        d.set_direction(gtk::TextDirection::Ltr);
        d.imp().items.replace(items);
        d.imp().data.replace(feed::data());
        let click = gtk::GestureClick::new();
        let w = d.downgrade();
        click.connect_pressed(move |_, _, x, y| {
            let Some(d) = w.upgrade() else { return };
            if let Some(h) = d.hit(x, y) {
                match h.act {
                    Act::Sort(s) => {
                        d.imp().scene.borrow_mut().sorts.insert(h.item, (s, glib::monotonic_time()));
                    }
                    Act::Tick(task) => {
                        let page = d.imp().scene.borrow().page.clone();
                        if let Some(i) = d.imp().items.borrow().iter().find(|i| i.id == h.item) {
                            crate::todo::toggle(&page, &i.id, i.get("text"), &task);
                        }
                        // (the same page may be on another screen too)
                        desks().iter().filter(|o| **o != d).for_each(|o| o.ask_draw());
                    }
                    Act::App(key) => d.app_menu(&h.item, &key),
                    Act::Month(by, _) => d.turn_month(&h.item, by),
                    Act::Mute => {
                        let off = d.imp().data.borrow().sound.as_ref().is_some_and(|o| o.muted);
                        d.sound(None, Some(!off));
                    }
                    // (the drag below; days are only read)
                    Act::Volume { .. } | Act::Days => {}
                    Act::Player(what) => {
                        let mut data = d.imp().data.borrow_mut();
                        let data = &mut *data;
                        if let Some(n) = data.playing.as_mut() {
                            crate::mpris::control(&n.player, what);
                            // (shown at once; the next look has the player's own word)
                            if what == "PlayPause" {
                                if n.playing && n.position_us > 0 {
                                    n.position_us += (glib::monotonic_time() - data.playing_at).max(0);
                                }
                                n.playing = !n.playing;
                                data.playing_at = glib::monotonic_time();
                            }
                        }
                    }
                    Act::Launch(app) => crate::more::start(&app),
                    Act::Verse(what) => {
                        let page = d.imp().scene.borrow().page.clone();
                        if let Some(i) = d.imp().items.borrow().iter().find(|i| i.id == h.item) {
                            crate::ayah::press(what, &page, i, d.upcast_ref());
                        }
                    }
                    Act::Open(path) => {
                        let f = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)));
                        f.launch(None::<&gtk::Window>, None::<&gio::Cancellable>, move |r| {
                            if let Err(e) = r {
                                eprintln!("andalus-desktop: {path}: {e}");
                            }
                        });
                    }
                }
                d.ask_draw();
            }
        });
        d.add_controller(click);
        // the volume follows the pointer from the press on, also when it leaves the bar
        let drag = gtk::GestureDrag::new();
        let w = d.downgrade();
        drag.connect_drag_begin(move |_, x, y| {
            let Some(d) = w.upgrade() else { return };
            if let Some(v) = d.hit(x, y).and_then(|h| Some((h.act.volume_at(x)?, h.act))) {
                d.imp().bar.replace(Some(v.1));
                d.sound(Some(v.0), Some(false));
            }
        });
        let w = d.downgrade();
        drag.connect_drag_update(move |g, dx, _| {
            let (Some(d), Some((x, _))) = (w.upgrade(), g.start_point()) else { return };
            let v = d.imp().bar.borrow().as_ref().and_then(|b| b.volume_at(x + dx));
            if v.is_some() && v != d.imp().data.borrow().sound.as_ref().map(|o| o.volume) {
                d.sound(v, None);
            }
        });
        let w = d.downgrade();
        drag.connect_end(move |_, _| {
            if let Some(d) = w.upgrade() {
                d.imp().bar.replace(None);
            }
        });
        d.add_controller(drag);
        // the wheel: months over the calendar, louder and quieter over the volume
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let w = d.downgrade();
        wheel.connect_scroll(move |c, _, dy| {
            let Some(d) = w.upgrade() else { return glib::Propagation::Proceed };
            let i = d.imp();
            let (x, y) = i.pointer.get();
            let Some(h) = d.hit(x, y) else { return glib::Propagation::Proceed };
            // (a touchpad counts in pixels)
            let dy = if c.unit() == gdk::ScrollUnit::Surface { dy / 40.0 } else { dy };
            match h.act {
                Act::Days | Act::Month(..) => {
                    let all = if i.turned.get() * dy < 0.0 { dy } else { i.turned.get() + dy };
                    let by = all.trunc();
                    i.turned.set(all - by);
                    if by != 0.0 {
                        d.turn_month(&h.item, by.signum() as i32);
                        d.ask_draw();
                    }
                }
                Act::Volume { .. } | Act::Mute => {
                    let v = i.data.borrow().sound.as_ref().map(|o| o.volume);
                    // (louder than 100 % was set elsewhere: only quieter from there)
                    if let Some(v) = v.filter(|v| *v < 1.0 || dy > 0.0) {
                        d.sound(Some((v - dy * 0.05).clamp(0.0, 1.0)), None);
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        d.add_controller(wheel);
        // what can be pressed is lit under the pointer
        let m = gtk::EventControllerMotion::new();
        let w = d.downgrade();
        // (it comes in over one of them, so coming in counts as moving)
        let over = move |x: f64, y: f64| {
            if let Some(d) = w.upgrade() {
                d.imp().pointer.set((x, y));
                let hit = d.hit(x, y);
                let hand = hit.as_ref().is_none_or(|h| h.act != Act::Days);
                if hand != d.cursor().is_some() {
                    d.set_cursor_from_name(hand.then_some("pointer"));
                }
                d.light(hit.filter(|h| h.act.lights()).map(|h| (h.item, h.act)));
            }
        };
        let o = over.clone();
        m.connect_enter(move |_, x, y| o(x, y));
        m.connect_motion(move |_, x, y| over(x, y));
        let w = d.downgrade();
        m.connect_leave(move |_| {
            if let Some(d) = w.upgrade() {
                d.light(None);
            }
        });
        d.add_controller(m);
        d.set_cursor_from_name(Some("pointer"));
        d
    }

    fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        self.imp().hits.borrow().iter().find(|h| x >= h.rect[0] && x < h.rect[0] + h.rect[2] && y >= h.rect[1] && y < h.rect[1] + h.rect[3]).cloned()
    }

    fn light(&self, on: Option<(String, Act)>) {
        if self.imp().scene.borrow().over != on {
            self.imp().scene.borrow_mut().over = on;
            self.ask_draw();
        }
    }

    /// Turn a calendar so many months on; 0: back to today.
    fn turn_month(&self, item: &str, by: i32) {
        let mut s = self.imp().scene.borrow_mut();
        let far = s.months.get(item).map_or(0, |m| m.0);
        // (a hundred years each way are enough)
        let to = if by == 0 { 0 } else { (far + by).clamp(-1200, 1200) };
        s.months.insert(item.to_string(), (to, glib::monotonic_time()));
        // (what was under the pointer may be something else now)
        s.over = s.over.take().filter(|o| matches!(o.1, Act::Month(b, 0) if b != 0));
    }

    /// Set the volume, or turn the sound off or on; shown at once.
    fn sound(&self, volume: Option<f64>, muted: Option<bool>) {
        let i = self.imp();
        if let Some(o) = i.data.borrow_mut().sound.as_mut() {
            (o.volume, o.muted) = (volume.unwrap_or(o.volume), muted.unwrap_or(o.muted));
            crate::sound::set(volume, muted);
        }
        i.own_sound.set(glib::monotonic_time() + 2_600_000);
        self.ask_draw();
    }

    /// The panel of an app of "Top apps" (appmenu.rs), over its card.
    fn app_menu(&self, item: &str, key: &str) {
        let i = self.imp();
        let app = i.data.borrow().top.as_ref().and_then(|t| t.apps.iter().find(|a| a.key == key).cloned());
        let (w, h) = (self.width() as f64, self.height() as f64);
        let at = i.items.borrow().iter().find(|i| i.id == item).map(|i| (place(i, w, h), i.arabic()));
        let on = WINS.with(|w| w.borrow().iter().find(|(_, (_, d))| d == self).map(|(c, (w, _))| (c.clone(), w.application())));
        let (Some(a), Some((card, arabic)), Some((on, Some(gtk_app)))) = (app, at, on) else { return };
        i.scene.borrow_mut().held = Some(key.into());
        self.light(None);
        let me = self.downgrade();
        crate::appmenu::open(&gtk_app, crate::appmenu::At { on, card, round: 24.0 * unit(w, h), arabic }, a, move || {
            if let Some(d) = me.upgrade() {
                d.imp().scene.borrow_mut().held = None;
                d.ask_draw();
            }
        });
    }

    fn ask_draw(&self) {
        let i = self.imp();
        if i.asked.get() <= i.painted.get() {
            i.asked.set(glib::monotonic_time());
        }
        self.queue_draw();
    }

    /// KWin sent no frame for what was asked. It does send them to surfaces that windows cover
    /// (6.8.4: `SurfaceItemWayland::handleFramePainted` looks at no covering), so this is rarely
    /// true. A KWin script does not help: a solid and a see-through full-screen window
    /// have the same properties there, and widgets seen through one would stand still.
    fn covered(&self) -> bool {
        let i = self.imp();
        i.asked.get() > i.painted.get() && glib::monotonic_time() - i.asked.get() > 1_500_000
    }

    fn needs(&self) -> BTreeSet<feed::Need> {
        self.imp().items.borrow().iter().flat_map(|i| i.needs()).collect()
    }

    /// Clicks only on what can be clicked.
    fn take_clicks(&self) {
        let Some(s) = self.native().and_then(|n| n.surface()) else { return };
        let r = gtk::cairo::Region::create();
        for h in self.imp().hits.borrow().iter() {
            let [x, y, w, hh] = h.rect;
            let _ = r.union_rectangle(&gtk::cairo::RectangleInt::new(x as i32, y as i32, w.ceil() as i32, hh.ceil() as i32));
        }
        s.set_input_region(&r);
    }

    /// The wallpaper behind the glass, when it is another one now.
    fn see_wall(&self) {
        // (seen through a background; and its lightness says which words can be read on it)
        if !self.imp().items.borrow().iter().any(|i| !["picture", "slides"].iter().any(|k| i.kind.ends_with(k)) || i.get("card") != "none") {
            return;
        }
        let on = WINS.with(|w| w.borrow().iter().find(|(_, (_, d))| d == self).map(|(c, _)| c.clone()));
        let known = self.imp().wall.borrow().as_ref().map(|w| w.0.clone());
        let me = self.downgrade();
        glib::spawn_future_local(async move {
            let got = gio::spawn_blocking(move || {
                let path = on.and_then(|c| crate::noctalia::wallpapers(&crate::screens::list()).remove(&c)).or_else(crate::noctalia::current_wallpaper)?;
                (known.as_ref() != Some(&path)).then_some(())?;
                Some((crate::stage::blurred(std::path::Path::new(&path))?, path))
            });
            let Ok(Some((b, path))) = got.await else { return };
            crate::pace::give_back();
            let Some(me) = me.upgrade() else { return };
            me.imp().wall.replace(Some((path, Wall::new(b))));
            // (the theme's colours follow the wallpaper a moment later)
            me.imp().scene.borrow_mut().theme = None;
            me.ask_draw();
        });
    }

    /// Something new since the last time? Then draw it.
    fn look(&self) {
        let i = self.imp();
        let minute = now().to_unix() / 60;
        let new_minute = i.minute.replace(minute) != minute;
        let fresh = !self.needs().is_empty() && i.data.borrow().n != feed::count();
        if fresh {
            let mut data = feed::data();
            if glib::monotonic_time() < i.own_sound.get() {
                data.sound = i.data.borrow_mut().sound.take();
            }
            i.data.replace(data);
        }
        if i.looks.replace(i.looks.get().wrapping_add(1)).is_multiple_of(3) {
            self.see_wall();
        }
        if new_minute {
            // the theme follows the wallpaper
            i.scene.borrow_mut().theme = None;
        }
        if fresh || new_minute {
            self.ask_draw();
        }
    }
}

thread_local! {
    static WINS: RefCell<BTreeMap<String, (gtk::Window, Desk)>> = const { RefCell::new(BTreeMap::new()) };
    /// the arranging screen is open: it says itself what is read
    static HELD: Cell<bool> = const { Cell::new(false) };
    static TICKING: Cell<bool> = const { Cell::new(false) };
}

fn desks() -> Vec<Desk> {
    WINS.with(|w| w.borrow().values().map(|(_, d)| d.clone()).collect())
}

/// See what is on screen, read only for that, draw what is new; again in 2 s, or as the minute turns.
fn tick() {
    let all = desks();
    if HELD.with(|h| h.get()) {
        glib::timeout_add_local_once(Duration::from_secs(2), tick);
        return;
    }
    let seen: Vec<&Desk> = all.iter().filter(|d| !d.covered()).collect();
    if std::env::var_os("ANDALUS_DEBUG").is_some() {
        for d in &all {
            let i = d.imp();
            eprintln!("andalus-desktop: widgets covered {} (asked {} painted {} now {})", d.covered(), i.asked.get() / 1000, i.painted.get() / 1000, glib::monotonic_time() / 1000);
        }
    }
    feed::want(seen.iter().flat_map(|d| d.needs()).collect());
    for d in &seen {
        d.look();
    }
    if all.is_empty() {
        TICKING.with(|t| t.set(false));
        return;
    }
    let into = glib::DateTime::now_local().map(|d| d.second() as u64 * 1000 + d.microsecond() as u64 / 1000).unwrap_or(0);
    let ms = (60_000 - into.min(59_999) + 20).min(2000);
    glib::timeout_add_local_once(Duration::from_millis(ms), tick);
}

/// While the arranging screen lies over the desktop, nothing is drawn or asked for here.
pub fn hold(on: bool) {
    HELD.with(|h| h.set(on));
    if !on && desks().is_empty() {
        feed::want(BTreeSet::new());
    }
}

fn show(app: &gtk::Application, on: &str, page: String, items: Vec<Item>) {
    if let Some(d) = WINS.with(|w| w.borrow().get(on).map(|(_, d)| d.clone())) {
        let other = std::mem::replace(&mut d.imp().scene.borrow_mut().page, page.clone()) != page;
        if *d.imp().items.borrow() != items || other {
            d.imp().items.replace(items);
            d.ask_draw();
        }
        return;
    }
    let Some(mon) = crate::screens::monitor(on) else { return };
    crate::visual::css_once();
    let desk = Desk::new(items);
    desk.imp().scene.borrow_mut().page = page;
    let win = gtk::Window::new();
    win.set_application(Some(app));
    win.add_css_class("andalus-visual");
    win.init_layer_shell();
    win.set_monitor(Some(&mon));
    win.set_layer(Layer::Bottom);
    win.set_namespace(Some("andalus-widgets"));
    for e in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        win.set_anchor(e, true);
    }
    win.set_exclusive_zone(-1);
    win.set_keyboard_mode(KeyboardMode::None);
    win.set_child(Some(&desk));
    win.connect_realize(|w| {
        if let Some(s) = w.surface() {
            s.set_input_region(&gtk::cairo::Region::create());
        }
    });
    let here = on.to_string();
    win.connect_destroy(move |x| {
        WINS.with(|w| {
            let mut w = w.borrow_mut();
            if w.get(&here).is_some_and(|(y, _)| y == x) {
                w.remove(&here);
            }
        })
    });
    win.present();
    WINS.with(|w| w.borrow_mut().insert(on.to_string(), (win, desk)));
}

/// Widgets as the desktop has them now, for a picture of a screen (editmode.rs): with the readings
/// and the wallpaper of the surface that is there, if one is.
pub fn sight(snap: &gtk::Snapshot, on: &str, page: &str, items: &[Item], (w, h): (f64, f64)) {
    crate::visual::css_once();
    let there = WINS.with(|x| x.borrow().get(on).map(|(_, d)| d.clone()));
    let d = there.clone().unwrap_or_else(|| Desk::new(vec![]));
    let mut scene = d.imp().scene.borrow().again();
    scene.page = page.to_string();
    let (data, now, wall) = (d.imp().data.borrow(), now(), d.imp().wall.borrow());
    let f = Frame { widget: d.upcast_ref(), data: &data, now: &now, unit: unit(w, h), screen: [0.0, 0.0, w, h], wall: wall.as_ref().map(|w| &w.1), real: false };
    for i in items {
        crate::arrange::draw_item(&mut scene, snap, &f, i, place(i, w, h));
    }
}

/// The widgets of ours in a layout on a screen.
pub fn ours(l: &layouts::Layout, connector: &str) -> Vec<Item> {
    page::items(Some(&toml::Value::Array(page::on_screen(l, connector)))).into_iter().filter(|i| i.ours() && !i.live()).collect()
}

/// Show on each screen (its connector) its layout's (its id) widgets of ours, and nothing on the
/// others.
pub fn sync(app: &gtk::Application, want: Vec<(String, String, Vec<Item>)>) {
    let there: Vec<String> = WINS.with(|w| w.borrow().keys().cloned().collect());
    for c in there.into_iter().filter(|c| !want.iter().any(|(w, _, i)| w == c && !i.is_empty())) {
        if let Some((w, _)) = WINS.with(|w| w.borrow_mut().remove(&c)) {
            w.destroy();
        }
    }
    let any = want.iter().any(|w| !w.2.is_empty());
    for (on, page, items) in want.into_iter().filter(|w| !w.2.is_empty()) {
        show(app, &on, page, items);
    }
    if any {
        feed::start();
        if !TICKING.with(|t| t.replace(true)) {
            tick();
        }
    } else {
        feed::want(BTreeSet::new());
    }
}

/// `render-widgets <what> <w> <h> <out.png> [wallpaper]`: a layout's widgets of ours, or `all` of
/// them side by side (`all:white`, `all:#7FD0E0`: on that background), with fixed readings (for pictures and for checking their look; run it in a
/// headless compositor).
pub fn render(what: &str, w: i32, h: i32, out: PathBuf, wall: Option<PathBuf>) -> Result<(), String> {
    std::env::set_var("ANDALUS_VISUAL_DEMO", "1");
    let items = if let Some(card) = what.strip_prefix("all") { sheet(card.trim_start_matches(':')) } else { layouts::load()?.find(what).map(|l| ours(l, "")).ok_or(format!("no layout '{what}'"))? };
    let app = gtk::Application::builder().application_id("org.andalus.Desktop.RenderWidgets").flags(gio::ApplicationFlags::NON_UNIQUE).build();
    let result = std::rc::Rc::new(RefCell::new(Err("not rendered".to_string())));
    let (r2, what) = (result.clone(), what.to_string());
    app.connect_activate(move |app| {
        crate::visual::css_once();
        let desk = Desk::new(items.clone());
        desk.imp().scene.borrow_mut().page = what.clone();
        desk.imp().data.replace(feed::demo());
        desk.imp().wall.replace(wall.as_ref().and_then(|p| crate::stage::blurred(p)).map(|b| (String::new(), Wall::new(b))));
        let win = gtk::Window::new();
        win.set_application(Some(app));
        win.add_css_class("andalus-visual");
        win.set_decorated(false);
        win.set_default_size(w, h);
        let o = gtk::Overlay::new();
        if let Some(t) = wall.as_ref().and_then(|p| gdk::Texture::from_filename(p).ok()) {
            let p = gtk::Picture::for_paintable(&t);
            p.set_content_fit(gtk::ContentFit::Cover);
            p.set_can_shrink(true);
            o.set_child(Some(&p));
        }
        o.add_overlay(&desk);
        win.set_child(Some(&o));
        win.present();
        let (app, out, r3) = (app.clone(), out.clone(), r2.clone());
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            *r3.borrow_mut() = app::capture(o.upcast_ref(), &out);
            app.quit();
        });
    });
    app.run_with_args(&[std::env::args().next().unwrap_or_default()]);
    let r = result.borrow().clone();
    r
}

/// Every widget once, in rows that fill the design's screen.
fn sheet(card: &str) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    let (mut x, mut y, mut row) = (40.0, 40.0, 0.0f64);
    for d in crate::widgets::DEFS {
        let k = if d.id == "top" { 0.72 } else if d.size.0 > 1000.0 { 0.42 } else { 0.56 };
        let (w, h) = (d.size.0 * k, d.size.1 * k);
        if x + w > 2520.0 {
            (x, y, row) = (40.0, y + row + 30.0, 0.0);
        }
        let mut i = d.item(d.id.into(), x + w / 2.0, y + h / 2.0);
        (i.w, i.h) = (w, h);
        if !card.is_empty() {
            i.settings.insert("card".into(), card.into());
        }
        out.push(i);
        x += w + 30.0;
        row = row.max(h);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_follow_the_screen() {
        let i = Item { id: "a".into(), kind: "andalus:clock".into(), cx: 1280.0, cy: 720.0, w: 400.0, h: 200.0, settings: toml::Table::new() };
        assert_eq!(place(&i, 2560.0, 1440.0), [1080.0, 620.0, 400.0, 200.0]);
        assert_eq!(place(&i, 1280.0, 720.0), [540.0, 310.0, 200.0, 100.0]);
        // upright: in the band across the middle, as the other widgets
        let [x, y, w, _] = place(&i, 1440.0, 2560.0);
        assert_eq!((x + w / 2.0, (y * 100.0).round() / 100.0), (720.0, 1280.0 - 56.25));
    }
}
