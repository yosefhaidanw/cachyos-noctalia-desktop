//! "What should open your things?": the everyday jobs with the app that does each, and beside them
//! the choices for the job that is open. Opening a job chooses nothing. The same page is the part
//! "Default apps" of the control center; where an answer is kept is tour.rs' business (`job`,
//! `pick_job`, `job_away`).
use super::{brand, column, halves};
use crate::engine::{self, Ctx};
use crate::i18n::{lang, tr, trf};
use crate::pages::home::{heading, room, short};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::catalog::App;
use andalus_core::roles::{self, Other};
use andalus_core::tour::{self, Job, Now, Questions};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct Row {
    says: gtk::Label,
    row: gtk::ListBoxRow,
}

struct Ui {
    ctx: Rc<Ctx>,
    q: Rc<Questions>,
    now: Rc<Vec<Option<Now>>>,
    rows: RefCell<Vec<Row>>,
    room: gtk::Box,
    open: Cell<usize>,
}

/// What does each job now. In a test with pretended packages this PC's own settings say nothing.
fn read(ctx: &Ctx, q: &Questions) -> impl Fn() -> Vec<Option<Now>> + Send + 'static {
    let (cat, sys) = (ctx.cat.clone(), ctx.sys.clone());
    let roles: Vec<String> = q.jobs.iter().map(|j| j.role.clone()).collect();
    let fake = std::env::var_os("ANDALUS_CENTER_FAKE_INSTALLED").is_some();
    move || {
        let one = |r: &String| cat.role(r).and_then(|r| if fake { tour::first(&cat, &sys, r) } else { tour::now(&cat, &sys, r) });
        std::thread::scope(|s| {
            let hs: Vec<_> = roles.iter().map(|r| s.spawn(move || one(r))).collect();
            hs.into_iter().map(|h| h.join().unwrap_or(None)).collect()
        })
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    page(st, crate::pages::title(tr("tj.ask"), tr("tj.ask_d")), None)
}

/// The control center's part, with `under` below the jobs.
pub fn part(st: &Rc<Studio>, title: gtk::Box, under: &gtk::Box) -> gtk::Widget {
    st.set_sill(true);
    page(st, title, Some(under.clone()))
}

fn page(st: &Rc<Studio>, title: gtk::Box, under: Option<gtk::Box>) -> gtk::Widget {
    let holder = column();
    holder.set_vexpand(true);
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let q = st.questions();
        // (going back and forth in the setup does not ask again; the control center may be open for days)
        let known = st.known.now.borrow().clone().filter(|_| under.is_none());
        if let Some(now) = known {
            show(st, ctx, holder, &title, now, None);
            return;
        }
        let spin = widgets::spinner_box(tr("common.looking"));
        holder.append(&spin);
        let (st2, ctx2, holder2, title) = (st.clone(), ctx.clone(), holder.clone(), title.clone());
        let read = read(ctx, &q);
        st.spawn(async move {
            let now = Rc::new(engine::bg(read).await);
            st2.known.now.replace(Some(now.clone()));
            holder2.remove(&spin);
            // (another page may be open by now, with a bar of its own)
            if holder2.root().is_some() {
                show(&st2, &ctx2, &holder2, &title, now, under.as_ref());
            }
        });
    });
    holder.upcast()
}

fn show(st: &Rc<Studio>, ctx: &Rc<Ctx>, holder: &gtk::Box, title: &gtk::Box, now: Rc<Vec<Option<Now>>>, under: Option<&gtk::Box>) {
    let q = st.questions();
    let (left, r) = (column(), room());
    let list = gtk::ListBox::new();
    list.add_css_class("jobs");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    list.update_property(&[gtk::accessible::Property::Label(tr("tj.ask"))]);
    left.append(&list);
    if let Some(b) = under {
        b.add_css_class("under-jobs");
        left.append(b);
    }
    let ui = Rc::new(Ui { ctx: ctx.clone(), q: q.clone(), now, rows: RefCell::default(), room: r.clone(), open: Cell::new(usize::MAX) });
    for j in &q.jobs {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        h.add_css_class("job");
        h.append(&widgets::sym(&j.icon));
        let name = label(j.name.get(lang()), &["job-name"]);
        name.set_hexpand(true);
        h.append(&name);
        let says = short("", "job-now");
        says.set_xalign(1.0);
        h.append(&says);
        h.append(&crate::glyph::Glyph::new("chev", 16));
        let row = gtk::ListBoxRow::builder().child(&h).build();
        list.append(&row);
        ui.rows.borrow_mut().push(Row { says, row });
    }
    for i in 0..q.jobs.len() {
        say(&ui, st, i);
    }
    let (u, w) = (Rc::downgrade(&ui), Rc::downgrade(st));
    list.connect_row_selected(move |_, row| {
        if let (Some(ui), Some(st), Some(row)) = (u.upgrade(), w.upgrade(), row) {
            open(&ui, &st, row.index() as usize);
        }
    });
    // (ANDALUS_CENTER_OPEN=<role>: that job is open, in screenshots)
    let at = st.take_at().and_then(|a| q.jobs.iter().position(|j| j.role == a)).unwrap_or(0);
    if under.is_some() {
        let (u, w) = (Rc::downgrade(&ui), Rc::downgrade(st));
        st.waits(move || {
            let (Some(ui), Some(st)) = (u.upgrade(), w.upgrade()) else { return };
            (0..ui.q.jobs.len()).for_each(|i| say(&ui, &st, i));
            let i = ui.open.replace(usize::MAX);
            open(&ui, &st, i);
            st.show_waiting();
        });
        st.show_waiting();
    }
    let first = ui.rows.borrow().get(at).map(|r| r.row.clone());
    list.select_row(first.as_ref());
    st.keep(ui);
    holder.append(&halves(title, &left, &r));
    if let Some(p) = holder.last_child() {
        p.set_vexpand(true);
    }
}

