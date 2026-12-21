//! 5. Gaming (optional): the Andalus choice, the Gamer preset, the gaming tweaks and the
//!    recommended Steam launch option.
use super::tweakrow::{self, RowMode};
use crate::choices::{Choices, Section};
use crate::engine::Ctx;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::rc::Rc;

/// What runs after a gaming tweak switch changed (set once the Andalus card exists).
type AfterTweak = Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>>;

fn adds(st: &Rc<Studio>, ctx: &Ctx, into: &gtk::Box) {
    widgets::clear(into);
    let gamer = Choices::preset_apps(ctx, "gamer");
    let base = Choices::preset_apps(ctx, "essentials");
    let extra: Vec<&String> = gamer.iter().filter(|a| !base.contains(*a)).collect();
    let missing: Vec<String> = extra.iter().filter(|a| !ctx.installed.contains_key(a.as_str())).filter_map(|a| ctx.cat.app(a)).map(crate::i18n::app_name).collect();
    let present = extra.len() - missing.len();
    let on = st.ch.borrow().presets.contains("gamer");
    let head = if on { trf("game.adds_on", &[&missing.len(), &present]) } else { trf("game.adds_off", &[&extra.len(), &missing.len()]) };
    into.append(&label(&head, &["callout-text"]));
    if !missing.is_empty() {
        // app names: always the UI face (a one-word name in the mono face looked like a package)
        into.append(&widgets::chips(&missing, "names"));
    }
}

/// The Steam launch option suggested for every game (the reference PC's).
pub const LAUNCH: &str = r#"WINEDLLOVERRIDES="OnlineFix64=n;SteamOverlay64=n;winmm=n,b;dnet=n;steam_api64=n;winhttp=n,b" PROTON_LOCAL_SHADER_CACHE=1 game-performance mangohud %command%"#;

