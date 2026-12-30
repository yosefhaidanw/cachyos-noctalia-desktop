//! Andalus Studio — slanted-card wallpaper carousel, desktop layouts and taskbar presets for
//! KDE Plasma + Noctalia. Internal id and binary: andalus-desktop (its 0.3 build was the binary andalus-studio; 0.4-0.5 showed the name "Andalus Desktop").
//!
//!   andalus-desktop [wallpapers|layouts|bars] open the overlay on that page (the same page again closes it)
//!   andalus-desktop widgets                   choose and arrange your own widgets ("Your pages")
//!   andalus-desktop page list | export <id> <file> [--without-texts] [--with-pictures] | import <file> [--add]
//!     your own pages as files to share; import only says what is in the file until --add
//!   andalus-desktop layout next|prev|set <id>|list|current
//!   andalus-desktop bar next|prev|set <id>|list|current|show [id]   (Noctalia taskbar presets)
//!   andalus-desktop wall set <path> | random [--filtered] | current   (animated transition)
//!   andalus-desktop bar tune position=left size=large …   the taskbar settings (--dry-run: show only)
//!   andalus-desktop screens                   the screens, and what each of them shows
//!     layout, bar and wall take --screen <name|number|main|all>: one screen only (default: all)
//!   andalus-desktop shortcuts [check|repair|claim]   the global shortcuts (Win+Alt+W/L/B/E)
//!   andalus-desktop trace [seconds]         browse while it records: a short report of how smooth it was
//!   andalus-desktop index                     build thumbnails + colour index now
//!   andalus-desktop --daemon                  start resident without showing (autostart)
//!   andalus-desktop --quit                    stop the resident instance
mod appmenu;
mod arrange;
mod others;
mod app;
mod audio;
mod carousel;
mod glassclock;
mod hijri;
mod i18n;
mod layouts;
mod look;
mod more;
mod mpris;
mod pace;
mod page;
mod library;
mod noctalia;
mod panels;
mod paths;
mod auto;
mod ayah;
mod bars;
mod battery;
mod card;
mod choices;
mod cities;
mod desk;
mod editmode;
mod ember;
mod edits;
mod feed;
mod fonts;
mod prayer;
mod preview;
mod procs;
mod screenpick;
mod screens;
mod settings;
mod share;
mod shortcuts;
mod slant;
mod stage;
mod sound;
mod sysstat;
mod todo;
mod trace;
mod transition;
mod visual;
mod widgets;

use std::path::PathBuf;
use std::process::ExitCode;

fn wall(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let scope = screens::take_scope(&mut args)?;
    let target = match args.first().map(String::as_str) {
        Some("set") => {
            let p = PathBuf::from(args.get(1).ok_or("usage: wall set <path>")?);
            if !p.exists() {
                return Err(format!("{} does not exist", p.display()));
            }
            p.canonicalize().unwrap_or(p)
        }
        Some("random") => app::random_wallpaper(args.iter().any(|a| a == "--filtered"))?,
        Some("current") => {
            let l = screens::list();
            let on = screens::of_scope(&scope, &l).into_iter().next().filter(|_| scope != screens::Scope::All);
            let p = on.and_then(|s| noctalia::wallpapers(&l).remove(&s.connector)).or_else(noctalia::current_wallpaper);
            println!("{}", p.unwrap_or_default());
            return Ok(());
        }
        _ => return Err("usage: wall set <path> | random [--filtered] | current   (--screen <name|all>)".into()),
    };
    println!("{}", target.display());
    // hand it to the resident instance (or become one briefly) so it gets a transition
    let mut fwd = vec!["--apply-wall".into(), target.to_string_lossy().into()];
    if let screens::Scope::One(id) = scope {
        fwd.extend(["--on".into(), id]);
    }
    app::run_with(fwd);
    Ok(())
}

/// Pixel buffers (thumbnails, backdrops, screen-size wallpapers) are allocated on worker threads.
/// glibc raises its mmap threshold after the first large free, so later buffers land in the
/// threads' arenas and fragment them: the resident instance grew by tens of MB per picker open
/// and `malloc_trim` could not give it back. A fixed threshold (setting it turns the dynamic
/// raise off) keeps every large buffer in its own mapping, returned to the system on free.
/// Measured over 6 open/close cycles: 62 → 120…331 MB anonymous memory before, flat 33 MB after.
/// Fixing the mmap threshold also fixes the trim threshold at 128 KiB, so a heap's free top was
/// handed back and faulted in again every frame of the sound bars (+2000 page faults/s); 4 MiB
/// keeps that at the default's rate with the same memory after close.
fn fixed_mmap_threshold() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: mallopt only changes the allocator's tuning; called before any other thread exists
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 4 * 1024 * 1024);
    }
}

