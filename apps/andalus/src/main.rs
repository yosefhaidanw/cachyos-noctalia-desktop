//! andalus — Andalus Center from the terminal (docs/10-andalus-platform-plan.md). Read-only so far:
//!
//!   andalus system                         what this machine is (OS, packages, services)
//!   andalus catalog [category|search]      the app catalog, ✓ = installed here
//!   andalus catalog check                  catalog consistency + every package name vs the repos
//!   andalus presets                        catalog presets and profiles
//!   andalus tweaks                         system/desktop settings and whether they are applied
//!   andalus plan <profile> [--json]        what would change (dry run); <profile> = a file,
//!                                          a profile id (data/profiles) or preset:<id>
//!   andalus apply <profile> [--yes]        make the changes (asks once for the admin password)
//!   andalus history                        past runs with recorded changes
//!   andalus undo [run] [--yes]             put back what a run changed (default: the last one)
//!   andalus profile export                 this machine as a profile (catalog apps + applied tweaks)
use andalus_core::apply;
use andalus_core::catalog::Catalog;
use andalus_core::job;
use andalus_core::system::output;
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
        return Err(plural(bad.len(), "problem", "problems"));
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

fn confirm(q: &str, yes: bool) -> Result<bool, String> {
    if yes {
        return Ok(true);
    }
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        return Err("not a terminal: add --yes to apply without asking".into());
    }
    print!("{q} [y/N] ");
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let mut s = String::new();
    std::io::stdin().read_line(&mut s).map_err(|e| e.to_string())?;
    Ok(matches!(s.trim(), "y" | "Y" | "yes"))
}

fn show_event(e: &job::Event) {
    match e {
        job::Event::Start { index, total, what } => println!("\n[{}/{}] {what}", index + 1, total),
        job::Event::Log { line, .. } => println!("      {line}"),
        job::Event::Done { ok: true, skipped: true, .. } => println!("      = already so"),
        job::Event::Done { ok: true, .. } => println!("      ✓ done"),
        job::Event::Done { error, .. } => println!("      ✗ {}", error.clone().unwrap_or_default()),
        job::Event::Finished { ok, failed, skipped } => println!("\nsystem part: {ok} done, {skipped} already so, {failed} failed"),
        job::Event::Before { .. } => {}
    }
}

fn apply_cmd(args: &[String]) -> Result<(), String> {
    let yes = args.iter().any(|a| a == "--yes" || a == "-y");
    let spec = args.iter().find(|a| !a.starts_with('-')).ok_or("usage: andalus apply <profile> [--yes]")?;
    let prof = Profile::find(spec)?;
    let cat = Catalog::load()?;
    let ts = tweaks::load()?;
    let s = System::probe();
    let p = plan::build(&prof, &cat, &ts, &s)?;
    print!("{p}");
    if p.is_empty() {
        return Ok(());
    }
    let all = tweaks::with_apps(ts, &cat);
    let w = apply::prepare(&p, &all, &cat);
    for n in &w.notes {
        println!("  ! {n}");
    }
    if !w.job.ops.is_empty() && !apply::helper_available() {
        return Err("the system part needs the installed andalus-center package (andalus-helper + polkit)".into());
    }
    if !confirm("\nApply these changes?", yes)? {
        println!("nothing changed");
        return Ok(());
    }
    let mut failures = 0;
    if !w.job.ops.is_empty() {
        let again = if w.aur.is_empty() { "" } else { "; paru asks again for the AUR packages" };
        println!("\nSystem changes (you will be asked for your password once{again})…");
        match apply::run_root(&w.job, show_event) {
            Ok((_, f)) => failures += f,
            Err(e) => {
                eprintln!("andalus: {e}");
                failures += 1;
            }
        }
    }
    if !w.aur.is_empty() {
        println!("\nAUR packages through paru (review the build files when it asks; it asks for your password again): {}", w.aur.join(" "));
        let mut a = vec!["-S".to_string(), "--needed".into()];
        a.extend(w.aur.iter().cloned());
        let st = std::process::Command::new("paru").args(&a).status();
        if !st.is_ok_and(|s| s.success()) {
            println!("      ✗ paru did not finish");
            failures += 1;
        }
    }
    for (id, name, url) in &w.webapps {
        match apply::install_webapp(&w.run, id, name, url) {
            Ok(p) => println!("\nweb app {name}: {}", p.display()),
            Err(e) => {
                println!("\nweb app {name}: ✗ {e}");
                failures += 1;
            }
        }
    }
    // what the AUR builds and web apps replace goes only once they are installed
    if !w.late.is_empty() {
        let (job, kept) = apply::late_job(&w, apply::replacement_installed);
        for k in &kept {
            println!("\n  · {k}");
        }
        if let Some(job) = job {
            println!("\nRemoving the apps they replace (you will be asked for your password again)…");
            match apply::run_root(&job, show_event) {
                Ok((_, f)) => failures += f,
                Err(e) => {
                    eprintln!("andalus: {e}");
                    failures += 1;
                }
            }
        }
    }
    if !w.user.is_empty() {
        println!("\nYour settings:");
        for st in &w.user {
            match apply::run_user_step(&w.run, st) {
                Ok(()) => println!("      ✓ {}", st.action.describe()),
                Err(e) => {
                    println!("      ✗ {}: {e}", st.action.describe());
                    failures += 1;
                }
            }
        }
    }
    let _ = andalus_core::state::record_run("apply", &serde_json::json!({ "run": w.run, "plan": p, "failures": failures }));
    println!("\nrun {}: {}", w.run, if failures == 0 { "all done".to_string() } else { format!("{} failed", plural(failures, "step", "steps")) });
    println!("undo with: andalus undo {}", w.run);
    if failures == 0 { Ok(()) } else { Err(format!("{} failed", plural(failures, "step", "steps"))) }
}

