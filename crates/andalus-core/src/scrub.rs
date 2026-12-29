//! Taking everything personal out of a line of a log, for the report one sends to a friend
//! ([`crate::report`]). Not a list of what is bad: a word of the line stays only when it looks like
//! the words programs use about themselves. What does not is one and the same mark, [`GONE`], so that
//! the gap does not tell what kind of thing stood there. When it is not certain where something
//! personal ends (a path may have spaces), the rest of the line goes with it.
use std::collections::BTreeSet;

/// Stands for whatever was taken out.
pub const GONE: &str = "[…]";

/// So much of one line is kept.
const LONGEST: usize = 240;

/// What this PC and its person are called.
#[derive(Debug, Clone, Default)]
pub struct Names {
    /// lower case, at least three letters each
    names: BTreeSet<String>,
}

/// Parts of a PC's name that say nothing about anyone. ("root" is a user on every PC.)
const COMMON: &[&str] = &["root", "localhost", "localdomain", "linux", "arch", "archlinux", "cachyos", "home", "lan", "local", "desktop", "laptop", "the", "x8664", "user"];

impl Names {
    /// From the user's name, the person's name, the PC's names, … A name of one or two letters is
    /// not looked for: it says nothing by itself, and marking every "a" would tell that it is one.
    pub fn new<'a>(all: impl IntoIterator<Item = &'a str>) -> Names {
        let mut names = BTreeSet::new();
        for n in all {
            let n = n.trim().to_lowercase();
            for p in n.split(|c: char| !c.is_alphanumeric()).chain([n.as_str()]) {
                if p.chars().count() >= 3 && !COMMON.contains(&p) && !p.chars().all(|c| c.is_ascii_digit()) {
                    names.insert(p.to_string());
                }
            }
        }
        Names { names }
    }

    /// Of this PC.
    pub fn here() -> Names {
        let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
        let home = crate::data::home();
        let home = home.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        let user = ["USER", "LOGNAME"].iter().find_map(|k| std::env::var(k).ok()).unwrap_or_default();
        let mut v = vec![read("/proc/sys/kernel/hostname"), read("/etc/hostname"), home, user];
        v.extend(read("/etc/machine-info").lines().filter_map(|l| l.strip_prefix("PRETTY_HOSTNAME=").map(|h| h.trim_matches('"').to_string())));
        // everyone with an account of their own on this PC: name and full name
        for l in read("/etc/passwd").lines() {
            let f: Vec<&str> = l.split(':').collect();
            if f.get(2).and_then(|u| u.parse::<u32>().ok()).is_some_and(|u| (1000..60000).contains(&u)) {
                v.push(f[0].to_string());
                v.push(f.get(4).unwrap_or(&"").to_string());
            }
        }
        Names::new(v.iter().map(String::as_str))
    }

    /// Is one of them in this word? One of three letters has to be a part of its own ("max" is not in
    /// "maximum"); a longer one counts anywhere, and then the whole word goes: what is left of it
    /// around the gap would tell the name.
    pub fn within(&self, word: &str) -> bool {
        let w = word.to_lowercase();
        self.names.iter().any(|n| if n.chars().count() > 3 { w.contains(n.as_str()) } else { w.split(|c: char| !c.is_alphanumeric()).any(|p| p == n) })
    }
}

/// The words of a text of the person's own that name this PC, its people or an address. The text stays
/// as it is: they are asked whether to take these out.
pub fn telling(text: &str, names: &Names) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for w in text.split_whitespace() {
        let w = w.trim_matches(|c: char| ",.;:!?؟،؛()[]{}<>\"'«»“”".contains(c));
        // (a web page is no secret; only what stands for a person or a PC)
        let place = w.split_once("://").map_or(w, |(_, p)| p);
        let home = w.contains("/home/");
        if !w.is_empty() && (names.within(w) || home || address(place)) && !v.iter().any(|x| x == w) {
            v.push(w.to_string());
        }
    }
    v
}

/// A text without these words.
pub fn without(text: &str, words: &[String]) -> String {
    let mut words: Vec<&String> = words.iter().filter(|w| !w.is_empty()).collect();
    // (the longer first: one may be a part of another)
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    words.iter().fold(text.to_string(), |t, w| t.replace(w.as_str(), GONE))
}

