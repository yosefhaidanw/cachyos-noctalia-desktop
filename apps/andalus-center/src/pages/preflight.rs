//! "Is this PC ready?": read-only checks, what needs a look first, and the drivers when something
//! is missing; beside them this PC.
use super::home::{heading, short};
use crate::changes;
use crate::engine::{Ctx, Level, PreCheck, TState};
use crate::i18n::{tr, trf, trn, try_tr};
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use std::rc::Rc;

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let head = super::title(tr("pre.title"), tr("pre.sub"));
    let (page, c, r) = super::court_and_room(&head);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&body);
    let page2 = page.clone();
    st.fill_when_ready(&body, move |st, ctx, body| {
        this_pc(ctx, &r);
        page2.put("r", &r);
        if let Some(pre) = ctx.pre.get() {
            fill(st, ctx, &head, body, pre);
            return;
        }
        // the Center opened first: the checks are read now
        let spin = widgets::spinner_box(tr("common.looking"));
        body.append(&spin);
        let (st2, ctx, body, head) = (st.clone(), ctx.clone(), body.clone(), head.clone());
        st.spawn(async move {
            let pre = ctx.preflight().await;
            body.remove(&spin);
            fill(&st2, &ctx, &head, &body, &pre);
        });
    });
    page.upcast()
}

/// A check: its sign, its name, what was found, and what to do about it.
fn check(p: &PreCheck) -> gtk::Box {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    h.add_css_class("know");
    let i = widgets::level_icon(p.level);
    i.set_valign(gtk::Align::Start);
    h.append(&i);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_hexpand(true);
    v.append(&label(try_tr(p.key).unwrap_or(p.key), &["know-t"]));
    // (the graphics card and its drivers stand in the room already; a line for each part, for
    // each has its own direction)
    for d in p.detail.lines().filter(|d| !d.is_empty() && !(p.key == "pre.gpu" && p.level == Level::Ok)) {
        v.append(&label(d, &["know-d"]));
    }
    if p.level != Level::Ok {
        if let Some(t) = try_tr(&format!("{}.hint", p.key)) {
            v.append(&label(t, &["know-d"]));
        }
    }
    h.append(&v);
    h
}

fn fill(st: &Rc<Studio>, ctx: &Rc<Ctx>, head: &gtk::Box, body: &gtk::Box, pre: &[PreCheck]) {
    let count = |l: Level| pre.iter().filter(|c| c.level == l).count();
    let (bad, warn) = (count(Level::Fail), count(Level::Warn));
    // the heading is the answer
    let (t, d) = match (bad, warn) {
        (0, 0) => (tr("pre.all_ok").to_string(), tr("pre.sub")),
        (0, n) => (trn("pre.some_warn", n, &[]), tr("pre.some_warn_d")),
        (n, _) => (trn("pre.some_fail", n, &[]), tr("pre.some_fail_d")),
    };
    for (l, text) in [(head.first_child(), t.as_str()), (head.last_child(), d)] {
        if let Some(l) = l.and_downcast::<gtk::Label>() {
            l.set_label(text);
        }
    }
    // the drivers come first when there is something to do
    if let Some(t) = ctx.driver_tweak().filter(|t| matches!(ctx.state(&t.id), TState::Needed(_))) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class("opt");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.append(&label(tr("drv.switch"), &["need-title"]));
        v.append(&label(tr("pre.drivers_d"), &["know-d"]));
        b.append(&v);
        let sw = gtk::Switch::builder().valign(gtk::Align::Center).active(st.waiting.borrow().tweaks.contains(&t.id)).build();
        sw.add_css_class("sw");
        sw.update_property(&[gtk::accessible::Property::Label(tr("drv.switch"))]);
        let (w, id) = (Rc::downgrade(st), t.id.clone());
        sw.connect_active_notify(move |s| {
            if let Some(st) = w.upgrade() {
                let tweaks = &mut st.waiting.borrow_mut().tweaks;
                if s.is_active() { tweaks.insert(id.clone()) } else { tweaks.remove(&id) };
            }
        });
        b.append(&sw);
        body.append(&changes::section(tr("drv.needed"), 0, "", &b));
    }
    let shelf = |l: &dyn Fn(Level) -> bool| {
        let g = Shelf::new(24.0, 15.0);
        g.set_gaps(1.6, 0.2);
        let n = pre.iter().filter(|c| l(c.level)).map(|c| g.put(&check(c))).count();
        (g, n)
    };
    let (g, n) = shelf(&|l| l != Level::Ok);
    if n > 0 {
        body.append(&changes::section(tr("pre.look"), n, "", &g));
    }
    let (g, n) = shelf(&|l| l == Level::Ok);
    if n > 0 {
        body.append(&changes::section(tr("pre.fine"), n, "", &g));
    }
}

/// What this PC is.
fn this_pc(ctx: &Ctx, r: &gtk::Box) {
    let hw = &ctx.hw;
    r.append(&heading(tr("prof.this")));
    let row = |name: &str, value: &str, tip: &str, note: Option<(&str, Level)>| {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.add_css_class("was");
        v.append(&label(name, &["was-key"]));
        let l = short(value, "need-title");
        l.set_tooltip_text(Some(if tip.is_empty() { value } else { tip }));
        v.append(&l);
        if let Some((t, l)) = note {
            v.append(&widgets::status(t, l));
        }
        r.append(&v);
    };
    // (missing microcode is worth a word, the right one is not)
    row(tr("pre.cpu"), &super::dashinfo::short_cpu(&hw.cpu), &hw.cpu, hw.microcode.as_ref().filter(|m| !m.1).map(|_| (tr("p6.microcode_missing"), Level::Warn)));
    row(tr("pre.memory"), // (as sold: the kernel reports a little less)
&trf("pre.gb", &[&format!("{:.0}", (hw.memory_gb / 2.0).ceil() * 2.0)]), "", None);
    for g in &hw.gpus {
        row(tr("pre.graphics"), &super::dashinfo::short_gpu(g), g, None);
    }
    if hw.chwd_available {
        let (v, tip) = if hw.chwd_installed.is_empty() { (tr("drv.no_profiles").to_string(), String::new()) } else { (widgets::driver_sets(&hw.chwd_installed), format!("chwd: {}", hw.chwd_installed.join(", "))) };
        row(tr("drv.profiles"), &v, &tip, None);
    }
}
