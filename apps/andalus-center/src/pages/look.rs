//! A look as a file: keep one's own, and take one from a file.
use crate::engine::{self, Ctx};
use crate::i18n::{tr, trf};
use crate::lookdata::LookCtx;
use crate::studio::Studio;
use crate::widgets;
use adw::prelude::*;
use gtk::gio;
use std::rc::Rc;

fn toml_filter() -> gio::ListStore {
    let f = gtk::FileFilter::new();
    f.add_pattern("*.toml");
    f.set_name(Some(tr("look.filter")));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    fl
}

/// Write the option in effect in every group to a file.
pub(super) fn save_look(st: &Rc<Studio>, ctx: &Ctx, lc: &LookCtx) {
    let d = gtk::FileDialog::builder().title(tr("look.save")).initial_name("andalus-look.toml").initial_folder(&gio::File::for_path(super::done::documents_dir())).modal(true).build();
    d.set_filters(Some(&toml_filter()));
    let st2 = st.clone();
    let (look, tw, sys) = (lc.look.clone(), ctx.tweaks.clone(), ctx.sys.clone());
    st.spawn(async move {
        let Ok(file) = d.save_future(Some(&st2.win)).await else { return };
        let Some(path) = file.path() else { return };
        // reads every group's live value: off the UI thread
        let r = engine::bg(move || std::fs::write(&path, look.export(&tw, &sys)).map_err(|e| e.to_string())).await;
        match r {
            Ok(()) => st2.toast(tr("look.saved")),
            Err(e) => st2.toast(&e),
        }
    });
}

/// Why a look file was refused, in words: a newer format, or not a look file.
fn import_error(e: &str) -> String {
    if e.starts_with("look file version") {
        tr("look.newer").to_string()
    } else if e.contains("picks nothing") {
        tr("look.empty").to_string()
    } else {
        trf("look.bad_file", &[&e])
    }
}

/// Ask for a look file and give its options to `done`.
pub(super) fn load_look(st: &Rc<Studio>, ctx: &Ctx, lc: &LookCtx, done: impl Fn(&Rc<Studio>, Vec<String>) + 'static) {
    let d = gtk::FileDialog::builder().title(tr("look.load")).initial_folder(&gio::File::for_path(super::done::documents_dir())).modal(true).build();
    d.set_filters(Some(&toml_filter()));
    let st2 = st.clone();
    let (look, tw) = (lc.look.clone(), ctx.tweaks.clone());
    st.spawn(async move {
        let Ok(file) = d.open_future(Some(&st2.win)).await else { return };
        let Some(path) = file.path() else { return };
        let r = engine::bg(move || std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| look.import(&t, &tw))).await;
        match r {
            Ok((ids, warnings)) => {
                if !warnings.is_empty() {
                    // "unknown look option 'x' (skipped)" → x
                    let names: Vec<String> = warnings.iter().map(|w| w.split('\'').nth(1).unwrap_or(w).to_string()).collect();
                    st2.toast(&trf("look.skipped", &[&widgets::ltr(&names.join(", "))]));
                }
                done(&st2, ids);
            }
            Err(e) => st2.toast(&import_error(&e)),
        }
    });
}