fn history() -> Result<(), String> {
    let j = apply::read_journal();
    let runs = apply::runs();
    if runs.is_empty() {
        println!("no recorded changes yet");
    }
    for r in runs {
        let n = j.iter().filter(|e| e.run == r).count();
        let when = output("date", &["-d", &format!("@{r}"), "+%Y-%m-%d %H:%M"], 2).unwrap_or_default();
        println!("  {r}  {}  {}", when.trim(), plural(n, "change", "changes"));
    }
    Ok(())
}

fn undo_cmd(args: &[String]) -> Result<(), String> {
    let yes = args.iter().any(|a| a == "--yes" || a == "-y");
    let run = match args.iter().find(|a| !a.starts_with('-')) {
        Some(r) => r.clone(),
        None => apply::runs().into_iter().next().ok_or("nothing to undo")?,
    };
    let u = apply::plan_undo(&run);
    if u.job.ops.is_empty() && u.user.is_empty() {
        println!("run {run}: nothing that can be undone");
        for n in &u.not_undone {
            println!("  · {n}");
        }
        return Ok(());
    }
    println!("Undo run {run}:");
    for o in &u.job.ops {
        println!("  # {}", o.describe());
    }
    for e in &u.user {
        println!("  $ {} {} -> {}", e.kind, e.key, e.before.as_deref().unwrap_or("(unset / removed)"));
    }
    for n in &u.not_undone {
        println!("  · {n}");
    }
    if !confirm("\nUndo these changes?", yes)? {
        println!("nothing changed");
        return Ok(());
    }
    let mut failures = 0;
    if !u.job.ops.is_empty() {
        match apply::run_root(&u.job, show_event) {
            Ok((_, f)) => failures += f,
            Err(e) => {
                eprintln!("andalus: {e}");
                failures += 1;
            }
        }
    }
    for e in &u.user {
        if let Err(er) = apply::undo_user(&run, e) {
            println!("      ✗ {} {}: {er}", e.kind, e.key);
            failures += 1;
        }
    }
    if failures == 0 { Ok(()) } else { Err(format!("{} failed", plural(failures, "step", "steps"))) }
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
    // the same default app per role on the next PC, where this one has several of a role
    let defaults = andalus_core::roles::current_defaults(&cat, &apps.iter().cloned().collect());
    let p = Profile {
        name: format!("{} export", host.trim()),
        description: "Exported with `andalus profile export`".into(),
        apps,
        // importing it on another PC never removes that PC's own apps
        replace_defaults: false,
        set_defaults: true,
        defaults,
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
        Some("apply") => apply_cmd(rest),
        Some("history") => history(),
        Some("undo") => undo_cmd(rest),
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

/// "1 step", "3 steps".
fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
