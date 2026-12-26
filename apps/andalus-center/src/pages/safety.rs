//! The safety net: which of the three are there and work: snapshots of the system, a copy of the
//! person's own files, a copy of their game saves. Read from the programs' own notes
//! (`andalus_core::safetynet`); for what is missing, the app that does it and what to press in it.
//! Opened from Home, "All checks" and "Updates".
use super::updates::know;
use super::{dashboard, dashinfo, home};
use crate::engine::{self, Ctx, Level};
use crate::glyph::Glyph;
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::profile::Profile;
use andalus_core::safetynet::{self, Env, Found, Holds, Net, Report, State, Where};
use andalus_core::times;
use gtk::{gio, glib};
use std::rc::Rc;

const NETS: [Net; 3] = [Net::System, Net::Files, Net::Games];

/// "2026-12-24 19:10:55" in this PC's time.
fn local(s: &str) -> Option<i64> {
    let (d, t) = s.split_once(' ')?;
    let mut n = d.split('-').chain(t.split(':')).map(|x| x.parse::<i32>().ok());
    let mut next = || n.next().flatten();
    let (y, mo, d, h, mi, s) = (next()?, next()?, next()?, next()?, next()?, next()?);
    glib::DateTime::from_local(y, mo, d, h, mi, f64::from(s)).ok().map(|t| t.to_unix())
}

/// How the three stand now. (Reads files: off the UI thread.)
pub fn read() -> Report {
    let now = times::now();
    match std::env::var_os("ANDALUS_UPDATES_ROOT").filter(|v| !v.is_empty()) {
        Some(r) => {
            let root = std::path::PathBuf::from(r);
            safetynet::read(&Env { home: root.join("home"), root, fake: true, now, local })
        }
        None if dashinfo::fake() => sample(now),
        None => safetynet::read(&Env { root: "/".into(), home: andalus_core::data::home(), fake: false, now, local }),
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    dashboard::load_css();
    let head = super::title(tr("page.safety"), tr("net.d"));
    let (page, c, room) = super::court_and_room(&head);
    let Some(title) = head.first_child().and_downcast::<gtk::Label>() else { return page.upcast() };
    help(&room);
    page.put("r", &room);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.append(&body);
    st.fill_when_ready(&body, move |st, ctx, body| fill(st, ctx, body, &title));
    page.upcast()
}

fn fill(st: &Rc<Studio>, ctx: &Rc<Ctx>, body: &gtk::Box, title: &gtk::Label) {
    let spin = widgets::spinner_box(tr("common.looking"));
    body.append(&spin);
    let (st2, ctx, body, title) = (st.clone(), ctx.clone(), body.downgrade(), title.downgrade());
    st.spawn(async move {
        let r = engine::bg(read).await;
        let (Some(body), Some(title)) = (body.upgrade(), title.upgrade()) else { return };
        let now = times::now();
        let good = NETS.iter().filter(|n| safetynet::holds(&r.list, **n, now) == Holds::Yes).count();
        title.set_text(&match good {
            0 => tr("net.none").to_string(),
            3 => tr("net.all").to_string(),
            n => trn("net.n", n, &[]),
        });
        widgets::clear(&body);
        for n in NETS {
            body.append(&net(&st2, &ctx, &r, n, now));
        }
        let again = gtk::Button::builder().label(tr("net.again")).halign(gtk::Align::Start).build();
        again.add_css_class("flat");
        again.add_css_class("more-link");
        let (w, b, t) = (Rc::downgrade(&st2), body.downgrade(), title.downgrade());
        again.connect_clicked(move |_| {
            if let (Some(st), Some(b), Some(t)) = (w.upgrade(), b.upgrade(), t.upgrade()) {
                let ctx = st.ctx.borrow().clone();
                if let Some(ctx) = ctx {
                    widgets::clear(&b);
                    fill(&st, &ctx, &b, &t);
                }
            }
        });
        body.append(&again);
    });
}

/// An invented PC: its programs are not here.
fn made_up() -> bool {
    dashinfo::fake() || std::env::var_os("ANDALUS_UPDATES_ROOT").is_some()
}

/// The words a program itself shows, «Add New Plan…», stay left to right in an Arabic sentence.
fn quoted(s: &str) -> String {
    if !is_arabic() {
        return s.into();
    }
    let part = |p: &str| match p.split_once('»') {
        Some((w, rest)) => format!("«{}»{rest}", ltr(w)),
        None => p.into(),
    };
    let mut p = s.split('«');
    p.next().unwrap_or_default().to_string() + &p.map(part).collect::<String>()
}

/// The app this page proposes for a net on this PC.
fn proposed(n: Net, btrfs: bool, plasma: bool) -> &'static str {
    match n {
        Net::System if btrfs => "btrfs-assistant",
        Net::System => "timeshift",
        Net::Files if plasma => "kup",
        Net::Files => "pika-backup",
        Net::Games => "ludusavi",
    }
}

