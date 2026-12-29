//! "Where does it go?": a drawn picture of the place in Steam where the line is pasted, with the
//! three steps numbered in it, and the two fields Heroic and Lutris have for the same.
//!
//! Drawn by us in our own colours, without Steam's logo; the words in it are the ones Steam's window
//! has (read in the client, 2026-12), so they stay English and left to right in Arabic too.
use super::launch;
use crate::i18n::tr;
use crate::preview::rounded;
use crate::studio::Studio;
use crate::theme;
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::{cairo, gdk, glib, graphene, pango};
use std::cell::RefCell;
use std::f64::consts::TAU;
use std::rc::Rc;

/// The size it is drawn for; it is fitted to what it gets.
const W: f64 = 740.0;
const H: f64 = 316.0;

/// Draws in layers: in each the words lie above the shapes ([`Pen::next`] begins another).
struct Pen<'a> {
    snap: &'a gtk::Snapshot,
    cr: cairo::Context,
    pc: pango::Context,
    words: RefCell<Vec<(pango::Layout, f64, f64, gdk::RGBA)>>,
}

/// Left, top, width, height, and how round its corners are.
type Plate = [f64; 5];

/// What a word looks like.
#[derive(Clone, Copy)]
struct Say {
    size: f64,
    bold: bool,
    mono: bool,
    /// it is cut off here
    most: f64,
}

const PLAIN: Say = Say { size: 12.5, bold: false, mono: false, most: 0.0 };

fn sheet(snap: &gtk::Snapshot) -> cairo::Context {
    snap.append_cairo(&graphene::Rect::new(0.0, 0.0, W as f32, H as f32))
}

fn shade(c: &str, a: f64) -> gdk::RGBA {
    let c = theme::rgba(c);
    c.with_alpha(c.alpha() * a as f32)
}

impl Pen<'_> {
    fn write(&self) {
        for (l, x, y, c) in self.words.take() {
            self.snap.save();
            self.snap.translate(&graphene::Point::new(x as f32, y as f32));
            self.snap.append_layout(&l, &c);
            self.snap.restore();
        }
    }

    fn next(self) -> Self {
        self.write();
        Pen { cr: sheet(self.snap), ..self }
    }

    fn ink(&self, c: &str, a: f64) {
        let c = shade(c, a);
        self.cr.set_source_rgba(c.red().into(), c.green().into(), c.blue().into(), c.alpha().into());
    }

    fn plate(&self, [x, y, w, h, r]: Plate, c: &str, a: f64) {
        rounded(&self.cr, x, y, w, h, r);
        self.ink(c, a);
        let _ = self.cr.fill();
    }

    fn edge(&self, [x, y, w, h, r]: Plate, c: &str, a: f64, wide: f64) {
        rounded(&self.cr, x, y, w, h, r);
        self.ink(c, a);
        self.cr.set_line_width(wide);
        let _ = self.cr.stroke();
    }

    /// Something that lies above the rest: its shadow, itself, its edge.
    fn window(&self, x: f64, y: f64, w: f64, h: f64, r: f64, c: &str) {
        for i in (1..=7).rev() {
            let d = f64::from(i) * 1.6;
            self.plate([x - d, y - d + 5.0, w + 2.0 * d, h + 2.0 * d, r + d], "#1a0e06", 0.035);
        }
        self.plate([x, y, w, h, r], c, 1.0);
        self.edge([x + 0.5, y + 0.5, w - 1.0, h - 1.0, r], theme::now().ink, 0.22, 1.0);
    }

    fn layout(&self, t: &str, s: Say) -> pango::Layout {
        let l = pango::Layout::new(&self.pc);
        let mut d = pango::FontDescription::new();
        d.set_family(if s.mono { "IBM Plex Mono, monospace" } else { "IBM Plex Sans, sans-serif" });
        d.set_absolute_size(s.size * f64::from(pango::SCALE));
        d.set_weight(if s.bold { pango::Weight::Semibold } else { pango::Weight::Normal });
        l.set_font_description(Some(&d));
        l.set_single_paragraph_mode(true);
        if s.most > 0.0 {
            l.set_width((s.most * f64::from(pango::SCALE)) as i32);
            l.set_ellipsize(pango::EllipsizeMode::End);
        }
        l.set_text(t);
        l
    }

    /// Words beginning at x, their middle at y; how wide they are.
    fn say(&self, x: f64, y: f64, t: &str, s: Say, c: &str, a: f64) -> f64 {
        let l = self.layout(t, s);
        let (w, h) = l.pixel_size();
        self.words.borrow_mut().push((l, x, y - f64::from(h) / 2.0, shade(c, a)));
        f64::from(w)
    }

    /// The number of a step.
    fn step(&self, x: f64, y: f64, n: &str) {
        let c = theme::now();
        self.cr.arc(x, y, 13.5, 0.0, TAU);
        self.ink(c.pop, 1.0);
        let _ = self.cr.fill();
        self.cr.arc(x, y, 11.5, 0.0, TAU);
        self.ink(c.act, 1.0);
        let _ = self.cr.fill();
        let l = self.layout(n, Say { size: 13.0, bold: true, ..PLAIN });
        let (w, h) = l.pixel_size();
        self.words.borrow_mut().push((l, x - f64::from(w) / 2.0, y - f64::from(h) / 2.0, shade(c.act_ink, 1.0)));
    }

    fn pointer(&self, x: f64, y: f64) {
        let c = theme::now();
        for (i, (dx, dy)) in [(0.0, 0.0), (0.0, 17.0), (4.1, 13.3), (7.0, 19.8), (10.0, 18.5), (7.1, 12.2), (12.5, 12.2)].iter().enumerate() {
            if i == 0 { self.cr.move_to(x, y) } else { self.cr.line_to(x + dx, y + dy) }
        }
        self.cr.close_path();
        self.cr.set_line_join(cairo::LineJoin::Round);
        self.ink(c.pop, 1.0);
        self.cr.set_line_width(3.4);
        let _ = self.cr.stroke_preserve();
        self.ink(c.ink, 1.0);
        let _ = self.cr.fill();
    }
}

