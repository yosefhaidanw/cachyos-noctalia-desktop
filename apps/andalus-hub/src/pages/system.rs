//! Step 7, System: the system settings in four sections (Power & Performance, Security & Network,
//! Devices, Startup & Maintenance), each with a one-line subtitle, risk badges and the current
//! state. Gaming, the desktop, Brave and the drivers have their own pages.
use super::tweakrow::{self, RowMode};
use crate::engine::{Ctx, TState};
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets;
use adw::prelude::*;
use andalus_core::system::have;
use andalus_core::tweaks::Tweak;
use std::rc::Rc;

/// The running sched-ext scheduler, read from sysfs (nothing is started or asked over D-Bus):
/// None = the kernel's own scheduler; Some("") = sched-ext is on but its name is unknown.
fn sched_ext() -> Option<String> {
    let state = std::fs::read_to_string("/sys/kernel/sched_ext/state").ok()?;
    if state.trim() != "enabled" {
        return None;
    }
    Some(std::fs::read_to_string("/sys/kernel/sched_ext/root/ops").map(|s| s.trim().to_string()).unwrap_or_default())
}

/// A read-only row under the performance settings: which CPU scheduler runs, and where to change
/// it (CachyOS Kernel Manager; Andalus does not pick one).
fn scheduler_row(st: &Rc<Studio>) -> Option<gtk::ListBoxRow> {
    if !std::path::Path::new("/sys/kernel/sched_ext").exists() {
        return None;
    }
    let sub = match sched_ext() {
        Some(n) => trf("sys.sched_on", &[&if n.is_empty() { "sched-ext".to_string() } else { n }]),
        None => tr("sys.sched_off").to_string(),
    };
    // laid out like the tweak rows above it (tweakrow::list)
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    h.set_margin_top(12);
    h.set_margin_bottom(12);
    h.set_margin_start(14);
    h.set_margin_end(14);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 3);
    v.set_hexpand(true);
    v.append(&widgets::label(tr("sys.sched"), &["tweak-title"]));
    v.append(&widgets::label(&sub, &["tweak-desc"]));
    h.append(&v);
    if have("cachyos-kernel-manager") {
        let b = widgets::row_button(tr("sys.sched_open"));
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                widgets::launch(&st, "cachyos-kernel-manager");
            }
        });
        h.append(&b);
    }
    row.set_child(Some(&h));
    Some(row)
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("sys.title"), tr("sys.sub2"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let tws = ctx.system_tweaks();
        if tws.is_empty() {
            body.append(&widgets::label(tr("sys.none"), &["dim"]));
            return;
        }
        // how much is already in place, as one calm line under the title
        let usable: Vec<&&Tweak> = tws.iter().filter(|t| !matches!(ctx.state(&t.id), TState::Unavailable(_) | TState::NotApplicable(_))).collect();
        let done = usable.iter().filter(|t| ctx.state(&t.id) == TState::Applied).count();
        let summary = widgets::label(&trf("sys.summary", &[&done, &usable.len()]), &["page-note"]);
        summary.set_margin_top(6);
        match body.first_child().and_then(|w| w.downcast::<gtk::Box>().ok()) {
            Some(head) => head.append(&summary),
            None => body.append(&summary),
        }
        sections(st, ctx, body, &tws);
    });
    sc.upcast()
}

fn sections(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box, tws: &[&Tweak]) {
    for c in tweakrow::categories(tws) {
        let ts: Vec<&Tweak> = tws.iter().copied().filter(|t| t.category == c).collect();
        let (title, desc) = tweakrow::section_text(c);
        let g = widgets::group(&title, &desc);
        let list = tweakrow::list(st, ctx, &ts, RowMode::Choose, Rc::new(|| {}));
        if c == "performance" {
            if let Some(r) = scheduler_row(st) {
                list.append(&r);
            }
        }
        g.add(&list);
        body.append(&g);
    }
}
