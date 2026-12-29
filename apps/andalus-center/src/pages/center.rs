//! History: every run that changed something as a line of time, and beside it what the chosen one
//! changed, with Undo. Profiles: a whole setup in one file: the ones that are ready, and this
//! PC's own to take along.
use super::did;
use super::home::{heading, room, short as cut};
use crate::court::{Areas, Plan, Track, GAP};
use crate::engine;
use crate::i18n::{tr, trf, trn};
use crate::shelf::Shelf;
use crate::studio::{Pending, Studio};
use crate::theme::Width;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::apply;
use andalus_core::journal::Entry;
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
        "removed" | "removed_flatpak" => tr("hist.k_removed"),
        "drivers" => tr("hist.k_drivers"),
        "ufw_state" => tr("hist.k_firewall"),
        "gsettings" => tr("hist.k_gsettings"),
        "keyfile" => tr("hist.k_keyfile"),
        "theme" | "cursor" => tr("hist.k_theme"),
        "plymouth" => tr("hist.k_plymouth"),
        "webapp" => tr("hist.k_webapp"),
        "screens" => tr("dev.screens"),
        "kshortcut" => tr("in.k_langkeys"),
        "autostart" | "autostart_unit" => tr("page.startup"),
        _ => tr("hist.k_other"),
    }
}

/// A journal key in words: `kwinrc [Plugins] blurEnabled` (like the apply view), a file's
/// `path [section] key`, a theme's kind; the rest as journalled.
pub(crate) fn key_text(kind: &str, key: &str) -> String {
    let f: Vec<&str> = key.splitn(3, '|').collect();
    match (kind, f.as_slice()) {
        ("kconfig", [file, group, k]) => format!("{file} [{}] {k}", andalus_core::journal::groups_of(group).join("][")),
        ("keyfile", [path, "", k]) => format!("{path}: {k}"),
        ("keyfile", [path, sec, k]) => format!("{path} [{sec}] {k}"),
        ("gsettings", [schema, k]) => format!("{schema} {k}"),
        // (the set of screens as a hash, and their names)
        ("screens", [_, names]) => names.to_string(),
        ("kshortcut", [k]) => k.replace("Meta", "Win"),
        ("autostart" | "autostart_unit", [k]) => andalus_core::startup::short_name(k).to_string(),
        ("task", [t]) => {
            let id = t.strip_suffix(".sh").unwrap_or(t);
            let lang = if crate::i18n::is_arabic() { andalus_core::l10n::Lang::Ar } else { andalus_core::l10n::Lang::En };
            andalus_core::tweaks::task_info(id).map_or(t.to_string(), |i| andalus_core::l10n::field(lang, "task", id, "name", &i.name).to_string())
        }
        _ => key.to_string(),
    }
}

