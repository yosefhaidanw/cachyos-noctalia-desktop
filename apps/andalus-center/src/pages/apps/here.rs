//! "On this PC": every program one can open here, whatever brought it, with how much room it takes
//! and the way to take it out. A press on a row tells more and opens the program. What has no window
//! and what the desktop is made of are folded below.
use super::about::first_row;
use super::{open_program, program_sign, programs};
use crate::engine::Ctx;
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::pages::updates::amount;
use crate::shelf::Shelf;
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use crate::{find, removal};
use adw::prelude::*;
use andalus_core::installed::{From, Group, Program, Remove, Why};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    head: Rc<Status>,
    page: Page,
    field: gtk::SearchEntry,
    order: Choice,
    /// several are taken out together: a tick instead of the button
    many: gtk::ToggleButton,
    all: RefCell<Vec<Program>>,
    /// taken out while the page is open: the row stays where it is, so that the next press does not
    /// hit its neighbour
    gone: RefCell<BTreeSet<String>>,
    ends: RefCell<Vec<End>>,
}

/// The end of a row whose program can go: "Remove…", its tick, or that it is gone.
struct End {
    id: String,
    row: gtk::glib::WeakRef<Row>,
    stack: gtk::glib::WeakRef<gtk::Stack>,
    tick: Option<gtk::CheckButton>,
}

fn from(f: From) -> &'static str {
    tr(match f {
        From::Repo => "a7.src_repo",
        From::Aur => "a7.src_aur",
        From::Flathub => "a7.src_flathub",
        From::Web => "a7.src_web",
        From::Steam => "a7.src_steam",
        From::Hand => "a7.src_hand",
    })
}

/// "38 MB · CachyOS" (what was added by hand says that at its end, as the reason why it stays)
fn facts(p: &Program) -> String {
    let size = p.size.map(amount);
    let whose = (p.remove != Remove::No(Why::ByHand)).then(|| from(p.from).to_string());
    size.into_iter().chain(whose).collect::<Vec<_>>().join(" · ")
}

fn sorted(mut v: Vec<Program>, by: &str) -> Vec<Program> {
    match by {
        // (what is not known stands last)
        "size" => v.sort_by_key(|p| std::cmp::Reverse(p.size.unwrap_or(0))),
        "new" => v.sort_by_key(|p| std::cmp::Reverse(p.since.unwrap_or(0))),
        _ => {}
    }
    v
}

/// Those that fit what was typed, the best first.
fn fitting(all: &[Program], q: &str) -> Vec<Program> {
    let w: Vec<(String, String)> = all.iter().map(|p| (format!("{}\n{}", p.name, p.id.trim_end_matches(".desktop")), format!("{} {} {}", p.what, from(p.from), p.package.as_deref().unwrap_or("")))).collect();
    find::fitting(q, &w).into_iter().map(|i| all[i].clone()).collect()
}

impl Ui {
    fn row(self: &Rc<Self>, p: &Program) -> gtk::Box {
        let row = Row::new(program_sign(&self.ctx, p), &p.name, &facts(p)).at(p.catalog.as_deref().unwrap_or(&p.id));
        row.opens(&self.inside(p));
        self.end(&row, p);
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        cell.add_css_class("ap-cell");
        cell.append(&row);
        cell
    }

