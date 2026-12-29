//! Printers: which one is ready, a test page, what waits to be printed, and the ones found nearby.
//! Where printing is not set up, one button leads to the review of the setting that does it. Adding a
//! printer and letting a stopped one go on need CUPS's own right: KDE's page does both.
//!
//! What a job is called is shown and never written down.
use super::bare::{bare, beside, narrow, two};
use crate::engine::bg;
use crate::glance;
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use crate::{kdepages, widgets};
use adw::prelude::*;
use andalus_core::printing::{self, Job, Printer, Printing};
use andalus_core::{profile::Profile, ttest};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

const KDE: &str = "kcm_printer_manager";
/// How often is asked again while the page is looked at: with something to print, and without.
const BUSY: u32 = 5;
const CALM: u32 = 30;

struct Desk {
    st: Weak<Studio>,
    status: Rc<Status>,
    hold: gtk::Box,
    shows: Cell<&'static str>,
    rooms: RefCell<Option<Rooms>>,
    last: RefCell<Option<Printing>>,
    asks: Cell<bool>,
}

struct Rooms {
    printers: (Group, ThingList),
    jobs: (Group, ThingList),
    found: (Group, ThingList),
    /// the menus know who is the usual one: they are made anew when that changed
    usual: RefCell<String>,
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let status = status(st);
    let p = Rc::new(page(st, &status));
    let hold = gtk::Box::new(gtk::Orientation::Vertical, 0);
    p.wide(&hold);
    p.last(&links("", &[
        link_row(st, Sign::None, tr("pt.scan"), tr("pt.scan_d"), To::Page("center-apps", Some("skanpage"))),
        link_row(st, Sign::None, tr("pt.kde"), tr("pt.kde_d"), To::Kde(KDE)),
    ]));
    let d = Rc::new(Desk { st: Rc::downgrade(st), status, hold, shows: Cell::new(""), rooms: RefCell::default(), last: RefCell::default(), asks: Cell::new(false) });
    d.waits();
    let w = Rc::downgrade(&d);
    st.spawn(async move {
        ask_now(&w).await;
        glib::spawn_future_local(follow(w));
    });
    arrive(st, &p);
    st.keep(d);
    st.keep(p.clone());
    p.widget()
}

/// Ask CUPS, and show it.
async fn ask_now(w: &Weak<Desk>) {
    if w.upgrade().is_none_or(|d| d.asks.replace(true)) {
        return;
    }
    let now = bg(printing::look).await;
    if let Some(d) = w.upgrade() {
        d.asks.set(false);
        d.show(now);
    }
}

async fn follow(w: Weak<Desk>) {
    let mut n = 0;
    loop {
        glib::timeout_future(Duration::from_secs(1)).await;
        let Some(d) = w.upgrade() else { return };
        if !d.hold.is_mapped() || d.hold.root().and_downcast::<gtk::Window>().is_none_or(|w| w.is_suspended()) {
            continue;
        }
        n += 1;
        let busy = matches!(&*d.last.borrow(), Some(Printing::Here { jobs, .. }) if !jobs.is_empty());
        drop(d);
        if n >= if busy { BUSY } else { CALM } {
            n = 0;
            ask_now(&w).await;
        }
    }
}

fn set_up(st: &Rc<Studio>) {
    st.review(Profile { name: tr("or.printers").into(), tweaks: vec!["printing".into()], ..Default::default() }, tr("or.printers").into());
}

/// Only what lets a printer that is there be reached.
fn repair(st: &Weak<Studio>) {
    if let Some(st) = st.upgrade() {
        st.review(Profile { name: tr("pt.repair_t").into(), tweaks: vec!["printer-names".into()], ..Default::default() }, tr("pt.repair_t").into());
    }
}

/// KDE's page of the printers; where that is missing, the setting that brings it.
fn in_kde(st: &Weak<Studio>) {
    let Some(st) = st.upgrade() else { return };
    glib::spawn_future_local(async move {
        if bg(|| kdepages::has(KDE)).await { kdepages::open(&st, KDE) } else { set_up(&st) }
    });
}

impl Desk {
    fn waits(&self) {
        self.shows.set("");
        self.rooms.take();
        widgets::clear(&self.hold);
        self.hold.append(&narrow(&loading(2)));
        self.status.say(tr("pt.looking"), tr("pt.looking_d"));
        self.status.level(None);
    }

