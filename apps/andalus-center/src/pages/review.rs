//! Step 9, Review: the full plan, grouped (packages ±, Flatpak, AUR, files, services, user
//! settings, warnings) and whether a password will be asked. Nothing changes until "Apply".
use crate::changes::{self, Mark};
use crate::engine::{self, Ctx};
use crate::i18n::{tr, trf, tx};
use crate::studio::{Mode, Pending, Studio};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::plan::Plan;
use andalus_core::tweaks::Action;
use std::rc::Rc;

/// A tweak's name in the current language (`app:<id>` = an app's setup).
fn tweak_name(ctx: &Ctx, id: &str, en: &str) -> String {
    let lang = crate::i18n::lang();
    match id.strip_prefix("app:") {
        Some(app) => andalus_core::l10n::setup_name(lang, app, ctx.cat.app(app).map_or(en.trim_end_matches(": setup"), |a| a.name.as_str())),
        None => ctx.tweak(id).map(|t| t.name_in(lang)).unwrap_or_else(|| en.to_string()),
    }
}

/// Is this plan entry a desktop look option (its own group on this page)?
fn is_look(ctx: &Ctx, id: &str) -> bool {
    ctx.tweak(id).is_some_and(Ctx::is_look)
}

/// The plan's settings for "Technical details", one entry per setting (never one per step):
/// (tweak id, name, what its steps do, needs the password). Look options are left out:
/// `look_group` lists them.
fn settings(ctx: &Ctx, plan: &Plan) -> Vec<(String, String, Vec<String>, bool)> {
    let mut v = vec![];
    for tc in plan.tweaks.iter().filter(|tc| !is_look(ctx, &tc.id)) {
        let name = tweak_name(ctx, &tc.id, &tc.name);
        let actions: Vec<Action> = match tc.id.strip_prefix("app:") {
            Some(app) => ctx.cat.app(app).map(|a| a.setup.clone()).unwrap_or_default(),
            None => ctx.tweak(&tc.id).map(|t| t.actions.clone()).unwrap_or_default(),
        };
        let mut ops: Vec<String> = vec![];
        for &i in &tc.actions {
            if let Some(a) = actions.get(i) {
                let t = tx(&a.text());
                if !ops.contains(&t) {
                    ops.push(t);
                }
            }
        }
        v.push((tc.id.clone(), name, ops, tc.root));
    }
    v
}

/// The look changes, one row per part: "Icons: Papirus", what it needs, and (opened) each
/// setting it writes. Returns the group, the number of settings and (row, group, its subtitle)
/// for `look_now`.
type LookRows = Vec<(adw::ExpanderRow, String, String, String)>;
fn look_group(ctx: &Ctx, plan: &Plan) -> Option<(adw::PreferencesGroup, usize, LookRows)> {
    let lang = crate::i18n::lang();
    let items: Vec<_> = plan.tweaks.iter().filter(|tc| is_look(ctx, &tc.id)).collect();
    if items.is_empty() {
        return None;
    }
    let g = widgets::group(&trf("rev.look", &[&items.len()]), tr("rev.look_d"));
    let mut n = 0;
    let mut rows = vec![];
    for tc in items {
        let Some(t) = ctx.tweak(&tc.id) else { continue };
        let part = t.choice.as_deref().and_then(|c| ctx.look.choice(c)).map(|c| c.name_in(lang).to_string()).unwrap_or_default();
        let opt = t.name_in(lang);
        let opt = if crate::i18n::is_arabic() && !opt.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) { format!("\u{2068}{opt}\u{2069}") } else { opt.to_string() };
        let row = adw::ExpanderRow::new();
        row.set_use_markup(false);
        row.set_title(&if part.is_empty() { opt.clone() } else { format!("{part}: {opt}") });
        let mut sub = trf("rev.look_steps", &[&tc.actions.len()]);
        let apps: Vec<String> = t.requires_apps.iter().filter(|a| !ctx.installed.contains_key(a.as_str())).filter_map(|a| ctx.cat.app(a)).map(crate::i18n::app_name).collect();
        if !apps.is_empty() {
            sub = format!("{sub} · {}", trf("rev.look_pkgs", &[&apps.join(if crate::i18n::is_arabic() { "، " } else { ", " })]));
        }
        row.set_subtitle(&sub);
        row.add_prefix(&widgets::sym("studio-preferences-desktop-appearance-symbolic"));
        for &i in &tc.actions {
            if let Some(a) = t.actions.get(i) {
                let r = widgets::action_row(&tx(&a.text()), "");
                r.add_css_class("plan-step");
                row.add_row(&r);
            }
        }
        n += tc.actions.len();
        g.add(&row);
        if let Some(c) = &t.choice {
            rows.push((row, c.clone(), sub, t.id.clone()));
        }
    }
    Some((g, n, rows))
}

