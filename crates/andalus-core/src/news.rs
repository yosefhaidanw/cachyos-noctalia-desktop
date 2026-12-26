//! News of the distribution that may ask something of the person before an update. The two official
//! feeds (Arch's news, the staff's "Announcements" of CachyOS) are text written by others and come
//! over the network: everything here is treated as untrusted. Of an item only plain text is kept,
//! cut to a length, without anything that hides or turns writing round; its link is kept only when
//! it leads to the site the feed belongs to.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Who writes the news.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum From {
    Arch,
    Cachy,
}

impl From {
    pub const ALL: [From; 2] = [From::Arch, From::Cachy];

    pub fn feed(self) -> &'static str {
        match self {
            From::Arch => "https://archlinux.org/feeds/news/",
            From::Cachy => "https://discuss.cachyos.org/c/announcements/5.rss",
        }
    }

    /// Where a link of this feed may lead.
    fn site(self) -> &'static str {
        match self {
            From::Arch => "https://archlinux.org/",
            From::Cachy => "https://discuss.cachyos.org/",
        }
    }

    /// The page with all of it, for an item whose link is not taken.
    pub fn page(self) -> &'static str {
        match self {
            From::Arch => "https://archlinux.org/news/",
            From::Cachy => "https://discuss.cachyos.org/c/announcements/5",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            From::Arch => "Arch Linux",
            From::Cachy => "CachyOS",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub from: From,
    pub title: String,
    /// the beginning of the text
    pub text: String,
    pub link: String,
    /// seconds since 1970
    pub at: i64,
    /// words of the title and of what is written as code: what could be a package
    pub words: Vec<String>,
    /// it says itself that something has to be done
    pub act: bool,
}

const MOST: usize = 30;
const TITLE: usize = 160;
const TEXT: usize = 320;
/// a feed that is larger is not read to its end
const FEED: usize = 2 << 20;
/// so much of one item's text is looked at
const BODY: usize = 64 << 10;

/// The text between `<tag …>` and `</tag>`, as it is written.
fn inside<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    let mut from = 0;
    loop {
        let a = from + s[from..].find(&format!("<{tag}"))?;
        let rest = &s[a + 1 + tag.len()..];
        // (<link> and not <linked>)
        if rest.starts_with(|c: char| c == '>' || c.is_ascii_whitespace()) {
            let open = rest.find('>')? + 1;
            return rest[open..].find(&format!("</{tag}>")).map(|e| &rest[open..open + e]);
        }
        from = a + 1;
    }
}

/// `&lt;`, `&#39;`, `&#x27;` … once.
fn entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let c = end.and_then(|e| match &rest[1..e] {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => {
                let n = n.strip_prefix('#')?;
                n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32)
            }
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A field's content: a CDATA block as it is, else its entities resolved.
fn field(s: &str, tag: &str) -> Option<String> {
    let t = inside(s, tag)?.trim();
    Some(match t.strip_prefix("<![CDATA[") {
        Some(c) => c.split("]]>").next().unwrap_or("").to_string(),
        None => entities(t),
    })
}

/// HTML → its text; a tag separates words. What scripts and styles hold is dropped.
fn text_of(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let low: String = rest.chars().take(8).collect::<String>().to_ascii_lowercase();
        let skip = ["script", "style"].iter().find(|t| low[1..].starts_with(**t));
        let end = match skip {
            // (ASCII lower case keeps every byte where it is)
            Some(t) => rest.to_ascii_lowercase().find(&format!("</{t}")).unwrap_or(rest.len()),
            None if rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') => rest.find('>').map_or(rest.len(), |e| e + 1),
            // "a < b"
            None => {
                out.push('<');
                1
            }
        };
        // (inline marks inside a sentence do not break it)
        if !["<code", "</code", "<a ", "</a", "<em", "</em", "<strong", "</stron", "<b>", "</b>"].iter().any(|t| low.starts_with(t)) {
            out.push(' ');
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    entities(&out)
}

/// One line of plain writing: no control characters, nothing invisible, nothing that turns the
/// direction of what follows.
pub fn plain(s: &str, most: usize) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{00AD}' | '\u{034F}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}' | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFF}' | '\u{E000}'..='\u{F8FF}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{10FFFF}')
    };
    // (a pile of marks on one letter reaches into the lines above and below)
    let mark = |c: char| matches!(c, '\u{0300}'..='\u{036F}' | '\u{0483}'..='\u{0489}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}');
    let mut marks = 0;
    let t: String = s
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !hidden(*c))
        .filter(|c| {
            marks = if mark(*c) { marks + 1 } else { 0 };
            marks < 3
        })
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= most {
        return t;
    }
    let cut: String = t.chars().take(most).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a);
    format!("{}…", cut.trim_end_matches([',', '.', ':', ';', ' ']))
}