fn paint(snap: &gtk::Snapshot, pc: pango::Context, line: &str) {
    let c = theme::now();
    let p = Pen { snap, cr: sheet(snap), pc, words: RefCell::default() };
    // ---- the library, behind: a list with the game in it
    p.window(14.0, 18.0, 300.0, 268.0, 9.0, c.card);
    for (i, w) in [96.0, 0.0, 122.0, 78.0, 108.0, 88.0, 116.0].iter().enumerate() {
        let y = 48.0 + i as f64 * 33.0;
        if i == 1 {
            p.plate([22.0, y - 15.0, 260.0, 30.0, 5.0], c.act, 0.2);
        }
        p.plate([32.0, y - 9.0, 18.0, 18.0, 4.0], c.ink, if i == 1 { 0.55 } else { 0.2 });
        if i == 1 {
            p.say(60.0, y, "Your game", Say { bold: true, size: 13.0, ..PLAIN }, c.ink, 1.0);
        } else {
            p.plate([60.0, y - 3.5, *w, 7.0, 3.5], c.ink, 0.16);
        }
    }
    // ---- its menu
    let p = p.next();
    let (mx, my) = (92.0, 98.0);
    p.window(mx, my, 138.0, 136.0, 7.0, c.pop);
    for (i, t) in ["Play", "Add to", "Manage", "Properties..."].iter().enumerate() {
        let y = my + 20.0 + i as f64 * 32.0;
        let last = i == 3;
        if last {
            p.plate([mx + 5.0, y - 14.0, 128.0, 28.0, 5.0], c.act, 1.0);
        }
        p.say(mx + 15.0, y, t, Say { bold: last, ..PLAIN }, if last { c.act_ink } else { c.ink }, if last { 1.0 } else { 0.6 });
    }
    // ---- the window that opens
    let p = p.next();
    let (x, y, w, h) = (276.0, 10.0, 450.0, 288.0);
    p.window(x, y, w, h, 10.0, c.pop);
    // its side: the title and the sections
    rounded(&p.cr, x + 1.0, y + 1.0, 142.0, h - 2.0, 9.0);
    p.ink(c.ink, 0.07);
    let _ = p.cr.fill();
    p.say(x + 16.0, y + 26.0, "Your game", Say { size: 13.5, bold: true, ..PLAIN }, c.ink, 1.0);
    for (i, t) in ["General", "Compatibility", "Updates", "Installed Files"].iter().enumerate() {
        let ty = y + 62.0 + i as f64 * 31.0;
        if i == 0 {
            p.plate([x + 8.0, ty - 14.0, 128.0, 28.0, 5.0], c.act, 1.0);
        }
        p.say(x + 18.0, ty, t, Say { bold: i == 0, ..PLAIN }, if i == 0 { c.act_ink } else { c.ink }, if i == 0 { 1.0 } else { 0.62 });
    }
    // its page
    let (px, pw) = (x + 168.0, w - 168.0 - 20.0);
    p.say(px, y + 28.0, "General", Say { size: 17.0, bold: true, ..PLAIN }, c.ink, 1.0);
    for (i, len) in [150.0, 118.0].iter().enumerate() {
        let ry = y + 66.0 + i as f64 * 28.0;
        p.plate([px, ry - 3.5, *len, 7.0, 3.5], c.ink, 0.16);
        p.plate([px + pw - 30.0, ry - 8.0, 30.0, 16.0, 8.0], c.ink, 0.16);
    }
    p.cr.rectangle(px, y + 118.0, pw, 1.0);
    p.ink(c.ink, 0.16);
    let _ = p.cr.fill();
    p.say(px, y + 144.0, "Launch Options", Say { size: 14.0, bold: true, ..PLAIN }, c.ink, 1.0);
    for (i, t) in ["Advanced users may choose to enter", "modifications to their launch options."].iter().enumerate() {
        p.say(px, y + 167.0 + i as f64 * 16.0, t, Say { size: 11.5, ..PLAIN }, c.ink, 0.66);
    }
    // the field, lit
    let (fy, fh) = (y + 204.0, 38.0);
    for i in (1..=6).rev() {
        let d = f64::from(i) * 1.5;
        p.plate([px - d, fy - d, pw + 2.0 * d, fh + 2.0 * d, 6.0 + d], c.act, 0.055);
    }
    p.plate([px, fy, pw, fh, 6.0], c.well, 1.0);
    p.edge([px, fy, pw, fh, 6.0], c.act, 1.0, 2.0);
    let said = p.say(px + 12.0, fy + fh / 2.0, line, Say { size: 12.0, mono: true, most: pw - 30.0, ..PLAIN }, c.ink, 1.0);
    p.cr.rectangle(px + 14.0 + said, fy + 10.0, 1.6, fh - 20.0);
    p.ink(c.act, 1.0);
    let _ = p.cr.fill();
    // ---- the way through it
    let p = p.next();
    p.pointer(mx + 104.0, my + 118.0);
    p.step(mx - 7.0, my + 116.0, "1");
    p.step(x - 1.0, y + 62.0, "2");
    p.step(px - 9.0, fy + fh / 2.0, "3");
    p.write();
}

