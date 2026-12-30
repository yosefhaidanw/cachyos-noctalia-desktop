//! What a Windows program says about itself: its version, and who signed it. Files from the internet
//! are read here, so every place in them is looked up with care and nothing of them is run.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// More than this is no part of a program that is read whole.
const MOST: u64 = 512 << 20;

struct Pe {
    file: File,
    /// where the optional header begins, and the entry that says where the signature is
    opt: u64,
    cert: u64,
    sections: u64,
    count: u64,
}

fn at(f: &mut File, pos: u64, n: usize) -> Option<Vec<u8>> {
    let mut b = vec![0; n];
    f.seek(SeekFrom::Start(pos)).ok()?;
    f.read_exact(&mut b).ok()?;
    Some(b)
}

fn u16_of(b: &[u8], i: usize) -> Option<u64> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?).into())
}

fn u32_of(b: &[u8], i: usize) -> Option<u64> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?).into())
}

fn open(p: &Path) -> Option<Pe> {
    let mut file = File::open(p).ok()?;
    let dos = at(&mut file, 0, 64)?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let pe = u32_of(&dos, 60)?;
    let h = at(&mut file, pe, 26)?;
    if &h[..4] != b"PE\0\0" {
        return None;
    }
    let opt = pe + 24;
    let dirs = match u16_of(&h, 24)? {
        0x20b => 112,
        0x10b => 96,
        _ => return None,
    };
    Some(Pe { file, opt, cert: opt + dirs + 4 * 8, sections: opt + u16_of(&h, 20)?, count: u16_of(&h, 6)? })
}

/// A version as Windows shows it: 2.7.0.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64);

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let p = |i: u32| (self.0 >> (16 * i)) & 0xffff;
        write!(f, "{}.{}.{}.{}", p(3), p(2), p(1), p(0))
    }
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let v: Vec<u16> = s.split('.').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
        (v.len() == 4).then(|| Version(v.iter().fold(0, |a, x| a << 16 | u64::from(*x))))
    }
}

/// The version in a program's resources.
pub fn version(p: &Path) -> Option<Version> {
    let mut pe = open(p)?;
    let table = at(&mut pe.file, pe.sections, usize::try_from(pe.count).ok()? * 40)?;
    let s = table.chunks(40).find(|s| s.starts_with(b".rsrc\0"))?;
    let (size, from) = (u32_of(s, 16)?.min(64 << 20), u32_of(s, 20)?);
    let mut b = vec![];
    pe.file.seek(SeekFrom::Start(from)).ok()?;
    pe.file.take(size).read_to_end(&mut b).ok()?;
    let i = b.windows(4).position(|w| w == [0xbd, 0x04, 0xef, 0xfe])?;
    Some(Version(u32_of(&b, i + 8)? << 32 | u32_of(&b, i + 12)?)).filter(|v| v.0 != 0)
}

/// One element of a signature: its first and last place in `b`.
fn element(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let mut l = usize::from(*b.get(i + 1)?);
    let mut j = i + 2;
    if l & 0x80 != 0 {
        let n = l & 0x7f;
        if n == 0 || n > 4 {
            return None;
        }
        l = b.get(j..j + n)?.iter().fold(0, |a, x| a << 8 | usize::from(*x));
        j += n;
    }
    let end = j.checked_add(l)?;
    (end <= b.len()).then_some((j, end))
}

/// What the signature is about (a checksum of the program and which one it is), inside of it.
fn content(p7: &[u8]) -> Option<&[u8]> {
    let into = |i| element(p7, i).map(|e| e.0);
    let past = |i| element(p7, i).map(|e| e.1);
    // ContentInfo { oid, [0] SignedData { version, algorithms, ContentInfo { oid, [0] this } } }
    let signed = into(into(past(into(0)?)?)?)?;
    let inner = into(past(past(signed)?)?)?;
    let (a, e) = element(p7, into(past(inner)?)?)?;
    p7.get(a..e)
}

fn fed(cmd: &str, args: &[&str], input: &mut dyn Read) -> Option<Vec<u8>> {
    let mut c = Command::new(cmd).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let sent = std::io::copy(input, c.stdin.as_mut()?).is_ok();
    drop(c.stdin.take());
    let o = c.wait_with_output().ok()?;
    (sent && o.status.success()).then_some(o.stdout)
}