fn main() -> ExitCode {
    andalus_core::data::settle_folder(false);
    fixed_mmap_threshold();
    procs::end_leftovers();
    let args: Vec<String> = std::env::args().skip(1).collect();
    paths::migrate_legacy();
    let res = match args.first().map(String::as_str) {
        Some("layout") => layouts::cli(&args[1..]),
        Some("bar") => bars::cli(&args[1..]),
        Some("wall") => wall(&args[1..]),
        Some("screens") => screens::cli(),
        Some("page") => share::cli(&args[1..]),
        Some("trace") => trace::cli(&args[1..]),
        // (not in --help) the apps as the "Top apps" widget counts them
        Some("top") => procs::cli(&args[1..]),
        Some("shortcuts") => shortcuts::cli(&args[1..]),
        Some("index") => {
            let n = library::refresh().len();
            println!("{n} wallpapers indexed");
            Ok(())
        }
        // (not in --help) offscreen picture of the picker's backdrop, for checking its look
        Some("render-backdrop") => match (args.get(1), args.get(2)) {
            (Some(img), Some(out)) => stage::render_png(img.as_ref(), out.as_ref(), 1920, 1080),
            _ => Err("usage: render-backdrop <image> <out.png>".into()),
        },
        // (not in --help) the picker at a screen size, offscreen-capable: render-ui <mode> <W>x<H> <out.png>
        Some("render-ui") => {
            let mode = match args.get(1).map(String::as_str) {
                Some("layouts") => app::Mode::Layouts,
                Some("bars") => app::Mode::Bars,
                _ => app::Mode::Wallpapers,
            };
            let size = args.get(2).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
            match (size, args.get(3)) {
                (Some((w, h)), Some(out)) => app::render_ui(mode, w, h, PathBuf::from(out)),
                _ => Err("usage: render-ui <wallpapers|layouts|bars> <W>x<H> <out.png>".into()),
            }
        }
        // (not in --help) a layout's visual surface (clock, lines, side card) with a demo signal,
        // as a transparent PNG: render-visual <layout> <W>x<H> <wallpaper> <out.png> [music|video|idle]
        Some("render-visual") => {
            let size = args.get(2).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
            match (args.get(1), size, args.get(3), args.get(4)) {
                (Some(id), Some((w, h)), Some(wall), Some(out)) => {
                    visual::render(id, w, h, PathBuf::from(wall), PathBuf::from(out), args.get(5).map(String::as_str).unwrap_or("music"))
                }
                _ => Err("usage: render-visual <layout> <W>x<H> <wallpaper> <out.png> [music|video|idle]".into()),
            }
        }
        // (not in --help) our own widgets of a layout, or `all` of them, with fixed readings:
        // render-widgets <layout|all> <W>x<H> <out.png> [wallpaper]
        Some("render-widgets") => {
            let size = args.get(2).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
            match (args.get(1), size, args.get(3)) {
                (Some(what), Some((w, h)), Some(out)) => desk::render(what, w, h, PathBuf::from(out), args.get(4).map(PathBuf::from)),
                _ => Err("usage: render-widgets <layout|all> <W>x<H> <out.png> [wallpaper]".into()),
            }
        }
        // (not in --help) the panel of "Top apps": render-app-menu <W>x<H> <out.png> [ar] [sure|asked]
        Some("render-app-menu") => {
            let size = args.get(1).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
            match (size, args.get(2)) {
                (Some((w, h)), Some(out)) => appmenu::render(w, h, PathBuf::from(out), &args[3..]),
                _ => Err("usage: render-app-menu <W>x<H> <out.png> [ar] [sure|asked]".into()),
            }
        }
        // (not in --help) close the windows of these processes, as that panel does
        Some("close-windows") => appmenu::cli(&args[1..]),
        // (not in --help) the arranging screen: render-arrange <W>x<H> <out.png> [chosen widget's id]
        Some("render-arrange") => {
            let size = args.get(1).and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
            match (size, args.get(2)) {
                (Some((w, h)), Some(out)) => arrange::render(w, h, PathBuf::from(out), args.get(3).cloned()),
                _ => Err("usage: render-arrange <W>x<H> <out.png> [chosen widget's id]".into()),
            }
        }
        Some("-h") | Some("--help") | Some("help") => {
            println!("{}", include_str!("main.rs").lines().take_while(|l| l.starts_with("//!")).map(|l| l.trim_start_matches("//!").trim_start_matches(' ')).collect::<Vec<_>>().join("\n"));
            Ok(())
        }
        _ => {
            let mode = match args.first().map(String::as_str) {
                Some("layouts") => app::Mode::Layouts,
                Some("bars") => app::Mode::Bars,
                _ => app::Mode::Wallpapers,
            };
            return match app::run(mode) {
                c if c == gtk::glib::ExitCode::SUCCESS => ExitCode::SUCCESS,
                _ => ExitCode::FAILURE,
            };
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("andalus-desktop: {e}");
            ExitCode::FAILURE
        }
    }
}
