//! Backups: are my own files somewhere else as well, and if not, how do they get there? One next
//! step, always the filled button; under it the system's snapshots and the games' saves; beside it
//! the ways back. What stands how is read by `safety`; Andalus itself copies and restores nothing.
use super::{dashboard, dashinfo, safety};
use crate::engine::{self, Ctx, Level};
use crate::i18n::{is_arabic, tr, trf};
use crate::kit::*;
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::profile::Profile;
use andalus_core::safetynet::{self, Drive, Found, Holds, Net, Report, State, Where};
use andalus_core::sysupdates::{self, Back, Menu};
use andalus_core::{times, updates};
use gtk::{gio, glib};
use std::rc::Rc;

/// All the page says, read at once. (Files: off the window's thread.)
struct Known {
    nets: Report,
    drives: Vec<Drive>,
}

fn read() -> Known {
    let nets = safety::read();
    if dashinfo::fake() && std::env::var_os("ANDALUS_UPDATES_ROOT").is_none() {
        let drives = vec![Drive { name: "Portable SSD".into(), bytes: 1_000_000_000_000 }];
        return Known { nets, drives };
    }
    Known { nets, drives: safetynet::drives(&safety::env()) }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    dashboard::load_css();
    let s = status(st);
    let p = Rc::new(page(st, &s));
    let holder = p.widget();
    refill(st, &p, &s);
    watch(st, &p, &s);
    st.keep(p);
    holder
}

/// "Connect a drive": the page sees it when it is there, and a copy that was set up or made in its
/// own program when one comes back from there. Only then is it filled anew.
fn watch(st: &Rc<Studio>, p: &Rc<Page>, s: &Rc<Status>) {
    if safety::made_up() {
        return;
    }
    let (st, p, s) = (Rc::downgrade(st), Rc::downgrade(p), Rc::downgrade(s));
    glib::spawn_future_local(async move {
        let mut was: Option<(Vec<Drive>, String)> = None;
        let mut front = true;
        loop {
            glib::timeout_future_seconds(3).await;
            let Some(w) = p.upgrade().map(|p| p.widget()) else { return };
            if !w.is_mapped() {
                continue;
            }
            let active = w.root().and_downcast::<gtk::Window>().is_some_and(|w| w.is_active());
            let back = active && !front;
            front = active;
            let drives = engine::bg(|| safetynet::drives(&safety::env())).await;
            // (the programs' own notes: only at first and when one comes back)
            let nets = match &was {
                Some((_, n)) if !back => n.clone(),
                _ => engine::bg(|| format!("{:?}", safety::read().list)).await,
            };
            let now = (drives, nets);
            if was.as_ref().is_some_and(|w| *w != now) {
                let (Some(st), Some(p), Some(s)) = (st.upgrade(), p.upgrade(), s.upgrade()) else { return };
                refill(&st, &p, &s);
            }
            was = Some(now);
        }
    });
}

fn refill(st: &Rc<Studio>, p: &Rc<Page>, s: &Rc<Status>) {
    p.clear();
    let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
    p.wide(&room);
    let (p, s) = (Rc::downgrade(p), Rc::downgrade(s));
    st.fill_when_ready(&room, move |st, ctx, _| {
        let (w, ctx, p, s) = (Rc::downgrade(st), ctx.clone(), p.clone(), s.clone());
        st.spawn(async move {
            let k = engine::bg(read).await;
            if let (Some(st), Some(p), Some(s)) = (w.upgrade(), p.upgrade(), s.upgrade()) {
                fill(&st, &ctx, &p, &s, k);
            }
        });
    });
}

/// The best of a net's programs.
fn best(r: &Report, n: Net, now: i64) -> Option<&Found> {
    r.list.iter().filter(|f| f.net == n).min_by_key(|f| f.holds(now))
}