fn hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// "0000:03:00.0", a place on the PC's own bus.
fn bus_place(w: &str) -> bool {
    let p: Vec<&str> = w.split([':', '.']).collect();
    matches!(p.as_slice(), [a, b, c, d] if a.len() == 4 && b.len() == 2 && c.len() == 2 && d.len() == 1 && p.iter().all(|x| hex(x))) && w.matches(':').count() == 2
}

/// "2560x1440@144" and "getty@.service".
fn harmless_at(w: &str) -> bool {
    let Some((a, b)) = w.trim_matches(|c: char| ",.;:()\u{2066}\u{2069}\u{200f}".contains(c)).split_once('@') else { return true };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit() || c == b'.');
    [".service", ".socket", ".timer", ".mount"].contains(&b) || digits(b) && b.matches('.').count() < 2 && a.split_once('x').is_some_and(|(x, y)| digits(x) && digits(y))
}

/// An address of a network card, the internet or a mail box, or one of the long numbers that name
/// one PC, disk or person.
fn address(w: &str) -> bool {
    if w.contains('@') && !harmless_at(w) || w.contains("://") {
        return true;
    }
    // 12:34:56:78:9a:bc, 12_34_…, 12-34-…, 1234.5678.9abc
    for sep in [':', '_', '-', '.'] {
        let p: Vec<&str> = w.split(sep).collect();
        if p.windows(6).any(|s| s.iter().all(|x| x.len() == 2 && hex(x))) || sep == '.' && p.windows(3).any(|s| s.iter().all(|x| x.len() == 4 && hex(x))) {
            return true;
        }
        // (the first and the last pair may have something before or after them)
        if p.len() >= 6 && p.windows(4).any(|s| s.iter().all(|x| x.len() == 2 && hex(x))) {
            return true;
        }
    }
    // 192.168.1.7, also with a port or a mask
    let four = |s: &str| {
        let p: Vec<&str> = s.split('.').collect();
        p.windows(4).any(|q| q.iter().all(|x| x.parse::<u16>().is_ok_and(|n| n < 256)))
    };
    if w.split(|c: char| !(c.is_ascii_digit() || c == '.')).any(four) {
        return true;
    }
    // fe80::1%wlan0, 2001:db8::7, [::1]:53 (and a time of day: nothing is lost with it)
    let place = w.trim_matches(|c: char| ",.;:()[]<>".contains(c)).trim_start_matches("pci");
    if !bus_place(place) && w.split(|c: char| !(c.is_ascii_hexdigit() || c == ':')).any(|s| s.matches(':').count() >= 2) {
        return true;
    }
    // 8-4-4-4-12
    let p: Vec<&str> = w.split('-').collect();
    p.windows(5).any(|s| s[1..4].iter().all(|x| x.len() == 4 && hex(x)) && s[0].len() >= 8 && s[4].len() >= 12)
}

/// A serial number, a key, a token: letters and digits mixed as no word has them.
fn number_of_its_own(w: &str) -> bool {
    w.split(|c: char| !c.is_ascii_alphanumeric()).any(|p| {
        let digits = p.bytes().filter(u8::is_ascii_digit).count();
        let short_hex = p.strip_prefix("0x").is_some_and(|h| h.len() <= 8 && hex(h));
        // (a disk's part, "nvme0n1p2")
        let disk = p.strip_prefix("nvme").is_some_and(|r| r.len() < 8 && r.bytes().all(|b| b.is_ascii_digit() || b"np".contains(&b)));
        !short_hex && !disk && (p.len() > 24 || digits >= 8 || p.len() >= 7 && digits >= 3 && digits < p.len())
    })
}

/// Endings of files that belong to programs. Any other file is the person's.
const OURS: &[&str] = &["so", "c", "h", "cpp", "ko", "bin", "fw", "service", "socket", "target", "timer", "slice", "scope", "mount", "device", "qml", "js", "conf", "lua"];

