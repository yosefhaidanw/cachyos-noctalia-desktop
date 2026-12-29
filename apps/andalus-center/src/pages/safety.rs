//! The safety net: which of the three are there and work: snapshots of the system, a copy of the
//! person's own files, a copy of their game saves. Read from the programs' own notes
//! (`andalus_core::safetynet`). The page about them is `backups`.
use super::{dashboard, dashinfo};
use crate::engine::Level;
use crate::i18n::{tr, trf, trn};
use crate::widgets::ltr;
use andalus_core::safetynet::{self, Env, Found, Holds, Net, Report, State, Where};
use andalus_core::times;
use gtk::glib;

/// "2026-12-24 19:10:55" in this PC's time.
fn local(s: &str) -> Option<i64> {
    let (d, t) = s.split_once(' ')?;
    let mut n = d.split('-').chain(t.split(':')).map(|x| x.parse::<i32>().ok());
    let mut next = || n.next().flatten();
    let (y, mo, d, h, mi, s) = (next()?, next()?, next()?, next()?, next()?, next()?);
    glib::DateTime::from_local(y, mo, d, h, mi, f64::from(s)).ok().map(|t| t.to_unix())
}

/// This PC as the core is asked about it.
pub(super) fn env() -> Env {
    let root = std::env::var_os("ANDALUS_UPDATES_ROOT").filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    match root {
        Some(root) => Env { home: root.join("home"), root, fake: true, now: times::now(), local },
        None => Env { root: "/".into(), home: andalus_core::data::home(), fake: false, now: times::now(), local },
    }
}

/// How the three stand now. (Reads files: off the UI thread.)
pub fn read() -> Report {
    if dashinfo::fake() && std::env::var_os("ANDALUS_UPDATES_ROOT").is_none() { sample(times::now()) } else { safetynet::read(&env()) }
}

/// An invented PC: its programs are not here.
pub(super) fn made_up() -> bool {
    dashinfo::fake() || std::env::var_os("ANDALUS_UPDATES_ROOT").is_some()
}

/// (sign, how it stands, more about it)
pub(super) fn stands(f: &Found, now: i64) -> (Level, String, String) {
    let ago = |t: i64| dashboard::ago(now - t);
    let holds = f.holds(now);
    let level = match holds {
        Holds::Yes => Level::Ok,
        Holds::Weak | Holds::No => Level::Warn,
        Holds::Unknown => Level::Info,
    };
    let name = ltr(f.name);
    let n: &dyn std::fmt::Display = &name;
    let title = match &f.state {
        State::Last(t) => trf("net.last", &[n, &ago(*t)]),
        State::Failed(_) => trf("net.failed", &[n]),
        State::NeverRan => trf("net.never", &[n]),
        State::NotSetUp => trf("net.not_set", &[n]),
        State::Off(_) => trf("net.off", &[n]),
        State::Unknown => trf("net.unknown", &[n]),
    };
    let mut d = vec![];
    let old = if f.net == Net::System { safetynet::OLD_SYSTEM } else { safetynet::OLD_COPY };
    match &f.state {
        State::Last(t) if now - t > old => d.push(tr("net.old").to_string()),
        State::Failed(Some(t)) | State::Off(Some(t)) => d.push(trf("net.good_before", &[&ago(*t)])),
        State::Unknown => d.push(tr(if f.net == Net::System { "net.sys_na" } else { "net.note_na" }).trim_end_matches('.').to_string()),
        _ => {}
    }
    if f.state != State::NotSetUp {
        if let Some(c) = f.count {
            d.push(trn(if f.net == Net::Games { "net.saves" } else { "net.snaps" }, c, &[]));
        }
        d.extend(f.by_itself.map(|b| tr(if b { "net.by_itself" } else { "net.by_hand" }).to_string()));
        // (that the system's own lie beside it is said above, for all of them)
        match f.to {
            Where::SameDisk if f.net == Net::System => {}
            Where::SameDisk => d.push(tr("net.same").into()),
            Where::OtherDisk => d.push(tr("net.other").into()),
            Where::Away => d.push(tr("net.away").into()),
            Where::Elsewhere => d.push(tr("net.elsewhere").into()),
            Where::Unknown if f.net != Net::System => d.push(tr("net.where_na").into()),
            Where::Unknown => {}
        }
    }
    let d = d.join(" · ");
    // (a sentence begins large, whichever of them comes first)
    let mut c = d.chars();
    let d = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
    (level, title, d)
}

/// The line in "All checks" for the system's snapshots.
pub fn in_short(r: &Report, now: i64) -> (Level, String, String) {
    let best = r.list.iter().filter(|f| f.net == Net::System).min_by_key(|f| f.holds(now));
    let none = || (Level::Warn, tr("net.s_none").to_string(), tr("net.s_none_d").to_string());
    let Some(f) = best else { return none() };
    match (&f.state, f.holds(now)) {
        (State::Last(t), Holds::Weak) => (Level::Warn, trf("net.s_ok", &[&dashboard::ago(now - t)]), tr("net.s_old").into()),
        (State::Last(t), Holds::Yes) => (Level::Ok, trf("net.s_ok", &[&dashboard::ago(now - t)]), f.name.into()),
        (_, Holds::Unknown) => (Level::Info, tr("net.s_unknown").into(), f.name.into()),
        _ => none(),
    }
}

/// An invented PC (pictures): old snapshots, no copy of the files, saves that are kept.
fn sample(now: i64) -> Report {
    let f = |net, app, name, state, to, count, by_itself| Found { net, app, name, state, to, count, by_itself, desktop: "" };
    Report {
        list: vec![
            f(Net::System, "btrfs-assistant", "Snapper", State::Last(now - 21 * 86_400), Where::SameDisk, Some(34), Some(true)),
            f(Net::Games, "ludusavi", "Ludusavi", State::Last(now - 2 * 86_400), Where::OtherDisk, Some(18), None),
        ],
        btrfs: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_known_is_never_called_fine() {
        let now = 1_798_139_455;
        let f = |net, state, to| Found { net, app: "kup", name: "Kup", state, to, count: None, by_itself: None, desktop: "" };
        for s in [State::Unknown, State::NeverRan, State::NotSetUp, State::Off(Some(now)), State::Failed(Some(now)), State::Last(now - 30 * 86_400)] {
            assert_ne!(stands(&f(Net::Files, s.clone(), Where::OtherDisk), now).0, Level::Ok, "{s:?}");
            let r = Report { list: vec![f(Net::System, s.clone(), Where::SameDisk)], btrfs: true };
            assert_ne!(in_short(&r, now).0, Level::Ok, "{s:?}");
        }
        let same = stands(&f(Net::Files, State::Last(now - 60), Where::SameDisk), now);
        assert!(same.0 == Level::Warn && same.2.contains("lost with it"));
        assert_eq!(stands(&f(Net::Files, State::Last(now - 60), Where::OtherDisk), now).0, Level::Ok);
        assert_eq!(in_short(&Report::default(), now).0, Level::Warn);
    }
}
