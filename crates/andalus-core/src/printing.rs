//! Printing, as far as it is told in short: which printer is the usual one, and what waits.
//!
//! Read with CUPS' own `lpstat`. Asking it would start a CUPS that sleeps, so nothing is asked while it
//! is not running. What a job is called is private and is not kept.
//!
//! `ANDALUS_PRINT_FAKE=<folder>` stands in for it: `printers.txt` (`lpstat -p`), `default.txt`
//! (`lpstat -d`), `jobs.txt` (`lpstat -o`); without the folder's `printers.txt` CUPS sleeps.
use crate::phone::clean_name;
use crate::system::{have, output_c};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Printer {
    /// what CUPS calls it, and what people read ("Office_Laser" → "Office Laser")
    pub id: String,
    pub name: String,
    /// it takes no more work until it is told to go on
    pub stopped: bool,
    pub usual: bool,
    /// how many jobs wait for it, the one that prints among them
    pub jobs: usize,
}

fn parse(printers: &str, usual: &str, jobs: &str) -> Vec<Printer> {
    let usual = usual.rsplit_once(": ").map_or("", |x| x.1.trim());
    let line = |l: &str| {
        let (id, rest) = l.strip_prefix("printer ")?.split_once(' ')?;
        // "Office_Laser-12  sara  1024  Tue …": the number is ours, the printer's name may have a "-"
        let mine = |j: &&str| j.split_whitespace().next().and_then(|w| w.rsplit_once('-')).is_some_and(|(p, n)| p == id && n.bytes().all(|b| b.is_ascii_digit()));
        Some(Printer { id: id.into(), name: clean_name(&id.replace('_', " ")), stopped: rest.starts_with("disabled"), usual: id == usual, jobs: jobs.lines().filter(mine).count() })
    };
    printers.lines().filter_map(line).collect()
}

/// The printers set up here; None: CUPS is not here or sleeps.
pub fn read() -> Option<Vec<Printer>> {
    if let Some(d) = std::env::var_os("ANDALUS_PRINT_FAKE").filter(|v| !v.is_empty()).map(std::path::PathBuf::from) {
        let of = |f: &str| std::fs::read_to_string(d.join(f)).ok();
        return Some(parse(&of("printers.txt")?, &of("default.txt").unwrap_or_default(), &of("jobs.txt").unwrap_or_default()));
    }
    let awake = have("lpstat") && output_c("systemctl", &["is-active", "cups.service"], 3).is_some_and(|s| s.trim() == "active");
    if !awake {
        return None;
    }
    let ask = |a: &str| output_c("lpstat", &[a], 5).unwrap_or_default();
    Some(parse(&ask("-p"), &ask("-d"), &ask("-o")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lpstat_is_understood() {
        let p = "printer Office-Laser is idle.  enabled since Tue 29 Dec 2026\nprinter Photo_Ink disabled since Tue 29 Dec 2026 -\n\tPaused\n";
        let v = parse(p, "system default destination: Office-Laser\n", "Office-Laser-12  sara  1024  Tue\nOffice-Laser-13  sara  9  Tue\nPhoto_Ink-3  sara  9  Tue\n");
        assert_eq!((v[0].name.as_str(), v[0].usual, v[0].stopped, v[0].jobs), ("Office-Laser", true, false, 2));
        assert_eq!((v[1].name.as_str(), v[1].usual, v[1].stopped, v[1].jobs), ("Photo Ink", false, true, 1));
        assert!(parse("lpstat: No destinations added.\n", "no system default destination\n", "").is_empty());
    }
}
