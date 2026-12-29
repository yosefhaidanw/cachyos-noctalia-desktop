//! "Default apps": the everyday jobs with who does each, and beside them who else could. An app that
//! is here takes a job at once, with Undo; one that is not here yet is chosen and waits for the
//! review.
use super::Ends;
use crate::engine::{self, Ctx};
use crate::i18n::{app_name, lang, tr, trf};
use crate::kit::*;
use crate::studio::Studio;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::now;
use andalus_core::opens::World;
use andalus_core::tour::{self, Does, Job, Now};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The name the runs of this page have in the history.
const BY: &str = "defaults";

struct Ui {
    st: Weak<Studio>,
    ctx: Rc<Ctx>,
    ends: Rc<Ends>,
    head: Rc<Status>,
    jobs: Vec<Job>,
    /// who does each job, and who could
    now: RefCell<Vec<Does>>,
    here: Vec<Vec<Now>>,
    says: RefCell<Vec<(gtk::ListBoxRow, gtk::Label)>>,
    detail: gtk::Box,
    open: Cell<usize>,
    radios: RefCell<Option<Choice>>,
    /// of the open job, where nobody chose: what to do about it
    offer: RefCell<Option<(Row, gtk::Button)>>,
    /// what is not here yet, of the open job
    ticks: RefCell<Vec<(String, TickRow)>>,
}

fn key(n: &Now) -> &str {
    if n.id.is_empty() { &n.desktop } else { &n.id }
}

impl Ui {
    fn name(&self, n: &Now) -> String {
        self.ctx.cat.app(&n.id).map_or_else(|| ltr(&n.name), app_name)
    }

    fn says(&self, i: usize) -> String {
        self.now.borrow()[i].now.as_ref().map_or_else(|| tr("a7.nobody").to_string(), |n| self.name(n))
    }

    fn settled(&self, i: usize) -> bool {
        self.now.borrow()[i].settled()
    }

    /// The heading and the list, as things are.
    fn say(&self) {
        let of = |role: &str| self.jobs.iter().position(|j| j.role == role).filter(|i| self.now.borrow()[*i].now.is_some()).map(|i| self.says(i));
        let title = match (of("browser"), of("file-manager")) {
            (Some(b), Some(f)) => trf("a7.def_t", &[&b, &f]),
            _ => tr("a7.def_t0").into(),
        };
        let left: Vec<&str> = (0..self.jobs.len()).filter(|i| !self.settled(*i)).map(|i| self.jobs[i].name.get(lang())).collect();
        let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
        self.head.say(&title, &if left.is_empty() { tr("a7.def_d").to_string() } else { trf("a7.def_unchosen", &[&left.join(sep)]) });
        for (i, (row, l)) in self.says.borrow().iter().enumerate() {
            let mut t = self.says(i);
            if !self.settled(i) {
                // (the mark keeps a line that begins with a Latin name right to left)
                t = format!("{}{t} · {}", if crate::i18n::is_arabic() { "\u{200f}" } else { "" }, tr("a7.unchosen"));
            }
            l.set_label(&t);
            row.update_property(&[gtk::accessible::Property::Label(&format!("{}: {t}", self.jobs[i].name.get(lang())))]);
        }
    }

    fn for_whom(&self, j: &Job, id: &str) -> String {
        j.app.iter().find(|c| c.id == id).map(|c| c.say.get(lang()).to_string()).or_else(|| self.ctx.cat.app(id).map(|a| a.description_in(lang()).to_string())).unwrap_or_default()
    }

