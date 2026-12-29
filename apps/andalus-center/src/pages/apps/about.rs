//! An app's own window: what it is, where it comes from, what is good to know. It ends in one
//! button, Get or Open. An app that is here also has its way out in it, and one without a window
//! says what to do first.
use super::{pic, source, source_of, title, what, Ends};
use crate::i18n::{lang, tr, trf};
use crate::kit::*;
use crate::studio::Studio;
use crate::theme;
use crate::widgets::{self, label, ltr};
use adw::prelude::*;
use andalus_core::catalog::{App, Launcher};
use andalus_core::firststep::{self, Go};
use andalus_core::roles;
use std::rc::Rc;

/// The browser with settings of its own.
pub const BRAVE: &str = "brave";
pub const BRAVE_SETTINGS: [&str; 2] = ["brave-debloat", "brave-user"];

/// A launcher's icon, else its first letter: the section's sign would make them all alike.
pub fn launcher_pic(face: &App) -> gtk::Widget {
    widgets::app_pic(face, "")
}

/// Put where the step is done into its row: the way there, or what to type (it is shown and copied;
/// whether to run it is the person's). `leave`: before another page opens.
pub fn step_into(st: &Rc<Studio>, row: &Row, f: &firststep::First, leave: impl Fn() + 'static) {
    match f.go() {
        Some(Go::Page(p, at)) => {
            let go = small_button(tr("a7.first_go"));
            let w = Rc::downgrade(st);
            go.connect_clicked(move |_| {
                leave();
                if let Some(st) = w.upgrade() {
                    st.go_at(&p, at.clone());
                }
            });
            row.end(&go);
        }
        Some(Go::Command(c)) => {
            command_under(row, &c);
        }
        None => {}
    }
}

/// A command below a row, with a button that copies it.
fn command_under(row: &Row, c: &str) {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("ap-command");
    let t = widgets::tech(c, &["mono"]);
    t.set_selectable(true);
    t.set_hexpand(true);
    t.set_valign(gtk::Align::Center);
    line.append(&t);
    line.append(&copy_button(tr("a7.command"), c));
    row.under(&line);
}

/// The step an app without a window begins with, as a row.
pub fn first_row(st: &Rc<Studio>, id: &str, leave: impl Fn() + 'static) -> Option<gtk::Widget> {
    let f = firststep::of(id)?;
    let row = Row::new(Sign::Glyph("arrow"), tr("a7.first"), f.say.get(lang()));
    step_into(st, &row, &f, leave);
    Some(row.upcast())
}

/// The way to what opens its kind of files, where that is somebody's choice.
pub fn job_button(st: &Rc<Studio>, ctx: &crate::engine::Ctx, a: &App, leave: impl Fn() + 'static) -> Option<gtk::Button> {
    let role = a.role.clone().filter(|r| ctx.cat.role(r).is_some_and(|r| r.default_app))?;
    let q = st.questions();
    let job = q.jobs.iter().chain(&q.more).find(|j| j.role == role)?;
    let d = quiet_button(&trf("a7.its_job", &[&job.name.get(lang())]));
    let w = Rc::downgrade(st);
    d.connect_clicked(move |_| {
        leave();
        if let Some(st) = w.upgrade() {
            st.go_at("thing", Some(role.clone()));
        }
    });
    Some(d)
}

/// Why an app has nothing to open.
pub fn no_window(a: &App) -> &'static str {
    tr(match a.category.as_str() {
        "terminal" => "a7.nowin_term",
        "fonts" | "theming" => "a7.nowin_look",
        _ => "a7.nowin",
    })
}

/// Open it. `by`: the launcher that was pressed, which `a` brings.
pub fn open(st: &Rc<Studio>, ends: &Rc<Ends>, a: &App, by: Option<&Launcher>) {
    let (w, e, a, by) = (Rc::downgrade(st), Rc::downgrade(ends), a.clone(), by.cloned());
    ends.when_known(move || {
        if let (Some(st), Some(ends)) = (w.upgrade(), e.upgrade()) {
            show(&st, &ends, &a, by.as_ref());
        }
    });
}