/// How one's own files stand, and what that means: the page's heading. Calm: that there is no copy
/// is no fault of the PC.
fn says(files: Option<&Found>, system: Holds, now: i64) -> (Option<Level>, String, String) {
    let none = || (None, tr("ut.b_none").to_string(), tr("ut.b_none_d").to_string());
    let Some(f) = files else { return none() };
    let ago = |t: i64| dashboard::ago(now - t);
    let (_, _, more) = safety::stands(f, now);
    match (&f.state, f.holds(now)) {
        (State::Last(_), Holds::Yes) => {
            let d = tr(if f.by_itself == Some(false) { "ut.b_hand_d" } else { "ut.b_ok_d" });
            (Some(Level::Ok), tr(if system == Holds::Yes { "ut.b_all" } else { "ut.b_files" }).into(), d.into())
        }
        (State::Last(_), Holds::Weak) if f.to == Where::SameDisk => (None, tr("ut.b_same").into(), tr("ut.b_same_d").into()),
        (State::Last(t), Holds::Weak) => (None, trf("ut.b_old", &[&ago(*t)]), more),
        (State::Failed(_), _) => (None, tr("ut.b_failed").into(), more),
        (State::Off(Some(_)), _) => (None, tr("ut.b_off").into(), more),
        (_, Holds::Unknown) => (None, tr("ut.b_unknown").into(), more),
        _ => none(),
    }
}

fn fill(st: &Rc<Studio>, ctx: &Rc<Ctx>, p: &Rc<Page>, s: &Rc<Status>, k: Known) {
    p.clear();
    let now = times::now();
    let system = safetynet::holds(&k.nets.list, Net::System, now);
    let files = best(&k.nets, Net::Files, now);
    let (l, t, d) = says(files, system, now);
    s.say(&t, &d);
    s.level(l);

    p.put(&own_files(st, ctx, files, &k));

    // what is beside it: healthy ones are a line each
    let g = group(tr("ut.b_also"), "");
    let kde = is_kde(ctx);
    let games = ctx.installed.keys().any(|a| ["steam", "heroic", "lutris", "faugus", "bottles", "retroarch"].contains(&a.as_str()));
    for (n, sign, name, what) in [(Net::System, "snap", "net.system", "net.system_d"), (Net::Games, "game", "net.games", "net.games_d")] {
        let f = best(&k.nets, n, now);
        if n == Net::Games && f.is_none() && !games {
            continue;
        }
        let r = Row::new(Sign::Glyph(sign), tr(name), "").at(if n == Net::System { "backup-system" } else { "backup-games" });
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.append(&label(tr(what), &["k-what"]));
        match f {
            Some(f) => {
                let (l, t, d) = safety::stands(f, now);
                r.what_is(&t, if l == Level::Ok { Level::Ok } else { Level::Info });
                if !d.is_empty() {
                    v.append(&label(&widgets::rtl(&d), &["k-what"]));
                }
            }
            None => r.what_is(tr("ut.b_nothing"), Level::Info),
        }
        let app = f.map_or(proposed(n, k.nets.btrfs, kde), |f| f.app);
        if f.is_none_or(|f| matches!(f.state, State::NotSetUp | State::NeverRan | State::Off(_))) {
            numbered(&v, &steps(app, f.map_or(app, |f| f.name)));
        }
        if let Some(b) = go(st, ctx, f, app, None) {
            b.set_halign(gtk::Align::Start);
            v.append(&b);
        }
        r.opens(&v);
        g.add(&r);
    }
    p.put(&g.root);

    let g = group(tr("ut.b_back"), "");
    let r = Row::new(Sign::Glyph("undo"), tr("ut.b_lost"), "").at("backup-lost");
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    numbered(&v, &[tr("ut.b_lost_1").to_string(), match files {
        Some(f) if f.holds(now) <= Holds::Unknown => trf("ut.b_lost_2", &[&ltr(f.name)]),
        _ => tr("ut.b_lost_none").to_string(),
    }]);
    let b = button(tr("ut.b_trash"));
    b.set_halign(gtk::Align::Start);
    let w = Rc::downgrade(st);
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade().filter(|_| !safety::made_up()) {
            super::eac::open_uri(&st, "trash:/");
        }
    });
    v.append(&b);
    r.opens(&v);
    g.add(&r);
    let r = Row::new(Sign::Glyph("up"), tr("ut.b_before"), tr("ut.b_before_d")).at("backup-before");
    let w = Rc::downgrade(st);
    r.leads(move || {
        if let Some(st) = w.upgrade() {
            before_update_sheet(&st);
        }
    });
    g.add(&r);
    p.put(&g.root);

    let again = quiet_button(tr("net.again"));
    again.set_halign(gtk::Align::Start);
    let (w, p2, s2) = (Rc::downgrade(st), Rc::downgrade(p), Rc::downgrade(s));
    again.connect_clicked(move |_| {
        if let (Some(st), Some(p), Some(s)) = (w.upgrade(), p2.upgrade(), s2.upgrade()) {
            refill(&st, &p, &s);
        }
    });
    p.last(&again);
    arrive(st, p);
    if std::env::var_os("ANDALUS_CENTER_SHOT_SHEET").is_some() {
        before_update_sheet(st);
    }
}

