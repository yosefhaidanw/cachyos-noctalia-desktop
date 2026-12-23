//! The control center: History (with Undo), Profiles. (The Dashboard is in dashboard.rs, Apps in
//! apps.rs, Tweaks in tweaks.rs.)
use crate::engine::{self, Level};
use crate::i18n::{tr, trf};
use crate::studio::{Pending, Studio};
use crate::widgets;
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::profile::Profile;
use gtk::{gio, glib};
use std::rc::Rc;

pub(crate) fn kind_name(k: &str) -> &'static str {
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
        "removed" => tr("hist.k_removed"),
        "drivers" => tr("hist.k_drivers"),
        "ufw_state" => tr("hist.k_firewall"),
        "gsettings" => tr("hist.k_gsettings"),
        "keyfile" => tr("hist.k_keyfile"),
        "theme" | "cursor" => tr("hist.k_theme"),
        "plymouth" => tr("hist.k_plymouth"),
        "webapp" => tr("hist.k_webapp"),
        _ => tr("hist.k_other"),
    }
}

/// A journal key in words: `kwinrc [Plugins] blurEnabled` (like the apply view), a file's
/// `path [section] key`, a theme's kind; the rest as journalled.
pub(crate) fn key_text(kind: &str, key: &str) -> String {
    let f: Vec<&str> = key.splitn(3, '|').collect();
    match (kind, f.as_slice()) {
        ("kconfig", [file, group, k]) => format!("{file} [{}] {k}", group.replace('/', "][")),
        ("keyfile", [path, "", k]) => format!("{path}: {k}"),
        ("keyfile", [path, sec, k]) => format!("{path} [{sec}] {k}"),
        ("gsettings", [schema, k]) => format!("{schema} {k}"),
        _ => key.to_string(),
    }
}

/// What Undo puts back, in words (files: their copy from before, or removed; keys: the old value
/// or "unset").
pub(crate) fn undo_to(kind: &str, before: Option<&str>) -> String {
    match (kind, before) {
        ("file" | "user_file", Some(_)) => tr("hist.u_restore").to_string(),
        ("file" | "user_file", None) => tr("hist.u_remove").to_string(),
        (_, Some(v)) => widgets::ltr(&short(v)),
        (_, None) => tr("hist.u_unset").to_string(),
    }
}

/// A journalled value for one line of the undo dialog: the first line, at most 60 characters.
fn short(v: &str) -> String {
    let first = v.lines().next().unwrap_or("");
    let mut out: String = first.chars().take(60).collect();
    if out.len() < first.len() || v.lines().nth(1).is_some() {
        out.push('…');
    }
    out
}

