//! A setting of ours as a row. Whether it works at once or waits for the review is not the page's
//! to say: it follows from the setting itself and from what is installed (crate::now).
use super::{switch_row, tick_row, Choice, Row, Sign, Stand, SwitchRow, TickRow};
use crate::engine::{Ctx, Level, TState};
use crate::i18n::{tr, trf};
use crate::studio::{Mode, Studio};
use crate::widgets::{self, ltr};
use gtk::prelude::*;
use std::rc::{Rc, Weak};

enum Form {
    Now(SwitchRow),
    Later(TickRow),
}

/// The row of one setting: a switch, or a tick box.
#[derive(Clone)]
pub struct NowOrLater(Rc<In>);

struct In {
    st: Weak<Studio>,
    id: String,
    form: Form,
}

/// The row for the setting `id` (none: there is no such setting). Call it once the context is
/// there (`st.fill_when_ready`), and [`NowOrLater::sync`] when what waits was dropped or carried out.
pub fn setting_row(st: &Rc<Studio>, id: &str) -> Option<NowOrLater> {
    let ctx = st.ctx.borrow().clone()?;
    let t = ctx.tweak(id)?;
    let lang = crate::i18n::lang();
    let (name, what) = (t.name_in(lang).to_string(), crate::visual::short(t));
    let sign = Sign::Glyph(sign_of(t));
    let form = if crate::now::can_be_now(st, id) {
        Form::Now(switch_row(sign, &name, &what, false))
    } else {
        let r = tick_row(sign, &name, &what, Stand::Off);
        if crate::pages::tweaks::is_once(id) {
            r.words(tr("kit.not_done"), tr("kit.will_do"), tr("kit.done"));
            r.off_word(tr("kit.undo"));
        }
        Form::Later(r)
    };
    let r = NowOrLater(Rc::new(In { st: Rc::downgrade(st), id: id.into(), form }));
    // (the row's own functions hold it weakly: the page holds the row)
    let ids = [id.to_string()];
    let w = Rc::downgrade(st);
    match &r.0.form {
        Form::Now(s) => s.on_change(move |on| {
            if let Some(st) = w.upgrade() {
                crate::now::do_now(&st, &ids, on);
            }
        }),
        Form::Later(t) => {
            let w2 = w.clone();
            t.on_choose(move |on| {
                if let Some(st) = w.upgrade() {
                    if on { st.waiting.borrow_mut().tweaks.insert(ids[0].clone()) } else { st.waiting.borrow_mut().tweaks.remove(&ids[0]) };
                    st.set_sill(true);
                    st.show_waiting();
                }
            });
            let id = id.to_string();
            t.on_off(move || {
                if let Some(st) = w2.upgrade() {
                    crate::pages::tweaks::turn_off(&st, &id);
                }
            });
        }
    }
    r.row().set_widget_name(&super::at_name(id));
    let (w, id2) = (Rc::downgrade(st), id.to_string());
    r.row().info(move || {
        if let Some(st) = w.upgrade() {
            about(&st, &id2);
        }
    });
    // (after a failure or an Undo it goes back by itself)
    let me = Rc::downgrade(&r.0);
    crate::now::listen(st, r.row(), move || {
        if let Some(r) = me.upgrade() {
            NowOrLater(r).sync();
        }
    });
    r.sync();
    Some(r)
}

/// What [`setting_choice`] gives back; `sync` after what waits was dropped.
#[derive(Clone)]
pub struct SettingChoice {
    pub choice: Rc<Choice>,
    follow: Rc<dyn Fn()>,
}

impl SettingChoice {
    pub fn sync(&self) {
        (self.follow)();
    }
}

