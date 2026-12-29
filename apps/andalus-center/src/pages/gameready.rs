//! Is this PC ready for games? One line on the page, the points behind it in a window; and what to
//! try when a game does not start (Help leads there too). Everything is read with the checks Help
//! has, without a password; what is wrong is mended there or in the review, never from here.
use super::gameknow::Game;
use super::gamedetails::steps;
use crate::engine::{self, Ctx, Level, TState};
use crate::i18n::{is_arabic, tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::gameready::{self, WindowsDisk};
use andalus_core::gear::{Device, Kind};
use andalus_core::trouble::{Level as Found, Report};
use andalus_core::{live, screens, steamlib};
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

/// How a point stands. Only `Wrong` changes what the page says; `Better` adds a quiet word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stand {
    Wrong,
    Better,
    Unread,
    Good,
    Quiet,
}

/// Where a point's button leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Go {
    Restart,
    /// a page, and the place on it
    To(&'static str, &'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    pub id: &'static str,
    glyph: &'static str,
    pub name: &'static str,
    pub what: String,
    pub stand: Stand,
    act: Option<(&'static str, Go)>,
}

/// What was read of this PC.
#[derive(Debug, Clone, Default)]
struct Read {
    gpu: Option<Report>,
    steam: Option<Report>,
    pad: Option<Report>,
    /// Steam has been used here
    used: bool,
    disks: Vec<WindowsDisk>,
    card: Option<String>,
    /// the speed of the screen games run on, and the best it can do
    hz: Option<(i32, i32)>,
    /// the controllers' names, with their battery in words
    pads: Vec<(String, String)>,
}

/// What our own settings say: is there Steam, does NTSync wait, does the second card wait.
#[derive(Debug, Clone, Copy, Default)]
struct Ours {
    steam: bool,
    ntsync_off: bool,
    dual_off: bool,
}

fn read() -> Read {
    let check = |t: &str| super::trouble::run_user(t, "check").ok().map(|r| r.1).filter(|r| !r.statuses.is_empty());
    let root = live::root();
    let lib = steamlib::read_home(&andalus_core::data::home());
    let hz = screens::read().ok().and_then(|l| {
        let s = screens::game_screen(&l)?;
        Some((s.now()?.hz.round() as i32, s.best_hz()?.round() as i32))
    });
    Read { gpu: check("gpu"), steam: check("steam"), pad: check("controller"), used: lib.steam, disks: gameready::windows_disks(&root, &lib), card: gameready::second_card(&root), hz, pads: vec![] }
}

fn points(r: &Read, o: Ours) -> Vec<Point> {
    let mut v: Vec<Point> = vec![];
    let mut put = |id, glyph, name: &'static str, what: String, stand, act| v.push(Point { id, glyph, name: tr(name), what, stand, act });
    let has = |rep: &Option<Report>, key: &str| rep.as_ref().is_some_and(|r| r.statuses.iter().any(|s| s.key == key && s.level > Found::Done));
    let help = |at| Some((tr("g7.fix"), Go::To("troubleshoot", at)));

    // ---- the graphics card
    let card = r.gpu.as_ref().map(|g| {
        let mut n: Vec<String> = g.statuses.iter().filter(|s| s.key == "gpu_found").filter_map(|s| s.args.first()).map(|n| ltr(n)).collect();
        n.dedup();
        n.join(if is_arabic() { "، " } else { ", " })
    });
    let missing: Vec<&str> = r.gpu.iter().flat_map(|g| &g.statuses).filter(|s| s.key == "gpu_vk_missing").flat_map(|s| s.args.iter()).flat_map(|a| a.split_whitespace()).collect();
    let old = missing.iter().any(|p| p.starts_with("lib32-"));
    match &card {
        None => put("graphics", "gpu", "g7.r_gpu", tr("g7.r_unread").into(), Stand::Unread, help("game-start")),
        Some(_) if has(&r.gpu, "gpu_nvidia_mismatch") => put("graphics", "gpu", "g7.r_gpu", tr("g7.r_gpu_mix").into(), Stand::Wrong, Some((tr("g7.restart"), Go::Restart))),
        Some(c) if ["gpu_no_driver", "gpu_vk_none", "gpu_vk_software", "gpu_dkms_missing"].iter().any(|k| has(&r.gpu, k)) || missing.iter().any(|p| !p.starts_with("lib32-")) => {
            put("graphics", "gpu", "g7.r_gpu", trf("g7.r_gpu_no", &[c]), Stand::Wrong, help("game-start"));
        }
        Some(c) if has(&r.gpu, "gpu_nouveau") => put("graphics", "gpu", "g7.r_gpu", trf("g7.r_gpu_open", &[c]), Stand::Better, Some((tr("g7.see"), Go::To("thing", "drivers")))),
        Some(c) => put("graphics", "gpu", "g7.r_gpu", trf("g7.r_gpu_ok", &[c]), Stand::Good, None),
    }
    // ---- the second one of a laptop
    if let Some(c) = &r.card {
        let c = ltr(c);
        if o.dual_off {
            put("card", "bolt", "g7.r_card", trf("g7.r_card_no", &[&c]), Stand::Better, Some((tr("g7.setup"), Go::To("games", "while-dual-gpu-games"))));
        } else {
            put("card", "bolt", "g7.r_card", trf("g7.r_card_ok", &[&c]), Stand::Good, None);
        }
    }
    // ---- 32-bit parts: a Flatpak brings its own
    let native = r.steam.as_ref().is_some_and(|s| s.statuses.iter().any(|x| matches!(x.key.as_str(), "steam_lib32_ok" | "steam_lib32_missing" | "steam_multilib_ok" | "steam_no_multilib")));
    if old || has(&r.steam, "steam_lib32_missing") || has(&r.steam, "steam_no_multilib") {
        put("older", "plus", "g7.r_32", tr("g7.r_32_no").into(), Stand::Wrong, help("game-start"));
    } else if native {
        put("older", "plus", "g7.r_32", tr("g7.r_here").into(), Stand::Good, None);
    }
    // ---- Steam and where its games are
    let flatpak = r.steam.as_ref().is_some_and(|s| s.statuses.iter().any(|x| x.key == "steam_flatpak"));
    if native || flatpak || r.used || o.steam {
        put("steam", "game", "g7.r_steam", tr(if flatpak && !native { "g7.r_flatpak" } else { "g7.r_here" }).into(), Stand::Good, None);
    } else {
        put("steam", "game", "g7.r_steam", tr("g7.r_steam_no").into(), Stand::Quiet, Some((tr("g7.get"), Go::To("center-apps", "steam"))));
    }
    if let Some(d) = r.disks.first() {
        put("where", "ssd", "g7.r_where", format!("{} {}", trf("g7.r_ntfs", &[&ltr(&d.place.to_string_lossy())]), tr("g7.r_ntfs_do")), Stand::Better, None);
    } else if r.used {
        put("where", "ssd", "g7.r_where", tr("g7.r_where_ok").into(), Stand::Good, None);
    }
    // ---- the screen
    if let Some((now, best)) = r.hz {
        if best - now >= 10 {
            put("screen", "dev", "g7.r_screen", trf("g7.r_screen_no", &[&now, &best]), Stand::Better, Some((tr("g7.see"), Go::To("devices", "screens-speed"))));
        } else {
            put("screen", "dev", "g7.r_screen", trf("g7.r_screen_ok", &[&now]), Stand::Good, None);
        }
    }
    // ---- controllers: a word only when one is there
    let blocked = has(&r.pad, "pad_rules_missing") || has(&r.pad, "pad_no_uinput");
    for (name, battery) in &r.pads {
        let (what, stand, act) = if blocked {
            (trf("g7.r_pad_no", &[name]), Stand::Better, help("controller"))
        } else {
            let mut t = trf("g7.r_pad_ok", &[name]);
            if !battery.is_empty() {
                t = format!("{t} · {battery}");
            }
            (t, Stand::Good, Some((tr("g7.pad_test"), Go::To("troubleshoot", "controller"))))
        };
        put("pad", "game", "g7.r_pad", what, stand, act);
    }
    if has(&r.pad, "pad_xone_missing") {
        put("pad", "stick", "g7.r_pad", tr("g7.r_pad_x").into(), Stand::Better, help("controller"));
    }
    if o.ntsync_off {
        put("ntsync", "perf", "g7.r_sync", tr("g7.r_sync_d").into(), Stand::Quiet, Some((tr("g7.see"), Go::To("games", "while-ntsync"))));
    }
    // (what is wrong comes first; the rest keeps its order)
    v.sort_by_key(|p| match p.stand {
        Stand::Wrong => 0,
        Stand::Better => 1,
        _ => 2,
    });
    v
}

/// What the page's line says, with its sign; `small`: in fewer words.
pub fn line(p: &[Point], small: bool) -> (Level, String) {
    let n = |s: Stand| p.iter().filter(|x| x.stand == s).count();
    if n(Stand::Wrong) > 0 {
        let first = p.iter().find(|x| x.stand == Stand::Wrong).map_or("", |x| x.name);
        return (Level::Fail, trn("g7.ready_no", n(Stand::Wrong), &[&first]));
    }
    if p.iter().any(|x| x.id == "graphics" && x.stand == Stand::Unread) {
        return (Level::Info, tr("g7.ready_unread").into());
    }
    match (n(Stand::Better), small) {
        (0, false) => (Level::Ok, tr("g7.ready").into()),
        (0, true) => (Level::Ok, tr("g7.ready_s").into()),
        (_, true) => (Level::Info, tr("g7.ready_s_better").into()),
        (k, false) => (Level::Info, trn("g7.ready_better", k, &[])),
    }
}

thread_local! {
    /// What was found, and when: the page is opened often, the PC changes seldom.
    static KEPT: RefCell<Option<(i64, Read)>> = RefCell::default();
}

/// Minutes until it is looked at again.
const FRESH: i64 = 5;

fn ours(st: &Studio) -> Ours {
    let Some(ctx) = st.ctx.borrow().clone() else { return Ours::default() };
    let needed = |ctx: &Ctx, id: &str| matches!(ctx.state(id), TState::Needed(_));
    Ours { steam: ctx.installed.contains_key("steam"), ntsync_off: needed(&ctx, "ntsync"), dual_off: needed(&ctx, "dual-gpu-games") }
}

/// Look at this PC (or remember what was seen a moment ago), then `f`.
pub fn look(st: &Rc<Studio>, again: bool, f: impl FnOnce(&Rc<Studio>, Vec<Point>) + 'static) {
    let now = glib::real_time() / 60_000_000;
    let kept = KEPT.with_borrow(|k| k.as_ref().filter(|(at, _)| !again && now - at < FRESH).map(|(_, r)| r.clone()));
    st.with_ctx(move |st, _| {
        if let Some(r) = kept {
            f(st, points(&r, ours(st)));
            return;
        }
        let w = Rc::downgrade(st);
        st.spawn(async move {
            let mut r = engine::bg(read).await;
            let all: Vec<Device> = super::gear::read().await.unwrap_or_default();
            r.pads = all.iter().filter(|d| d.kind == Kind::Controller).map(|d| (super::gear::name(d), d.battery.map(super::gear::battery_line).unwrap_or_default())).collect();
            KEPT.with_borrow_mut(|k| *k = Some((now, r.clone())));
            if let Some(st) = w.upgrade() {
                f(&st, points(&r, ours(&st)));
            }
        });
    });
}

fn row(st: &Rc<Studio>, d: &adw::Dialog, p: &Point) -> gtk::Widget {
    let l = match p.stand {
        Stand::Wrong => Level::Fail,
        _ => Level::Info,
    };
    let r = thing_row(Sign::Glyph(p.glyph), p.name, &p.what, l);
    r.row.words(&[(tr("g7.good"), Some("check"), Level::Ok), (tr("g7.could"), Some("info"), Level::Info), (tr("g7.wrong"), Some("warn"), Level::Fail)]);
    match p.stand {
        Stand::Good if p.act.is_none() => r.row.state(tr("g7.good"), Level::Ok),
        Stand::Wrong => r.row.state(tr("g7.wrong"), Level::Fail),
        _ => {}
    }
    if let Some((verb, go)) = &p.act {
        let (w, d, go) = (Rc::downgrade(st), d.downgrade(), go.clone());
        r.act(verb, move || {
            if let Some(d) = d.upgrade() {
                d.close();
            }
            let Some(st) = w.upgrade() else { return };
            match &go {
                Go::Restart => crate::restart::ask(&st),
                Go::To(page, at) => st.go_at(page, Some((*at).into())),
            }
        });
    }
    r.row.upcast()
}

/// "Is this PC ready for games?": every point, what is wrong first.
pub fn show(st: &Rc<Studio>, p: &[Point]) {
    let s = sheet(tr("g7.ready_t"), 40.0);
    let g = group("", "");
    for x in p {
        g.add(&row(st, &s.dialog, x));
    }
    s.body.append(&g.root);
    s.dialog.present(Some(&st.host));
}

/// One of several things to do in turn, with its number.
pub fn nth_row(n: usize, name: &str, what: &str) -> Row {
    let l = gtk::Label::new(Some(&n.to_string()));
    l.add_css_class("nth");
    l.add_css_class("g7-nth");
    Row::new(Sign::Pic(l.upcast()), name, what)
}

/// "A game does not start": what this PC lacks, then what to try, the likeliest first. (Help and the
/// games' own windows lead here.)
pub fn does_not_start(st: &Rc<Studio>, game: Option<&Game>) {
    let title = game.map_or_else(|| tr("g7.s_title").to_string(), |g| trf("g7.s_title_of", &[&g.name]));
    let s = sheet(&title, 42.0);
    // ---- this PC
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let g = group("", "");
    let looks = Row::new(Sign::Glyph("find"), tr("g7.looking_pc"), "");
    g.add(&looks);
    holder.append(&g.root);
    s.body.append(&holder);
    let (h, d) = (holder.downgrade(), s.dialog.downgrade());
    look(st, false, move |st, p| {
        let (Some(h), Some(d)) = (h.upgrade(), d.upgrade()) else { return };
        widgets::clear(&h);
        let g = group("", "");
        let bad: Vec<&Point> = p.iter().filter(|x| x.stand == Stand::Wrong || x.id == "where" && x.stand == Stand::Better).collect();
        for x in &bad {
            g.add(&row(st, &d, x));
        }
        if bad.is_empty() {
            let r = Row::new(Sign::Glyph("check"), tr("g7.s_fine"), "");
            g.add(&r);
        }
        h.append(&g.root);
    });
    // ---- to try
    let g = group(tr("g7.s_try"), "");
    for (i, (name, what)) in [("g7.s_1", vec!["g7.s_1d"]), ("g7.s_2", vec!["g7.s_2a", "g7.s_2d"]), ("g7.s_3", vec!["g7.s_3d"])].into_iter().enumerate() {
        let what: Vec<&str> = what.into_iter().map(tr).collect();
        g.add(&nth_row(i + 1, tr(name), &what.join(" ")));
    }
    s.body.append(&g.root);
    // ---- lines
    let g = group(tr("g7.s_lines"), tr("g7.s_lines_d"));
    for (name, line) in [("g7.s_a", "PROTON_NO_NTSYNC=1 %command%"), ("g7.s_b", "PROTON_USE_WINED3D=1 %command%"), ("g7.s_c", "PROTON_LOG=1 %command%")] {
        let r = Row::new(Sign::None, tr(name), "");
        r.set_what(&ltr(line));
        r.end_named(&copy_button(tr(name), line), None);
        g.add(&r);
    }
    let how = g.fold(tr("g7.where"), "");
    how.add(&steps(&[tr("g7.p1"), tr("g7.p2"), tr("g7.p3")]));
    s.body.append(&g.root);
    // ---- further
    let to = |sign, k, at: &'static str| {
        let b = link_row(st, Sign::Glyph(sign), tr(k), "", To::Page("troubleshoot", Some(at)));
        let d = s.dialog.downgrade();
        b.connect_clicked(move |_| {
            if let Some(d) = d.upgrade() {
                d.close();
            }
        });
        b
    };
    s.body.append(&links("", &[to("tool", "g7.s_help", "game-start"), to("perf", "g7.s_slow", "game-slow"), to("game", "g7.s_pad", "controller")]));
    s.dialog.present(Some(&st.host));
}

