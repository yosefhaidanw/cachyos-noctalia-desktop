//! andalus-keylight: the colour of the light behind the keys, as root, and nothing else.
//!
//! Started by Andalus Center through pkexec, with a polkit action of its own that lets the person
//! at the PC do it without a password (as KDE's own colour helper does). What that means: any
//! program of that person can start it. So it must be harmless whatever it is told:
//!
//! - it is a program apart from andalus-helper, so the password-free way leads to no other code;
//! - it takes no arguments and looks at no environment variable or file of the person's;
//! - it reads at most 2 KB: names of lights and three numbers of 0 to 255 each
//!   (`andalus_core::keylight::Paint`; an unknown field is an error);
//! - it writes only `multi_intensity` of a `kbd_backlight` device of the kernel, whose driver
//!   limits the value again, and checks every light before the first write;
//! - the worst a hostile program can do with it is an ugly colour.
use andalus_core::keylight;
use std::io::Read;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let work = || -> Result<(), String> {
        if std::env::args_os().len() > 1 {
            return Err("takes no arguments".into());
        }
        let mut text = String::new();
        std::io::stdin().take(keylight::MAX_INPUT + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
        if text.len() as u64 > keylight::MAX_INPUT {
            return Err("too much was asked".into());
        }
        keylight::paint(Path::new("/"), &keylight::parse(&text)?)
    };
    match work() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("andalus-keylight: {e}");
            ExitCode::FAILURE
        }
    }
}