fn link(l: &str, from: From) -> String {
    let l = l.trim();
    let ok = l.len() <= 400 && l.starts_with(from.site()) && l.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~:/?#=&%+,".contains(&b));
    if ok { l.into() } else { from.page().into() }
}

/// What a package's name could be: "linux-firmware", "mesa", "lib32-nvidia-utils".
fn words(s: &str, into: &mut Vec<String>) {
    for w in s.split(|c: char| !(c.is_ascii_alphanumeric() || "-_.+@".contains(c))) {
        let w = w.trim_matches(|c: char| "-_.+@".contains(c)).to_ascii_lowercase();
        if w.len() > 1 && w.len() < 60 && w.starts_with(|c: char| c.is_ascii_alphabetic()) && into.len() < 200 && !into.contains(&w) {
            into.push(w);
        }
    }
}

const ASKS: &[&str] = &["manual intervention", "intervention required", "requires intervention", "action required", "action is required", "need to manually", "must manually", "before upgrading", "before updating", "prior to upgrading", "prior to updating", "compromised"];

/// No more than `most` bytes of it.
fn upto(s: &str, most: usize) -> &str {
    let mut end = s.len().min(most);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// The items of a feed, the newest first. What is no feed gives none.
pub fn parse(feed: &str, from: From) -> Vec<Item> {
    let mut v = vec![];
    for part in upto(feed, FEED).split("<item").skip(1).take(MOST * 2) {
        // (cut off in the middle: not used)
        let Some((part, _)) = part.split_once("</item>") else { continue };
        let Some(title) = field(part, "title").map(|t| text_of(upto(&t, 4 << 10))) else { continue };
        let title = plain(&title, TITLE);
        let Some(at) = field(part, "pubDate").and_then(|d| crate::times::rfc822(&d)) else { continue };
        if title.is_empty() {
            continue;
        }
        let body = field(part, "description").unwrap_or_default();
        let body = upto(&body, BODY);
        let text = plain(&text_of(body), usize::MAX);
        let mut names = vec![];
        words(&title, &mut names);
        let low = format!("{title} {text}").to_lowercase();
        let act = ASKS.iter().any(|a| low.contains(a));
        // (Arch only writes when there is a reason; a look back at the year names many packages and
        // asks nothing)
        if act || from == From::Arch {
            for c in body.split("<code>").skip(1) {
                words(&entities(c.split("</code>").next().unwrap_or("")), &mut names);
            }
        }
        v.push(Item { from, link: link(&field(part, "link").unwrap_or_default(), from), text: plain(&text, TEXT), at, words: names, act, title });
        if v.len() == MOST {
            break;
        }
    }
    v.sort_by_key(|i| std::cmp::Reverse(i.at));
    v
}

/// Ordinary words that are packages too ("file", "which"), and what every PC here has anyway: said
/// in a text they mean nothing about this PC.
const COMMON: &[&str] = &[
    "arch", "attr", "audit", "base", "bash", "bc", "binutils", "cachyos", "cloud", "code", "core", "dialog", "diffutils", "extra", "fakeroot", "feh", "file", "filesystem", "find", "findutils", "fish", "flex", "fuse", "gawk", "git", "go", "grep", "gzip", "hello", "htop", "icon", "install", "just", "kernel", "less", "links", "linux", "m4", "make", "man", "mpv", "nano", "netctl", "news", "node", "pacman", "pam", "paru", "patch", "perl", "plan", "procs", "python", "root", "ruby", "rust", "sed", "service", "shadow", "stow", "sudo", "systemd", "tar", "texinfo", "time", "tree", "unzip", "update", "vi", "vim", "which", "words", "xz", "zip", "zsh",
];

/// The packages of this PC an item names, at most three.
pub fn names<'a>(i: &'a Item, installed: &HashSet<String>) -> Vec<&'a str> {
    // (in a title like "linux-firmware >= … requires manual intervention" nothing is ordinary)
    i.words.iter().map(String::as_str).filter(|w| (i.act && i.title.to_ascii_lowercase().starts_with(w) || !COMMON.contains(w)) && installed.contains(*w)).take(3).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(items: &str) -> String {
        format!("<?xml version=\"1.0\"?><rss><channel><title>Not an item</title><link>https://archlinux.org/</link>{items}</channel></rss>")
    }
    fn item(title: &str, link: &str, desc: &str) -> String {
        format!("<item><title>{title}</title><link>{link}</link><description>{desc}</description><pubDate>Thu, 24 Dec 2026 19:10:55 +0000</pubDate></item>")
    }

    #[test]
    fn the_two_kinds_of_feed() {
        let arch = feed(&item("linux-firmware &gt;= 20250613 upgrade requires manual intervention", "https://archlinux.org/news/linux-firmware/", "&lt;p&gt;Run &lt;code&gt;pacman -Rdd linux-firmware&lt;/code&gt;, then &lt;a href=\"x\"&gt;update&lt;/a&gt;.&lt;/p&gt;&lt;p&gt;Fish &amp;amp; chips&lt;/p&gt;"));
        let v = parse(&arch, From::Arch);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "linux-firmware >= 20250613 upgrade requires manual intervention");
        assert_eq!(v[0].text, "Run pacman -Rdd linux-firmware, then update. Fish & chips");
        assert_eq!((v[0].act, v[0].at, v[0].link.as_str()), (true, 1_798_139_455, "https://archlinux.org/news/linux-firmware/"));
        let here: HashSet<String> = ["linux-firmware", "pacman", "which"].map(String::from).into();
        assert_eq!(names(&v[0], &here), ["linux-firmware"]);
        let cachy = feed("<item>\n <title>[Announcement] New &#39;mesa&#39;</title>\n <category>x</category><description><![CDATA[ <h2><a name=\"p\"></a>One</h2><p>Two &amp; <strong>three</strong></p> ]]></description><link>https://discuss.cachyos.org/t/new/1</link><pubDate>Wed, 23 Dec 2026 07:54:13 GMT</pubDate><guid isPermaLink=\"false\">x</guid></item>");
        let v = parse(&cachy, From::Cachy);
        assert_eq!((v[0].title.as_str(), v[0].text.as_str(), v[0].act), ("[Announcement] New 'mesa'", "One Two & three", false));
    }

    #[test]
    fn hostile_text_stays_text() {
        let evil = [
            // markup and scripts
            item("&lt;b&gt;Hi&lt;/b&gt;&lt;script&gt;alert(1)&lt;/script&gt; &amp;lt;span size='99999'&gt;", "javascript:alert(1)", "&lt;style&gt;x{}&lt;/style&gt;&lt;img src=x onerror=y&gt;ok"),
            // direction and invisible characters, a pile of marks, control characters
            item("safe\u{202E}gnp.exe\u{2066}\u{200B}\u{7}\u{1B}[31m e\u{301}\u{301}\u{301}\u{301}\u{301}", "https://archlinux.org@evil.example/", "\u{FEFF}a\n\n\tb"),
            item(&"A".repeat(5000), "https://archlinux.org/news/x\" onclick=\"y", &"word ".repeat(100_000)),
            item("a site like it", "https://archlinux.org.evil.example/news/", "x"),
            // broken: no date, no end
            "<item><title>none</title><pubDate>yesterday</pubDate></item><item><title>cut".to_string(),
        ];
        let v = parse(&feed(&evil.concat()), From::Arch);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].title, "Hi <span size='99999'>", "written as text, and shown as text");
        assert_eq!(v[0].text, "ok");
        assert_eq!(v[1].title, "safegnp.exe[31m e\u{301}\u{301}");
        assert_eq!(v[1].text, "a b");
        assert!(v[2].title.chars().count() <= TITLE + 1 && v[2].text.chars().count() <= TEXT + 1 && v[2].text.ends_with("word…"));
        assert!(v.iter().all(|i| i.link == From::Arch.page()), "no link leaves the site");
        for bad in ["", "<html><title>Captive portal</title></html>", "<item", "<item></item>", "<item><title></title></item>", "&#x110000;&#xD800;<item><title>&#xFFFFFFFFF;&;&</title>"] {
            assert!(parse(bad, From::Arch).is_empty(), "{bad}");
        }
    }

    #[test]
    fn a_flood_is_cut() {
        let v = parse(&feed(&item("t", "l", "d").repeat(20_000)), From::Cachy);
        assert_eq!(v.len(), MOST);
    }

    #[test]
    fn ordinary_words_name_nothing() {
        let v = parse(&feed(&item("Which file to update for linux and python", "", "&lt;code&gt;grub-install&lt;/code&gt; &lt;code&gt;nvidia-utils=1&lt;/code&gt;")), From::Arch);
        let here: HashSet<String> = ["which", "file", "linux", "python", "nvidia-utils"].map(String::from).into();
        assert_eq!(names(&v[0], &here), ["nvidia-utils"]);
    }
}