/// The programs that bring games of other shops: our app's id, what comes with it, the names its
/// desktop file has.
const SHOPS: [(&str, &str, &[&str]); 4] = [
    ("heroic", "g7.sh_heroic", &["heroic.desktop", "com.heroicgameslauncher.hgl.desktop"]),
    ("lutris", "g7.sh_lutris", &["net.lutris.Lutris.desktop", "lutris.desktop"]),
    ("faugus", "g7.sh_faugus", &["faugus-launcher.desktop", "io.github.Faugus.faugus-launcher.desktop"]),
    ("bottles", "g7.sh_bottles", &["com.usebottles.bottles.desktop"]),
];

const STEAM: &[&str] = &["steam.desktop", "com.valvesoftware.Steam.desktop"];

/// Start a shop's program; when it is not here, its place on our Apps page.
fn open_or_get(st: &Rc<Studio>, here: bool, id: &str, files: &[&str]) {
    if let Some(a) = files.iter().filter(|_| here).find_map(|f| gio::DesktopAppInfo::new(f)) {
        if let Err(e) = a.launch(&[], gio::AppLaunchContext::NONE) {
            st.toast(e.message());
        }
        return;
    }
    st.go_at("center-apps", Some(id.into()));
}

/// The way to a first game: a shop, an account there, a game. Only the step one is at has a button.
pub fn first_game(st: &Rc<Studio>, ctx: &Ctx, l: &andalus_core::steamlib::Library) -> Group {
    let here = l.steam || ctx.installed.contains_key("steam");
    let at = if !here { 1 } else if !l.signed_in { 2 } else { 3 };
    let g = group(tr("g7.first"), "");
    let all = [("g7.first_1", "g7.first_1d", "g7.get_steam"), ("g7.first_2", "g7.first_2d", "g7.start_steam"), ("g7.first_3", "g7.first_3d", "g7.start_steam")];
    for (n, (name, what, verb)) in (1..).zip(all) {
        if n < at {
            let r = Row::new(Sign::Glyph("check"), tr(name), "");
            r.state(tr("g7.first_done"), Level::Ok);
            g.add(&r);
            continue;
        }
        let r = nth_row(n, tr(name), tr(what));
        if n == at {
            let b = main_button(tr(verb));
            let w = Rc::downgrade(st);
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    open_or_get(&st, here, "steam", STEAM);
                }
            });
            r.end_named(&b, None);
        }
        g.add(&r);
    }
    g
}

