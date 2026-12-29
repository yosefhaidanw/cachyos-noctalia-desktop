//! Printing: the printers set up here, the ones that were found nearby, and what waits for them.
//!
//! Read and told with CUPS' own programs (`lpstat`, `lpq`, `lpoptions`, `cancel`, `lp`). Asking them
//! starts a CUPS that sleeps: a page about printers may ([`look`]); a line on Home does not ([`read`]).
//! What a job is called is private: it is shown to the person, never written down.
//!
//! `ANDALUS_PRINT_FAKE=<folder>` stands in for all of it: `printers.txt` (`lpstat -p`), `default.txt`
//! (`lpstat -d`), `jobs.txt` (`lpstat -o`), `found.txt` (`lpstat -l -e`) and `queue.txt` (`lpq -a`). An empty
//! folder: printing is not set up; with a file `off`: it is, and is switched off. What would be done is
//! added to `asked.txt`. `lost.txt`: the printers whose address is not known, one a line; `own`: and the
//! hosts line is one we leave alone.
use crate::hosts;
use crate::phone::clean_name;
use crate::system::{have, output_c};
use std::io::Write;
use std::path::PathBuf;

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
    /// it is there, but this PC cannot find its address by its name ([`hosts`]): nothing prints
    pub lost: bool,
}

/// One thing that is to be printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// for [`cancel`]
    pub id: String,
    pub printer: String,
    pub title: String,
    pub now: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Printing {
    /// CUPS is not installed
    Missing,
    /// it is, and nothing starts it
    Off,
    Here {
        printers: Vec<Printer>,
        /// Seen in the network or on USB, not kept. They need no adding: `lp` and every program can
        /// print on them, CUPS makes a queue for as long as it is needed.
        found: Vec<Printer>,
        jobs: Vec<Job>,
        /// names are looked up in a way of this PC's own: a lost printer is not ours to repair
        own_way: bool,
    },
}

fn people(id: &str) -> String {
    clean_name(&id.replace('_', " "))
}

fn parse(printers: &str, usual: &str, jobs: &str) -> Vec<Printer> {
    let usual = usual.rsplit_once(": ").map_or("", |x| x.1.trim());
    let line = |l: &str| {
        let (id, rest) = l.strip_prefix("printer ")?.split_once(' ')?;
        // "Office_Laser-12  sara  1024  Tue …": the number is ours, the printer's name may have a "-"
        let mine = |j: &&str| j.split_whitespace().next().and_then(|w| w.rsplit_once('-')).is_some_and(|(p, n)| p == id && n.bytes().all(|b| b.is_ascii_digit()));
        Some(Printer { id: id.into(), name: people(id), stopped: rest.starts_with("disabled"), usual: id == usual, jobs: jobs.lines().filter(mine).count(), lost: false })
    };
    printers.lines().filter_map(line).collect()
}

/// The jobs of `lpstat -o`, with the titles `lpq -a` gives them ("active sara 12 Letter 1024 bytes").
fn jobs(list: &str, queue: &str) -> Vec<Job> {
    let titles: Vec<(&str, bool, String)> = queue
        .lines()
        .filter_map(|l| {
            let l = l.trim_end().strip_suffix(" bytes")?;
            let (l, _size) = l.rsplit_once(' ')?;
            let mut w = l.split_whitespace();
            let (rank, _who, n) = (w.next()?, w.next()?, w.next()?);
            Some((n, rank == "active", w.collect::<Vec<_>>().join(" ")))
        })
        .collect();
    list.lines()
        .filter_map(|l| {
            let id = l.split_whitespace().next()?;
            let (p, n) = id.rsplit_once('-').filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))?;
            let t = titles.iter().find(|t| t.0 == n);
            Some(Job { id: id.into(), printer: p.into(), title: t.map_or(String::new(), |t| clean_name(&t.2)), now: t.is_some_and(|t| t.1) })
        })
        .collect()
}

/// The names of printers and of the machines they are, as `avahi-browse -rpt` tells them
/// ("=;eth0;IPv4;Office\032Jet;_ipp._tcp;local;jet.local;192.168.1.9;631;…").
fn machines(browsed: &str) -> Vec<(String, String)> {
    let line = |l: &str| {
        let f: Vec<&str> = l.strip_prefix("=;")?.split(';').collect();
        Some((bare(&unescaped(f.get(2)?)), f.get(5).filter(|h| !h.is_empty())?.to_string()))
    };
    let mut v: Vec<_> = browsed.lines().filter_map(line).collect();
    v.sort();
    v.dedup();
    v
}