fn app_name(ctx: &Ctx, id: &str, name: &str) -> String {
    ctx.cat.app(id).map_or_else(|| brand(name), |a| brand(&crate::i18n::app_name(a)))
}

/// A row: its job and who does it, the chosen one plainly marked.
fn say(ui: &Ui, st: &Studio, i: usize) {
    let (j, rows) = (&ui.q.jobs[i], ui.rows.borrow());
    let Some(r) = rows.get(i) else { return };
    let new = st.job(&j.role).map(|a| app_name(&ui.ctx, &a, &a));
    let now = || ui.now.get(i).and_then(Option::as_ref).map_or_else(|| tr("tj.nothing").to_string(), |n| app_name(&ui.ctx, &n.id, &n.name));
    let (key, text) = if let Some(n) = &new { ("tj.row_new", n.clone()) } else { ("tj.row", now()) };
    r.says.set_label(&text);
    r.says.set_tooltip_text(Some(&text));
    if new.is_some() { r.row.add_css_class("changed") } else { r.row.remove_css_class("changed") }
    r.row.update_property(&[gtk::accessible::Property::Label(&trf(key, &[&j.name.get(lang()), &text]))]);
}

/// One answer: the app, for whom it is, and whether it is here.
fn choice(group: Option<&gtk::ToggleButton>, pic: &gtk::Widget, name: &str, say: &str, word: &str) -> gtk::ToggleButton {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    pic.set_valign(gtk::Align::Center);
    h.append(pic);
    let v = column();
    v.set_valign(gtk::Align::Center);
    v.set_hexpand(true);
    v.append(&label(name, &["need-title"]));
    v.append(&label(say, &["need-sub"]));
    h.append(&v);
    if !word.is_empty() {
        let l = label(word, &["pick-word"]);
        l.set_wrap(false);
        l.set_valign(gtk::Align::Center);
        h.append(&l);
    }
    // (the ring alone would be a colour only)
    let sign = crate::glyph::Glyph::new("check", 18);
    sign.add_css_class("pick-sign");
    h.append(&sign);
    let b = gtk::ToggleButton::builder().child(&h).build();
    b.add_css_class("answer");
    b.set_group(group);
    let more = if word.is_empty() { say.to_string() } else { format!("{say} {word}") };
    b.update_property(&[gtk::accessible::Property::Label(name), gtk::accessible::Property::Description(&more)]);
    b
}

/// The app that would go with the one before: only where taking it away breaks nothing.
fn other(ctx: &Ctx, j: &Job, app: &str, now: &Now) -> Option<Other> {
    let sets = roles::role_sets(&ctx.cat, &ctx.sys, &[app.to_string()].into(), &Default::default());
    sets.into_iter().find(|s| s.role == j.role)?.others.into_iter().find(|o| o.id == now.id)
}

