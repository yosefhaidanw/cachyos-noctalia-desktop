//! Packs on the page of setups (docs/17-packs.md): those of the community, one that came as a file,
//! and making one's own. Choosing one leads to the same review as every other change.
use super::home::short;
use crate::engine::{self, Ctx};
use crate::i18n::{lang, tr, trf, trn};
use crate::kit::{quiet_button, small_button, Group, Row};
use crate::studio::Studio;
use crate::theme;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::pack::{self, Known, Pack};
use gtk::{gio, glib};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

fn known(ctx: &Ctx) -> Known<'_> {
    Known { cat: &ctx.cat, tweaks: &ctx.tweaks, look: &ctx.look }
}

/// See first what it would change here. What it names and we do not know is said.
fn review(st: &Rc<Studio>, p: &Pack) {
    st.review(p.profile(), trf("pk.sign", &[&p.name_in(lang())]));
    if p.skipped > 0 {
        st.toast(&trn("pk.skipped", p.skipped, &[]));
    }
}

fn fill(st: &Rc<Studio>, ctx: &Rc<Ctx>, list: &gtk::Box) {
    widgets::clear(list);
    for p in pack::community(&known(ctx)) {
        // (a name of the other direction would turn round the number that follows it)
        let by = (!p.by.is_empty()).then(|| trf("pk.by", &[&format!("\u{2068}{}\u{2069}", p.by)]));
        let what: Vec<String> = [Some(super::setups::holds(p.apps.len(), 0, !p.look.is_empty())), by].into_iter().flatten().filter(|x| !x.is_empty()).collect();
        let r = Row::new(super::setups::faces(ctx, p.apps.iter(), "look"), p.name_in(lang()), &format!("{}\n{}", p.about_in(lang()), what.join(" · ")));
        let w = Rc::downgrade(st);
        r.leads(move || {
            if let Some(st) = w.upgrade() {
                review(&st, &p);
            }
        });
        list.append(&r);
    }
}

/// The community's packs, folded under the ready setups: who comes for a setup is not stopped by them.
pub(super) fn shelf(st: &Rc<Studio>, ctx: &Rc<Ctx>, g: &Group) {
    theme::sheet(include_str!("../packs.css"), 16);
    let f = g.fold(tr("ut.s_packs"), &trn("ut.s_packs_n", pack::community(&known(ctx)).len(), &[]));
    f.add(&label(tr("pk.safe"), &["k-what"]));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    fill(st, ctx, &list);
    f.add(&list);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let own = small_button(tr("ut.s_make"));
    let more = quiet_button(tr("pk.fetch"));
    more.set_tooltip_text(Some(tr("pk.fetch_tip")));
    line.append(&own);
    line.append(&more);
    f.add(&line);
    let (w, c) = (Rc::downgrade(st), ctx.clone());
    own.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            make(&st, &c);
        }
    });
    let (w, ctx, s, row) = (Rc::downgrade(st), ctx.clone(), list.downgrade(), Rc::new(f));
    more.connect_clicked(move |b| {
        let Some(st) = w.upgrade() else { return };
        b.set_sensitive(false);
        let (st2, ctx, s, b, row) = (st.clone(), ctx.clone(), s.clone(), b.downgrade(), row.clone());
        st.spawn(async move {
            let (cat, tweaks, look) = (ctx.cat.clone(), ctx.tweaks.clone(), ctx.look.clone());
            let r = engine::bg(move || pack::fetch(&Known { cat: &cat, tweaks: &tweaks, look: &look })).await;
            if let Some(b) = b.upgrade() {
                b.set_sensitive(true);
            }
            match r {
                Ok(n) => {
                    if let Some(s) = s.upgrade() {
                        fill(&st2, &ctx, &s);
                        row.says(&trn("ut.s_packs_n", pack::community(&known(&ctx)).len(), &[]));
                    }
                    st2.toast(&if n == 0 { tr("pk.none_new").to_string() } else { trn("pk.new", n, &[]) });
                }
                Err(e) => {
                    eprintln!("andalus-center: packs: {e}");
                    st2.toast(tr("pk.fetch_failed"));
                }
            }
        });
    });
}

