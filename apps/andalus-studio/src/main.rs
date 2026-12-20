//! Andalus Studio — slanted-card wallpaper carousel and desktop-layout switcher for
//! KDE Plasma + Noctalia.
//!
//!   andalus-studio [wallpapers|layouts]      open the overlay (same command again closes it)
//!   andalus-studio layout next|prev|set <id>|list|current
//!   andalus-studio wall set <path> | random [--filtered] | current   (animated transition)
//!   andalus-studio index                     build thumbnails + colour index now
//!   andalus-studio --daemon                  start resident without showing (autostart)
//!   andalus-studio --quit                    stop the resident instance
mod app;
mod audio;
mod carousel;
mod glassclock;
mod layouts;
mod mpris;
mod library;
mod noctalia;
mod paths;
mod auto;
mod preview;
mod settings;
mod stage;
mod transition;
mod visual;

use std::path::PathBuf;
use std::process::ExitCode;

fn wall(args: &[String]) -> Result<(), String> {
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
            println!("{}", noctalia::current_wallpaper().unwrap_or_default());
            return Ok(());
        }
        _ => return Err("usage: wall set <path> | random [--filtered] | current".into()),
    };
    println!("{}", target.display());
    // hand it to the resident instance (or become one briefly) so it gets a transition
    app::run_with(vec!["--apply-wall".into(), target.to_string_lossy().into()]);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("layout") => layouts::cli(&args[1..]),
        Some("wall") => wall(&args[1..]),
        Some("index") => {
            let n = library::refresh().len();
            println!("{n} wallpapers indexed");
            Ok(())
        }
        Some("-h") | Some("--help") | Some("help") => {
            println!("{}", include_str!("main.rs").lines().take_while(|l| l.starts_with("//!")).map(|l| l.trim_start_matches("//!").trim_start_matches(' ')).collect::<Vec<_>>().join("\n"));
            Ok(())
        }
        _ => {
            let mode = if args.first().map(String::as_str) == Some("layouts") { app::Mode::Layouts } else { app::Mode::Wallpapers };
            return match app::run(mode) {
                c if c == gtk::glib::ExitCode::SUCCESS => ExitCode::SUCCESS,
                _ => ExitCode::FAILURE,
            };
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("andalus-studio: {e}");
            ExitCode::FAILURE
        }
    }
}
