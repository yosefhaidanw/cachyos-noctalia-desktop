//! The Tab key, for the whole window: it goes through what is there in the order it was put there, in
//! both languages.
//!
//! GTK 4.24 (gtkwidgetfocus.c, `gtk_widget_focus_sort`) sorts what stands side by side from left to
//! right whatever the language, and by height on the screen before that: in Arabic Tab began at the
//! far end of a line and left out what stood before it. The window asks here instead ([`listen`]), so
//! no page has to know of it. Widgets with a way of their own (a text, a group of choices, a menu)
//! keep it.
use adw::prelude::*;
use gtk::DirectionType::{TabBackward, TabForward};
use gtk::graphene;

/// Answer Tab for this window and the dialogs in it.
pub fn listen(win: &gtk::ApplicationWindow) {
    win.connect_local("move-focus", false, |v| {
        let (win, d) = (v[0].get::<gtk::ApplicationWindow>().ok()?, v[1].get::<gtk::DirectionType>().ok()?);
        if matches!(d, TabForward | TabBackward) {
            win.stop_signal_emission_by_name("move-focus");
            press(&win, d);
        }
        None
    });
}

fn press(win: &gtk::ApplicationWindow, d: gtk::DirectionType) {
    let focus = gtk::prelude::GtkWindowExt::focus(win);
    // (a dialog keeps the keyboard until it is closed)
    let dialog = focus.as_ref().and_then(|f| f.ancestor(adw::Dialog::static_type()));
    let Some(root) = dialog.or_else(|| win.child()) else { return };
    if step(&root, d) {
        return;
    }
    // round to the other end
    gtk::prelude::GtkWindowExt::set_focus(win, gtk::Widget::NONE);
    if !step(&root, d) {
        gtk::prelude::GtkWindowExt::set_focus(win, focus.as_ref());
    }
}

/// The next (or the one before) in `w`: from what has the keyboard in it, else from its beginning.
/// False: there is no further one. To be used instead of `child_focus`.
pub fn step(w: &gtk::Widget, d: gtk::DirectionType) -> bool {
    if !there(w) || !w.is_sensitive() || !w.can_focus() {
        return false;
    }
    if let Some(l) = w.downcast_ref::<gtk::ListBox>() {
        return list(l, d);
    }
    if let Some(r) = w.downcast_ref::<gtk::ListBoxRow>() {
        return row(r, d);
    }
    // (GTK asks for the keyboard inside a closed one too, which stands in no window)
    if w.downcast_ref::<gtk::Expander>().is_some_and(|e| !e.is_expanded()) {
        return !w.is_focus() && w.grab_focus();
    }
    if by_itself(w) {
        return w.child_focus(d);
    }
    // (a scrolled page without anything to press takes the keyboard itself, to be scrolled)
    let empty = w.is::<gtk::ScrolledWindow>() && w.is_focusable() && w.focus_child().is_none() && !w.is_focus();
    inside(w, d) || empty && w.grab_focus()
}

/// (a new page may be asked before it is on the screen)
fn there(w: &gtk::Widget) -> bool {
    w.is_visible() && w.is_child_visible()
}

/// Has it a way of its own?
fn by_itself(w: &gtk::Widget) -> bool {
    w.is_focusable() && !w.is::<gtk::ScrolledWindow>()
        || w.is::<gtk::Editable>()
        || w.is::<gtk::FlowBox>()
        || w.is::<gtk::GridView>()
        || w.is::<gtk::ListView>()
        || w.is::<gtk::DropDown>()
        || w.is::<gtk::MenuButton>()
        || w.is::<gtk::Popover>()
        || w.is::<adw::ToggleGroup>()
        || w.is::<crate::shelf::Shelf>()
        || w.is::<crate::stage::Stage>()
}

fn inside(w: &gtk::Widget, d: gtk::DirectionType) -> bool {
    let mut kids: Vec<gtk::Widget> = std::iter::successors(w.first_child(), |c| c.next_sibling()).filter(there).collect();
    if !ordered(w) {
        // (a bar at the top may be the last that was put in)
        let at = |c: &gtk::Widget| c.compute_point(w, &graphene::Point::new(0.0, 0.0)).map_or(0, |p| p.y() as i32);
        kids.sort_by_cached_key(at);
    }
    // (what lies along the window's top is laid on last, and is the first there is)
    if w.has_css_class("app-ground") {
        kids.sort_by_key(|c| c.valign() != gtk::Align::Start);
    }
    if d == TabBackward {
        kids.reverse();
    }
    let from = w.focus_child().and_then(|f| kids.iter().position(|c| *c == f)).unwrap_or(0);
    kids.iter().skip(from).any(|c| step(c, d))
}

/// Its children are in the order they are read in.
fn ordered(w: &gtk::Widget) -> bool {
    !w.is::<adw::ToolbarView>() && !w.is::<gtk::Grid>()
}

/// Through the rows; those that are for the arrows only count as one. The row comes first, then what
/// is in it, as GTK has it.
fn list(l: &gtk::ListBox, d: gtk::DirectionType) -> bool {
    let mut rows: Vec<gtk::ListBoxRow> = std::iter::successors(l.first_child(), |c| c.next_sibling()).filter(there).filter_map(|c| c.downcast().ok()).collect();
    if d == TabBackward {
        rows.reverse();
    }
    let at = |r: &gtk::ListBoxRow| rows.iter().position(|x| x == r);
    if let Some(i) = l.focus_child().and_downcast::<gtk::ListBoxRow>().as_ref().and_then(at) {
        return row(&rows[i], d) || l.property::<gtk::ListTabBehavior>("tab-behavior") == gtk::ListTabBehavior::All && rows[i + 1..].iter().any(|r| step(r.upcast_ref(), d));
    }
    let from = l.selected_row().as_ref().and_then(at).unwrap_or(0);
    rows.iter().skip(from).any(|r| step(r.upcast_ref(), d))
}

fn row(r: &gtk::ListBoxRow, d: gtk::DirectionType) -> bool {
    let kids = || r.child().is_some_and(|c| step(&c, d));
    if r.focus_child().is_some() {
        return kids() || d == TabBackward && r.is_focusable() && r.grab_focus();
    }
    if r.is_focus() {
        return d == TabForward && kids();
    }
    r.is_focusable() && r.grab_focus() || kids()
}