fn steps(app: &str, name: &str) -> Vec<String> {
    let all = |k: &[&'static str]| k.iter().map(|k| quoted(tr(k))).collect::<Vec<_>>();
    match app {
        "btrfs-assistant" => all(&["net.snapper_1", "net.snapper_2", "net.snapper_3", "net.snapper_4"]),
        "timeshift" => all(&["net.timeshift_1", "net.timeshift_2", "net.timeshift_3"]),
        "kup" => all(&["net.kup_1", "net.kup_2", "net.kup_3"]),
        "pika-backup" => all(&["net.pika_1", "net.pika_2", "net.pika_3"]),
        "ludusavi" => all(&["net.ludusavi_1", "net.ludusavi_2", "net.ludusavi_3"]),
        _ => vec![tr("net.other_1").into(), trf("net.other_2", &[&ltr(name)]), tr("net.other_3").into()],
    }
}

/// One of the three: what was found for it, and what to do when that is not enough.
fn net(st: &Rc<Studio>, ctx: &Rc<Ctx>, r: &Report, n: Net, now: i64) -> gtk::Box {
    let (name, what, icon, known) = match n {
        Net::System => ("net.system", "net.system_d", "snap", &["Snapper", "Timeshift"][..]),
        Net::Files => ("net.files", "net.files_d", "ssd", &["Kup", "Pika Backup", "Vorta", "Déjà Dup"][..]),
        Net::Games => ("net.games", "net.games_d", "game", &["Ludusavi"][..]),
    };
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("net");
    let g = Glyph::new(icon, 26);
    g.set_valign(gtk::Align::Start);
    b.append(&g);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.set_hexpand(true);
    let t = label(tr(name), &["need-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    v.append(&t);
    v.append(&label(tr(what), &["know-d"]));
    let mut found: Vec<&Found> = r.list.iter().filter(|f| f.net == n).collect();
    found.sort_by_key(|f| f.holds(now));
    for f in &found {
        let (l, t, d) = stands(f, now);
        v.append(&know(l, &t, &d));
    }
    if found.is_empty() {
        v.append(&know(Level::Warn, tr("net.missing"), &trf("net.missing_d", &[&known.iter().map(|k| ltr(k)).collect::<Vec<_>>().join(tr("dash7.sep"))])));
    }
    let (app, open) = match found.first() {
        Some(f) => (f.app, Some(*f)),
        None => (proposed(n, r.btrfs, ctx.sys.desktop.eq_ignore_ascii_case("kde") || ctx.sys.desktop.eq_ignore_ascii_case("plasma")), None),
    };
    let title = open.map(|f| f.name.to_string()).or_else(|| ctx.cat.app(app).map(|a| a.name.clone())).unwrap_or_else(|| app.to_string());
    if open.is_none_or(|f| matches!(f.state, State::NotSetUp | State::NeverRan | State::Off(_))) {
        v.append(&label(tr("net.todo"), &["net-todo"]));
        for (i, s) in steps(app, &title).into_iter().enumerate() {
            let l = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let nth = label(&format!("{}.", i + 1), &["net-nth"]);
            nth.set_valign(gtk::Align::Start);
            l.append(&nth);
            let t = label(&s, &["net-step"]);
            t.set_hexpand(true);
            l.append(&t);
            v.append(&l);
        }
    }
    if let Some(b) = button(st, ctx, open, app, &title) {
        b.add_css_class("ledge");
        b.set_halign(gtk::Align::Start);
        v.append(&b);
    }
    b.append(&v);
    b
}

/// Open what is here, add what is not (from our catalogue, through Review like every app).
fn button(st: &Rc<Studio>, ctx: &Rc<Ctx>, open: Option<&Found>, app: &str, title: &str) -> Option<gtk::Button> {
    let entry = open.and_then(|f| gio::DesktopAppInfo::new(f.desktop));
    let w = Rc::downgrade(st);
    if let Some(e) = entry {
        let b = gtk::Button::with_label(&trf("net.open", &[&ltr(&e.name())]));
        b.connect_clicked(move |_| {
            if let (Some(st), Err(x)) = (w.upgrade(), e.launch(&[], gio::AppLaunchContext::NONE)) {
                st.toast(&x.to_string());
            }
        });
        return Some(b);
    }
    if open.is_some() && made_up() {
        return Some(gtk::Button::with_label(&trf("net.open", &[&ltr(title)])));
    }
    // (a program that is here without an entry in the menu; snapper itself never has one, the app
    // for it is Btrfs Assistant)
    if open.is_some() && app != "btrfs-assistant" {
        return None;
    }
    let name = ctx.cat.app(app)?.name.clone();
    let b = gtk::Button::with_label(&trf("net.add", &[&ltr(&name)]));
    let app = app.to_string();
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            st.review(Profile { name: name.clone(), apps: vec![app.clone()], ..Default::default() }, name.clone());
        }
    });
    Some(b)
}

