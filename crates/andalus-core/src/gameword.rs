//! Will this game run? One answer out of two sources: the players on ProtonDB (a medal) and the
//! table of games with an anti-cheat.
//!
//! The worst answer wins, with one exception that people who play alone need: a game that runs well
//! and only refuses to be played online is not broken, and the word says so.
use crate::anticheat::{Verdict, Way};
use crate::gamedb::{Rating, Tier};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    /// players could not get it to run
    DoesNotRun,
    /// not online, and nobody says that it runs well alone
    NoOnline,
    /// it runs, but not online
    RunsAlone,
    /// there is something to do first, and we can say what
    Step(Way),
    /// it can be played, with problems
    May,
    /// it runs: some had to change a small thing, or only its anti-cheat is known to work
    Runs,
    /// it runs as it is
    RunsWell,
    Unknown,
}

/// What the list can be narrowed down to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Step,
    NoOnline,
    Problems,
}

impl Word {
    pub fn kind(self) -> Option<Kind> {
        match self {
            Word::Step(_) => Some(Kind::Step),
            Word::NoOnline | Word::RunsAlone => Some(Kind::NoOnline),
            Word::DoesNotRun | Word::May => Some(Kind::Problems),
            Word::Runs | Word::RunsWell | Word::Unknown => None,
        }
    }
}

/// `linux`: its makers have a version for Linux.
pub fn word(v: Verdict, r: Option<&Rating>, linux: bool) -> Word {
    let medal = r.and_then(Rating::now).filter(|t| *t != Tier::Pending);
    let well = linux || medal == Some(Tier::Platinum);
    match (v, medal) {
        // (our own guide knows more than an average)
        (Verdict::Setting(Way::Guide), _) => Word::Step(Way::Guide),
        // (the reports are about the Windows version when there is one for Linux)
        (_, Some(Tier::Borked)) if !linux => Word::DoesNotRun,
        (Verdict::NotOnline, Some(Tier::Gold)) => Word::RunsAlone,
        (Verdict::NotOnline, _) if well => Word::RunsAlone,
        (Verdict::NotOnline, _) => Word::NoOnline,
        (Verdict::Setting(w), _) => Word::Step(w),
        _ if well => Word::RunsWell,
        (_, Some(Tier::Silver | Tier::Bronze)) => Word::May,
        (_, Some(Tier::Gold)) | (Verdict::Works, _) => Word::Runs,
        _ => Word::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(tier: Tier) -> Option<Rating> {
        Some(Rating { tier: Some(tier), newer: None, reports: 9, at: 0 })
    }

    #[test]
    fn every_pair_has_one_word() {
        use Tier::*;
        use Verdict::*;
        let medals = [None, Some(Pending), Some(Platinum), Some(Gold), Some(Silver), Some(Bronze), Some(Borked)];
        let row = |v| medals.map(|m| word(v, m.and_then(r).as_ref(), false));
        let step = Word::Step(Way::Proton);
        assert_eq!(row(Unknown), [Word::Unknown, Word::Unknown, Word::RunsWell, Word::Runs, Word::May, Word::May, Word::DoesNotRun]);
        assert_eq!(row(Works), [Word::Runs, Word::Runs, Word::RunsWell, Word::Runs, Word::May, Word::May, Word::DoesNotRun]);
        assert_eq!(row(Setting(Way::Proton)), [step, step, step, step, step, step, Word::DoesNotRun]);
        // who plays alone sees that it runs; without good reports nothing is promised
        assert_eq!(row(NotOnline), [Word::NoOnline, Word::NoOnline, Word::RunsAlone, Word::RunsAlone, Word::NoOnline, Word::NoOnline, Word::DoesNotRun]);
        assert_eq!(row(Setting(Way::Guide)), [Word::Step(Way::Guide); 7]);
    }

    #[test]
    fn a_version_for_linux_counts_more_than_reports_about_the_other() {
        assert_eq!(word(Verdict::Unknown, r(Tier::Borked).as_ref(), true), Word::RunsWell);
        assert_eq!(word(Verdict::NotOnline, None, true), Word::RunsAlone);
    }

    #[test]
    fn the_newer_reports_count() {
        let mut x = Rating { tier: Some(Tier::Gold), newer: Some(Tier::Borked), reports: 900, at: 0 };
        assert_eq!(word(Verdict::Unknown, Some(&x), false), Word::DoesNotRun);
        x.newer = Some(Tier::Pending);
        assert_eq!(word(Verdict::Unknown, Some(&x), false), Word::Runs, "too few newer ones say nothing");
    }

    #[test]
    fn what_the_list_is_narrowed_to() {
        assert_eq!([Word::RunsAlone, Word::NoOnline, Word::May, Word::DoesNotRun, Word::Step(Way::Line), Word::Runs].map(Word::kind), [Some(Kind::NoOnline), Some(Kind::NoOnline), Some(Kind::Problems), Some(Kind::Problems), Some(Kind::Step), None]);
    }
}
