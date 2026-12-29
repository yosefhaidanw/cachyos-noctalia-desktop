//! Small layouts that follow the window: [`Cols`], a page's sections in as many columns as fit,
//! [`Duo`], a column with the machine beside it, and [`Foot`], the line under the machine.
use crate::theme::px;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;


/// The space between two columns.
fn gap() -> i32 {
    px(36)
}

/// Tab through the children of `o` in their order. (GTK goes by where they stand, and in Arabic
/// from the left where two stand side by side.) None: another key, GTK's to answer.
pub fn in_order(o: &impl IsA<gtk::Widget>, d: gtk::DirectionType) -> Option<bool> {
    let mut kids: Vec<gtk::Widget> = std::iter::successors(o.first_child(), |c| c.next_sibling()).filter(|c| c.is_visible() && c.is_child_visible()).collect();
    match d {
        gtk::DirectionType::TabForward => {}
        gtk::DirectionType::TabBackward => kids.reverse(),
        _ => return None,
    }
    let from = o.focus_child().and_then(|f| kids.iter().position(|c| *c == f)).unwrap_or(0);
    Some(kids[from.min(kids.len())..].iter().any(|c| c.child_focus(d)))
}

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
            let n = ((w + gap()) / (px(self.min.get()) + gap())).clamp(1, self.most.get().max(1)).min(there.max(2));
            let cw = (w - gap() * (n - 1)) / n;
            let hs: Vec<i32> = kids.iter().map(|c| if c.is_visible() { c.measure(gtk::Orientation::Vertical, cw).1 } else { 0 }).collect();
            let shown: Vec<bool> = hs.iter().map(|h| *h > 0).collect();
            let mut kept = self.kept.borrow_mut();
            let e = kept.entry(n).or_default();
            if e.0 != shown {
                let some: Vec<i32> = hs.iter().copied().filter(|h| *h > 0).collect();
                let mut at = even(&some, n as usize, px(self.row.get())).into_iter();
                *e = (shown.clone(), shown.iter().map(|s| if *s { at.next().unwrap_or(0) } else { 0 }).collect());
            }
            let v = kids.into_iter().zip(hs).zip(&e.1).map(|((c, h), col)| (c, h, *col)).collect();
            (n, cw, v)
        }

        fn heights(&self, n: i32, v: &[(gtk::Widget, i32, usize)]) -> i32 {
            let mut at = vec![0; n as usize];
            for (_, h, col) in v.iter().filter(|x| x.1 > 0) {
                at[*col] += h + if at[*col] > 0 { px(self.row.get()) } else { 0 };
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
            for (c, h, col) in &v {
                c.set_child_visible(*h > 0);
                if *h == 0 {
                    continue;
                }
                let x = *col as i32 * (cw + gap());
                let y = if at[*col] > 0 { at[*col] + px(self.row.get()) } else { 0 };
                c.size_allocate(&gtk::Allocation::new(if rtl { w - cw - x } else { x }, y, cw, *h), -1);
                at[*col] = y + h;
            }
        }

        /// Tab goes down one column, then down the next (GTK would go by height on the screen).
        fn focus(&self, d: gtk::DirectionType) -> bool {
            super::in_order(&*self.obj(), d).unwrap_or_else(|| self.parent_focus(d))
        }
    }

    /// A line of things side by side, for Tab in their order.
    #[derive(Default)]
    pub struct Line;

    #[glib::object_subclass]
    impl ObjectSubclass for Line {
        const NAME: &'static str = "AndalusLine";
        type Type = super::Line;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for Line {}
    impl BoxImpl for Line {}
    impl WidgetImpl for Line {
        fn focus(&self, d: gtk::DirectionType) -> bool {
            super::in_order(&*self.obj(), d).unwrap_or_else(|| self.parent_focus(d))
        }
    }
}

glib::wrapper! {
    pub struct Line(ObjectSubclass<imp::Line>) @extends gtk::Box, gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Line {
    pub fn new() -> Line {
        glib::Object::new()
    }
}

glib::wrapper! {
    pub struct Cols(ObjectSubclass<imp::Cols>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Cols {
    /// A page's sections, one under the other; in a wide window side by side.
    pub fn new() -> Cols {
        Cols::with(540, 4, 24)
    }

    /// (a column's least width, the most columns, the space between two children; old pixels)
    pub fn with(min: i32, most: i32, row: i32) -> Cols {
        let o: Cols = glib::Object::new();
        o.imp().min.set(min);
        o.imp().most.set(most);
        o.imp().row.set(row);
        o
    }

    /// Another least width of a column.
    pub fn least(&self, min: i32) {
        if self.imp().min.replace(min) != min {
            self.queue_resize();
        }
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