fn is_kde(ctx: &Ctx) -> bool {
    ["kde", "plasma"].iter().any(|d| ctx.sys.desktop.eq_ignore_ascii_case(d))
}

/// One's own files: the steps while there is no copy, and the one next button.
fn own_files(st: &Rc<Studio>, ctx: &Rc<Ctx>, f: Option<&Found>, k: &Known) -> gtk::Box {
    let now = times::now();
    let g = group(tr("net.files"), "");
    let app = f.map_or(proposed(Net::Files, k.nets.btrfs, is_kde(ctx)), |f| f.app);
    let name = f.map(|f| f.name.to_string()).or_else(|| ctx.cat.app(app).map(|a| a.name.clone())).unwrap_or_else(|| app.into());
    let begun = f.is_some_and(|f| !matches!(f.state, State::NotSetUp | State::NeverRan | State::Off(None)));
    if let Some(f) = f.filter(|_| begun) {
        let (l, t, d) = safety::stands(f, now);
        let r = Row::new(Sign::Glyph("ssd"), &t, &d);
        if l == Level::Ok {
            r.lit(true);
        }
        g.add(&r);
    } else {
        let drive = match k.drives.first() {
            Some(d) => trf("ut.b_drive_is", &[&ltr(&d.name), &super::updates::amount(d.bytes)]),
            None => tr("ut.b_drive_d").to_string(),
        };
        let r = Row::new(Sign::Glyph("ssd"), tr("ut.b_drive"), &drive);
        r.lit(!k.drives.is_empty());
        g.add(&r);
        let r = Row::new(Sign::Glyph("plus"), &if f.is_some() { ltr(&name) } else { trf("ut.b_add", &[&ltr(&name)]) }, tr(if f.is_some() { "ut.b_added" } else { "ut.b_add_d" }));
        r.lit(f.is_some());
        g.add(&r);
        let r = Row::new(Sign::Glyph("gear"), tr("ut.b_choose"), tr("ut.b_choose_d"));
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        numbered(&v, &steps(app, &name)[1..]);
        r.opens(&v);
        // (the turn is at this step)
        r.open(f.is_some());
        g.add(&r);
    }
    let word = match f.map(|f| &f.state) {
        None => Some("ut.b_go"),
        Some(State::NotSetUp | State::Off(None)) => Some("ut.b_go_choose"),
        Some(State::NeverRan) => Some("ut.b_go_first"),
        _ => None,
    };
    if let Some(b) = go(st, ctx, f, app, word) {
        // (filled while there is something to do)
        if f.is_none_or(|f| f.holds(now) != Holds::Yes) {
            b.remove_css_class("k-btn");
            b.add_css_class("k-main");
        }
        b.set_halign(gtk::Align::Start);
        b.set_margin_top(crate::theme::rem(0.6));
        g.add_free(&b);
    }
    g.root
}

