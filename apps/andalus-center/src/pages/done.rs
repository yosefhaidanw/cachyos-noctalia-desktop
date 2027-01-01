//! Done: how the run went and what it did item by item (what failed first, with its log; then
//! apps, removals, settings), and beside it what comes next.
use crate::changes::{self, Mark};
use crate::engine::Ctx;
use crate::i18n::{lang, tr, trf};
use crate::studio::{Mode, Pending, Studio};
use crate::widgets;
use adw::prelude::*;
use andalus_core::profile::Profile;
use gtk::{gio, glib};
use std::cell::RefCell;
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
            Ok(()) => saved_dialog(&st2, &file, &path, "profx.saved", "profx.saved_d", None),
            Err(e) => st2.toast(&e.to_string()),
        }
    });
}

/// "Profile saved": the path, how to use it on another PC, and Open folder. `more`: one thing
/// further that can be done with it (its name, a web page).
pub(super) fn saved_dialog(st: &Rc<Studio>, file: &gio::File, path: &std::path::Path, title: &'static str, text: &'static str, more: Option<(&'static str, &'static str)>) {
    // the path as a left-to-right label of its own under the text (a path inside a wrapped
    // Arabic sentence shows its pieces out of order)
    let d = adw::AlertDialog::new(Some(tr(title)), Some(tr(text)));
    let p = widgets::tech(&path.display().to_string(), &["mono", "saved-path"]);
    p.set_selectable(true);
    p.set_xalign(0.5);
    p.set_justify(gtk::Justification::Center);
    d.set_extra_child(Some(&p));
    d.add_response("close", tr("common.close"));
    if let Some((name, _)) = more {
        d.add_response("more", tr(name));
    }
    d.add_response("folder", tr("profx.open_folder"));
    d.set_response_appearance("folder", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("folder"));
    d.set_close_response("close");
    let (w, f) = (Rc::downgrade(st), file.clone());
    d.connect_response(None, move |_, r| {
        let Some(st) = w.upgrade() else { return };
        if let ("more", Some((_, uri))) = (r, more) {
            super::eac::open_uri(&st, uri);
        }
        if r != "folder" {
            return;
        }
        let l = gtk::FileLauncher::new(Some(&f));
        let st2 = st.clone();
        l.open_containing_folder(Some(&st.win), None::<&gio::Cancellable>, move |res| {
            if let Err(e) = res {
                st2.toast(&e.to_string());
            }
        });
    });
    d.present(Some(&st.host));
}

