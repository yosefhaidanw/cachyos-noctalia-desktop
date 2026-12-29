//! andalus-center — the Andalus Center setup wizard and control center (GTK4 + libadwaita).
//!
//!   andalus-center                         the wizard on first run, the control center afterwards
//!   andalus-center --page <name>           open on a page: welcome everyday uses look comfort
//!                                          review apply done | dashboard
//!                                          center-apps tweaks center-look history profiles eac
//!                                          windows troubleshoot launch sensors perf games devices settings status startup space
//!                                          updates safety
//!                                          part-cpu part-gpu part-ram part-disk part-fans part-battery
//!   andalus-center --lang en|ar            language for this run (the saved choice is unchanged)
//!   andalus-center --preset <id>           preselect a catalog preset in the wizard (repeatable)
//!   andalus-center --screenshot <file.png> render the window to a PNG once it is idle, then quit
//!   andalus-center --size <W>x<H>          window size
//!   andalus-center --render-previews <dir> write the look previews of what is installed here as
//!                                          WebP (scripts/render-look-previews.sh, in a VM)
//!   andalus-center --eac-state             print what the Easy Anti-Cheat guide reads on this PC
//!                                          (JSON), then quit
//!   andalus-center --screens-back <run>    put the screens back as they were before that change, when
//!                                          nobody has said yes to it (run by a timer, see screenguard)
//!
//! ANDALUS_CENTER_FAKE_UNMET=<look options> makes the Done page of such a simulated run check these.
//! ANDALUS_CENTER_FAKE_APPLY=1 makes the Apply page play a simulated event stream instead of
//! calling pkexec, paru or the user steps; the value may also contain `fail` (one step fails),
//! `slow` (about real-world pacing) and `aur` (adds an AUR step), e.g. `slow-aur-fail`.
//! ANDALUS_CENTER_SHOT_AT=<ms> takes the --screenshot at that moment (mid-run);
//! ANDALUS_CENTER_SHOT_SCROLL=<px> scrolls the page down first.
//! ANDALUS_CENTER_SHOT_PRESS=review (the bar's button) or find:<text> (a search; open:<text> also presses
//! Enter on its first result) comes before it.
//! ANDALUS_CENTER_TOUR=<json> stands in for the answers given in the setup (tour.rs, `Tour`).
//! ANDALUS_CENTER_SHOT_SCALE=2 gives the picture twice the pixels.
//! ANDALUS_CENTER_OPEN=<id> opens that category of the Apps page / group of the Tweaks page;
//! ANDALUS_CENTER_DETAILS=<tweak id> opens that tweak's Details on the Tweaks and System pages
//! (<app or launcher id>: on the Apps page);
//! ANDALUS_CENTER_LOOK_EXPAND=<group,…> opens those groups of the Look page (screenshots);
//! ANDALUS_CENTER_WALL=<file> stands for the person's wallpaper (pictures never show the real one);
//! ANDALUS_CENTER_LOOK=<preset>[,<option>…] chooses them on the Look step (screenshots, tests).
//! ANDALUS_CENTER_DECORATION_LAYOUT=<layout> stands in for the desktop's gtk-decoration-layout for
//! this run, e.g. "close,minimize,maximize:".
//! ANDALUS_CENTER_FONT_RENDERING=automatic keeps GTK's automatic font rendering (it cuts the top
//! off some letters; the default is "manual", docs/14 §13.10).
//! ANDALUS_CENTER_TS_RUN=<tool,…|all> runs those Troubleshoot checks when the page opens (with
//! ANDALUS_CENTER_OPEN=<area>); ANDALUS_CENTER_TS_CONFIRM=<tool>/<action> then opens that fix's
//! confirmation (screenshots); ANDALUS_CENTER_DETAILS=<tool> opens that tool's Details.
//! ANDALUS_CENTER_TS_FAKE=<dir> runs no Troubleshoot script: every tool fits and a check prints
//! <dir>/<tool>.txt (ANDALUS_CENTER_TS_FAKE_SLOW=<ms>: each run takes that long).
//! ANDALUS_CENTER_TT_FAKE=1 runs the Troubleshoot tests on canned devices and results (no program,
//! no device, no sound); ANDALUS_CENTER_TT_RUN=<test,…|all> starts those tests when the area opens.
//! ANDALUS_CENTER_WIN_DISKS=<lsblk's JSON> stands in for this PC's disks on the page "windows"
//! (ANDALUS_CENTER_WIN_OPEN=<folder>: an opened disk; ANDALUS_CENTER_WIN_PRESS=1 presses its button);
//! ANDALUS_CENTER_AC_TABLE=<file> for the download of the anti-cheat table (ANDALUS_CENTER_AC_PRESS=1
//! presses that button); ANDALUS_CENTER_TYPED=<text> is typed into the page's search field.
//! ANDALUS_PHONE_ROOT=<folder> stands in for this PC's network and firewall on the page "phone"
//! (crates/andalus-core/src/phone.rs says what lies in it); ANDALUS_CENTER_OPEN=<send|together|lost>
//! opens that part, ANDALUS_CENTER_PHONE_PRESS=<n> presses the button of its line n (from 0). KDE
//! Connect is asked on the session's bus: a private one in a test.
//! ANDALUS_UPDATES_ROOT=<folder> stands in for this PC on the pages "updates" and "safety"
//! (crates/andalus-core/src/updates.rs, safetynet.rs say what lies in it);
//! ANDALUS_CENTER_UPD_STATE=none|never|old|done|restart|busy|bad: that state of "updates".
//! ANDALUS_CENTER_UPD_PRESS=1 presses Check when "updates" opens (=files: the settings files).
//! ANDALUS_CENTER_EAC_STATE=<file.json> renders the Easy Anti-Cheat guide from a saved
//! `--eac-state` instead of this PC (screenshots of other machines' states).
//! ANDALUS_CENTER_REPORT=<file> stands in for the report for help and shows it at once ("wait": it is
//! being made for ever).
//! ANDALUS_CENTER_APPS=1 shows made-up programs on the page Speed; closing one of them closes nothing.
//! ANDALUS_CENTER_SPACE_SAMPLE=1 shows made-up sizes on the page Storage.
//! ANDALUS_CENTER_SPACE_RUN=1 presses "Count now" when the page "space" opens, =stop also "Stop" soon
//! after; ANDALUS_SPACE_SLOW=<ms> makes the count wait that long at every folder.
//! ANDALUS_KIT=<rows|choose|things|states|page>: the page "kit" shows the parts all pages are made of (kit.rs).
//! ANDALUS_SCREENS_FAKE=<file.json> (a saved `kscreen-doctor -j`) stands in for the screens on the
//! Devices page; no program is started. ANDALUS_CENTER_SCREENS_TRY=<right|left|mirror|game> presses
//! that setup when the page opens, ANDALUS_CENTER_ASK_SHOT=<file.png> saves the question that follows.
mod apply_view;
mod apps_now;
// (the page Bluetooth comes next)
#[cfg_attr(not(test), allow(dead_code))]
mod bluez;
mod basins;
mod changes;
mod choices;
mod column;
mod config;
mod court;
mod disks;
mod desktop;
// (the page Sound comes next)
#[cfg_attr(not(test), allow(dead_code))]
mod dial;
mod engine;
mod find;
mod frame;
// (Home's doors use it)
#[allow(dead_code)]
mod glance;
mod glyph;
#[allow(dead_code)]
mod handset;
mod i18n;
// (its new parts are for the page "Phone" that is built next)
#[allow(dead_code)]
mod kdeconnect;
mod kdepages;
mod kit;
#[allow(dead_code)] // (for the pages of Devices that are being built anew)
mod keymap;
mod leaf;
mod lookdata;
mod measure;
mod mem;
mod order;
mod pages;
mod mock;
mod gone;
mod now;
mod mode;
// (the page "Internet" that uses it is built next)
#[allow(dead_code)]
mod nm;
mod pic;
mod power;
mod preview;
mod rail;
mod relight;
mod render;
mod restart;
#[allow(dead_code)]
mod remote;
mod runner;
mod shelf;
mod shot;
mod sky;
mod stage;
mod strings;
mod strings_more;
mod studio;
mod swell;
mod suggest;
mod suncheck;
mod steps;
mod sunset;
mod theme;
mod udisks;
mod tour;
mod visual;
mod widgets;
#[allow(dead_code)] // (the page "Get apps" shows them: not built yet)
mod wishes;

