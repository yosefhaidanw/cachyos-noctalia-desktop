//! 2. Preflight: read-only checks of this PC.
use crate::engine::Level;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets;
use adw::prelude::*;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("pre.title"), tr("pre.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        if let Some(pre) = ctx.pre.get() {
            fill(ctx, body, pre);
            return;
        }
        // the Center opened first: the checks are read now
        let spin = widgets::spinner_box(tr("common.looking"));
        body.append(&spin);
        let (ctx, body) = (ctx.clone(), body.clone());
        st.spawn(async move {
            let pre = ctx.preflight().await;
            body.remove(&spin);
            fill(&ctx, &body, &pre);
        });
    });
    sc.upcast()
}

fn fill(ctx: &crate::engine::Ctx, body: &gtk::Box, pre: &[crate::engine::PreCheck]) {
    let bad = pre.iter().filter(|c| c.level == Level::Fail).count();
    let warn = pre.iter().filter(|c| c.level == Level::Warn).count();
    let lvl = if bad > 0 {
        Level::Fail
    } else if warn > 0 {
        Level::Warn
    } else {
        Level::Ok
    };
    let (t, d) = match lvl {
        Level::Ok => (tr("pre.all_ok").to_string(), tr("pre.all_ok_d").to_string()),
        Level::Warn => (crate::i18n::trn("pre.some_warn", warn, &[]), tr("pre.some_warn_d").to_string()),
        _ => (crate::i18n::trn("pre.some_fail", bad, &[]), tr("pre.some_fail_d").to_string()),
    };
    body.append(&widgets::notice(lvl, &t, &d));

    let cols = crate::column::Cols::new();
    body.append(&cols);
    let g = widgets::group(tr("pre.checks"), "");
    for c in pre {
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
        let word = match c.level {
            Level::Ok => tr("pre.ok"),
            Level::Warn => tr("pre.warn"),
            Level::Fail => tr("pre.fail"),
            Level::Info => tr("pre.info"),
        };
        // a passing check has its green mark already: a word only for what needs a look
        if c.level != Level::Ok {
            r.add_suffix(&widgets::status(word, c.level));
        }
        g.add(&r);
    }
    cols.append(&g);

    let h = widgets::group(tr("pre.hardware"), "");
    let cpu = widgets::property_row(tr("pre.cpu"), &ctx.hw.cpu);
    cpu.add_prefix(&widgets::sym("studio-cpu-symbolic"));
    h.add(&cpu);
    let mem = widgets::property_row(tr("pre.memory"), &format!("{:.1} GiB", ctx.hw.memory_gb));
    mem.add_prefix(&widgets::sym("studio-drive-harddisk-symbolic"));
    h.add(&mem);
    for gpu in &ctx.hw.gpus {
        let r = widgets::property_row(tr("pre.graphics"), gpu);
        r.add_prefix(&widgets::sym("studio-gpu-symbolic"));
        h.add(&r);
    }
    let pk = widgets::property_row(tr("pre.packages"), &trf("pre.packages_d", &[&ctx.sys.packages.len(), &ctx.sys.packages.values().filter(|p| p.explicit).count(), &ctx.sys.flatpaks.len()]));
    pk.add_prefix(&widgets::sym("studio-package-x-generic-symbolic"));
    h.add(&pk);
    cols.append(&h);
}
