//! The line of `/etc/nsswitch.conf` that says how this PC finds the address of a name.
//!
//! Printers in the network are called `something.local`. nss-mdns knows such names, but only when
//! the line asks it, and CachyOS' own line does not: the printer is found and nothing can print on
//! it. [`insert`] adds the two words the Arch wiki names, [`take_out`] takes exactly these out
//! again. Nothing else of the file changes, and nothing in here is anyone's choice: the words and
//! the path are fixed. A line of a form that is not known here is left alone.
use std::path::Path;

pub const FILE: &str = "/etc/nsswitch.conf";
/// The journal's name for it, with [`FILE`] as the key.
pub const KIND: &str = "printer_names";
/// What nss-mdns brings, and the two words need.
pub const MODULE: &str = "/usr/lib/libnss_mdns_minimal.so.2";
const WORDS: &str = "mdns_minimal [NOTFOUND=return] ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Names {
    /// our words are in it, as we write them
    Ours,
    /// nss-mdns is asked already, in someone's own way
    Asked,
    /// a line we know, without it
    Without,
    /// a line of another form, two of them, or none
    Strange,
}

/// The `hosts:` line: where it begins and ends in the file. None: there is not exactly one.
fn line(text: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    let mut found = None;
    for l in text.split_inclusive('\n') {
        // (as glibc reads it: blanks before the name are allowed, and before the colon)
        if l.trim_start().strip_prefix("hosts").is_some_and(|r| r.trim_start().starts_with(':')) && found.replace((at, at + l.trim_end_matches('\n').len())).is_some() {
            return None;
        }
        at += l.len();
    }
    found
}

/// The words after `hosts:` and where each begins in `l`.
fn words(l: &str) -> Vec<(usize, &str)> {
    let from = l.find(':').map_or(l.len(), |c| c + 1);
    let mut v = vec![];
    let mut start = None;
    for (i, c) in l.char_indices().skip_while(|(i, _)| *i < from).chain([(l.len(), ' ')]) {
        match (c.is_ascii_whitespace(), start) {
            (true, Some(s)) => {
                v.push((s, &l[s..i]));
                start = None;
            }
            (false, None) => start = Some(i),
            _ => {}
        }
    }
    v
}

fn asks_mdns(w: &str) -> bool {
    w.starts_with("mdns")
}

/// Where our words go in this line: before `resolve`, or before `dns` where there is no `resolve`.
/// None: not a form we know.
fn place(l: &str) -> Option<usize> {
    let w = words(l);
    let known = |i: usize| match w[i].1 {
        "files" | "mymachines" | "myhostname" | "libvirt" | "libvirt_guest" | "resolve" | "dns" => true,
        "[!UNAVAIL=return]" => i > 0 && w[i - 1].1 == "resolve",
        _ => false,
    };
    let once = |s: &str| w.iter().filter(|x| x.1 == s).count() < 2;
    if !(0..w.len()).all(known) || !once("resolve") || !once("dns") {
        return None;
    }
    let of = |s: &str| w.iter().position(|x| x.1 == s);
    let i = match (of("resolve"), of("dns")) {
        // (something that asks the network first would be in the way)
        (Some(r), Some(d)) if d < r => return None,
        (Some(r), _) => r,
        (None, d) => d?,
    };
    Some(w[i].0)
}

/// Where our words stand in `l`, when they are the only ones about mDNS and at the place we give them.
fn ours(l: &str) -> Option<usize> {
    let w = words(l);
    let at = w.iter().position(|x| asks_mdns(x.1))?;
    let (s, next) = (w[at].0, w.get(at + 2)?.1);
    (w.iter().filter(|x| asks_mdns(x.1)).count() == 1 && l[s..].starts_with(WORDS) && matches!(next, "resolve" | "dns") && w[at + 2].0 == s + WORDS.len()).then_some(s)
}

pub fn of(text: &str) -> Names {
    let Some((a, b)) = line(text) else { return Names::Strange };
    let l = &text[a..b];
    if ours(l).is_some() {
        Names::Ours
    } else if words(l).iter().any(|w| asks_mdns(w.1)) {
        Names::Asked
    } else if place(l).is_some() {
        Names::Without
    } else {
        Names::Strange
    }
}