    /// The way out, or why there is none here.
    fn end(self: &Rc<Self>, row: &Row, p: &Program) {
        if let Remove::No(w) = &p.remove {
            if let Why::Steam(_) = w {
                let b = quiet_button(tr("a7.why_steam"));
                b.set_tooltip_text(Some(tr("kit.to_app")));
                let w = self.st.clone();
                b.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        widgets::launch_with(&st, "xdg-open", &["steam://nav/games"]);
                    }
                });
                return row.end_named(&b, None);
            }
            // (which ones is said inside: package names tell most people nothing)
            let short = if let Why::Needed(_) = w { tr("a7.why_others").into() } else { removal::why(&self.ctx, w) };
            return row.end_named(&word(&short), None);
        }
        let b = quiet_button(tr("a7.remove"));
        b.add_css_class("ap-out");
        b.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("a7.remove"), p.name))]);
        let (u, id) = (Rc::downgrade(self), p.id.clone());
        b.connect_clicked(move |_| {
            if let Some(u) = u.upgrade() {
                u.remove(&id);
            }
        });
        // (all it can say takes its room from the start: nothing moves when the page turns to ticks)
        let s = gtk::Stack::builder().hhomogeneous(true).vhomogeneous(true).build();
        s.add_named(&b, Some("ask"));
        let tick = removal::together(&p.remove).map(|packages| {
            let t = self.tick(p, packages);
            s.add_named(&t, Some("tick"));
            t
        });
        s.add_named(&word(tr("a7.removed")), Some("gone"));
        row.end_named(&s, None);
        let e = End { id: p.id.clone(), row: row.downgrade(), stack: s.downgrade(), tick };
        self.show(&e);
        self.ends.borrow_mut().push(e);
        // (Delete on the row asks as well)
        let k = gtk::EventControllerKey::new();
        let (u, id) = (Rc::downgrade(self), p.id.clone());
        k.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Delete {
                return gtk::glib::Propagation::Proceed;
            }
            if let Some(u) = u.upgrade() {
                u.remove(&id);
            }
            gtk::glib::Propagation::Stop
        });
        row.add_controller(k);
    }

    fn tick(&self, p: &Program, packages: Vec<String>) -> gtk::CheckButton {
        let t = gtk::CheckButton::builder().halign(gtk::Align::End).valign(gtk::Align::Center).build();
        t.add_css_class("k-tick");
        t.add_css_class("ap-tick");
        t.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("sh.remove"), p.name))]);
        let (w, id, name) = (self.st.clone(), p.id.clone(), p.name.clone());
        t.connect_toggled(move |t| {
            let Some(st) = w.upgrade() else { return };
            {
                let out = &mut st.waiting.borrow_mut().out;
                if t.is_active() == out.contains_key(&id) {
                    return;
                }
                if t.is_active() { out.insert(id.clone(), (name.clone(), packages.clone())); } else { out.remove(&id); }
            }
            st.show_waiting();
        });
        t
    }

    fn show(&self, e: &End) {
        let (Some(row), Some(s), Some(st)) = (e.row.upgrade(), e.stack.upgrade(), self.st.upgrade()) else { return };
        let gone = self.gone.borrow().contains(&e.id);
        row.set_opacity(if gone { 0.6 } else { 1.0 });
        if let Some(t) = &e.tick {
            let on = st.waiting.borrow().out.contains_key(&e.id);
            t.set_active(on);
        }
        s.set_visible_child_name(if gone { "gone" } else if e.tick.is_some() && self.many.is_active() { "tick" } else { "ask" });
    }

    /// The ends of the rows as things are now. The rows stay what and where they are.
    fn turn(&self) {
        self.ends.borrow().iter().for_each(|e| self.show(e));
    }

    fn say(&self) {
        let n = self.all.borrow().iter().filter(|p| p.group == Group::App && !self.gone.borrow().contains(&p.id)).count();
        self.head.say(&trn("a7.here_n", n, &[]), tr("a7.here_d"));
    }

    fn remove(self: &Rc<Self>, id: &str) {
        let Some(st) = self.st.upgrade().filter(|_| !self.gone.borrow().contains(id)) else { return };
        let all = self.all.borrow().clone();
        let Some(p) = all.iter().find(|p| p.id == id).cloned() else { return };
        let (u, id) = (Rc::downgrade(self), id.to_string());
        let several = removal::together(&p.remove).map(|packages| -> Rc<dyn Fn()> {
            let (u, id, name) = (u.clone(), p.id.clone(), p.name.clone());
            Rc::new(move || {
                let Some((u, st)) = u.upgrade().and_then(|u| Some((u.clone(), u.st.upgrade()?))) else { return };
                st.waiting.borrow_mut().out.insert(id.clone(), (name.clone(), packages.clone()));
                u.many.set_active(true);
                u.turn();
                st.show_waiting();
            })
        });
        removal::ask(&st, p, all, Rc::new(move |_| {
            let Some(u) = u.upgrade() else { return };
            u.gone.borrow_mut().insert(id.clone());
            u.turn();
            u.say();
        }), several);
    }

    /// What a press on the row shows.
    fn inside(self: &Rc<Self>, p: &Program) -> gtk::Box {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("ap-in");
        if !p.what.is_empty() {
            b.append(&label(&p.what, &[]));
        }
        let mut t = vec![];
        if let Some(s) = p.since {
            t.push(trf("a7.came", &[&widgets::date_in(&s.to_string())]));
        }
        if !p.with.is_empty() {
            t.push(trf("a7.with", &[&p.with.iter().map(|w| ltr(w)).collect::<Vec<_>>().join(if crate::i18n::is_arabic() { "، " } else { ", " })]));
        }
        if let Remove::No(w @ Why::Needed(_)) = &p.remove {
            t.push(removal::why(&self.ctx, w));
        }
        if !t.is_empty() {
            b.append(&label(&t.join("\n"), &["ap-note"]));
        }
        if let Some(k) = &p.package {
            b.append(&widgets::tech(k, &["k-tech", "ap-package"]));
        }
        if let (Some(st), Some(c), Group::Tool) = (self.st.upgrade(), &p.catalog, p.group) {
            if let Some(r) = first_row(&st, c, || {}) {
                b.append(&r);
            }
        }
        if p.group != Group::Tool || p.id.ends_with(".desktop") {
            let o = small_button(tr("a7.open"));
            o.set_halign(gtk::Align::Start);
            o.update_property(&[gtk::accessible::Property::Label(&format!("{}: {}", tr("a7.open"), p.name))]);
            let (w, id) = (self.st.clone(), p.id.clone());
            o.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    open_program(&st, &id);
                }
            });
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.append(&o);
            // (what it can open, where that is somebody's choice)
            let app = p.catalog.as_ref().and_then(|c| self.ctx.cat.app(c)).filter(|_| p.group == Group::App);
            if let (Some(a), Some(st)) = (app, self.st.upgrade()) {
                if let Some(d) = super::about::job_button(&st, &self.ctx, a, || {}) {
                    line.append(&d);
                }
            }
            b.append(&line);
        }
        b
    }

    fn list(self: &Rc<Self>, v: &[Program]) -> Shelf {
        let s = Shelf::new(27.0, 21.0);
        s.set_gaps(1.4, 0.0);
        v.iter().for_each(|p| s.put(&self.row(p)));
        s.set_steady();
        s
    }

    fn fill(self: &Rc<Self>) {
        let Some(st) = self.st.upgrade() else { return };
        let q = self.field.text().trim().to_string();
        let all = self.all.borrow().clone();
        self.ends.take();
        self.page.clear();
        let of = |v: &[Program], g: Group| v.iter().filter(|p| p.group == g).cloned().collect::<Vec<_>>();
        self.say();
        if !q.is_empty() {
            // (typed: all three lists as one)
            let v = fitting(&all, &q);
            if v.is_empty() {
                let (w, q2) = (self.st.clone(), q.clone());
                self.page.wide(&void(Void::Empty, &trf("a7.here_none", &[&q]), tr("a7.here_none_d"), Some((tr("a7.here_get"), Box::new(move || {
                    if let Some(st) = w.upgrade() {
                        find::open_with(&st, &q2);
                    }
                })))));
            } else {
                self.page.wide(&self.list(&v));
            }
            return;
        }
        let v = sorted(all, &self.order.now());
        if !self.ctx.helper && st.fake.is_none() {
            self.page.wide(&void(Void::NoRight, tr("a7.no_helper"), "", None));
        }
        self.page.wide(&self.list(&of(&v, Group::App)));
        let (tools, desk) = (of(&v, Group::Tool), of(&v, Group::Desktop));
        let g = group("", "");
        for (l, name, what) in [(&tools, "a7.tools_n", "a7.tools_d"), (&desk, "a7.desk_n", "a7.desk_d")] {
            if !l.is_empty() {
                let f = g.fold(&trn(name, l.len(), &[]), tr(what));
                f.add(&self.list(l));
            }
        }
        self.page.wide(&g.root);
        self.page.last(&links(tr("a7.also"), &[link_row(&st, Sign::None, tr("a7.to_updates"), "", To::Page("updates", None)), link_row(&st, Sign::None, tr("or.space"), "", To::Page("space", None))]));
    }
}