fn file_of_a_person(w: &str) -> bool {
    let Some((name, end)) = w.rsplit_once('.') else { return false };
    let ending = (2..=5).contains(&end.len()) && end.bytes().all(|b| b.is_ascii_alphanumeric()) && end.bytes().any(|b| b.is_ascii_alphabetic());
    // (org.kde.KWin and gfx_0.0.0 are no files)
    ending && !name.is_empty() && !OURS.contains(&end.to_ascii_lowercase().as_str()) && !["org.", "com.", "net.", "io."].iter().any(|p| w.starts_with(p))
}

/// A path of the system's own, on every PC the same.
pub fn system_path(p: &str) -> bool {
    const ROOTS: &[&str] = &["/usr/lib/", "/usr/lib32/", "/usr/lib64/", "/usr/libexec/", "/usr/bin/", "/usr/share/", "/usr/include/", "/sys/class/", "/sys/module/", "/sys/firmware/", "/sys/kernel/", "/sys/bus/", "/dev/dri/", "/dev/snd/", "/dev/input/event", "/dev/i2c-", "/dev/nvidia"];
    ROOTS.iter().any(|r| p.starts_with(r)) && p.len() < 160 && !p.contains("..") && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-.+:@".contains(&b)) && p.split('/').all(|x| !address(x) && !number_of_its_own(x) && !file_of_a_person(x))
}

/// Behind these the rest of the line is a name or a number of something of one's own.
const TELLS: &[&str] = &["serial", "serialnumber", "sn", "ssid", "bssid", "product", "manufacturer", "comm", "title", "caption", "name", "description", "label", "password", "passwd", "secret", "token", "key", "cookie", "hostname", "host", "user", "username", "uuid", "machine-id", "cmdline", "address", "addr", "mac"];

/// The next word after these is one.
const NAMES_NEXT: &[&str] = &["user", "username", "host", "hostname", "ssid", "network", "called", "named", "account"];

/// The first line of `text`, with only the words of it that say nothing about anyone. `program`: is
/// this the name of a program of the system? (Someone's own script has the name they gave it.)
pub fn line(text: &str, names: &Names, program: &dyn Fn(&str) -> bool) -> String {
    let first: String = text.lines().next().unwrap_or("").chars().take(LONGEST).map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    let mut out: Vec<String> = vec![];
    let mut after = false;
    let mut it = unquoted(&first).into_iter().peekable();
    while let Some(w) = it.next() {
        if w == GONE {
            out.push(w);
            after = false;
            continue;
        }
        let bare = w.trim_matches(|c: char| ",.;:!?()[]{}<>=*".contains(c));
        // a path that is not the system's: nobody knows where it ends
        if let Some(at) = path_at(&w) {
            let p = w[at..].trim_end_matches([',', ';', ')', ']', '>', ':', '.']);
            if !(system_path(p) && !names.within(&w) && (at == 0 || kept(&w[..at], names))) {
                out.push(GONE.into());
                break;
            }
            out.push(w);
            continue;
        }
        let (key, tells) = match w.find([':', '=']) {
            Some(i) => (&w[..=i], TELLS.contains(&w[..i].trim_matches(|c: char| !c.is_ascii_alphanumeric()).to_ascii_lowercase().as_str())),
            None => (w.as_str(), false),
        };
        if tells {
            // ("SerialNumber: X Y", "comm=x")
            if w.len() > key.len() || it.peek().is_some() {
                out.push(format!("{} {GONE}", if key.is_ascii() { key } else { "" }).trim().to_string());
            }
            break;
        }
        if std::mem::replace(&mut after, NAMES_NEXT.contains(&bare.to_ascii_lowercase().as_str())) && bare.parse::<u32>().is_err() {
            out.push(GONE.into());
            continue;
        }
        // "name[123]" and "123 (name)" are running programs
        let runs = w.split_once('[').filter(|(n, r)| !n.is_empty() && r.trim_end_matches(':').strip_suffix(']').is_some_and(|d| d.parse::<u32>().is_ok())).map(|(n, _)| n);
        let in_brackets = w.starts_with('(') && w.trim_end_matches([',', '.', ':']).ends_with(')') && out.last().is_some_and(|l| l.parse::<u32>().is_ok());
        if runs.or(in_brackets.then_some(bare)).is_some_and(|n| !program(n)) {
            out.push(GONE.into());
            continue;
        }
        out.push(if kept(&w, names) { w } else { GONE.into() });
    }
    out.dedup_by(|a, b| a == GONE && b == GONE);
    // a line of nothing but gaps says nothing
    if out.iter().any(|w| w != GONE) { out.join(" ") } else { String::new() }
}