/// "1. …", "2. …"
fn numbered(v: &gtk::Box, steps: &[String]) {
    for (i, s) in steps.iter().enumerate() {
        let l = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let nth = label(&format!("{}.", i + 1), &["net-nth"]);
        nth.set_valign(gtk::Align::Start);
        l.append(&nth);
        let t = label(s, &["net-step"]);
        t.set_hexpand(true);
        l.append(&t);
        v.append(&l);
    }
}

/// Open what is here, or add what is not (through the review like every app; after it this page is
/// where one goes on). `word`: what the button says instead of "Open Kup".
fn go(st: &Rc<Studio>, ctx: &Rc<Ctx>, f: Option<&Found>, app: &str, word: Option<&'static str>) -> Option<gtk::Button> {
    let w = Rc::downgrade(st);
    let entry = f.and_then(|f| gio::DesktopAppInfo::new(f.desktop));
    if let Some(e) = entry {
        let b = button(&word.map_or_else(|| trf("net.open", &[&ltr(&e.name())]), |k| tr(k).to_string()));
        b.connect_clicked(move |_| {
            if let (Some(st), Err(x)) = (w.upgrade(), e.launch(&[], gio::AppLaunchContext::NONE)) {
                st.toast(&x.to_string());
            }
        });
        return Some(b);
    }
    if let Some(f) = f.filter(|_| safety::made_up()) {
        return Some(button(&word.map_or_else(|| trf("net.open", &[&ltr(f.name)]), |k| tr(k).to_string())));
    }
    // (a program that is here without an entry in the menu; snapper itself never has one, the app
    // for it is Btrfs Assistant)
    if f.is_some() && app != "btrfs-assistant" {
        return None;
    }
    let name = ctx.cat.app(app)?.name.clone();
    let b = button(&word.map_or_else(|| trf("net.add", &[&ltr(&name)]), |k| tr(k).to_string()));
    let (app, own) = (app.to_string(), word.is_some());
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            let next = (tr(if own { "ut.b_go_choose" } else { "ut.b_go_on" }).to_string(), "safety".to_string());
            st.review_then(Profile { name: name.clone(), apps: vec![app.clone()], ..Default::default() }, name.clone(), Some(next));
        }
    });
    Some(b)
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

// ---------------------------------------------------------------- the PC from before an update

/// What to do when an update went wrong, for this PC's own start menu.
pub struct Way {
    /// one sentence before the steps
    pub first: String,
    pub steps: Vec<String>,
    /// what is good to know about it
    pub know: Vec<String>,
}

/// The same words for this page and for Help ("The PC will not start"). `last`: the snapshot that
/// was taken just before the last update, and when. (Reads files: off the window's thread.)
pub fn before_update() -> Way {
    if safety::made_up() && std::env::var_os("ANDALUS_UPDATES_ROOT").is_none() {
        let menu = if std::env::var("ANDALUS_CENTER_SHOT_SHEET").is_ok_and(|v| v == "grub") { Menu::Grub } else { Menu::Limine };
        return way(&Back { before_each: true, menu, home_apart: true }, true, Some((478, times::now() - 9 * 86_400)));
    }
    let env = updates::Env::here();
    let last = sysupdates::last(&env).and_then(|u| Some((u.snapshot?, u.at)));
    way(&sysupdates::back(&env), safety::read().btrfs, last)
}

