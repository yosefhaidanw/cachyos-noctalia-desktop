//! Cards and rows in proportion to the room they have: as large as lets all of them be seen at
//! once, never narrower than they can be read at; only when that is not enough the page scrolls.
//! And what the pages with shelves share: the heading and its line of tabs.
use crate::glyph::Glyph;
use crate::theme::{self, Width};
use crate::widgets::label;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Width by height of a card's picture; when a page has more to show than cards, the pictures
/// give way down to the flattest.
const PICTURE: f64 = 1.72;
const FLATTER: [(f64, f64); 6] = [(PICTURE, 1.0), (PICTURE, 0.67), (PICTURE, 0.43), (1.85, 0.29), (2.0, 0.14), (2.15, 0.0)];
const FLATTEST: f64 = 2.15;

/// Between two groups on one line, more than between two cards (rem).
const BETWEEN: f64 = 1.1;

/// An arrangement: columns, the pictures' shape, how much of what it would like `below` gets.
type Way = (usize, f64, f64);

fn height(w: &impl IsA<gtk::Widget>, width: i32) -> i32 {
    w.measure(gtk::Orientation::Vertical, width).1
}

/// The picture's width in a card of this width that has it beside the words.
fn beside(w: i32) -> i32 {
    (w * 2 / 5).min(theme::rem(24.0))
}

/// A place on a line: the item, its first column, how many groups are before it on this line, and
/// for a heading the columns it has (0: a card).
type Place = (usize, usize, usize, usize);

/// Where the items go in `c` columns; `heads`: which are headings. A group is a heading with the
/// cards after it; small ones share a line as far as there are columns.
fn places(heads: &[bool], c: usize) -> Vec<Vec<Place>> {
    // (heading, first card, number of cards)
    let mut groups: Vec<(Option<usize>, usize, usize)> = vec![];
    for (i, h) in heads.iter().enumerate() {
        match groups.last_mut() {
            _ if *h => groups.push((Some(i), i + 1, 0)),
            Some(g) => g.2 += 1,
            None => groups.push((None, 0, 1)),
        }
    }
    let mut lines: Vec<Vec<Place>> = vec![];
    let mut i = 0;
    while i < groups.len() {
        // as many groups as go side by side
        let (mut n, mut used) = (1, groups[i].2);
        while i + n < groups.len() && used > 0 && groups[i + n].2 > 0 && used + groups[i + n].2 <= c {
            used += groups[i + n].2;
            n += 1;
        }
        let part = &groups[i..i + n];
        let (mut head, mut cards, mut col) = (vec![], vec![], 0);
        for (k, (h, first, count)) in part.iter().enumerate() {
            if let Some(h) = h {
                head.push((*h, col, k, if k + 1 == n { c - col } else { *count }));
            }
            cards.extend((0..*count).map(|x| (first + x, col + x, k, 0)));
            col += count;
        }
        if !head.is_empty() {
            lines.push(head);
        }
        // (more than a line only when the group is alone)
        lines.extend(cards.chunks(c).map(|l| l.iter().map(|(i, col, k, _)| (*i, col % c, *k, 0)).collect()));
        i += n;
    }
    lines
}

/// How many columns are tried: from as many as are comfortable to as many as can be read.
fn counts(w: i32, gap: i32, wide: i32, least: i32) -> std::ops::RangeInclusive<usize> {
    let of = |one: i32| ((w + gap) / (one + gap).max(1)).max(1) as usize;
    let first = of(wide);
    first..=of(least).max(first)
}

/// Of these numbers of columns the one that leaves no card alone in the last row (and no column empty).
fn even(cards: usize, all: &std::ops::RangeInclusive<usize>) -> usize {
    let good = |c: &usize| *c == 1 || *c == cards || (*c < cards && (cards % c != 1 || *c == 2));
    all.clone().find(good).or_else(|| (1..*all.start()).rev().find(good)).unwrap_or(1)
}

mod imp {
    use super::*;

    /// The part of a card that is pressed: the picture and the name under it.
    #[derive(Default)]
    pub struct Front {
        pub pic: RefCell<Option<gtk::Widget>>,
        pub name: RefCell<Option<gtk::Widget>>,
        /// the height every name of the row gets (set by the shelf)
        pub name_h: Cell<i32>,
        /// the picture beside the words instead of above them
        pub beside: Cell<bool>,
        /// at the picture's corner: in use, or waiting for the review
        pub signs: RefCell<Vec<gtk::Widget>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Front {
        const NAME: &'static str = "AndalusCardFront";
        type Type = super::Front;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("front");
        }
    }

    impl ObjectImpl for Front {
        fn dispose(&self) {
            for w in [self.pic.take(), self.name.take()].into_iter().flatten() {
                w.unparent();
            }
            for s in self.signs.take() {
                s.unparent();
            }
        }
    }

