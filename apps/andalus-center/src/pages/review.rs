//! Step 9, Review: the full plan, grouped (packages ±, Flatpak, AUR, files, services, user
//! settings, warnings) and whether a password will be asked. Nothing changes until "Apply".
use crate::engine::{self, Ctx};
use crate::i18n::{tr, trf, tx};
use crate::studio::{Mode, Pending, Studio};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::plan::Plan;
use andalus_core::tweaks::Action;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Files,
    Services,
    System,
    User,
}

fn kind(a: &Action) -> Kind {
    match a {
        Action::File { .. } if a.needs_root() => Kind::Files,
        Action::Service { user: false, .. } => Kind::Services,
        _ if !a.needs_root() => Kind::User,
        _ => Kind::System,
    }
}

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

/// The plan's tweak actions, sorted into the review groups: (kind, description, tweak name).
/// Look options are left out: `look_group` lists them.
fn settings(ctx: &Ctx, plan: &Plan) -> Vec<(Kind, String, String)> {
    let mut v = vec![];
    for tc in plan.tweaks.iter().filter(|tc| !is_look(ctx, &tc.id)) {
        let name = tweak_name(ctx, &tc.id, &tc.name);
        let actions: Vec<Action> = match tc.id.strip_prefix("app:") {
            Some(app) => ctx.cat.app(app).map(|a| a.setup.clone()).unwrap_or_default(),
            None => ctx.tweak(&tc.id).map(|t| t.actions.clone()).unwrap_or_default(),
        };
        for &i in &tc.actions {
            if let Some(a) = actions.get(i) {
                v.push((kind(a), tx(&a.text()), name.clone()));
            }
        }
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

fn render(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box, plan: &Plan) {
    let wizard = st.mode.get() == Mode::Wizard;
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
        // summary; the settings tile counts the rows the lists below show (one per change, plus
        // one per default app), not the tweaks they come from
        let set = settings(ctx, plan);
        let look = look_group(ctx, plan);
        let n_settings = set.len() + plan.defaults.len() + look.as_ref().map_or(0, |l| l.1);
        let pk_add = plan.pacman.len() + plan.aur.len() + plan.flatpak.len();
        let row = widgets::stats(&[
            (plan.apps.len().to_string(), tr("rev.s_apps")),
            (format!("+{pk_add}  −{}", plan.remove.len()), tr("rev.s_packages")),
            (n_settings.to_string(), tr("rev.s_settings")),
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
        if let Some((g, _, rows)) = look {
            body.append(&g);
            look_now(st, ctx, rows);
        }
        if !plan.apps.is_empty() {
            let g = widgets::group(&trf("rev.apps", &[&plan.apps.len()]), "");
            for a in &plan.apps {
                // an app the profile did not pick says which chosen setting needs it
                let items = widgets::ltr(&a.items.join("  "));
                let sub = match &a.needed_by {
                    Some(t) => format!("{items}\n{}", trf("rev.app_needed", &[&tx(t)])),
                    None => items,
                };
                let r = widgets::action_row(&ctx.cat.app(&a.id).map(crate::i18n::app_name).unwrap_or_else(|| a.name.clone()), &sub);
                r.set_subtitle_lines(3);
                // a plan is a list of names: no app icons here
                // where it comes from, only when it is not the repositories
                let via = match a.via.as_str() {
                    "aur" => Some("AUR"),
                    "flatpak" => Some("Flatpak"),
                    "webapp" => Some(tr("apps.webapp")),
                    _ => None,
                };
                if let Some(v) = via {
                    r.add_suffix(&widgets::badge(v, ""));
                }
                g.add(&r);
            }
            body.append(&g);
        }
        if !plan.pacman.is_empty() {
            body.append(&chip_group(&trf("rev.pacman", &[&plan.pacman.len()]), tr("rev.pacman_d"), &plan.pacman, "add"));
        }
        if !plan.remove.is_empty() {
            let rows: Vec<(String, String)> = plan
                .remove
                .iter()
                .map(|r| {
                    let why = match r.reason.key {
                        "replaced_by" => trf("apps.replaced_by", &[&r.reason.arg_in(0, crate::i18n::lang()).unwrap_or_default()]),
                        "in_profile" => tr("rev.why_profile").into(),
                        "orphan" => tr("rev.why_orphan").into(),
                        _ => tx(&r.reason),
                    };
                    // the app by name; its package and the reason below
                    let name = removed_name(ctx, &r.package);
                    let pkg = widgets::ltr(&r.package);
                    if name == pkg { (name, why) } else { (name, format!("{pkg} · {why}")) }
                })
                .collect();
            body.append(&list_group(&trf("rev.remove", &[&plan.remove.len()]), tr("rev.remove_d"), &rows, "studio-list-remove-symbolic", "level-fail"));
        }
        // one default app per job, and what stays installed beside it
        if !plan.defaults.is_empty() {
            let rows: Vec<(String, String)> = plan
                .defaults
                .iter()
                .map(|d| {
                    let role = super::apps::role_name(ctx, &d.role);
                    let name = ctx.cat.app(&d.app).map(crate::i18n::app_name).unwrap_or_else(|| d.name.clone());
                    let kept: Vec<String> = d.kept.iter().map(tx).collect();
                    let sub = if kept.is_empty() { tr("rev.default_d").to_string() } else { trf("rev.default_kept", &[&kept.join(if crate::i18n::is_arabic() { "، " } else { ", " })]) };
                    (format!("{role}: {name}"), sub)
                })
                .collect();
            body.append(&list_group(&trf("rev.defaults", &[&rows.len()]), tr("rev.defaults_d"), &rows, "studio-object-select-symbolic", ""));
        }
        if !plan.flatpak.is_empty() {
            body.append(&chip_group(&trf("rev.flatpak", &[&plan.flatpak.len()]), tr("rev.flatpak_d"), &plan.flatpak, "add"));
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
        if !plan.webapps.is_empty() {
            let rows: Vec<(String, String)> = plan.webapps.iter().map(|(id, url)| (ctx.cat.app(id).map(crate::i18n::app_name).unwrap_or_else(|| id.clone()), widgets::ltr(url))).collect();
            body.append(&list_group(&trf("rev.web", &[&rows.len()]), tr("rev.web_d"), &rows, "studio-web-browser-symbolic", ""));
        }
        for (k, title, desc, icon) in [
            (Kind::Files, "rev.files", "rev.files_d", "studio-text-x-generic-symbolic"),
            (Kind::Services, "rev.services", "rev.services_d", "studio-system-run-symbolic"),
            (Kind::System, "rev.system", "rev.system_d", "studio-preferences-system-symbolic"),
            (Kind::User, "rev.user", "rev.user_d", "studio-user-home-symbolic"),
        ] {
            let rows: Vec<(String, String)> = set.iter().filter(|(kk, _, _)| *kk == k).map(|(_, d, n)| (d.clone(), n.clone())).collect();
            if !rows.is_empty() {
                let t = match title {
                    "rev.files" => trf("rev.files", &[&rows.len()]),
                    "rev.services" => trf("rev.services", &[&rows.len()]),
                    "rev.system" => trf("rev.system", &[&rows.len()]),
                    _ => trf("rev.user", &[&rows.len()]),
                };
                let d = match desc {
                    "rev.files_d" => tr("rev.files_d"),
                    "rev.services_d" => tr("rev.services_d"),
                    "rev.system_d" => tr("rev.system_d"),
                    _ => tr("rev.user_d"),
                };
                body.append(&list_group(&t, d, &rows, icon, ""));
            }
        }
        st.set_next(tr("rev.apply"), "suggested");
        // like `andalus apply`: no system part without the installed helper (a simulation may run)
        let blocked = plan.needs_root() && !ctx.helper && st.fake.is_none();
        st.next_sensitive(!blocked);
        let w = Rc::downgrade(st);
        let needs_root = plan.needs_root();
        let (n_aur, n_remove) = (plan.aur.len(), plan.remove.len());
        let removing = if plan.remove.is_empty() { String::new() } else { trf("rev.confirm_remove", &[&removed_names(ctx, plan)]) };
        st.on_next(move || {
            let Some(st) = w.upgrade() else { return };
            // the AUR switch may have been turned off after the plan was shown
            let skip_aur = st.ch.borrow().skip_aur;
            let add = if skip_aur { pk_add - n_aur } else { pk_add };
            let summary = trf("rev.confirm_d", &[&add, &n_remove, &n_settings]);
            let pw = if n_aur > 0 && !skip_aur { tr("rev.confirm_pw_aur") } else { tr("rev.confirm_pw") };
            let mut body = summary;
            if !removing.is_empty() {
                body = format!("{body}\n\n{removing}");
            }
            if needs_root {
                body = format!("{body}\n\n{pw}");
            }
            let d = adw::AlertDialog::new(Some(tr("rev.confirm")), Some(&body));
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
        let rows: Vec<(String, String)> = plan.suggestions.iter().map(|w| (tx(w), String::new())).collect();
        body.append(&list_group(tr("rev.suggestions"), tr("rev.suggestions_d"), &rows, "studio-dialog-information-symbolic", "level-info"));
    }
    if !plan.tweaks_ok.is_empty() || !plan.tweaks_skipped.is_empty() || !plan.tweaks_covered.is_empty() {
        let name = |id: &str| tweak_name(ctx, id, id);
        let mut items: Vec<String> = plan.tweaks_ok.iter().map(|id| name(id)).collect();
        items.extend(plan.tweaks_covered.iter().map(|(id, by)| trf("rev.covered", &[&name(id), &tx(by)])));
        items.extend(plan.tweaks_skipped.iter().map(|(id, why)| format!("{} ({}) — {}", name(id), tx(why), tr("rev.not_here"))));
        body.append(&chip_group(tr("rev.already"), tr("rev.already_d"), &items, "names"));
    }
    let exp = gtk::Expander::new(Some(tr("rev.as_text")));
    let l = label(&plan.to_string(), &["mono", "plan-text"]);
    l.set_selectable(true);
    l.set_margin_top(8);
    l.set_direction(gtk::TextDirection::Ltr);
    exp.set_child(Some(&l));
    body.append(&exp);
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
