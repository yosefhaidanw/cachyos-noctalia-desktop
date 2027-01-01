//! andalus — Andalus Center from the terminal (docs/10-andalus-platform-plan.md). Read-only so far:
//!
//!   andalus system                         what this machine is (OS, packages, services)
//!   andalus catalog [category|search]      the app catalog, ✓ = installed here
//!   andalus catalog check                  catalog consistency + every package name vs the repos
//!   andalus presets                        catalog presets and profiles
//!   andalus tweaks                         system/desktop settings and whether they are applied
//!   andalus plan <profile> [--json]        what would change (dry run); <profile> = a file,
//!                                          a profile id (data/profiles) or preset:<id>
//!   andalus apply <profile> [--yes] [--update]   make the changes (asks once for the admin password);
//!                                          --update: with the full system update first (recommended)
//!   andalus history                        past runs with recorded changes
//!   andalus undo [run] [--yes]             put back what a run changed (default: the last one)
//!   andalus desktop undo [--yes] [--with-packages]   the desktop as it was before Andalus: every run
//!                                          that set it up, newest first (packages stay unless asked)
//!   andalus data check                     the data files are in order (for who changes them)
//!   andalus data ids                       every id that may be in a person's files (data/ids.txt)
//!   andalus profile export                 this machine as a profile (catalog apps + applied tweaks)
//!   andalus pack [list]                    the community's packs: apps and looks, only named (docs/17)
//!   andalus pack check <file>              whether a pack is in order, and what is not
//!   andalus pack plan <id|file>            what it would change (dry run)
//!   andalus look                           desktop look groups, their options and what is set now
//!   andalus look show <group|preset>       one group's options, or what a preset picks
//!   andalus look plan <preset|option>      what choosing it would change (dry run)
//!   andalus look check [preset|option]     is every part of it in effect, and if not, why
//!   andalus look apply <preset|option> [--yes]   choose it (journalled: andalus undo puts it back)
//!   andalus shortcuts [check|fix]          do KDE's global shortcuts answer; put dead ones back in use
//!   andalus games power                    full power while a Steam game runs (the user service
//!                                          andalus-gamepower.service; writes nothing)
//!   andalus needs-restart                  is something new only in use after a restart, and what
//!   andalus sensors                        temperatures and fan speeds, read once
//!   andalus hardware report                what this laptop allows (fans, power modes, keyboard light): read
//!                                          only, without serial numbers or names, to copy and send
//!   andalus report [--ar]                  what a friend needs to help (versions, parts, screens, checks,
//!                                          what failed), without names, addresses, serial numbers or
//!                                          file names; printed only: nothing is saved or sent
//!   andalus keyboard light restore         the chosen colour of the keys once more (at sign-in)
//!   andalus look export <file|->           save the look in effect now (one option per group) as TOML
//!   andalus look import <file> [--plan] [--yes]  apply a saved look (--plan: only show what changes)
// (printing must not end a run in the middle: andalus_core::say)
macro_rules! print {
    ($($a:tt)*) => { andalus_core::say::out(format_args!($($a)*)) };
}
macro_rules! println {
    ($($a:tt)*) => { andalus_core::say::out(format_args!("{}\n", format_args!($($a)*))) };
}
macro_rules! eprintln {
    ($($a:tt)*) => { andalus_core::say::err(format_args!("{}\n", format_args!($($a)*))) };
}

mod gamepower;
mod shortcuts;