fn open(ui: &Rc<Ui>, st: &Rc<Studio>, i: usize) {
    if ui.open.replace(i) == i {
        return;
    }
    widgets::clear(&ui.room);
    let Some(j) = ui.q.jobs.get(i) else { return };
    let (ctx, now) = (&ui.ctx, ui.now.get(i).cloned().flatten());
    ui.room.append(&heading(j.name.get(lang())));
    let answers = column();
    answers.add_css_class("answers");
    answers.add_css_class("tour-answers");
    answers.set_accessible_role(gtk::AccessibleRole::Group);
    answers.update_property(&[gtk::accessible::Property::Label(j.name.get(lang()))]);
    let picked = st.job(&j.role);
    let pic = |a: Option<&App>| -> gtk::Widget {
        match a {
            Some(a) => widgets::app_pic(a, &j.icon),
            None => {
                let i = widgets::sym(&j.icon);
                i.add_css_class("app-pic");
                i.upcast()
            }
        }
    };
    let keep = match &now {
        Some(n) => {
            let own = ctx.cat.app(&n.id);
            let p = match own {
                Some(_) => pic(own),
                None if !n.icon.is_empty() => {
                    let i = if n.icon.starts_with('/') { gtk::Image::from_file(&n.icon) } else { gtk::Image::from_icon_name(&n.icon) };
                    i.add_css_class("app-pic");
                    i.upcast()
                }
                None => pic(None),
            };
            choice(None, &p, &trf("tj.keep", &[&app_name(ctx, &n.id, &n.name)]), tr("tj.keep_d"), "")
        }
        None => choice(None, &pic(None), tr("tj.leave"), tr("tj.leave_d"), ""),
    };
    answers.append(&keep);
    keep.set_active(true);
    let away = gtk::CheckButton::new();
    let away_l = label("", &["away-name"]);
    let away_box = column();
    away_box.append(&away_l);
    away_box.append(&label(tr("tj.away_d"), &["know-d"]));
    away.set_child(Some(&away_box));
    away.add_css_class("away");
    let role = j.role.clone();
    let now_id = now.as_ref().map(|n| n.id.clone()).unwrap_or_default();
    let name = now.as_ref().map(|n| app_name(ctx, &n.id, &n.name)).unwrap_or_default();
    // what the tick would do for the chosen app; it keeps its place while there is nothing to tick
    let set_away = {
        let (away, l, ctx, j, now) = (away.clone(), away_l.clone(), ctx.clone(), j.clone(), now.clone());
        Rc::new(move |st: &Studio, app: Option<&str>| {
            let o = app.zip(now.as_ref()).and_then(|(a, n)| other(&ctx, &j, a, n));
            let can = o.as_ref().is_some_and(Other::removable);
            let needed = o.as_ref().is_some_and(|o| !o.needed_by.is_empty());
            l.set_label(&trf(if needed { "tj.needed" } else { "tj.away" }, &[&name]));
            away.set_sensitive(can);
            away.set_active(can && now.as_ref().is_some_and(|n| st.job_away(&j.role, &n.id)));
        })
    };
    let mut all: Vec<(String, String)> = j.app.iter().filter(|c| now.as_ref().is_none_or(|n| n.id != c.id)).map(|c| (c.id.clone(), c.say.get(lang()).to_string())).collect();
    // (another one was chosen for it elsewhere, on the Apps page)
    if let Some(a) = picked.as_ref().filter(|p| !all.iter().any(|(id, _)| id == *p)).and_then(|p| ctx.cat.app(p)) {
        all.push((a.id.clone(), a.description_in(lang()).to_string()));
    }
    for (id, for_whom) in all {
        let Some(a) = ctx.cat.app(&id) else { continue };
        let word = if ctx.installed.contains_key(&id) { tr("tj.here") } else { tr("tj.new") };
        let b = choice(Some(&keep), &pic(Some(a)), &app_name(ctx, &id, &id), &for_whom, word);
        b.set_active(picked.as_ref() == Some(&id));
        let (u, w, role, now_id, set_away) = (Rc::downgrade(ui), Rc::downgrade(st), role.clone(), now_id.clone(), set_away.clone());
        b.connect_toggled(move |b| {
            let (Some(ui), Some(st), true) = (u.upgrade(), w.upgrade(), b.is_active()) else { return };
            st.pick_job(&role, Some(&id), &now_id);
            set_away(&st, Some(&id));
            say(&ui, &st, i);
        });
        answers.append(&b);
    }
    let (u, w, r2, set2) = (Rc::downgrade(ui), Rc::downgrade(st), role.clone(), set_away.clone());
    keep.connect_toggled(move |b| {
        let (Some(ui), Some(st), true) = (u.upgrade(), w.upgrade(), b.is_active()) else { return };
        st.pick_job(&r2, None, &now_id);
        set2(&st, None);
        say(&ui, &st, i);
    });
    ui.room.append(&answers);
    if let Some(n) = now {
        set_away(st, picked.as_deref());
        let w = Rc::downgrade(st);
        away.connect_toggled(move |b| {
            let Some(st) = w.upgrade() else { return };
            if !b.is_sensitive() || st.job_away(&role, &n.id) == b.is_active() {
                return;
            }
            st.set_job_away(&role, &n.id, b.is_active());
        });
        ui.room.append(&away);
    }
}
