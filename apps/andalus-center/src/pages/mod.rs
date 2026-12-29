//! The pages of the wizard and of the control center.
use crate::i18n::tr;
use crate::studio::Studio;
use adw::prelude::*;
use std::rc::Rc;

pub mod ask;
#[allow(dead_code)] // (for the pages of Devices that are being built anew)
pub mod canvas;
pub mod backups;
pub mod center;
pub mod cover;
pub mod dashboard;
pub(crate) mod dashinfo;
pub mod devices;
pub mod did;
pub mod lately;
pub mod side;
pub mod done;
pub mod eac;
pub mod eac_run;
pub mod gamedetails;
pub mod gameknow;
pub mod gameready;
pub mod firewall;
pub mod games;
pub mod gear;
pub mod hand;
pub mod history;
pub mod home;
#[allow(dead_code)] // (for the pages of Devices that are being built anew)
pub mod key_row;
pub mod keyboard;
pub mod launch;
pub mod live;
pub mod library;
pub mod night;
pub mod machine;
mod lab;
pub mod online;
pub mod net;
mod packs;
#[allow(dead_code)] // (for the pages of Devices that are being built anew)
pub mod night_day;
pub mod part;
mod speed;
pub mod perf;
pub mod pointer;
pub mod look;
pub mod looks;
pub mod phone;
mod propwin;
pub mod report;
pub mod review;
pub mod safety;
#[allow(dead_code)] // (for the pages of Devices that are being built anew)
pub mod screen_head;
pub mod screens;
pub mod screens_ask;
pub mod sensors;
pub mod settings;
pub mod setups;
pub mod apps;
pub mod sleep;
pub mod blue;
pub mod printers;
pub mod sound;
pub mod space;
pub mod startup;
pub mod thing;
pub mod tour;
#[allow(dead_code)] // (for the pages of Devices that are being built anew)
pub mod try_it;
pub mod trouble;
pub mod ttests;
pub mod tweakrow;
pub mod tweaks;
pub mod updates;
pub mod welcome;
pub mod windows;

/// The heading of a page: a sentence, and a quieter one under it.
pub fn title(text: &str, sub: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("shelf-head");
    let t = crate::widgets::label(text, &["shelf-title"]);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    b.append(&t);
    if !sub.is_empty() {
        b.append(&crate::widgets::label(sub, &["shelf-sub"]));
    }
    b
}

/// c: the court with the page's one matter, r: a room beside it for what goes with it.
pub fn beside(w: crate::theme::Width) -> &'static crate::court::Plan {
    use crate::court::{Plan, Track::{Fr, Rem}};
    use crate::theme::Width;
    const S: Plan = Plan { cols: &[Fr(1.0), Rem(20.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const N: Plan = Plan { cols: &[Fr(1.0), Rem(25.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    const W: Plan = Plan { cols: &[Fr(1.0), Rem(32.0)], rows: &[Fr(1.0)], map: &[&["c", "r"]] };
    match w {
        Width::Small => &S,
        Width::Normal => &N,
        Width::Wide | Width::Widest => &W,
    }
}

/// How wide that court is in a window of this width: the light falls on it.
pub fn beside_court(window: i32) -> i32 {
    beside(crate::theme::width()).lit(window, crate::court::GAP)
}

/// Such a page: the heading and what is under it scroll in the court, the room stays where it is.
/// Returns the page, the court's box and the room.
pub fn court_and_room(head: &gtk::Box) -> (crate::court::Areas, gtk::Box, gtk::Box) {
    let page = crate::court::Areas::new(crate::court::GAP, beside);
    page.add_css_class("pg");
    let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
    c.add_css_class("court-list");
    c.append(head);
    page.put("c", &gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&c).build());
    let r = home::room();
    r.set_valign(gtk::Align::Start);
    (page, c, r)
}

/// A page whose rooms scroll together when the window is too low for them.
pub fn scrolls(page: &impl IsA<gtk::Widget>) -> gtk::Widget {
    page.add_css_class("pg");
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(page).build().upcast()
}

pub fn build(st: &Rc<Studio>, page: &str) -> gtk::Widget {
    match page {
        "welcome" => welcome::build(st),
        "everyday" => tour::jobs::build(st),
        "uses" => tour::uses::build(st),
        "look" => tour::facade::build(st),
        "comfort" => tour::comfort::build(st),
        "review" => review::build(st),
        "apply" => crate::apply_view::page(st),
        "done" => done::build(st),
        "status" => dashboard::build(st),
        "updates" => updates::build(st),
        "safety" => backups::build(st),
        "center-apps" if st.part.get().is_some_and(|p| p.id == "here") => apps::here::build(st),
        "center-apps" => apps::get::build(st),
        "tweaks" => tweaks::build(st),
        "center-look" => looks::build(st),
        "history" => history::build(st),
        "profiles" => setups::build(st),
        "eac" => online::build(st),
        "windows" => windows::build(st),
        "phone" => phone::build(st),
        "troubleshoot" => trouble::build(st),
        "report" => report::build(st),
        "sensors" => sensors::build(st),
        "measures" if crate::kit::on_show() => crate::measure::samples(st),
        "startup" => startup::build(st),
        "space" => space::build(st),
        "games" => games::build(st),
        "devices" => devices::build(st),
        crate::order::THING => thing::build(st),
        "map" => thing::map(st),
        "settings" => settings::build(st),
        "kit" if crate::kit::on_show() => crate::kit::show::build(st),
        p if machine::is_stage(p) => machine::build(st, p),
        _ => welcome::build(st),
    }
}

pub fn shortcuts_dialog(st: &Rc<Studio>) {
    let rtl = crate::i18n::is_arabic();
    let (fwd, bwd) = if rtl { ("Alt+←", "Alt+→") } else { ("Alt+→", "Alt+←") };
    let items: Vec<(String, &str)> = vec![
        (format!("{fwd}  ·  Ctrl+PgDn"), tr("keys.next")),
        (format!("{bwd}  ·  Ctrl+PgUp"), tr("keys.back")),
        ("Tab  ·  Shift+Tab".into(), tr("keys.tab")),
        ("Space  ·  Enter".into(), tr("keys.toggle")),
        ("Ctrl+K".into(), tr("keys.find")),
        ("Esc".into(), tr("keys.up")),
        ("Ctrl+F".into(), tr("keys.search")),
        ("Ctrl+1 … Ctrl+9  ·  Ctrl+0".into(), tr("keys.pages")),
        ("Ctrl+W  ·  Ctrl+Q".into(), tr("keys.close")),
    ];
    let d = adw::Dialog::builder().title(tr("menu.shortcuts")).content_width(460).build();
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&crate::widgets::header(&d));
    let g = adw::PreferencesGroup::new();
    for (k, what) in items {
        let r = crate::widgets::action_row(what, "");
        let l = gtk::Label::new(Some(&k));
        l.add_css_class("keycap");
        l.set_valign(gtk::Align::Center);
        r.add_suffix(&l);
        g.add(&r);
    }
    g.set_margin_top(12);
    g.set_margin_bottom(24);
    g.set_margin_start(24);
    g.set_margin_end(24);
    tv.set_content(Some(&g));
    d.set_child(Some(&tv));
    d.present(Some(&st.host));
}

pub fn about_dialog(st: &Rc<Studio>) {
    let d = adw::AboutDialog::builder()
        .application_name("Andalus Center")
        .application_icon("andalus-center")
        .version(env!("CARGO_PKG_VERSION"))
        .comments(tr("about.comments"))
        .license_type(gtk::License::MitX11)
        .developer_name("Andalus")
        .build();
    d.present(Some(&st.host));
}
