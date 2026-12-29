//! The report for a helper: what happens in the person's own words, then one text with what somebody
//! needs to know. It is made only when asked for, it is shown whole before it can be copied or saved,
//! and it goes nowhere from here. (The text itself: `andalus_core::report`, also `andalus report`.)
use super::help;
use super::trouble::lt;
use crate::engine;
use crate::i18n::{tr, trf};
use crate::kit::*;
use crate::studio::Studio;
use crate::widgets::label;
use adw::prelude::*;
use andalus_core::l10n::Lang;
use andalus_core::report::{self, Own};
use andalus_core::scrub::{self, Names};
use andalus_core::symptom::Symptoms;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const FORUM: &str = "https://discuss.cachyos.org/";

struct Ui {
    s: Rc<Status>,
    p: Page,
    own: RefCell<Own>,
    lang: Cell<Lang>,
    known: Option<Symptoms>,
    names: RefCell<Option<Rc<Names>>>,
    text: gtk::TextBuffer,
    /// the text is shown, not the form
    ready: Cell<bool>,
}

fn stand_in() -> Option<String> {
    std::env::var("ANDALUS_CENTER_REPORT").ok().filter(|v| !v.is_empty())
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let s = status(st);
    let p = page(st, &s);
    let w = p.widget();
    w.add_css_class("h7");
    let ui = Rc::new(Ui { s, p, own: RefCell::new(help::own()), lang: Cell::new(crate::i18n::lang()), known: Symptoms::load().ok(), names: RefCell::default(), text: gtk::TextBuffer::new(None), ready: Cell::new(false) });
    let u = Rc::downgrade(&ui);
    let w2 = Rc::downgrade(st);
    st.on_up(move || {
        let (Some(st), Some(ui)) = (w2.upgrade(), u.upgrade()) else { return false };
        // (from the text back to one's own words, before the page is left)
        let inside = ui.ready.get();
        if inside {
            form(&st, &ui, None);
        }
        inside
    });
    form(st, &ui, None);
    if stand_in().is_some() {
        make(st, &ui);
    }
    st.keep(ui);
    w
}

