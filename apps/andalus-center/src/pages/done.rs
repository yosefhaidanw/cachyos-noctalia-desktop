//! 10. Done: summary, run id, export profile, reboot hint.
use crate::i18n::{tr, trf};
use crate::studio::{Mode, Pending, Studio};
use crate::widgets;
use adw::prelude::*;
use andalus_core::profile::Profile;
use andalus_core::system::have;
use gtk::{gio, glib};
use std::rc::Rc;

/// Where a profile is saved first: ~/Documents (the XDG documents folder), else the home folder.
pub(crate) fn documents_dir() -> std::path::PathBuf {
    let d = glib::user_special_dir(glib::UserDirectory::Documents).unwrap_or_else(|| glib::home_dir().join("Documents"));
    if d.is_dir() { d } else { glib::home_dir() }
}

/// Save a profile to a TOML file the user picks (starting in ~/Documents), then say where it went
/// and what to do with it, with "Open folder".
pub fn export_dialog(st: &Rc<Studio>, profile: Profile, name: &str) {
    let d = gtk::FileDialog::builder().title(tr("prof.export_title")).initial_name(name).initial_folder(&gio::File::for_path(documents_dir())).modal(true).build();
    let f = gtk::FileFilter::new();
    f.add_pattern("*.toml");
    f.set_name(Some(tr("prof.filter")));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    d.set_filters(Some(&fl));
    let st2 = st.clone();
    st.spawn(async move {
        let Ok(file) = d.save_future(Some(&st2.win)).await else { return };
        let Some(path) = file.path() else { return };
        let header = format!("# {}\n# {}\n\n", tr("profx.file_note"), tr("profx.file_note2"));
        match std::fs::write(&path, format!("{header}{}", profile.to_toml())) {
            Ok(()) => saved_dialog(&st2, &file, &path),
            Err(e) => st2.toast(&e.to_string()),
        }
    });
}

/// "Profile saved": the path, how to use it on another PC, and Open folder.
fn saved_dialog(st: &Rc<Studio>, file: &gio::File, path: &std::path::Path) {
    let body = format!("{}\n\n{}", widgets::ltr(&path.display().to_string()), tr("profx.saved_d"));
    let d = adw::AlertDialog::new(Some(tr("profx.saved")), Some(&body));
    d.add_response("close", tr("common.close"));
    d.add_response("folder", tr("profx.open_folder"));
    d.set_response_appearance("folder", adw::ResponseAppearance::Suggested);
    d.set_default_response(Some("folder"));
    d.set_close_response("close");
    let (w, f) = (Rc::downgrade(st), file.clone());
    d.connect_response(None, move |_, r| {
        if r != "folder" {
            return;
        }
        let Some(st) = w.upgrade() else { return };
        let l = gtk::FileLauncher::new(Some(&f));
        let st2 = st.clone();
        l.open_containing_folder(Some(&st.win), None::<&gio::Cancellable>, move |res| {
            if let Err(e) = res {
                st2.toast(&e.to_string());
            }
        });
    });
    d.present(Some(&st.win));
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let r = st.result.borrow().clone();
    let wizard = st.mode.get() == Mode::Wizard;
    let (ok, title, desc) = match &r {
        Some(s) if s.failed == 0 && s.undo => (true, tr("done.undo_ok").to_string(), trf("done.counts", &[&s.done, &s.skipped, &s.failed])),
        Some(s) if s.failed == 0 => (true, if wizard { tr("done.ok_setup").to_string() } else { tr("done.ok").to_string() }, trf("done.counts", &[&s.done, &s.skipped, &s.failed])),
        Some(s) => (false, crate::i18n::trn("done.fail", s.failed, &[]), format!("{}\n{}", trf("done.counts", &[&s.done, &s.skipped, &s.failed]), tr("done.fail_d"))),
        None => (true, tr("done.none").to_string(), String::new()),
    };
    let page = adw::StatusPage::builder()
        .icon_name(if ok { "studio-object-select-symbolic" } else { "studio-dialog-warning-symbolic" })
        .title(&title)
        .description(glib::markup_escape_text(&desc))
        .build();
    page.add_css_class(if ok { "done-ok" } else { "done-warn" });
    let col = gtk::Box::new(gtk::Orientation::Vertical, 12);
    // what failed, by name, first
    if let Some(s) = r.as_ref().filter(|s| !s.failed_steps.is_empty()) {
        let f = widgets::group(tr("ap.attention"), "");
        for (t, why) in &s.failed_steps {
            let row = widgets::action_row(t, why);
            row.add_css_class("failed");
            row.add_prefix(&widgets::level_icon(crate::engine::Level::Fail));
            f.add(&row);
        }
        col.append(&f);
    }
    let g = widgets::group(tr("done.details"), "");
    if let Some(s) = &r {
        if s.took > 0 {
            let t = widgets::property_row(tr("done.took"), &crate::apply_view::duration_words(s.took));
            t.add_prefix(&widgets::sym("studio-system-run-symbolic"));
            g.add(&t);
        }
        let run = widgets::property_row(tr("done.run"), &s.run);
        run.add_prefix(&widgets::sym("studio-document-open-recent-symbolic"));
        if st.fake.is_some() {
            // a simulation changed nothing and left nothing to undo
            run.add_suffix(&widgets::badge(tr("done.simulated"), ""));
        } else if !s.undo {
            let undo_hint = gtk::Label::new(Some(&format!("andalus undo {}", s.run)));
            undo_hint.add_css_class("chip");
            undo_hint.set_valign(gtk::Align::Center);
            undo_hint.set_selectable(true);
            run.add_suffix(&undo_hint);
        }
        g.add(&run);
        if s.packages_changed {
            let rb = widgets::action_row(tr("done.reboot"), tr("done.reboot_d"));
            let i = gtk::Image::from_icon_name("studio-system-reboot-symbolic");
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
        let ex = widgets::action_row(tr("done.export"), tr("profx.done_export_d"));
        ex.add_prefix(&widgets::sym("studio-document-save-symbolic"));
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
        d.add_prefix(&widgets::sym("studio-preferences-desktop-appearance-symbolic"));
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
    col.append(&g);
    page.set_child(Some(&adw::Clamp::builder().maximum_size(widgets::PAGE_WIDTH - 160).child(&col).build()));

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
    let out = gtk::Box::new(gtk::Orientation::Vertical, 0);
    if r.as_ref().is_some_and(|s| s.simulated) {
        out.append(&widgets::banner(tr("apply.simulated")));
    }
    page.set_vexpand(true);
    out.append(&page);
    out.upcast()
}
