//! 2. Preflight: read-only checks of this PC.
use crate::engine::Level;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page("emblem-system-symbolic", tr("pre.title"), tr("pre.sub"));
    st.fill_when_ready(&body, |_st, ctx, body| {
        let bad = ctx.pre.iter().filter(|c| c.level == Level::Fail).count();
        let warn = ctx.pre.iter().filter(|c| c.level == Level::Warn).count();
        let sum = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        sum.add_css_class("tile");
        let lvl = if bad > 0 {
            Level::Fail
        } else if warn > 0 {
            Level::Warn
        } else {
            Level::Ok
        };
        let ic = widgets::level_icon(lvl);
        ic.set_pixel_size(32);
        sum.append(&ic);
        let tx = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let (t, d) = match lvl {
            Level::Ok => (tr("pre.all_ok").to_string(), tr("pre.all_ok_d").to_string()),
            Level::Warn => (trf("pre.some_warn", &[&warn]), tr("pre.some_warn_d").to_string()),
            _ => (trf("pre.some_fail", &[&bad]), tr("pre.some_fail_d").to_string()),
        };
        tx.append(&label(&t, &["tile-title"]));
        tx.append(&label(&d, &["tile-text"]));
        sum.append(&tx);
        body.append(&sum);

        let g = widgets::group(tr("pre.checks"), "");
        for c in &ctx.pre {
            let mut sub = c.detail.clone();
            if c.level != Level::Ok {
                if let Some(h) = crate::i18n::try_tr(&format!("{}.hint", c.key)) {
                    if !sub.is_empty() {
                        sub.push('\n');
                    }
                    sub.push_str(h);
                }
            }
            let title = crate::i18n::try_tr(c.key).unwrap_or(c.key);
            let r = widgets::action_row(title, &sub);
            r.set_subtitle_lines(4);
            r.add_prefix(&widgets::level_icon(c.level));
            let b = match c.level {
                Level::Ok => widgets::badge(tr("pre.ok"), "ok"),
                Level::Warn => widgets::badge(tr("pre.warn"), "warn"),
                Level::Fail => widgets::badge(tr("pre.fail"), "danger"),
                Level::Info => widgets::badge(tr("pre.info"), "info"),
            };
            r.add_suffix(&b);
            g.add(&r);
        }
        body.append(&g);

        let h = widgets::group(tr("pre.hardware"), "");
        let cpu = widgets::action_row(tr("pre.cpu"), &ctx.hw.cpu);
        cpu.add_prefix(&gtk::Image::from_icon_name("computer-symbolic"));
        h.add(&cpu);
        let mem = widgets::action_row(tr("pre.memory"), &format!("{:.1} GiB", ctx.hw.memory_gb));
        mem.add_prefix(&gtk::Image::from_icon_name("drive-harddisk-symbolic"));
        h.add(&mem);
        for gpu in &ctx.hw.gpus {
            let r = widgets::action_row(tr("pre.graphics"), gpu);
            r.add_prefix(&gtk::Image::from_icon_name("video-display-symbolic"));
            h.add(&r);
        }
        let pk = widgets::action_row(tr("pre.packages"), &trf("pre.packages_d", &[&ctx.sys.packages.len(), &ctx.sys.packages.values().filter(|p| p.explicit).count(), &ctx.sys.flatpaks.len()]));
        pk.add_prefix(&gtk::Image::from_icon_name("package-x-generic-symbolic"));
        h.add(&pk);
        body.append(&h);
    });
    sc.upcast()
}