/// What each look part is now, read off the UI thread, put in front of its subtitle.
fn look_now(st: &Rc<Studio>, ctx: &Rc<Ctx>, rows: LookRows) {
    let (look, tw, sys) = (ctx.look.clone(), ctx.tweaks.clone(), ctx.sys.clone());
    let groups: Vec<String> = rows.iter().map(|r| r.1.clone()).collect();
    let ctx = ctx.clone();
    st.spawn(async move {
        let now = engine::bg(move || groups.iter().map(|g| (g.clone(), look.current(g, &tw, &sys))).collect::<Vec<_>>()).await;
        for ((row, _, sub, id), (g, c)) in rows.iter().zip(now) {
            // already this option, with a few of its settings still different
            if c.option.as_ref() == Some(id) {
                row.set_subtitle(&format!("{} · {sub}", tr("rev.look_partly")));
                continue;
            }
            let name = c.option.as_deref().and_then(|o| ctx.tweak(o)).map(|t| t.name_in(crate::i18n::lang()).to_string()).or(c.value.filter(|v| !v.is_empty()).map(|v| widgets::ltr(&v)));
            let name = name.or_else(|| ctx.look.default_option(&g, &ctx.tweaks).map(|t| t.name_in(crate::i18n::lang()).to_string()));
            if let Some(n) = name {
                row.set_subtitle(&format!("{} · {sub}", trf("rev.look_now", &[&n])));
            }
        }
    });
}

/// A removed package by name: the catalog app or the distribution's own app it belongs to, else
/// the package itself.
fn removed_name(ctx: &Ctx, pkg: &str) -> String {
    if let Some(a) = ctx.cat.apps.iter().find(|a| a.packages.pacman.iter().chain(&a.packages.aur).any(|p| p == pkg)) {
        return crate::i18n::app_name(a);
    }
    if let Some(p) = ctx.cat.preinstalled.iter().find(|p| p.packages.iter().any(|x| x == pkg)) {
        let n = p.name_in(crate::i18n::lang());
        return if n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) { n.to_string() } else { widgets::ltr(n) };
    }
    widgets::ltr(pkg)
}

/// Every app the plan removes, by name, once each, in plan order: "Konsole, Dolphin, …".
pub fn removed_names(ctx: &Ctx, plan: &Plan) -> String {
    let mut v: Vec<String> = vec![];
    for r in &plan.remove {
        let n = removed_name(ctx, &r.package);
        if !v.contains(&n) {
            v.push(n);
        }
    }
    if crate::i18n::is_arabic() {
        // right to left even when every name is Latin (the first one on the right)
        format!("\u{200f}{}", v.join("، "))
    } else {
        v.join(", ")
    }
}

fn list_group(title: &str, desc: &str, rows: &[(String, String)], icon: &str, icon_class: &str) -> adw::PreferencesGroup {
    let g = widgets::group(title, desc);
    for (t, s) in rows {
        let r = widgets::action_row(t, s);
        r.set_title_lines(3);
        if !icon.is_empty() {
            let i = widgets::sym(icon);
            if !icon_class.is_empty() {
                i.add_css_class(icon_class);
            }
            r.add_prefix(&i);
        }
        g.add(&r);
    }
    g
}

