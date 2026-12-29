//! The suggestions on the home page: a few settings that are not on here, now and then. They are an
//! offer and never a duty: no number on the rail, each can be put away for good, all can be switched
//! off, and a setting that was applied once is never offered again, whatever its check says.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many at a time.
const FEW: usize = 3;
/// A round stays this many days (it may be seen in passing the first time) …
const STAYS: i64 = 3;
/// … and the next one, with others, comes this many days after it began.
const EVERY: i64 = 14;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Suggest {
    pub off: bool,
    /// put away by the person, for good
    pub away: Vec<String>,
    /// what is offered now, and since which day (days since 1970)
    pub round: Vec<String>,
    pub since: i64,
    /// when each was offered last
    pub offered: BTreeMap<String, i64>,
}

/// What a setting is for and what one gets by it, in words that need no knowledge: the settings' own
/// names are for the page that lists them. Short enough for two lines on the home page.
pub fn words(id: &str) -> Option<(&'static str, &'static str)> {
    let has = |k: &str| crate::strings_more::home7::STRINGS.iter().find(|s| s.0 == k).map(|s| crate::i18n::tr(s.0));
    Some((has(&format!("offer.{id}"))?, has(&format!("offer.{id}.d"))?))
}

pub fn today() -> i64 {
    gtk::glib::real_time() / 86_400_000_000
}

impl Suggest {
    /// What to offer today of `left` (settings that are not on); `had`: applied here before.
    /// It starts a new round when it is time for one.
    pub fn now(&mut self, left: &[String], had: &[String], today: i64) -> Vec<String> {
        if self.off {
            return vec![];
        }
        let ok = |id: &String| left.contains(id) && !had.contains(id) && !self.away.contains(id);
        // (a clock that was wrong once must not keep them away for years)
        let age = today - self.since;
        if self.since == 0 || !(0..EVERY).contains(&age) {
            let mut can: Vec<&String> = left.iter().filter(|x| ok(x)).collect();
            if can.is_empty() {
                return vec![];
            }
            can.sort_by_key(|id| self.offered.get(*id).copied().unwrap_or(0));
            let round: Vec<String> = can.into_iter().take(FEW).cloned().collect();
            for id in &round {
                self.offered.insert(id.clone(), today);
            }
            self.round = round.clone();
            self.since = today;
            return round;
        }
        if age >= STAYS {
            return vec![];
        }
        self.round.iter().filter(|x| ok(x)).cloned().collect()
    }

    pub fn put_away(&mut self, id: &str) {
        if !self.away.iter().any(|x| x == id) {
            self.away.push(id.into());
        }
    }

    /// Not these now: others after the usual time.
    pub fn later(&mut self) {
        self.round.clear();
    }

    /// Switched on again: from the beginning, those put away too.
    pub fn switch(&mut self, on: bool) {
        *self = Suggest { off: !on, ..Default::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_is_offered_says_what_it_is_for() {
        let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data"));
        andalus_core::data::force_dir(dir);
        let all = andalus_core::tweaks::load().unwrap();
        let p = andalus_core::profile::Profile::find("andalus").unwrap();
        for id in p.tweaks.iter().filter(|id| !crate::pages::tweaks::FOLDED.contains(&id.as_str())) {
            let t = all.iter().find(|t| t.id == *id).unwrap();
            if t.choice.is_some() {
                continue;
            }
            assert!(words(id).is_some(), "{id} has no name for the home page");
            for (k, en, ar) in crate::strings_more::home7::STRINGS.iter().filter(|s| s.0 == format!("offer.{id}.d")) {
                assert!(en.chars().count() <= 76 && ar.chars().count() <= 76, "{k} is more than two lines");
            }
        }
    }

    fn ids(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn a_few_then_quiet_then_others() {
        let (mut s, left) = (Suggest::default(), ids("a b c d e"));
        assert_eq!(s.now(&left, &[], 100), ids("a b c"));
        assert_eq!(s.now(&left, &[], 102), ids("a b c"), "the same ones while they stay");
        for d in 103..114 {
            assert!(s.now(&left, &[], d).is_empty(), "quiet on day {d}");
        }
        assert_eq!(s.now(&left, &[], 114), ids("d e a"), "those not seen yet first");
    }

    #[test]
    fn what_was_applied_or_put_away_never_comes_back() {
        let (mut s, left) = (Suggest::default(), ids("a b c"));
        s.now(&left, &[], 100);
        s.put_away("a");
        // (b was applied, and its check still says "not on")
        for d in [100, 101, 114, 200, 900] {
            assert!(!s.now(&left, &ids("b"), d).iter().any(|x| x == "a" || x == "b"), "day {d}");
        }
        s.put_away("c");
        assert!(s.now(&left, &ids("b"), 2000).is_empty());
    }

    #[test]
    fn not_now_and_never() {
        let (mut s, left) = (Suggest::default(), ids("a b"));
        s.now(&left, &[], 100);
        s.later();
        assert!(s.now(&left, &[], 101).is_empty());
        assert_eq!(s.now(&left, &[], 114), ids("a b"));
        s.put_away("a");
        s.switch(false);
        assert!(s.now(&left, &[], 500).is_empty());
        s.switch(true);
        assert_eq!(s.now(&left, &[], 500), ids("a b"));
    }

    #[test]
    fn a_clock_set_back_does_not_silence_them() {
        let (mut s, left) = (Suggest::default(), ids("a"));
        s.now(&left, &[], 90_000);
        assert_eq!(s.now(&left, &[], 100), ids("a"));
    }
}