/// The run's log in a dialog (from a failed item's "Details").
fn log_dialog(st: &Rc<Studio>, title: &str, why: &str, log: &str) {
    let d = adw::AlertDialog::new(Some(title), Some(why));
    // (a long run has thousands of lines: a text view draws only those that are seen)
    let l = gtk::TextView::builder().editable(false).monospace(true).cursor_visible(false).wrap_mode(gtk::WrapMode::WordChar).top_margin(8).bottom_margin(8).left_margin(10).right_margin(10).build();
    l.add_css_class("log-view");
    l.set_direction(gtk::TextDirection::Ltr);
    l.buffer().set_text(if log.trim().is_empty() { tr("a6.no_log") } else { log });
    l.update_property(&[gtk::accessible::Property::Label(title)]);
    let sc = gtk::ScrolledWindow::builder().child(&l).min_content_height(260).max_content_height(360).min_content_width(520).build();
    let f = gtk::Frame::new(None);
    f.add_css_class("log-frame");
    f.set_child(Some(&sc));
    d.set_extra_child(Some(&f));
    d.add_response("close", tr("common.close"));
    d.set_close_response("close");
    d.present(Some(&st.host));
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

fn card_section(body: &gtk::Box, title: &str, hint: &str, cards: Vec<changes::Card>) {
    if cards.is_empty() {
        return;
    }
    let g = changes::grid();
    let n = cards.len();
    for c in cards {
        g.put(&c.child);
    }
    body.append(&changes::section(title, n, hint, &g));
}

/// Put each look option's own picture into its place (they are made off the UI thread's way).
fn look_pictures(st: &Rc<Studio>, ctx: &Rc<Ctx>, places: Vec<(gtk::Box, String)>, (w, h): (f64, f64)) {
    if places.is_empty() {
        return;
    }
    let (look, tw, sys, ctx) = (ctx.look.clone(), ctx.tweaks.clone(), ctx.sys.clone(), ctx.clone());
    st.spawn(async move {
        let Ok(lc) = crate::engine::bg(move || crate::lookdata::load(look, tw, sys)).await else { return };
        for (place, id) in places {
            let Some(t) = ctx.tweak(&id) else { continue };
            widgets::clear(&place);
            place.append(&crate::mock::option(&lc, t, &ctx.tweaks).sized(w, h));
        }
    });
}

/// The look was looked at again after the run: what is not in effect, and why; when all of it is,
/// one line. What failed as a step has been said above, and is not said twice.
fn look_check(ctx: &Ctx, s: &crate::studio::Summary, report: &changes::Report) -> Option<gtk::Box> {
    // (ANDALUS_CENTER_FAKE_UNMET=<option,…>: a simulated run says these were in it)
    let fake = || {
        let v = std::env::var("ANDALUS_CENTER_FAKE_UNMET").ok().filter(|_| s.simulated)?;
        let ids: Vec<String> = v.split(',').filter(|x| !x.is_empty()).map(str::to_string).collect();
        Some((ids.len(), ctx.look.unmet(&ids, &ctx.tweaks, &ctx.sys)))
    };
    let (of, bad) = andalus_core::apply::look_checked(&s.run).or_else(fake)?;
    let told = |id: &str| report.failed.iter().any(|f| f.2.as_deref() == Some(id)) || report.settings.iter().any(|x| x.0.as_deref() == Some(id) && matches!(x.2, Mark::Failed | Mark::Waiting));
    let left: Vec<_> = bad.iter().filter(|u| !told(&u.id)).collect();
    if left.is_empty() {
        // (some failed above: "all in effect" would be wrong)
        return bad.is_empty().then(|| changes::section(tr("done.look"), of, "", &widgets::label(tr("done.look_ok"), &["know-d"])));
    }
    let g = changes::grid();
    for u in &left {
        let why = u.why.render(lang());
        let name = ctx.tweak(&u.id).map_or_else(|| u.id.clone(), |t| t.name_in(lang()).to_string());
        let c = changes::Card::new(changes::tweak_icon(ctx, &u.id, 32), &name, &crate::lookdata::plain_reason(u), Mark::None);
        c.child.set_tooltip_text(Some(&why));
        g.put(&c.child);
    }
    Some(changes::section(tr("done.look"), left.len(), tr("done.look_d"), &g))
}

/// What is good to know after the setup: where more apps are, another look, help, and the map.
pub(super) fn know_next(st: &Rc<Studio>, room: &gtk::Box) {
    for (title, text, sign, page) in [("td.apps", "td.apps_d", "apps", "center-apps"), ("td.look", "td.look_d", "look", "center-look"), ("td.help", "td.help_d", "tool", "troubleshoot"), ("or.map", "or.map_d", "help", "map")] {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        h.append(&crate::glyph::Glyph::new(sign, 22));
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.append(&widgets::label(tr(title), &["need-title"]));
        v.append(&widgets::label(tr(text), &["know-d"]));
        h.append(&v);
        h.append(&crate::glyph::Glyph::new("chev", 16));
        let b = gtk::Button::builder().child(&h).build();
        b.add_css_class("flat");
        b.add_css_class("next-door");
        b.update_property(&[gtk::accessible::Property::Label(tr(title)), gtk::accessible::Property::Description(tr(text))]);
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.setup_over(st.result.borrow().as_ref().is_none_or(|r| r.failed == 0 && !r.simulated));
                st.set_mode(Mode::Center, page);
            }
        });
        room.append(&b);
    }
}

fn restart_button(st: &Rc<Studio>, b: Option<gtk::Button>) {
    let Some(b) = b else { return };
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade().filter(|s| s.fake.is_none()) {
            crate::restart::ask(&st);
        }
    });
}

