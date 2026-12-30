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
}

impl Word {
    pub fn kind(self) -> Option<Kind> {
        match self {
            Word::Step(_) => Some(Kind::Step),
            Word::NoOnline | Word::RunsAlone => Some(Kind::NoOnline),
            Word::DoesNotRun | Word::May | Word::Runs | Word::RunsWell | Word::Unknown => None,
        }
    }
}

/// The game's place in ProtonDB's own order, as its page shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Medal {
    /// it has a version for Linux
    Native,
    Platinum,
    Gold,
    Silver,
    Bronze,
    Borked,
}

impl Medal {
    pub const ALL: [Medal; 6] = [Medal::Native, Medal::Platinum, Medal::Gold, Medal::Silver, Medal::Bronze, Medal::Borked];

    fn of(t: Tier) -> Option<Medal> {
        Some(match t {
            Tier::Platinum => Medal::Platinum,
            Tier::Gold => Medal::Gold,
            Tier::Silver => Medal::Silver,
            Tier::Bronze => Medal::Bronze,
            Tier::Borked => Medal::Borked,
            Tier::Pending => return None,
        })
    }
}

/// None: ProtonDB has none for it (or was not asked).
pub fn medal(r: Option<&Rating>, linux: bool) -> Option<Medal> {
    if linux { Some(Medal::Native) } else { r?.tier.and_then(Medal::of) }
}

/// What the newer reports say, where that is another medal than the one over all the years.
pub fn lately(r: Option<&Rating>, linux: bool) -> Option<Medal> {
    r?.newer.and_then(Medal::of).filter(|n| medal(r, linux).is_some_and(|m| m != Medal::Native && m != *n))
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

/// The launch option a remark of the table names, as a whole line for Steam: only when there is
/// exactly one, of the kinds Proton and its parts read, and with nothing in it a shell would act on.
/// (The remarks are other people's text, and Steam runs such a line.)
pub fn option_in(notes: &[String]) -> Option<String> {
    const OF: [&str; 7] = ["PROTON_", "WINE_", "DXVK_", "VKD3D_", "RADV_", "MESA_", "SteamDeck"];
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.,-".contains(&b));
    let mut all: Vec<&str> = notes
        .iter()
        .flat_map(|n| n.split(|c: char| c.is_whitespace() || "`'\"()<>".contains(c)))
        .map(|w| w.trim_end_matches(['.', ',', ';', ':']))
        .filter(|w| w.split_once('=').is_some_and(|(k, v)| OF.iter().any(|o| k.starts_with(o)) && plain(k) && plain(v)))
        .collect();
    all.sort_unstable();
    all.dedup();
    match all[..] {
        [one] => Some(format!("{one} %command%")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_is_read_from_a_remark_only_when_it_is_clear() {
        let o = |t: &str| option_in(&[t.to_string()]);
        assert_eq!(o("Requires `PROTON_USE_WINED3D=1 %command%` to start.").as_deref(), Some("PROTON_USE_WINED3D=1 %command%"));
        assert_eq!(o("Use SteamDeck=1.").as_deref(), Some("SteamDeck=1 %command%"));
        assert_eq!(o("PROTON_A=1 or PROTON_B=1"), None, "which one?");
        assert_eq!(o("PATH=/x and PROTON_LOG=$(reboot) and PROTON_X=1;reboot"), None);
        assert_eq!(o("Requires Proton GE"), None);
    }

    fn r(tier: Tier) -> Option<Rating> {
        Some(Rating { tier: Some(tier), newer: None, reports: 9, at: 0 })
    }

    #[test]
    fn the_medal_is_the_one_its_page_shows() {
        let mut x = Rating { tier: Some(Tier::Gold), newer: Some(Tier::Borked), reports: 900, at: 0 };
        assert_eq!((medal(Some(&x), false), lately(Some(&x), false)), (Some(Medal::Gold), Some(Medal::Borked)));
        assert_eq!((medal(Some(&x), true), lately(Some(&x), true)), (Some(Medal::Native), None));
        x.newer = Some(Tier::Gold);
        assert_eq!(lately(Some(&x), false), None);
        x.tier = Some(Tier::Pending);
        assert_eq!((medal(Some(&x), false), medal(None, false), medal(None, true)), (None, None, Some(Medal::Native)));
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
        assert_eq!([Word::RunsAlone, Word::NoOnline, Word::May, Word::DoesNotRun, Word::Step(Way::Line), Word::Runs].map(Word::kind), [Some(Kind::NoOnline), Some(Kind::NoOnline), None, None, Some(Kind::Step), None]);
    }
}
