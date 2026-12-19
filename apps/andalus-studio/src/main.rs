//! Andalus Studio — slanted-card wallpaper carousel and desktop-layout switcher for
//! KDE Plasma + Noctalia.
//!
//!   andalus-studio [wallpapers|layouts]      open the overlay (same command again closes it)
//!   andalus-studio layout next|prev|set <id>|list|current
//!   andalus-studio wall set <path> | random [--slideshow] | current
//!   andalus-studio index                     build thumbnails + colour index now
//!   andalus-studio --daemon                  start resident without showing (autostart)
//!   andalus-studio --quit                    stop the resident instance
mod app;
mod carousel;
mod layouts;
mod library;
mod noctalia;
mod paths;
mod slideshow;

use std::path::PathBuf;
use std::process::ExitCode;

fn wall(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("set") => {
            let p = PathBuf::from(args.get(1).ok_or("usage: wall set <path>")?);
            if !p.exists() {
                return Err(format!("{} does not exist", p.display()));
            }
            noctalia::set_wallpaper(&p).then_some(()).ok_or("noctalia msg wallpaper-set failed".into())
        }
        Some("random") => {
            let slideshow = args.iter().any(|a| a == "--slideshow");
            let (ready, todo) = library::load();
            let all = if todo.is_empty() { ready } else { library::build(ready, todo, None) };
            let ui = if slideshow { app::load_ui_state() } else { app::UiState::default() };
            let favs = library::favorites();
            let cur = noctalia::current_wallpaper().unwrap_or_default();
            let mut pool: Vec<_> = app::filtered(&all, &ui, &favs, "");
            if pool.len() > 1 {
                pool.retain(|w| w.path.to_string_lossy() != cur);
            }
            if pool.is_empty() {
                return Err("no wallpapers match the current filter".into());
            }
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as usize)
                .unwrap_or(0);
            let w = pool[seed % pool.len()];
            println!("{}", w.path.display());
            noctalia::set_wallpaper(&w.path).then_some(()).ok_or("noctalia msg wallpaper-set failed".into())
        }
        Some("current") => {
            println!("{}", noctalia::current_wallpaper().unwrap_or_default());
            Ok(())
        }
        _ => Err("usage: wall set <path> | random [--slideshow] | current".into()),
    }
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
