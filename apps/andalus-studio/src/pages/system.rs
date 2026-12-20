//! 7. System: tweaks by category with risk badges and their current state.
use super::tweakrow::{self, RowMode};
use crate::i18n::tr;
use crate::studio::Studio;
use crate::widgets;
use std::rc::Rc;
use gtk::prelude::*;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page("preferences-system-symbolic", tr("sys.title"), tr("sys.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let tws = ctx.system_tweaks();
        if tws.is_empty() {
            body.append(&widgets::label(tr("sys.none"), &["dim"]));
            return;
        }
        tweakrow::grouped(st, ctx, body, &tws, RowMode::Choose, Rc::new(|| {}));
    });
    sc.upcast()
}
