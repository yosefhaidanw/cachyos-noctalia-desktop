//! 4. Drivers: chwd (CachyOS's hardware tool) picks the driver profile; microcode; kernel.
use crate::engine::TState;
use crate::i18n::tr;
use crate::studio::Studio;
use crate::widgets;
use adw::prelude::*;
use andalus_core::system::have;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("drv.title"), tr("drv.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let hw = &ctx.hw;
        // status
        let dt = ctx.driver_tweak();
        let state = dt.map(|t| ctx.state(&t.id));
        let (lvl, title, text) = match &state {
            Some(TState::Applied) => (crate::engine::Level::Ok, tr("drv.ok").to_string(), tr("drv.ok_d").to_string()),
            Some(TState::Needed(d)) => (crate::engine::Level::Warn, tr("drv.needed").to_string(), d.iter().map(crate::i18n::tx).collect::<Vec<_>>().join("\n")),
            Some(TState::Unknown(d)) => (crate::engine::Level::Warn, tr("drv.unknown").to_string(), d.iter().map(crate::i18n::tx).collect::<Vec<_>>().join("\n")),
            // plain Arch and other systems without chwd: drivers stay as they are
            Some(TState::Unavailable(_)) if !hw.chwd_available => (crate::engine::Level::Info, tr("drv.cachyos_only").to_string(), tr("drv.cachyos_only_d").to_string()),
            Some(TState::NotApplicable(_)) | Some(TState::Unavailable(_)) | None => (crate::engine::Level::Info, tr("drv.none").to_string(), tr("drv.none_d").to_string()),
        };
        let cols = crate::column::Cols::new();
        body.append(&widgets::notice(lvl, &title, &text));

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
            let part = gtk::Box::new(gtk::Orientation::Vertical, 14);
            part.append(&g);
            part.append(&widgets::label(tr("drv.update_first"), &["page-note"]));
            cols.append(&part);
        }

        let g = widgets::group(tr("drv.hardware"), "");
        for gpu in &hw.gpus {
            // the marketing name; lspci's whole line in the tooltip
            let r = widgets::property_row(tr("pre.graphics"), &super::dashinfo::short_gpu(gpu));
            r.set_tooltip_text(Some(gpu));
            r.add_prefix(&widgets::sym("studio-gpu-symbolic"));
            g.add(&r);
        }
        let prof = widgets::property_row(tr("drv.profiles"), "");
        prof.add_prefix(&widgets::sym("studio-layers-symbolic"));
        if !hw.chwd_available {
            prof.set_subtitle(tr("drv.no_chwd"));
        } else if hw.chwd_installed.is_empty() {
            prof.set_subtitle(tr("drv.no_profiles"));
        } else {
            prof.set_subtitle(&widgets::driver_sets(&hw.chwd_installed));
            prof.set_tooltip_text(Some(&format!("chwd: {}", hw.chwd_installed.join(", "))));
        }
        g.add(&prof);
        let cpu = widgets::property_row(tr("pre.cpu"), &hw.cpu);
        cpu.add_prefix(&widgets::sym("studio-cpu-symbolic"));
        if let Some((pkg, ok)) = &hw.microcode {
            let s = if *ok { widgets::status(tr("p6.microcode_ok"), crate::engine::Level::Ok) } else { widgets::status(tr("p6.microcode_missing"), crate::engine::Level::Warn) };
            s.set_tooltip_text(Some(pkg));
            cpu.add_suffix(&s);
        }
        g.add(&cpu);
        cols.append(&g);

        let k = widgets::group(tr("drv.kernel"), tr("drv.kernel_d"));
        let r = widgets::property_row(tr("drv.running"), &ctx.sys.kernel);
        r.add_prefix(&widgets::sym("studio-applications-system-symbolic"));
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
        cols.append(&k);
        body.append(&cols);
    });
    sc.upcast()
}