/// In the place of the progress when the password was not given: nothing was done, and the same can be
/// asked for again. (`plan`: the one that was reviewed.)
pub fn not_given(st: &Rc<Studio>, undo: bool, plan: Option<andalus_core::plan::Plan>) -> gtk::Widget {
    let head = super::title(tr("a6.none_t"), tr(if undo { "p6.r_password" } else { "a6.none_d" }));
    let (page, _, room) = super::court_and_room(&head);
    st.show_back(false);
    st.set_next(tr("kit.again"), "suggested");
    st.next_sensitive(true);
    st.show_next(true);
    let w = Rc::downgrade(st);
    st.on_next(move || {
        if let Some(st) = w.upgrade() {
            st.apply.replace(None);
            st.plan.replace(plan.clone());
            st.go("apply");
        }
    });
    if let Some(b) = st.next_button() {
        room.append(&b);
    }
    let b = gtk::Button::with_label(tr(if undo { "nav.back" } else { "a6.none_review" }));
    b.add_css_class("ledge");
    b.set_margin_top(10);
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        let Some(st) = w.upgrade() else { return };
        st.apply.replace(None);
        if undo {
            st.pending.replace(None);
            let to = st.center_return.borrow().clone();
            st.go_at(&to, None);
        } else {
            st.go("review");
        }
    });
    room.append(&b);
    page.put("r", &room);
    page.set_vexpand(true);
    page.upcast()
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
    let line = match &r {
        Some(s) => {
            let f = facts(&report, s.took);
            let f = if f.is_empty() { trf("done.counts", &[&s.done, &s.skipped, &s.failed]) } else { f };
            if ok { f } else { format!("{f}\n{}", tr(if s.done > 0 { "a6.fail_rest" } else { "a6.fail_none" })) }
        }
        // nothing ran (opened directly, or the plan was empty)
        None => tr("p6.done_none_d").to_string(),
    };
    let head = super::title(&title, &line);
    let (page, col, room) = super::court_and_room(&head);
    if r.is_some() {
        // the water stands at the top: it is through
        let b = crate::court::Basin::new(&title);
        b.add_css_class("through");
        b.set(Some(1.0));
        head.prepend(&b);
    }

    // what failed, by name, first: why, its log, and a way to try again
    if !report.failed.is_empty() {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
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
            let icon: gtk::Widget = match (tweak, &ctx) {
                (Some(t), Some(c)) => changes::tweak_icon(c, t, 32),
                _ => changes::sym_bubble("studio-package-x-generic-symbolic"),
            };
            let card = changes::Card::new(icon, &what, &changes::short_reason(why), Mark::Failed);
            // (its icon asks for the room left over; the card must not)
            card.child.set_vexpand(false);
            card.child.set_tooltip_text(Some(&changes::raw_reason(why)));
            let b = gtk::Button::with_label(tr("a6.see_log"));
            b.add_css_class("ledge");
            b.set_valign(gtk::Align::Center);
            let (w, why, log) = (Rc::downgrade(st), why.clone(), report.log.clone());
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    log_dialog(&st, &what, &why, &log);
                }
            });
            card.child.append(&b);
            list.append(&card.child);
        }
        col.append(&changes::section(tr("ap.attention"), groups.len(), "", &list));
    }

    if let (Some(ctx), Some(s)) = (&ctx, &r) {
        if let Some(b) = look_check(ctx, s, &report) {
            col.append(&b);
        }
    }

    if let Some(ctx) = &ctx {
        let failed_apps: Vec<changes::Card> = report.apps.iter().filter(|a| a.2 == Mark::Failed).map(|(id, n, _)| changes::Card::new(changes::app_icon(ctx, Some(id), n, 32), n, tr("a6.st_not_installed"), Mark::Failed)).collect();
        card_section(&col, tr("a6.d_not_installed"), "", failed_apps);
        // what came, and what to do with it now (the setup brings many and has a way on of its own)
        let new: Vec<String> = report.apps.iter().filter(|a| a.2 == Mark::Done).map(|a| a.0.clone()).collect();
        let came = if wizard { None } else { super::apps::came::section(st, &new) };
        // the others as an icon grid with the state mark; "already installed" says so in the tooltip
        let installed: Vec<&(String, String, Mark)> = report.apps.iter().filter(|a| a.2 == Mark::Same || a.2 == Mark::Done && came.is_none()).collect();
        if let Some(c) = &came {
            col.append(c);
        }
        if !installed.is_empty() {
            let g = changes::icon_grid();
            for (id, n, m) in &installed {
                let tip = if *m == Mark::Same { format!("{n} · {}", tr("a6.st_had")) } else { changes::app_tooltip(ctx, id).map_or(n.clone(), |d| format!("{n} · {d}")) };
                g.put(&changes::icon_tile(changes::app_icon(ctx, Some(id), n, 48), n, *m, Some(&tip)));
            }
            col.append(&changes::section(tr(if came.is_some() { "a6.st_had" } else { "a6.d_installed" }), installed.len(), "", &g));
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
        let (few, (w, h)) = (report.settings.len() <= super::review::FEW, super::review::size(report.settings.len()));
        // parts of the look: the picture of the option itself, as soon as it is made
        let looks: RefCell<Vec<(gtk::Box, String)>> = RefCell::default();
        let settings: Vec<changes::Card> = report
            .settings
            .iter()
            .map(|(id, n, m, why)| {
                let cap = match m {
                    Mark::Failed => changes::short_reason(why),
                    Mark::Same => tr("a6.st_set_had").to_string(),
                    Mark::Waiting => tr("a6.st_not_run").to_string(),
                    _ => id.as_deref().map(|t| changes::tweak_caption(ctx, t)).filter(|c| !c.is_empty()).unwrap_or_else(|| tr("a6.st_set").to_string()),
                };
                // (the same pictures as in the review)
                let pic = match id {
                    Some(t) => changes::tweak_picture(ctx, t),
                    None => crate::pic::Pic::tweak("", None, "studio-preferences-system-symbolic"),
                };
                let place = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                place.append(&pic.sized(w, h));
                if let Some(t) = id.as_ref().filter(|t| super::review::is_look(ctx, t)) {
                    looks.borrow_mut().push((place.clone(), t.clone()));
                }
                changes::Card::pictured(&place, n, &cap, *m, if few { 2 } else { 1 })
            })
            .collect();
        look_pictures(st, ctx, looks.take(), (w, h));
        let undo = r.as_ref().is_some_and(|s| s.undo);
        let all_set = report.settings.iter().all(|s| matches!(s.2, Mark::Done | Mark::Same));
        let title = match (undo, all_set) {
            (true, _) => tr("a6.d_undone"),
            (false, true) => tr("a6.d_settings"),
            (false, false) => tr("a6.r_settings"),
        };
        if undo && !settings.is_empty() {
            // (what went back is said in sentences: they are read whole, and have no picture)
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            for (_, n, m, why) in &report.settings {
                let (icon, class, sub) = match m {
                    Mark::Failed => ("studio-status-attention-symbolic", "level-warn", changes::short_reason(why)),
                    Mark::Waiting => ("studio-status-attention-symbolic", "level-warn", tr("a6.st_not_run").to_string()),
                    _ => ("studio-status-ok-symbolic", "level-ok", String::new()),
                };
                v.append(&super::review::line(icon, class, n, &sub));
            }
            col.append(&changes::section(title, settings.len(), "", &v));
        } else if !settings.is_empty() {
            let g = changes::picture_grid(few);
            settings.iter().for_each(|c| g.put(&c.child));
            col.append(&changes::section(title, settings.len(), "", &g));
        }
        let left: Vec<changes::Card> = report.apps_not_run.iter().map(|(id, n)| changes::Card::new(changes::app_icon(ctx, Some(id), n, 32), n, tr("a6.st_not_run"), Mark::Waiting)).collect();
        card_section(&col, tr("a6.d_left_out"), tr("a6.d_left_out_d"), left);
    }

    for n in &report.notes {
        col.append(&widgets::notice(crate::engine::Level::Warn, "", n));
    }

    // what only helps with the command line or with a report
    if let Some(s) = r.as_ref().filter(|s| !s.run.is_empty() || !report.log.is_empty()) {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let line = widgets::tech(&if s.undo { s.run.clone() } else { format!("{}   ·   andalus undo {}", s.run, s.run) }, &["mono"]);
        line.set_selectable(true);
        if !s.simulated && !s.run.is_empty() {
            v.append(&line);
        }
        let b = gtk::Button::with_label(tr("d7.log"));
        b.add_css_class("ledge");
        b.set_halign(gtk::Align::Start);
        let (w, log) = (Rc::downgrade(st), report.log.clone());
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                log_dialog(&st, tr("d7.log_t"), "", &log);
            }
        });
        v.append(&b);
        let e = gtk::Expander::new(Some(tr("ut.tech")));
        e.add_css_class("chg-tech");
        e.set_child(Some(&v));
        col.append(&e);
    }

    // what next: the same choices again, a restart, the way back; the setup also a copy to take along
    let next = |title: &str, text: &str, action: Option<(&str, bool)>| -> Option<gtk::Button> {
        let part = gtk::Box::new(gtk::Orientation::Vertical, 0);
        part.add_css_class("next-part");
        part.append(&widgets::label(title, &["need-title"]));
        if !text.is_empty() {
            part.append(&widgets::label(text, &["know-d"]));
        }
        let b = action.map(|(t, main)| {
            let b = gtk::Button::with_label(t);
            b.add_css_class(if main { "basket-go" } else { "ledge" });
            part.append(&b);
            b
        });
        room.append(&part);
        b
    };
    // what this was for, where the page that asked for it said so
    let then = match st.pending.borrow().as_ref() {
        Some(Pending::Profile { next: Some(n), .. }) if ok && r.is_some() => Some(n.clone()),
        _ => None,
    };
    if let Some(s) = &r {
        // the same choices again: Review plans only what is still missing
        if !ok && !s.undo && matches!(st.pending.borrow().as_ref(), Some(Pending::Profile { .. })) {
            // (what the system update would have helped with: then with it)
            let old = !s.updated && report.failed.iter().any(|(_, why, _)| andalus_core::instep::lists_too_old(why));
            let (text, button) = if old { ("rev.up_retry_d", "rev.up_retry") } else { ("a6.retry_d", "a6.retry_btn") };
            if let Some(b) = next(tr("a6.retry"), tr(text), Some((tr(button), true))) {
                let (w, update) = (Rc::downgrade(st), old || s.update_added);
                b.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        st.update_too.set(update);
                        st.apply.replace(None);
                        st.result.replace(None);
                        st.go("review");
                    }
                });
            }
        }
        // (only what this very run brought: what was due before is on the page Updates)
        let reboot = !s.due.restart.is_empty();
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
        // (Plasma's own question, where it is there)
        let ask_restart = (s.simulated || crate::restart::possible()).then(|| (tr("ut.restart"), false));
        let list = |names: &[&str]| {
            // the mark keeps a list that starts with a Latin name right to left in Arabic
            let (sep, mark) = if crate::i18n::is_arabic() { ("، ", "\u{200f}") } else { (", ", "") };
            format!("{mark}{}", if names.len() > 4 { format!("{} {}", names[..3].join(sep), crate::i18n::trn("dash6.more", names.len() - 3, &[])) } else { names.join(sep) })
        };
        let parts = |v: &[String]| {
            let v: Vec<String> = v.iter().map(|n| widgets::ltr(n)).collect();
            list(&v.iter().map(String::as_str).collect::<Vec<_>>())
        };
        if reboot {
            let mut t = trf("d7.restart_d", &[&parts(&s.due.restart)]);
            if !restart.is_empty() {
                t = format!("{t}\n{}\n{}", tr("done.restart_d"), list(&restart));
                restart.clear();
            }
            restart_button(st, next(tr("done.reboot"), &t, ask_restart));
        } else if !s.due.sign_out.is_empty() && restart.is_empty() && login.is_empty() {
            next(tr("d7.out"), &trf("d7.out_d", &[&parts(&s.due.sign_out)]), None);
        }
        for (names, title, text) in [
            (names(Reopen), "done.reopen", "done.reopen_d"),
            (login, "done.login", "done.login_d"),
            (restart, "done.restart", "done.restart_d"),
        ] {
            if names.is_empty() {
                continue;
            }
            let b = next(tr(title), &format!("{}\n{}", tr(text), list(&names)), if title == "done.restart" { ask_restart } else { None });
            restart_button(st, b);
        }
        if wizard {
            know_next(st, &room);
        }
        let undoable = report.settings.iter().any(|x| x.2 == Mark::Done);
        if s.simulated {
            // a simulation changed nothing and left nothing to undo
            next(tr("done.simulated"), "", None);
        } else if s.undo || !undoable {
            // (installed and removed programs do not go back with Undo: a button for it would lead
            // to "nothing here can be undone")
        } else if wizard {
            next(tr("a6.undo"), tr("a6.c_body"), None);
        } else {
            if let Some(b) = next(tr("a6.undo"), tr("a6.undo_d"), Some((tr("hist.undo_btn"), false))) {
                let (w, run) = (Rc::downgrade(st), s.run.clone());
                b.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        super::center::confirm_undo(&st, run.clone());
                    }
                });
            }
        }
    }
    if wizard && r.is_none() {
        know_next(st, &room);
    }
    // the setup as a file for another PC (in the center, Profiles has it)
    let profile = match st.pending.borrow().as_ref() {
        Some(Pending::Profile { profile, .. }) if wizard => Some(profile.clone()),
        _ => None,
    };
    if let Some(p) = profile {
        if let Some(b) = next(tr("done.export"), tr("profx.done_export_d"), Some((tr("done.export_btn"), false))) {
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    export_dialog(&st, p.clone(), "andalus-profile.toml");
                }
            });
        }
    }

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
        st.set_next(then.as_ref().map_or(tr("done.back"), |t| t.0.as_str()), "suggested");
        let w = Rc::downgrade(st);
        st.on_next(move || {
            if let Some(st) = w.upgrade() {
                st.apply.replace(None);
                st.pending.replace(None);
                let p = then.as_ref().map_or_else(|| st.center_return.borrow().clone(), |t| t.1.clone());
                st.go_at(&p, None);
            }
        });
    }
    if let Some(b) = st.next_button() {
        room.append(&b);
    }
    if room.first_child().is_some() {
        room.prepend(&super::home::heading(tr("a6.next")));
        page.put("r", &room);
    }
    let out = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if r.as_ref().is_some_and(|s| s.simulated) {
        out.append(&widgets::banner(tr("apply.simulated")));
    }
    page.set_vexpand(true);
    out.append(&page);
    out.upcast()
}