fn show(st: &Rc<Studio>, ends: &Rc<Ends>, a: &App, by: Option<&Launcher>) {
    let ctx = ends.ctx.clone();
    let d = adw::Dialog::new();
    d.set_content_width(theme::rem(34.0));
    let face = by.map(Launcher::face);
    let name = title(face.as_ref().unwrap_or(a));
    d.set_title(&name);
    let here = ctx.installed.get(&a.id).copied();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("ap-about");

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    top.append(&face.as_ref().map_or_else(|| pic(&ctx, a), launcher_pic));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
    v.add_css_class("about-names");
    v.set_valign(gtk::Align::Center);
    v.set_hexpand(true);
    let t = label(&name, &["about-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    v.append(&t);
    let section = by.map_or_else(|| widgets::cat_name(&a.category, ctx.cat.categories.iter().find(|c| c.id == a.category).map_or("", |c| c.name_in(lang()))), |_| trf("sh.through", &[&title(a)]));
    v.append(&label(&section, &["basket-sub"]));
    top.append(&v);
    let x = widgets::close_button(&d);
    x.set_valign(gtk::Align::Start);
    top.append(&x);
    b.append(&top);
    b.append(&label(by.map_or_else(|| a.description_in(lang()), |l| l.description_in(lang())), &["about-text"]));

    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if let Some(l) = by {
        body.append(&Row::new(Sign::None, tr("sh.how_t"), l.how_in(lang())));
        body.append(&Row::new(Sign::None, tr("a7.know"), &trf("sh.not_linux", &[&name, &title(a)])));
    }
    if let (Some(_), None) = (here, by) {
        let w = d.downgrade();
        let first = first_row(st, &a.id, move || {
            if let Some(d) = w.upgrade() {
                d.force_close();
            }
        });
        if let Some(r) = first {
            body.append(&r);
        } else if ends.window_of(&a.id).is_none() {
            body.append(&Row::new(Sign::None, tr("a7.no_window"), no_window(a)));
        }
    }
    // (what one needs to know is not looked for in a fold)
    if !a.notes.is_empty() && by.is_none() {
        body.append(&Row::new(Sign::None, tr("a7.know"), a.notes_in(lang())));
    }
    // (a thing made for other PCs: said before anything is read about it)
    if a.own.as_ref().is_some_and(|o| !andalus_core::hardware::fits(o.fits, &andalus_core::live::root())) {
        let r = Row::new(Sign::None, tr("a7.own_not"), "");
        r.what_is(tr("a7.own_not_d"), Level::Warn);
        body.prepend(&r);
    }
    if !a.caution.is_empty() {
        let r = Row::new(Sign::None, tr("a7.care"), "");
        // (the review puts the app's name before it: there it goes on in small letters)
        let mut c = a.caution_in(lang()).chars();
        r.what_is(&c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default(), Level::Warn);
        body.append(&r);
    }
    body.append(&Row::new(Sign::None, tr("a7.from"), source(here.unwrap_or(source_of(a)))));
    if let (Some(o), None) = (&a.own, by) {
        let r = if here.is_some() { Row::new(Sign::None, tr("a7.own_out"), tr("a7.own_out_d")) } else { Row::new(Sign::None, tr("a7.own_how"), tr("a7.own_how_d")) };
        command_under(&r, if here.is_some() { &o.remove } else { &o.command });
        body.append(&r);
    }
    if a.proprietary {
        body.append(&Row::new(Sign::None, tr("a7.closed"), tr("a7.closed_d")));
    }
    if let (Some(_), None) = (here, by) {
        let w = d.downgrade();
        let job = job_button(st, &ctx, a, move || {
            if let Some(d) = w.upgrade() {
                d.force_close();
            }
        });
        if let Some(j) = job {
            j.set_halign(gtk::Align::Start);
            body.append(&j);
        }
    }
    // what may go with it: being the default, and taking the place of a similar one
    let mut asks = false;
    if here.is_none() {
        asks = with_it(st, ends, a, &body);
    }
    if a.id == BRAVE && here.is_some() {
        for id in BRAVE_SETTINGS {
            if let Some(r) = setting_row(st, id) {
                body.append(r.row());
                let r2 = r.clone();
                ends.follow(move || r2.sync());
                st.keep(Rc::new(r));
            }
        }
    }
    let more = fold(tr("a7.more"), "");
    if !a.license.is_empty() {
        let l = fact_row(tr("a7.license"), "");
        l.set(&a.license);
        more.add(&l.row);
    }
    let packages: Vec<&str> = a.packages.pacman.iter().chain(&a.packages.aur).map(String::as_str).chain(Some(a.packages.flatpak.as_str()).filter(|f| !f.is_empty())).collect();
    if !packages.is_empty() {
        let r = Row::new(Sign::None, tr("a7.packages"), "");
        let t = widgets::tech(&packages.join("\n"), &["k-tech"]);
        r.under(&t);
        more.add(&r);
    }
    body.append(&more.row);
    b.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&body).build());

    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("ap-foot");
    let shut = {
        let d = d.downgrade();
        move || {
            if let Some(d) = d.upgrade() {
                d.close();
            }
        }
    };
    if here.is_some() && by.is_none() && a.own.is_none() {
        let out = quiet_button(tr("a7.remove"));
        out.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr("a7.remove")))]);
        let (w, id, shut) = (Rc::downgrade(st), a.id.clone(), shut.clone());
        out.connect_clicked(move |_| {
            shut();
            if let Some(st) = w.upgrade() {
                crate::removal::ask_app(&st, &id);
            }
        });
        line.append(&out);
    }
    let gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    gap.set_hexpand(true);
    line.append(&gap);
    let go = match here {
        Some(_) => ends.window_of(&a.id).map(|desk| {
            let go = main_button(tr("a7.open"));
            let (w, shut) = (Rc::downgrade(st), shut.clone());
            go.connect_clicked(move |_| {
                shut();
                if let Some(st) = w.upgrade() {
                    super::open_program(&st, &desk);
                }
            });
            go
        }),
        // (read first: the page of its maker, not a button that installs)
        None if a.own.is_some() => a.own.as_ref().map(|o| {
            let go = main_button(tr("a7.own_page"));
            let (w, page) = (Rc::downgrade(st), o.page.clone());
            go.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    widgets::launch_with(&st, "xdg-open", &[&page]);
                }
            });
            go
        }),
        None => {
            let on = ends.chosen(&a.id);
            let text = match (on, by) {
                (true, _) => tr("a7.not").to_string(),
                (_, Some(_)) => trf("a7.get_it", &[&title(a)]),
                _ => tr("a7.get").to_string(),
            };
            let go = if on { button(&text) } else { main_button(&text) };
            let (e, id, shut) = (Rc::downgrade(ends), a.id.clone(), shut.clone());
            go.connect_clicked(move |_| {
                shut();
                if let Some(e) = e.upgrade() {
                    e.toggle(&id);
                }
            });
            Some(go)
        }
    };
    match go {
        Some(go) => {
            line.append(&go);
            // (what is ticked below belongs to an app that is chosen)
            if !asks {
                d.set_default_widget(Some(&go));
            }
            d.set_focus(Some(&go));
        }
        None => {
            let c = button(tr("common.close"));
            c.connect_clicked(move |_| shut());
            line.append(&c);
            d.set_focus(Some(&c));
        }
    }
    b.append(&line);
    d.set_child(Some(&b));
    d.present(Some(&st.host));
}