    fn show(self: &Rc<Self>, i: usize) {
        if self.open.replace(i) == i {
            return;
        }
        widgets::clear(&self.detail);
        self.ticks.borrow_mut().clear();
        let (Some(j), Some(st)) = (self.jobs.get(i), self.st.upgrade()) else { return };
        let g = group(j.name.get(lang()), "");
        let mut here = self.here[i].clone();
        let now = self.now.borrow()[i].now.clone();
        // (a program we do not know does it: it stays among the choices)
        here.splice(0..0, now.clone().filter(|n| !here.iter().any(|h| key(h) == key(n))));
        if here.is_empty() {
            g.add(&Row::new(Sign::None, tr("a7.nobody_t"), tr("a7.nobody_d")));
            self.radios.replace(None);
        } else {
            let rows: Vec<(String, String, String)> = here.iter().map(|h| (key(h).to_string(), self.name(h), self.for_whom(j, &h.id))).collect();
            let rows: Vec<(&str, &str, &str)> = rows.iter().map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str())).collect();
            let c = radio_rows(j.name.get(lang()), &rows, now.as_ref().map_or("", key));
            let u = Rc::downgrade(self);
            c.on_change(move |id| {
                if let (Some(u), Some(n)) = (u.upgrade(), here.iter().find(|h| key(h) == id)) {
                    u.give(i, n.clone());
                }
            });
            g.when(When::Now);
            g.add(c.widget());
            self.radios.replace(Some(c));
        }
        self.detail.append(&g.root);
        self.offer.replace(None);
        if !self.settled(i) {
            let row = Row::new(Sign::None, " ", " ");
            row.add_css_class("ap-offer");
            let b = small_button("");
            let u = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(u) = u.upgrade() {
                    if let Some(to) = u.better(i) {
                        u.give(i, to);
                    }
                }
            });
            row.end_named(&b, None);
            self.detail.append(&row);
            self.offer.replace(Some((row, b)));
            self.offered(i);
        }

        let new: Vec<_> = j.app.iter().filter(|c| !self.here[i].iter().any(|h| h.id == c.id)).filter_map(|c| Some((self.ctx.cat.app(&c.id)?, c.say.get(lang())))).collect();
        if new.is_empty() {
            return;
        }
        let g = group(tr("a7.not_here"), "");
        g.when(When::Review);
        for (a, say) in new {
            let on = st.waiting.borrow().defaults.get(&j.role) == Some(&a.id);
            let r = tick_row(Sign::Pic(super::pic(&self.ctx, a)), &app_name(a), say, if on { Stand::Chosen } else { Stand::Off });
            r.words(tr("a7.get_use"), tr("a7.chosen"), "");
            let (u, role, id) = (Rc::downgrade(self), j.role.clone(), a.id.clone());
            r.on_choose(move |yes| {
                let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
                {
                    let mut w = st.waiting.borrow_mut();
                    // (one app does a job: the one chosen before goes again)
                    if let Some(old) = w.defaults.remove(&role) {
                        if !w.defaults.values().any(|v| *v == old) {
                            w.apps.remove(&old);
                        }
                    }
                    if yes {
                        w.apps.insert(id.clone());
                        w.defaults.insert(role.clone(), id.clone());
                    }
                }
                u.ends.sync();
            });
            g.add(&r.row);
            self.ticks.borrow_mut().push((a.id.clone(), r));
        }
        self.detail.append(&g.root);
    }

    /// Who should do job `i` where nobody chose: the one that does it now, or, when that is made for
    /// something else, the first that is made for it.
    fn better(&self, i: usize) -> Option<Now> {
        let d = self.now.borrow()[i].clone();
        if d.fits {
            return d.now;
        }
        let here = &self.here[i];
        self.jobs[i].app.iter().find_map(|c| here.iter().find(|h| h.id == c.id)).or_else(|| here.iter().find(|h| Some(*h) != d.now.as_ref())).cloned()
    }

    /// What the row about it says. (Once chosen it stays, or all below would move up.)
    fn offered(&self, i: usize) {
        let offer = self.offer.borrow();
        let Some((row, b)) = offer.as_ref() else { return };
        let d = self.now.borrow()[i].clone();
        let who = self.says(i);
        let open = !d.settled();
        let (name, what) = match &d.other {
            _ if !open => (tr("a7.def_settled").to_string(), trf("a7.def_settled_d", &[&who])),
            _ if !d.fits => (trf("a7.def_stray", &[&who]), tr("a7.def_stray_d").to_string()),
            Some(o) => (trf("a7.def_split", &[&who]), trf("a7.def_split_d", &[&self.name(o)])),
            None => {
                let sep = if crate::i18n::is_arabic() { "، " } else { ", " };
                let kinds: Vec<String> = d.elsewhere.iter().map(|(k, n)| trf("a7.def_in", &[k, &self.name(n)])).collect();
                (trf("a7.def_kinds", &[&who]), trf("a7.def_kinds_d", &[&kinds.join(sep)]))
            }
        };
        row.set_name(&name);
        row.set_what(&what);
        let to = self.better(i).filter(|_| open);
        b.set_sensitive(to.is_some());
        b.set_opacity(if to.is_some() { 1.0 } else { 0.0 });
        if let Some(to) = to {
            b.set_label(&trf(if d.fits { "a7.def_always" } else { "a7.def_use" }, &[&self.name(&to)]));
        }
    }

    /// The ticks, after something was chosen or taken back elsewhere.
    fn sync(&self) {
        let (Some(st), Some(j)) = (self.st.upgrade(), self.jobs.get(self.open.get())) else { return };
        let on = st.waiting.borrow().defaults.get(&j.role).cloned();
        self.ticks.borrow().iter().for_each(|(id, r)| r.set(if on.as_ref() == Some(id) { Stand::Chosen } else { Stand::Off }));
    }

    /// Give job `i` to an app that is here, now.
    fn give(self: &Rc<Self>, i: usize, to: Now) {
        let Some(st) = self.st.upgrade() else { return };
        let was = self.now.borrow()[i].clone();
        if was.settled() && was.now.as_ref().map(key) == Some(key(&to)) {
            return;
        }
        let Some(role) = self.ctx.cat.role(&self.jobs[i].role).cloned() else { return };
        self.set(i, Does { now: Some(to.clone()), fits: true, other: None, elsewhere: vec![], ..was.clone() });
        let (cat, sys, n) = (self.ctx.cat.clone(), self.ctx.sys.clone(), to.clone());
        let u = Rc::downgrade(self);
        st.clone().spawn(async move {
            let done = engine::bg(move || {
                let action = tour::give(&cat, &sys, &role, &n).ok_or_else(|| n.name.clone())?;
                let run = now::change(BY, &[andalus_core::apply::UserStep { tweak: String::new(), action, notify: vec![] }], |_| Ok(()))?;
                // (the desktop has the last word on who opens a thing)
                let d = tour::does(&cat, &sys, &World::now(), &role);
                if d.now.as_ref().map(key) == Some(key(&n)) {
                    return Ok((run, d));
                }
                let _ = now::undo(&run);
                Err(n.name)
            })
            .await;
            st.known.now.replace(None);
            match done {
                Ok((run, d)) => {
                    let Some(ui) = u.upgrade() else { return };
                    ui.set(i, d);
                    let text = trf("a7.def_done", &[&ui.jobs[i].name.get(lang()), &ui.name(&to)]);
                    st.toast_with(&text, tr("su.undo"), move |st| {
                        let (u, was, run, st2) = (u.clone(), was.clone(), run.clone(), st.clone());
                        st.spawn(async move {
                            match engine::bg(move || now::undo(&run)).await {
                                Ok(_) => {
                                    if let Some(u) = u.upgrade() {
                                        u.set(i, was);
                                    }
                                }
                                Err(e) => st2.toast(&trf("su.error", &[&ltr(&e)])),
                            }
                        });
                    });
                }
                Err(e) => {
                    if let Some(u) = u.upgrade() {
                        u.set(i, was);
                    }
                    st.toast(&trf("su.error", &[&ltr(&e)]));
                }
            }
        });
    }

    fn set(self: &Rc<Self>, i: usize, d: Does) {
        let now = d.now.clone();
        self.now.borrow_mut()[i] = d;
        self.say();
        if self.open.get() != i {
            return;
        }
        if !self.settled(i) && self.offer.borrow().is_none() {
            // (undone after the job was left and opened again)
            self.open.set(usize::MAX);
            return self.show(i);
        }
        if let Some(c) = self.radios.borrow().as_ref() {
            c.set(now.as_ref().map_or("", key));
        }
        self.offered(i);
    }
}

