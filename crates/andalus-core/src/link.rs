//! How good the connection is, in words a person understands, without a speed test: the signal, the
//! band, and how soon the router answers. The link's rate is left out on purpose: on a healthy but
//! idle Wi-Fi link it falls to a twentieth, and would only frighten.
//!
//! Nothing goes to the internet. The router is asked with five small packets, and not even that
//! while a game runs: a lost packet there is a stutter.
use std::path::Path;

/// `NetworkManager` gives the strength as 0..100: the signal in dBm, plus 120 (its
/// `nl80211_xbm_to_percent`). The limits are those of [`crate::ttest::signal_quality`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Signal {
    Weak,
    Fair,
    Good,
    Excellent,
}

impl Signal {
    pub fn of(strength: u8) -> Signal {
        match strength {
            65.. => Signal::Excellent,
            53.. => Signal::Good,
            45.. => Signal::Fair,
            _ => Signal::Weak,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Band {
    G2,
    G5,
    G6,
}

impl Band {
    pub fn of(mhz: u32) -> Band {
        match mhz {
            0..3000 => Band::G2,
            3000..5925 => Band::G5,
            _ => Band::G6,
        }
    }
}

/// How the router answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Router {
    Quick,
    Slow,
    /// not asked (a game runs), or it never answers such a question, as many do
    Unsaid,
}

/// Longer than this at best (ms), and the router is called slow.
const SLOW: f64 = 20.0;

/// The best of the answers counts, not the average: Wi-Fi sleeps between packets.
fn answer(p: &crate::ttest::Ping) -> Router {
    match p.min_ms {
        _ if p.received == 0 => Router::Unsaid,
        _ if p.received + 2 <= p.sent => Router::Slow,
        Some(ms) if ms >= SLOW => Router::Slow,
        Some(_) => Router::Quick,
        None => Router::Unsaid,
    }
}

/// Ask the router. About a second: not on the UI thread.
pub fn router(gateway: std::net::Ipv4Addr) -> Router {
    if game_runs(Path::new("/proc")) {
        return Router::Unsaid;
    }
    crate::ttest::ping(&gateway.to_string(), 5).0.map_or(Router::Unsaid, |p| answer(&p))
}

/// Does a game that Steam started, or one under gamemode or Wine, run now?
pub fn game_runs(proc: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(proc) else { return false };
    rd.flatten().filter(|e| e.file_name().to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))).any(|e| {
        let Ok(line) = std::fs::read(e.path().join("cmdline")) else { return false };
        let mut words = line.split(|b| *b == 0);
        let first = words.next().unwrap_or_default();
        let name = first.rsplit(|b| *b == b'/' || *b == b'\\').next().unwrap_or_default();
        words.next() == Some(b"SteamLaunch") || name == b"gamemoderun" || name == b"wineserver" || name == b"wineserver64"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ttest::{parse_ping, signal_quality};

    #[test]
    fn the_words_are_those_of_the_test_in_help() {
        for dbm in -90..=-30 {
            let s = Signal::of((dbm + 120) as u8);
            assert_eq!(format!("{s:?}").to_lowercase(), signal_quality(dbm).1, "{dbm} dBm");
        }
    }

    #[test]
    fn bands() {
        assert_eq!([2412, 2484, 5180, 5885, 5955, 7115].map(Band::of), [Band::G2, Band::G2, Band::G5, Band::G5, Band::G6, Band::G6]);
    }

    #[test]
    fn the_routers_answer() {
        let ping = |sent: u32, got: u32, best: &str| {
            let end = if got > 0 { format!("rtt min/avg/max/mdev = {best}/16.0/40.5/17.7 ms\n") } else { String::new() };
            answer(&parse_ping(&format!("{sent} packets transmitted, {got} received, {}% packet loss, time 803ms\n{end}", (sent - got) * 100 / sent)).unwrap())
        };
        assert_eq!(ping(5, 5, "1.4"), Router::Quick, "a sleepy link is not a slow router");
        assert_eq!(ping(5, 4, "1.4"), Router::Quick);
        assert_eq!(ping(5, 3, "1.4"), Router::Slow);
        assert_eq!(ping(5, 5, "35.0"), Router::Slow);
        assert_eq!(ping(5, 0, ""), Router::Unsaid, "many routers never answer");
    }

    #[test]
    fn no_question_while_a_game_runs() {
        let d = crate::scratch::Scratch::new("link-proc");
        let put = |pid: &str, line: &str| {
            std::fs::create_dir_all(d.join(pid)).unwrap();
            std::fs::write(d.join(pid).join("cmdline"), line).unwrap();
        };
        put("1", "/usr/lib/systemd/systemd\0");
        put("20", "steam\0-silent\0");
        assert!(!game_runs(&d));
        put("30", "/x/reaper\0SteamLaunch\0AppId=1\0--\0game\0");
        assert!(game_runs(&d));
    }
}
