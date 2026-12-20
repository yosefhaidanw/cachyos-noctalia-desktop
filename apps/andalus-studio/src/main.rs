//! andalus-studio — the Andalus Studio setup wizard and control center (GTK4 + libadwaita).
//!
//!   andalus-studio                         the wizard on first run, the control center afterwards
//!   andalus-studio --page <name>           open on a page: welcome preflight drivers gaming apps
//!                                          system desktop review apply done | dashboard
//!                                          center-apps tweaks history profiles
//!   andalus-studio --lang en|ar            language for this run (the saved choice is unchanged)
//!   andalus-studio --preset <id>           preselect a catalog preset in the wizard (repeatable)
//!   andalus-studio --screenshot <file.png> render the window to a PNG once it is idle, then quit
//!   andalus-studio --size <W>x<H>          window size
//!
//! ANDALUS_STUDIO_FAKE_APPLY=1 makes the Apply page play a simulated event stream instead of
//! calling pkexec, paru or the user steps (`=fail` also simulates one failing step).
mod apply_view;
mod choices;
mod config;
mod engine;
mod i18n;
mod pages;
mod runner;
mod shot;
mod strings;
mod studio;
mod widgets;

use gtk::{gio, glib, prelude::*};

#[derive(Debug, Clone, Default)]
pub struct Args {
    pub page: Option<String>,
    pub screenshot: Option<String>,
    pub lang: Option<String>,
    pub presets: Vec<String>,
    pub size: Option<(i32, i32)>,
}

const PAGES: &[&str] = &[
    "welcome", "preflight", "drivers", "gaming", "apps", "system", "desktop", "review", "apply", "done", "dashboard", "center-apps", "tweaks", "history", "profiles",
];

fn help() -> String {
    include_str!("main.rs").lines().take_while(|l| l.starts_with("//!")).map(|l| l.trim_start_matches("//!").trim_start_matches(' ')).collect::<Vec<_>>().join("\n")
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        let mut val = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match x.as_str() {
            "--page" => {
                let p = val("--page")?;
                if !PAGES.contains(&p.as_str()) {
                    return Err(format!("unknown page '{p}' (one of: {})", PAGES.join(" ")));
                }
                a.page = Some(p);
            }
            "--screenshot" => a.screenshot = Some(val("--screenshot")?),
            "--lang" => {
                let l = val("--lang")?;
                if l != "en" && l != "ar" {
                    return Err("--lang is en or ar".into());
                }
                a.lang = Some(l);
            }
            "--preset" => a.presets.push(val("--preset")?),
            "--size" => {
                let s = val("--size")?;
                let (w, h) = s.split_once('x').ok_or("--size is <W>x<H>")?;
                a.size = Some((w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?));
            }
            "-h" | "--help" => {
                println!("{}", help());
                return Ok(None);
            }
            other => return Err(format!("unknown argument '{other}' (see --help)")),
        }
    }
    Ok(Some(a))
}

fn main() -> glib::ExitCode {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return glib::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("andalus-studio: {e}");
            return glib::ExitCode::FAILURE;
        }
    };
    let mut flags = gio::ApplicationFlags::empty();
    if args.screenshot.is_some() || args.page.is_some() {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    // the bundled symbolic icons (data/icons, compiled by build.rs)
    match gio::Resource::from_data(&glib::Bytes::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/icons.gresource")))) {
        Ok(r) => gio::resources_register(&r),
        Err(e) => eprintln!("andalus-studio: icons: {e}"),
    }
    let app = adw::Application::builder().application_id(studio::APP_ID).flags(flags).build();
    app.connect_startup(|_| widgets::load_css());
    app.connect_activate(move |app| studio::activate(app, args.clone()));
    // our own arguments are parsed above; GApplication only gets the program name
    app.run_with_args(&[std::env::args().next().unwrap_or_else(|| "andalus-studio".into())])
}