/// Whose program this is: the name in its signature, when the signature is good, comes from someone
/// this system knows, and the program is still what was signed. None: not signed, or changed since.
/// (`openssl` and the checksums are part of every system here.)
pub fn signer(p: &Path) -> Option<String> {
    let mut pe = open(p)?;
    let len = pe.file.metadata().ok()?.len();
    let dir = at(&mut pe.file, pe.cert, 8)?;
    let (from, size) = (u32_of(&dir, 0)?, u32_of(&dir, 4)?);
    if !(8..=1 << 20).contains(&size) || from <= pe.cert + 8 || from + size != len || len > MOST {
        return None;
    }
    let cert = at(&mut pe.file, from, usize::try_from(size).ok()?)?;
    let p7 = cert.get(8..usize::try_from(u32_of(&cert, 0)?).ok()?)?;
    let about = content(p7)?;
    // the program without its own checksum, the place of the signature and the signature
    let whole = |sum: &str| {
        let part = |a: u64, b: u64| -> Option<std::io::Take<File>> {
            let mut f = File::open(p).ok()?;
            f.seek(SeekFrom::Start(a)).ok()?;
            Some(f.take(b - a))
        };
        let mut all = part(0, pe.opt + 64)?.chain(part(pe.opt + 68, pe.cert)?).chain(part(pe.cert + 8, from)?);
        let hex = String::from_utf8(fed(sum, &[], &mut all)?).ok()?;
        let hex = hex.split_whitespace().next()?;
        (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>()
    };
    if !["sha256sum", "sha1sum"].iter().any(|s| whole(s).is_some_and(|h| h.len() >= 20 && about.ends_with(&h))) {
        return None;
    }
    let work = Scrap::new()?;
    let (a, b) = (work.0.join("about"), work.0.join("signer.pem"));
    File::create(&a).and_then(|mut f| f.write_all(about)).ok()?;
    let (a, b) = (a.to_str()?, b.to_str()?);
    // (the time is not looked at: a program stays its maker's when the certificate has run out)
    fed("openssl", &["smime", "-verify", "-inform", "DER", "-content", a, "-binary", "-purpose", "any", "-no_check_time", "-signer", b, "-out", "/dev/null"], &mut { p7 })?;
    let said = fed("openssl", &["x509", "-in", b, "-noout", "-subject", "-nameopt", "multiline,utf8,-esc_msb"], &mut std::io::empty())?;
    String::from_utf8_lossy(&said).lines().find_map(|l| Some(l.trim().strip_prefix("commonName")?.split_once('=')?.1.trim().to_string()))
}

/// A folder of its own that is gone after.
struct Scrap(PathBuf);

impl Scrap {
    fn new() -> Option<Scrap> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("andalus-signed-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700).create(&d).ok()?;
        Some(Scrap(d))
    }
}

impl Drop for Scrap {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        let v = Version(0x2000700000000);
        assert_eq!((v.to_string(), Version::parse("2.7.0.0")), ("2.7.0.0".into(), Some(v)));
        assert!(Version::parse("2.7").is_none() && Version::parse("a.b.c.d").is_none());
        assert!(Version::parse("2.7.1.0") > Some(v));
    }

    #[test]
    fn what_is_no_program_says_nothing() {
        let d = crate::scratch::Scratch::new("winexe");
        for (n, b) in [("empty", vec![]), ("page", b"<html>".to_vec()), ("short", b"MZ".to_vec()), ("mz", [b"MZ".as_slice(), &[0xff; 200]].concat())] {
            let p = d.join(n);
            std::fs::write(&p, b).unwrap();
            assert!(version(&p).is_none() && signer(&p).is_none(), "{n}");
        }
        assert!(element(&[0x30, 0x84, 0xff, 0xff, 0xff, 0xff], 0).is_none() && element(&[0x30], 0).is_none());
        assert!(content(&[0x30, 0x02, 0x06, 0x00]).is_none());
    }

    /// By hand: ANDALUS_EXES=<one on each line>.
    #[test]
    #[ignore]
    fn real_exe() {
        for p in std::env::var("ANDALUS_EXES").unwrap_or_default().lines().map(Path::new) {
            println!("{}: {:?} {:?}", p.display(), version(p).map(|v| v.to_string()), signer(p));
        }
    }
}