fn chip_group(title: &str, desc: &str, items: &[String], kind: &str) -> adw::PreferencesGroup {
    let g = widgets::group(title, desc);
    let c = widgets::chips(items, kind);
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("card");
    b.add_css_class("inset");
    b.append(&c);
    g.add(&b);
    g
}

/// The confirm dialog's content: the icons of the apps to install, then one line each for what is
/// installed, removed (by name) and set, and the password.
fn confirm_summary(ctx: &Ctx, apps: &[&(String, String, bool)], removing: &str, n_settings: usize, pw: Option<&str>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 10);
    b.add_css_class("chg-confirm");
    if !apps.is_empty() {
        let strip = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        strip.set_halign(gtk::Align::Center);
        const SHOWN: usize = 8;
        for (id, name, _) in apps.iter().take(SHOWN) {
            let i = changes::app_icon(ctx, Some(id), name, 28);
            i.set_tooltip_text(Some(name));
            strip.append(&i);
        }
        if apps.len() > SHOWN {
            let more = label(&format!("+{}", apps.len() - SHOWN), &["chg-confirm-more"]);
            more.set_direction(gtk::TextDirection::Ltr);
            more.set_valign(gtk::Align::Center);
            more.set_wrap(false);
            strip.append(&more);
        }
        b.append(&strip);
    }
    let line = |icon: &str, text: &str, class: &str| {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        h.add_css_class("chg-confirm-line");
        let i = gtk::Image::from_icon_name(icon);
        i.set_valign(gtk::Align::Start);
        i.set_margin_top(2);
        if !class.is_empty() {
            i.add_css_class(class);
        }
        h.append(&i);
        let l = label(text, &[]);
        l.set_hexpand(true);
        h.append(&l);
        h
    };
    if !apps.is_empty() {
        b.append(&line("studio-folder-download-symbolic", &trf("a6.c_install", &[&apps.len()]), ""));
    }
    if !removing.is_empty() {
        b.append(&line("studio-list-remove-symbolic", removing, "level-fail"));
    }
    if n_settings > 0 {
        b.append(&line("studio-preferences-system-symbolic", &trf("a6.c_settings", &[&n_settings]), ""));
    }
    if let Some(pw) = pw {
        b.append(&line("studio-system-lock-screen-symbolic", pw, ""));
    }
    b
}

