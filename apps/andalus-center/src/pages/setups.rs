//! "Take my setup along": this PC's apps and settings as one small file, and such a file opened
//! here; under it the setups that are ready, and the packs. Two words only: a setup is a whole PC,
//! a pack some apps or a look. (In the files and the command line a setup is called a profile.)
use super::packs;
use crate::engine::{self, Ctx};
use crate::i18n::{tr, trf, trn};
use crate::kit::*;
use crate::studio::Studio;
use adw::prelude::*;
use andalus_core::profile::Profile;
use gtk::{gio, glib};
use std::rc::Rc;

/// "andalus-setup-2026-12-29.toml": the day, and not the name of the PC.
fn setup_file() -> String {
    let day = glib::DateTime::now_local().and_then(|d| d.format("%Y-%m-%d")).map(|d| format!("-{d}")).unwrap_or_default();
    format!("andalus-setup{day}.toml")
}

/// Save this PC's setup.
fn export(st: &Rc<Studio>, ctx: &Rc<Ctx>) {
    // the current default apps are read from this PC (a few small processes): off the UI thread
    let (st2, c2) = (st.clone(), ctx.clone());
    st.spawn(async move {
        let (look, sys) = (c2.look.clone(), c2.sys.clone());
        let (cat, tw, states, installed) = (c2.cat.clone(), c2.tweaks.clone(), c2.states.borrow().clone(), c2.installed.clone());
        let p = engine::bg(move || engine::export_from(&cat, &tw, &states, &installed, &engine::look_now(&look, &tw, &sys))).await;
        super::done::export_dialog(&st2, p, &setup_file());
    });
}

/// Open the file of a setup or a pack and review it here.
fn import(st: &Rc<Studio>, ctx: &Rc<Ctx>) {
    let start = glib::user_special_dir(glib::UserDirectory::Documents).filter(|d| d.is_dir()).unwrap_or_else(glib::home_dir);
    let d = gtk::FileDialog::builder().title(tr("prof.import_title")).initial_folder(&gio::File::for_path(start)).modal(true).build();
    let f = gtk::FileFilter::new();
    f.add_pattern("*.toml");
    f.set_name(Some(tr("prof.filter")));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    d.set_filters(Some(&fl));
    let (st2, ctx) = (st.clone(), ctx.clone());
    st.spawn(async move {
        let Ok(file) = d.open_future(Some(&st2.win)).await else { return };
        let Some(path) = file.path() else { return };
        let p2 = path.clone();
        // (what is no pack may be a setup; that one says itself what is wrong with it)
        let text = engine::bg(move || andalus_core::pack::read_file(&p2)).await.unwrap_or_default();
        if andalus_core::pack::is_packs(&text) {
            super::packs::arrived(&st2, &ctx, &text);
            return;
        }
        let spec = path.to_string_lossy().to_string();
        match engine::bg(move || Profile::find(&spec)).await {
            Ok(p) => {
                let t = p.name.clone();
                st2.review(p, t);
            }
            Err(e) => st2.toast(&e),
        }
    });
}

/// What a setup holds, counted: "54 apps · 15 settings · with the look".
pub(super) fn holds(apps: usize, settings: usize, look: bool) -> String {
    let mut v = vec![];
    if apps > 0 {
        v.push(trn("tiles.apps", apps, &[]));
    }
    if settings > 0 {
        v.push(trn("tiles.settings", settings, &[]));
    }
    if look {
        v.push(tr("p6.with_look").to_string());
    }
    v.join(" · ")
}

fn counted(ctx: &Ctx, p: &Profile) -> String {
    let mut apps: std::collections::BTreeSet<String> = p.apps.iter().cloned().collect();
    for id in &p.presets {
        apps.extend(ctx.cat.preset_apps(id).unwrap_or_default());
    }
    holds(apps.len(), p.tweaks.len(), p.look.is_some())
}

/// The sign of a setup or a pack: three of its apps; one that only sets something keeps the sign.
/// Both take the same room, so the names stand under each other.
pub(super) fn faces<'a>(ctx: &Ctx, apps: impl Iterator<Item = &'a String>, glyph: &'static str) -> Sign {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("k-tile");
    let of: Vec<_> = apps.filter_map(|id| ctx.cat.app(id)).take(3).collect();
    let size = crate::theme::rem(1.45);
    if of.is_empty() {
        let g = crate::glyph::Glyph::new(glyph, 20);
        g.set_hexpand(true);
        g.set_halign(gtk::Align::Center);
        b.append(&g);
    } else {
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, crate::theme::rem(0.2));
        inner.set_hexpand(true);
        inner.set_halign(gtk::Align::Center);
        of.iter().for_each(|a| inner.append(&crate::widgets::app_icon_soon(a, ctx.cat.stand_in(a), size)));
        b.append(&inner);
    }
    b.set_size_request(crate::theme::rem(5.6), -1);
    Sign::Pic(b.upcast())
}