/// What the person says, what was tried, the language; and what will be in it.
fn form(st: &Rc<Studio>, ui: &Rc<Ui>, wrong: Option<&str>) {
    ui.ready.set(false);
    ui.p.clear();
    ui.s.say(tr("hp.rep_title"), tr("hp.rep_d"));
    if let Some(e) = wrong {
        ui.p.wide(&failed(tr("rep.failed"), tr("rep.failed_d"), e, None));
    }
    let g = group(tr("hp.rep_what"), tr("hp.rep_what_d"));
    let words = gtk::TextView::builder().wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).build();
    words.update_property(&[gtk::accessible::Property::Label(tr("hp.rep_what"))]);
    words.buffer().set_text(&ui.own.borrow().text);
    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.add_css_class("h7-words");
    words.set_vexpand(true);
    frame.append(&words);
    g.add_free(&frame);
    // a name in it: asked, never cut by itself
    let tells = do_row(Sign::Glyph("info"), "", tr("hp.rep_names_d"), tr("hp.rep_out"));
    tells.row.set_visible(false);
    g.add(&tells.row);
    let found: Rc<RefCell<Vec<String>>> = Rc::default();
    let heed = {
        let (u, row, found) = (Rc::downgrade(ui), tells.row.downgrade(), found.clone());
        Rc::new(move |b: &gtk::TextBuffer| {
            let (Some(ui), Some(row)) = (u.upgrade(), row.upgrade()) else { return };
            let t = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
            let v = ui.names.borrow().as_ref().map(|n| scrub::telling(&t, n)).unwrap_or_default();
            row.set_visible(!v.is_empty());
            row.set_name(&trf("hp.rep_names", &[&v.iter().map(|w| crate::widgets::ltr(w)).collect::<Vec<_>>().join(" · ")]));
            found.replace(v);
            help::own_text(t.trim());
            ui.own.borrow_mut().text = t;
        })
    };
    let h2 = heed.clone();
    words.buffer().connect_changed(move |b| h2(b));
    let b = words.buffer().downgrade();
    tells.on_press(move || {
        if let Some(b) = b.upgrade() {
            let t = b.text(&b.start_iter(), &b.end_iter(), false);
            b.set_text(&scrub::without(&t, &found.borrow()));
        }
    });
    // (this PC's names are read from files)
    let (u, b) = (Rc::downgrade(ui), words.buffer().downgrade());
    st.spawn(async move {
        let n = engine::bg(Names::here).await;
        if let (Some(ui), Some(b)) = (u.upgrade(), b.upgrade()) {
            ui.names.replace(Some(Rc::new(n)));
            heed(&b);
        }
    });

    let own = ui.own.borrow().clone();
    let about = own.symptom.as_deref().zip(ui.known.as_ref()).and_then(|(id, s)| s.get(id)).map(|s| lt(&s.name));
    for (name, what, tried) in [(tr("hp.rep_about"), about, false), (tr("hp.rep_tried"), ui.known.as_ref().map(|s| super::visit::tried_in_words(s, &own.tried)), true)] {
        let Some(what) = what.filter(|w| !w.is_empty()) else { continue };
        let r = Row::new(Sign::None, name, &what);
        let out = small_button(tr("hp.rep_leave"));
        out.update_property(&[gtk::accessible::Property::Label(&format!("{}: {name}", tr("hp.rep_leave")))]);
        r.end_named(&out, None);
        let (u, row) = (Rc::downgrade(ui), r.downgrade());
        out.connect_clicked(move |_| {
            let (Some(ui), Some(row)) = (u.upgrade(), row.upgrade()) else { return };
            let mut o = ui.own.borrow_mut();
            if tried { o.tried.clear() } else { o.symptom = None }
            row.set_visible(false);
        });
        g.add(&r);
    }
    let c = seg_row(tr("hp.rep_lang"), tr("hp.rep_lang_d"), &[("ar", "العربية"), ("en", "English")], if ui.lang.get() == Lang::Ar { "ar" } else { "en" });
    let u = Rc::downgrade(ui);
    c.on_change(move |id| {
        if let Some(ui) = u.upgrade() {
            ui.lang.set(if id == "ar" { Lang::Ar } else { Lang::En });
        }
    });
    g.add(c.widget());
    let go = main_button(tr("rep.make"));
    let (w, u) = (Rc::downgrade(st), Rc::downgrade(ui));
    go.connect_clicked(move |_| {
        if let (Some(st), Some(ui)) = (w.upgrade(), u.upgrade()) {
            make(&st, &ui);
        }
    });
    let end = gtk::Box::new(gtk::Orientation::Vertical, 0);
    end.add_css_class("h7-side");
    go.set_halign(gtk::Align::Start);
    end.append(&go);
    end.append(&label(tr("hp.rep_make_d"), &["k-what"]));
    g.add_free(&end);
    ui.p.put(&g.root);

    let g = group("", "");
    for (sign, t, d) in [("page", "rep.in", "hp.rep_in_d"), ("lock", "rep.out", "rep.out_d")] {
        g.add(&Row::new(Sign::Glyph(sign), tr(t), tr(d)));
    }
    ui.p.put(&g.root);
}

fn make(st: &Rc<Studio>, ui: &Rc<Ui>) {
    ui.p.clear();
    ui.s.say(tr("rep.making"), tr("hp.looking_d"));
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("h7-far");
    bar.update_property(&[gtk::accessible::Property::Label(tr("rep.making"))]);
    ui.p.wide(&bar);
    // (checks that are through, all of them)
    let steps = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
    let (s, b, u) = (steps.clone(), bar.downgrade(), Rc::downgrade(ui));
    glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
        let (Some(b), Some(ui)) = (b.upgrade().filter(|b| b.root().is_some()), u.upgrade()) else { return glib::ControlFlow::Break };
        let (n, all) = (s.0.load(Ordering::Relaxed), s.1.load(Ordering::Relaxed));
        if all > 0 {
            ui.s.say(tr("rep.making"), &trf("hp.so_far", &[&n, &all]));
            b.set_fraction(n as f64 / all as f64);
        }
        glib::ControlFlow::Continue
    });
    let given = stand_in();
    if given.as_deref() == Some("wait") {
        steps.0.store(9, Ordering::Relaxed);
        steps.1.store(24, Ordering::Relaxed);
        return;
    }
    let (w, u, lang, own) = (Rc::downgrade(st), Rc::downgrade(ui), ui.lang.get(), ui.own.borrow().clone());
    st.spawn(async move {
        let text = engine::bg(move || match given {
            Some(p) => std::fs::read_to_string(p).map_err(|e| e.to_string()),
            None => std::panic::catch_unwind(|| {
                report::make(lang, &own, &|n, all| {
                    steps.0.store(n, Ordering::Relaxed);
                    steps.1.store(all, Ordering::Relaxed);
                })
            })
            .map_err(|_| String::new()),
        })
        .await;
        let (Some(st), Some(ui)) = (w.upgrade(), u.upgrade()) else { return };
        match text {
            Ok(t) => show(&st, &ui, &t),
            Err(e) => form(&st, &ui, Some(&e)),
        }
    });
}