fn word(t: &str) -> gtk::Label {
    let l = label(t, &["ap-why"]);
    l.set_max_width_chars(22);
    l.set_xalign(1.0);
    l.set_justify(gtk::Justification::Right);
    l
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    st.take_at();
    st.fill_when_ready(&holder, |st, ctx, holder| {
        st.waiting_from_env(ctx);
        let head = status(st);
        let page = page(st, &head);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.add_css_class("ap-line");
        let field = gtk::SearchEntry::builder().placeholder_text(tr("a7.here_field")).hexpand(true).build();
        field.add_css_class("ap-field");
        field.update_property(&[gtk::accessible::Property::Label(tr("a7.here_field"))]);
        let order = seg(tr("a7.sort"), &[("name", tr("a7.sort_name")), ("size", tr("a7.sort_size")), ("new", tr("a7.sort_new"))], "name");
        line.append(&field);
        order.widget().set_valign(gtk::Align::Center);
        line.append(order.widget());
        // (as wide as the longer of its two words)
        let says = gtk::Stack::builder().hhomogeneous(true).vhomogeneous(true).build();
        for w in ["a7.several", "common.cancel"] {
            says.add_named(&gtk::Label::new(Some(tr(w))), Some(w));
        }
        let many = gtk::ToggleButton::builder().child(&says).build();
        let name = move |b: &gtk::ToggleButton| {
            let w = if b.is_active() { "common.cancel" } else { "a7.several" };
            says.set_visible_child_name(w);
            b.update_property(&[gtk::accessible::Property::Label(tr(w))]);
        };
        name(&many);
        many.connect_toggled(name);
        many.add_css_class("k-quiet");
        many.add_css_class("ap-many");
        many.add_css_class("k-mode");
        many.set_valign(gtk::Align::Center);
        st.waiting.borrow_mut().carried_out(ctx);
        many.set_active(!st.waiting.borrow().out.is_empty());
        line.append(&many);
        head.root.append(&line);
        holder.append(&page.widget());
        page.wide(&loading(6));
        st.search.replace(Some(field.clone()));
        let ui = Rc::new(Ui { st: Rc::downgrade(st), ctx: ctx.clone(), head, page, field, order, many, all: RefCell::default(), gone: RefCell::default(), ends: RefCell::default() });
        let u = Rc::downgrade(&ui);
        let again = move || {
            if let Some(u) = u.upgrade().filter(|u| !u.all.borrow().is_empty()) {
                u.fill();
                u.page.root.vadjustment().set_value(0.0);
            }
        };
        let f = again.clone();
        ui.field.connect_search_changed(move |_| f());
        ui.field.connect_stop_search(|e| e.set_text(""));
        ui.order.on_change(move |_| again());
        let u = Rc::downgrade(&ui);
        ui.many.connect_toggled(move |b| {
            let Some((u, st)) = u.upgrade().and_then(|u| Some((u.clone(), u.st.upgrade()?))) else { return };
            // (the way out of it: nothing is ticked any more)
            if !b.is_active() {
                st.waiting.borrow_mut().out.clear();
                st.show_waiting();
            }
            u.turn();
        });
        let u = Rc::downgrade(&ui);
        st.on_up(move || {
            let Some(u) = u.upgrade().filter(|u| u.many.is_active()) else { return false };
            u.many.set_active(false);
            true
        });
        let (w, c, s2) = (Rc::downgrade(&ui), ctx.clone(), Rc::downgrade(st));
        let m = Rc::downgrade(&ui);
        st.waits(move || {
            if let Some(st) = s2.upgrade() {
                st.show_waiting();
            }
            if let Some(u) = m.upgrade() {
                u.many.set_active(false);
                u.turn();
            }
        });
        st.show_waiting();
        st.spawn(async move {
            let all = programs(&c).await;
            let Some(u) = w.upgrade() else { return };
            if all.is_empty() {
                u.page.clear();
                u.head.say(tr("or.here"), "");
                for t in [u.field.upcast_ref::<gtk::Widget>(), u.order.widget().upcast_ref(), u.many.upcast_ref()] {
                    t.set_sensitive(false);
                }
                let w = u.st.clone();
                return u.page.wide(&failed(tr("a7.here_fail"), "", "", Some(Box::new(move || {
                    if let Some(st) = w.upgrade() {
                        st.rebuild();
                    }
                }))));
            }
            u.all.replace(all);
            if let Ok(q) = std::env::var("ANDALUS_CENTER_TYPED") {
                u.field.set_text(&q);
            }
            u.fill();
            // (pictures: ANDALUS_CENTER_DETAILS=<app> is opened)
            if let Ok(id) = std::env::var("ANDALUS_CENTER_DETAILS") {
                open_row(&u, &id);
            }
        });
        st.keep(ui);
    });
    holder.upcast()
}

