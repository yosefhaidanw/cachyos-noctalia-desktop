//! What removing a program means, asked of pacman before anybody is asked (it only looks): what
//! goes along because nothing else needs it, how much room it gives, or why it cannot go.
use crate::job::{protected, valid_package};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Goes {
    /// the packages it was about, those that are here
    pub packages: Vec<String>,
    /// what goes with them
    pub along: Vec<String>,
    /// bytes on the disk
    pub size: u64,
}

/// Why it stays.
#[derive(Debug, Clone, PartialEq)]
pub enum Stays {
    /// it is not here (any more)
    NotHere,
    /// these programs need it
    Needed(Vec<String>),
    /// the system needs it, or something that would go with it
    System(String),
    /// pacman's own words
    Other(String),
}

pub fn look(packages: &[String]) -> Result<Goes, Stays> {
    if let Some(p) = packages.iter().find(|p| !valid_package(p)) {
        return Err(Stays::Other(format!("{p:?}")));
    }
    let here: Vec<String> = packages.iter().filter(|p| crate::system::output("pacman", &["-Qq", "--", p], 10).is_some_and(|o| o.trim() == p.as_str())).cloned().collect();
    if here.is_empty() {
        return Err(Stays::NotHere);
    }
    // (the same question the helper asks itself before it removes anything)
    let o = Command::new("pacman").args(["-Rs", "--print", "--print-format", "%n\t%s", "--"]).args(&here).env("LC_ALL", "C").env_remove("LANGUAGE").stdin(Stdio::null()).output().map_err(|e| Stays::Other(e.to_string()))?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).to_string();
    read(here, o.status.success(), &text(&o.stdout), &text(&o.stderr))
}

fn read(here: Vec<String>, ok: bool, out: &str, err: &str) -> Result<Goes, Stays> {
    if !ok {
        let mut by: Vec<String> = err.lines().chain(out.lines()).filter_map(|l| l.split_once("' required by ").map(|x| x.1.trim().to_string())).collect();
        by.sort();
        by.dedup();
        return Err(if by.is_empty() { Stays::Other(err.lines().next().unwrap_or("pacman").trim_start_matches("error: ").to_string()) } else { Stays::Needed(by) });
    }
    let mut g = Goes { packages: here, ..Default::default() };
    for (n, s) in out.lines().filter_map(|l| l.split_once('\t')) {
        if protected(n) {
            return Err(Stays::System(n.to_string()));
        }
        g.size += s.trim().parse::<u64>().unwrap_or(0);
        if !g.packages.iter().any(|p| p == n) {
            g.along.push(n.to_string());
        }
    }
    Ok(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_pacman_says_is_understood() {
        let vlc = || vec!["vlc".to_string()];
        assert_eq!(read(vlc(), true, "vlc\t1000\nliba\t20\nlibb\t3\n", ""), Ok(Goes { packages: vlc(), along: vec!["liba".into(), "libb".into()], size: 1023 }));
        assert_eq!(read(vlc(), true, "vlc\t1000\nsystemd\t20\n", ""), Err(Stays::System("systemd".into())));
        let e = "error: failed to prepare transaction (could not satisfy dependencies)\n:: removing vlc breaks dependency 'vlc' required by b\n:: removing vlc breaks dependency 'libvlc.so=5-64' required by a\n:: removing vlc breaks dependency 'vlc' required by b\n";
        assert_eq!(read(vlc(), false, "", e), Err(Stays::Needed(vec!["a".into(), "b".into()])));
        assert_eq!(read(vlc(), false, "", "error: something else\n"), Err(Stays::Other("something else".into())));
        assert!(matches!(look(&["-Rdd".into()]), Err(Stays::Other(_))), "no option gets through");
    }
}
