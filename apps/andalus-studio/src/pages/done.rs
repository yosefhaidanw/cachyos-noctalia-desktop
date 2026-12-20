//! 10. Done: summary, run id, export profile, reboot hint.
use crate::i18n::{tr, trf};
use crate::studio::{Mode, Pending, Studio};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::profile::Profile;
use andalus_core::system::have;
use gtk::gio;
use std::rc::Rc;

/// Save a profile to a TOML file the user picks.
pub fn export_dialog(st: &Rc<Studio>, profile: Profile, name: &str) {
    let d = gtk::FileDialog::builder().title(tr("prof.export_title")).initial_name(name).modal(true).build();
    let f = gtk::FileFilter::new();
    f.add_pattern("*.toml");
    f.set_name(Some(tr("prof.filter")));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    d.set_filters(Some(&fl));
    let st2 = st.clone();
    st.spawn(async move {
        if let Ok(file) = d.save_future(Some(&st2.win)).await {
            if let Some(path) = file.path() {
                match std::fs::write(&path, profile.to_toml()) {
                    Ok(()) => st2.toast(&trf("prof.saved", &[&path.display()])),
                    Err(e) => st2.toast(&e.to_string()),
                }
            }
        }
    });
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let r = st.result.borrow().clone();
    let wizard = st.mode.get() == Mode::Wizard;
    let (ok, title, desc) = match &r {
        Some(s) if s.failed == 0 && s.undo => (true, tr("done.undo_ok").to_string(), trf("done.counts", &[&s.done, &s.skipped, &s.failed])),
        Some(s) if s.failed == 0 => (true, if wizard { tr("done.ok_setup").to_string() } else { tr("done.ok").to_string() }, trf("done.counts", &[&s.done, &s.skipped, &s.failed])),
        Some(s) => (false, trf("done.fail", &[&s.failed]), format!("{}\n{}", trf("done.counts", &[&s.done, &s.skipped, &s.failed]), tr("done.fail_d"))),
        None => (true, tr("done.none").to_string(), String::new()),
    };
    let body = gtk::Box::new(gtk::Orientation::Vertical, 22);
    body.set_margin_top(48);
    body.set_margin_bottom(36);
    body.set_margin_start(28);
    body.set_margin_end(28);
    let hero = gtk::Box::new(gtk::Orientation::Vertical, 12);
    hero.add_css_class("hero");
    let ic = gtk::Image::from_icon_name(if ok { "object-select-symbolic" } else { "dialog-warning-symbolic" });
    ic.set_pixel_size(64);
    ic.add_css_class(if ok { "level-ok" } else { "level-warn" });
    hero.append(&ic);
    let t = label(&title, &["hero-title"]);
    t.set_halign(gtk::Align::Center);
    t.set_justify(gtk::Justification::Center);
    hero.append(&t);
    if !desc.is_empty() {
        let d = label(&desc, &["hero-sub"]);
        d.set_halign(gtk::Align::Center);
        d.set_justify(gtk::Justification::Center);
        hero.append(&d);
    }
    if r.as_ref().is_some_and(|s| s.simulated) {
        let b = widgets::badge(tr("apply.simulated"), "warn");
        b.set_halign(gtk::Align::Center);
        hero.append(&b);
    }
    body.append(&hero);

    let g = widgets::group(tr("done.details"), "");
    if let Some(s) = &r {
        let run = widgets::action_row(tr("done.run"), &s.run);
        run.set_subtitle_selectable(true);
        run.add_prefix(&gtk::Image::from_icon_name("document-open-recent-symbolic"));
        let undo_hint = gtk::Label::new(Some(&format!("andalus undo {}", s.run)));
        undo_hint.add_css_class("chip");
        undo_hint.set_valign(gtk::Align::Center);
        undo_hint.set_selectable(true);
        if !s.undo {
            run.add_suffix(&undo_hint);
        }
        g.add(&run);
        if s.packages_changed {
            let rb = widgets::action_row(tr("done.reboot"), tr("done.reboot_d"));
            let i = gtk::Image::from_icon_name("system-reboot-symbolic");
            i.add_css_class("level-warn");
            rb.add_prefix(&i);
            g.add(&rb);
        }
    }
    // export the profile that was applied
    let profile = match st.pending.borrow().as_ref() {
        Some(Pending::Profile { profile, .. }) => Some(profile.clone()),
        _ => None,
    };
    if let Some(p) = profile {
        let ex = widgets::action_row(tr("done.export"), tr("done.export_d"));
        ex.add_prefix(&gtk::Image::from_icon_name("document-save-symbolic"));
        let b = widgets::row_button(tr("done.export_btn"));
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                export_dialog(&st, p.clone(), "andalus-profile.toml");
            }
        });
        ex.add_suffix(&b);
        ex.set_activatable_widget(Some(&b));
        g.add(&ex);
    }
    if have("andalus-desktop") {
        let d = widgets::action_row(tr("done.desktop"), tr("done.desktop_d"));
        d.add_prefix(&gtk::Image::from_icon_name("preferences-desktop-appearance-symbolic"));
        let b = widgets::row_button(tr("done.open"));
        let w = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                widgets::launch(&st, "andalus-desktop");
            }
        });
        d.add_suffix(&b);
        d.set_activatable_widget(Some(&b));
        g.add(&d);
    }
    body.append(&g);

    st.show_back(false);
    if wizard {
        st.set_next(tr("done.to_center"), "suggested");
        let w = Rc::downgrade(st);
        st.on_next(move || {
            if let Some(st) = w.upgrade() {
                st.set_mode(Mode::Center, "dashboard");
            }
        });
    } else {
        st.set_next(tr("done.back"), "suggested");
        let w = Rc::downgrade(st);
        st.on_next(move || {
            if let Some(st) = w.upgrade() {
                st.apply.replace(None);
                st.pending.replace(None);
                let p = st.center_return.borrow().clone();
                st.go(&p);
            }
        });
    }
    let clamp = adw::Clamp::builder().maximum_size(820).child(&body).build();
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build().upcast()
}
