//! Which settings may work at once, and doing them (`kit::setting_row` asks). For now none does: all
//! of them wait for the review.
use crate::studio::Studio;
use std::rc::Rc;

/// May this setting be turned on or off at once: no password, nothing to fetch, nothing removed,
/// every step plain and undoable?
pub fn can_be_now(_st: &Studio, _id: &str) -> bool {
    false
}

/// Turn these on or off: at once, with an Undo. (Now: they are chosen and wait.)
pub fn do_now(st: &Rc<Studio>, ids: &[String], on: bool) {
    {
        let mut w = st.waiting.borrow_mut();
        for id in ids {
            if on {
                w.tweaks.insert(id.clone());
            } else {
                w.tweaks.remove(id);
            }
        }
    }
    st.set_sill(true);
    st.show_waiting();
}