mod imp {
    use super::*;
    use gtk::subclass::prelude::*;

    #[derive(Default)]
    pub struct Picture {
        pub line: RefCell<String>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Picture {
        const NAME: &'static str = "AndalusPropertiesPicture";
        type Type = super::Picture;
        type ParentType = gtk::Widget;
        fn class_init(c: &mut Self::Class) {
            c.set_accessible_role(gtk::AccessibleRole::Img);
        }
    }

    impl ObjectImpl for Picture {}

    impl WidgetImpl for Picture {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }
        fn measure(&self, o: gtk::Orientation, other: i32) -> (i32, i32, i32, i32) {
            let least = W * 0.5;
            match o {
                gtk::Orientation::Horizontal => (least as i32, W as i32, -1, -1),
                _ => {
                    let h = ((if other > 0 { f64::from(other) } else { least }) * H / W).ceil() as i32;
                    (h, h, -1, -1)
                }
            }
        }
        fn snapshot(&self, snap: &gtk::Snapshot) {
            let o = self.obj();
            let (w, h) = (f64::from(o.width()), f64::from(o.height()));
            let k = (w / W).min(h / H);
            snap.translate(&graphene::Point::new(((w - W * k) / 2.0) as f32, ((h - H * k) / 2.0) as f32));
            snap.scale(k as f32, k as f32);
            let pc = o.create_pango_context();
            pc.set_base_dir(pango::Direction::Ltr);
            paint(snap, pc, &self.line.borrow());
        }
    }
}

