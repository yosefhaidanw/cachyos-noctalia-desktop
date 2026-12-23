//! Small layouts that follow the window: [`Cols`], a page's sections in as many columns as fit,
//! [`Duo`], a column with the machine beside it, and [`Foot`], the line under the machine.
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// The column beside the machine, and in a window narrower than [`NARROW`].
pub const COL: i32 = 424;
pub const COL_SMALL: i32 = 330;
/// Windows below this width get the small column (the window's width, rail included).
pub const NARROW: i32 = 1250;
/// Windows from this width on get the large column (and the class "wide": larger letters, tiles).
pub const COL_WIDE: i32 = 540;
pub const WIDE: i32 = 1800;

/// The space between two columns.
const GAP: i32 = 36;

/// The column of each of these heights when they go into `n` columns in their order: the tallest
/// column as short as possible, no column left empty while there is something to put in it.
fn even(heights: &[i32], n: usize, gap: i32) -> Vec<usize> {
    let fill = |cap: i32| {
        let (mut out, mut col, mut at) = (vec![], 0, 0);
        for (i, h) in heights.iter().enumerate() {
            let next = if at == 0 { *h } else { at + gap + h };
            // (the last ones get a column each rather than leave one empty)
            let short = col > 0 || i > 0;
            if at > 0 && short && (next > cap || heights.len() - i < n - col) && col + 1 < n {
                col += 1;
                at = *h;
            } else {
                at = next;
            }
            out.push((col, at));
        }
        out
    };
    let tallest = |v: &[(usize, i32)]| v.iter().map(|x| x.1).max().unwrap_or(0);
    let (mut lo, mut hi) = (heights.iter().copied().max().unwrap_or(0), heights.iter().sum::<i32>() + gap * heights.len() as i32);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if tallest(&fill(mid)) <= mid { hi = mid } else { lo = mid + 1 }
    }
    fill(hi).into_iter().map(|x| x.0).collect()
}

mod imp {
    use super::*;

    /// Which children were there, and the column of each.
    type Places = (Vec<bool>, Vec<usize>);