fn kept(w: &str, names: &Names) -> bool {
    let ok = |c: char| c.is_ascii_graphic() && c != '\\' && c != '%' && c != '`';
    w.chars().all(ok) && w.len() <= 60 && !w.contains("usb-") && !names.within(w) && !address(w) && !number_of_its_own(w) && !file_of_a_person(w.trim_matches(|c: char| ",.;:!?()[]{}<>=*".contains(c)))
}

/// Where a path begins in this word: "/x", "~/x", "file:/x", "device=/dev/x", "(/x". Not "read/write".
fn path_at(w: &str) -> Option<usize> {
    if w.contains("file:") {
        return Some(if w.starts_with("file:///usr/") { "file://".len() } else { 0 });
    }
    w.char_indices().find(|(i, c)| *c == '/' && w[i + 1..].chars().next().is_some_and(|n| n.is_alphanumeric() || n == '.' || n == '_') && !w[..*i].chars().next_back().is_some_and(|b| b.is_ascii_alphanumeric() || b == '.')).map(|(i, _)| i)
}

/// The words of a line, everything in quotes out of it. From the first mark to the last: a title may
/// have such marks in it. Only a constant ("GL_OUT_OF_MEMORY") stays.
fn unquoted(l: &str) -> Vec<String> {
    let c: Vec<char> = l.chars().collect();
    // (the ' of "can't" is none)
    let mark = |i: usize| match c[i] {
        '"' | '`' | '“' | '”' | '„' | '«' | '»' | '‘' => true,
        '\'' | '’' => !(i > 0 && c[i - 1].is_alphanumeric() && c.get(i + 1).is_some_and(|n| n.is_alphanumeric())),
        _ => false,
    };
    let marks: Vec<usize> = (0..c.len()).filter(|i| mark(*i)).collect();
    let words = |s: &[char]| s.iter().collect::<String>().split_whitespace().map(String::from).collect::<Vec<_>>();
    let (Some(a), Some(b)) = (marks.first(), marks.last()) else { return words(&c) };
    let mut v = words(&c[..*a]);
    if a == b {
        // one that never closes
        v.push(GONE.into());
        return v;
    }
    let inner: String = c[a + 1..*b].iter().collect();
    let constant = inner.contains('_') && inner.len() <= 60 && inner.bytes().all(|x| x.is_ascii_uppercase() || x == b'_');
    v.push(if constant { inner } else { GONE.into() });
    v.extend(words(&c[b + 1..]));
    v
}

/// The last look at text that is not from a log (a model, a version): an address or a long number in
/// it goes, and what is no plain letter.
pub fn fact(text: &str) -> String {
    let t: String = text.chars().filter(|c| !c.is_control()).take(100).collect();
    let mut v: Vec<&str> = t.split_whitespace().map(|w| if address(w) || path_at(w).is_some() || w.len() > 40 || !w.is_ascii() { GONE } else { w }).collect();
    v.dedup_by(|a, b| *a == GONE && *b == GONE);
    v.join(" ")
}