glib::wrapper! {
    pub struct Picture(ObjectSubclass<imp::Picture>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// The picture with this line in the field.
pub fn picture(line: &str) -> gtk::Widget {
    use gtk::subclass::prelude::ObjectSubclassIsExt;
    let p: Picture = glib::Object::new();
    p.imp().line.replace(line.to_string());
    p.set_hexpand(true);
    p.update_property(&[gtk::accessible::Property::Label(tr("g7.p_pic"))]);
    p.upcast()
}

fn steps(keys: [&'static str; 3]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(0.45));
    b.add_css_class("prop-steps");
    for (n, k) in keys.into_iter().enumerate() {
        let s = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let num = gtk::Label::new(Some(&(n + 1).to_string()));
        num.add_css_class("nth");
        num.set_valign(gtk::Align::Center);
        s.append(&num);
        s.append(&label(tr(k), &["line-step"]));
        b.append(&s);
    }
    b
}

/// A line that is cut goes on without a hyphen: whoever types it over would type that too.
pub fn whole() -> pango::AttrList {
    let a = pango::AttrList::new();
    a.insert(pango::AttrInt::new_insert_hyphens(false));
    a
}

/// One of the two fields of the other launchers: its name, what goes in, Copy.
fn field(st: &Rc<Studio>, name: &'static str, parts: &[String], between: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.append(&label(tr(name), &["opt-name"]));
    if parts.is_empty() {
        b.append(&label(tr("g7.none"), &["opt-what"]));
        return b;
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("line-box");
    row.set_direction(gtk::TextDirection::Ltr);
    let text = parts.join(between);
    let t = label(&text, &["lo-cmd"]);
    t.set_direction(gtk::TextDirection::Ltr);
    t.set_xalign(0.0);
    t.set_wrap_mode(pango::WrapMode::WordChar);
    t.set_attributes(Some(&whole()));
    t.set_selectable(true);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    row.append(&t);
    let copy = gtk::Button::with_label(tr("lo.copy"));
    copy.add_css_class("ledge");
    copy.set_valign(gtk::Align::Center);
    copy.update_property(&[gtk::accessible::Property::Description(tr(name))]);
    let w = Rc::downgrade(st);
    copy.connect_clicked(move |c| {
        c.clipboard().set_text(&text);
        if let Some(st) = w.upgrade() {
            st.toast(tr("g7.copied"));
        }
    });
    row.append(&copy);
    b.append(&row);
    b
}

/// Where the line goes: in Steam, in Heroic, in Lutris.
pub fn open(st: &Rc<Studio>, o: &launch::Opts, first: &str) {
    let d = adw::Dialog::builder().title(tr("g7.where")).content_width(theme::rem(46.0)).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&widgets::header(&d));
    let b = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(0.8));
    b.add_css_class("prop-box");
    let pick = adw::ToggleGroup::new();
    pick.add_css_class("prop-pick");
    pick.set_halign(gtk::Align::Center);
    let pages = gtk::Stack::builder().transition_type(gtk::StackTransitionType::None).vhomogeneous(false).build();
    let steam = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(0.9));
    steam.append(&picture(&if launch::is_empty(o) { String::new() } else { launch::compose(o) }));
    steam.append(&steps(["g7.p1", "g7.p2", "g7.p3"]));
    steam.append(&label(&format!("{} {}", tr("g7.p_old"), tr("g7.p_undo")), &["basket-sub"]));
    let (vars, wrap) = launch::halves(o);
    // (Heroic and Lutris ask for the name and the value of a variable; one stands on each line)
    let other = |keys: [&'static str; 3]| {
        let p = gtk::Box::new(gtk::Orientation::Vertical, theme::rem(1.0));
        p.append(&steps(keys));
        p.append(&field(st, "g7.vars", &vars, "\n"));
        p.append(&field(st, "g7.wrap", &wrap, " "));
        p
    };
    for (name, title, page) in [("steam", "Steam", steam), ("heroic", "Heroic", other(["g7.h1", "g7.h2", "g7.h3"])), ("lutris", "Lutris", other(["g7.u1", "g7.u2", "g7.u3"]))] {
        pick.add(adw::Toggle::builder().name(name).label(title).build());
        pages.add_named(&page, Some(name));
    }
    let w = pages.downgrade();
    pick.connect_active_name_notify(move |p| {
        if let (Some(s), Some(n)) = (w.upgrade(), p.active_name()) {
            s.set_visible_child_name(&n);
        }
    });
    pick.set_active_name(Some(first));
    b.append(&pick);
    b.append(&pages);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&b).build();
    tv.set_content(Some(&sc));
    d.set_child(Some(&tv));
    widgets::ways_out(&d);
    d.present(Some(&st.host));
}
