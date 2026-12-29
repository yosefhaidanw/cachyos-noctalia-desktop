//! The report for help: what is in it and what is not, then the whole text, to be read, shortened,
//! saved or copied by the person. It is made only when asked for, and it goes nowhere from here.
//! (The text itself: `andalus_core::report`, also `andalus report`.)
use super::home::{heading, room};
use crate::court::{Areas, Basin, GAP};
use crate::engine::{self, Level};
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Ui {
    court: gtk::Box,
    room: gtk::Box,
    text: gtk::TextBuffer,
    busy: Cell<bool>,
}

fn stand_in() -> Option<String> {
    std::env::var("ANDALUS_CENTER_REPORT").ok().filter(|v| !v.is_empty())
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let page = Areas::new(GAP, super::beside);
    page.add_css_class("pg");
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.add_css_class("court-list");
    c.append(&super::title(tr("rep.title"), tr("rep.sub")));
    let court = gtk::Box::new(gtk::Orientation::Vertical, 0);
    court.set_vexpand(true);
    c.append(&court);
    page.put("c", &c);
    let r = room();
    r.set_valign(gtk::Align::Start);
    page.put("r", &r);
    let ui = Rc::new(Ui { court, room: r, text: gtk::TextBuffer::new(None), busy: Cell::new(false) });
    st.keep(ui.clone());
    before(st, &ui, false);
    if stand_in().is_some() {
        make(st, &ui);
    }
    page.upcast()
}

fn button(st: &Rc<Studio>, ui: &Rc<Ui>, text: &str, main: bool, f: impl Fn(&Rc<Studio>, &Rc<Ui>) + 'static) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class(if main { "basket-go" } else { "ledge" });
    b.add_css_class("room-end");
    let (w, u) = (Rc::downgrade(st), Rc::downgrade(ui));
    b.connect_clicked(move |_| {
        if let (Some(st), Some(u)) = (w.upgrade(), u.upgrade()) {
            f(&st, &u);
        }
    });
    b
}

/// What it will hold and what it leaves out.
fn tell(ui: &Ui, failed: bool) {
    widgets::clear(&ui.court);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if failed {
        list.append(&widgets::notice(Level::Fail, tr("rep.failed"), tr("rep.failed_d")));
    }
    for (t, d) in [("rep.in", "rep.in_d"), ("rep.out", "rep.out_d"), ("rep.read", "rep.read_d")] {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.add_css_class("know");
        v.append(&label(tr(t), &["know-t"]));
        v.append(&label(tr(d), &["know-d"]));
        list.append(&v);
    }
    ui.court.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build());
}

fn before(st: &Rc<Studio>, ui: &Rc<Ui>, failed: bool) {
    tell(ui, failed);
    widgets::clear(&ui.room);
    ui.room.append(&heading(tr("rep.stays")));
    ui.room.append(&label(tr("rep.stays_d"), &["basket-sub"]));
    ui.room.append(&button(st, ui, tr("rep.make"), true, make));
}

fn make(st: &Rc<Studio>, ui: &Rc<Ui>) {
    if ui.busy.replace(true) {
        return;
    }
    tell(ui, false);
    widgets::clear(&ui.room);
    ui.room.append(&heading(tr("rep.making")));
    let far = label("", &["basket-sub"]);
    ui.room.append(&far);
    let water = Basin::new(tr("rep.making"));
    water.add_css_class("so-far");
    water.set(Some(0.0));
    ui.room.append(&water);
    // (checks that are through, all of them)
    let steps = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
    let (s, f, b) = (steps.clone(), far.downgrade(), water.downgrade());
    glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
        let (Some(f), Some(b)) = (f.upgrade(), b.upgrade()) else { return glib::ControlFlow::Break };
        let (n, all) = (s.0.load(Ordering::Relaxed), s.1.load(Ordering::Relaxed));
        if all > 0 {
            f.set_label(&trf("rep.so_far", &[&n, &all]));
            b.set(Some(n as f64 / all as f64));
        }
        glib::ControlFlow::Continue
    });
    let given = stand_in();
    if given.as_deref() == Some("wait") {
        steps.0.store(9, Ordering::Relaxed);
        steps.1.store(24, Ordering::Relaxed);
        return;
    }
    let (w, u, lang) = (Rc::downgrade(st), Rc::downgrade(ui), crate::i18n::lang());
    st.spawn(async move {
        let text = engine::bg(move || match given {
            Some(p) => std::fs::read_to_string(p).ok(),
            None => std::panic::catch_unwind(|| {
                andalus_core::report::make(lang, &Default::default(), &|n, all| {
                    steps.0.store(n, Ordering::Relaxed);
                    steps.1.store(all, Ordering::Relaxed);
                })
            })
            .ok(),
        })
        .await;
        let (Some(st), Some(ui)) = (w.upgrade(), u.upgrade()) else { return };
        ui.busy.set(false);
        match text {
            Some(t) => show(&st, &ui, &t),
            None => before(&st, &ui, true),
        }
    });
}

/// The whole text, and what can be done with it.
fn show(st: &Rc<Studio>, ui: &Rc<Ui>, text: &str) {
    widgets::clear(&ui.court);
    widgets::clear(&ui.room);
    ui.text.set_text(text);
    ui.text.place_cursor(&ui.text.start_iter());
    // (Tab goes on to the buttons)
    let view = gtk::TextView::builder().buffer(&ui.text).monospace(true).wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).top_margin(12).bottom_margin(12).left_margin(14).right_margin(14).build();
    view.add_css_class("log-view");
    view.update_property(&[gtk::accessible::Property::Label(tr("rep.text"))]);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&view).build();
    sc.add_css_class("log-frame");
    sc.set_overflow(gtk::Overflow::Hidden);
    sc.set_margin_top(8);
    ui.court.append(&sc);
    ui.room.append(&heading(tr("rep.ready")));
    ui.room.append(&label(tr("rep.ready_d"), &["basket-sub"]));
    let save = button(st, ui, tr("rep.save"), true, save);
    ui.room.append(&save);
    ui.room.append(&button(st, ui, tr("rep.copy"), false, |st, ui| {
        ui.court.clipboard().set_text(&whole(ui));
        st.toast(tr("rep.copied"));
    }));
    ui.room.append(&button(st, ui, tr("rep.again"), false, make));
    save.grab_focus();
}

fn whole(ui: &Ui) -> String {
    ui.text.text(&ui.text.start_iter(), &ui.text.end_iter(), false).to_string()
}

fn save(st: &Rc<Studio>, ui: &Rc<Ui>) {
    let text = whole(ui);
    let d = gtk::FileDialog::builder().title(tr("rep.save_title")).initial_name("andalus-report.txt").initial_folder(&gio::File::for_path(super::done::documents_dir())).modal(true).build();
    let st2 = st.clone();
    st.spawn(async move {
        let Some(path) = d.save_future(Some(&st2.win)).await.ok().and_then(|f| f.path()) else { return };
        let r = engine::bg(move || std::fs::write(&path, text)).await;
        st2.toast(&r.map_or_else(|e| e.to_string(), |()| tr("rep.saved").to_string()));
    });
}