/// What Undo puts back, in words (files: their copy from before, or removed; keys: the old value
/// or "unset").
pub(crate) fn undo_to(kind: &str, before: Option<&str>) -> String {
    match (kind, before) {
        ("file" | "user_file", Some(_)) => tr("hist.u_restore").to_string(),
        ("file" | "user_file", None) => tr("hist.u_remove").to_string(),
        ("screens", Some(v)) => super::screens::words(v),
        ("autostart" | "autostart_unit", _) => tr("su.before").to_string(),
        ("task", _) => tr("hist.u_task").to_string(),
        ("kshortcut", b) => tr(if b.is_some() { "in.on" } else { "in.off" }).to_string(),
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

/// An undo to ask about.
pub(crate) struct Asked {
    run: String,
    /// only this setting: its id and name
    one: Option<(String, String)>,
    undo: apply::Undo,
}

/// Only `id` out of `run`, or why not. Not on the UI thread.
pub(crate) fn one_undo(run: &str, id: &str) -> Result<Asked, String> {
    let names = did::Names::read();
    let undo = andalus_core::part::plan_undo(run, id).map_err(|r| did::why(&r, &names))?;
    Ok(Asked { run: run.into(), one: Some((id.into(), names.setting(id, id))), undo })
}

pub(crate) fn confirm_undo(st: &Rc<Studio>, run: String) {
    let st2 = st.clone();
    st.spawn(async move {
        let u = engine::bg(move || Asked { undo: apply::plan_undo(&run), run, one: None }).await;
        ask_undo(&st2, u);
    });
}

pub(crate) fn ask_undo(st: &Rc<Studio>, asked: Asked) {
    let Asked { run, one, undo: u } = asked;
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
    let title = match &one {
        Some((_, name)) => {
            body.push_str(&format!("\n\n{}", tr("fx.undo_one_d")));
            trf("fx.undo_one", &[name])
        }
        None => trf("hist.undo_title", &[&widgets::date_in(&run)]),
    };
    let d = adw::AlertDialog::new(Some(&title), Some(&body));
    d.add_response("cancel", tr("common.cancel"));
    if !nothing {
        d.add_response("undo", tr("hist.undo"));
        d.set_response_appearance("undo", adw::ResponseAppearance::Destructive);
    }
    d.set_close_response("cancel");
    let screens = match (u.job.ops.is_empty(), u.user.as_slice()) {
        (true, [e]) if e.kind == "screens" => e.before.as_deref().and_then(|b| andalus_core::screens::Setup::parse(b).ok()),
        _ => None,
    };
    let w = Rc::downgrade(st);
    d.connect_response(None, move |_, resp| {
        if resp != "undo" {
            return;
        }
        if let Some(st) = w.upgrade() {
            // (the screens go back with the question on them, like every change of theirs)
            if let Some(to) = &screens {
                let run = run.clone();
                super::screens_ask::run(&st, super::screens_ask::Job { after: to.clone(), undoes: Some(run), game: None }, |st| st.go("history"));
                return;
            }
            *st.pending.borrow_mut() = Some(Pending::Undo { run: run.clone(), one: one.as_ref().map(|o| o.0.clone()) });
            st.apply.replace(None);
            st.result.replace(None);
            st.go("apply");
        }
    });
    d.present(Some(&st.host));
}

/// c: what there is, r: the room beside it.
fn plan(w: Width) -> &'static Plan {
    use Track::{Fr, Rem};
    const S: Plan = Plan { cols: &[Fr(1.0), Rem(22.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(32.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(44.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

/// How wide the court is in a window of this width: the light falls on it.
pub fn court(window: i32) -> i32 {
    plan(crate::theme::width()).lit(window, GAP)
}

/// A run and what it changed, each thing once (the first entry has the value from before it).
struct Run {
    id: String,
    /// in words
    did: Vec<did::Thing>,
    entries: Vec<Entry>,
    undone: bool,
}

/// What was there before, in a few words.
fn before(e: &Entry) -> String {
    match &e.before {
        // files keep the run id of their backup; everything else its old value
        Some(v) if matches!(e.kind.as_str(), "file" | "user_file") => trf("hist.backup", &[&widgets::ltr(v)]),
        _ if matches!(e.kind.as_str(), "autostart" | "autostart_unit") => tr("su.before").to_string(),
        _ if e.kind == "kshortcut" => trf("hist.before", &[&undo_to(&e.kind, e.before.as_deref())]),
        Some(v) if e.kind == "screens" => trf("hist.before", &[&super::screens::words(v)]),
        Some(v) if v.trim().is_empty() => tr("hist.before_none").to_string(),
        Some(v) => trf("hist.before", &[&widgets::ltr(&short(v))]),
        None => tr("hist.before_none").to_string(),
    }
}

/// What a run did, a line for each; a setting beside others has its own Undo, or the reason why it
/// cannot go back alone.
fn things(st: &Rc<Studio>, list: &gtk::Box, run: &Run) {
    let mut settings = vec![];
    for t in &run.did {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("was");
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        v.append(&label(&t.name, &["need-title"]));
        row.append(&v);
        list.append(&row);
        if let Some(id) = t.setting.clone().filter(|_| run.did.len() > 1 && !run.undone) {
            settings.push((id, t.name.clone(), row, v));
        }
    }
    if settings.is_empty() {
        return;
    }
    let all = label("", &["was-why"]);
    all.set_visible(false);
    list.append(&all);
    let (id, w) = (run.id.clone(), Rc::downgrade(st));
    st.spawn(async move {
        let (run, ids) = (id.clone(), settings.iter().map(|s| s.0.clone()).collect::<Vec<_>>());
        let can: Vec<Result<(), String>> = engine::bg(move || {
            let (known, names) = (andalus_core::part::Known::read(), did::Names::read());
            ids.iter().map(|i| known.plan_undo(&run, i).map(|_| ()).map_err(|r| did::why(&r, &names))).collect()
        })
        .await;
        // (one reason for all of them is said once)
        if let Some(Err(why)) = can.first().filter(|c| can.len() > 1 && can.iter().all(|x| x == *c) && c.is_err()) {
            all.set_label(why);
            all.set_visible(true);
            return;
        }
        for ((tweak, name, row, v), can) in settings.into_iter().zip(can) {
            if let Err(why) = can {
                v.append(&label(&why, &["was-why"]));
                continue;
            }
            let b = gtk::Button::builder().label(tr("hist.undo_btn")).valign(gtk::Align::Center).build();
            b.add_css_class("ledge");
            b.update_property(&[gtk::accessible::Property::Label(&trf("fx.undo_one", &[&name]))]);
            let (w, run) = (w.clone(), id.clone());
            b.connect_clicked(move |_| {
                let (w, run, tweak) = (w.clone(), run.clone(), tweak.clone());
                glib::spawn_future_local(async move {
                    let asked = engine::bg(move || one_undo(&run, &tweak)).await;
                    match (w.upgrade(), asked) {
                        (Some(st), Ok(a)) => ask_undo(&st, a),
                        (Some(st), Err(why)) => st.toast(&why),
                        _ => {}
                    }
                });
            });
            row.append(&b);
        }
    });
}

/// The chosen run in its room: what it changed, and Undo.
fn show_run(st: &Rc<Studio>, r: &gtk::Box, run: &Run) {
    widgets::clear(r);
    r.append(&heading(&widgets::date(&run.id)));
    let n = trn("hist.n", run.entries.len(), &[]);
    r.append(&label(&if run.undone { format!("{} · {n}", tr("hist.undone")) } else { n }, &["basket-sub"]));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    things(st, &list, run);
    list.append(&label(tr("fx.in_detail"), &["was-part"]));
    for e in &run.entries {
        let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        row.add_css_class("was");
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let k = label(kind_name(&e.kind), &["need-title"]);
        k.set_wrap(false);
        top.append(&k);
        let b = before(e);
        let l = cut(&b, "was-before");
        l.set_hexpand(true);
        l.set_xalign(1.0);
        top.append(&l);
        row.append(&top);
        // (a label of its own from left to right: a path keeps its order)
        let key = key_text(&e.kind, &e.key);
        let l = widgets::tech(&key, &["was-key"]);
        l.set_wrap(false);
        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        l.set_tooltip_text(Some(&key));
        row.append(&l);
        list.append(&row);
    }
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&list).build();
    sc.set_min_content_height(crate::theme::rem(3.2 * run.entries.len().min(3) as f64));
    r.append(&sc);
    let b = gtk::Button::with_label(tr(if run.undone { "hist.undo_again" } else if run.did.len() > 1 { "fx.undo_all" } else { "hist.undo_btn" }));
    // (undone already: Undo stays for another try)
    b.add_css_class(if run.undone { "ledge" } else { "basket-go" });
    b.add_css_class("room-end");
    let (w, id) = (Rc::downgrade(st), run.id.clone());
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            confirm_undo(&st, id.clone());
        }
    });
    r.append(&b);
}

pub fn history(st: &Rc<Studio>) -> gtk::Widget {
    let page = Areas::new(GAP, plan);
    page.add_css_class("pg");
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&super::title(tr("hist.ask"), tr("hist.sub")));
    let spin = widgets::spinner_box(tr("common.loading"));
    c.append(&spin);
    page.put("c", &c);
    let at = st.take_at();
    let (st2, page2) = (st.clone(), page.clone());
    st.spawn(async move {
        let runs: Vec<Run> = engine::bg(|| {
            let (runs, journal, (_, undone), names) = (apply::runs(), apply::read_journal(), apply::undo_records(), did::Names::read());
            runs.into_iter()
                .map(|id| {
                    let entries = did::entries(&journal, &id);
                    Run { undone: undone.contains(&id), did: names.of(&id, &entries), entries, id }
                })
                .collect()
        })
        .await;
        c.remove(&spin);
        if runs.is_empty() {
            let r = room();
            r.set_valign(gtk::Align::Start);
            r.append(&heading(tr("hist.none")));
            r.append(&label(tr("hist.none_d"), &["basket-sub"]));
            c.append(&r);
            return;
        }
        let r = room();
        r.set_valign(gtk::Align::Start);
        let line = gtk::Box::new(gtk::Orientation::Vertical, 0);
        line.add_css_class("time");
        let first = at.and_then(|x| runs.iter().position(|r| r.id == x)).unwrap_or(0);
        let mut group: Option<gtk::ToggleButton> = None;
        for (i, run) in runs.into_iter().enumerate() {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.add_css_class("dot");
            dot.set_valign(gtk::Align::Center);
            b.append(&dot);
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            v.set_hexpand(true);
            v.set_valign(gtk::Align::Center);
            let when = cut(&widgets::date(&run.id), "need-title");
            when.set_tooltip_text(Some(&widgets::date_exact(&run.id)));
            v.append(&when);
            let said = did::line(&run.did);
            let l = label(&said, &["need-sub"]);
            l.set_lines(2);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            l.set_tooltip_text(Some(&said));
            v.append(&l);
            b.append(&v);
            if run.undone {
                let u = label(tr("hist.undone"), &["card-word", "quiet"]);
                u.set_wrap(false);
                b.append(&u);
            }
            let t = gtk::ToggleButton::builder().child(&b).build();
            t.add_css_class("when");
            if run.undone {
                t.add_css_class("undone");
            }
            t.set_group(group.as_ref());
            group.get_or_insert_with(|| t.clone());
            let (w, r2) = (Rc::downgrade(&st2), r.downgrade());
            t.connect_toggled(move |t| {
                if let (true, Some(st), Some(r)) = (t.is_active(), w.upgrade(), r2.upgrade()) {
                    show_run(&st, &r, &run);
                }
            });
            if i == first {
                t.set_active(true);
            }
            line.append(&t);
        }
        c.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&line).build());
        page2.put("r", &r);
    });
    page.upcast()
}