fn open_row(u: &Rc<Ui>, id: &str) {
    fn all(w: &gtk::Widget, name: &str) {
        let mut c = w.first_child();
        while let Some(x) = c {
            if let Some(r) = x.downcast_ref::<Row>().filter(|r| r.widget_name() == name) {
                r.open(true);
            }
            all(&x, name);
            c = x.next_sibling();
        }
    }
    all(u.page.root.upcast_ref(), &at_name(id));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, size: Option<u64>, since: Option<i64>, f: From) -> Program {
        Program { id: format!("{name}.desktop"), name: name.into(), what: "Look at pictures".into(), icon: None, from: f, group: Group::App, package: None, size, since, remove: Remove::No(Why::System), with: vec![], catalog: None }
    }

    #[test]
    fn order_and_search() {
        let v = vec![p("A", Some(1), Some(9), From::Repo), p("B", None, None, From::Flathub), p("C", Some(7), Some(3), From::Steam)];
        let names = |v: Vec<Program>| v.into_iter().map(|p| p.name).collect::<String>();
        assert_eq!(names(sorted(v.clone(), "name")), "ABC");
        assert_eq!(names(sorted(v.clone(), "size")), "CAB");
        assert_eq!(names(sorted(v.clone(), "new")), "ACB");
        assert_eq!(names(fitting(&v, "flathub")), "B");
        assert_eq!(names(fitting(&v, "pictures")), "ABC");
        assert!(fitting(&v, "zzz").is_empty());
    }
}
