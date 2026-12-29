//! The row everything stands in: a sign in a small carved tile, a name with a sentence, a word on how
//! it is, and one control at the end. The control goes under the words when they would get too little
//! room. A row can hold more under itself, always (a slider) or opened by a press.
use super::{tone, Level, Sign};
use crate::glyph::Glyph;
use crate::theme::{self, rem};
use crate::widgets::{self, label};
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

/// The words get at least so much beside a control, in rem.
const WORDS: f64 = 13.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Row {
        pub face: RefCell<Option<gtk::Button>>,
        pub sign: RefCell<Option<gtk::Widget>>,
        pub words: gtk::Box,
        /// what the row shows as a picture, in words
        pub shown: RefCell<String>,
        pub name: gtk::Label,
        /// after the name: a technical one, and the way to know more
        pub after: gtk::Box,
        pub what: gtk::Label,
        /// before the control: a word on how it is, a small level
        pub mid: gtk::Box,
        pub state: gtk::Stack,
        pub chev: RefCell<Option<Glyph>>,
        pub end: gtk::Stack,
        /// what a screen reader has to be told the name of
        pub named: RefCell<Option<gtk::Widget>>,
        pub under: RefCell<Option<gtk::Widget>>,
        pub fold: RefCell<Option<gtk::Revealer>>,
        pub press: RefCell<Option<Rc<dyn Fn()>>>,
        /// the sentence while a reason stands in its place
        pub said: RefCell<Option<String>>,
        pub info: OnceCell<gtk::Button>,
        /// the control takes all the room (a row without words)
        pub wide: Cell<bool>,
        /// (width, the control is under the words): how it lies in another row's place
        pub lies: Cell<Option<(i32, bool)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Row {
        const NAME: &'static str = "AndalusKitRow";
        type Type = super::Row;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("krow");
        }
    }

    impl ObjectImpl for Row {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    /// Where everything is in a row of some width.
    struct Lay {
        /// the start of the words
        x: i32,
        words: i32,
        mid: i32,
        chev: i32,
        end: i32,
        /// the control is under the words
        below: bool,
        /// and the word on how it is beside it: they are read together
        with: bool,
        head: i32,
        gap: i32,
    }

    fn wide(w: &impl IsA<gtk::Widget>) -> i32 {
        if w.is_visible() { w.measure(gtk::Orientation::Horizontal, -1).1 } else { 0 }
    }

    fn high(w: &impl IsA<gtk::Widget>, for_w: i32) -> i32 {
        if w.is_visible() { w.measure(gtk::Orientation::Vertical, for_w).1 } else { 0 }
    }

    impl Row {
        fn lay(&self, w: i32) -> Lay {
            let gap = rem(0.9);
            let after = |v: i32| if v > 0 { v + gap } else { 0 };
            let sign = self.sign.borrow().as_ref().map_or(0, wide);
            let x = after(sign);
            let (mid, chev) = (wide(&self.mid), self.chev.borrow().as_ref().map_or(0, wide));
            let mut end = wide(&self.end);
            let no_words = !self.words.is_visible();
            if self.wide.get() || no_words {
                end = (w - x - after(mid) - after(chev)).max(0);
            }
            let mut words = w - x - after(mid) - after(chev) - after(end);
            let mut below = end > 0 && !no_words && words < rem(WORDS);
            // (in another row's place: as that one lay, unless the words would have no room at all)
            if let Some((_, was)) = self.lies.get().filter(|x| x.0 == w && end > 0 && words > rem(WORDS * 0.6)) {
                below = was;
            }
            let with = below && mid > 0 && end + gap + mid <= w - x;
            if below {
                words = w - x - if with { 0 } else { after(mid) } - after(chev);
                end = end.min(w - x);
            }
            let words = words.max(1);
            let mut head = [self.sign.borrow().as_ref().map_or(0, |s| high(s, -1)), if no_words { 0 } else { high(&self.words, words) }, if with { 0 } else { high(&self.mid, -1) }].into_iter().max().unwrap_or(0);
            if !below {
                head = head.max(high(&self.end, end.max(1)));
            }
            Lay { x, words, mid, chev, end, below, with, head, gap }
        }

        fn rest(&self, l: &Lay, w: i32) -> (i32, i32, i32) {
            let end = if l.below { high(&self.end, l.end).max(if l.with { high(&self.mid, -1) } else { 0 }) + rem(0.55) } else { 0 };
            let under = self.under.borrow().as_ref().map_or(0, |u| high(u, w - l.x));
            let fold = self.fold.borrow().as_ref().map_or(0, |f| high(f, w - l.x));
            (end, under, fold)
        }

        /// Is the control under the words now?
        pub fn below(&self) -> bool {
            self.lay(self.obj().width()).below
        }

        /// How far down the row's own part goes (what it opened is not of it).
        pub fn own(&self) -> f64 {
            let o = self.obj();
            f64::from(o.height() - self.fold.borrow().as_ref().map_or(0, |f| if f.is_visible() { f.height() } else { 0 }))
        }
    }

    impl WidgetImpl for Row {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        /// The row first, then its control, then what it opened.
        fn focus(&self, d: gtk::DirectionType) -> bool {
            crate::line::through(self.obj().upcast_ref(), d).unwrap_or_else(|| self.parent_focus(d))
        }

        fn measure(&self, o: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                let x = self.sign.borrow().as_ref().map_or(0, |s| wide(s) + rem(0.9));
                let own = |w: &gtk::Widget| if w.is_visible() { w.measure(o, -1).0 } else { 0 };
                let min = x + own(self.end.upcast_ref()).max(wide(&self.mid) + rem(8.0));
                let more = [self.under.borrow().as_ref().map_or(0, |u| own(u) + x), self.fold.borrow().as_ref().map_or(0, |f| own(f.upcast_ref()) + x)].into_iter().max().unwrap_or(0);
                let min = min.max(more);
                let nat = x + wide(&self.words) + wide(&self.mid) + wide(&self.end) + rem(1.8);
                return (min, nat.max(min), -1, -1);
            }
            let w = if for_size < 0 { self.measure(gtk::Orientation::Horizontal, -1).1 } else { for_size };
            let l = self.lay(w);
            let (e, u, f) = self.rest(&l, w);
            let h = l.head + e + u + f;
            (h, h, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let l = self.lay(w);
            let (e, u, f) = self.rest(&l, w);
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            let put = |c: &gtk::Widget, x: i32, y: i32, cw: i32, ch: i32| {
                if c.is_visible() {
                    let _ = (c.measure(gtk::Orientation::Horizontal, -1), c.measure(gtk::Orientation::Vertical, cw));
                    c.size_allocate(&gtk::Allocation::new(if rtl { w - x - cw } else { x }, y, cw, ch), -1);
                }
            };
            // (a row is often higher than what is in it)
            let spare = (h - l.head - e - u - f).max(0) / 2;
            let mid = |ch: i32| spare + (l.head - ch) / 2;
            if let Some(b) = self.face.borrow().as_ref() {
                // (as far as the row's edge, whose padding is not in here)
                let at = self.obj().compute_bounds(&*self.obj()).map_or((0, 0), |b| (b.x() as i32, b.y() as i32));
                let to = if l.end > 0 && !l.below { w - l.end - l.gap / 2 } else { w - at.0 };
                put(b.upcast_ref(), at.0, at.1, to - at.0, h - f - at.1 * 2);
            }
            if let Some(s) = self.sign.borrow().as_ref() {
                let (sw, sh) = (wide(s), high(s, -1));
                // (beside a long text the sign stays at its first lines)
                put(s, 0, if l.head > sh * 2 { spare } else { mid(sh) }, sw, sh);
            }
            let wh = high(&self.words, l.words);
            put(self.words.upcast_ref(), l.x, mid(wh), l.words, wh);
            let mut x = w;
            // (what has nothing in it gets no place, and is not drawn)
            self.end.set_child_visible(l.end > 0);
            self.mid.set_child_visible(l.mid > 0);
            if l.end > 0 {
                let eh = high(&self.end, l.end);
                if l.below {
                    let line = e - rem(0.55);
                    put(self.end.upcast_ref(), l.x, spare + l.head + e - (line + eh) / 2, l.end, eh);
                } else {
                    x -= l.end;
                    put(self.end.upcast_ref(), x, mid(eh), l.end, eh);
                    x -= l.gap;
                }
            }
            if let Some(c) = self.chev.borrow().as_ref() {
                x -= l.chev;
                let ch = high(c, -1);
                put(c.upcast_ref(), x, mid(ch), l.chev, ch);
                x -= l.gap;
            }
            if l.mid > 0 {
                let mh = high(&self.mid, -1);
                if l.with {
                    put(self.mid.upcast_ref(), l.x + l.end + l.gap, spare + l.head + e - (e - rem(0.55) + mh) / 2, l.mid, mh);
                } else {
                    put(self.mid.upcast_ref(), x - l.mid, mid(mh), l.mid, mh);
                }
            }
            if let Some(c) = self.under.borrow().as_ref() {
                put(c, l.x, spare + l.head + e, w - l.x, u);
            }
            if let Some(c) = self.fold.borrow().as_ref() {
                put(c.upcast_ref(), l.x, h - f, w - l.x, f);
            }
        }

        fn snapshot(&self, sn: &gtk::Snapshot) {
            // a hairline to the row above, from where the words begin
            let o = self.obj();
            let above = std::iter::successors(o.prev_sibling(), |c| c.prev_sibling()).find(|c| c.is_visible());
            let plain = |w: &gtk::Widget| w.css_name() == "krow" && !w.has_css_class("waits");
            if above.is_some_and(|a| plain(&a)) && plain(o.upcast_ref()) {
                if let Some(b) = o.compute_bounds(&*o) {
                    let x = self.sign.borrow().as_ref().map_or(0, |s| wide(s) + rem(0.9)) as f32;
                    let w = o.width() as f32;
                    let from = if o.direction() == gtk::TextDirection::Rtl { 0.0 } else { x };
                    sn.append_color(&theme::rgba(theme::now().dim2), &gtk::graphene::Rect::new(from, b.y(), w - x, 1.0));
                }
            }
            self.parent_snapshot(sn);
        }
    }
}