fn way(b: &Back, btrfs: bool, last: Option<(u32, i64)>) -> Way {
    let all = |k: &[&'static str]| k.iter().map(|k| quoted(tr(k))).collect::<Vec<_>>();
    if !b.before_each {
        return Way { first: tr(if btrfs { "ut.w_none" } else { "ut.w_no_btrfs" }).into(), steps: vec![], know: vec![] };
    }
    let mut steps = all(match b.menu {
        Menu::Limine => &["ut.w_limine_1", "ut.w_pick", "ut.w_limine_3", "ut.w_limine_4"],
        Menu::Grub => &["ut.w_grub_1", "ut.w_pick", "ut.w_grub_3", "ut.w_grub_4"],
        Menu::None => &["ut.w_app_1", "ut.w_app_2", "ut.w_grub_4"],
    });
    if let Some((n, at)) = last {
        let l = trf("ut.w_last", &[&n, &widgets::date_in(&at.to_string())]);
        steps[1] = format!("{} {l}", steps[1]);
    }
    if b.menu == Menu::Limine {
        steps[1] = format!("{} {}", steps[1], quoted(tr("ut.w_open")));
    }
    // (snap-pac takes the snapshot while pacman holds its lock: it comes back too, whichever way)
    steps.push(quoted(tr("ut.w_lock")));
    let know = all(&[if b.home_apart { "ut.w_files" } else { "ut.w_files_too" }, "ut.w_kernel"]);
    Way { first: tr(if b.menu == Menu::None { "ut.w_first_app" } else { "ut.w_first" }).into(), steps, know }
}

/// "The PC from before an update": how to get there. It only says how; nothing is restored by us.
pub fn before_update_sheet(st: &Rc<Studio>) {
    let w = Rc::downgrade(st);
    st.spawn(async move {
        let way = engine::bg(before_update).await;
        let Some(st) = w.upgrade() else { return };
        let d = adw::AlertDialog::new(Some(tr("ut.b_before")), Some(&way.first));
        d.set_prefer_wide_layout(true);
        if !way.steps.is_empty() {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
            numbered(&v, &way.steps);
            for k in &way.know {
                v.append(&super::updates::know(Level::Info, k, ""));
            }
            d.set_extra_child(Some(&v));
        }
        d.add_response("close", tr("common.close"));
        d.set_close_response("close");
        d.present(Some(&st.host));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use safetynet::holds;

    #[test]
    fn the_heading_never_calls_a_weak_copy_fine() {
        let now = 1_798_139_455;
        let f = |state, to| Found { net: Net::Files, app: "kup", name: "Kup", state, to, count: None, by_itself: None, desktop: "" };
        assert_eq!(says(None, Holds::Yes, now).1, tr("ut.b_none"));
        for s in [State::Unknown, State::NeverRan, State::NotSetUp, State::Off(Some(now)), State::Failed(Some(now)), State::Last(now - 30 * 86_400)] {
            assert_eq!(says(Some(&f(s.clone(), Where::OtherDisk)), Holds::Yes, now).0, None, "{s:?}");
        }
        assert_eq!(says(Some(&f(State::Last(now - 60), Where::SameDisk)), Holds::Yes, now).0, None);
        let good = f(State::Last(now - 60), Where::OtherDisk);
        assert_eq!(holds(std::slice::from_ref(&good), Net::Files, now), Holds::Yes);
        assert_eq!(says(Some(&good), Holds::Yes, now).1, tr("ut.b_all"));
        assert_eq!(says(Some(&good), Holds::No, now).1, tr("ut.b_files"));
    }

    #[test]
    fn the_way_back_is_that_of_this_pc() {
        let b = |menu| Back { before_each: true, menu, home_apart: true };
        let l = way(&b(Menu::Limine), true, Some((478, 1_798_139_455)));
        assert!(l.steps.len() == 5 && l.steps[1].contains("478") && l.steps[2].contains("Restore now"));
        assert!(way(&b(Menu::Grub), true, None).steps[2].contains("Browse/Restore"));
        // no snapshot: no steps that cannot be followed
        assert!(way(&Back::default(), true, None).steps.is_empty());
        assert_ne!(way(&Back::default(), true, None).first, way(&Back::default(), false, None).first);
    }

    #[test]
    fn every_app_has_its_steps_and_is_in_the_catalogue() {
        let cat = andalus_core::catalog::Catalog::load().unwrap();
        for n in [Net::System, Net::Files, Net::Games] {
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
