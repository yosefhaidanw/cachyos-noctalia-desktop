//! The control center: Dashboard, Tweaks, History (with Undo), Profiles. (Apps is in apps.rs.)
use super::tweakrow::{self, RowMode};
use crate::engine::{self, TState};
use crate::i18n::{tr, trf};
use crate::studio::{Mode, Pending, Studio};
use crate::widgets;
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::profile::Profile;
use gtk::gio;
use std::rc::Rc;

pub fn dashboard(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page("user-home-symbolic", tr("dash.title"), tr("dash.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let total_apps = ctx.cat.apps.len();
        let have_apps = ctx.cat.apps.iter().filter(|a| ctx.installed.contains_key(&a.id)).count();
        let applied = ctx.tweaks.iter().filter(|t| ctx.state(&t.id) == TState::Applied).count();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_homogeneous(true);
        row.append(&widgets::stat(&format!("{have_apps} / {total_apps}"), tr("dash.apps")));
        row.append(&widgets::stat(&format!("{applied} / {}", ctx.tweaks.len()), tr("dash.tweaks")));
        row.append(&widgets::stat(&ctx.sys.packages.len().to_string(), tr("dash.packages")));
        row.append(&widgets::stat(&ctx.sys.flatpaks.len().to_string(), tr("dash.flatpaks")));
        body.append(&row);

        // profile status
        let g = widgets::group(tr("dash.profile"), tr("dash.profile_d"));
        let status = widgets::action_row(tr("dash.checking"), "");
        let pre = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        pre.set_valign(gtk::Align::Center);
        pre.append(&adw::Spinner::new());
        status.add_prefix(&pre);
        g.add(&status);
        body.append(&g);
        match crate::config::last_profile() {
            None => {
                status.set_title(tr("dash.no_profile"));
                status.set_subtitle(tr("dash.no_profile_d"));
                let b = widgets::pill_button(tr("dash.start_setup"), true);
                b.set_valign(gtk::Align::Center);
                let w = Rc::downgrade(st);
                b.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        st.set_mode(Mode::Wizard, "welcome");
                    }
                });
                status.add_suffix(&b);
                replace_prefix(&pre, widgets::level_icon(engine::Level::Info).upcast());
            }
            Some(p) => {
                let (st2, ctx2, status2, pre2) = (st.clone(), ctx.clone(), status.clone(), pre.clone());
                st.spawn(async move {
                    let name = p.name.clone();
                    let r = engine::plan(&ctx2, p.clone()).await;
                    match r {
                        Ok(plan) if plan.is_empty() => {
                            status2.set_title(tr("dash.match"));
                            status2.set_subtitle(&trf("dash.match_d", &[&name]));
                            replace_prefix(&pre2, widgets::level_icon(engine::Level::Ok).upcast());
                        }
                        Ok(plan) => {
                            let n = plan.apps.len() + plan.remove.len() + plan.tweaks.len() + plan.pacman.len().min(1);
                            status2.set_title(&trf("dash.pending", &[&n]));
                            status2.set_subtitle(&trf("dash.pending_d", &[&name]));
                            replace_prefix(&pre2, widgets::level_icon(engine::Level::Warn).upcast());
                            let b = widgets::pill_button(tr("dash.review"), true);
                            b.set_valign(gtk::Align::Center);
                            let w = Rc::downgrade(&st2);
                            b.connect_clicked(move |_| {
                                if let Some(st) = w.upgrade() {
                                    st.review(p.clone(), name.clone());
                                }
                            });
                            status2.add_suffix(&b);
                        }
                        Err(e) => {
                            status2.set_title(tr("dash.error"));
                            status2.set_subtitle(&e);
                            replace_prefix(&pre2, widgets::level_icon(engine::Level::Fail).upcast());
                        }
                    }
                });
            }
        }

        // this PC
        let s = widgets::group(tr("dash.system"), "");
        let host = if ctx.hostname.is_empty() { "—".to_string() } else { ctx.hostname.clone() };
        for (icon, t, v) in [
            ("computer-symbolic", tr("dash.host"), host),
            ("applications-system-symbolic", tr("dash.os"), format!("{} · {}", ctx.sys.os_name, ctx.sys.kernel)),
            ("preferences-desktop-appearance-symbolic", tr("dash.desktop"), if ctx.sys.desktop.is_empty() { "—".into() } else { ctx.sys.desktop.clone() }),
            ("computer-symbolic", tr("pre.cpu"), ctx.hw.cpu.clone()),
            ("video-display-symbolic", tr("pre.graphics"), ctx.hw.gpus.join(" · ")),
            ("package-x-generic-symbolic", tr("drv.profiles"), if ctx.hw.chwd_installed.is_empty() { "—".into() } else { ctx.hw.chwd_installed.join(", ") }),
            ("drive-harddisk-symbolic", tr("pre.memory"), format!("{:.1} GiB", ctx.hw.memory_gb)),
        ] {
            let r = widgets::action_row(t, &v);
            r.add_prefix(&gtk::Image::from_icon_name(icon));
            s.add(&r);
        }
        body.append(&s);

        // last change
        let h = widgets::group(tr("dash.last"), "");
        let st3 = st.clone();
        let h2 = h.clone();
        st.spawn(async move {
            let (runs, journal) = engine::bg(|| (apply::runs(), apply::read_journal())).await;
            match runs.first() {
                Some(r) => {
                    let n = journal.iter().filter(|e| &e.run == r).count();
                    let row = widgets::action_row(&widgets::date(r), &trf("hist.changes", &[&n, r]));
                    row.add_prefix(&gtk::Image::from_icon_name("document-open-recent-symbolic"));
                    let b = widgets::row_button(tr("dash.history"));
                    let w = Rc::downgrade(&st3);
                    b.connect_clicked(move |_| {
                        if let Some(st) = w.upgrade() {
                            st.go("history");
                        }
                    });
                    row.add_suffix(&b);
                    h2.add(&row);
                }
                None => h2.add(&widgets::action_row(tr("hist.none"), tr("hist.none_d"))),
            }
        });
        body.append(&h);
    });
    sc.upcast()
}