pub fn build(st: &Rc<Studio>, at: &str) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = at.to_string();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let head = status(st);
        head.say(tr("a7.def_t0"), tr("a7.def_d"));
        let page = page(st, &head);
        holder.append(&page.widget());
        let q = st.questions();
        let jobs: Vec<Job> = q.jobs.iter().chain(&q.more).cloned().collect();
        let (cat, sys) = (ctx.cat.clone(), ctx.sys.clone());
        let fake = std::env::var_os("ANDALUS_CENTER_FAKE_INSTALLED").is_some();
        let roles: Vec<String> = jobs.iter().map(|j| j.role.clone()).collect();
        let (c, at, w, h) = (ctx.clone(), at.clone(), Rc::downgrade(st), head.clone());
        page.wide(&when_read(
            st,
            8,
            move || {
                let roles: Vec<_> = roles.iter().filter_map(|r| cat.role(r)).collect();
                let world = World::now();
                let one = |r| if fake { Does::pretended(&cat, &sys, r) } else { tour::does(&cat, &sys, &world, r) };
                (!super::fake_fail()).then(|| (roles.iter().map(|r| one(r)).collect::<Vec<_>>(), roles.iter().map(|r| tour::all(&cat, &sys, r)).collect::<Vec<_>>()))
            },
            move |st, b, (now, here)| fill(st, &c, b, head, jobs, now, here, &at),
            move || {
                h.say(tr("a7.def_t0"), "");
                failed(tr("a7.def_fail"), "", "", Some(Box::new(move || {
                    if let Some(st) = w.upgrade() {
                        st.rebuild();
                    }
                })))
            },
        ));
        page.last(&links(tr("a7.also"), &[link_row(st, Sign::None, tr("a7.def_kde"), "", To::Kde("kcm_filetypes"))]));
        st.keep(Rc::new(page));
    });
    holder.upcast()
}