/// "Good to know": the launch option (copy button, what each part does), anti-cheat.
fn tips(st: &Rc<Studio>, body: &gtk::Box) {
    let tips = widgets::group(tr("game.tips"), "");
    let r = widgets::action_row(tr("game.launch"), tr("launch.how"));
    let copy = gtk::Button::from_icon_name("studio-edit-copy-symbolic");
    copy.add_css_class("flat");
    copy.set_valign(gtk::Align::Center);
    copy.set_tooltip_text(Some(tr("common.copy")));
    copy.update_property(&[gtk::accessible::Property::Label(tr("common.copy"))]);
    let w = Rc::downgrade(st);
    copy.connect_clicked(move |b| {
        b.clipboard().set_text(LAUNCH);
        if let Some(st) = w.upgrade() {
            st.toast(tr("common.copied"));
        }
    });
    r.add_suffix(&copy);
    tips.add(&r);
    // the line itself: monospace, left-to-right in Arabic too, selectable, wrapped
    let cmd = label(LAUNCH, &["mono", "chip"]);
    cmd.set_selectable(true);
    cmd.set_wrap(true);
    cmd.set_wrap_mode(gtk::pango::WrapMode::Char);
    cmd.set_direction(gtk::TextDirection::Ltr);
    cmd.set_xalign(0.0);
    cmd.set_margin_top(10);
    cmd.set_margin_bottom(10);
    cmd.set_margin_start(14);
    cmd.set_margin_end(14);
    let cr = gtk::ListBoxRow::new();
    cr.set_activatable(false);
    cr.set_child(Some(&cmd));
    tips.add(&cr);
    let ex = adw::ExpanderRow::new();
    ex.set_title(tr("launch.parts"));
    for (k, d) in [
        ("WINEDLLOVERRIDES=…", tr("launch.dll")),
        ("PROTON_LOCAL_SHADER_CACHE=1", tr("launch.cache")),
        ("game-performance", tr("launch.perf")),
        ("mangohud", tr("launch.mango")),
        ("%command%", tr("launch.command")),
    ] {
        let row = widgets::action_row(k, d);
        row.set_subtitle_lines(4);
        // the variable names stay left-to-right
        row.set_title_lines(1);
        ex.add_row(&row);
    }
    tips.add(&ex);
    if !andalus_core::system::have("game-performance") {
        let n = widgets::action_row(tr("launch.no_perf"), tr("launch.no_perf_d"));
        let i = gtk::Image::from_icon_name("studio-dialog-information-symbolic");
        i.add_css_class("level-info");
        n.add_prefix(&i);
        n.set_subtitle_lines(3);
        tips.add(&n);
    }
    let r2 = widgets::action_row(tr("game.eac"), tr("game.eac_d"));
    tips.add(&r2);
    // Fortnite / Easy Anti-Cheat: the step-by-step guide (pages/eac.rs)
    let fn_row = widgets::action_row(tr("eac.link"), tr("eac.link_d"));
    fn_row.add_prefix(&widgets::sym("studio-input-gaming-symbolic"));
    let fb = widgets::row_button(tr("eac.link_btn"));
    let w = Rc::downgrade(st);
    fb.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.go("eac");
        }
    });
    fn_row.add_suffix(&fb);
    fn_row.set_activatable_widget(Some(&fb));
    tips.add(&fn_row);
    body.append(&tips);
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("game.title"), tr("game.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let card_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.append(&card_slot);
        let g = widgets::group(tr("game.preset"), "");
        let desc = ctx.cat.preset("gamer").map(|p| p.description_in(crate::i18n::lang()).to_string()).unwrap_or_default();
        let r = widgets::switch_row(tr("game.switch"), &desc, st.ch.borrow().presets.contains("gamer"));
        g.add(&r);
        body.append(&g);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
        list.add_css_class("card");
        list.add_css_class("inset");
        adds(st, ctx, &list);
        body.append(&list);

        let tws = ctx.gaming_tweaks();
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // a single setting switched by hand: the Andalus card follows (set once the card exists)
        let after_tweak: AfterTweak = Rc::new(std::cell::RefCell::new(None));
        let fill = {
            let (w, c, h, at) = (Rc::downgrade(st), ctx.clone(), holder.clone(), after_tweak.clone());
            move || {
                let Some(st) = w.upgrade() else { return };
                widgets::clear(&h);
                let at = at.clone();
                let cb: Rc<dyn Fn()> = Rc::new(move || {
                    let f = at.borrow().clone();
                    if let Some(f) = f {
                        f();
                    }
                });
                h.append(&tweakrow::list(&st, &c, &c.gaming_tweaks(), RowMode::Choose, cb));
            }
        };
        if !tws.is_empty() {
            let g = widgets::group(tr("game.tweaks"), tr("game.tweaks_d"));
            fill();
            g.add(&holder);
            body.append(&g);
        }
        let fill = Rc::new(fill);
        // the Andalus choice: the reference PC's gaming apps and settings
        let syncing = Rc::new(std::cell::Cell::new(false));
        let card = {
            let (w, c, l2, f, r2, sy) = (Rc::downgrade(st), ctx.clone(), list.clone(), fill.clone(), r.clone(), syncing.clone());
            super::andalus::card(
                st,
                ctx,
                Section::Gaming,
                Rc::new(move || {
                    let Some(st) = w.upgrade() else { return };
                    sy.set(true);
                    r2.set_active(st.ch.borrow().presets.contains("gamer"));
                    sy.set(false);
                    adds(&st, &c, &l2);
                    f();
                }),
            )
        };
        card_slot.append(&card.widget);
        card_slot.set_margin_bottom(8);
        let c3 = Rc::downgrade(&card);
        *after_tweak.borrow_mut() = Some(Rc::new(move || {
            if let Some(c) = c3.upgrade() {
                c.sync();
            }
        }));
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        let l2 = list.clone();
        let (f2, cd) = (fill.clone(), Rc::downgrade(&card));
        r.connect_active_notify(move |r| {
            if syncing.get() {
                return;
            }
            if let Some(st) = w.upgrade() {
                let on = r.is_active();
                st.ch.borrow_mut().set_preset(&c, "gamer", on);
                // the gaming tweaks follow the preset (each can still be switched on its own)
                for t in c.gaming_tweaks() {
                    if c.state(&t.id) != crate::engine::TState::Applied {
                        st.ch.borrow_mut().set_tweak(&t.id, on);
                    }
                }
                adds(&st, &c, &l2);
                f2();
                if let Some(cd) = cd.upgrade() {
                    cd.sync();
                }
            }
        });
        if ctx.cat.preset("gamer").is_none() {
            r.set_sensitive(false);
        }
        st.keep(card);

        tips(st, body);
    });
    sc.upcast()
}