fn render(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box, plan: &Plan) {
    let wizard = st.mode.get() == Mode::Wizard;
    let mut tech_slot: Option<gtk::Expander> = None;
    if plan.is_empty() {
        let s = adw::StatusPage::builder()
            .icon_name("studio-object-select-symbolic")
            .title(tr("rev.empty"))
            .description(trf("rev.empty_d", &[&plan.apps_selected, &plan.apps_present, &plan.tweaks_ok.len()]))
            .build();
        s.add_css_class("compact");
        body.append(&s);
        if wizard {
            st.set_next(tr("rev.finish"), "suggested");
            st.next_sensitive(true);
            let w = Rc::downgrade(st);
            st.on_next(move || {
                if let Some(st) = w.upgrade() {
                    let mut s = st.settings.borrow_mut();
                    s.setup_done = true;
                    s.save();
                    drop(s);
                    st.set_mode(Mode::Center, "dashboard");
                }
            });
        } else {
            st.show_next(false);
        }
    } else {
        // summary; the settings tile counts like the confirm dialog and Done (changes::settings_count)
        let set = settings(ctx, plan);
        let look = look_group(ctx, plan);
        let tweaks_shown: Vec<&andalus_core::plan::TweakChange> = plan.tweaks.iter().filter(|tc| !is_look(ctx, &tc.id)).collect();
        let n_settings = changes::settings_count(plan);
        let pk_add = plan.pacman.len() + plan.aur.len() + plan.flatpak.len();
        let set_label = if plan.defaults.is_empty() { tr("rev.s_settings").to_string() } else { format!("{} · {}", tr("rev.s_settings"), tr("p6.incl_defaults")) };
        let row = widgets::stats(&[
            (plan.apps.len().to_string(), tr("rev.s_apps")),
            (if plan.remove.is_empty() { format!("+{pk_add}") } else { format!("+{pk_add}  −{}", plan.remove.len()) }, tr("rev.s_packages")),
            (n_settings.to_string(), &set_label),
            // paru asks again (sudo, in its terminal) for the AUR builds
            ((if plan.paru_asks_password() && !st.ch.borrow().skip_aur {
                tr("rev.pw_aur")
            } else if plan.needs_root() {
                tr("rev.pw_once")
            } else {
                tr("rev.pw_none")
            })
            .to_string(), tr("rev.s_password")),
        ]);
        row.add_css_class("plan-summary");
        body.append(&row);
        // removals are ticked by default (checked = removed): say by name what goes, before anything else
        if !plan.remove.is_empty() {
            body.append(&widgets::notice(engine::Level::Warn, tr("rev.will_remove"), &removed_names(ctx, plan)));
        }
        // the Andalus Studio parts of the desktop are left out: say why, and where to get it
        if plan.tweaks_skipped.iter().any(|(_, why)| why.key == "cond_no_studio") {
            body.append(&widgets::notice(engine::Level::Warn, tr("desk.no_studio"), tr("desk.no_studio_d")));
        }
        if plan.needs_root() && !ctx.helper {
            let msg = if st.fake.is_some() { tr("rev.no_helper_fake") } else { tr("rev.no_helper") };
            body.append(&widgets::notice(engine::Level::Warn, "", msg));
        }
        if !plan.pacman.is_empty() || !plan.aur.is_empty() || plan.has_drivers() {
            let n = label(tr("rev.update_first"), &["page-note"]);
            body.append(&n);
        }
        // the apps first, as cards with their icons; then removals, default apps, settings and
        // the look; package names, files and services are under "Technical details"
        if !plan.apps.is_empty() {
            let g = changes::grid();
            for a in &plan.apps {
                let name = ctx.cat.app(&a.id).map(crate::i18n::app_name).unwrap_or_else(|| a.name.clone());
                // an app the profile did not pick says which chosen setting needs it
                let cap = match &a.needed_by {
                    Some(t) => trf("rev.app_needed", &[&tx(t)]),
                    None => changes::app_caption(ctx, &a.id, &a.via),
                };
                let card = changes::Card::new(changes::app_icon(ctx, Some(&a.id), &name, 32), &name, &cap, Mark::None);
                card.child.set_tooltip_text(changes::app_tooltip(ctx, &a.id).as_deref());
                g.append(&card.child);
            }
            body.append(&changes::section(tr("a6.r_install"), plan.apps.len(), "", &g));
        }
        let gone = changes::removed(ctx, plan);
        if !gone.is_empty() {
            let g = changes::grid();
            for r in &gone {
                g.append(&changes::Card::new(changes::app_icon(ctx, r.app.as_deref(), &r.name, 32), &r.name, &r.why, Mark::Remove).child);
            }
            body.append(&changes::section(tr("a6.r_remove"), gone.len(), tr("rev.remove_d"), &g));
        }
        if !plan.defaults.is_empty() {
            let g = changes::grid();
            for d in &plan.defaults {
                let name = ctx.cat.app(&d.app).map(crate::i18n::app_name).unwrap_or_else(|| d.name.clone());
                let role = super::apps::role_name(ctx, &d.role);
                let kept: Vec<String> = d.kept.iter().map(tx).collect();
                let cap = if kept.is_empty() { role.to_string() } else { format!("{role} · {}", trf("rev.default_kept", &[&kept.join(if crate::i18n::is_arabic() { "، " } else { ", " })])) };
                g.append(&changes::Card::new(changes::app_icon(ctx, Some(&d.app), &name, 32), &name, &cap, Mark::None).child);
            }
            body.append(&changes::section(tr("a6.r_defaults"), plan.defaults.len(), tr("rev.defaults_d"), &g));
        }
        if !tweaks_shown.is_empty() {
            let g = changes::grid();
            for tc in &tweaks_shown {
                let name = tweak_name(ctx, &tc.id, &tc.name);
                let card = changes::Card::new(changes::tweak_icon(ctx, &tc.id, 32), &name, &changes::tweak_caption(ctx, &tc.id), if tc.root { Mark::Lock } else { Mark::None });
                if tc.root {
                    card.child.set_tooltip_text(Some(tr("a6.r_lock")));
                }
                g.append(&card.child);
            }
            let hint = if tweaks_shown.iter().any(|t| t.root) { tr("a6.r_settings_d") } else { "" };
            body.append(&changes::section(tr("a6.r_settings"), tweaks_shown.len(), hint, &g));
        }
        if let Some((g, _, rows)) = look {
            body.append(&g);
            look_now(st, ctx, rows);
        }
        if !plan.aur.is_empty() {
            let g = chip_group(&trf("rev.aur", &[&plan.aur.len()]), tr("rev.aur_d"), &plan.aur, "add");
            let term = crate::runner::terminal();
            let sub = match term {
                Some(t) => trf("rev.aur_term", &[&t]),
                None => tr("rev.aur_noterm").to_string(),
            };
            let sw = widgets::switch_row(tr("rev.aur_switch"), &sub, !st.ch.borrow().skip_aur && term.is_some());
            sw.set_sensitive(term.is_some());
            if term.is_none() {
                st.ch.borrow_mut().skip_aur = true;
            }
            let w = Rc::downgrade(st);
            sw.connect_active_notify(move |s| {
                if let Some(st) = w.upgrade() {
                    st.ch.borrow_mut().skip_aur = !s.is_active();
                }
            });
            g.add(&sw);
            g.add(&crate::apply_view::aur_guide(&plan.aur, false));
            body.append(&g);
        }
        // the technical side, for whoever wants to check it: packages, files, services
        let tech = gtk::Box::new(gtk::Orientation::Vertical, 20);
        tech.set_margin_top(12);
        if !plan.pacman.is_empty() {
            tech.append(&chip_group(&trf("rev.pacman", &[&plan.pacman.len()]), tr("rev.pacman_d"), &plan.pacman, "add"));
        }
        if !plan.flatpak.is_empty() {
            tech.append(&chip_group(&trf("rev.flatpak", &[&plan.flatpak.len()]), tr("rev.flatpak_d"), &plan.flatpak, "add"));
        }
        if !plan.remove.is_empty() {
            let pk: Vec<String> = plan.remove.iter().map(|r| r.package.clone()).collect();
            tech.append(&chip_group(&trf("rev.remove", &[&pk.len()]), tr("rev.remove_d"), &pk, "del"));
        }
        if !plan.webapps.is_empty() {
            let rows: Vec<(String, String)> = plan.webapps.iter().map(|(id, url)| (ctx.cat.app(id).map(crate::i18n::app_name).unwrap_or_else(|| id.clone()), widgets::ltr(url))).collect();
            tech.append(&list_group(&trf("rev.web", &[&rows.len()]), tr("rev.web_d"), &rows, "studio-web-browser-symbolic", ""));
        }
        if !set.is_empty() {
            // one row per setting with its own icon; its steps (services, files, keys) in the subtitle
            let g = widgets::group(&trf("p6.tech_settings", &[&set.len()]), tr("p6.tech_settings_d"));
            for (id, name, ops, root) in &set {
                let r = widgets::action_row(name, &ops.join("\n"));
                r.set_subtitle_lines(0);
                r.add_prefix(&changes::tweak_icon(ctx, id, 32));
                if *root {
                    let lock = widgets::sym("studio-system-lock-screen-symbolic");
                    lock.add_css_class("dim-label");
                    lock.set_tooltip_text(Some(tr("a6.r_lock")));
                    r.add_suffix(&lock);
                }
                g.add(&r);
            }
            if !plan.defaults.is_empty() {
                let lines: Vec<String> = plan.defaults.iter().map(|d| tx(&d.action.text())).collect();
                let r = widgets::action_row(tr("a6.r_defaults"), &lines.join("\n"));
                r.set_subtitle_lines(0);
                r.add_prefix(&changes::tweak_icon(ctx, "defaults", 32));
                g.add(&r);
            }
            tech.append(&g);
        }
        let l = label(&plan.to_string(), &["mono", "plan-text"]);
        l.set_selectable(true);
        l.set_direction(gtk::TextDirection::Ltr);
        let pt = gtk::Expander::new(Some(tr("rev.as_text")));
        l.set_margin_top(8);
        pt.set_child(Some(&l));
        tech.append(&pt);
        let exp = gtk::Expander::new(Some(tr("a6.r_tech")));
        exp.add_css_class("chg-tech");
        exp.set_child(Some(&tech));
        tech_slot = Some(exp);
        st.set_next(tr("rev.apply"), "suggested");
        // like `andalus apply`: no system part without the installed helper (a simulation may run)
        let blocked = plan.needs_root() && !ctx.helper && st.fake.is_none();
        st.next_sensitive(!blocked);
        let w = Rc::downgrade(st);
        let needs_root = plan.needs_root();
        let n_aur = plan.aur.len();
        let removing = if plan.remove.is_empty() { String::new() } else { trf("rev.confirm_remove", &[&removed_names(ctx, plan)]) };
        let apps: Vec<(String, String, bool)> = plan.apps.iter().map(|a| (a.id.clone(), ctx.cat.app(&a.id).map(crate::i18n::app_name).unwrap_or_else(|| a.name.clone()), a.via == "aur")).collect();
        let ctx2 = ctx.clone();
        let confirm: Rc<dyn Fn()> = Rc::new(move || {
            let Some(st) = w.upgrade() else { return };
            // the AUR switch may have been turned off after the plan was shown
            let skip_aur = st.ch.borrow().skip_aur;
            let pw = if n_aur > 0 && !skip_aur { tr("rev.confirm_pw_aur") } else { tr("rev.confirm_pw") };
            let apps: Vec<&(String, String, bool)> = apps.iter().filter(|a| !(skip_aur && a.2)).collect();
            let d = adw::AlertDialog::new(Some(tr("rev.confirm")), Some(tr("a6.c_body")));
            d.set_extra_child(Some(&confirm_summary(&ctx2, &apps, &removing, n_settings, needs_root.then_some(pw))));
            d.add_response("cancel", tr("common.cancel"));
            d.add_response("apply", tr("rev.apply"));
            d.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
            d.set_default_response(Some("apply"));
            d.set_close_response("cancel");
            let w = Rc::downgrade(&st);
            d.connect_response(None, move |_, r| {
                if r == "apply" {
                    if let Some(st) = w.upgrade() {
                        st.apply.replace(None);
                        st.go("apply");
                    }
                }
            });
            d.present(Some(&st.win));
        });
        let c = confirm.clone();
        st.on_next(move || c());
        // screenshots: `ANDALUS_CENTER_SHOT_CONFIRM=1` opens the confirm dialog once the plan is shown
        if st.fake.is_some() && std::env::var_os("ANDALUS_CENTER_SHOT_CONFIRM").is_some() {
            gtk::glib::idle_add_local_once(move || confirm());
        }
    }
    // what could not be checked, warnings, suggestions, what is already fine
    if !plan.warnings.is_empty() {
        let rows: Vec<(String, String)> = plan.warnings.iter().map(|w| (tx(w), String::new())).collect();
        body.append(&list_group(tr("rev.warnings"), "", &rows, "studio-dialog-warning-symbolic", "level-warn"));
    }
    if !plan.unknown.is_empty() {
        let rows: Vec<(String, String)> = plan.unknown.iter().map(|(id, d)| (tx(d), tweak_name(ctx, id, id))).collect();
        body.append(&list_group(tr("rev.unknown"), tr("rev.unknown_d"), &rows, "studio-dialog-question-symbolic", "level-info"));
    }
    if !plan.suggestions.is_empty() {
        // a known suggestion in plain words; the command-level text stays in "as text" below
        let rows: Vec<(String, String)> = plan
            .suggestions
            .iter()
            .map(|w| match (w.key, w.arg_in(0, crate::i18n::lang())) {
                ("repo_now", Some(app)) => (trf("p6.repo_now", &[&app]), String::new()),
                _ => (tx(w), String::new()),
            })
            .collect();
        body.append(&list_group(tr("rev.suggestions"), tr("rev.suggestions_d"), &rows, "studio-dialog-information-symbolic", "level-info"));
    }
    if !plan.tweaks_ok.is_empty() || !plan.tweaks_skipped.is_empty() || !plan.tweaks_covered.is_empty() {
        let name = |id: &str| tweak_name(ctx, id, id);
        let mut items: Vec<String> = plan.tweaks_ok.iter().map(|id| name(id)).collect();
        items.extend(plan.tweaks_covered.iter().map(|(id, by)| trf("rev.covered", &[&name(id), &tx(by)])));
        items.extend(plan.tweaks_skipped.iter().map(|(id, why)| format!("{} ({}) — {}", name(id), tx(why), tr("rev.not_here"))));
        body.append(&chip_group(tr("rev.already"), tr("rev.already_d"), &items, "names"));
    }
    match tech_slot {
        Some(exp) => body.append(&exp),
        None => {
            let exp = gtk::Expander::new(Some(tr("rev.as_text")));
            let l = label(&plan.to_string(), &["mono", "plan-text"]);
            l.set_selectable(true);
            l.set_margin_top(8);
            l.set_direction(gtk::TextDirection::Ltr);
            exp.set_child(Some(&l));
            body.append(&exp);
        }
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("rev.title"), tr("rev.sub"));
    // a plan from an earlier visit is never applied: only the one this page shows
    *st.plan.borrow_mut() = None;
    st.next_sensitive(false);
    if st.mode.get() == Mode::Wizard {
        st.set_next(tr("rev.apply"), "suggested");
        st.next_sensitive(false);
    } else {
        st.set_next(tr("rev.apply"), "suggested");
        st.next_sensitive(false);
        if let Some(Pending::Profile { title, .. }) = st.pending.borrow().as_ref() {
            body.append(&label(&trf("rev.for", &[&crate::config::display_name(title)]), &["page-note"]));
        }
    }
    st.fill_when_ready(&body, |st, ctx, body| {
        if st.mode.get() == Mode::Wizard {
            let p = st.ch.borrow().profile(ctx);
            *st.pending.borrow_mut() = Some(Pending::Profile { profile: p, setup: true, title: tr("rev.setup").into() });
        }
        let pending = st.pending.borrow().clone();
        let Some(Pending::Profile { profile, .. }) = pending else {
            body.append(&label(tr("rev.nothing"), &["dim"]));
            return;
        };
        let spin = widgets::spinner_box(tr("rev.working"));
        body.append(&spin);
        let (st2, ctx2, body2) = (st.clone(), ctx.clone(), body.clone());
        st.spawn(async move {
            let r = engine::plan(&ctx2, profile).await;
            body2.remove(&spin);
            // the user may have left the page meanwhile
            if *st2.page.borrow() != "review" {
                return;
            }
            match r {
                Ok(plan) => {
                    render(&st2, &ctx2, &body2, &plan);
                    *st2.plan.borrow_mut() = Some(plan);
                }
                Err(e) => {
                    body2.append(&label(&trf("rev.error", &[&e]), &["level-fail"]));
                }
            }
        });
    });
    sc.upcast()
}
