//! 4. Drivers: chwd (CachyOS's hardware tool) picks the driver profile; microcode; kernel.
use crate::engine::TState;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::system::have;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page("video-display-symbolic", tr("drv.title"), tr("drv.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let hw = &ctx.hw;
        // status card
        let card = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        card.add_css_class("tile");
        let dt = ctx.driver_tweak();
        let state = dt.map(|t| ctx.state(&t.id));
        let (lvl, title, text) = match &state {
            Some(TState::Applied) => (crate::engine::Level::Ok, tr("drv.ok").to_string(), tr("drv.ok_d").to_string()),
            Some(TState::Needed(d)) => (crate::engine::Level::Warn, tr("drv.needed").to_string(), d.join("\n")),
            Some(TState::Unknown(d)) => (crate::engine::Level::Warn, tr("drv.unknown").to_string(), d.join("\n")),
            Some(TState::NotApplicable(_)) | None => (crate::engine::Level::Info, tr("drv.none").to_string(), tr("drv.none_d").to_string()),
        };
        let ic = widgets::level_icon(lvl);
        ic.set_pixel_size(32);
        card.append(&ic);
        let tx = gtk::Box::new(gtk::Orientation::Vertical, 2);
        tx.set_hexpand(true);
        tx.append(&label(&title, &["tile-title"]));
        tx.append(&label(&text, &["tile-text"]));
        card.append(&tx);
        body.append(&card);

        if let (Some(t), Some(TState::Needed(_))) = (dt, &state) {
            let g = widgets::group(tr("drv.action"), "");
            let r = widgets::switch_row(tr("drv.switch"), tr("drv.switch_d"), st.ch.borrow().tweaks.contains(&t.id));
            let id = t.id.clone();
            let w = Rc::downgrade(st);
            r.connect_active_notify(move |r| {
                if let Some(st) = w.upgrade() {
                    st.ch.borrow_mut().set_tweak(&id, r.is_active());
                }
            });
            g.add(&r);
            body.append(&g);
        }

        let g = widgets::group(tr("drv.hardware"), "");
        for gpu in &hw.gpus {
            let r = widgets::action_row(gpu, tr("pre.graphics"));
            r.add_prefix(&gtk::Image::from_icon_name("video-display-symbolic"));
            g.add(&r);
        }
        let prof = widgets::action_row(tr("drv.profiles"), "");
        prof.add_prefix(&gtk::Image::from_icon_name("package-x-generic-symbolic"));
        if !hw.chwd_available {
            prof.set_subtitle(tr("drv.no_chwd"));
        } else if hw.chwd_installed.is_empty() {
            prof.set_subtitle(tr("drv.no_profiles"));
        } else {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            for p in &hw.chwd_installed {
                b.append(&widgets::badge(p, "accent"));
            }
            b.set_valign(gtk::Align::Center);
            prof.add_suffix(&b);
        }
        g.add(&prof);
        let cpu = widgets::action_row(tr("pre.cpu"), &hw.cpu);
        cpu.add_prefix(&gtk::Image::from_icon_name("computer-symbolic"));
        if let Some((pkg, ok)) = &hw.microcode {
            cpu.add_suffix(&if *ok { widgets::badge(&trf("drv.microcode_ok", &[pkg]), "ok") } else { widgets::badge(&trf("drv.microcode_missing", &[pkg]), "warn") });
        }
        g.add(&cpu);
        body.append(&g);

        let k = widgets::group(tr("drv.kernel"), tr("drv.kernel_d"));
        let r = widgets::action_row(tr("drv.running"), &ctx.sys.kernel);
        r.add_prefix(&gtk::Image::from_icon_name("applications-system-symbolic"));
        if have("cachyos-kernel-manager") {
            let b = widgets::row_button(tr("drv.kernel_manager"));
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    widgets::launch(&st, "cachyos-kernel-manager");
                }
            });
            r.add_suffix(&b);
        }
        k.add(&r);
        body.append(&k);
    });
    sc.upcast()
}