use andalus_core::apply;
use andalus_core::catalog::Catalog;
use andalus_core::instep;
use andalus_core::job;
use andalus_core::say;
use andalus_core::system::output;
use andalus_core::plan::{self, installed_via};
use andalus_core::profile::Profile;
use andalus_core::system::System;
use andalus_core::updates;
use andalus_core::tweaks::{self, Check, TweakState};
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
                // a CachyOS-only package with an AUR fallback is fine on plain Arch
                if !s.repo_of.contains_key(p) && !s.installed(p) && a.packages.aur_fallback.is_empty() {
                    bad.push(format!("{}: '{p}' is not in the enabled repositories", a.id));
                }
            }
        }
        // tweaks (and look options): the packages they install, and the desktop look's own rules
        let ts = tweaks::load()?;
        for t in &ts {
            for a in &t.actions {
                if let tweaks::Action::Packages { install, .. } = a {
                    for p in install {
                        if !s.repo_of.contains_key(p) && !s.installed(p) && !t.only_if.iter().any(|c| c == "cachyos-repos") {
                            bad.push(format!("tweak {}: '{p}' is not in the enabled repositories", t.id));
                        }
                    }
                }
            }
        }
        let look = andalus_core::look::load()?;
        bad.extend(look.problems(&ts, &cat));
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
    for t in &ts {
        // the same evaluation as Andalus Center (only_if, done_if, then the actions)
        let state = match t.state_with(&s, &ts) {
            TweakState::Applied => "✓",
            TweakState::Needed(_) => "·",
            TweakState::Unknown(_) => "?",
            TweakState::NotApplicable(_) | TweakState::Unavailable(_) => "n/a",
        };
        let root = if t.needs_root() { "root" } else { "user" };
        println!("  {state:3} {:22} {:5} {:11} {}", t.id, root, t.category, t.name);
    }
    println!("\n  ✓ applied   · not applied   ? cannot check without root   n/a needs a package, or not possible on this PC");
    Ok(())
}

fn plan_cmd(args: &[String]) -> Result<(), String> {
    let spec = args.iter().find(|a| !a.starts_with("--")).ok_or("usage: andalus plan <profile> [--json]")?;
    plan_profile(Profile::find(spec)?, args)
}

fn plan_profile(prof: Profile, args: &[String]) -> Result<(), String> {
    let cat = Catalog::load()?;
    let ts = tweaks::load()?;
    let s = System::probe();
    let p = plan::build(&prof, &cat, &ts, &s)?;
    if args.iter().any(|a| a == "--json") {
        println!("{}", serde_json::to_string_pretty(&p).map_err(|e| e.to_string())?);
    } else {
        print!("{p}");
        if instep::here(&p).is_none() && instep::installs(&p) {
            println!("  the system update is not part of it; recommended: andalus apply … --update");
        }
    }
    // a dry run: no run record (only apply and undo write one)
    Ok(())
}