/// The file with our words in it. None unless it is [`Names::Without`] them.
pub fn insert(text: &str) -> Option<String> {
    let (a, b) = line(text)?;
    if words(&text[a..b]).iter().any(|w| asks_mdns(w.1)) {
        return None;
    }
    let at = a + place(&text[a..b])?;
    Some(format!("{}{WORDS}{}", &text[..at], &text[at..]))
}

/// The file without our words. None unless they are still as we wrote them.
pub fn take_out(text: &str) -> Option<String> {
    let (a, b) = line(text)?;
    let at = a + ours(&text[a..b])?;
    Some(format!("{}{}", &text[..at], &text[at + WORDS.len()..]))
}

/// How it is on this PC.
pub fn now() -> Names {
    std::fs::read_to_string(FILE).map_or(Names::Strange, |t| of(&t))
}

/// Can names in `.local` be asked for? (the line alone does not do it)
pub fn asked() -> bool {
    matches!(now(), Names::Ours | Names::Asked) && Path::new(MODULE).exists()
}

/// For the journal: `ours`, `other`, or nothing.
pub fn live(text: &str) -> Option<String> {
    match of(text) {
        Names::Ours => Some("ours".into()),
        Names::Asked | Names::Strange => Some("other".into()),
        Names::Without => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CACHYOS: &str = "# Name Service Switch configuration file.\n# See nsswitch.conf(5) for details. hosts: here is no line\n\npasswd: files systemd\nhosts: mymachines resolve [!UNAVAIL=return] files myhostname dns\nnetworks: files\n\nprotocols: files";

    #[test]
    fn the_words_go_in_and_out_and_nothing_else_moves() {
        let new = insert(CACHYOS).unwrap();
        assert_eq!(new, CACHYOS.replace("mymachines resolve", "mymachines mdns_minimal [NOTFOUND=return] resolve"));
        assert_eq!((of(CACHYOS), of(&new)), (Names::Without, Names::Ours));
        assert_eq!(insert(&new), None, "never twice");
        assert_eq!(take_out(&new).as_deref(), Some(CACHYOS));
        assert_eq!(take_out(CACHYOS), None);
        // blanks and the rest of the file as they were, whatever they are
        for l in ["hosts:\tfiles   dns\t \r\nx", "  hosts : files dns", "hosts:dns", "hosts: files myhostname resolve\n", "hosts: files mymachines libvirt_guest dns # no"] {
            match insert(l) {
                Some(n) => assert_eq!(take_out(&n).as_deref(), Some(l)),
                None => assert!(l.contains('#'), "{l}"),
            }
        }
        assert_eq!(insert("hosts: files dns\n").unwrap(), "hosts: files mdns_minimal [NOTFOUND=return] dns\n");
    }

    #[test]
    fn a_line_with_it_or_of_another_form_is_left_alone() {
        for l in ["hosts: files mdns4_minimal [NOTFOUND=return] dns", "hosts: files dns mdns", "hosts: mdns_minimal [NOTFOUND=return]  resolve", "hosts: mdns_minimal resolve dns"] {
            assert_eq!((of(l), insert(l), take_out(l)), (Names::Asked, None, None), "{l}");
        }
        for l in [
            "",
            "passwd: files\n",
            "#hosts: files dns\n",
            "hosts:\n",
            "hosts: files myhostname\n",
            "hosts: files wins dns\n",
            "hosts: files [NOTFOUND=return] dns\n",
            "hosts: dns resolve\n",
            "hosts: files dns dns\n",
            "hosts: files dns # mine\n",
            "hosts: files dns\nhosts: files resolve\n",
        ] {
            assert_eq!((of(l), insert(l), take_out(l)), (Names::Strange, None, None), "{l}");
        }
    }

    #[test]
    fn only_our_words_are_taken_out() {
        let new = insert(CACHYOS).unwrap();
        // someone's own words beside them stay
        let more = new.replace("myhostname dns", "myhostname wins dns");
        assert_eq!(take_out(&more).unwrap(), CACHYOS.replace("myhostname dns", "myhostname wins dns"));
        // changed or moved: theirs now
        for other in [new.replace("mdns_minimal", "mdns4_minimal"), new.replace("[NOTFOUND=return]", "[NOTFOUND=continue]"), new.replace("resolve [", "files ["), new.replace("dns\n", "mdns dns\n")] {
            assert_eq!(take_out(&other), None, "{other}");
            assert_eq!(live(&other).as_deref(), Some("other"));
        }
        assert_eq!((live(CACHYOS), live(&new).as_deref()), (None, Some("ours")));
    }
}