/// (sign, how it stands, more about it)
fn stands(f: &Found, now: i64) -> (Level, String, String) {
    let ago = |t: i64| dashboard::ago(now - t);
    let holds = f.holds(now);
    let level = match holds {
        Holds::Yes => Level::Ok,
        Holds::Weak | Holds::No => Level::Warn,
        Holds::Unknown => Level::Info,
    };
    let name = ltr(f.name);
    let n: &dyn std::fmt::Display = &name;
    let title = match &f.state {
        State::Last(t) => trf("net.last", &[n, &ago(*t)]),
        State::Failed(_) => trf("net.failed", &[n]),
        State::NeverRan => trf("net.never", &[n]),
        State::NotSetUp => trf("net.not_set", &[n]),
        State::Off(_) => trf("net.off", &[n]),
        State::Unknown => trf("net.unknown", &[n]),
    };
    let mut d = vec![];
    let old = if f.net == Net::System { safetynet::OLD_SYSTEM } else { safetynet::OLD_COPY };
    match &f.state {
        State::Last(t) if now - t > old => d.push(tr("net.old").to_string()),
        State::Failed(Some(t)) | State::Off(Some(t)) => d.push(trf("net.good_before", &[&ago(*t)])),
        State::Unknown => d.push(tr(if f.net == Net::System { "net.sys_na" } else { "net.note_na" }).trim_end_matches('.').to_string()),
        _ => {}
    }
    if f.state != State::NotSetUp {
        if let Some(c) = f.count {
            d.push(trn(if f.net == Net::Games { "net.saves" } else { "net.snaps" }, c, &[]));
        }
        d.extend(f.by_itself.map(|b| tr(if b { "net.by_itself" } else { "net.by_hand" }).to_string()));
        // (that the system's own lie beside it is said above, for all of them)
        match f.to {
            Where::SameDisk if f.net == Net::System => {}
            Where::SameDisk => d.push(tr("net.same").into()),
            Where::OtherDisk => d.push(tr("net.other").into()),
            Where::Away => d.push(tr("net.away").into()),
            Where::Elsewhere => d.push(tr("net.elsewhere").into()),
            Where::Unknown if f.net != Net::System => d.push(tr("net.where_na").into()),
            Where::Unknown => {}
        }
    }
    (level, title, d.join(" · "))
}

