//! What happened to this PC lately, for Home: the last changes made here, the last update of the
//! system, and the disk when it filled or emptied noticeably. Only facts, only of the last month.
use super::dashboard::{ago, size};
use super::did;
use crate::i18n::{is_arabic, tr, trf, trn};
use andalus_core::sysupdates;
use andalus_core::updates::Env;
use std::collections::BTreeMap;

/// Older than this it is not "lately".
const MONTH: i64 = 30 * 86_400;
/// The disk is worth a line from so many bytes on, …
const MUCH: u64 = 5_000_000_000;
/// … against a day at least so long ago; and so long a day's number is kept.
const APART: i64 = 5;
const KEPT: i64 = 14;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// seconds since 1970
    pub at: i64,
    pub line: String,
    pub under: String,
    /// everything, for the tooltip
    pub all: String,
    /// the run behind it: it can be taken back
    pub run: Option<String>,
    /// where there is room for few, those with the low numbers are shown
    pub rank: usize,
}

/// Every day's number of the system's disk: day since 1970 -> bytes in use.
pub type Days = BTreeMap<i64, u64>;

/// Keep today's, let the old ones go.
pub fn keep(days: &mut Days, today: i64, used: u64) {
    days.insert(today, used);
    // (days to come: a clock that was wrong once)
    days.retain(|d, _| (today - KEPT..=today).contains(d));
}

/// How much more (or less) is in use than some days ago: (bytes, days).
fn grown(days: &Days, today: i64) -> Option<(i64, i64)> {
    let now = *days.get(&today)?;
    let (then, was) = days.range(..=today - APART).next_back()?;
    (now.abs_diff(*was) >= MUCH).then_some((now as i64 - *was as i64, today - then))
}

/// "Less motion, Sign-in screen and 3 more".
fn line(names: &[String]) -> String {
    let two = names[..names.len().min(2)].join(if is_arabic() { "، " } else { ", " });
    match names.len().saturating_sub(2) {
        0 => two,
        n => trn("fx.more", n, &[&two]),
    }
}

/// `changes`: run, names; newest first. `update`: when, how many packages.
fn items(changes: &[(String, Vec<String>)], update: Option<(i64, usize)>, days: &Days, now: i64) -> Vec<Item> {
    let mut v: Vec<Item> = vec![];
    for (i, (run, names)) in changes.iter().enumerate() {
        let Ok(at) = run.parse::<i64>() else { continue };
        v.push(Item { at, line: line(names), under: ago(now - at), all: names.join("\n"), run: (i == 0).then(|| run.clone()), rank: if i == 0 { 0 } else { i + 2 } });
    }
    if let Some((at, n)) = update {
        let under = trf("h7.two", &[&ago(now - at), &trn("p6.n_packages", n, &[])]);
        v.push(Item { at, line: tr("h7.updated").into(), all: under.clone(), under, run: None, rank: 1 });
    }
    if let Some((more, d)) = grown(days, now.div_euclid(86_400)) {
        let line = trf(if more > 0 { "h7.disk_more" } else { "h7.disk_less" }, &[&size(more.unsigned_abs())]);
        v.push(Item { at: now, all: line.clone(), line, under: trn("h7.in_days", d as usize, &[]), run: None, rank: 2 });
    }
    // (a clock set back: what lies ahead is no older than now)
    v.retain(|i| now - i.at < MONTH);
    v.sort_by_key(|i| (std::cmp::Reverse(i.at), i.rank));
    v
}

pub struct Lately {
    pub items: Vec<Item>,
    /// how many changes made here are in effect, however old (up to `most`)
    pub changes: usize,
}

/// As it was offered here, where it was.
fn name(t: did::Thing) -> String {
    t.setting().and_then(crate::suggest::words).map_or(t.name.clone(), |w| w.0.into())
}

/// Not on the UI thread.
pub fn read(most: usize, days: &Days) -> Lately {
    let changes: Vec<(String, Vec<String>)> = did::latest(most).into_iter().map(|(r, v)| (r, v.into_iter().map(name).collect())).collect();
    let update = sysupdates::last(&Env::here()).map(|u| (u.done, u.packages));
    Lately { items: items(&changes, update, days, andalus_core::times::now()), changes: changes.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;
    const NOW: i64 = 20_000 * DAY + 40_000;

    #[test]
    fn newest_first_and_nothing_old() {
        let c = |days: i64, n: &str| ((NOW - days * DAY).to_string(), vec![n.to_string()]);
        let v = items(&[c(1, "a"), c(3, "b"), c(40, "c")], Some((NOW - 2 * DAY, 214)), &Days::new(), NOW);
        assert_eq!(v.iter().map(|i| i.rank).collect::<Vec<_>>(), [0, 1, 3]);
        assert!(v[0].run.is_some() && v[1].run.is_none() && v[2].run.is_none(), "only the last one is taken back from here");
        assert!(v[1].under.contains("214"));
        assert!(items(&[c(40, "c")], Some((NOW - 31 * DAY, 3)), &Days::new(), NOW).is_empty());
    }

    #[test]
    fn two_names_and_the_rest_as_a_number() {
        let n = |k: usize| (0..k).map(|i| format!("n{i}")).collect::<Vec<_>>();
        assert!(line(&n(2)).ends_with("n1"));
        assert!(!line(&n(5)).contains("n2") && line(&n(5)).contains('3'));
    }

    #[test]
    fn the_disk_speaks_only_when_much_changed() {
        let gb = 1_000_000_000u64;
        let of = |l: &[(i64, u64)]| grown(&l.iter().map(|(ago, g)| (20_000 - ago, g * gb)).collect(), 20_000);
        assert_eq!(of(&[(7, 100), (0, 112)]), Some((12 * gb as i64, 7)));
        assert_eq!(of(&[(7, 112), (0, 100)]), Some((-12 * gb as i64, 7)));
        assert_eq!(of(&[(7, 100), (0, 104)]), None);
        assert_eq!(of(&[(4, 100), (0, 180)]), None, "too near");
        assert_eq!(of(&[(12, 100), (6, 110), (0, 118)]), Some((8 * gb as i64, 6)), "against the nearest of the old ones");
        let mut d = Days::from([(1, 1), (20_000 - 14, 2), (20_009, 3)]);
        keep(&mut d, 20_000, 9);
        assert_eq!(d.into_iter().collect::<Vec<_>>(), [(20_000 - 14, 2), (20_000, 9)]);
    }
}