    impl Front {
        /// What the words need in a card of this width.
        pub fn name_height(&self, w: i32) -> i32 {
            let w = if self.beside.get() { w - beside(w) } else { w };
            self.name.borrow().as_ref().map_or(0, |n| height(n, w))
        }

        /// The signs lie on the picture (from `x`, `w` wide), where they take no room from the name.
        fn place_signs(&self, x: i32, w: i32, h: i32) {
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            for s in self.signs.borrow().iter() {
                let (sw, sh) = (s.measure(gtk::Orientation::Horizontal, -1).1, s.measure(gtk::Orientation::Vertical, -1).1);
                let edge = theme::rem(0.35).min((h - sh).max(0) / 2);
                s.size_allocate(&gtk::Allocation::new(if rtl { x + edge } else { x + w - sw - edge }, edge, sw, sh), -1);
            }
        }
    }

    impl WidgetImpl for Front {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, w: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (theme::rem(4.0), theme::rem(12.0), -1, -1);
            }
            let w = if w < 0 { theme::rem(12.0) } else { w };
            let n = self.name_height(w);
            if self.beside.get() {
                let h = n.max((f64::from(beside(w)) / FLATTEST) as i32);
                return (h, h.max((f64::from(beside(w)) / PICTURE) as i32), -1, -1);
            }
            (n + (f64::from(w) / FLATTEST) as i32, n + (f64::from(w) / PICTURE) as i32, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            if self.beside.get() {
                let (p, rtl) = (beside(w), self.obj().direction() == gtk::TextDirection::Rtl);
                if let Some(x) = self.pic.borrow().as_ref() {
                    let _ = (x.measure(gtk::Orientation::Horizontal, -1), x.measure(gtk::Orientation::Vertical, -1));
                    x.size_allocate(&gtk::Allocation::new(if rtl { w - p } else { 0 }, 0, p, h), -1);
                }
                if let Some(x) = self.name.borrow().as_ref() {
                    let own = height(x, w - p).min(h);
                    x.size_allocate(&gtk::Allocation::new(if rtl { 0 } else { p }, 0, w - p, own), -1);
                }
                self.place_signs(if rtl { w - p } else { 0 }, p, h);
                return;
            }
            let n = self.name_h.get().max(self.name_height(w)).min(h);
            if let Some(p) = self.pic.borrow().as_ref() {
                let _ = (p.measure(gtk::Orientation::Horizontal, -1), p.measure(gtk::Orientation::Vertical, -1));
                p.size_allocate(&gtk::Allocation::new(0, 0, w, h - n), -1);
            }
            if let Some(l) = self.name.borrow().as_ref() {
                let own = height(l, w);
                l.size_allocate(&gtk::Allocation::new(0, h - n, w, own.min(n)), -1);
            }
            self.place_signs(0, w, h - n);
        }
    }

    #[derive(Default)]
    pub struct Card {
        pub button: RefCell<Option<gtk::Widget>>,
        pub front: RefCell<Option<super::Front>>,
        pub foot: RefCell<Option<gtk::Widget>>,
        pub foot_h: Cell<i32>,
        /// those of its front that are used
        pub signs: RefCell<Vec<gtk::Widget>>,
        /// the same in words, under the name
        pub stand: RefCell<Option<gtk::Stack>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Card {
        const NAME: &'static str = "AndalusCard";
        type Type = super::Card;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("tile");
        }
    }

    impl ObjectImpl for Card {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().set_overflow(gtk::Overflow::Hidden);
        }

        fn dispose(&self) {
            self.front.take();
            for w in [self.button.take(), self.foot.take()].into_iter().flatten() {
                w.unparent();
            }
        }
    }

    impl Card {
        /// What the name and the foot need at this width.
        pub fn words(&self, w: i32) -> (i32, i32) {
            (self.front.borrow().as_ref().map_or(0, |f| f.imp().name_height(w)), self.foot.borrow().as_ref().map_or(0, |f| height(f, w)))
        }
    }

    impl WidgetImpl for Card {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, w: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (theme::rem(4.0), theme::rem(12.0), -1, -1);
            }
            let w = if w < 0 { theme::rem(12.0) } else { w };
            let f = self.words(w).1;
            let (least, most) = self.front.borrow().as_ref().map_or((0, 0), |x| (x.measure(gtk::Orientation::Vertical, w).0, x.measure(gtk::Orientation::Vertical, w).1));
            (least + f, most + f, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let f = self.foot_h.get().max(self.words(w).1).min(h);
            if let Some(b) = self.button.borrow().as_ref() {
                let _ = (b.measure(gtk::Orientation::Horizontal, -1), b.measure(gtk::Orientation::Vertical, w));
                b.size_allocate(&gtk::Allocation::new(0, 0, w, h - f), -1);
            }
            if let Some(x) = self.foot.borrow().as_ref() {
                let _ = (x.measure(gtk::Orientation::Horizontal, -1), x.measure(gtk::Orientation::Vertical, w));
                x.size_allocate(&gtk::Allocation::new(0, h - f, w, f), -1);
            }
        }
    }

    pub struct Shelf {
        pub items: RefCell<Vec<gtk::Widget>>,
        /// of these the headings
        pub alone: RefCell<Vec<gtk::Widget>>,
        /// the width an item is comfortable at, and the least it can be read at (rem)
        pub wide: Cell<f64>,
        pub least: Cell<f64>,
        /// this many columns, whatever the width
        pub fixed: Cell<Option<usize>>,
        /// so many columns that no card is left alone in the last row
        pub even: Cell<bool>,
        /// how much flatter than usual the pictures may get, when they are lines of text
        pub flat: Cell<f64>,
        /// between the columns and between the rows (rem)
        pub gaps: Cell<(f64, f64)>,
        /// something under the cards, and how much higher than its least it would like to be (rem)
        pub below: RefCell<Option<(gtk::Widget, f64)>>,
        /// the columns stay what they were at first: for a width and size of type, how many
        pub steady: RefCell<Option<std::collections::HashMap<(i32, i32), usize>>>,
    }

    impl Default for Shelf {
        fn default() -> Self {
            Shelf { items: RefCell::default(), alone: RefCell::default(), wide: Cell::new(15.0), least: Cell::new(8.6), fixed: Cell::new(None), even: Cell::new(false), flat: Cell::new(1.0), gaps: Cell::new((0.85, 0.85)), below: RefCell::default(), steady: RefCell::default() }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shelf {
        const NAME: &'static str = "AndalusShelf";
        type Type = super::Shelf;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("shelf");
        }
    }

    impl ObjectImpl for Shelf {
        fn dispose(&self) {
            self.items.take();
            self.alone.take();
            self.below.take();
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    /// A row of the shelf: its height, and the names' (-1: a heading) and the feet's in it.
    type Row = (i32, i32, i32);

    impl Shelf {
        fn ways(&self, w: i32) -> Vec<Way> {
            if self.steady.borrow().is_none() {
                return self.all_ways(w);
            }
            let key = (w, theme::rem(100.0));
            let known = self.steady.borrow().as_ref().and_then(|m| m.get(&key).copied());
            let c = known.unwrap_or_else(|| {
                let items = self.shown();
                let c = self.all_ways(w).into_iter().min_by_key(|x| self.needs(&items, w, *x)).map_or(1, |x| x.0);
                if let Some(m) = self.steady.borrow_mut().as_mut() {
                    m.insert(key, c);
                }
                c
            });
            vec![(c, PICTURE, 0.0)]
        }

        fn all_ways(&self, w: i32) -> Vec<Way> {
            let gap = theme::rem(self.gaps.get().0);
            let flat = self.flat.get();
            let last = [1.15, 1.3, 1.45].into_iter().filter(move |k| *k <= flat).map(|k| (FLATTEST * k, 0.0));
            let flatter = |c: usize| FLATTER.into_iter().chain(last.clone()).map(move |(a, s)| (c, a, s));
            match self.fixed.get() {
                Some(c) => flatter(c).collect(),
                None => {
                    let mut all = counts(w, gap, theme::rem(self.wide.get()), theme::rem(self.least.get()));
                    if self.even.get() && self.items.borrow().len() > 2 {
                        let c = even(self.items.borrow().len(), &all);
                        all = c..=c;
                    }
                    let last = *all.end();
                    all.map(|c| (c, PICTURE, 0.0)).chain(flatter(last)).collect()
                }
            }
        }

        /// The lines, and how wide a card is in them.
        fn lines(&self, items: &[gtk::Widget], w: i32, c: usize) -> (Vec<Vec<Place>>, i32) {
            let alone = self.alone.borrow();
            let lines = places(&items.iter().map(|x| alone.contains(x)).collect::<Vec<_>>(), c);
            let beside = lines.iter().flatten().map(|p| p.2).max().unwrap_or(0) as i32;
            let gap = theme::rem(self.gaps.get().0);
            let cw = ((w - gap * (c as i32 - 1) - theme::rem(BETWEEN) * beside) / c as i32).max(1);
            (lines, cw)
        }

        /// Where a place begins, and how wide a heading is there.
        fn at(&self, p: &Place, cw: i32) -> (i32, i32) {
            let gap = theme::rem(self.gaps.get().0);
            (p.1 as i32 * (cw + gap) + p.2 as i32 * theme::rem(BETWEEN), p.3 as i32 * (cw + gap) - gap)
        }

        fn shown(&self) -> Vec<gtk::Widget> {
            self.items.borrow().iter().filter(|w| w.is_visible()).cloned().collect()
        }

        fn rows(&self, items: &[gtk::Widget], w: i32, (c, shape, _): Way) -> Vec<Row> {
            let (lines, cw) = self.lines(items, w, c);
            lines
                .iter()
                .map(|r| {
                    if r[0].3 > 0 {
                        return (r.iter().map(|p| height(&items[p.0], self.at(p, cw).1)).max().unwrap_or(0), -1, 0);
                    }
                    let mut row: Row = (0, 0, 0);
                    for x in r.iter().map(|p| &items[p.0]) {
                        if let Some(k) = x.downcast_ref::<super::Card>().filter(|k| !k.is_beside()) {
                            let (n, f) = k.imp().words(cw);
                            row = (row.0, row.1.max(n), row.2.max(f));
                        } else {
                            row.0 = row.0.max(height(x, cw));
                        }
                    }
                    if row.1 > 0 {
                        row.0 = row.0.max(row.1 + row.2 + (f64::from(cw) / shape).round() as i32);
                    }
                    row
                })
                .collect()
        }

        /// What comes after a line: less after a heading, which belongs to what follows.
        fn after(&self, r: &Row) -> i32 {
            theme::rem(if r.1 < 0 { 0.3 } else { self.gaps.get().1 })
        }

        fn total(&self, rows: &[Row]) -> i32 {
            rows.iter().map(|r| r.0).sum::<i32>() + rows.iter().rev().skip(1).map(|r| self.after(r)).sum::<i32>()
        }

        /// The least height of what is below, and what it would like on top of it.
        fn under(&self, w: i32) -> Option<(i32, i32)> {
            self.below.borrow().as_ref().filter(|(b, _)| b.is_visible()).map(|(b, more)| (b.measure(gtk::Orientation::Vertical, w).0 + theme::rem(1.1), theme::rem(*more)))
        }

        fn needs(&self, items: &[gtk::Widget], w: i32, way: Way) -> i32 {
            self.total(&self.rows(items, w, way)) + self.under(w).map_or(0, |(least, more)| least + (f64::from(more) * way.2) as i32)
        }
    }

    impl WidgetImpl for Shelf {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        /// Tab goes through them in their order (GTK goes by height on the screen, and loses its way
        /// where one of a line is taller).
        fn focus(&self, d: gtk::DirectionType) -> bool {
            let mut kids = self.shown();
            kids.extend(self.below.borrow().as_ref().map(|b| b.0.clone()).filter(|b| b.is_visible()));
            match d {
                gtk::DirectionType::TabForward => {}
                gtk::DirectionType::TabBackward => kids.reverse(),
                _ => return self.parent_focus(d),
            }
            let from = self.obj().focus_child().and_then(|f| kids.iter().position(|c| *c == f)).unwrap_or(0);
            kids[from..].iter().any(|c| crate::tab::step(c, d))
        }

        fn measure(&self, o: gtk::Orientation, w: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                return (theme::rem(self.least.get()), theme::rem(self.wide.get() * 4.0), -1, -1);
            }
            let w = if w < 0 { theme::rem(self.wide.get() * 4.0) } else { w };
            let (items, ways) = (self.shown(), self.ways(w));
            // it can be as low as with the most columns; when that is still too much, it scrolls
            let least = ways.iter().map(|x| self.needs(&items, w, *x)).min().unwrap_or(0);
            let most = ways.first().map_or(least, |x| self.needs(&items, w, *x));
            (least, most.max(least), -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let (items, ways) = (self.shown(), self.ways(w));
            let way = ways.iter().find(|x| self.needs(&items, w, **x) <= h).or(ways.iter().min_by_key(|x| self.needs(&items, w, **x))).copied().unwrap_or((1, PICTURE, 0.0));
            let rows = self.rows(&items, w, way);
            let (lines, cw) = self.lines(&items, w, way.0);
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            let mut y = 0;
            for (r, row) in lines.iter().zip(&rows) {
                let (rh, n, f) = *row;
                for p in r {
                    let x = &items[p.0];
                    if let Some(k) = x.downcast_ref::<super::Card>() {
                        k.imp().foot_h.set(f);
                        if let Some(fr) = k.imp().front.borrow().as_ref() {
                            fr.imp().name_h.set(n);
                        }
                    }
                    let (at, wide) = self.at(p, cw);
                    let wide = if p.3 > 0 { wide.min(w - at) } else { cw };
                    let _ = (x.measure(gtk::Orientation::Horizontal, -1), x.measure(gtk::Orientation::Vertical, wide));
                    x.size_allocate(&gtk::Allocation::new(if rtl { w - at - wide } else { at }, y, wide, rh), -1);
                }
                y += rh + self.after(row);
            }
            if let (Some((b, _)), Some((least, more))) = (self.below.borrow().as_ref(), self.under(w)) {
                let top = self.total(&rows) + theme::rem(1.1);
                let least = least - theme::rem(1.1);
                b.size_allocate(&gtk::Allocation::new(0, top, w, (h - top).clamp(least, least + more)), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Front(ObjectSubclass<imp::Front>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

glib::wrapper! {
    pub struct Card(ObjectSubclass<imp::Card>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

glib::wrapper! {
    pub struct Shelf(ObjectSubclass<imp::Shelf>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Card {
    /// A picture with a name under it, which are pressed together, and a foot of its own.
    pub fn new(button: &impl IsA<gtk::Button>, pic: &impl IsA<gtk::Widget>, name: &str, foot: Option<&gtk::Widget>) -> Card {
        Card::build(button.as_ref(), pic.as_ref(), name, None, foot)
    }

    /// The picture beside the words, for a card with more to say; `line`: what, in a window of
    /// this width.
    pub fn beside(button: &impl IsA<gtk::Button>, pic: &impl IsA<gtk::Widget>, name: &str, foot: Option<&gtk::Widget>, line: impl Fn(Width) -> String + 'static) -> Card {
        let l = label("", &["card-line"]);
        let w = l.downgrade();
        theme::follow(&l, move |x| {
            if let Some(l) = w.upgrade() {
                l.set_label(&line(x));
            }
        });
        let c = Card::build(button.as_ref(), pic.as_ref(), name, Some(l), foot);
        c.add_css_class("lies");
        c
    }

    fn build(button: &gtk::Button, pic: &gtk::Widget, name: &str, line: Option<gtk::Label>, foot: Option<&gtk::Widget>) -> Card {
        let front: Front = glib::Object::new();
        front.imp().beside.set(line.is_some());
        // (in Arabic a Latin name of two lines would start both at the wrong edge)
        let latin = crate::i18n::is_arabic() && !name.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c));
        let l = label(&if latin { format!("\u{200f}{}", crate::widgets::ltr(name)) } else { name.to_string() }, &["card-name"]);
        l.set_lines(2);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        l.set_valign(gtk::Align::Start);
        l.set_tooltip_text(Some(name));
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.append(&l);
        let signs = [Glyph::new("check", 15), Glyph::new("clock", 15)];
        if let Some(t) = line {
            words.append(&t);
        }
        pic.set_parent(&front);
        words.set_parent(&front);
        for s in &signs {
            s.add_css_class("card-sign");
            s.set_visible(false);
            s.set_parent(&front);
        }
        let signs: Vec<gtk::Widget> = signs.into_iter().map(|s| s.upcast()).collect();
        front.imp().signs.replace(signs.clone());
        front.imp().pic.replace(Some(pic.clone()));
        front.imp().name.replace(Some(words.upcast()));
        button.set_child(Some(&front));
        button.add_css_class("card-face");
        button.update_property(&[gtk::accessible::Property::Label(name)]);
        let o: Card = glib::Object::new();
        button.set_parent(&o);
        // (the ring of the keyboard goes round the whole card)
        let w = o.downgrade();
        button.connect_state_flags_changed(move |b, _| {
            if let Some(o) = w.upgrade() {
                o.mark("ring", b.state_flags().contains(gtk::StateFlags::FOCUS_VISIBLE));
            }
        });
        match foot {
            Some(f) => f.set_parent(&o),
            // the name is the last thing of the card
            None => o.add_css_class("no-foot"),
        }
        let i = o.imp();
        i.button.replace(Some(button.clone().upcast()));
        i.front.replace(Some(front));
        i.foot.replace(foot.cloned());
        i.signs.replace(signs);
        o
    }

    fn is_beside(&self) -> bool {
        self.imp().front.borrow().as_ref().is_some_and(|f| f.imp().beside.get())
    }

    /// The outline of what is chosen, or was looked for.
    pub fn mark(&self, class: &str, on: bool) {
        if on { self.add_css_class(class) } else { self.remove_css_class(class) }
    }

    /// A choice among others: it is so now, or it was chosen and waits.
    pub fn choice(&self, now: bool, picked: bool) {
        for (s, on) in self.imp().signs.borrow().iter().zip([now, picked]) {
            s.set_visible(on);
        }
        self.mark("picked", picked);
        self.mark("now", now);
        if let Some(b) = self.imp().button.borrow().as_ref() {
            b.update_state(&[gtk::accessible::State::Pressed(if now || picked { gtk::AccessibleTristate::True } else { gtk::AccessibleTristate::False })]);
        }
    }

    /// For a picture that is only looked at when it is pressed: how it stands is said in a word, under
    /// the name (its room is always there). `narrow`: on the picture, for a card with no room for
    /// that; `picked`: the word for what was chosen.
    pub fn in_words(&self, narrow: bool, picked: &'static str) {
        let Some(front) = self.imp().front.borrow().clone() else { return };
        for s in self.imp().signs.take() {
            s.unparent();
        }
        let word = |glyph: &'static str, word: &'static str| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            b.add_css_class(if narrow { "card-state" } else { "card-stand" });
            if !narrow {
                b.append(&Glyph::new(glyph, 13));
            }
            b.append(&gtk::Label::new(Some(crate::i18n::tr(word))));
            b
        };
        let signs = [word("check", "kit.in_use"), word("clock", picked)];
        if narrow {
            for b in &signs {
                b.set_visible(false);
                b.set_parent(&front);
            }
            let signs: Vec<gtk::Widget> = signs.into_iter().map(|b| b.upcast()).collect();
            front.imp().signs.replace(signs.clone());
            self.imp().signs.replace(signs);
            return;
        }
        front.imp().signs.take();
        let s = gtk::Stack::new();
        s.add_named(&gtk::Box::new(gtk::Orientation::Horizontal, 0), Some("none"));
        s.add_named(&signs[0], Some("now"));
        s.add_named(&signs[1], Some("waits"));
        if let Some(w) = front.imp().name.borrow().as_ref().and_then(|n| n.downcast_ref::<gtk::Box>()) {
            w.append(&s);
        }
        self.imp().stand.replace(Some(s));
    }

    /// For such a card: it is so now, it waits for the review, it is the one in view.
    pub fn stands(&self, now: bool, waits: bool, seen: bool) {
        self.choice(now, waits);
        self.mark("tried", seen);
        if let Some(s) = self.imp().stand.borrow().as_ref() {
            s.set_visible_child_name(if waits { "waits" } else if now { "now" } else { "none" });
        }
        if let Some(b) = self.imp().button.borrow().as_ref() {
            let word = [(now, "kit.in_use"), (waits, "kit.waiting")].into_iter().filter(|x| x.0).map(|x| crate::i18n::tr(x.1)).collect::<Vec<_>>().join(", ");
            b.update_property(&[gtk::accessible::Property::Description(&word)]);
            b.update_state(&[gtk::accessible::State::Pressed(if seen { gtk::AccessibleTristate::True } else { gtk::AccessibleTristate::False })]);
        }
    }

    /// The clock alone (a card with a switch says the rest).
    pub fn waits(&self, on: bool) {
        if let Some(s) = self.imp().signs.borrow().get(1) {
            s.set_visible(on);
        }
    }

    /// The name in one line (whole in its tooltip).
    pub fn one_line(&self) {
        let w = self.imp().front.borrow().as_ref().and_then(|f| f.imp().name.borrow().as_ref().and_then(|n| n.first_child())).and_downcast::<gtk::Label>();
        if let Some(l) = w {
            l.set_wrap(false);
            l.set_lines(1);
        }
    }

    pub fn grab(&self) {
        if let Some(b) = self.imp().button.borrow().as_ref() {
            b.grab_focus();
        }
    }
}

impl Shelf {
    /// Items that are comfortable at `wide` rem and can still be read at `least`.
    pub fn new(wide: f64, least: f64) -> Shelf {
        let o: Shelf = glib::Object::new();
        o.imp().wide.set(wide);
        o.imp().least.set(least);
        o
    }

    pub fn set_columns(&self, wide: f64, least: f64, fixed: Option<usize>) {
        let i = self.imp();
        i.wide.set(wide);
        i.least.set(least);
        i.fixed.set(fixed);
        self.queue_resize();
    }

    pub fn set_gaps(&self, between: f64, lines: f64) {
        self.imp().gaps.set((between, lines));
    }

    /// As many columns as leave no card alone under the others.
    pub fn set_even(&self) {
        self.imp().even.set(true);
    }

    /// An item that opens or changes later moves nothing to another column. (After all were put.)
    pub fn set_steady(&self) {
        self.imp().steady.replace(Some(Default::default()));
    }

    /// The pictures are lines of text, which can be flatter (up to this much).
    pub fn set_flat(&self, by: f64) {
        self.imp().flat.set(by);
    }

    pub fn put(&self, w: &impl IsA<gtk::Widget>) {
        w.as_ref().set_parent(self);
        self.imp().items.borrow_mut().push(w.as_ref().clone());
    }

    /// The heading of the cards that follow.
    pub fn put_line(&self, w: &impl IsA<gtk::Widget>) {
        self.put(w);
        self.imp().alone.borrow_mut().push(w.as_ref().clone());
    }

    /// Something under the cards; `more`: how much higher than its least it would like to be.
    pub fn put_below(&self, w: &impl IsA<gtk::Widget>, more: f64) {
        w.as_ref().set_parent(self);
        self.imp().below.replace(Some((w.as_ref().clone(), more)));
    }

    pub fn clear(&self) {
        self.imp().items.take();
        self.imp().alone.take();
        self.imp().below.take();
        while let Some(c) = self.first_child() {
            c.unparent();
        }
    }
}

// --------------------------------------------------------------------------- heading and tabs

/// The heading of a page with tabs: the open part's name, a sentence, a quiet link beside it.
pub struct Head {
    pub root: gtk::Box,
    title: gtk::Label,
    sub: gtk::Label,
    pub link: gtk::Button,
    tabs: adw::WrapBox,
    buttons: RefCell<Vec<gtk::ToggleButton>>,
    /// the whole names, and the short ones
    names: Vec<String>,
    short: RefCell<Vec<String>>,
    /// a tab is lit because the page asked for it, not because it was pressed
    quiet: Cell<bool>,
}

impl Head {
    /// `tabs`: a name and how many things are in it (none: not said).
    pub fn new(tabs: &[(String, Option<usize>)], open: impl Fn(usize) + 'static) -> Rc<Head> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("shelf-head");
        let title = label("", &["shelf-title"]);
        title.set_accessible_role(gtk::AccessibleRole::Heading);
        let sub = label("", &["shelf-sub"]);
        let link = gtk::Button::with_label("");
        link.add_css_class("flat");
        link.add_css_class("more-link");
        // (beside the title, whose words do not change while one chooses: nothing comes after it)
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        title.set_valign(gtk::Align::Baseline);
        link.set_valign(gtk::Align::Baseline);
        link.add_css_class("head-link");
        line.append(&title);
        line.append(&link);
        let row = adw::WrapBox::new();
        row.add_css_class("tabs");
        row.set_accessible_role(gtk::AccessibleRole::TabList);
        root.append(&line);
        root.append(&sub);
        row.set_visible(!tabs.is_empty());
        root.append(&row);
        let h = Rc::new(Head { root, title, sub, link, tabs: row, buttons: RefCell::default(), names: tabs.iter().map(|t| t.0.clone()).collect(), short: RefCell::default(), quiet: Cell::new(false) });
        h.set_link(None);
        let open = Rc::new(open);
        let mut first: Option<gtk::ToggleButton> = None;
        for (i, (name, n)) in tabs.iter().enumerate() {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            b.append(&gtk::Label::new(Some(name)));
            if let Some(n) = n {
                let l = gtk::Label::new(Some(&n.to_string()));
                l.add_css_class("tab-n");
                b.append(&l);
            }
            let t = gtk::ToggleButton::builder().child(&b).build();
            t.add_css_class("tab");
            t.set_accessible_role(gtk::AccessibleRole::Tab);
            t.update_property(&[gtk::accessible::Property::Label(name)]);
            t.set_group(first.as_ref());
            first.get_or_insert_with(|| t.clone());
            let (h2, open) = (Rc::downgrade(&h), open.clone());
            t.connect_toggled(move |t| {
                if t.is_active() && h2.upgrade().is_some_and(|h| !h.quiet.get()) {
                    open(i);
                }
            });
            h.tabs.append(&t);
            h.buttons.borrow_mut().push(t);
        }
        h
    }

    /// The strip under the search: only the tabs. `short`: their names where the whole ones have no
    /// room ([`Head::one_line`]).
    pub fn strip(&self, short: Vec<String>) {
        self.short.replace(short);
        for w in [self.link.parent(), Some(self.sub.clone().upcast())].into_iter().flatten() {
            w.set_visible(false);
        }
    }

    /// All tabs on one line of this width: with the short names when the whole ones do not fit. Each
    /// is as wide as it is when it is the open one, so that its neighbours stay where they are.
    pub fn one_line(&self, width: i32) {
        let all = |names: &[String]| -> i32 {
            self.buttons.borrow().iter().zip(names).zip(&self.names).map(|((b, n), whole)| {
                if let Some(l) = b.child().and_then(|c| c.first_child()).and_downcast::<gtk::Label>() {
                    let p = l.create_pango_layout(Some(n));
                    let a = gtk::pango::AttrList::new();
                    a.insert(gtk::pango::AttrInt::new_weight(gtk::pango::Weight::Semibold));
                    p.set_attributes(Some(&a));
                    if l.label() != n.as_str() {
                        l.set_label(n);
                    }
                    if l.width_request() != p.pixel_size().0 {
                        l.set_width_request(p.pixel_size().0);
                    }
                }
                b.set_tooltip_text((n != whole).then_some(whole.as_str()));
                b.measure(gtk::Orientation::Horizontal, -1).1
            }).sum()
        };
        if all(&self.names) > width && self.short.borrow().len() == self.names.len() {
            all(&self.short.borrow());
        }
    }

    pub fn say(&self, title: &str, sub: &str) {
        if self.title.label() != title {
            // (another part: the link beside it is a new one)
            self.link.set_size_request(-1, -1);
            self.link.set_label("");
        }
        self.title.set_label(title);
        self.sub.set_label(sub);
        self.sub.set_visible(!sub.is_empty());
    }

    pub fn set_link(&self, text: Option<&str>) {
        // (not there, but its room is: it stands on one line with the title)
        let on = text.is_some();
        self.link.set_opacity(if on { 1.0 } else { 0.0 });
        self.link.set_sensitive(on);
        self.link.update_state(&[gtk::accessible::State::Hidden(!on)]);
        if let Some(t) = text {
            self.link_room(t);
        }
    }

    /// The link's words, as wide as they were (3 is narrower than 4). Without [`Head::set_link`] it
    /// is only their room: for a link that is known a moment later.
    pub fn link_room(&self, t: &str) {
        if self.link.label().as_deref() == Some(t) {
            return;
        }
        let had = if self.link.label().is_some_and(|l| !l.is_empty()) { self.link.measure(gtk::Orientation::Horizontal, -1).1 } else { -1 };
        self.link.set_label(t);
        self.link.set_size_request(had, -1);
        if let Some(l) = self.link.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
    }

    /// How many choices wait in a tab (0: nothing is said, its room stays).
    pub fn count(&self, i: usize, n: usize) {
        let buttons = self.buttons.borrow();
        let Some(l) = buttons.get(i).and_then(|b| b.child()).and_then(|c| c.last_child()).and_downcast::<gtk::Label>() else { return };
        l.set_label(&n.to_string());
        l.set_opacity(if n > 0 { 1.0 } else { 0.0 });
        l.add_css_class("waiting");
        let what = if n > 0 { crate::i18n::trn("wait.changes", n, &[]) } else { String::new() };
        buttons[i].update_property(&[gtk::accessible::Property::Description(&what)]);
    }

    /// Light a tab without opening it.
    pub fn light(&self, i: usize) {
        self.quiet.set(true);
        if let Some(b) = self.buttons.borrow().get(i) {
            b.set_active(true);
        }
        self.quiet.set(false);
    }
}

/// A page with a heading and a shelf that scrolls under it.
pub fn page(head: &gtk::Box, body: &impl IsA<gtk::Widget>) -> gtk::Box {
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(body).vexpand(true).build();
    sc.add_css_class("shelf-in");
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("pg");
    b.append(head);
    b.append(&sc);
    b
}

/// Show `w`, which lies in a page of [`page`], without asking for more scrolling than needed.
pub fn show(w: &impl IsA<gtk::Widget>) {
    let w = w.as_ref().clone();
    glib::idle_add_local_once(move || {
        let Some(vp) = w.ancestor(gtk::Viewport::static_type()).and_downcast::<gtk::Viewport>() else { return };
        vp.scroll_to(&w, None);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_card_is_left_alone() {
        assert_eq!(super::even(4, &(3..=4)), 4);
        assert_eq!(super::even(5, &(4..=4)), 3);
        assert_eq!(super::even(5, &(3..=4)), 3);
        assert_eq!(super::even(4, &(5..=7)), 4);
        assert_eq!(super::even(6, &(3..=4)), 3);
        assert_eq!(super::even(3, &(2..=2)), 2);
        assert_eq!(super::even(1, &(3..=4)), 1);
    }

    #[test]
    fn small_groups_share_a_line() {
        let (h, o) = (true, false);
        // 3 + 2 cards in six columns, then 6, then 2: two lines for each block
        let l = places(&[h, o, o, o, h, o, o, h, o, o, o, o, o, o, h, o, o], 6);
        assert_eq!(l.len(), 6);
        assert_eq!(l[0], [(0, 0, 0, 3), (4, 3, 1, 3)]);
        assert_eq!(l[1].iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(), [(1, 0), (2, 1), (3, 2), (5, 3), (6, 4)]);
        // cards without a heading, line by line
        assert_eq!(places(&[o; 5], 2).iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1]);
        // a group that is longer than a line stays alone
        assert_eq!(places(&[h, o, o, o, h, o], 2).len(), 5);
    }

    #[test]
    fn from_comfortable_to_readable() {
        assert_eq!(counts(1000, 10, 240, 137), 4..=6);
        // a narrow page still has one column
        assert_eq!(counts(100, 10, 240, 137), 1..=1);
    }
}