/// One of several settings of ours (segments, radio rows, a list whose ids are the settings'):
/// what works at once is done, the others wait for the review. It follows by itself after a failure
/// or an Undo. The page holds what comes back.
pub fn setting_choice(st: &Rc<Studio>, c: Choice, ids: &[&str]) -> SettingChoice {
    let c = Rc::new(c);
    let ids: Rc<[String]> = ids.iter().map(|s| s.to_string()).collect();
    let w = Rc::downgrade(st);
    c.on_change(move |id| {
        let Some(st) = w.upgrade() else { return };
        if crate::now::can_be_now(&st, id) {
            crate::now::do_now(&st, &[id.to_string()], true);
        } else if let Some(c) = st.ctx.borrow().as_ref().and_then(|x| x.tweak(id)).and_then(|t| t.choice.clone()) {
            if crate::now::shown(&st, id) { st.waiting.borrow_mut().look.remove(&c) } else { st.waiting.borrow_mut().look.insert(c, id.to_string()) };
            st.set_sill(true);
            st.show_waiting();
        }
    });
    let (w, me) = (Rc::downgrade(st), Rc::downgrade(&c));
    let sync: Rc<dyn Fn()> = Rc::new(move || {
        let (Some(st), Some(c)) = (w.upgrade(), me.upgrade()) else { return };
        let waits = ids.iter().find(|i| st.waiting.borrow().look.values().any(|v| v == *i));
        let on = ids.iter().find(|i| crate::now::shown(&st, i));
        c.set(waits.or(on).map_or("", String::as_str));
        if let Some(r) = c.row() {
            if waits.is_some() { r.state(tr("kit.waiting"), Level::Ok) } else { r.state("", Level::Info) }
        }
    });
    sync();
    let s = sync.clone();
    crate::now::listen(st, c.widget(), move || s());
    SettingChoice { choice: c, follow: sync }
}

impl NowOrLater {
    pub fn row(&self) -> &Row {
        match &self.0.form {
            Form::Now(s) => &s.row,
            Form::Later(t) => &t.row,
        }
    }

    /// Does it work at once?
    pub fn at_once(&self) -> bool {
        matches!(self.0.form, Form::Now(_))
    }

    /// Show what is so now.
    pub fn sync(&self) {
        let Some(st) = self.0.st.upgrade() else { return };
        let Some(ctx) = st.ctx.borrow().clone() else { return };
        let s = stand(&st, &ctx, &self.0.id);
        match &self.0.form {
            Form::Now(r) => {
                // (while it is being changed: what the person wants)
                r.set(crate::now::shown(&st, &self.0.id));
                r.row.why_not(if let Stand::Never(why) = &s { Some(why) } else { None });
            }
            Form::Later(r) => {
                // (the setup only adds: what is on is taken back in the control center)
                r.set(s);
                r.can_turn_off(st.mode.get() == Mode::Center);
            }
        }
    }
}

fn stand(st: &Studio, ctx: &Ctx, id: &str) -> Stand {
    match ctx.state(id) {
        TState::Applied => Stand::On,
        TState::Unavailable(_) => Stand::Never(ctx.tweak(id).and_then(|t| crate::pages::tweakrow::unavailable_reason(ctx, t)).unwrap_or_else(|| tr("kit.not_here").into())),
        // (what it needs may come with an app that is chosen)
        TState::NotApplicable(p) if !crate::choices::possible(&st.waiting.borrow(), ctx, id) => Stand::Never(trf("kit.needs", &[&ltr(&p.join(", "))])),
        _ if st.waiting.borrow().tweaks.contains(id) => Stand::Chosen,
        TState::Unknown(_) => Stand::Unsure,
        TState::Needed(_) | TState::NotApplicable(_) => Stand::Off,
    }
}

fn sign_of(t: &andalus_core::tweaks::Tweak) -> &'static str {
    match crate::pages::tweaks::group_of(t) {
        "performance" => "perf",
        "gaming" => "game",
        "security" => "shield",
        "hardware" => "cpu",
        "desktop" => "window",
        "input" => "keys",
        "browser" => "globe",
        "maintenance" => "broom",
        _ => "tune",
    }
}

/// All there is to know about it.
pub fn about(st: &Rc<Studio>, id: &str) {
    let Some(ctx) = st.ctx.borrow().clone() else { return };
    let Some(t) = ctx.tweak(id) else { return };
    let d = adw::Dialog::builder().title(t.name_in(crate::i18n::lang())).content_width(crate::theme::rem(34.0)).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&widgets::header(&d));
    let b = crate::pages::tweakrow::about(&ctx, t);
    b.add_css_class("about-it");
    if let Some(why) = crate::now::why_waits(st, id).filter(|_| st.mode.get() == Mode::Center) {
        b.append(&widgets::label(tr("kit.review"), &["tw-details-head"]));
        b.append(&widgets::label(&why, &["tw-details-text"]));
    }
    tv.set_content(Some(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&b).build()));
    use adw::prelude::*;
    d.set_child(Some(&tv));
    d.present(Some(&st.host));
}