/// What helps when.
fn help(room: &gtk::Box) {
    room.append(&home::heading(tr("net.what")));
    for (icon, t, d) in [("up", "net.w_update", "net.w_update_d"), ("undo", "net.w_file", "net.w_file_d"), ("ssd", "net.w_disk", "net.w_disk_d"), ("shield", "net.w_we", "net.w_we_d")] {
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        r.add_css_class("know");
        let g = Glyph::new(icon, 22);
        g.set_valign(gtk::Align::Start);
        r.append(&g);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.append(&label(tr(t), &["know-t"]));
        v.append(&label(tr(d), &["know-d"]));
        r.append(&v);
        room.append(&r);
    }
}

/// The line in "All checks" for the system's snapshots.
pub fn in_short(r: &Report, now: i64) -> (Level, String, String) {
    let best = r.list.iter().filter(|f| f.net == Net::System).min_by_key(|f| f.holds(now));
    let none = || (Level::Warn, tr("net.s_none").to_string(), tr("net.s_none_d").to_string());
    let Some(f) = best else { return none() };
    match (&f.state, f.holds(now)) {
        (State::Last(t), Holds::Weak) => (Level::Warn, trf("net.s_ok", &[&dashboard::ago(now - t)]), tr("net.s_old").into()),
        (State::Last(t), Holds::Yes) => (Level::Ok, trf("net.s_ok", &[&dashboard::ago(now - t)]), f.name.into()),
        (_, Holds::Unknown) => (Level::Info, tr("net.s_unknown").into(), f.name.into()),
        _ => none(),
    }
}

/// An invented PC (pictures): old snapshots, no copy of the files, saves that are kept.
fn sample(now: i64) -> Report {
    let f = |net, app, name, state, to, count, by_itself| Found { net, app, name, state, to, count, by_itself, desktop: "" };
    Report {
        list: vec![
            f(Net::System, "btrfs-assistant", "Snapper", State::Last(now - 21 * 86_400), Where::SameDisk, Some(34), Some(true)),
            f(Net::Games, "ludusavi", "Ludusavi", State::Last(now - 2 * 86_400), Where::OtherDisk, Some(18), None),
        ],
        btrfs: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_known_is_never_called_fine() {
        let now = 1_798_139_455;
        let f = |net, state, to| Found { net, app: "kup", name: "Kup", state, to, count: None, by_itself: None, desktop: "" };
        for s in [State::Unknown, State::NeverRan, State::NotSetUp, State::Off(Some(now)), State::Failed(Some(now)), State::Last(now - 30 * 86_400)] {
            assert_ne!(stands(&f(Net::Files, s.clone(), Where::OtherDisk), now).0, Level::Ok, "{s:?}");
            let r = Report { list: vec![f(Net::System, s.clone(), Where::SameDisk)], btrfs: true };
            assert_ne!(in_short(&r, now).0, Level::Ok, "{s:?}");
        }
        let same = stands(&f(Net::Files, State::Last(now - 60), Where::SameDisk), now);
        assert!(same.0 == Level::Warn && same.2.contains("lost with it"));
        assert_eq!(stands(&f(Net::Files, State::Last(now - 60), Where::OtherDisk), now).0, Level::Ok);
        assert_eq!(in_short(&Report::default(), now).0, Level::Warn);
    }

    #[test]
    fn every_app_has_its_steps_and_is_in_the_catalogue() {
        let cat = andalus_core::catalog::Catalog::load().unwrap();
        for n in NETS {
            for (b, k) in [(true, true), (false, false)] {
                let a = proposed(n, b, k);
                assert!(cat.app(a).is_some(), "{a}");
                assert!(!steps(a, a).iter().any(|s| s.contains("{}")) && steps(a, a).len() >= 3);
            }
        }
        for a in ["vorta", "deja-dup"] {
            assert!(cat.app(a).is_some() && steps(a, "Vorta")[1].contains("Vorta"));
        }
    }
}