fn confirm(q: &str, yes: bool) -> Result<bool, String> {
    if yes {
        say::go_on();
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
    let yes = matches!(s.trim(), "y" | "Y" | "yes");
    if yes {
        say::go_on();
    }
    Ok(yes)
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
    let spec = args.iter().find(|a| !a.starts_with('-')).ok_or("usage: andalus apply <profile> [--yes] [--update]")?;
    apply_profile(Profile::find(spec)?, args)
}

fn apply_profile(prof: Profile, args: &[String]) -> Result<(), String> {
    andalus_core::state::migrate()?;
    let yes = args.iter().any(|a| a == "--yes" || a == "-y");
    let cat = Catalog::load()?;
    let ts = tweaks::load()?;
    let s = System::probe();
    let mut p = plan::build(&prof, &cat, &ts, &s)?;
    let chosen = args.iter().any(|a| a == "--update");
    let needed = if p.is_empty() { None } else { instep::needed(&p) };
    p.update = !p.is_empty() && (chosen || needed.is_some());
    print!("{p}");
    if p.is_empty() {
        return Ok(());
    }
    match needed {
        Some(instep::Why::Behind(n)) => println!("  ! the system update is needed this time: the package lists are newer than this system ({n} packages)"),
        Some(instep::Why::Drivers) => println!("  ! the system update is needed this time: graphics drivers have to fit the kernel"),
        Some(instep::Why::Old(v)) => println!("  ! the system update is needed this time: the package lists of this PC are too old for {}", v.join(", ")),
        None if !chosen && instep::installs(&p) => println!("  recommended: add --update to bring the whole system up to date in the same run"),
        None => {}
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
    let before = updates::Before::now(&updates::Env::here());
    apply::record_before(&w.run, &w.user);
    if !w.job.ops.is_empty() {
        let again = if w.aur.is_empty() { "" } else { "; paru asks again for the AUR packages" };
        println!("\nSystem changes (you will be asked for your password once{again})…");
        match apply::run_root(&w.job, show_event) {
            Ok((_, f)) => failures += f,
            // (no means all of it: the user's own part is not done behind it)
            Err(e) if e == apply::NOT_GIVEN => return Err("the password was not given: nothing was changed".into()),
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
    for (id, name, url, icon) in &w.webapps {
        if andalus_core::plan::webapp_by_policy(url) {
            println!("\nweb app {name}: Brave installs it (its policy) the first time it starts");
            continue;
        }
        match apply::install_webapp(&w.run, id, name, url, icon.as_deref()) {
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
        apply::capture_before(&w.run, &w.user);
        for st in &w.user {
            match apply::run_user_step(&w.run, st) {
                Ok(()) if apply::left_out(&w.run, st) => println!("      – {} (left out)", st.action.describe()),
                Ok(()) => println!("      ✓ {}", st.action.describe()),
                Err(e) => {
                    println!("      ✗ {}: {e}", st.action.describe());
                    failures += 1;
                }
            }
        }
    }
    for e in apply::notify_after(&w.run, &w.user, &w.op_tweak) {
        println!("      · {e}");
    }
    apply::settle(&w.run);
    let _ = andalus_core::state::record_run("apply", &serde_json::json!({ "run": w.run, "plan": p, "failures": failures, "parts": w.parts }));
    println!("\nrun {}: {}", w.run, if failures == 0 { "all done".to_string() } else { format!("{} failed", plural(failures, "step", "steps")) });
    let due = updates::due_from(&updates::Env::here(), &before);
    if due != updates::Due::default() {
        println!("{}", due.line());
    }
    println!("undo with: andalus undo {}", w.run);
    if failures == 0 { Ok(()) } else { Err(format!("{} failed", plural(failures, "step", "steps"))) }
}

fn data_cmd(args: &[String]) -> Result<(), String> {
    use andalus_core::datacheck;
    match args.first().map(String::as_str) {
        Some("check") => {
            let r = datacheck::run();
            for p in &r.problems {
                println!("  ! {p}");
            }
            if !r.new_ids.is_empty() {
                println!("  · {} not in ids.txt yet; when they are in a release they must be: andalus data ids", plural(r.new_ids.len(), "new id is", "new ids are"));
            }
            if !r.problems.is_empty() {
                return Err(format!("{} in {}", plural(r.problems.len(), "problem", "problems"), andalus_core::data::dir().display()));
            }
            println!("data OK: {} files, {} ids, {} texts in English and Arabic", r.files, r.ids, r.texts);
            Ok(())
        }
        Some("ids") => {
            print!("{}", datacheck::ids_file()?);
            Ok(())
        }
        _ => Err("usage: andalus data check | ids".into()),
    }
}

fn pack_cmd(args: &[String]) -> Result<(), String> {
    use andalus_core::pack::{self, Known};
    let (cat, ts, look) = (Catalog::load()?, tweaks::load()?, andalus_core::look::load()?);
    let k = Known { cat: &cat, tweaks: &ts, look: &look };
    match args {
        [] => pack_cmd(&["list".to_string()]),
        [l] if l == "list" => {
            for p in pack::community(&k) {
                println!("  {:18} {}{}\n  {:18} {}", p.id, p.about, if p.by.is_empty() { String::new() } else { format!("  (by {})", p.by) }, "", p.look.iter().chain(&p.apps).cloned().collect::<Vec<_>>().join(", "));
            }
            Ok(())
        }
        [c, file] if c == "check" => {
            let v = pack::problems(&pack::read_file(std::path::Path::new(file))?, file, &k, false);
            v.iter().for_each(|p| println!("  ! {p}"));
            if v.is_empty() {
                println!("{file}: OK");
                return Ok(());
            }
            Err(plural(v.len(), "problem", "problems"))
        }
        [c, what, flags @ ..] if c == "plan" => {
            let v = if std::path::Path::new(what).is_file() { pack::parse(&pack::read_file(std::path::Path::new(what))?, what, &k)? } else { pack::community(&k).into_iter().filter(|p| p.id == *what).collect() };
            let p = v.first().ok_or_else(|| format!("no pack '{what}' (andalus pack list)"))?;
            plan_profile(p.profile(), flags)
        }
        _ => Err("usage: andalus pack list | check <file> | plan <id|file>".into()),
    }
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
    andalus_core::state::migrate()?;
    let yes = args.iter().any(|a| a == "--yes" || a == "-y");
    let run = match args.iter().find(|a| !a.starts_with('-')) {
        Some(r) => r.clone(),
        // the newest run still in effect: once more goes one run further back
        None => {
            let (undos, undone) = apply::undo_records();
            apply::runs().into_iter().find(|r| !undos.contains(r) && !undone.contains(r)).ok_or("nothing to undo")?
        }
    };
    undo_run(&run, yes).map(|_| ())
}

/// The desktop from before Andalus: every run in effect that set it up, the newest first.
fn desktop_undo(args: &[String]) -> Result<(), String> {
    andalus_core::state::migrate()?;
    let yes = args.iter().any(|a| a == "--yes" || a == "-y");
    let runs = apply::desktop_runs();
    if runs.is_empty() {
        let left = apply::desktop_by_hand();
        if left.is_empty() {
            println!("the Andalus desktop was not set up here: nothing to undo");
            return Ok(());
        }
        // set up without a history (the repository's scripts): each part puts back what it can
        println!("There is no history of how this desktop was set up. Each of its parts goes back as far as it is known: {}", left.iter().map(|e| e.key.trim_end_matches(".sh")).collect::<Vec<_>>().join(", "));
        if !confirm("\nGo on?", yes)? {
            println!("nothing changed");
            return Ok(());
        }
        let failures = undo_steps("", &left);
        return if failures == 0 { Ok(()) } else { Err(format!("{} failed", plural(failures, "step", "steps"))) };
    }
    println!("{} the Andalus desktop up here.\n", plural(runs.len(), "run set", "runs set"));
    let packages = apply::packages_of(&runs);
    for r in &runs {
        let u = apply::plan_undo(r);
        if u.job.ops.is_empty() && u.user.is_empty() {
            // it repeated an older run, and all it did goes back with that one: out of its way
            apply::record_undo(r, "", 0);
        } else if !undo_run(r, yes)? {
            println!("stopped here: the runs before this one are still in effect");
            return Ok(());
        }
    }
    if args.iter().any(|a| a == "--with-packages") && !packages.is_empty() {
        println!("\nThe packages these runs installed: {}", packages.join(" "));
        if confirm("Remove them, with what only they needed?", yes)? {
            let job = job::Job { run: apply::new_run_id(), ops: vec![job::RootOp::Remove { packages }] };
            let (_, f) = apply::run_root(&job, show_event)?;
            if f > 0 {
                return Err("the packages were not removed".into());
            }
        }
    }
    println!("\nLog out and in once: some programs read their settings only then.");
    Ok(())
}

/// The user part of an undo; how many steps failed.
fn undo_steps(run: &str, steps: &[andalus_core::journal::Entry]) -> usize {
    let mut failures = 0;
    for e in steps {
        if let Err(er) = apply::undo_user(run, e) {
            println!("      ✗ {} {}: {er}", e.kind, e.key);
            failures += 1;
        }
    }
    for e in apply::notify_after_undo(steps) {
        println!("      · {e}");
    }
    failures
}

/// true: it was undone
fn undo_run(run: &str, yes: bool) -> Result<bool, String> {
    let u = apply::plan_undo(run);
    if u.job.ops.is_empty() && u.user.is_empty() {
        println!("run {run}: nothing that can be undone");
        for n in &u.not_undone {
            println!("  · {n}");
        }
        return Ok(false);
    }
    println!("Undo run {run}:");
    for o in &u.job.ops {
        println!("  # {}", o.describe());
    }
    for e in &u.user {
        // (a whole setup of the screens is no line to read)
        if e.kind == "screens" {
            println!("  $ screens -> as before: {}", e.key.split('|').nth(1).unwrap_or(""));
            continue;
        }
        let to = if e.kind == "task" { "as before" } else { e.before.as_deref().unwrap_or("(unset / removed)") };
        println!("  $ {} {} -> {to}", e.kind, e.key);
    }
    for n in &u.not_undone {
        println!("  · {n}");
    }
    if !confirm("\nUndo these changes?", yes)? {
        println!("nothing changed");
        return Ok(false);
    }
    let mut failures = 0;
    if !u.job.ops.is_empty() {
        match apply::run_root(&u.job, show_event) {
            Ok((_, f)) => failures += f,
            Err(e) if e == apply::NOT_GIVEN => return Err(format!("the password was not given: nothing of run {run} was undone")),
            Err(e) => {
                eprintln!("andalus: {e}");
                failures += 1;
            }
        }
    }
    failures += undo_steps(run, &u.user);
    apply::record_undo(run, &u.job.run, failures);
    if failures == 0 { Ok(true) } else { Err(format!("{} failed", plural(failures, "step", "steps"))) }
}

fn export() -> Result<(), String> {
    let cat = Catalog::load()?;
    let ts = tweaks::load()?;
    let s = System::probe();
    let none = Default::default();
    let apps: Vec<String> = cat.apps.iter().filter(|a| installed_via(a, &s).is_some()).map(|a| a.id.clone()).collect();
    let mut applied: Vec<String> = ts
        .iter()
        .filter(|t| t.choice.is_none() && t.applicable(&s, &none))
        .filter(|t| if t.included.is_empty() { t.actions.iter().all(|a| a.check(&s) == Check::Ok) } else { t.state_with(&s, &ts) == TweakState::Applied })
        .map(|t| t.id.clone())
        .collect();
    // the look as it is now: the option in effect in each group (none when set by hand)
    let look = andalus_core::look::load()?;
    for c in &look.choices {
        if let Some(o) = look.current(&c.id, &ts, &s).option {
            applied.insert(0, o);
        }
    }
    // the same default app per role on the next PC, where this one has several of a role
    let defaults = andalus_core::roles::current_defaults(&cat, &apps.iter().cloned().collect());
    let p = Profile {
        // (made to be given away: nothing in it says whose PC it was)
        name: "My setup".into(),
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

fn look_cmd(args: &[String]) -> Result<(), String> {
    use andalus_core::look;
    let l = look::load()?;
    let ts = tweaks::load()?;
    let plasma = tweaks::plasma6();
    let what = args.iter().skip(1).find(|a| !a.starts_with('-'));
    match args.first().map(String::as_str) {
        None | Some("list") => {
            let s = System::probe();
            for sec in &l.sections {
                println!("\n{}", sec.name);
                for c in l.choices_in(&sec.id) {
                    let shown = if look::shown(&c.desktops, plasma) { "" } else { "  (KDE Plasma only)" };
                    let now = l.current(&c.id, &ts, &s);
                    let now = match (&now.option, &now.value) {
                        (Some(o), _) => o.clone(),
                        (None, Some(v)) => format!("custom: {v}"),
                        (None, None) => "?".into(),
                    };
                    println!("  {:20} now {:30}{}", c.id, now, shown);
                }
            }
            println!("\nPresets (andalus look plan <id>):");
            for p in &l.presets {
                println!("  {:10} {}", p.id, p.description);
            }
            Ok(())
        }
        Some("show") => {
            let id = what.ok_or("usage: andalus look show <group|preset>")?;
            if let Some(p) = l.preset(id) {
                println!("{} — {}", p.name, p.description);
                for o in &p.picks {
                    let t = ts.iter().find(|t| &t.id == o).ok_or(format!("unknown option {o}"))?;
                    println!("  {:20} {:28} {}", t.choice.as_deref().unwrap_or(""), t.id, t.name);
                }
                return Ok(());
            }
            let c = l.choice(id).ok_or(format!("no look group or preset '{id}' (andalus look)"))?;
            println!("{} — {}", c.name, c.description);
            for o in l.options(&c.id, &ts) {
                let d = if o.default { " (default)" } else { "" };
                println!("  {:28} {}{}  {}", o.id, o.name, d, o.description);
            }
            Ok(())
        }
        Some("check") => {
            // a preset or option, else what the last run set
            let ids = match what {
                Some(p) if l.preset(p).is_some() => l.picks(p)?,
                Some(o) => vec![ts.iter().find(|t| &t.id == o && t.choice.is_some()).ok_or(format!("no look option or preset '{o}'"))?.id.clone()],
                None => look::last_set(),
            };
            let bad = l.unmet(&ids, &ts, &System::probe());
            for u in &bad {
                println!("  ✗ {}: {}", u.id, u.why);
            }
            println!("{} of {} in effect", ids.len() - bad.len(), plural(ids.len(), "option", "options"));
            Ok(())
        }
        Some(cmd @ ("plan" | "apply")) => {
            let id = what.ok_or("usage: andalus look plan|apply <preset|option>")?;
            let mut rest: Vec<String> = vec![format!("look:{id}")];
            rest.extend(args.iter().skip(1).filter(|a| a.starts_with('-')).cloned());
            if cmd == "plan" { plan_cmd(&rest) } else { apply_cmd(&rest) }
        }
        Some("export") => {
            let file = what.ok_or("usage: andalus look export <file|->")?;
            let text = l.export(&ts, &System::probe());
            if file == "-" {
                print!("{text}");
            } else {
                std::fs::write(file, &text).map_err(|e| format!("{file}: {e}"))?;
                println!("saved the look to {file} (andalus look import {file} puts it back)");
            }
            Ok(())
        }
        Some("import") => {
            let file = what.ok_or("usage: andalus look import <file> [--plan] [--yes]")?;
            let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            let (ids, warnings) = l.import(&text, &ts)?;
            for w in &warnings {
                println!("  ! {w}");
            }
            let prof = Profile { name: format!("look from {}", std::path::Path::new(file).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()), tweaks: ids, ..Default::default() };
            let flags: Vec<String> = args.iter().skip(1).filter(|a| a.starts_with('-')).cloned().collect();
            if flags.iter().any(|a| a == "--plan") { plan_profile(prof, &flags) } else { apply_profile(prof, &flags) }
        }
        Some(x) => Err(format!("unknown look command '{x}' (list, show, check, plan, apply, export, import)")),
    }
}

/// `andalus sensors`: what the Temperatures and fans page reads, once. Holds no serial numbers.
fn sensors() -> andalus_core::Result<()> {
    use andalus_core::sensors::{Kind, Monitor};
    let m = Monitor::start();
    let mut all = vec![];
    // the devices answer side by side; a slow one gets a few seconds, then it "is stuck"
    for _ in 0..70 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        all = m.latest();
        if !m.pending() {
            break;
        }
    }
    if all.is_empty() {
        println!("no sensors found");
    }
    for n in &all {
        println!("{:?}  {}  {}  {:?}", n.device.group, n.device.driver, n.device.title, n.state);
        for (i, v) in n.device.inputs.iter().zip(&n.values) {
            let v = match (i.kind, v) {
                (_, None) => "-".to_string(),
                (Kind::Temp, Some(v)) => format!("{v:.1} C"),
                (Kind::Fan, Some(v)) => format!("{v:.0} rpm"),
                (Kind::FanPercent, Some(v)) => format!("{v:.0} %"),
            };
            println!("    {:<22} {:<12} {v}", i.file, format!("{} {}", i.name.key, i.name.arg).trim_end());
        }
    }
    Ok(())
}

/// `andalus needs-restart [--since <time> [--kernel <package>]]`: what is new and not in use yet.
fn needs_restart(args: &[String]) -> Result<(), String> {
    let env = updates::Env::here();
    let before = match args {
        [] => match updates::restart_now(&env) {
            Some(updates::Restart::KernelGone(_)) => {
                println!("Restart when it suits you: the kernel that runs was replaced.");
                return Ok(());
            }
            _ => updates::Before { from: updates::started(&env).unwrap_or(0), ..updates::Before::now(&env) },
        },
        [s, from, more @ ..] if s == "--since" => {
            let kernel = match more {
                [] => updates::Before::now(&env).kernel,
                [k, name] if k == "--kernel" => Some(name.clone()).filter(|n| !n.is_empty()),
                _ => return Err(NEEDS.into()),
            };
            updates::Before { from: from.parse().map_err(|_| NEEDS)?, kernel }
        }
        _ => return Err(NEEDS.into()),
    };
    println!("{}", updates::due_from(&env, &before).line());
    Ok(())
}
const NEEDS: &str = "usage: andalus needs-restart [--since <seconds since 1970> [--kernel <package>]]";

/// Nothing changes before a question is answered; without one (--yes) the command is at work from
/// the start, and so are those that ask nothing.
fn only_reads(args: &[String]) -> bool {
    let word = |i: usize| args.get(i).map_or("", String::as_str);
    let has = |f: &[&str]| args.iter().any(|a| f.contains(&a.as_str()));
    match (word(0), word(1)) {
        ("look", "import") if has(&["--plan"]) => true,
        ("apply" | "undo", _) | ("desktop", "undo") | ("look", "apply" | "import") => !has(&["--yes", "-y"]),
        ("shortcuts", "fix" | "guard") | ("games", "power") | ("keyboard", _) => false,
        ("look", "export") => false,
        _ => true,
    }
}

fn main() -> ExitCode {
    andalus_core::data::settle_folder(false);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == [say::RELAY] {
        say::relay();
        return ExitCode::SUCCESS;
    }
    if only_reads(&args) {
        say::only_reads();
    }
    let rest = args.get(1..).unwrap_or(&[]);
    let r = match args.first().map(String::as_str) {
        Some("system") => system(),
        Some("catalog") => catalog(rest),
        Some("presets") => presets(),
        Some("tweaks") => tweaks_cmd(),
        Some("plan") => plan_cmd(rest),
        Some("apply") => apply_cmd(rest),
        Some("history") => history(),
        Some("desktop") if rest.first().map(String::as_str) == Some("undo") => desktop_undo(rest),
        Some("data") => data_cmd(rest),
        Some("undo") => undo_cmd(rest),
        Some("look") => look_cmd(rest),
        Some("pack") => pack_cmd(rest),
        Some("shortcuts") => shortcuts::cmd(rest),
        Some("games") => gamepower::cmd(rest),
        Some("needs-restart") => needs_restart(rest),
        Some("sensors") => sensors(),
        Some("hardware") if rest == ["report"] => {
            print!("{}", andalus_core::hardware::read(&andalus_core::live::root()).report());
            Ok(())
        }
        Some("report") if rest.iter().all(|a| a == "--ar") => {
            eprintln!("Looking at this PC; this can take a minute. Read it before you send it.");
            print!("{}", andalus_core::report::make(if rest.is_empty() { andalus_core::l10n::Lang::En } else { andalus_core::l10n::Lang::Ar }, &andalus_core::report::Own::default(), &|_, _| {}));
            Ok(())
        }
        Some("keyboard") if rest == ["light", "restore"] => andalus_core::keylight::restore(),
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
