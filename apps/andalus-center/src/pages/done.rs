//! Step 10, Done: how the run went, then what it did item by item (apps with their icons,
//! removals, settings), what failed with its log and a way to try again, and what comes next.
use crate::changes::{self, Mark};
use crate::i18n::{tr, trf};
use crate::studio::{Mode, Pending, Studio};
use crate::widgets;
use adw::prelude::*;
use andalus_core::profile::Profile;
use andalus_core::system::have;
use gtk::{gio, glib};
use std::rc::Rc;

/// Where a profile is saved first: ~/Documents (the XDG documents folder), else the home folder.
pub(crate) fn documents_dir() -> std::path::PathBuf {
    let d = glib::user_special_dir(glib::UserDirectory::Documents).unwrap_or_else(|| glib::home_dir().join("Documents"));
    if d.is_dir() { d } else { glib::home_dir() }
}

/// Save a profile to a TOML file the user picks (starting in ~/Documents), then say where it went
/// and what to do with it, with "Open folder".
pub fn export_dialog(st: &Rc<Studio>, profile: Profile, name: &str) {
    let d = gtk::FileDialog::builder().title(tr("prof.export_title")).initial_name(name).initial_folder(&gio::File::for_path(documents_dir())).modal(true).build();
    let f = gtk::FileFilter::new();
    f.add_pattern("*.toml");
    f.set_name(Some(tr("prof.filter")));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    d.set_filters(Some(&fl));
    let st2 = st.clone();
    st.spawn(async move {
        let Ok(file) = d.save_future(Some(&st2.win)).await else { return };
        let Some(path) = file.path() else { return };
        let header = format!("# {}\n# {}\n\n", tr("profx.file_note"), tr("profx.file_note2"));
        match std::fs::write(&path, format!("{header}{}", profile.to_toml())) {
            Ok(()) => saved_dialog(&st2, &file, &path),
            Err(e) => st2.toast(&e.to_string()),
        }
    });
}

/// "Profile saved": the path, how to use it on another PC, and Open folder.
fn saved_dialog(st: &Rc<Studio>, file: &gio::File, path: &std::path::Path) {
    // the path as a left-to-right label of its own under the text (a path inside a wrapped
    // Arabic sentence shows its pieces out of order)
    let d = adw::AlertDialog::new(Some(tr("profx.saved")), Some(tr("profx.saved_d")));
    let p = widgets::tech(&path.display().to_string(), &["mono", "saved-path"]);
    p.set_selectable(true);
    p.set_xalign(0.5);
    p.set_justify(gtk::Justification::Center);
    d.set_extra_child(Some(&p));
    d.add_response("close", tr("common.close"));
    d.add_response("folder", tr("profx.open_folder"));
    d.set_response_appearance("folder", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("folder"));
    d.set_close_response("close");
    let (w, f) = (Rc::downgrade(st), file.clone());
    d.connect_response(None, move |_, r| {
        if r != "folder" {
            return;
        }
        let Some(st) = w.upgrade() else { return };
        let l = gtk::FileLauncher::new(Some(&f));
        let st2 = st.clone();
        l.open_containing_folder(Some(&st.win), None::<&gio::Cancellable>, move |res| {
            if let Err(e) = res {
                st2.toast(&e.to_string());
            }
        });
    });
    d.present(Some(&st.win));
}

/// The run's log in a dialog (from a failed item's "Details").
fn log_dialog(st: &Rc<Studio>, title: &str, why: &str, log: &str) {
    let d = adw::AlertDialog::new(Some(title), Some(why));
    let l = widgets::label(if log.trim().is_empty() { tr("a6.no_log") } else { log }, &["mono", "plan-text"]);
    l.set_selectable(true);
    l.set_direction(gtk::TextDirection::Ltr);
    l.set_xalign(0.0);
    l.set_valign(gtk::Align::Start);
    l.set_margin_start(10);
    l.set_margin_end(10);
    l.set_margin_top(8);
    l.set_margin_bottom(8);
    let sc = gtk::ScrolledWindow::builder().child(&l).min_content_height(260).max_content_height(360).min_content_width(520).build();
    let f = gtk::Frame::new(None);
    f.add_css_class("log-frame");
    f.set_child(Some(&sc));
    d.set_extra_child(Some(&f));
    d.add_response("close", tr("common.close"));
    d.set_close_response("close");
    d.present(Some(&st.win));
    // the end of the log is where the failure is
    let adj = sc.vadjustment();
    glib::idle_add_local_once(move || adj.set_value(adj.upper()));
}