/// The other shops as rows; `d` closes when one leads to our Apps page.
fn shops(st: &Rc<Studio>, ctx: &Ctx, d: &adw::Dialog) -> Group {
    let g = group("", "");
    for (id, what, files) in SHOPS {
        let Some(app) = ctx.cat.apps.iter().find(|a| a.id == id) else { continue };
        let r = thing_row(Sign::Pic(widgets::app_icon(app, crate::theme::rem(2.2))), &app.name, tr(what), Level::Info);
        let here = ctx.installed.contains_key(id);
        let (w, d) = (Rc::downgrade(st), d.downgrade());
        r.act(tr(if here { "done.open" } else { "g7.get" }), move || {
            let Some(st) = w.upgrade() else { return };
            if let Some(d) = d.upgrade().filter(|_| !here) {
                d.close();
            }
            open_or_get(&st, here, id, files);
        });
        g.add(&r.row);
    }
    g
}

/// "Get games from Epic, GOG and others".
pub fn other_shops(st: &Rc<Studio>) {
    st.with_ctx(|st, ctx| {
        let s = sheet(tr("g7.l_shops"), 38.0);
        s.body.append(&label(tr("g7.sh_d"), &["g7-lead"]));
        s.body.append(&shops(st, ctx, &s.dialog).root);
        s.dialog.present(Some(&st.host));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::trouble::parse;

    fn good() -> Read {
        Read {
            gpu: Some(parse("@status\tok\tgpu_found\tAMD Radeon RX 9070\tamdgpu\n@status\tok\tgpu_vk_ok\n")),
            steam: Some(parse("@status\tok\tsteam_multilib_ok\n@status\tok\tsteam_lib32_ok\n")),
            pad: Some(parse("@status\tinfo\tpad_none\n")),
            used: true,
            hz: Some((165, 165)),
            ..Default::default()
        }
    }

    fn ids(p: &[Point], s: Stand) -> Vec<&'static str> {
        p.iter().filter(|x| x.stand == s).map(|x| x.id).collect()
    }

    #[test]
    fn a_pc_that_is_fine_says_so_in_one_line() {
        let p = points(&good(), Ours::default());
        assert_eq!(p.iter().map(|x| x.id).collect::<Vec<_>>(), ["graphics", "older", "steam", "where", "screen"]);
        assert!(p.iter().all(|x| x.stand == Stand::Good && x.act.is_none()));
        assert_eq!(line(&p, false).0, Level::Ok);
    }

    #[test]
    fn what_is_wrong_comes_first_and_counts() {
        let mut r = good();
        r.steam = Some(parse("@status\tok\tsteam_multilib_ok\n@status\tfail\tsteam_lib32_missing\tlib32-mesa\n"));
        r.hz = Some((60, 165));
        let p = points(&r, Ours::default());
        assert_eq!((p[0].id, p[1].id), ("older", "screen"));
        assert_eq!(line(&p, false).0, Level::Fail);
        // a screen that could be faster is no fault
        r.steam = good().steam;
        let p = points(&r, Ours::default());
        assert_eq!((line(&p, false).0, ids(&p, Stand::Better)), (Level::Info, vec!["screen"]));
    }

    #[test]
    fn what_could_not_be_read_is_no_tick() {
        let p = points(&Read { gpu: None, ..good() }, Ours::default());
        assert_eq!(ids(&p, Stand::Unread), ["graphics"]);
        assert_ne!(line(&p, false).0, Level::Ok);
        // no screens to be read: no row, and nothing claimed
        assert!(!points(&Read { hz: None, ..good() }, Ours::default()).iter().any(|x| x.id == "screen"));
    }

    #[test]
    fn a_laptop_with_two_cards_and_a_controller() {
        let r = Read { card: Some("GeForce RTX 4060".into()), pads: vec![("DualSense".into(), "80 %".into())], ..good() };
        let p = points(&r, Ours { dual_off: true, ntsync_off: true, steam: true });
        assert_eq!((ids(&p, Stand::Better), ids(&p, Stand::Quiet)), (vec!["card"], vec!["ntsync"]));
        assert!(p.iter().any(|x| x.id == "pad" && x.what.contains("80 %")));
        let r = Read { pad: Some(parse("@status\twarn\tpad_rules_missing\n")), ..r };
        assert_eq!(ids(&points(&r, Ours::default()), Stand::Better), ["pad"]);
    }

    #[test]
    fn a_flatpak_steam_brings_its_own_parts() {
        let r = Read { steam: Some(parse("@status\tinfo\tsteam_flatpak\n")), ..good() };
        assert!(!points(&r, Ours::default()).iter().any(|x| x.id == "older"));
        let none = Read { steam: None, used: false, ..good() };
        assert_eq!(ids(&points(&none, Ours::default()), Stand::Quiet), ["steam"]);
    }
}