/// A file that says it holds packs was opened.
pub(super) fn arrived(st: &Rc<Studio>, ctx: &Ctx, text: &str) {
    match pack::parse(text, "", &known(ctx)) {
        Ok(v) => match v.first() {
            Some(p) => {
                review(st, p);
                if v.len() > 1 {
                    st.toast(tr("pk.several"));
                }
            }
            None => st.toast(tr("pk.empty")),
        },
        Err(e) => st.toast(&trf("pk.bad", &[&e.trim_start_matches(": ")])),
    }
}

/// Choose what goes into a pack of one's own, and save it. Nothing is ticked beforehand: it holds
/// only what one chose to give away.
pub(super) fn make(st: &Rc<Studio>, ctx: &Rc<Ctx>) {
    let d = adw::Dialog::builder().title(tr("pk.dialog")).content_width(theme::rem(32.0)).content_height(theme::rem(42.0)).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&widgets::header(&d));
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("pk-box");
    let words = widgets::boxed_list();
    let entry = |title: &'static str, most: usize| {
        let e = adw::EntryRow::builder().title(tr(title)).max_length(most as i32).build();
        words.append(&e);
        e
    };
    let (name, about, by) = (entry("pk.f_name", pack::NAME), entry("pk.f_about", pack::ABOUT), entry("pk.f_by", pack::BY));
    b.append(&words);
    let look = gtk::CheckButton::builder().label(tr("pk.look")).build();
    look.add_css_class("pk-look");
    b.append(&look);

    let find = gtk::SearchEntry::builder().placeholder_text(tr("pk.find")).build();
    find.add_css_class("find-entry");
    b.append(&find);
    let list = gtk::ListBox::new();
    list.add_css_class("find-list");
    list.add_css_class("pk-apps");
    list.set_selection_mode(gtk::SelectionMode::None);
    b.append(&gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&list).build());

    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    foot.add_css_class("pk-foot");
    let said = short("", "group-note");
    said.set_hexpand(true);
    foot.append(&said);
    let save = gtk::Button::with_label(tr("pk.save"));
    save.add_css_class("basket-go");
    foot.append(&save);
    b.append(&foot);

    let chosen: Rc<RefCell<BTreeSet<String>>> = Rc::default();
    let sync = {
        let (dlg, texts) = (d.downgrade(), [name.downgrade(), about.downgrade(), by.downgrade()]);
        let (chosen, name, look, save, said) = (chosen.clone(), name.downgrade(), look.downgrade(), save.downgrade(), said.downgrade());
        Rc::new(move || {
            let (Some(name), Some(look), Some(save), Some(said)) = (name.upgrade(), look.upgrade(), save.upgrade(), said.upgrade()) else { return };
            let n = chosen.borrow().len();
            // (from now on a press beside it would lose something)
            if let Some(d) = dlg.upgrade() {
                let work = n > 0 || look.is_active() || texts.iter().filter_map(|e| e.upgrade()).any(|e| !e.text().trim().is_empty());
                if work { d.add_css_class(widgets::TYPED) } else { d.remove_css_class(widgets::TYPED) }
            }
            let (some, full) = (n > 0 || look.is_active(), n > pack::APPS);
            let text = if full {
                trf("pk.full", &[&pack::APPS])
            } else if !some {
                tr("pk.need_some").into()
            } else if name.text().trim().is_empty() {
                tr("pk.need_name").into()
            } else {
                let look = look.is_active().then(|| tr("p6.with_look").to_string());
                (n > 0).then(|| trn("tiles.apps", n, &[])).into_iter().chain(look).collect::<Vec<_>>().join(" · ")
            };
            said.set_label(&text);
            save.set_sensitive(some && !full && !name.text().trim().is_empty());
        })
    };
    let mut apps: Vec<(String, String)> = ctx.cat.apps.iter().filter(|a| ctx.installed.contains_key(&a.id)).map(|a| (a.name_in(lang()).to_string(), a.id.clone())).collect();
    apps.sort_by_key(|a| a.0.to_lowercase());
    for (title, id) in &apps {
        let Some(a) = ctx.cat.app(id) else { continue };
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let pic = widgets::app_icon(a, 26);
        pic.add_css_class("pk-pic");
        pic.set_size_request(26, 26);
        pic.set_valign(gtk::Align::Center);
        r.append(&pic);
        let l = short(title, "find-title");
        l.set_hexpand(true);
        r.append(&l);
        let c = gtk::CheckButton::new();
        c.set_valign(gtk::Align::Center);
        c.update_property(&[gtk::accessible::Property::Label(title)]);
        let (chosen, sync, id) = (chosen.clone(), sync.clone(), id.clone());
        c.connect_toggled(move |c| {
            if c.is_active() {
                chosen.borrow_mut().insert(id.clone());
            } else {
                chosen.borrow_mut().remove(&id);
            }
            sync();
        });
        r.append(&c);
        // (the whole line ticks it)
        let row = gtk::ListBoxRow::builder().child(&r).activatable(true).build();
        row.set_focusable(false);
        list.append(&row);
    }
    list.connect_row_activated(|_, r| {
        if let Some(c) = r.child().and_then(|b| b.last_child()).and_downcast::<gtk::CheckButton>() {
            c.set_active(!c.is_active());
        }
    });
    let e = find.downgrade();
    list.set_filter_func(move |r| {
        let text = e.upgrade().map(|e| crate::find::plain(e.text().trim())).unwrap_or_default();
        usize::try_from(r.index()).ok().and_then(|i| apps.get(i)).is_some_and(|(n, id)| crate::find::plain(n).contains(&text) || id.contains(&text))
    });
    let l = list.downgrade();
    find.connect_search_changed(move |_| {
        if let Some(l) = l.upgrade() {
            l.invalidate_filter();
        }
    });
    for e in [&name, &about, &by] {
        let s = sync.clone();
        e.connect_changed(move |_| s());
    }
    let s = sync.clone();
    look.connect_toggled(move |_| s());
    sync();

    let (w, ctx, dlg) = (Rc::downgrade(st), ctx.clone(), d.downgrade());
    save.connect_clicked(move |b| {
        let (Some(st), Some(d)) = (w.upgrade(), dlg.upgrade()) else { return };
        // (what is installed as the catalog has it, not as it was ticked)
        let on = chosen.borrow();
        let p = Pack {
            name: name.text().into(),
            about: about.text().into(),
            by: by.text().into(),
            apps: ctx.cat.apps.iter().map(|a| a.id.clone()).filter(|a| on.contains(a)).collect(),
            ..Default::default()
        };
        b.set_sensitive(false);
        let (with_look, st2, ctx, b) = (look.is_active(), st.clone(), ctx.clone(), b.downgrade());
        st.spawn(async move {
            keep(&st2, &ctx, &d, p, with_look).await;
            if let Some(b) = b.upgrade() {
                b.set_sensitive(true);
            }
        });
    });
    tv.set_content(Some(&b));
    d.set_child(Some(&tv));
    d.set_focus(Some(&words.first_child().unwrap_or_else(|| words.clone().upcast())));
    d.present(Some(&st.host));
}