/// The whole text, and what can be done with it.
fn show(st: &Rc<Studio>, ui: &Rc<Ui>, text: &str) {
    ui.ready.set(true);
    ui.p.clear();
    ui.s.say(tr("hp.rep_ready"), tr("hp.rep_ready_d"));
    ui.text.set_text(text);
    ui.text.place_cursor(&ui.text.start_iter());
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.add_css_class("h7-line");
    let (copy, save, back) = (main_button(tr("rep.copy")), button(tr("rep.save")), quiet_button(tr("hp.rep_back")));
    let (w, u) = (Rc::downgrade(st), Rc::downgrade(ui));
    copy.connect_clicked(move |b| {
        if let (Some(st), Some(ui)) = (w.upgrade(), u.upgrade()) {
            b.clipboard().set_text(&whole(&ui));
            st.toast(tr("rep.copied"));
        }
    });
    let (w, u) = (Rc::downgrade(st), Rc::downgrade(ui));
    save.connect_clicked(move |_| {
        if let (Some(st), Some(ui)) = (w.upgrade(), u.upgrade()) {
            save_text(&st, tr("rep.save_title"), "andalus-report.txt", whole(&ui));
        }
    });
    let (w, u) = (Rc::downgrade(st), Rc::downgrade(ui));
    back.connect_clicked(move |_| {
        if let (Some(st), Some(ui)) = (w.upgrade(), u.upgrade()) {
            form(&st, &ui, None);
        }
    });
    for b in [&copy, &save, &back] {
        line.append(b);
    }
    ui.p.wide(&line);
    // (all of it is on the page: nothing hides below an edge. Tab goes on to what comes next)
    let view = gtk::TextView::builder().buffer(&ui.text).monospace(true).wrap_mode(gtk::WrapMode::WordChar).accepts_tab(false).top_margin(12).bottom_margin(12).left_margin(14).right_margin(14).build();
    view.add_css_class("log-view");
    view.update_property(&[gtk::accessible::Property::Label(tr("rep.text"))]);
    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.add_css_class("log-frame");
    frame.set_overflow(gtk::Overflow::Hidden);
    frame.append(&view);
    ui.p.wide(&frame);
    ui.p.last(&links("", &[link_row(st, Sign::Glyph("globe"), tr("hp.rep_forum"), tr("hp.rep_forum_d"), To::Web(FORUM))]));
    copy.grab_focus();
}

fn whole(ui: &Ui) -> String {
    ui.text.text(&ui.text.start_iter(), &ui.text.end_iter(), false).to_string()
}

/// Ask where to, and write it there.
pub(super) fn save_text(st: &Rc<Studio>, title: &str, name: &str, text: String) {
    let d = gtk::FileDialog::builder().title(title).initial_name(name).initial_folder(&gio::File::for_path(super::done::documents_dir())).modal(true).build();
    let st2 = st.clone();
    st.spawn(async move {
        let Some(path) = d.save_future(Some(&st2.win)).await.ok().and_then(|f| f.path()) else { return };
        let r = engine::bg(move || std::fs::write(&path, text)).await;
        st2.toast(&r.map_or_else(|e| e.to_string(), |()| tr("rep.saved").to_string()));
    });
}