type Put = Box<dyn Fn(&mut crate::studio::Waiting, bool)>;

/// A new default, and similar apps that could go: said with the app, and only while it is chosen.
/// (Ticking one chooses the app.)
fn with_it(st: &Rc<Studio>, ends: &Rc<Ends>, a: &App, body: &gtk::Box) -> bool {
    let ctx = &ends.ctx;
    let one = std::collections::BTreeSet::from([a.id.clone()]);
    let mut any = false;
    for s in roles::role_sets(&ctx.cat, &ctx.sys, &one, &Default::default()) {
        let role = s.role.clone();
        let mut put = |name: String, on: bool, f: Put| {
            let r = tick_row(Sign::None, &name, "", if on { Stand::Chosen } else { Stand::Off });
            r.words("", "", "");
            let (w, e, id) = (Rc::downgrade(st), Rc::downgrade(ends), a.id.clone());
            r.on_choose(move |yes| {
                let (Some(st), Some(e)) = (w.upgrade(), e.upgrade()) else { return };
                {
                    let mut w = st.waiting.borrow_mut();
                    if yes {
                        w.apps.insert(id.clone());
                    }
                    f(&mut w, yes);
                }
                e.sync();
            });
            body.append(&r.row);
            any = true;
            st.keep(Rc::new(r));
        };
        if ctx.cat.role(&s.role).is_some_and(|r| r.default_app) {
            let on = st.waiting.borrow().defaults.get(&role) == Some(&a.id);
            let (r, id) = (role.clone(), a.id.clone());
            put(trf("a7.with_default", &[&super::role_name(ctx, &role)]), on, Box::new(move |w, on| if on { drop(w.defaults.insert(r.clone(), id.clone())) } else { drop(w.defaults.remove(&r)) }));
        }
        for o in s.others.iter().filter(|o| o.removable()) {
            let id = o.id.clone();
            let on = st.waiting.borrow().replace.contains(&id);
            put(trf("a7.with_out", &[&ltr(o.name_in(lang()))]), on, Box::new(move |w, on| {
                    if on { w.replace.insert(id.clone()) } else { w.replace.remove(&id) };
                }));
        }
    }
    any
}

/// The line under an app's name in a row.
pub fn row_line(a: &App, by: Option<&Launcher>) -> String {
    match by {
        Some(l) => format!("{} · {}", trf("sh.through", &[&title(a)]), l.description_in(lang()).trim_end_matches('.')),
        None => what(a).to_string(),
    }
}