#[allow(clippy::too_many_arguments)]
fn fill(st: &Rc<Studio>, ctx: &Rc<Ctx>, b: &gtk::Box, head: Rc<Status>, jobs: Vec<Job>, now: Vec<Does>, here: Vec<Vec<Now>>, at: &str) {
    let list = gtk::ListBox::new();
    list.add_css_class("jobs");
    list.add_css_class("ap-jobs");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    widgets::tab_leaves(&list);
    list.update_property(&[gtk::accessible::Property::Label(tr("a7.def_t0"))]);
    let mut says = vec![];
    for j in &jobs {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        h.add_css_class("job");
        h.append(&widgets::sym(&j.icon));
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        v.append(&label(j.name.get(lang()), &["job-name"]));
        let who = label("", &["ap-job-now"]);
        v.append(&who);
        h.append(&v);
        h.append(&crate::glyph::Glyph::new("chev", 16));
        let row = gtk::ListBoxRow::builder().child(&h).build();
        list.append(&row);
        says.push((row, who));
    }
    let detail = gtk::Box::new(gtk::Orientation::Vertical, 0);
    detail.add_css_class("ap-detail");
    detail.set_hexpand(true);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.append(&list);
    line.append(&detail);
    b.append(&line);
    // (what nobody chose is opened first, unless one came for a certain job)
    let first = jobs.iter().position(|j| j.role == at).or_else(|| now.iter().position(|d| !d.settled())).unwrap_or(0);
    let ui = Rc::new(Ui { st: Rc::downgrade(st), ctx: ctx.clone(), ends: Ends::new(st, ctx), head, jobs, now: RefCell::new(now), here, says: RefCell::new(says), detail, open: Cell::new(usize::MAX), radios: RefCell::default(), offer: RefCell::default(), ticks: RefCell::default() });
    ui.say();
    let u = Rc::downgrade(&ui);
    list.connect_row_selected(move |_, r| {
        if let (Some(u), Some(r)) = (u.upgrade(), r) {
            u.show(r.index() as usize);
        }
    });
    let u = Rc::downgrade(&ui);
    ui.ends.follow(move || {
        if let Some(u) = u.upgrade() {
            u.sync();
        }
    });
    let e = Rc::downgrade(&ui.ends);
    st.waits(move || {
        if let Some(e) = e.upgrade() {
            e.sync();
        }
    });
    let r = ui.says.borrow()[first].0.clone();
    list.select_row(Some(&r));
    st.show_waiting();
    st.keep(ui);
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_job_has_its_sign() {
        let q = andalus_core::tour::Questions::load().unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/icons/scalable/actions");
        for j in q.jobs.iter().chain(&q.more) {
            assert!(dir.join(format!("{}.svg", j.icon)).is_file(), "{}", j.icon);
        }
    }
}
