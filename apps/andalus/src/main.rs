//! andalus — Andalus Studio from the terminal (docs/10-andalus-platform-plan.md). Read-only so far:
//!
//!   andalus system                         what this machine is (OS, packages, services)
//!   andalus catalog [category|search]      the app catalog, ✓ = installed here
//!   andalus catalog check                  catalog consistency + every package name vs the repos
//!   andalus presets                        catalog presets and profiles
//!   andalus tweaks                         system/desktop settings and whether they are applied
//!   andalus plan <profile> [--json]        what would change (dry run); <profile> = a file,
//!                                          a profile id (data/profiles) or preset:<id>
//!   andalus profile export                 this machine as a profile (catalog apps + applied tweaks)
use andalus_core::catalog::Catalog;
use andalus_core::plan::{self, installed_via};
use andalus_core::profile::Profile;
use andalus_core::system::System;
use andalus_core::tweaks::{self, Check};
use std::process::ExitCode;

fn help() -> String {
    include_str!("main.rs")
        .lines()
        .take_while(|l| l.starts_with("//!"))
        .map(|l| l.trim_start_matches("//!").trim_start_matches(' '))
        .collect::<Vec<_>>()
        .join("\n")
}

fn system() -> Result<(), String> {
    let s = System::probe();
    let explicit = s.packages.values().filter(|p| p.explicit).count();
    println!("{}  (kernel {}, desktop {})", s.os_name, s.kernel, if s.desktop.is_empty() { "?" } else { &s.desktop });
    println!("arch-based: {}   paru: {}   flatpak: {}", s.is_arch(), s.has_paru, s.has_flatpak);
    println!("packages: {} installed ({} explicit), {} from outside the repos", s.packages.len(), explicit, s.foreign().len());
    println!("repositories offer {} packages", s.repo_of.len());
    println!("flatpak apps: {}", s.flatpaks.len());
    println!("enabled units: {} system, {} user", s.services.len(), s.user_services.len());
    if let Some(gpu) = andalus_core::system::output("chwd", &["--list-installed"], 10) {
        let p: Vec<&str> = gpu.lines().filter(|l| l.contains('•') || l.trim_start().starts_with(|c: char| c.is_alphanumeric())).collect();
        if !p.is_empty() {
            println!("driver profiles (chwd): {}", p.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" | "));
        }
    }
    Ok(())
}

fn catalog(args: &[String]) -> Result<(), String> {
    let cat = Catalog::load()?;
    if args.first().map(String::as_str) == Some("check") {
        let s = System::probe();
        let mut bad = cat.problems();
        for a in &cat.apps {
            for p in &a.packages.pacman {
                if !s.repo_of.contains_key(p) && !s.installed(p) {
                    bad.push(format!("{}: '{p}' is not in the enabled repositories", a.id));
                }
            }
        }
        if bad.is_empty() {
            println!("catalog OK: {} apps, {} categories, {} presets", cat.apps.len(), cat.categories.len(), cat.presets.len());
            return Ok(());
        }
        for b in &bad {
            println!("  ! {b}");
        }
        return Err(format!("{} problem(s)", bad.len()));
    }
    let s = System::probe();
    let q = args.first().map(|a| a.to_lowercase());
    for c in &cat.categories {
        let apps: Vec<_> = cat
            .apps
            .iter()
            .filter(|a| a.category == c.id)
            .filter(|a| match &q {
                None => !a.extra,
                Some(q) => c.id == *q || a.id.contains(q.as_str()) || a.name.to_lowercase().contains(q.as_str()) || a.description.to_lowercase().contains(q.as_str()),
            })
            .collect();
        if apps.is_empty() {
            continue;
        }
        println!("\n{}", c.name);
        for a in apps {
            let mark = match installed_via(a, &s) {
                Some(v) => format!("✓ {v:7}"),
                None => "         ".into(),
            };
            let rec = if a.recommended { "★" } else { " " };
            println!("  {mark} {rec} {:22} {}", a.name, a.description);
        }
    }
    Ok(())
}

fn presets() -> Result<(), String> {
    let cat = Catalog::load()?;
    println!("Catalog presets (andalus plan preset:<id>):");
    for p in &cat.presets {
        let n = cat.preset_apps(&p.id).map(|s| s.len()).unwrap_or(0);
        println!("  {:12} {:3} apps  {}", p.id, n, p.description);
    }
    println!("\nProfiles (andalus plan <id>):");
    for (id, p) in Profile::builtin() {
        println!("  {:12} {}", id, p.description);
    }
    Ok(())
}

fn tweaks_cmd() -> Result<(), String> {
    let ts = tweaks::load()?;
    let s = System::probe();
    let none = Default::default();
    for t in &ts {
        let state = if !t.applicable(&s, &none) {
            "n/a".to_string()
        } else {
            let checks: Vec<Check> = t.actions.iter().map(|a| a.check(&s)).collect();
            if checks.iter().all(|c| *c == Check::Ok) {
                "✓".into()
            } else if checks.iter().any(|c| matches!(c, Check::Needed(_))) {
                "·".into()
            } else {
                "?".into()
            }
        };
        let root = if t.needs_root() { "root" } else { "user" };
        println!("  {state:3} {:22} {:5} {:11} {}", t.id, root, t.category, t.name);
    }
    println!("\n  ✓ applied   · not applied   ? cannot check without root   n/a needs a package");
    Ok(())
}

fn plan_cmd(args: &[String]) -> Result<(), String> {
    let spec = args.iter().find(|a| !a.starts_with("--")).ok_or("usage: andalus plan <profile> [--json]")?;
    let prof = Profile::find(spec)?;
    let cat = Catalog::load()?;
    let ts = tweaks::load()?;
    let s = System::probe();
    let p = plan::build(&prof, &cat, &ts, &s)?;
    if args.iter().any(|a| a == "--json") {
        println!("{}", serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?);
    } else {
        print!("{p}");
    }
    let _ = andalus_core::state::record_run("plan", &p);
    Ok(())
}

fn export() -> Result<(), String> {
    let cat = Catalog::load()?;
    let ts = tweaks::load()?;
    let s = System::probe();
    let none = Default::default();
    let apps: Vec<String> = cat.apps.iter().filter(|a| installed_via(a, &s).is_some()).map(|a| a.id.clone()).collect();
    let applied: Vec<String> = ts
        .iter()
        .filter(|t| t.applicable(&s, &none) && t.actions.iter().all(|a| a.check(&s) == Check::Ok))
        .map(|t| t.id.clone())
        .collect();
    let host = std::fs::read_to_string("/etc/hostname").unwrap_or_default();
    let p = Profile {
        name: format!("{} export", host.trim()),
        description: "Exported with `andalus profile export`".into(),
        apps,
        replace_defaults: true,
        tweaks: applied,
        ..Default::default()
    };
    print!("{}", p.to_toml());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    let r = match args.first().map(String::as_str) {
        Some("system") => system(),
        Some("catalog") => catalog(rest),
        Some("presets") => presets(),
        Some("tweaks") => tweaks_cmd(),
        Some("plan") => plan_cmd(rest),
        Some("profile") if rest.first().map(String::as_str) == Some("export") => export(),
        _ => {
            println!("{}", help());
            Ok(())
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("andalus: {e}");
            ExitCode::FAILURE
        }
    }
}
