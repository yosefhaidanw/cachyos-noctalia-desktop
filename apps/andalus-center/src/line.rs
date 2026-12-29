//! Things side by side, for the keyboard too: Tab goes through them in their order.
//!
//! GTK 4.24 (gtkwidgetfocus.c, `gtk_widget_focus_sort`) sorts the children of a horizontal box from
//! left to right whatever the language: in Arabic Tab began at the far end of every line, with the
//! choices before the list they belong to. Where two or more parts of a line can have the keyboard,
//! the line is one of these.
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

/// Tab through the children of `w` in their order; none: it is another key's step, GTK does it.
pub fn through(w: &gtk::Widget, d: gtk::DirectionType) -> Option<bool> {
    let mut kids: Vec<gtk::Widget> = std::iter::successors(w.first_child(), |c| c.next_sibling()).filter(|c| c.is_mapped() && c.is_sensitive()).collect();
    match d {
        gtk::DirectionType::TabForward => {}
        gtk::DirectionType::TabBackward => kids.reverse(),
        _ => return None,
    }
    let from = w.focus_child().and_then(|f| kids.iter().position(|c| *c == f)).unwrap_or(0);
    Some(kids[from..].iter().any(|c| c.child_focus(d)))
}

mod imp {
    use super::*;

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
            through(self.obj().upcast_ref(), d).unwrap_or_else(|| self.parent_focus(d))
        }
    }
}

glib::wrapper! {
    pub struct Line(ObjectSubclass<imp::Line>) @extends gtk::Box, gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

/// A horizontal box.
pub fn line(space: i32) -> gtk::Box {
    glib::Object::builder::<Line>().property("orientation", gtk::Orientation::Horizontal).property("spacing", space).build().upcast()
}