/// What a button beside the profiles does.
type Way = fn(&Rc<Studio>, &Rc<engine::Ctx>);

/// Save this PC as a profile.
fn export(st: &Rc<Studio>, ctx: &Rc<engine::Ctx>) {
    // the current default apps are read from this PC (a few small processes): off the UI thread
    let (st2, c2) = (st.clone(), ctx.clone());
    st.spawn(async move {
        let (cat, tw, states, installed, host) = (c2.cat.clone(), c2.tweaks.clone(), c2.states.borrow().clone(), c2.installed.clone(), c2.hostname.clone());
        let p = engine::bg(move || engine::export_from(&cat, &tw, &states, &installed, &host)).await;
        let name = if c2.hostname.is_empty() { "andalus-profile.toml".to_string() } else { format!("andalus-profile-{}.toml", c2.hostname) };
        super::done::export_dialog(&st2, p, &name);
    });
}

/// Open the file of a profile or a pack and review it here.
fn import(st: &Rc<Studio>, ctx: &Rc<engine::Ctx>) {
    let start = glib::user_special_dir(glib::UserDirectory::Documents).filter(|d| d.is_dir()).unwrap_or_else(glib::home_dir);
    let d = gtk::FileDialog::builder().title(tr("prof.import_title")).initial_folder(&gio::File::for_path(start)).modal(true).build();
    let f = gtk::FileFilter::new();
    f.add_pattern("*.toml");
    f.set_name(Some(tr("prof.filter")));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    d.set_filters(Some(&fl));
    let (st2, ctx) = (st.clone(), ctx.clone());
    st.spawn(async move {
        let Ok(file) = d.open_future(Some(&st2.win)).await else { return };
        let Some(path) = file.path() else { return };
        let p2 = path.clone();
        // (what is no pack may be a profile; that one says itself what is wrong with it)
        let text = engine::bg(move || andalus_core::pack::read_file(&p2)).await.unwrap_or_default();
        if andalus_core::pack::is_packs(&text) {
            super::packs::arrived(&st2, &ctx, &text);
            return;
        }
        let spec = path.to_string_lossy().to_string();
        match engine::bg(move || Profile::find(&spec)).await {
            Ok(p) => {
                let t = p.name.clone();
                st2.review(p, t);
            }
            Err(e) => st2.toast(&e),
        }
    });
}