/// Swap the icon in a row's prefix holder.
fn replace_prefix(holder: &gtk::Box, w: gtk::Widget) {
    widgets::clear(holder);
    holder.append(&w);
}

pub fn tweaks(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page("preferences-system-symbolic", tr("ctw.title"), tr("ctw.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let all: Vec<_> = ctx.tweaks.iter().collect();
        tweakrow::grouped(st, ctx, body, &all, RowMode::Apply, Rc::new(|| {}));
    });
    sc.upcast()
}

fn kind_name(k: &str) -> &'static str {
    match k {
        "service" | "user_service" => tr("hist.k_service"),
        "file" | "user_file" => tr("hist.k_file"),
        "power_profile" => tr("hist.k_power"),
        "ufw" => tr("hist.k_firewall"),
        "kconfig" => tr("hist.k_kconfig"),
        "default_app" => tr("hist.k_default"),
        "group" => tr("hist.k_group"),
        "packages" => tr("hist.k_packages"),
        "task" => tr("hist.k_task"),
        _ => tr("hist.k_other"),
    }
}

fn confirm_undo(st: &Rc<Studio>, run: String) {
    let st2 = st.clone();
    st.spawn(async move {
        let r = run.clone();
        let u = engine::bg(move || apply::plan_undo(&r)).await;
        let mut lines: Vec<String> = u.job.ops.iter().map(|o| format!("• {}", o.describe())).collect();
        lines.extend(u.user.iter().map(|e| format!("• {} {} → {}", kind_name(&e.kind), e.key, e.before.clone().unwrap_or_else(|| "–".into()))));
        let nothing = u.job.ops.is_empty() && u.user.is_empty();
        let mut body = if nothing { tr("hist.undo_nothing").to_string() } else { lines.join("\n") };
        if !u.not_undone.is_empty() {
            body.push_str(&format!("\n\n{}\n{}", tr("hist.undo_stays"), u.not_undone.iter().map(|n| format!("· {n}")).collect::<Vec<_>>().join("\n")));
        }
        if !u.job.ops.is_empty() {
            body.push_str(&format!("\n\n{}", tr("rev.confirm_pw")));
        }
        let d = adw::AlertDialog::new(Some(&trf("hist.undo_title", &[&widgets::date(&run)])), Some(&body));
        d.add_response("cancel", tr("common.cancel"));
        if !nothing {
            d.add_response("undo", tr("hist.undo"));
            d.set_response_appearance("undo", adw::ResponseAppearance::Destructive);
        }
        d.set_close_response("cancel");
        let w = Rc::downgrade(&st2);
        d.connect_response(None, move |_, resp| {
            if resp != "undo" {
                return;
            }
            if let Some(st) = w.upgrade() {
                *st.pending.borrow_mut() = Some(Pending::Undo { run: run.clone() });
                st.apply.replace(None);
                st.result.replace(None);
                st.go("apply");
            }
        });
        d.present(Some(&st2.win));
    });
}