/// "Office\032Jet" → "Office Jet" (decimal, as avahi writes them)
fn unescaped(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let code = (b[i] == b'\\').then(|| b.get(i + 1..i + 4)).flatten().and_then(|d| std::str::from_utf8(d).ok()?.parse::<u8>().ok());
        match code {
            Some(c) => {
                out.push(c);
                i += 4;
            }
            // (a "\" before a sign stands for the sign)
            None if b[i] == b'\\' && i + 1 < b.len() => {
                out.push(b[i + 1]);
                i += 2;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// CUPS makes "Office_Jet_9010" of "Office Jet (9010)": letters and digits are what they share.
fn bare(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// The machine a kept printer is on, when its address is a name in the network ("lpstat -v").
fn machine_of(id: &str, uris: &str, seen: &[(String, String)]) -> Option<String> {
    let uri = uris.lines().find_map(|l| l.split_once(&format!(" {id}: ")).map(|x| x.1.trim()))?;
    let (scheme, rest) = uri.split_once("://")?;
    let host = rest.split(['/', '?']).next()?;
    if scheme == "dnssd" {
        let name = host.split("._").next()?.replace("%20", " ");
        return seen.iter().find(|m| m.0 == bare(&name)).map(|m| m.1.clone());
    }
    let host = host.rsplit('@').next()?.split(':').next()?;
    host.ends_with(".local").then(|| host.to_string())
}

/// Mark the printers whose machine `known` cannot find.
fn look_for(printers: &mut [Printer], found: &mut [Printer], uris: &str, seen: &[(String, String)], known: &dyn Fn(&str) -> bool) {
    for p in printers {
        p.lost = machine_of(&p.id, uris, seen).is_some_and(|m| !known(&m));
    }
    for f in found {
        // (one that no machine is known of is on USB, or gone meanwhile)
        f.lost = seen.iter().find(|m| m.0 == bare(&f.id)).is_some_and(|m| !known(&m.1));
    }
}

fn find_lost(printers: &mut [Printer], found: &mut [Printer]) {
    if printers.is_empty() && found.is_empty() || hosts::asked() {
        return;
    }
    let browse = |t: &str| output_c("avahi-browse", &["-rpt", t], 6).unwrap_or_default();
    let mut seen = machines(&browse("_ipp._tcp"));
    if seen.is_empty() {
        seen = machines(&browse("_ipps._tcp"));
    }
    let uris = if printers.is_empty() { String::new() } else { output_c("lpstat", &["-v"], 8).unwrap_or_default() };
    // (a name that is known answers at once; one that is not is asked for all over the network)
    look_for(printers, found, &uris, &seen, &|m| output_c("getent", &["ahosts", m], 2).is_some_and(|a| !a.trim().is_empty()));
}

fn fake() -> Option<PathBuf> {
    std::env::var_os("ANDALUS_PRINT_FAKE").filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn active(unit: &str) -> bool {
    output_c("systemctl", &["is-active", unit], 3).is_some_and(|s| s.trim() == "active")
}

/// The printers set up here; None: CUPS is not here or sleeps.
pub fn read() -> Option<Vec<Printer>> {
    if fake().is_none() && !(have("lpstat") && active("cups.service")) {
        return None;
    }
    let of = asked();
    Some(parse(&of("-p")?, &of("-d").unwrap_or_default(), &of("-o").unwrap_or_default()))
}

/// The answer to one question to `lpstat`.
fn asked() -> impl Fn(&str) -> Option<String> {
    let f = fake();
    move |a: &str| match &f {
        Some(d) => {
            let name = match a {
                "-p" => "printers.txt",
                "-d" => "default.txt",
                "-o" => "jobs.txt",
                _ => "found.txt",
            };
            std::fs::read_to_string(d.join(name)).ok()
        }
        // (without printers it says so and calls that a failure)
        None => Some(output_c("lpstat", if a == "-e" { &["-l", "-e"] } else { std::slice::from_ref(&a) }, 8).unwrap_or_default()),
    }
}

/// The kept ones of `all` (`lpstat -p`), and the rest of what `lpstat -l -e` sees ("Jet network none
/// dnssd://…"). While something prints, CUPS lists its queue for a found one too: "temporary".
fn part(all: Vec<Printer>, seen: &str, usual: &str, list: &str) -> (Vec<Printer>, Vec<Printer>) {
    let near: Vec<&str> = seen.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|w| w.get(1) != Some(&"permanent")).filter_map(|w| w.first().copied()).collect();
    // (without its kind it is only known that a kept one is not a found one)
    let kinds = seen.lines().any(|l| l.split_whitespace().count() > 1);
    let (kept, now): (Vec<_>, Vec<_>) = all.into_iter().partition(|p| p.stopped || !kinds || !near.contains(&p.id.as_str()));
    let new = |id: &&str| {
        let line = format!("printer {id} is idle.");
        now.iter().find(|p| p.id == **id).cloned().or_else(|| parse(&line, usual, list).pop())
    };
    let found = near.iter().filter(|n| !kept.iter().any(|p| p.id == **n)).filter_map(new).collect();
    (kept, found)
}

/// Everything about printing. Takes a second or two while printers nearby are looked for.
pub fn look() -> Printing {
    let queue = match fake() {
        Some(d) if d.join("off").exists() => return Printing::Off,
        Some(d) if !d.join("printers.txt").exists() => return Printing::Missing,
        Some(d) => std::fs::read_to_string(d.join("queue.txt")).unwrap_or_default(),
        None if !have("lpstat") || !have("cupsd") && !std::path::Path::new("/usr/bin/cupsd").exists() => return Printing::Missing,
        None if !active("cups.socket") && !active("cups.service") => return Printing::Off,
        None => output_c("lpq", &["-a"], 8).unwrap_or_default(),
    };
    let of = asked();
    let list = of("-o").unwrap_or_default();
    let usual = of("-d").unwrap_or_default();
    let (mut printers, mut found) = part(parse(&of("-p").unwrap_or_default(), &usual, &list), &of("-e").unwrap_or_default(), &usual, &list);
    let own_way = match fake() {
        Some(d) => {
            let lost = std::fs::read_to_string(d.join("lost.txt")).unwrap_or_default();
            let is = |id: &str| lost.lines().any(|l| l == id);
            printers.iter_mut().for_each(|p| p.lost = is(&p.id));
            found.iter_mut().for_each(|f| f.lost = is(&f.id));
            d.join("own").exists()
        }
        None => {
            find_lost(&mut printers, &mut found);
            hosts::now() == hosts::Names::Strange
        }
    };
    Printing::Here { jobs: jobs(&list, &queue), printers, found, own_way }
}

fn tell(prog: &str, args: &[&str]) -> bool {
    match fake() {
        Some(d) => std::fs::OpenOptions::new().create(true).append(true).open(d.join("asked.txt")).and_then(|mut f| writeln!(f, "{prog} {}", args.join(" "))).is_ok(),
        None => output_c(prog, args, 10).is_some(),
    }
}

/// Programs print to this one when nothing else is chosen (`~/.cups/lpoptions`).
pub fn make_usual(id: &str) -> bool {
    tell("lpoptions", &["-d", id])
}

pub fn cancel(job: &str) -> bool {
    tell("cancel", &[job])
}

/// Print one sheet to see whether it works. `into`: the folder its file is made in.
pub fn test_page(id: &str, into: &std::path::Path) -> bool {
    let f = into.join("test-page.pdf");
    std::fs::write(&f, page()).is_ok() && tell("lp", &["-d", id, "-t", "Andalus test page", &f.to_string_lossy()])
}

/// One A4 sheet as a PDF: a heading, four fields of colour, a frame that shows the edges. It keeps
/// clear of the margins no printer reaches, and needs little ink.
fn page() -> Vec<u8> {
    let mut draw = String::from("BT /F 26 Tf 60 740 Td (Andalus Center: test page) Tj /F 13 Tf 0 -26 Td (If you can read this, printing works.) Tj 0 -18 Td (The frame should be whole, and the four fields cyan, magenta, yellow and black.) Tj ET 1 w 40 40 515 762 re S\n");
    for (i, c) in ["1 0 0 0", "0 1 0 0", "0 0 1 0", "0 0 0 1"].iter().enumerate() {
        draw += &format!("{c} k {} 600 60 60 re f\n", 60 + i * 80);
    }
    let parts = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{draw}endstream", draw.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut at = vec![];
    for (i, p) in parts.iter().enumerate() {
        at.push(out.len());
        out += &format!("{} 0 obj\n{p}\nendobj\n", i + 1);
    }
    let start = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1);
    for a in at {
        out += &format!("{a:010} 00000 n \n");
    }
    out += &format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", parts.len() + 1);
    out.into_bytes()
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

    #[test]
    fn jobs_have_their_titles() {
        let q = "Rank    Owner   Job     File(s)                         Total Size\nactive  sara    12      My letter 2026.pdf              1024 bytes\n1st     sara    13      (stdin)                         9216 bytes\n";
        let v = jobs("Office-Laser-12  sara  1024  Tue\nOffice-Laser-13  sara  9216  Tue\nPhoto_Ink-3  sara  9  Tue\nno job\n", q);
        assert_eq!(v.iter().map(|j| (j.id.as_str(), j.printer.as_str(), j.title.as_str(), j.now)).collect::<Vec<_>>(), [("Office-Laser-12", "Office-Laser", "My letter 2026.pdf", true), ("Office-Laser-13", "Office-Laser", "(stdin)", false), ("Photo_Ink-3", "Photo_Ink", "", false)]);
    }

    #[test]
    fn a_printer_whose_name_leads_nowhere_is_lost() {
        let b = "+;eth0;IPv4;Office\\032Jet\\032\\0409010\\041;_ipp._tcp;local\n=;eth0;IPv4;Office\\032Jet\\032\\0409010\\041;_ipp._tcp;local;jet.local;192.168.1.9;631;\"a;b\"\n=;eth0;IPv6;Office\\032Jet\\032\\0409010\\041;_ipp._tcp;local;jet.local;fe80::1;631;\"\"\n=;lo;IPv4;Cable;_ipp._tcp;local;localhost;127.0.0.1;60000;\n";
        let seen = machines(b);
        assert_eq!(seen, [("Cable".to_string(), "localhost".to_string()), ("OfficeJet9010".into(), "jet.local".into())]);
        assert_eq!(unescaped("a\\.b\\\\c\\195\\169"), "a.b\\cé");
        let kept = |id: &str| Printer { id: id.into(), ..Default::default() };
                let mut p = [kept("Mine"), kept("Old"), kept("Fixed"), kept("Far")];
        let mut f = [kept("Office_Jet_9010"), kept("Cable"), kept("Usb")];
        let uris = "device for Mine: dnssd://Office%20Jet%20(9010)._ipp._tcp.local/?uuid=1\ndevice for Old: usb://HP/X\ndevice for Fixed: ipp://192.168.1.7/ipp/print\ndevice for Far: ipps://far.local:631/ipp/print\n";
        let mut go = |known: &dyn Fn(&str) -> bool| {
            look_for(&mut p, &mut f, uris, &seen, known);
            (p.iter().map(|p| p.lost).collect::<Vec<_>>(), f.iter().map(|f| f.lost).collect::<Vec<_>>())
        };
        assert_eq!(go(&|m| m == "localhost"), (vec![true, false, false, true], vec![true, false, false]));
        assert_eq!(go(&|_| true), (vec![false; 4], vec![false; 3]));
    }

    #[test]
    fn a_found_printer_stays_one_while_it_prints() {
        let all = || parse("printer Jet now printing Jet-1.  enabled since\nprinter Mine is idle.  enabled since\n", "x: Jet", "Jet-1  sara  9\n");
        let ids = |v: &[Printer]| v.iter().map(|p| format!("{} {} {}", p.id, p.usual, p.jobs)).collect::<Vec<_>>();
        let of = |all: Vec<Printer>, seen: &str| {
            let (k, f) = part(all, seen, "x: Jet", "Jet-1  sara  9\n");
            (ids(&k), ids(&f))
        };
        for kind in ["temporary ipp://localhost/printers/Jet ipps://jet.local", "network none dnssd://Jet"] {
            let seen = format!("Mine permanent ipp://localhost/printers/Mine usb://x\nJet {kind}\n");
            assert_eq!(of(all(), &seen), (vec!["Mine false 0".to_string()], vec!["Jet true 1".to_string()]));
        }
        assert_eq!(of(vec![], "Jet network none dnssd://Jet\n").1, ["Jet true 1"]);
        // one that has stopped is told of among the kept ones
        let mut a = all();
        a[0].stopped = true;
        assert_eq!(of(a, "Jet temporary a b\n").0.len(), 2);
    }

    #[test]
    fn the_test_page_is_a_whole_pdf() {
        let p = String::from_utf8(page()).unwrap();
        // each object is where the table says
        let table = p.split_once("xref\n").unwrap().1;
        for (i, l) in table.lines().skip(2).take(5).enumerate() {
            let at: usize = l.split(' ').next().unwrap().parse().unwrap();
            assert!(p[at..].starts_with(&format!("{} 0 obj", i + 1)));
        }
        let start: usize = p.rsplit_once("startxref\n").unwrap().1.lines().next().unwrap().parse().unwrap();
        assert!(p[start..].starts_with("xref"));
    }
}
