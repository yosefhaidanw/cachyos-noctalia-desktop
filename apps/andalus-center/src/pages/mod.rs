//! The pages of the wizard and of the control center.
use crate::i18n::tr;
use crate::studio::Studio;
use adw::prelude::*;
use std::rc::Rc;

pub mod andalus;
pub mod apps;
pub mod center;
pub mod dashboard;
pub(crate) mod dashinfo;
pub mod desktop;
pub mod done;
pub mod drivers;
pub mod eac;
pub mod eac_run;
pub mod games;
pub mod gaming;
pub mod home;
pub mod launch;
pub mod machine;
pub mod part;
pub mod perf;
pub mod look;
pub mod looks;
pub mod preflight;
pub mod review;
pub mod sensors;
pub mod settings;
pub mod shop;
pub mod system;
pub mod trouble;
pub mod ttests;
pub mod tweakrow;
pub mod tweaks;
pub mod welcome;

pub fn build(st: &Rc<Studio>, page: &str) -> gtk::Widget {
    match page {
        "welcome" => welcome::build(st),
        "preflight" => preflight::build(st),
        "drivers" => drivers::build(st),
        "gaming" => gaming::build(st),
        "apps" => apps::wizard(st),
        "system" => system::build(st),
        "look" => look::wizard(st),
        "desktop" => desktop::build(st),
        "review" => review::build(st),
        "apply" => crate::apply_view::page(st),
        "done" => done::build(st),
        "status" => dashboard::build(st),
        "center-apps" => shop::build(st),
        "tweaks" => tweaks::build(st),
        "center-look" => looks::build(st),
        "history" => center::history(st),
        "profiles" => center::profiles(st),
        "eac" => eac::build(st),
        "troubleshoot" => trouble::build(st),
        "launch" => launch::build(st),
        "sensors" => sensors::build(st),
        "games" => games::build(st),
        "settings" => settings::build(st),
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
    tv.add_top_bar(&adw::HeaderBar::new());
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
    d.present(Some(&st.win));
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
    d.present(Some(&st.win));
}