pub fn history(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page("document-open-recent-symbolic", tr("hist.title"), tr("hist.sub"));
    let spin = widgets::spinner_box(tr("common.loading"));
    body.append(&spin);
    let (st2, body2) = (st.clone(), body.clone());
    st.spawn(async move {
        let (runs, journal) = engine::bg(|| (apply::runs(), apply::read_journal())).await;
        body2.remove(&spin);
        if runs.is_empty() {
            let s = adw::StatusPage::builder().icon_name("document-open-recent-symbolic").title(tr("hist.none")).description(tr("hist.none_d")).build();
            body2.append(&s);
            return;
        }
        let g = widgets::group(&trf("hist.runs", &[&runs.len()]), "");
        for (n, r) in runs.iter().enumerate() {
            let entries: Vec<_> = journal.iter().filter(|e| &e.run == r).collect();
            let ex = adw::ExpanderRow::new();
            ex.set_title(&widgets::date(r));
            ex.set_subtitle(&trf("hist.changes", &[&entries.len(), r]));
            ex.add_prefix(&gtk::Image::from_icon_name("document-open-recent-symbolic"));
            // the newest run starts open
            ex.set_expanded(n == 0);
            let b = widgets::row_button(tr("hist.undo_btn"));
            let w = Rc::downgrade(&st2);
            let run = r.clone();
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    confirm_undo(&st, run.clone());
                }
            });
            ex.add_suffix(&b);
            for e in entries {
                let before = match &e.before {
                    Some(v) if e.kind.ends_with("file") => trf("hist.backup", &[v]),
                    Some(v) => trf("hist.before", &[v]),
                    None => tr("hist.before_none").to_string(),
                };
                let row = widgets::action_row(&format!("{} · {}", kind_name(&e.kind), e.key), &before);
                ex.add_row(&row);
            }
            g.add(&ex);
        }
        body2.append(&g);
    });
    sc.upcast()
}

pub fn profiles(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page("x-office-address-book-symbolic", tr("prof.title"), tr("prof.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let g = widgets::group(tr("prof.this"), "");
        let ex = widgets::action_row(tr("prof.export"), tr("prof.export_d"));
        ex.add_prefix(&gtk::Image::from_icon_name("document-save-symbolic"));
        let b = widgets::row_button(tr("prof.export_btn"));
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                let p = engine::export_profile(&c);
                let name = format!("{}.toml", if c.hostname.is_empty() { "andalus-profile" } else { &c.hostname });
                super::done::export_dialog(&st, p, &name);
            }
        });
        ex.add_suffix(&b);
        ex.set_activatable_widget(Some(&b));
        g.add(&ex);
        let im = widgets::action_row(tr("prof.import"), tr("prof.import_d"));
        im.add_prefix(&gtk::Image::from_icon_name("document-open-symbolic"));
        let b = widgets::row_button(tr("prof.import_btn"));
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            let Some(st) = w.upgrade() else { return };
            let d = gtk::FileDialog::builder().title(tr("prof.import_title")).modal(true).build();
            let f = gtk::FileFilter::new();
            f.add_pattern("*.toml");
            f.set_name(Some(tr("prof.filter")));
            let fl = gio::ListStore::new::<gtk::FileFilter>();
            fl.append(&f);
            d.set_filters(Some(&fl));
            let st2 = st.clone();
            st.spawn(async move {
                let Ok(file) = d.open_future(Some(&st2.win)).await else { return };
                let Some(path) = file.path() else { return };
                let spec = path.to_string_lossy().to_string();
                match engine::bg(move || Profile::find(&spec)).await {
                    Ok(p) => {
                        let t = p.name.clone();
                        st2.review(p, t);
                    }
                    Err(e) => st2.toast(&e),
                }
            });
        });
        im.add_suffix(&b);
        im.set_activatable_widget(Some(&b));
        g.add(&im);
        body.append(&g);

        // (name, profile, remembered, catalog preset)
        let mut list: Vec<(String, Profile, bool, bool)> = vec![];
        if let Some(p) = crate::config::last_profile() {
            list.push((p.name.clone(), p, true, false));
        }
        for (id, p) in Profile::builtin() {
            let name = if p.name.is_empty() { id } else { p.name.clone() };
            list.push((name, p, false, false));
        }
        for pid in ["essentials", "gamer", "creator"] {
            if let Some(pr) = ctx.cat.preset(pid) {
                let name = crate::i18n::try_tr(&format!("preset.{pid}")).unwrap_or(&pr.name).to_string();
                list.push((name, Profile { name: pr.name.clone(), description: pr.description.clone(), presets: vec![pid.into()], ..Default::default() }, false, true));
            }
        }
        let g = widgets::group(tr("prof.known"), tr("prof.known_d"));
        for (name, p, last, preset) in list {
            let sub = if last { tr("prof.last").to_string() } else { p.description.clone() };
            let r = widgets::action_row(&name, &sub);
            r.add_prefix(&gtk::Image::from_icon_name(if last { "starred-symbolic" } else if preset { "view-grid-symbolic" } else { "x-office-address-book-symbolic" }));
            r.add_suffix(&widgets::badge(if preset { tr("prof.k_preset") } else { tr("prof.k_profile") }, if preset { "" } else { "accent" }));
            let b = widgets::row_button(tr("prof.show_plan"));
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    st.review(p.clone(), name.clone());
                }
            });
            r.add_suffix(&b);
            r.set_activatable_widget(Some(&b));
            g.add(&r);
        }
        body.append(&g);
    });
    sc.upcast()
}