pub(crate) fn confirm_undo(st: &Rc<Studio>, run: String) {
    let st2 = st.clone();
    st.spawn(async move {
        let r = run.clone();
        let u = engine::bg(move || apply::plan_undo(&r)).await;
        // one paragraph per line, each in the UI's direction: in Arabic a line starts with a
        // right-to-left mark (else a line whose first letter is Latin turns left to right), the
        // arrow points the reading way and keys / values are isolated left-to-right fragments
        let (start, arrow) = if crate::i18n::is_arabic() { ("\u{200f}• ", "←") } else { ("• ", "→") };
        let mut lines: Vec<String> = u.job.ops.iter().map(|o| format!("{start}{}", crate::i18n::tx(&o.text()))).collect();
        lines.extend(u.user.iter().map(|e| format!("{start}{} {} {arrow} {}", kind_name(&e.kind), widgets::ltr(&key_text(&e.kind, &e.key)), undo_to(&e.kind, e.before.as_deref()))));
        let nothing = u.job.ops.is_empty() && u.user.is_empty();
        let mut body = if nothing { tr("hist.undo_nothing").to_string() } else { lines.join("\n") };
        if !u.not_undone.is_empty() {
            let dot = if crate::i18n::is_arabic() { "\u{200f}· " } else { "· " };
            body.push_str(&format!("\n\n{}\n{}", tr("hist.undo_stays"), u.not_undone.iter().map(|n| format!("{dot}{}", crate::i18n::tx(n))).collect::<Vec<_>>().join("\n")));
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
    let (sc, body) = widgets::page(tr("hist.title"), tr("hist.sub"));
    let spin = widgets::spinner_box(tr("common.loading"));
    body.append(&spin);
    let (st2, body2) = (st.clone(), body.clone());
    st.spawn(async move {
        let (runs, journal, (_, undone)) = engine::bg(|| (apply::runs(), apply::read_journal(), apply::undo_records())).await;
        body2.remove(&spin);
        if runs.is_empty() {
            let s = adw::StatusPage::builder().icon_name("studio-document-open-recent-symbolic").title(tr("hist.none")).description(tr("hist.none_d")).build();
            body2.append(&s);
            return;
        }
        let g = widgets::group(&trf("hist.runs", &[&runs.len()]), "");
        let list = widgets::boxed_list();
        for (n, r) in runs.iter().enumerate() {
            // each changed thing once (the first entry has the value from before the run)
            let mut once = std::collections::HashSet::new();
            let entries: Vec<_> = journal.iter().filter(|e| &e.run == r && once.insert((e.kind.as_str(), e.key.as_str()))).collect();
            let ex = adw::ExpanderRow::new();
            ex.set_title(&widgets::date(r));
            ex.set_subtitle(&crate::i18n::trn("hist.changes", entries.len(), &[r]));
            ex.add_prefix(&widgets::sym("studio-document-open-recent-symbolic"));
            // the newest run starts open
            ex.set_expanded(n == 0);
            // undone already (from History or a page's Undo): say so; Undo stays for a retry
            if undone.contains(r) {
                let l = widgets::status(tr("hist.undone"), Level::Ok);
                l.set_valign(gtk::Align::Center);
                ex.add_suffix(&l);
            }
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
                    // files keep the run id of their backup; everything else its old value
                    Some(v) if matches!(e.kind.as_str(), "file" | "user_file") => trf("hist.backup", &[&widgets::ltr(v)]),
                    Some(v) => trf("hist.before", &[&widgets::ltr(v)]),
                    None => tr("hist.before_none").to_string(),
                };
                let row = widgets::action_row(&format!("{} · {}", kind_name(&e.kind), widgets::ltr(&key_text(&e.kind, &e.key))), &before);
                ex.add_row(&row);
            }
            list.append(&ex);
        }
        g.add(&crate::column::split(&list));
        body2.append(&g);
    });
    sc.upcast()
}

pub fn profiles(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("prof.title"), tr("profx.sub"));
    st.fill_when_ready(&body, |st, ctx, body| {
        let g = widgets::group(tr("prof.this"), tr("profx.this_d"));
        let ex = widgets::action_row(tr("prof.export"), tr("profx.export_d"));
        ex.add_prefix(&widgets::sym("studio-document-save-symbolic"));
        let b = widgets::row_button(tr("prof.export_btn"));
        let w = Rc::downgrade(st);
        let c = ctx.clone();
        b.connect_clicked(move |_| {
            let Some(st) = w.upgrade() else { return };
            // the current default apps are read from this PC (a few small processes): off the UI thread
            let (st2, c2) = (st.clone(), c.clone());
            st.spawn(async move {
                let (cat, tw, states, installed, host) = (c2.cat.clone(), c2.tweaks.clone(), c2.states.clone(), c2.installed.clone(), c2.hostname.clone());
                let p = engine::bg(move || engine::export_from(&cat, &tw, &states, &installed, &host)).await;
                let name = if c2.hostname.is_empty() { "andalus-profile.toml".to_string() } else { format!("andalus-profile-{}.toml", c2.hostname) };
                super::done::export_dialog(&st2, p, &name);
            });
        });
        ex.add_suffix(&b);
        ex.set_activatable_widget(Some(&b));
        g.add(&ex);
        let im = widgets::action_row(tr("prof.import"), tr("profx.import_d"));
        im.add_prefix(&widgets::sym("studio-document-open-symbolic"));
        let b = widgets::row_button(tr("prof.import_btn"));
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            let Some(st) = w.upgrade() else { return };
            let start = glib::user_special_dir(glib::UserDirectory::Documents).filter(|d| d.is_dir()).unwrap_or_else(glib::home_dir);
            let d = gtk::FileDialog::builder().title(tr("prof.import_title")).initial_folder(&gio::File::for_path(start)).modal(true).build();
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
        let cols = crate::column::Cols::new();
        cols.append(&g);

        // (name, profile, remembered, catalog preset)
        let mut list: Vec<(String, Profile, bool, bool)> = vec![];
        if let Some(p) = crate::config::last_profile() {
            list.push((crate::config::display_name(&p.name), p, true, false));
        }
        let lang = crate::i18n::lang();
        for (id, mut p) in Profile::builtin() {
            let name = if p.name.is_empty() { id.clone() } else { p.name_in(&id, lang).to_string() };
            // shown translated; the profile itself keeps its English name (it names the snapshot)
            p.description = p.description_in(&id, lang).to_string();
            list.push((name, p, false, false));
        }
        for pid in ["andalus", "essentials", "gamer", "creator"] {
            if let Some(pr) = ctx.cat.preset(pid) {
                let name = crate::i18n::try_tr(&format!("preset.{pid}")).unwrap_or(pr.name_in(lang)).to_string();
                list.push((name, Profile { name: pr.name.clone(), description: pr.description_in(lang).to_string(), presets: vec![pid.into()], ..Default::default() }, false, true));
            }
        }
        let g = widgets::group(tr("prof.known"), tr("prof.known_d"));
        for (name, p, last, preset) in list {
            // what it holds, counted; the description (an ingredient list) in the tooltip
            let mut apps: std::collections::BTreeSet<String> = p.apps.iter().cloned().collect();
            for pid in &p.presets {
                apps.extend(ctx.cat.preset_apps(pid).unwrap_or_default());
            }
            let mut parts = vec![];
            if !apps.is_empty() {
                parts.push(crate::i18n::trn("tiles.apps", apps.len(), &[]));
            }
            if !p.tweaks.is_empty() {
                parts.push(crate::i18n::trn("tiles.settings", p.tweaks.len(), &[]));
            }
            if p.look.is_some() {
                parts.push(tr("p6.with_look").to_string());
            }
            let counts = parts.join(" · ");
            let sub = if last { format!("{} · {counts}", tr("prof.last")) } else if counts.is_empty() { p.description.clone() } else { counts };
            let r = widgets::action_row(&name, &sub);
            if !p.description.is_empty() {
                r.set_tooltip_text(Some(&p.description));
            }
            r.add_prefix(&crate::visual::profile_picture(&ctx.cat, &ctx.tweaks, &p, if last { "studio-starred-symbolic" } else { "studio-profile-symbolic" }));
            // on a page called Profiles only the different kind is marked
            if preset {
                r.add_suffix(&widgets::badge(tr("prof.k_preset"), ""));
            }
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
        cols.append(&g);
        body.append(&cols);
    });
    sc.upcast()
}