/// Read the look if it goes along, ask where to, write it. The dialog closes when it is saved.
async fn keep(st: &Rc<Studio>, ctx: &Rc<Ctx>, d: &adw::Dialog, mut p: Pack, with_look: bool) {
    let name = p.file_name();
    if with_look {
        let (cat, tweaks, look, sys) = (ctx.cat.clone(), ctx.tweaks.clone(), ctx.look.clone(), ctx.sys.clone());
        p.look = engine::bg(move || Pack::look_now(&Known { cat: &cat, tweaks: &tweaks, look: &look }, &sys)).await;
        if p.look.is_empty() {
            st.toast(tr("pk.no_look"));
            return;
        }
    }
    let text = match p.file(&known(ctx)) {
        Ok(t) => t,
        Err(e) => return st.toast(&e),
    };
    let f = gtk::FileFilter::new();
    f.add_pattern("*.toml");
    f.set_name(Some(tr("pk.filter")));
    let fl = gio::ListStore::new::<gtk::FileFilter>();
    fl.append(&f);
    let ask = gtk::FileDialog::builder().title(tr("pk.dialog")).initial_name(name).initial_folder(&gio::File::for_path(super::done::documents_dir())).filters(&fl).modal(true).build();
    let Ok(file) = ask.save_future(Some(&st.win)).await else { return };
    let Some(path) = file.path() else { return };
    match glib::file_set_contents(&path, text.as_bytes()) {
        Ok(()) => {
            d.close();
            super::done::saved_dialog(st, &file, &path, "pk.saved", "pk.saved_d", Some(("pk.offer", pack::OFFER)));
        }
        Err(e) => st.toast(&e.to_string()),
    }
}