/// The apps people know a ready setup by.
fn known_by(id: &str) -> &'static [&'static str] {
    match id {
        "andalus" => &["brave", "ghostty", "discord"],
        "gamer" => &["steam", "heroic", "lutris"],
        _ => &[],
    }
}

/// The ready ones, the complete one first: (id, name, what it is). The record of the PC this was
/// made on says nothing to anybody else; the command line still has it.
const READY: [(&str, &str, &str); 3] = [("andalus", "ut.s_andalus", "ut.s_andalus_d"), ("gamer", "ut.s_gamer", "ut.s_gamer_d"), ("minimal", "ut.s_minimal", "ut.s_minimal_d")];

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let s = status(st);
    s.say(tr("ut.s_title"), tr("kit.reading"));
    let p = page(st, &s);

    let own = gtk::Box::new(gtk::Orientation::Vertical, 0);
    p.wide(&own);
    let widget = p.widget();
    let make = st.take_at().as_deref() == Some("pack");
    st.fill_when_ready(&own, move |st, ctx, _| {
        let (w, s2, c2) = (Rc::downgrade(st), Rc::downgrade(&s), ctx.clone());
        st.spawn(async move {
            let (look, sys, cat, tw) = (c2.look.clone(), c2.sys.clone(), c2.cat.clone(), c2.tweaks.clone());
            let (states, installed) = (c2.states.borrow().clone(), c2.installed.clone());
            let mine = engine::bg(move || engine::export_from(&cat, &tw, &states, &installed, &engine::look_now(&look, &tw, &sys))).await;
            if let (Some(_), Some(s)) = (w.upgrade(), s2.upgrade()) {
                let n = holds(mine.apps.len(), mine.tweaks.len(), false);
                s.say(tr("ut.s_title"), &if n.is_empty() { tr("ut.s_empty").to_string() } else { trf("ut.s_holds", &[&n]) });
            }
        });
        p.clear();

        let g = group(tr("ut.s_mine"), "");
        let acts = gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).column_spacing(10).row_spacing(8).max_children_per_line(2).halign(gtk::Align::Start).build();
        type Way = fn(&Rc<Studio>, &Rc<Ctx>);
        for (b, f) in [(main_button(tr("ut.s_save")), export as Way), (button(tr("ut.s_open")), import as Way)] {
            let (w, c) = (Rc::downgrade(st), ctx.clone());
            b.connect_clicked(move |_| {
                if let Some(st) = w.upgrade() {
                    f(&st, &c);
                }
            });
            acts.append(&b);
        }
        let mut x = acts.first_child();
        while let Some(c) = x {
            // (Tab goes to the buttons, not to the places they stand in)
            c.set_focusable(false);
            x = c.next_sibling();
        }
        g.add_free(&acts);
        g.add(&Row::new(Sign::Glyph("info"), tr("ut.s_not"), tr("ut.s_not_d")));
        let r = Row::new(Sign::Glyph("ssd"), tr("ut.s_backup"), "");
        let w = Rc::downgrade(st);
        r.leads(move || {
            if let Some(st) = w.upgrade() {
                st.go("safety");
            }
        });
        g.add(&r);
        p.put(&g.root);

        let g = group(tr("ut.s_ready"), tr("ut.s_ready_d"));
        let line = |sign: Sign, name: String, what: String, p: Profile| {
            let r = Row::new(sign, &name, &what);
            let w = Rc::downgrade(st);
            r.leads(move || {
                if let Some(st) = w.upgrade() {
                    st.review(p.clone(), name.clone());
                }
            });
            r
        };
        let all = Profile::builtin();
        for (id, name, what) in READY {
            if let Some((_, p)) = all.iter().find(|x| x.0 == id) {
                let apps: Vec<String> = known_by(id).iter().map(|a| a.to_string()).collect();
                g.add(&line(faces(ctx, apps.iter(), "tune"), tr(name).into(), format!("{}\n{}", tr(what), counted(ctx, p)), p.clone()));
            }
        }
        if let Some(l) = crate::config::last_profile() {
            g.add(&line(faces(ctx, l.apps.iter(), "clock"), tr("prof.last").to_string(), counted(ctx, &l), l));
        }
        packs::shelf(st, ctx, &g);
        p.put(&g.root);
        arrive(st, &p);
        if make {
            packs::make(st, ctx);
        }
    });
    widget
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ready_ones_are_there_and_nobodys_own_pc_is_shown() {
        let all = Profile::builtin();
        for (id, name, _) in READY {
            assert!(all.iter().any(|x| x.0 == id), "{id}");
            assert!(!tr(name).is_empty());
            let cat = andalus_core::catalog::Catalog::load().unwrap();
            assert!(known_by(id).iter().all(|a| cat.app(a).is_some()), "{id}");
        }
        // (a new one in data/profiles is either shown or left out on purpose)
        assert_eq!(all.iter().filter(|x| x.0 != "reference").count(), READY.len());
    }
}