/// "Installed: 11 · Settings: 7 · Took 4 s": the run in one line.
fn facts(r: &changes::Report, took: u64) -> String {
    let n = |m: &[Mark], v: &[Mark]| v.iter().filter(|x| m.contains(x)).count();
    let apps: Vec<Mark> = r.apps.iter().map(|a| a.2).collect();
    let sets: Vec<Mark> = r.settings.iter().map(|a| a.2).collect();
    let rm: Vec<Mark> = r.removed.iter().map(|a| a.2).collect();
    let mut v = vec![];
    let installed = n(&[Mark::Done], &apps);
    if installed > 0 {
        v.push(trf("a6.f_installed", &[&installed]));
    }
    let removed = n(&[Mark::Done, Mark::Same, Mark::Remove], &rm);
    if removed > 0 {
        v.push(trf("a6.f_removed", &[&removed]));
    }
    let set = n(&[Mark::Done, Mark::Same], &sets);
    if set > 0 {
        v.push(trf("a6.f_settings", &[&set]));
    }
    if took > 0 {
        v.push(trf("a6.f_took", &[&crate::apply_view::duration_words(took)]));
    }
    v.join("  ·  ")
}

/// Done with nothing done: a check, one line, what to do next.
fn empty_state(st: &Rc<Studio>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.add_css_class("done-empty");
    b.set_halign(gtk::Align::Center);
    b.set_margin_top(56);
    b.set_margin_bottom(12);
    let ic = gtk::Box::new(gtk::Orientation::Vertical, 0);
    ic.add_css_class("chg-hero-icon");
    ic.add_css_class("ok");
    ic.add_css_class("big");
    ic.set_halign(gtk::Align::Center);
    ic.set_vexpand(false);
    let i = gtk::Image::from_icon_name("studio-object-select-symbolic");
    i.set_pixel_size(28);
    i.set_vexpand(true);
    ic.append(&i);
    b.append(&ic);
    let t = widgets::label(tr("done.none"), &["chg-hero-title"]);
    t.set_xalign(0.5);
    t.set_justify(gtk::Justification::Center);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    b.append(&t);
    let d = widgets::label(tr("p6.done_none_d"), &["chg-hero-facts"]);
    d.set_xalign(0.5);
    d.set_justify(gtk::Justification::Center);
    d.set_max_width_chars(48);
    b.append(&d);
    if st.mode.get() == Mode::Center {
        let btn = gtk::Button::with_label(tr("p6.done_to_review"));
        btn.add_css_class("pill");
        btn.set_halign(gtk::Align::Center);
        btn.set_margin_top(6);
        let w = Rc::downgrade(st);
        btn.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.go("review");
            }
        });
        b.append(&btn);
    }
    b
}