glib::wrapper! {
    pub struct Row(ObjectSubclass<imp::Row>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Row {
    pub fn new(sign: Sign, name: &str, what: &str) -> Row {
        let o: Row = glib::Object::new();
        let i = o.imp();
        i.words.set_orientation(gtk::Orientation::Vertical);
        i.words.add_css_class("k-words");
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        for (l, c) in [(&i.name, "k-name"), (&i.what, "k-what")] {
            l.set_wrap(true);
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            l.set_xalign(0.0);
            l.add_css_class(c);
        }
        line.append(&i.name);
        line.append(&i.after);
        i.words.append(&line);
        i.words.append(&i.what);
        i.mid.append(&i.state);
        i.mid.add_css_class("k-mid");
        i.state.set_hhomogeneous(true);
        i.state.set_visible(false);
        i.mid.set_visible(false);
        i.end.set_hhomogeneous(false);
        i.end.set_vhomogeneous(false);
        i.end.set_visible(false);
        if let Some(s) = tile(sign) {
            s.set_parent(&o);
            i.sign.replace(Some(s));
        }
        for w in [i.words.upcast_ref::<gtk::Widget>(), i.mid.upcast_ref(), i.end.upcast_ref()] {
            w.set_parent(&o);
        }
        o.set_name(name);
        o.set_what(what);
        let g = gtk::GestureClick::new();
        let w = o.downgrade();
        g.connect_released(move |g, _, x, y| {
            let Some(o) = w.upgrade() else { return };
            let i = o.imp();
            let Some(f) = i.press.borrow().clone() else { return };
            let own = y <= i.own() && o.contains(x, y);
            let on = o.pick(x, y, gtk::PickFlags::DEFAULT);
            let inside = |w: Option<&gtk::Widget>| on.as_ref().zip(w).is_some_and(|(on, w)| on == w || on.is_ancestor(w));
            if own && i.end.is_sensitive() && !inside(Some(i.end.upcast_ref())) && !inside(i.under.borrow().as_ref()) && !inside(i.info.get().map(|b| b.upcast_ref())) {
                g.set_state(gtk::EventSequenceState::Claimed);
                f();
            }
        });
        o.add_controller(g);
        o
    }

    /// This row takes the place of `old`: at the width it has, its control lies where that one's did,
    /// so that nothing under it moves.
    pub fn lies_as(&self, old: &Row) {
        self.imp().lies.set(Some((old.width(), old.imp().below())));
        self.queue_resize();
    }

    /// The control at the end. It gets the row's name and sentence for screen readers.
    pub fn end(&self, w: &impl IsA<gtk::Widget>) {
        self.end_named(w, Some(w.upcast_ref()));
    }

    /// The same, when what needs the name is only a part of it (or names itself: none).
    pub fn end_named(&self, w: &impl IsA<gtk::Widget>, named: Option<&gtk::Widget>) {
        let i = self.imp();
        if let Some(old) = i.end.child_by_name("it") {
            i.end.remove(&old);
        }
        w.set_valign(gtk::Align::Center);
        i.end.add_named(w, Some("it"));
        i.end.set_visible_child_name("it");
        i.end.set_visible(true);
        i.named.replace(named.cloned());
        self.tell();
    }

    fn tell(&self) {
        let i = self.imp();
        let (name, mut what) = (widgets::plain(&i.name.text()), widgets::plain(&i.what.text()));
        let shown = i.shown.borrow();
        if !shown.is_empty() {
            what = if what.is_empty() { shown.clone() } else { format!("{shown}. {what}") };
        }
        i.words.set_visible(!name.is_empty() || !what.is_empty());
        for w in [i.named.borrow().clone(), i.face.borrow().clone().map(|b| b.upcast())].into_iter().flatten() {
            w.update_property(&[gtk::accessible::Property::Label(&name), gtk::accessible::Property::Description(&what)]);
            if w.is::<gtk::DropDown>() {
                super::list_is(&w, &name);
            }
        }
    }

    /// What a picture in the row says (how full a battery is), for a screen reader.
    pub fn shows(&self, words: &str) {
        self.imp().shown.replace(widgets::plain(words));
        self.tell();
    }

    pub fn set_name(&self, s: &str) {
        self.imp().name.set_text(&widgets::rtl(s));
        self.tell();
    }

    pub fn name(&self) -> String {
        self.imp().name.text().trim_start_matches('\u{200f}').into()
    }

    /// The sentence under the name; "" takes it away.
    pub fn set_what(&self, s: &str) {
        let i = self.imp();
        if i.said.borrow().is_some() {
            i.said.replace(Some(s.into()));
            return;
        }
        self.say(s);
    }

    fn say(&self, s: &str) {
        let l = &self.imp().what;
        l.set_text(&widgets::rtl(s));
        l.set_visible(!s.is_empty());
        self.tell();
    }

    /// The sentence says how it is: in the colour of that.
    pub fn what_is(&self, s: &str, l: Level) {
        self.set_what(s);
        tone(&self.imp().what, l);
    }

    /// A technical name behind the plain one: small, always left to right.
    pub fn tech(&self, s: &str) {
        let a = &self.imp().after;
        let l = widgets::tech(s, &["k-tech"]);
        l.set_wrap(false);
        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        l.set_tooltip_text(Some(s));
        l.set_valign(gtk::Align::Baseline);
        a.append(&l);
    }

    /// A word before the control. Every word it can say may be given first ([`Row::words`]): then
    /// nothing moves when it changes.
    pub fn state(&self, s: &str, l: Level) {
        let i = self.imp();
        let there = i.state.child_by_name(s);
        i.state.set_visible(!s.is_empty());
        i.mid.set_visible(true);
        if s.is_empty() {
            return;
        }
        if there.is_none() {
            i.state.add_named(&word(s, None, l), Some(s));
        }
        i.state.set_visible_child_name(s);
        if let Some(w) = i.state.visible_child() {
            tone(&w, l);
        }
    }

    pub fn words(&self, all: &[(&str, Option<&str>, Level)]) {
        let i = self.imp();
        while let Some(c) = i.state.first_child() {
            i.state.remove(&c);
        }
        for (s, g, l) in all.iter().filter(|x| i.state.child_by_name(x.0).is_none()) {
            i.state.add_named(&word(s, *g, *l), Some(s));
        }
    }

    /// Something small before the control (a level of water).
    pub fn beside(&self, w: &impl IsA<gtk::Widget>) {
        w.set_valign(gtk::Align::Center);
        self.imp().mid.prepend(w);
        self.imp().mid.set_visible(true);
    }

    /// Not possible now: the reason stands in the sentence's place, the control is dimmed.
    pub fn why_not(&self, why: Option<&str>) {
        let i = self.imp();
        i.end.set_sensitive(why.is_none());
        if let Some(u) = i.under.borrow().as_ref() {
            u.set_sensitive(why.is_none());
        }
        match why {
            Some(w) => {
                let had = i.what.text().to_string();
                if i.said.borrow().is_none() {
                    i.said.replace(Some(had));
                }
                self.say(w);
            }
            None => {
                if let Some(s) = i.said.take() {
                    self.say(&s);
                }
            }
        }
    }

    /// Something is on its way: a spinner in the control's place.
    pub fn busy(&self, on: bool) {
        let i = self.imp();
        if on && i.end.child_by_name("busy").is_none() {
            let s = adw::Spinner::new();
            s.add_css_class("k-spin");
            s.set_halign(gtk::Align::End);
            s.set_valign(gtk::Align::Center);
            i.end.add_named(&s, Some("busy"));
            i.end.set_hhomogeneous(true);
            i.end.set_vhomogeneous(true);
        }
        i.end.set_visible(on || i.end.child_by_name("it").is_some());
        i.end.set_visible_child_name(if on { "busy" } else { "it" });
        self.update_state(&[gtk::accessible::State::Busy(on)]);
    }

    /// The long text is one press away: a small "i" after the name.
    pub fn info(&self, f: impl Fn() + 'static) {
        let i = self.imp();
        let b = i.info.get_or_init(|| {
            let b = gtk::Button::builder().child(&Glyph::new("info", 16)).valign(gtk::Align::Center).build();
            b.add_css_class("flat");
            b.add_css_class("k-info");
            i.after.append(&b);
            b
        });
        b.set_tooltip_text(Some(crate::i18n::tr("kit.info")));
        b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", crate::i18n::tr("kit.info"), self.name()))]);
        b.connect_clicked(move |_| f());
    }

    /// The name search and links arrive by ([`super::arrive`]).
    pub fn at(self, id: &str) -> Row {
        self.set_widget_name(&super::at_name(id));
        self
    }

    /// The tile is lit: this is on, chosen or in use.
    pub fn lit(&self, on: bool) {
        if let Some(s) = self.imp().sign.borrow().as_ref() {
            if on { s.add_css_class("lit") } else { s.remove_css_class("lit") }
        }
    }

    /// The sign can be pressed itself (mute). Its name and whether it is pressed in.
    pub fn sign_button(&self, name: &str, f: impl Fn() + 'static) {
        let i = self.imp();
        let Some(old) = i.sign.take() else { return };
        old.unparent();
        let b = gtk::Button::builder().child(&old).valign(gtk::Align::Center).build();
        b.add_css_class("k-sign-button");
        b.set_tooltip_text(Some(name));
        b.update_property(&[gtk::accessible::Property::Label(name)]);
        b.connect_clicked(move |_| f());
        b.insert_before(self, Some(&i.words));
        i.sign.replace(Some(b.upcast()));
    }

    /// A sign for a row that was made without one (a list, among rows that have theirs).
    pub fn with_sign(&self, sign: Sign) {
        if let Some(s) = tile(sign).filter(|_| self.imp().sign.borrow().is_none()) {
            s.insert_after(self, gtk::Widget::NONE);
            self.imp().sign.replace(Some(s));
            self.queue_resize();
        }
    }

    /// Another sign in the tile.
    pub fn set_glyph(&self, name: &str) {
        let s = self.imp().sign.borrow().clone();
        let t = s.and_then(|s| if s.has_css_class("k-tile") { Some(s) } else { s.first_child() });
        if let Some(b) = t.and_downcast::<gtk::Box>() {
            widgets::clear(&b);
            b.append(&centred(name));
        }
    }

    /// Always under the words (a slider, a picture).
    pub fn under(&self, w: &impl IsA<gtk::Widget>) {
        w.set_parent(self);
        self.imp().under.replace(Some(w.upcast_ref::<gtk::Widget>().clone()));
    }

    /// A press on the row does this, as a press on its control would.
    pub(super) fn on_press(&self, f: impl Fn() + 'static) {
        self.add_css_class("press");
        self.imp().press.replace(Some(Rc::new(f)));
    }

    /// The row itself is a button of its own beside its control (the keyboard reaches both).
    pub(super) fn face(&self, f: impl Fn() + 'static) -> gtk::Button {
        let i = self.imp();
        if let Some(old) = i.face.take() {
            old.unparent();
        }
        let b = gtk::Button::new();
        b.add_css_class("k-face");
        b.connect_clicked(move |_| f());
        b.insert_after(self, gtk::Widget::NONE);
        i.face.replace(Some(b.clone()));
        let w = b.downgrade();
        self.on_press(move || {
            if let Some(b) = w.upgrade() {
                b.emit_clicked();
            }
        });
        if i.chev.borrow().is_none() {
            let c = Glyph::new("chev", 18);
            c.add_css_class("k-chev");
            c.insert_before(self, Some(&i.end));
            i.chev.replace(Some(c));
        }
        self.tell();
        b
    }

    /// A press leads somewhere.
    pub fn leads(&self, f: impl Fn() + 'static) {
        self.face(f);
    }

    /// A press tells more (a window), and the row has a button for what is done most: no chevron,
    /// which would look like the way to that.
    pub fn tells(&self, f: impl Fn() + 'static) {
        self.face(f);
        if let Some(c) = self.imp().chev.take() {
            c.unparent();
        }
    }

    /// A press opens `w` under the row, in place; another one closes it.
    pub fn opens(&self, w: &impl IsA<gtk::Widget>) {
        let i = self.imp();
        w.add_css_class("k-fold-in");
        let r = gtk::Revealer::builder().transition_type(gtk::RevealerTransitionType::SlideDown).transition_duration(160).child(w).build();
        r.set_parent(self);
        // (closed it is nowhere: not for Tab, not for a reader)
        r.set_visible(false);
        r.connect_child_revealed_notify(|r| r.set_visible(r.reveals_child()));
        i.fold.replace(Some(r));
        let me = self.downgrade();
        let b = self.face(move || {
            if let Some(o) = me.upgrade() {
                o.open(!o.is_open());
            }
        });
        b.update_state(&[gtk::accessible::State::Expanded(Some(false))]);
        b.update_relation(&[gtk::accessible::Relation::Controls(&[w.upcast_ref::<gtk::Widget>().upcast_ref()])]);
    }

    pub fn is_open(&self) -> bool {
        self.imp().fold.borrow().as_ref().is_some_and(|r| r.reveals_child())
    }

    /// Open or close what [`Row::opens`] put under it.
    pub fn open(&self, on: bool) {
        let i = self.imp();
        let Some(r) = i.fold.borrow().clone() else { return };
        if on {
            r.set_visible(true);
        }
        r.set_reveal_child(on);
        if !on && !r.is_child_revealed() {
            r.set_visible(false);
        }
        if on { self.add_css_class("open") } else { self.remove_css_class("open") }
        if let Some(b) = i.face.borrow().as_ref() {
            b.update_state(&[gtk::accessible::State::Expanded(Some(on))]);
        }
    }

    /// The control leaves the row (it goes somewhere else).
    pub(super) fn no_end(&self) {
        let e = &self.imp().end;
        if let Some(w) = e.child_by_name("it") {
            e.remove(&w);
        }
    }

    /// Take the control away, or have it back.
    pub fn set_end_there(&self, on: bool) {
        let e = &self.imp().end;
        e.set_visible(on && e.first_child().is_some());
    }

    /// The control takes the whole row (one without words).
    pub(super) fn stretch(&self) {
        self.imp().wide.set(true);
    }
}

fn centred(name: &str) -> Glyph {
    let g = Glyph::new(name, 19);
    g.set_hexpand(true);
    g.set_vexpand(true);
    g
}

/// The sign in its tile. Icons of apps and own pictures need none.
pub(super) fn tile(s: Sign) -> Option<gtk::Widget> {
    let w: gtk::Widget = match s {
        Sign::None => return None,
        Sign::Glyph(n) => {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            b.add_css_class("k-tile");
            b.append(&centred(n));
            b.upcast()
        }
        Sign::Icon(n) => {
            let i = if n.starts_with('/') { gtk::Image::from_file(&n) } else { gtk::Image::from_icon_name(&n) };
            i.add_css_class("k-icon");
            i.upcast()
        }
        Sign::Pic(w) => w,
    };
    w.set_valign(gtk::Align::Center);
    Some(w)
}

/// A word on how something is, with a sign before it.
fn word(s: &str, glyph: Option<&str>, l: Level) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("k-state");
    b.set_halign(gtk::Align::End);
    let sign = glyph.or(match l {
        Level::Warn | Level::Fail => Some("warn"),
        _ => None,
    });
    if let Some(g) = sign {
        b.append(&Glyph::new(g, 15));
    }
    let t = label(s, &[]);
    t.set_wrap(false);
    b.append(&t);
    tone(&b, l);
    b
}