    fn show(self: &Rc<Self>, now: Printing) {
        let what = match &now {
            Printing::Missing => "missing",
            Printing::Off => "off",
            Printing::Here { printers, found, .. } if printers.is_empty() && found.is_empty() => "none",
            // (the ones nearby stand beside those one has)
            Printing::Here { printers, found, .. } if !printers.is_empty() && !found.is_empty() => "two",
            Printing::Here { .. } => "here",
        };
        let (title, sub, l) = heading(&now);
        self.status.say(&title, &sub);
        self.status.level(l);
        if self.shows.replace(what) != what {
            self.fill(what);
        }
        if let Printing::Here { printers, found, jobs, own_way } = &now {
            self.renew(printers, found, jobs, *own_way);
        }
        self.last.replace(Some(now));
    }

    fn fill(self: &Rc<Self>, what: &str) {
        widgets::clear(&self.hold);
        self.rooms.take();
        let w = self.st.clone();
        let go: Box<dyn Fn()> = Box::new(move || {
            if let Some(st) = w.upgrade() {
                set_up(&st);
            }
        });
        let v = match what {
            "missing" | "off" => {
                let b = if what == "off" { bare("print", tr("pt.off_t"), tr("pt.off_d"), tr("pt.off_go")) } else { bare("print", tr("pt.missing_t"), tr("pt.missing_d"), tr("pt.set_up")) };
                b.on_press(go);
                let rows = [("net", "pt.w_net"), ("plus", "pt.w_usb"), ("page", "pt.w_pdf")].map(|(g, k)| Row::new(Sign::Glyph(g), tr(k), tr(match k {
                    "pt.w_net" => "pt.w_net_d",
                    "pt.w_usb" => "pt.w_usb_d",
                    _ => "pt.w_pdf_d",
                })));
                return self.hold.append(&two(&b.root, &beside(tr("pt.w"), &rows)));
            }
            "none" => {
                let w = Rc::downgrade(self);
                let b = bare("print", tr("pt.none_t"), tr("pt.none_d"), tr("pt.again"));
                b.on_press(move || {
                    if let Some(d) = w.upgrade() {
                        d.waits();
                        d.again();
                    }
                });
                let old = Row::new(Sign::Glyph("print"), tr("pt.h_old"), tr("pt.h_old_d"));
                let open = small_button(tr("pt.add"));
                open.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("pt.add"), tr("pt.h_old")))]);
                old.end_named(&open, None);
                let w = self.st.clone();
                open.connect_clicked(move |_| in_kde(&w));
                let rows = [Row::new(Sign::Glyph("net"), tr("pt.h_net"), tr("pt.h_net_d")), Row::new(Sign::Glyph("plus"), tr("pt.h_usb"), tr("pt.h_usb_d")), old];
                return self.hold.append(&two(&b.root, &beside(tr("pt.h"), &rows)));
            }
            _ => {
                let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
                b.add_css_class("so-side");
                let near = gtk::Box::new(gtk::Orientation::Vertical, 0);
                let room = |b: &gtk::Box, k: &'static str| {
                    let (g, l) = (group(tr(k), ""), thing_list(tr(k)));
                    g.add(&l.root);
                    b.append(&g.root);
                    (g, l)
                };
                // (what waits is why one comes here: before the rest, when there is something)
                let r = Rooms { jobs: room(&b, "pt.jobs"), printers: room(&b, "pt.yours"), found: room(if what == "two" { &near } else { &b }, "pt.found"), usual: RefCell::default() };
                self.rooms.replace(Some(r));
                if what == "two" {
                    self.hold.append(&two(&b, &near));
                    return;
                }
                b
            }
        };
        self.hold.append(&narrow(&v));
    }

    fn again(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move { ask_now(&w).await });
    }

    fn renew(self: &Rc<Self>, printers: &[Printer], found: &[Printer], jobs: &[Job], own_way: bool) {
        let r = self.rooms.borrow();
        let Some(r) = r.as_ref() else { return };
        r.jobs.0.root.set_visible(!jobs.is_empty());
        r.printers.0.root.set_visible(!printers.is_empty());
        r.found.0.root.set_visible(!found.is_empty());

        let usual = printers.iter().chain(found).find(|p| p.usual).map(|p| p.id.clone()).unwrap_or_default();
        r.usual.replace(usual);
        // (what can be done with it is part of what it is here: another state, another row)
        let of = |p: &Printer| (format!("{} {} {} {} {own_way}", p.id, p.stopped, p.usual, p.lost), p.clone());
        r.printers.1.renew(&printers.iter().map(of).collect::<Vec<_>>(), |_, p| self.printer(p, own_way, true), |t, p| {
            let (text, l) = match p {
                _ if p.lost => (tr("pt.lost_d"), Level::Warn),
                _ if p.stopped => (tr("pt.stopped"), Level::Warn),
                _ if p.usual => (tr("pt.usual"), Level::Ok),
                _ => (tr("pt.idle"), Level::Info),
            };
            t.say(text, l);
            t.row.lit(p.usual && !p.stopped && !p.lost);
        });

        let name = |id: &str| printers.iter().chain(found).find(|p| p.id == id).map_or_else(String::new, |p| glance::own(&p.name));
        r.jobs.1.renew(&jobs.iter().map(|j| (j.id.clone(), j.clone())).collect::<Vec<_>>(), |_, j| {
            let title = if j.title.is_empty() || j.title == "(stdin)" { tr("pt.untitled").to_string() } else { glance::own(&j.title) };
            let t = thing_row(Sign::Glyph("page"), &title, "", Level::Info);
            let (w, id) = (Rc::downgrade(self), j.id.clone());
            t.act(tr("common.cancel"), move || {
                let id = id.clone();
                if let Some(d) = w.upgrade() {
                    d.done(move || printing::cancel(&id), |_| {});
                }
            });
            t
        }, |t, j| t.say(&if j.now { tr("pt.now").to_string() } else { trf("pt.on", &[&name(&j.printer)]) }, if j.now { Level::Ok } else { Level::Info }));

        r.found.1.renew(&found.iter().map(of).collect::<Vec<_>>(), |_, p| self.printer(p, own_way, false), |t, p| {
            let (text, l) = match p {
                _ if p.lost => (tr("pt.lost_d"), Level::Warn),
                _ if p.usual => (tr("pt.usual"), Level::Ok),
                _ => (tr("pt.found_d"), Level::Info),
            };
            t.say(text, l);
            t.row.lit(p.usual && !p.lost);
        });
    }

    /// The one repair of a printer that cannot be reached, where it is ours to do.
    fn mend(&self, t: &ThingRow, own_way: bool) {
        if !own_way {
            let w = self.st.clone();
            t.act(tr("pt.repair"), move || repair(&w));
        }
    }

    fn test(self: &Rc<Self>, t: &ThingRow, id: &str) {
        let (w, id) = (Rc::downgrade(self), id.to_string());
        t.act(tr("pt.test"), move || {
            let id = id.clone();
            if let Some(d) = w.upgrade() {
                d.done(move || printing::test_page(&id, &ttest::cache_dir()), |st| st.toast(tr("pt.sent")));
            }
        });
    }

    fn printer(self: &Rc<Self>, p: &Printer, own_way: bool, kept: bool) -> ThingRow {
        let t = thing_row(Sign::Glyph("print"), &glance::own(&p.name), "", Level::Info);
        if p.lost {
            self.mend(&t, own_way);
        } else if p.stopped {
            let w = self.st.clone();
            t.act(tr("pt.go_on"), move || in_kde(&w));
        } else {
            self.test(&t, &p.id);
        }
        // (KDE knows only the kept ones)
        let mut more = if kept { vec![("kde", tr("pt.settings"), false)] } else { vec![] };
        if !p.usual && !p.lost {
            more.insert(0, ("usual", tr("pt.make_usual"), false));
        }
        if more.is_empty() {
            return t;
        }
        let (w, p) = (Rc::downgrade(self), p.clone());
        t.more(&more, move |id| {
            let Some(d) = w.upgrade() else { return };
            if id == "kde" {
                return in_kde(&d.st);
            }
            // at once, and back to the one before
            let before = d.rooms.borrow().as_ref().map(|r| r.usual.borrow().clone()).unwrap_or_default();
            let (new, name, w) = (p.id.clone(), glance::own(&p.name), Rc::downgrade(&d));
            d.done(move || printing::make_usual(&new), move |st| {
                let text = trf("pt.now_usual", &[&name]);
                if before.is_empty() {
                    return st.toast(&text);
                }
                st.toast_with(&text, tr("hist.undo"), move |_| {
                    let before = before.clone();
                    match w.upgrade() {
                        Some(d) => d.done(move || printing::make_usual(&before), |_| {}),
                        // (the page was left: it goes back all the same)
                        None => drop(glib::spawn_future_local(async move { bg(move || printing::make_usual(&before)).await })),
                    }
                });
            });
        });
        t
    }

    /// Do it on another thread, say what came of it, and read anew.
    fn done(self: &Rc<Self>, f: impl FnOnce() -> bool + Send + 'static, ok: impl FnOnce(&Rc<Studio>) + 'static) {
        let (w, st) = (Rc::downgrade(self), self.st.clone());
        glib::spawn_future_local(async move {
            let good = bg(f).await;
            if let Some(st) = st.upgrade() {
                if good { ok(&st) } else { st.toast(tr("pt.failed")) }
            }
            ask_now(&w).await;
        });
    }
}