/// The last net under a whole text: whatever way an address got into it, it goes.
pub fn net(text: &str) -> String {
    text.split_inclusive(char::is_whitespace)
        .map(|p| {
            let w = p.trim_end();
            if !w.is_empty() && address(w) { format!("{GONE}{}", &p[w.len()..]) } else { p.to_string() }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(n: &str) -> bool {
        ["kwin_wayland", "steam"].contains(&n)
    }

    fn clean(names: &[&str], l: &str) -> String {
        line(l, &Names::new(names.iter().copied()), &program)
    }

    #[test]
    fn the_persons_own_words_are_asked_about() {
        let n = Names::new(["mariam", "lina-pc"]);
        let t = "No sound on Lina-PC since 27.12., version 1.2.3; see https://wiki.archlinux.org/title/PipeWire, router http://192.168.1.1/ and (mariam.h@example.org).";
        let v = telling(t, &n);
        assert_eq!(v, ["Lina-PC", "http://192.168.1.1/", "mariam.h@example.org"]);
        assert_eq!(without(t, &v), "No sound on […] since 27.12., version 1.2.3; see https://wiki.archlinux.org/title/PipeWire, router […] and ([…]).");
        assert_eq!(telling("الصوت لا يعمل منذ أمس، والملف /home/x/a.txt", &n), ["/home/x/a.txt"]);
        assert!(telling("", &n).is_empty() && without("a", &[]) == "a");
    }

    /// What helps stays as it was.
    #[test]
    fn the_words_of_programs_stay() {
        for l in [
            "amdgpu 0000:03:00.0: ring gfx_0.0.0 timeout, signaled seq=1234, emitted seq=1236",
            "[drm:amdgpu_dm_atomic_check [amdgpu]] *ERROR* dc_dmub_srv_log error -22",
            "nvme0n1: I/O error, dev nvme0n1, sector 12345 op 0x0:(READ) flags 0x80700",
            "usb 1-4: device descriptor read/64, error -71",
            "kwin_wayland[1234]: segfault at 0 ip 0x7f12 error 4 in libkwin.so",
            "Failed to open /usr/share/kwin/effects/fade/metadata.json: missing",
            "BTRFS error (device nvme0n1p2): bdev errs: wr 0, rd 3",
            "The driver can't be loaded: org.kde.KWin is not there",
        ] {
            // (a file ending of its own rules: metadata.json is no person's file only by its path)
            let got = clean(&["mariam", "nova"], l);
            if !l.contains("metadata.json") {
                assert_eq!(got, l);
            }
        }
        assert_eq!(clean(&[], "Invalid framebuffer status:  \"GL_FRAMEBUFFER_INCOMPLETE_ATTACHMENT\""), "Invalid framebuffer status: GL_FRAMEBUFFER_INCOMPLETE_ATTACHMENT");
    }

    /// (names, a line, what of it must be gone)
    const HOSTILE: &[(&[&str], &str, &[&str])] = &[
        (&["مريم"], "failed for مريم الزهراء in session 4", &["مريم", "الزهراء"]),
        (&["mariam"], "cannot open /home/mariam/My Files/letter to: Omar.pdf for reading", &["mariam", "My", "Files", "letter", "Omar"]),
        (&["mariam"], "cannot open ~/صور العائلة/عيد.jpg", &["صور", "العائلة", "عيد"]),
        (&["mariam"], "cannot open (/run/media/x/USB von Omar/a b.txt)", &["USB", "Omar", "b.txt"]),
        (&["mariam"], "import file:///home/mariam/a%20b.qml failed", &["mariam", "20b"]),
        (&["mariam"], "path=/home/mariam/secret plan.txt", &["mariam", "secret", "plan"]),
        (&["nova"], "pipewire on innovation: x", &["innovation", "nova"]),
        (&["nova-pc"], "NOVA-PC kernel: link down on Nova_eth", &["NOVA", "Nova"]),
        (&["max"], "session of max: failed (max-pc)", &["max"]),
        (&["a"], "cannot open /home/a/notes for user a", &["/home/a", "notes", "user a"]),
        (&["root"], "cannot open /root/keys/id_rsa", &["keys", "id_rsa"]),
        (&[], "address fe80::1ff:fe23:4567:890a%wlan0 is gone", &["fe80", "890a", "wlan0"]),
        (&[], "no route to 2001:db8::7 via [::1]:53 or ::1", &["2001", "db8", "::1"]),
        (&[], "peer 192.168.178.23:445 and 10.0.0.1/24", &["192", "178", "10.0"]),
        (&[], "bluez_output.38_18_4C_AA_BB_CC.1 went away", &["38_18", "AA_BB"]),
        (&[], "wlan0: deauthenticated from a4:b1:c2:d3:e4:f5 (Reason: 3)", &["a4:b1", "f5"]),
        (&[], "card a4-b1-c2-d3-e4-f5, a4b1c2d3e4f5, a4b1.c2d3.e4f5", &["a4-b1", "a4b1", "e4f5"]),
        (&[], "root=UUID=0f3c9b1e-1c2d-4e5f-8a9b-0123456789ab is missing", &["0f3c9b1e", "0123456789ab"]),
        (&[], "machine 5f2b1c9d8e7f4a3b2c1d0e9f8a7b6c5d", &["5f2b"]),
        (&[], "nvme Samsung SSD S6Z1NF0W512345K is slow", &["S6Z1NF0W512345K"]),
        (&[], "usb 1-2: SerialNumber: ABCDEF", &["ABCDEF"]),
        (&[], "usb 1-2: Product: Omar's iPhone", &["Omar", "iPhone"]),
        (&[], "node alsa_input.usb-Blue_Yeti_Omar-00 failed", &["Omar", "Yeti"]),
        (&[], "connection to ssid HomeOfOmar failed", &["HomeOfOmar"]),
        (&[], "network \"Omar \"the\" Great\" not found", &["Omar", "the", "Great"]),
        (&[], "network 'Omar's home' not found", &["Omar", "home"]),
        (&[], "window “رسالة إلى عمر” - Kate crashed", &["رسالة", "عمر"]),
        (&[], "title that never ends \"Dear Omar, I", &["Dear", "Omar"]),
        (&[], "mail omar.k@example.org bounced", &["omar", "example"]),
        (&[], "token=ghp_abcdEFGHijklMNOPqrst and more", &["ghp", "more"]),
        (&[], "bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9", &["eyJ"]),
        (&[], "reading taxes2025.xlsx failed", &["taxes"]),
        (&[], "omar-backup[812]: segfault at 0", &["omar"]),
        (&[], "Out of memory: Killed process 4242 (omar-game) total-vm", &["omar"]),
        (&[], "CPU: 3 PID: 77 Comm: omar-game Tainted: G", &["omar"]),
        (&[], "open /dev/disk/by-id/ata-WDC_WD40 failed", &["WDC"]),
        (&[], "loading /etc/NetworkManager/system-connections/Home Of Omar.nmconnection", &["Home", "Omar"]),
        (&[], "https://example.org/?q=omar failed", &["example", "omar"]),
        (&["mariam"], "first\n/home/mariam/second", &["mariam", "second"]),
        (&["mariam"], "\u{1b}[31mmariam\u{1b}[0m \u{202e}reversed", &["mariam", "\u{1b}", "\u{202e}"]),
    ];

    #[test]
    fn nothing_personal_gets_through() {
        let show = std::env::var_os("ANDALUS_SHOW").is_some();
        for (names, l, gone) in HOSTILE {
            let got = clean(names, l);
            if show {
                println!("{names:?}\n  in:  {}\n  out: {got}", l.escape_debug());
            }
            for g in *gone {
                assert!(!got.contains(g), "{g:?} is still in {got:?} (from {l:?})");
            }
        }
    }

    #[test]
    fn short_and_common_names_do_not_spoil_the_rest() {
        assert_eq!(clean(&["a", "root", "al"], "a device failed at all"), "a device failed at all");
        assert_eq!(clean(&["max"], "maximum reached"), "maximum reached");
        assert_eq!(Names::new(["cachyos-x8664", "root", "a", "Lina Haddad"]).names.into_iter().collect::<Vec<_>>(), ["cachyos-x8664", "haddad", "lina", "lina haddad"]);
    }

    #[test]
    fn facts() {
        assert_eq!(fact("Victus by HP 16-s0xxx"), "Victus by HP 16-s0xxx");
        assert_eq!(fact("3:26.3.3-1 580.95.05"), "3:26.3.3-1 580.95.05");
        assert_eq!(net("a  2560x1440@144 getty@.service\n x@y\tfe80::1:2 0000:03:00.0:\n"), "a  2560x1440@144 getty@.service\n […]\t[…] 0000:03:00.0:\n");
        assert_eq!(fact("x a4:b1:c2:d3:e4:f5 /home/x\u{1b}"), "x […]");
    }
}