/// A whole set as a card: its name, what it is, and what it holds, counted.
pub(super) fn set_card(ctx: &engine::Ctx, name: &str, p: &Profile, parts: &[String], sign: &str) -> gtk::Button {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let n = cut(name, "need-title");
    n.set_hexpand(true);
    top.append(&n);
    top.append(&crate::visual::profile_picture(&ctx.cat, &ctx.tweaks, p, sign));
    v.append(&top);
    if !p.description.is_empty() {
        let d = label(&p.description, &["need-sub"]);
        d.set_lines(3);
        d.set_ellipsize(gtk::pango::EllipsizeMode::End);
        d.set_tooltip_text(Some(&p.description));
        v.append(&d);
    }
    let k = label(&parts.join(" · "), &["set-n"]);
    k.set_vexpand(true);
    k.set_valign(gtk::Align::End);
    v.append(&k);
    let b = gtk::Button::builder().child(&v).build();
    b.add_css_class("ledge");
    b.add_css_class("set");
    b.set_tooltip_text(Some(tr("prof.show_plan")));
    b.update_property(&[gtk::accessible::Property::Label(&format!("{name}, {}", parts.join(", ")))]);
    b
}

pub fn profiles(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let pack = st.take_at().as_deref() == Some("pack");
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let page = Areas::new(GAP, plan);
        page.set_vexpand(true);
        let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
        c.append(&super::title(tr("prof.ask"), tr("prof.known_d")));
        // (name, profile, applied last)
        let mut list: Vec<(String, Profile, bool)> = vec![];
        if let Some(p) = crate::config::last_profile() {
            list.push((crate::config::display_name(&p.name), p, true));
        }
        let lang = crate::i18n::lang();
        for (id, mut p) in Profile::builtin() {
            let name = if p.name.is_empty() { id.clone() } else { p.name_in(&id, lang).to_string() };
            // shown translated; the profile itself keeps its English name (it names the snapshot)
            p.description = p.description_in(&id, lang).to_string();
            list.push((name, p, false));
        }
        let shelf = Shelf::new(26.0, 18.0);
        for (name, p, last) in list {
            // what it holds, counted
            let mut apps: std::collections::BTreeSet<String> = p.apps.iter().cloned().collect();
            for pid in &p.presets {
                apps.extend(ctx.cat.preset_apps(pid).unwrap_or_default());
            }
            let mut parts = vec![];
            if last {
                parts.push(tr("prof.last").to_string());
            }
            if !apps.is_empty() {
                parts.push(trn("tiles.apps", apps.len(), &[]));
            }
            if !p.tweaks.is_empty() {
                parts.push(trn("tiles.settings", p.tweaks.len(), &[]));
            }
            if p.look.is_some() {
                parts.push(tr("p6.with_look").to_string());
            }
            let b = set_card(ctx, &name, &p, &parts, if last { "studio-starred-symbolic" } else { "studio-profile-symbolic" });
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    st.review(p.clone(), name.clone());
                }
            });
            shelf.put(&b);
        }
        c.append(&shelf);
        super::packs::shelf(st, ctx, &c);
        page.put("c", &c);

        // this PC as a file, the way back, and a pack for others
        let r = room();
        r.set_valign(gtk::Align::Start);
        let ways: [(&str, &str, &str, Way); 3] = [("prof.this", "profx.export_d", "prof.export", export), ("prof.other", "prof.other_d", "prof.open_file", import), ("pk.make", "pk.make_d", "pk.make_btn", super::packs::make)];
        for (i, (title, text, action, f)) in ways.into_iter().enumerate() {
            if i > 0 {
                let gap = gtk::Box::new(gtk::Orientation::Vertical, 0);
                gap.add_css_class("room-gap");
                r.append(&gap);
            }
            r.append(&heading(tr(title)));
            r.append(&label(tr(text), &["basket-sub"]));
            let b = gtk::Button::with_label(tr(action));
            b.add_css_class(if i == 0 { "basket-go" } else { "ledge" });
            let (w, c) = (Rc::downgrade(st), ctx.clone());
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    f(&st, &c);
                }
            });
            r.append(&b);
        }
        page.put("r", &r);
        holder.append(&super::scrolls(&page));
        if pack {
            super::packs::make(st, ctx);
        }
    });
    holder.upcast()
}