    #[derive(Default)]
    pub struct Cols {
        /// a column's smallest width, the most columns, the space between two children
        pub min: Cell<i32>,
        pub most: Cell<i32>,
        pub row: Cell<i32>,
        /// One long list in parts ([`super::split`]): the line between two parts of a column.
        pub list: Cell<bool>,
        /// The places by number of columns. Kept while the same children are there: a row that
        /// opens must not send the sections below it to another column.
        kept: RefCell<HashMap<i32, Places>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Cols {
        const NAME: &'static str = "AndalusCols";
        type Type = super::Cols;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Cols {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl Cols {
        fn kids(&self) -> Vec<gtk::Widget> {
            std::iter::successors(self.obj().first_child(), |c| c.next_sibling()).collect()
        }

        /// (columns, width of one, each child with its height and column; a child without height
        /// takes no place)
        fn plan(&self, w: i32) -> (i32, i32, Vec<(gtk::Widget, i32, usize)>) {
            let kids = self.kids();
            let there = kids.iter().filter(|c| c.is_visible()).count() as i32;
            // one section alone keeps a column's width: a row's button stays near its text
            let n = ((w + GAP) / (self.min.get() + GAP)).clamp(1, self.most.get().max(1)).min(there.max(2));
            let cw = (w - GAP * (n - 1)) / n;
            let hs: Vec<i32> = kids.iter().map(|c| if c.is_visible() { c.measure(gtk::Orientation::Vertical, cw).1 } else { 0 }).collect();
            let shown: Vec<bool> = hs.iter().map(|h| *h > 0).collect();
            let mut kept = self.kept.borrow_mut();
            let e = kept.entry(n).or_default();
            if e.0 != shown {
                let some: Vec<i32> = hs.iter().copied().filter(|h| *h > 0).collect();
                let mut at = even(&some, n as usize, self.row.get()).into_iter();
                *e = (shown.clone(), shown.iter().map(|s| if *s { at.next().unwrap_or(0) } else { 0 }).collect());
            }
            let v = kids.into_iter().zip(hs).zip(&e.1).map(|((c, h), col)| (c, h, *col)).collect();
            (n, cw, v)
        }

        fn heights(&self, n: i32, v: &[(gtk::Widget, i32, usize)]) -> i32 {
            let mut at = vec![0; n as usize];
            for (_, h, col) in v.iter().filter(|x| x.1 > 0) {
                at[*col] += h + if at[*col] > 0 { self.row.get() } else { 0 };
            }
            at.into_iter().max().unwrap_or(0)
        }
    }

    impl WidgetImpl for Cols {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, o: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if o == gtk::Orientation::Horizontal {
                let m = self.kids().iter().filter(|c| c.is_visible()).map(|c| c.measure(o, -1)).fold((0, 0), |a, m| (a.0.max(m.0), a.1.max(m.1)));
                return (m.0, m.1, -1, -1);
            }
            let w = if for_size < 0 { self.measure(gtk::Orientation::Horizontal, -1).1 } else { for_size };
            let (n, _, v) = self.plan(w);
            let h = self.heights(n, &v);
            (h, h, -1, -1)
        }

        fn size_allocate(&self, w: i32, _: i32, _: i32) {
            let (n, cw, v) = self.plan(w);
            let rtl = self.obj().direction() == gtk::TextDirection::Rtl;
            let mut at = vec![0; n as usize];
            let mut seams = vec![];
            for (i, (c, h, col)) in v.iter().enumerate() {
                c.set_child_visible(*h > 0);
                if *h == 0 {
                    continue;
                }
                let x = *col as i32 * (cw + GAP);
                let y = if at[*col] > 0 { at[*col] + self.row.get() } else { 0 };
                c.size_allocate(&gtk::Allocation::new(if rtl { w - cw - x } else { x }, y, cw, *h), -1);
                at[*col] = y + h;
                seams.push((c, v[i + 1..].iter().any(|x| x.1 > 0 && x.2 == *col)));
            }
            if self.list.get() {
                // the class changes a colour only; not while the sizes are being given
                let todo: Vec<(glib::WeakRef<gtk::Widget>, bool)> = seams.into_iter().filter(|(c, s)| c.has_css_class("seam") != *s).map(|(c, s)| (c.downgrade(), s)).collect();
                if !todo.is_empty() {
                    glib::idle_add_local_once(move || {
                        for (c, s) in todo {
                            if let Some(c) = c.upgrade() {
                                if s { c.add_css_class("seam") } else { c.remove_css_class("seam") }
                            }
                        }
                    });
                }
            }
        }

        /// Tab goes down one column, then down the next (GTK would go by height on the screen).
        fn focus(&self, d: gtk::DirectionType) -> bool {
            let mut kids: Vec<gtk::Widget> = self.kids().into_iter().filter(|c| c.is_visible() && c.is_child_visible()).collect();
            match d {
                gtk::DirectionType::TabForward => {}
                gtk::DirectionType::TabBackward => kids.reverse(),
                _ => return self.parent_focus(d),
            }
            let from = self.obj().focus_child().and_then(|f| kids.iter().position(|c| *c == f)).unwrap_or(0);
            kids[from.min(kids.len())..].iter().any(|c| c.child_focus(d))
        }
    }

    /// The line under the machine: the mode switch in the middle (the wide one or the tight one,
    /// whichever fits) and a link at the end, left out where there is no room beside the switch.
    #[derive(Default)]
    pub struct Foot {}

    #[glib::object_subclass]
    impl ObjectSubclass for Foot {
        const NAME: &'static str = "AndalusFoot";
        type Type = super::Foot;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Foot {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Foot {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let kids: Vec<gtk::Widget> = std::iter::successors(self.obj().first_child(), |c| c.next_sibling()).collect();
            let m: Vec<(i32, i32, i32, i32)> = kids.iter().map(|c| c.measure(o, -1)).collect();
            if o == gtk::Orientation::Horizontal {
                // as narrow as the tight switch, as wide as the first
                (m.get(1).map_or(0, |x| x.0), m.first().map_or(0, |x| x.1), -1, -1)
            } else {
                let h = m.iter().map(|x| x.1).max().unwrap_or(0);
                (h, h, -1, -1)
            }
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let o = self.obj();
            let Some(wide) = o.first_child() else { return };
            let Some(tight) = wide.next_sibling() else { return };
            // (a hidden switch measures nothing: the link has the line to itself)
            let (ww, tw) = (wide.measure(gtk::Orientation::Horizontal, -1).1, tight.measure(gtk::Orientation::Horizontal, -1).1);
            let use_wide = ww <= w;
            let cw = if use_wide { ww } else { tw };
            for (c, cw, on) in [(&wide, ww, use_wide), (&tight, tw, !use_wide)] {
                c.set_child_visible(on);
                let ch = c.measure(gtk::Orientation::Vertical, cw).1.min(h);
                c.size_allocate(&gtk::Allocation::new((w - cw) / 2, (h - ch) / 2, cw, ch), -1);
            }
            if let Some(l) = tight.next_sibling() {
                let lw = l.measure(gtk::Orientation::Horizontal, -1).1;
                let lh = l.measure(gtk::Orientation::Vertical, lw).1.min(h);
                l.set_child_visible(lw + 8 <= if cw > 0 { (w - cw) / 2 } else { w });
                let x = if o.direction() == gtk::TextDirection::Rtl { 0 } else { (w - lw).max(0) };
                l.size_allocate(&gtk::Allocation::new(x, (h - lh) / 2, lw, lh), -1);
            }
        }
    }

    #[derive(Default)]
    pub struct Duo {}

    #[glib::object_subclass]
    impl ObjectSubclass for Duo {
        const NAME: &'static str = "AndalusDuo";
        type Type = super::Duo;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Duo {
        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for Duo {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let kids: Vec<gtk::Widget> = std::iter::successors(self.obj().first_child(), |c| c.next_sibling()).collect();
            let m: Vec<(i32, i32, i32, i32)> = kids.iter().map(|c| c.measure(o, -1)).collect();
            let get = |i: usize| m.get(i).map_or((0, 0), |x| (x.0, x.1));
            if o == gtk::Orientation::Horizontal {
                (COL_SMALL + get(1).0, COL + get(1).1, -1, -1)
            } else {
                (get(0).0.max(get(1).0), get(0).1.max(get(1).1), -1, -1)
            }
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let o = self.obj();
            let Some(side) = o.first_child() else { return };
            let win = o.root().map_or(w, |r| r.width());
            let col = if win < NARROW { COL_SMALL } else if win < WIDE { COL } else { COL_WIDE };
            let rtl = o.direction() == gtk::TextDirection::Rtl;
            side.measure(gtk::Orientation::Horizontal, -1);
            side.size_allocate(&gtk::Allocation::new(if rtl { w - col } else { 0 }, 0, col, h), -1);
            if let Some(stage) = side.next_sibling() {
                stage.measure(gtk::Orientation::Horizontal, -1);
                stage.size_allocate(&gtk::Allocation::new(if rtl { 0 } else { col }, 0, (w - col).max(0), h), -1);
            }
        }
    }
}

glib::wrapper! {
    pub struct Cols(ObjectSubclass<imp::Cols>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Cols {
    /// A page's sections, one under the other; in a wide window side by side.
    pub fn new() -> Cols {
        Cols::with(600, 4, 24)
    }

    fn with(min: i32, most: i32, row: i32) -> Cols {
        let o: Cols = glib::Object::new();
        o.imp().min.set(min);
        o.imp().most.set(most);
        o.imp().row.set(row);
        o
    }

    /// `child` alone, a column wide.
    pub fn of(child: &impl IsA<gtk::Widget>) -> Cols {
        let o = Cols::new();
        o.append(child);
        o
    }

    pub fn append(&self, child: &impl IsA<gtk::Widget>) {
        child.as_ref().set_parent(self);
    }

    pub fn clear(&self) {
        while let Some(c) = self.first_child() {
            c.unparent();
        }
    }
}

/// A long list in parts, which go side by side in a wide window; it looks and works like one list
/// (the arrow keys go from part to part, and `list` still hears which row was activated).
pub fn split(list: &gtk::ListBox) -> Cols {
    let cols = Cols::with(600, 4, 0);
    cols.imp().list.set(true);
    let mut rows = vec![];
    while let Some(r) = list.row_at_index(0) {
        list.remove(&r);
        rows.push(r);
    }
    if rows.len() <= 4 {
        // two and two, not two, one and one
        cols.imp().most.set(2);
    }
    for some in rows.chunks(rows.len().div_ceil(12).max(1)) {
        let p = crate::widgets::boxed_list();
        p.add_css_class("part");
        for r in some {
            p.append(r);
        }
        let all = list.clone();
        p.connect_row_activated(move |_, r| all.emit_by_name::<()>("row-activated", &[r]));
        p.connect_keynav_failed(|p, d| {
            let next = |w: &gtk::Widget| if d == gtk::DirectionType::Down { w.next_sibling() } else { w.prev_sibling() };
            if !matches!(d, gtk::DirectionType::Down | gtk::DirectionType::Up) {
                return glib::Propagation::Proceed;
            }
            let mut at = next(p.upcast_ref());
            while let Some(w) = at {
                let mut row = if d == gtk::DirectionType::Down { w.first_child() } else { w.last_child() };
                while let Some(r) = row {
                    if r.is_visible() && r.grab_focus() {
                        return glib::Propagation::Stop;
                    }
                    row = next(&r);
                }
                at = next(&w);
            }
            glib::Propagation::Proceed
        });
        cols.append(&p);
    }
    cols
}

glib::wrapper! {
    pub struct Duo(ObjectSubclass<imp::Duo>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Duo {
    pub fn new(side: &impl IsA<gtk::Widget>, stage: &impl IsA<gtk::Widget>) -> Duo {
        let o: Duo = glib::Object::new();
        side.as_ref().set_parent(&o);
        stage.as_ref().set_parent(&o);
        o.set_overflow(gtk::Overflow::Hidden);
        o
    }
}

glib::wrapper! {
    pub struct Foot(ObjectSubclass<imp::Foot>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Foot {
    pub fn new(wide: &impl IsA<gtk::Widget>, tight: &impl IsA<gtk::Widget>, end: Option<&gtk::Widget>) -> Foot {
        let o: Foot = glib::Object::new();
        wide.as_ref().set_parent(&o);
        tight.as_ref().set_parent(&o);
        if let Some(e) = end {
            e.set_parent(&o);
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::even;

    #[test]
    fn sections_fill_the_columns_evenly_and_in_order() {
        assert_eq!(even(&[100, 100, 100, 100], 2, 10), [0, 0, 1, 1]);
        assert_eq!(even(&[400, 100, 100, 100], 2, 10), [0, 1, 1, 1]);
        assert_eq!(even(&[100, 100, 100, 400], 2, 10), [0, 0, 0, 1]);
        // no column stays empty while a section could go there
        assert_eq!(even(&[400, 10, 10], 3, 0), [0, 1, 2]);
        assert_eq!(even(&[10, 10, 400], 3, 0), [0, 1, 2]);
        assert_eq!(even(&[50, 60], 1, 10), [0, 0]);
        assert_eq!(even(&[50], 3, 10), [0]);
        assert!(even(&[], 2, 10).is_empty());
    }
}