use gtk::{gio, glib, prelude::*};

#[derive(Debug, Clone, Default)]
pub struct Args {
    pub page: Option<String>,
    pub screenshot: Option<String>,
    pub lang: Option<String>,
    pub presets: Vec<String>,
    pub size: Option<(i32, i32)>,
    /// --render-previews <dir>
    pub render: Option<String>,
}

const PAGES: &[&str] = &[
    "welcome", "everyday", "uses", "look", "comfort", "review", "apply", "done", "dashboard", "center-apps", "tweaks", "keyboard", "center-look", "thing", "map", "history", "profiles", "eac", "windows", "phone", "troubleshoot", "report", "sensors", "perf", "games", "devices", "settings", "kit", "status", "updates", "safety", "startup", "space", "part-cpu", "part-gpu", "part-ram", "part-disk", "part-fans", "part-battery", "kit",
    "welcome", "everyday", "uses", "look", "comfort", "review", "apply", "done", "dashboard", "center-apps", "tweaks", "keyboard", "center-look", "thing", "map", "history", "profiles", "eac", "windows", "phone", "troubleshoot", "report", "sensors", "perf", "games", "devices", "settings", "status", "updates", "safety", "startup", "space", "part-cpu", "part-gpu", "part-ram", "part-disk", "part-fans", "part-battery", "measures",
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
            "--render-previews" => a.render = Some(val("--render-previews")?),
            "--size" => {
                let s = val("--size")?;
                let (w, h) = s.split_once('x').ok_or("--size is <W>x<H>")?;
                a.size = Some((w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?));
            }
            "--eac-state" => {
                pages::eac::print_state();
                return Ok(None);
            }
            andalus_core::screenguard::FLAG => {
                andalus_core::screenguard::from_timer(&val(x.as_str())?)?;
                return Ok(None);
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
    mem::tune();
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return glib::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("andalus-center: {e}");
            return glib::ExitCode::FAILURE;
        }
    };
    // (a test run or a build's data may name files relative to its folder)
    let relative = std::env::var_os("ANDALUS_DATA").is_some_and(|d| std::path::Path::new(&d).is_relative());
    andalus_core::data::settle_folder(args.screenshot.is_none() && args.render.is_none() && !relative);
    let mut flags = gio::ApplicationFlags::empty();
    if args.screenshot.is_some() || args.page.is_some() || args.render.is_some() {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    // the bundled symbolic icons (data/icons, compiled by build.rs)
    match gio::Resource::from_data(&glib::Bytes::from_static(include_bytes!(concat!(env!("OUT_DIR"), "/icons.gresource")))) {
        Ok(r) => gio::resources_register(&r),
        Err(e) => eprintln!("andalus-center: icons: {e}"),
    }
    let app = adw::Application::builder().application_id(studio::APP_ID).flags(flags).build();
    // the primary instance only (a second launch just raises the open window): read the system
    // while GTK builds the window
    let early = args.render.is_none();
    app.connect_startup(move |_| {
        if early {
            engine::load_early();
        }
        widgets::load_css();
        kit::load_css();
        visual::load_css();
        changes::load_css();
        pages::tour::load_css();
        pages::trouble::load_css();
        pages::devices::load_css();
        pages::startup::load_css();
        pages::space::load_css();
        pages::phone::load_css();
    });
    app.connect_shutdown(|_| pages::updates::close());
    app.connect_activate(move |app| match args.render.clone() {
        Some(dir) => render::run(app, dir),
        None => studio::activate(app, args.clone()),
    });
    // our own arguments are parsed above; GApplication only gets the program name
    app.run_with_args(&[std::env::args().next().unwrap_or_else(|| "andalus-center".into())])
}