fn heading(p: &Printing) -> (String, String, Option<Level>) {
    let Printing::Here { printers, found, jobs, own_way } = p else {
        return (tr(if *p == Printing::Off { "pt.off" } else { "pt.missing" }).into(), String::new(), None);
    };
    let own = |p: &Printer| glance::own(&p.name);
    if let Some(p) = printers.iter().find(|p| p.stopped && (p.usual || p.jobs > 0)) {
        return (trf("pt.halted", &[&own(p)]), tr("pt.halted_sub").into(), Some(Level::Warn));
    }
    // one that cannot be reached is news when it is the one programs print on, or the only one
    let first = printers.iter().find(|p| p.usual && p.lost).or(printers.iter().all(|p| p.lost).then(|| printers.first()).flatten()).map(own);
    let first = first.or_else(|| (printers.is_empty() && found.iter().all(|f| f.lost)).then(|| found.first()).flatten().map(own));
    if let Some(name) = first {
        return (trf("pt.lost", &[&name]), tr(if *own_way { "pt.lost_own" } else { "pt.lost_sub" }).into(), Some(Level::Warn));
    }
    let waits = if jobs.is_empty() { String::new() } else { trn("gl7.waiting", jobs.len(), &[]) };
    if let Some(p) = jobs.iter().find(|j| j.now).and_then(|j| printers.iter().chain(found).find(|p| p.id == j.printer)) {
        // (the one that prints is not one that waits)
        return (trf("pt.prints", &[&own(p)]), if jobs.len() > 1 { trn("gl7.waiting", jobs.len() - 1, &[]) } else { String::new() }, None);
    }
    let title = match (&printers[..], &found[..]) {
        ([], []) => tr("pt.none").into(),
        ([], _) => {
            let ready: Vec<_> = found.iter().filter(|f| !f.lost).collect();
            match ready.iter().find(|p| p.usual).or(if ready.len() == 1 { ready.first() } else { None }) {
                Some(p) => trf("pt.ready", &[&own(p)]),
                None => trn("pt.many", ready.len(), &[]),
            }
        }
        (all, _) => match all.iter().chain(found).find(|p| p.usual).or(if all.len() == 1 { all.first() } else { None }) {
            Some(p) => trf("pt.ready", &[&own(p)]),
            None => trn("pt.many", all.iter().filter(|p| !p.stopped).count(), &[]),
        },
    };
    (title, waits, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heading_says_what_matters_most() {
        let p = |id: &str, stopped, usual, jobs| Printer { id: id.into(), name: id.into(), stopped, usual, jobs, lost: false };
        let j = |p: &str, now| Job { id: format!("{p}-1"), printer: p.into(), title: String::new(), now };
        let h = |printers, found: &[&str], jobs| heading(&Printing::Here { printers, found: found.iter().map(|f| Printer { lost: f.starts_with('-'), ..p(f, false, false, 0) }).collect(), jobs, own_way: false });
        assert_eq!(heading(&Printing::Missing).0, "Printing is not set up");
        assert_eq!(h(vec![], &[], vec![]).0, "No printer found");
        assert_eq!(h(vec![], &["B"], vec![]).0, "B is ready");
        assert_eq!(h(vec![], &["B", "C"], vec![]).0, "2 printers are ready");
        assert_eq!((h(vec![], &["-B"], vec![]).0.as_str(), h(vec![], &["-B"], vec![]).2), ("-B cannot be reached yet", Some(Level::Warn)));
        assert_eq!(h(vec![], &["-B", "C"], vec![]).0, "C is ready", "one that works is enough");
        let lost = Printer { lost: true, ..p("A", false, true, 0) };
        assert_eq!(h(vec![lost, p("B", false, false, 0)], &[], vec![]).0, "A cannot be reached yet");
        assert_eq!(h(vec![p("A", false, false, 0), p("B", false, true, 0)], &["C"], vec![]).0, "B is ready");
        assert_eq!(h(vec![p("A", false, false, 0), p("B", false, false, 0)], &[], vec![]).0, "2 printers are ready");
        // a stopped one nobody waits for is no news
        assert_eq!(h(vec![p("A", true, false, 0), p("B", false, true, 0)], &[], vec![]).0, "B is ready");
        assert_eq!(h(vec![p("A", true, false, 1), p("B", false, true, 0)], &[], vec![j("A", false)]), ("A has stopped".into(), tr("pt.halted_sub").into(), Some(Level::Warn)));
        let prints = h(vec![p("A", false, true, 2)], &[], vec![j("A", true), j("A", false)]);
        assert_eq!((prints.0.as_str(), prints.1.as_str()), ("A is printing", "1 print job waits"));
    }
}