fn card_section(body: &gtk::Box, title: &str, hint: &str, cards: Vec<changes::Card>) {
    if cards.is_empty() {
        return;
    }
    let g = changes::grid();
    let n = cards.len();
    for c in cards {
        g.append(&c.child);
    }
    body.append(&changes::section(title, n, hint, &g));
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let r = st.result.borrow().clone();
    let wizard = st.mode.get() == Mode::Wizard;
    let ctx = st.ctx.borrow().clone();
    let report = r.as_ref().and_then(|s| s.report.clone()).unwrap_or_default();
    let (ok, title) = match &r {
        Some(s) if s.failed == 0 && s.undo => (true, tr("done.undo_ok").to_string()),
        Some(s) if s.failed == 0 => (true, if wizard { tr("done.ok_setup").to_string() } else { tr("done.ok").to_string() }),
        Some(s) => (false, crate::i18n::trn("done.fail", s.failed, &[])),
        None => (true, tr("done.none").to_string()),
    };
    let col = gtk::Box::new(gtk::Orientation::Vertical, 22);
    col.set_valign(gtk::Align::Start);
    col.set_margin_top(28);
    col.set_margin_bottom(40);
    col.set_margin_start(24);
    col.set_margin_end(24);

    // nothing ran (opened directly, or the plan was empty): a quiet note, no empty card
    if r.is_none() {
        col.append(&empty_state(st));
    }
    // the headline: how it went, and the run in one line
    let hero = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    hero.set_visible(r.is_some());
    hero.set_vexpand(false);
    hero.add_css_class("card");
    hero.add_css_class("chg-hero");
    let ic = gtk::Box::new(gtk::Orientation::Vertical, 0);
    ic.add_css_class("chg-hero-icon");
    ic.add_css_class(if ok { "ok" } else { "warn" });
    ic.set_valign(gtk::Align::Center);
    let i = gtk::Image::from_icon_name(if ok { "studio-object-select-symbolic" } else { "studio-exclamation-symbolic" });
    i.set_pixel_size(22);
    i.set_vexpand(true);
    // the icon fills its round tile; the tile itself never stretches the hero
    ic.set_vexpand(false);
    ic.append(&i);
    hero.append(&ic);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 3);
    words.set_valign(gtk::Align::Center);
    words.set_hexpand(true);
    let t = widgets::label(&title, &["chg-hero-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    words.append(&t);
    let line = match &r {
        Some(s) => {
            let f = facts(&report, s.took);
            if f.is_empty() { trf("done.counts", &[&s.done, &s.skipped, &s.failed]) } else { f }
        }
        None => String::new(),
    };
    if !line.is_empty() {
        words.append(&widgets::label(&line, &["chg-hero-facts"]));
    }
    if !ok {
        words.append(&widgets::label(tr("a6.fail_rest"), &["chg-hero-facts"]));
    }
    hero.append(&words);
    col.append(&hero);

    // what failed, by name, first: why, its log, and a way to try again
    if !report.failed.is_empty() {
        let list = widgets::boxed_list();
        // steps that failed for the same reason (the password was refused: every system step) are
        // one row: their names, then the reason once
        let mut groups: Vec<(Vec<String>, String, Option<String>)> = vec![];
        for (what, why, tweak) in &report.failed {
            match groups.iter_mut().find(|g| g.1 == *why) {
                Some(g) => {
                    g.0.push(what.clone());
                    g.2 = None;
                }
                None => groups.push((vec![what.clone()], why.clone(), tweak.clone())),
            }
        }
        let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
        for (whats, why, tweak) in &groups {
            let what = whats.join(sep);
            let row = widgets::action_row(&what, &changes::short_reason(why));
            row.set_tooltip_text(Some(&changes::raw_reason(why)));
            row.set_title_lines(2);
            row.add_css_class("chg-failed-row");
            let icon: gtk::Widget = match (tweak, &ctx) {
                (Some(t), Some(c)) => changes::tweak_icon(c, t, 32),
                _ => changes::sym_bubble("studio-package-x-generic-symbolic"),
            };
            row.add_prefix(&icon);
            let b = widgets::row_button(tr("a6.see_log"));
            let (w, why, log) = (Rc::downgrade(st), why.clone(), report.log.clone());
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    log_dialog(&st, &what, &why, &log);
                }
            });
            row.add_suffix(&b);
            list.append(&row);
        }
        // the same choices again: Review plans only what is still missing
        let can_retry = matches!(st.pending.borrow().as_ref(), Some(Pending::Profile { .. })) && !r.as_ref().is_some_and(|s| s.undo);
        if can_retry {
            let row = widgets::action_row(tr("a6.retry"), tr("a6.retry_d"));
            row.add_prefix(&changes::sym_bubble("studio-view-refresh-symbolic"));
            let b = widgets::row_button(tr("a6.retry_btn"));
            b.add_css_class("suggested-action");
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    st.apply.replace(None);
                    st.result.replace(None);
                    st.go("review");
                }
            });
            row.add_suffix(&b);
            row.set_activatable_widget(Some(&b));
            list.append(&row);
        }
        col.append(&changes::section(tr("ap.attention"), groups.len(), "", &list));
    }

    if let Some(ctx) = &ctx {
        let failed_apps: Vec<changes::Card> = report.apps.iter().filter(|a| a.2 == Mark::Failed).map(|(id, n, _)| changes::Card::new(changes::app_icon(ctx, Some(id), n, 32), n, tr("a6.st_not_installed"), Mark::Failed)).collect();
        card_section(&col, tr("a6.d_not_installed"), "", failed_apps);
        // installed: an icon grid with the state mark; "already installed" says so in the tooltip
        let installed: Vec<&(String, String, Mark)> = report.apps.iter().filter(|a| matches!(a.2, Mark::Done | Mark::Same)).collect();
        if !installed.is_empty() {
            let g = changes::icon_grid();
            for (id, n, m) in &installed {
                let tip = if *m == Mark::Same { format!("{n} · {}", tr("a6.st_had")) } else { changes::app_tooltip(ctx, id).map_or(n.clone(), |d| format!("{n} · {d}")) };
                g.append(&changes::icon_tile(changes::app_icon(ctx, Some(id), n, 48), n, *m, Some(&tip)));
            }
            col.append(&changes::section(tr("a6.d_installed"), installed.len(), "", &g));
        }
        let removed: Vec<changes::Card> = report
            .removed
            .iter()
            .map(|(id, n, m)| {
                let (mark, word) = match m {
                    Mark::Failed => (Mark::Failed, tr("a6.st_not_removed")),
                    Mark::Waiting => (Mark::Waiting, tr("a6.st_not_run")),
                    _ => (Mark::Remove, tr("a6.st_removed")),
                };
                changes::Card::new(changes::app_icon(ctx, id.as_deref(), n, 32), n, word, mark)
            })
            .collect();
        card_section(&col, tr("a6.d_removed"), "", removed);
        let settings: Vec<changes::Card> = report
            .settings
            .iter()
            .map(|(id, n, m, why)| {
                let icon = match id {
                    Some(t) => changes::tweak_icon(ctx, t, 32),
                    None => changes::sym_bubble("studio-preferences-system-symbolic"),
                };
                let cap = match m {
                    Mark::Failed => changes::short_reason(why),
                    Mark::Same => tr("a6.st_set_had").to_string(),
                    Mark::Waiting => tr("a6.st_not_run").to_string(),
                    _ => id.as_deref().map(|t| changes::tweak_caption(ctx, t)).filter(|c| !c.is_empty()).unwrap_or_else(|| tr("a6.st_set").to_string()),
                };
                changes::Card::new(icon, n, &cap, if *m == Mark::Waiting { Mark::Waiting } else { *m })
            })
            .collect();
        let undo = r.as_ref().is_some_and(|s| s.undo);
        let all_set = report.settings.iter().all(|s| matches!(s.2, Mark::Done | Mark::Same));
        let title = match (undo, all_set) {
            (true, _) => tr("a6.d_undone"),
            (false, true) => tr("a6.d_settings"),
            (false, false) => tr("a6.r_settings"),
        };
        card_section(&col, title, "", settings);
        let left: Vec<changes::Card> = report.apps_not_run.iter().map(|(id, n)| changes::Card::new(changes::app_icon(ctx, Some(id), n, 32), n, tr("a6.st_not_run"), Mark::Waiting)).collect();
        card_section(&col, tr("a6.d_left_out"), tr("a6.d_left_out_d"), left);
    }

    // what next: restart, undo / history, export, the desktop app; the run's facts last
    let g = widgets::group(tr("a6.next"), "");
    if let Some(s) = &r {
        // only when a package step went through (not when the password was refused)
        let changed = report.apps.iter().any(|a| a.2 == Mark::Done) || report.removed.iter().any(|r| matches!(r.2, Mark::Done | Mark::Same)) || (report.apps.is_empty() && report.removed.is_empty());
        let reboot = s.packages_changed && !s.simulated && changed;
        // settings that do not show everywhere at once: say which, and what makes them show
        use andalus_core::tweaks::TakesEffect::{Login, Reopen, Restart};
        let names = |when| -> Vec<&str> {
            let Some(ctx) = &ctx else { return vec![] };
            let shows = |id: &str| ctx.tweak(id).is_some_and(|t| t.takes_effect() == when);
            report.settings.iter().filter(|x| x.2 == Mark::Done && x.0.as_deref().is_some_and(shows)).map(|x| x.1.as_str()).collect()
        };
        let (mut login, mut restart) = (names(Login), names(Restart));
        // a restart is a new login too: one thing to do, not two
        if reboot || !restart.is_empty() {
            login.append(&mut restart);
            restart = std::mem::take(&mut login);
        }
        if reboot && restart.is_empty() {
            let rb = widgets::action_row(tr("done.reboot"), tr("done.reboot_d"));
            let i = gtk::Image::from_icon_name("studio-system-reboot-symbolic");
            i.add_css_class("level-warn");
            rb.add_prefix(&i);
            g.add(&rb);
        }
        for (names, title, text, icon) in [
            (names(Reopen), "done.reopen", "done.reopen_d", "studio-view-refresh-symbolic"),
            (login, "done.login", "done.login_d", "studio-system-log-out-symbolic"),
            (restart, "done.restart", if reboot { "done.reboot_d" } else { "done.restart_d" }, "studio-system-reboot-symbolic"),
        ] {
            if names.is_empty() {
                continue;
            }
            // the mark keeps a list that starts with a Latin name right to left in Arabic
            let (sep, mark) = if crate::i18n::is_arabic() { ("، ", "\u{200f}") } else { (", ", "") };
            let list = if names.len() > 4 { format!("{} {}", names[..3].join(sep), crate::i18n::trn("dash6.more", names.len() - 3, &[])) } else { names.join(sep) };
            let row = widgets::action_row(tr(title), &format!("{}\n{mark}{list}", tr(text)));
            row.set_subtitle_lines(4);
            row.set_tooltip_text(Some(&format!("{mark}{}", names.join(sep))));
            row.add_prefix(&widgets::sym(icon));
            g.add(&row);
        }
        if !s.undo && !s.simulated && !wizard {
            let u = widgets::action_row(tr("a6.undo"), tr("a6.undo_d"));
            u.add_prefix(&widgets::sym("studio-edit-undo-symbolic"));
            let b = widgets::row_button(tr("hist.undo_btn"));
            let (w, run) = (Rc::downgrade(st), s.run.clone());
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    super::center::confirm_undo(&st, run.clone());
                }
            });
            u.add_suffix(&b);
            g.add(&u);
        }
        if !wizard {
            let h = widgets::action_row(tr("a6.history"), tr("a6.history_d"));
            h.add_prefix(&widgets::sym("studio-document-open-recent-symbolic"));
            let b = widgets::row_button(tr("done.open"));
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    st.apply.replace(None);
                    st.pending.replace(None);
                    st.go("history");
                }
            });
            h.add_suffix(&b);
            h.set_activatable_widget(Some(&b));
            g.add(&h);
        }
        let run = widgets::property_row(tr("done.run"), &s.run);
        run.add_prefix(&widgets::sym("studio-system-run-symbolic"));
        if s.simulated {
            // a simulation changed nothing and left nothing to undo
            run.add_suffix(&widgets::badge(tr("done.simulated"), ""));
        } else if wizard && !s.undo {
            let undo_hint = gtk::Label::new(Some(&format!("andalus undo {}", s.run)));
            undo_hint.add_css_class("chip");
            undo_hint.set_valign(gtk::Align::Center);
            undo_hint.set_selectable(true);
            run.add_suffix(&undo_hint);
        }
        g.add(&run);
    }
    // export the profile that was applied
    let profile = match st.pending.borrow().as_ref() {
        Some(Pending::Profile { profile, .. }) => Some(profile.clone()),
        _ => None,
    };
    if let Some(p) = profile {
        let ex = widgets::action_row(tr("done.export"), tr("profx.done_export_d"));
        ex.add_prefix(&widgets::sym("studio-document-save-symbolic"));
        let b = widgets::row_button(tr("done.export_btn"));
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                export_dialog(&st, p.clone(), "andalus-profile.toml");
            }
        });
        ex.add_suffix(&b);
        ex.set_activatable_widget(Some(&b));
        g.add(&ex);
    }
    if have("andalus-desktop") {
        let d = widgets::action_row(tr("done.desktop"), tr("done.desktop_d"));
        d.add_prefix(&widgets::sym("studio-preferences-desktop-appearance-symbolic"));
        let b = widgets::row_button(tr("done.open"));
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                widgets::launch(&st, "andalus-desktop");
            }
        });
        d.add_suffix(&b);
        d.set_activatable_widget(Some(&b));
        g.add(&d);
    }
    col.append(&crate::column::Cols::of(&g));

    st.show_back(false);
    if wizard {
        st.set_next(tr("done.to_center"), "suggested");
        let w = Rc::downgrade(st);
        st.on_next(move || {
            if let Some(st) = w.upgrade() {
                st.set_mode(Mode::Center, "dashboard");
            }
        });
    } else {
        st.set_next(tr("done.back"), "suggested");
        let w = Rc::downgrade(st);
        st.on_next(move || {
            if let Some(st) = w.upgrade() {
                st.apply.replace(None);
                st.pending.replace(None);
                let p = st.center_return.borrow().clone();
                st.go(&p);
            }
        });
    }
    let out = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if r.as_ref().is_some_and(|s| s.simulated) {
        out.append(&widgets::banner(tr("apply.simulated")));
    }
    out.append(&widgets::scrolled(&col));
    out.upcast()
}
