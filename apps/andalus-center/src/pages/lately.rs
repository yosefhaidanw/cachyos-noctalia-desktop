//! The last changes in a few words, for Home: at most two names and how many more. Where a run left no
//! record of its own (old ones), core's `named` tells from its notes what it was about.
use super::did::{self, Names, Thing};
use crate::i18n::{app_name, is_arabic, lang, tr, trf, trn};
use andalus_core::catalog::Catalog;
use andalus_core::apply::read_journal;
use andalus_core::journal::Entry;
use andalus_core::named::{about, About, Place};
use andalus_core::tweaks::Tweak;

/// What the names are made from, read once.
struct Words {
    names: Names,
    tweaks: Vec<Tweak>,
    cat: Option<Catalog>,
}

impl Words {
    fn read() -> Words {
        Words { names: Names::read(), tweaks: andalus_core::tweaks::load().unwrap_or_default(), cat: Catalog::load().ok() }
    }

    /// The names of what these notes were about, and how many settings among them have none.
    fn of(&self, run: &str, entries: &[Entry]) -> (Vec<String>, usize) {
        // (a program that starts by itself: the page of the start knows its name)
        let (start, rest): (Vec<_>, Vec<_>) = entries.iter().cloned().partition(|e| e.kind.starts_with("autostart"));
        let mut v: Vec<String> = start.iter().flat_map(|e| self.names.of(run, std::slice::from_ref(e))).map(|t| t.name).collect();
        let mut nameless = 0;
        for a in about(&rest, &self.tweaks) {
            match a {
                About::Tweak(id) => v.push(self.names.setting(&id, &id)),
                About::Look(g) => match andalus_core::look::load().ok().and_then(|k| k.choices.iter().find(|c| c.id == g).map(|c| c.name_in(lang()).to_string())) {
                    Some(n) => v.push(n),
                    None => nameless += 1,
                },
                About::Packages(p) => v.extend(self.packages(&p, "fx.app_in", "h7.pk_in")),
                About::Removed(p) => v.extend(self.packages(&p, "fx.app_out", "h7.pk_out")),
                About::Place(p) => v.push(place(p).into()),
                About::Other => nameless += 1,
            }
        }
        let mut seen = std::collections::HashSet::new();
        v.retain(|n| seen.insert(n.clone()));
        (v, nameless)
    }

    /// The apps by their names; packages that are no app are counted (a single one has its own name).
    fn packages(&self, p: &[String], one: &'static str, many: &'static str) -> Vec<String> {
        let app = |n: &String| self.cat.as_ref()?.apps.iter().find(|a| a.packages.pacman.contains(n) || a.packages.aur.contains(n)).map(app_name);
        let mut v: Vec<String> = p.iter().filter_map(app).map(|n| trf(one, &[&n])).collect();
        let rest: Vec<&String> = p.iter().filter(|n| app(n).is_none()).collect();
        match rest.as_slice() {
            [] => (),
            [n] => v.push(trf(one, &[&crate::widgets::ltr(n)])),
            _ => v.push(trn(many, rest.len(), &[])),
        }
        v
    }
}

fn place(p: Place) -> &'static str {
    tr(match p {
        Place::Login => "or.login",
        Place::Fonts => "or.fonts",
        Place::Pointer => "h7.pointer",
        Place::Switcher => "h7.switcher",
        Place::Keyboard => "dev.keyboard",
        Place::Screens => "dev.screens",
        Place::Power => "mode.title",
        Place::Firewall => "hist.k_firewall",
        Place::DefaultApps => "h7.defaults",
        Place::Bluetooth => "h7.bluetooth",
    })
}

/// "Less motion, Sign-in screen and 3 more"; "3 settings changed" when none has a name.
fn line(names: &[String], nameless: usize) -> String {
    if names.is_empty() {
        return trn("h7.changed", nameless, &[]);
    }
    let two = names[..names.len().min(2)].join(if is_arabic() { "، " } else { ", " });
    match names.len().saturating_sub(2) + nameless {
        0 => two,
        n => trn("fx.more", n, &[&two]),
    }
}

/// The runs in effect, newest first: the run, the line, and every name for the tooltip.
/// Not on the UI thread.
pub fn lately(most: usize) -> Vec<(String, String, String)> {
    let (runs, w, journal) = (did::latest(most), Words::read(), read_journal());
    let one = |(run, things): (String, Vec<Thing>)| {
        let (names, nameless) = if w.names.of(&run, &[]).is_empty() { w.of(&run, &did::entries(&journal, &run)) } else { (things.into_iter().map(|t| t.name).collect(), 0) };
        let all = if names.is_empty() { line(&names, nameless) } else { names.join("\n") };
        (run, line(&names, nameless), all)
    };
    runs.into_iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_has_a_name_or_is_counted() {
        andalus_core::data::force_dir(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")));
        let w = Words { names: Names::read(), ..Words::read() };
        let e = |k: &str, key: &str| Entry::new("no-such-run", k, key, None);
        let of = |l: &[Entry]| w.of("no-such-run", l);
        let old = of(&[e("file", "/var/lib/andalus/login-screen.conf"), e("kconfig", "kdeglobals|KDE|AnimationDurationFactor"), e("kconfig", "somerc|A|b"), e("packages", "vlc")]);
        assert_eq!((old.0[0].as_str(), old.0.len(), old.1), (tr("or.login"), 3, 1));
        assert!(!old.0.iter().any(|n| n.contains(".conf") || n.contains('|')), "{old:?}");
        // two names and the rest as a number
        let l = line(&old.0, old.1);
        assert!(l.contains(&old.0[1]) && !l.contains(&old.0[2]) && l.contains('2'), "{l}");
        assert_eq!(line(&[], 3), trn("h7.changed", 3, &[]));
        assert_eq!(line(&old.0[..2], 0).matches(&old.0[1]).count(), 1);
    }
}
