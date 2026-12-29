//! "Firewall": is it on, who may reach this PC, and what to do when a friend cannot join a game.
//!
//! How things are is read from the sockets that wait and from the firewall's own files
//! ([`andalus_core::reach`]); nothing is asked again and again. Every opening is a setting of ours, for
//! the home network alone. It needs the password, so it is a tick that waits for the review: the rows
//! are the kit's tick rows and not `setting_row`, because they say who gets in ("Kept out", "Let in")
//! and stand as the firewall itself has them, also where a rule was made elsewhere.
use crate::changes;
use crate::engine::{bg, Ctx, TState};
use crate::glance::own;
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::widgets::{label, ltr, monogram};
use andalus_core::reach::{self, Door, Guard, Known, Reach, View, MINECRAFT};
use andalus_core::tailscale;
use gtk::{gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

const ON: &str = "firewall-on";
/// The setting there was before these: the firewall with both openings in one.
const BUNDLE: &str = andalus_core::phone::TWEAK;
/// Turned on together with the firewall where they are installed, else it would cut the phone off.
const PHONE: [Known; 2] = [Known::KdeConnect, Known::LocalSend];
/// What starts Minecraft: who has one of these may want to let friends in.
const LAUNCHERS: [&str; 4] = ["prismlauncher", "minecraft-launcher", "org.prismlauncher.PrismLauncher", "com.mojang.Minecraft"];
const GUIDE: &str = "https://tailscale.com/kb/1137/minecraft";

/// The program's name, its id in the catalogue, and what being let in is good for.
fn about(k: Known) -> (&'static str, &'static str, &'static str) {
    match k {
        Known::KdeConnect => ("KDE Connect", "kdeconnect", "fw.for_kdeconnect"),
        Known::LocalSend => ("LocalSend", "localsend", "fw.for_localsend"),
        Known::Steam => ("Steam", "steam", "fw.for_steam"),
        Known::Minecraft => ("Minecraft", "prismlauncher", "fw.for_minecraft"),
        Known::Sunshine => ("Sunshine", "sunshine", "fw.for_sunshine"),
    }
}

/// Is the program here? (The firewall's own package is not what is asked.)
fn here(ctx: &Ctx, v: &View, k: Known) -> bool {
    let runs = v.doors.iter().any(|d| d.known == Some(k) || k == Known::Minecraft && d.world);
    let there = |p: &String| ctx.sys.installed(p);
    let packages = || {
        let Some(t) = ctx.tweak(k.setting()) else { return false };
        let need: Vec<&String> = t.when_installed.iter().filter(|p| *p != "ufw").collect();
        if k == Known::Minecraft {
            return LAUNCHERS.iter().any(|p| ctx.sys.installed(p));
        }
        need.iter().all(|p| there(p)) && (t.when_one_installed.is_empty() || t.when_one_installed.iter().any(there))
    };
    runs || packages()
}

/// The line under a program: from where, and what it is for. The second: how much it wants to be seen.
fn line(k: Known, r: Option<&Reach>, on: bool) -> (String, Level) {
    let good = tr(about(k).2);
    match r {
        // (no verdict: the firewall is off, or cannot be read)
        None => (good.into(), Level::Info),
        Some(Reach::Home) => (tr("fw.home").into(), Level::Info),
        Some(Reach::World) => (tr("fw.world").into(), Level::Warn),
        Some(Reach::Elsewhere(_)) if !on => (tr("fw.elsewhere").into(), Level::Warn),
        Some(_) => (good.into(), Level::Info),
    }
}

/// `shown`: the programs with a row of their own. They count when they are let in, also while they are
/// not running.
fn head(v: &View, tail: bool, shown: &dyn Fn(Known) -> bool) -> (String, String) {
    let comes = |r: Option<&Reach>| r.is_some_and(|r| *r >= Reach::Home);
    let mut who: std::collections::BTreeSet<(Option<Known>, &str)> = v.doors.iter().filter(|d| comes(d.reach())).map(|d| (d.known, if d.known.is_some() { "" } else { d.id.as_str() })).collect();
    who.extend(Known::ALL.into_iter().filter(|k| shown(*k) && comes(v.stands(*k))).map(|k| (Some(k), "")));
    let n = who.len();
    match &v.guard {
        Guard::On => {
            let who = match n {
                _ if v.net.is_none() => tr("fw.no_net").to_string(),
                0 if tail => tr("fw.nobody_tail").into(),
                0 => tr("fw.nobody").into(),
                n => trn("fw.reached", n, &[]),
            };
            (tr("fw.on").into(), who)
        }
        Guard::Off => (tr("fw.off").into(), tr("fw.off_d").into()),
        Guard::Other(who) => (trf("fw.other", &[&ltr(who)]), tr("fw.other_d").into()),
        Guard::Unknown => (tr("fw.unknown").into(), tr("fw.unknown_d").into()),
    }
}

/// What a program that waits is called, and its icon.
fn face(ctx: &Ctx, d: &Door) -> (String, gtk::Widget) {
    if let Some(k) = d.known {
        let (name, id, _) = about(k);
        return (name.into(), changes::app_icon(ctx, Some(id), name, 32));
    }
    let entry = (!d.id.is_empty() && !d.system).then(|| gio::DesktopAppInfo::new(&format!("{}.desktop", d.id))).flatten();
    let name = match &entry {
        Some(e) => e.name().to_string(),
        None if d.id.is_empty() => tr("fw.nameless").into(),
        None => d.id.clone(),
    };
    let icon = entry.and_then(|e| e.icon()).map(|i| {
        let i = gtk::Image::from_gicon(&i);
        i.set_pixel_size(32);
        i.upcast()
    });
    let pic = icon.unwrap_or_else(|| monogram(&name, 32).upcast());
    (if d.world { trf("fw.world_of", &[&own(&name)]) } else { own(&name) }, pic)
}

fn ports(d: &Door) -> String {
    let l: Vec<String> = d.ports.iter().take(6).map(|p| format!("{} {}", p.port, if p.tcp { "TCP" } else { "UDP" })).collect();
    format!("{}{}", l.join(", "), if d.ports.len() > 6 { " …" } else { "" })
}

/// The ports a program needs, for a firewall that is not ours to set.
fn needs(k: Known) -> String {
    let of = |tcp: bool| {
        let l: Vec<String> = k.ports().iter().filter(|p| p.2 == tcp).map(|(a, b, _)| if a == b { a.to_string() } else { format!("{a}-{b}") }).collect();
        (!l.is_empty()).then(|| format!("{} {}", if tcp { "TCP" } else { "UDP" }, l.join(", ")))
    };
    [of(true), of(false)].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn reach_word(r: Option<&Reach>) -> &'static str {
    match r {
        None => "",
        Some(Reach::Closed | Reach::Elsewhere(_)) => tr("fw.out"),
        Some(Reach::Home) => tr("fw.in"),
        Some(Reach::World) => tr("fw.in_world"),
    }
}

// ------------------------------------------------------------------------------------------- the page

/// A tick for one of our settings, standing as the firewall has it.
struct Gate {
    id: &'static str,
    row: TickRow,
    on: bool,
    never: Option<String>,
}

impl Gate {
    fn sync(&self, st: &Studio) {
        let s = match &self.never {
            _ if self.on => Stand::On,
            Some(why) => Stand::Never(why.clone()),
            None if st.waiting.borrow().tweaks.contains(self.id) => Stand::Chosen,
            None => Stand::Off,
        };
        self.row.set(s);
    }
}

/// Undo what the switch did. The firewall may have been on before Andalus (CachyOS brings it), and a
/// rule may be somebody else's: that is changed on KDE's page, so the way there is offered.
fn take_back(st: &Rc<Studio>, id: &'static str) {
    let w = Rc::downgrade(st);
    st.spawn(async move {
        let (ours, kde) = bg(move || {
            let run = |id| andalus_core::now::run_of(id).is_some();
            (if run(id) { Some(id) } else { Some(BUNDLE).filter(|b| id == ON && run(b)) }, crate::kdepages::has("kcm_firewall"))
        })
        .await;
        let Some(st) = w.upgrade() else { return };
        match ours {
            None if kde => ask(&st, Ask { title: tr("fw.kde_ask").into(), text: tr("fw.kde_ask_d").into(), verb: tr("fw.kde_go").into(), danger: false }, |st| crate::kdepages::open(st, "kcm_firewall")),
            _ => super::tweaks::turn_off(&st, ours.unwrap_or(id)),
        }
    });
}

struct Ui {
    st: Weak<Studio>,
    status: Rc<Status>,
    page: Page,
    gates: RefCell<Vec<Rc<Gate>>>,
    seen: RefCell<Option<(View, bool)>>,
    reading: Cell<bool>,
    active: RefCell<Option<glib::SignalHandlerId>>,
}

impl Drop for Ui {
    fn drop(&mut self) {
        if let (Some(st), Some(h)) = (self.st.upgrade(), self.active.take()) {
            st.win.disconnect(h);
        }
    }
}

/// `at`: the row that was asked for (a setting's id).
pub fn build(st: &Rc<Studio>, at: Option<String>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // (one chooses here: the bar has its place from the start)
    st.set_sill(true);
    st.fill_when_ready(&holder, move |st, _, holder| {
        let status = status(st);
        let page = page(st, &status);
        page.put(&loading(3));
        holder.append(&page.widget());
        let ui = Rc::new(Ui { st: Rc::downgrade(st), status, page, gates: RefCell::default(), seen: RefCell::default(), reading: Cell::new(false), active: RefCell::default() });
        ui.read(at);
        let w = Rc::downgrade(&ui);
        ui.active.replace(Some(st.win.connect_is_active_notify(move |win| {
            if let Some(u) = w.upgrade().filter(|_| win.is_active()) {
                u.read(None);
            }
        })));
        let w = Rc::downgrade(&ui);
        st.waits(move || {
            if let Some(u) = w.upgrade() {
                u.sync();
            }
        });
        st.show_waiting();
        st.keep(ui);
    });
    holder.upcast()
}

impl Ui {
    /// Look at what waits and at the rules; the page changes only if they are others than before.
    fn read(self: &Rc<Self>, at: Option<String>) {
        let Some(st) = self.st.upgrade() else { return };
        if self.reading.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        st.spawn(async move {
            let new = bg(|| (reach::read(), tailscale::read().is_some_and(|t| t.state == tailscale::State::Running))).await;
            let Some(u) = w.upgrade() else { return };
            u.reading.set(false);
            if u.seen.borrow().as_ref() != Some(&new) {
                u.lay(&new.0, new.1);
                u.seen.replace(Some(new));
                if let Some(at) = at {
                    arrive_at(&u.page.root, &at);
                }
            }
        });
    }

    fn sync(&self) {
        if let Some(st) = self.st.upgrade() {
            self.gates.borrow().iter().for_each(|g| g.sync(&st));
        }
    }

    fn choose(self: &Rc<Self>, id: &'static str, on: bool) {
        let Some(st) = self.st.upgrade() else { return };
        let Some(ctx) = st.ctx.borrow().clone() else { return };
        let mut ids = vec![id];
        if id == ON {
            // the phone and the files keep coming in; each can be unticked
            ids.extend(self.seen.borrow().iter().flat_map(|(v, _)| PHONE.into_iter().filter(|k| here(&ctx, v, *k)).collect::<Vec<_>>()).map(Known::setting));
        }
        for i in ids {
            if on { st.waiting.borrow_mut().tweaks.insert(i.into()) } else { st.waiting.borrow_mut().tweaks.remove(i) };
        }
        st.show_waiting();
        self.sync();
    }

    fn gate(self: &Rc<Self>, id: &'static str, row: TickRow, on: bool, never: Option<String>) -> Row {
        let w = Rc::downgrade(self);
        row.on_choose(move |yes| {
            if let Some(u) = w.upgrade() {
                u.choose(id, yes);
            }
        });
        let s = self.st.clone();
        row.on_off(move || {
            if let Some(st) = s.upgrade() {
                take_back(&st, id);
            }
        });
        let s = self.st.clone();
        row.row.info(move || {
            if let Some(st) = s.upgrade() {
                setting::about(&st, id);
            }
        });
        let r = row.row.clone().at(id);
        let g = Rc::new(Gate { id, row, on, never });
        if let Some(st) = self.st.upgrade() {
            g.sync(&st);
        }
        self.gates.borrow_mut().push(g);
        r
    }

    fn lay(self: &Rc<Self>, v: &View, tail: bool) {
        let Some(st) = self.st.upgrade() else { return };
        let Some(ctx) = st.ctx.borrow().clone() else { return };
        self.page.clear();
        self.gates.borrow_mut().clear();
        let (title, sub) = head(v, tail, &|k| here(&ctx, v, k));
        self.status.say(&title, &sub);
        let main = gtk::Box::new(gtk::Orientation::Vertical, crate::theme::rem(1.1));
        // the one switch, and what it means
        if matches!(v.guard, Guard::On | Guard::Off) {
            let g = group("", "");
            let on = v.guard == Guard::On;
            let never = match ctx.state(ON) {
                TState::Unavailable(_) if !on => ctx.tweak(ON).and_then(|t| super::tweakrow::unavailable_reason(&ctx, t)).or_else(|| Some(tr("kit.not_here").into())),
                _ => None,
            };
            g.add(&self.gate(ON, tick_row(Sign::Glyph("shield"), tr("fw.switch"), tr("fw.switch_d"), Stand::Off), on, never));
            main.append(&g.root);
        }
        main.append(&self.who(&ctx, v, tail));
        self.page.put(&main);
        if let Some((port, stays)) = v.game() {
            let g = group(tr("fw.friend"), "");
            self.friend(&st, v, port, stays, &|w| g.add_free(w), &|w| g.add(w));
            self.page.put(&g.root);
        } else if here(&ctx, v, Known::Minecraft) {
            let g = group("", "");
            let f = g.fold(tr("fw.friend"), tr("fw.friend_d"));
            self.friend(&st, v, MINECRAFT, true, &|w| f.add(w), &|w| f.add(w));
            self.page.put(&g.root);
        }
        if let Some(g) = everything(&ctx, v) {
            self.page.put(&g);
        }
        let mut ways = vec![link_row(&st, Sign::Glyph("shield"), tr("fw.kde"), tr("fw.kde_d"), To::Kde("kcm_firewall"))];
        // (a rule that is not ours can only be changed there: without that page, the way to it)
        let foreign = v.doors.iter().any(|d| d.known.is_none() && d.reach().is_some_and(|r| *r >= Reach::Home)) || Known::ALL.into_iter().any(|k| here(&ctx, v, k) && v.stands(k) == Some(&Reach::World));
        if foreign && v.guard == Guard::On && !ctx.sys.installed("plasma-firewall") {
            ways.push(link_row(&st, Sign::Glyph("shield"), tr("fw.kde"), tr("fw.kde_get"), To::Page("center-apps", Some("firewall"))));
        }
        self.page.last(&links("", &ways));
    }

    /// Who may reach this PC: the programs that are here, one row each.
    fn who(self: &Rc<Self>, ctx: &Ctx, v: &View, tail: bool) -> gtk::Box {
        let foreign = v.guard == Guard::Unknown || matches!(v.guard, Guard::Other(_));
        let (title, sub) = match v.guard {
            Guard::Off => ("fw.who", tr("fw.who_off")),
            _ if foreign => ("fw.wants", tr("fw.wants_d")),
            _ => ("fw.who", ""),
        };
        let g = group(tr(title), sub);
        let mut any = false;
        let judged = v.guard == Guard::On;
        // (before the firewall is installed no rule of ours can be chosen alone: those of the phone
        // come with it)
        let ufw = ctx.sys.installed("ufw") || judged;
        for k in Known::ALL.into_iter().filter(|k| here(ctx, v, *k)) {
            any = true;
            let r = v.stands(k);
            let (name, app, _) = about(k);
            let (says, l) = line(k, r, r == Some(&Reach::Home));
            let icon = Sign::Pic(changes::app_icon(ctx, Some(app), name, 32));
            if foreign || !ufw || r == Some(&Reach::World) {
                let row = Row::new(icon, name, "");
                row.what_is(&if !ufw && PHONE.contains(&k) { tr("fw.comes").to_string() } else { says }, l);
                if r == Some(&Reach::World) {
                    row.state(tr("fw.in_world"), Level::Warn);
                }
                if foreign {
                    row.tech(&needs(k));
                }
                g.add(&row);
                continue;
            }
            let t = tick_row(icon, name, "", Stand::Off);
            t.words(tr(if judged { "fw.out" } else { "fw.open_now" }), tr(if judged { "fw.will" } else { "fw.stays" }), tr("fw.in"));
            t.off_word(tr("fw.shut"));
            t.row.what_is(&says, l);
            g.add(&self.gate(k.setting(), t, judged && r == Some(&Reach::Home), None));
        }
        // programs without a setting of ours that do get in: whoever made that rule
        for d in v.doors.iter().filter(|d| d.known.is_none() && d.reach().is_some_and(|r| *r >= Reach::Home)) {
            any = true;
            let (name, pic) = face(ctx, d);
            let world = d.reach() == Some(&Reach::World);
            let row = Row::new(Sign::Pic(pic), &name, "");
            row.what_is(tr(if world { "fw.world" } else { "fw.own_rule" }), if world { Level::Warn } else { Level::Info });
            row.state(reach_word(d.reach()), if world { Level::Warn } else { Level::Ok });
            g.add(&row);
        }
        if !any {
            g.add(&Row::new(Sign::Glyph("info"), tr("fw.none"), tr("fw.none_d")));
        }
        // what this firewall does not see
        if judged && tail {
            g.add(&Row::new(Sign::Glyph("both"), tr("fw.tail"), tr("fw.tail_d")));
        }
        if v.docker {
            g.add(&Row::new(Sign::Glyph("info"), tr("fw.docker"), tr("fw.docker_d")));
        }
        g.root
    }

    /// "A friend cannot join": first where the friend is, for the answer is another one each.
    fn friend(self: &Rc<Self>, st: &Rc<Studio>, v: &View, port: u16, stays: bool, free: &dyn Fn(&gtk::Widget), row: &dyn Fn(&gtk::Widget)) {
        let c = seg_row(tr("fw.where"), "", &[("home", tr("fw.w_home")), ("away", tr("fw.w_away"))], "home");
        row(c.widget());
        let both = gtk::Stack::builder().vhomogeneous(true).hhomogeneous(true).build();
        let (home, away) = (gtk::Box::new(gtk::Orientation::Vertical, 0), gtk::Box::new(gtk::Orientation::Vertical, 0));
        let step = |b: &gtk::Box, t: &str| b.append(&label(t, &["nw-step"]));
        let open = v.guard == Guard::Off || v.stands(Known::Minecraft).is_some_and(|r| *r >= Reach::Home);
        if !stays {
            step(&home, &trf("fw.h_port", &[&ltr(&port.to_string()), &ltr(&MINECRAFT.to_string())]));
        } else {
            let mut n = 0;
            let mut next = |t: String| {
                n += 1;
                step(&home, &trf("nw.step", &[&ltr(&n.to_string()), &t]));
            };
            if v.game().is_none() {
                next(trf("fw.h_open", &[&ltr(&MINECRAFT.to_string())]));
            }
            if !open {
                next(tr("fw.h_allow").into());
            }
            next(tr("fw.h_join").into());
            if let Some(a) = v.net.as_ref().and_then(|n| n.address.as_ref()) {
                let f = fact_row(tr("fw.h_types"), &format!("{a}:{port}"));
                f.copy();
                home.append(&f.row);
            }
            step(&home, tr("fw.h_still"));
        }
        step(&away, tr("fw.a_router"));
        step(&away, tr("fw.a_tail"));
        away.append(&link_row(st, Sign::None, tr("fw.a_guide"), "", To::Web(GUIDE)));
        step(&away, tr("fw.a_port"));
        both.add_named(&home, Some("home"));
        both.add_named(&away, Some("away"));
        let b = both.downgrade();
        c.on_change(move |id| {
            if let Some(b) = b.upgrade() {
                b.set_visible_child_name(id);
            }
        });
        st.keep(Rc::new(c));
        free(both.upcast_ref());
    }
}

/// Every program that waits for others, with its ports: for who knows what a port is.
fn everything(ctx: &Ctx, v: &View) -> Option<gtk::Box> {
    let all: Vec<&Door> = v.doors.iter().chain(&v.quiet).collect();
    if all.is_empty() {
        return None;
    }
    let g = group("", "");
    let f = g.fold(tr("fw.all"), &trn("fw.all_n", all.len(), &[]));
    let f = super::phone::inside(&f, "at-firewall-all");
    for d in all {
        let (name, _) = face(ctx, d);
        let r = Row::new(Sign::None, &name, &ltr(&ports(d)));
        r.state(reach_word(d.reach()), if d.reach() == Some(&Reach::World) { Level::Warn } else { Level::Info });
        f.append(&r);
    }
    Some(g.root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::phone::Net;
    use andalus_core::reach::Port;

    fn view(guard: Guard, reach: &[Reach]) -> View {
        let net = Net { range: "192.168.1.0/24".into(), device: "wlan0".into(), address: Some("192.168.1.23".into()), wifi: true, name: None };
        let doors = reach.iter().enumerate().map(|(i, r)| Door { id: format!("p{i}"), system: false, known: None, world: false, ports: vec![Port { port: 1000 + i as u16, tcp: true, reach: Some(r.clone()) }] }).collect();
        View { guard, net: Some(net), doors, quiet: vec![], lets: vec![], stands: vec![], docker: false }
    }

    #[test]
    fn the_heading_counts_who_gets_in() {
        let says = |r: &[Reach]| head(&view(Guard::On, r), false, &|_| true).1;
        assert_eq!(says(&[Reach::Closed, Reach::Elsewhere("10.0.0.0/24".into())]), tr("fw.nobody"));
        assert_eq!(says(&[Reach::Closed, Reach::Home, Reach::World]), trn("fw.reached", 2, &[]));
        assert_eq!(head(&view(Guard::On, &[]), true, &|_| true).1, tr("fw.nobody_tail"));
        // let in and not running: counted, where it has a row
        let quiet = View { stands: vec![(Known::LocalSend, Reach::Home)], ..view(Guard::On, &[Reach::World]) };
        assert_eq!(head(&quiet, false, &|_| true).1, trn("fw.reached", 2, &[]));
        assert_eq!(head(&quiet, false, &|_| false).1, trn("fw.reached", 1, &[]));
        assert!(head(&view(Guard::Other("firewalld"), &[]), false, &|_| true).0.contains("firewalld"));
    }

    #[test]
    fn an_opening_of_another_network_is_said() {
        let old = Reach::Elsewhere("10.0.0.0/24".into());
        assert_eq!(line(Known::LocalSend, Some(&old), false), (tr("fw.elsewhere").into(), Level::Warn));
        assert_eq!(line(Known::LocalSend, Some(&Reach::Closed), false).0, tr("fw.for_localsend"));
        assert_eq!(line(Known::LocalSend, Some(&Reach::World), true).1, Level::Warn);
    }

    #[test]
    fn every_program_has_its_setting_and_its_app() {
        let (t, c) = (andalus_core::tweaks::load().unwrap(), andalus_core::catalog::Catalog::load().unwrap());
        for k in Known::ALL {
            assert!(t.iter().any(|t| t.id == k.setting()), "{k:?}");
            assert!(c.app(about(k).1).is_some(), "{k:?}");
            assert!(crate::i18n::try_tr(about(k).2).is_some(), "{k:?}");
        }
    }

    #[test]
    fn the_ports_for_another_firewall() {
        assert_eq!(needs(Known::Minecraft), "TCP 25565");
        assert_eq!(needs(Known::KdeConnect), "TCP 1714-1764, UDP 1714-1764");
    }
}
