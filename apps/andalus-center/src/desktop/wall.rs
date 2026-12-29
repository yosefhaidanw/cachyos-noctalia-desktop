//! The person's own wallpaper, for the desktops in small. It is looked for and made small off the UI
//! thread; until it is there, and where it cannot be read, the court's photographs stand in. It is
//! kept in memory only: no file, no export and no report ever names it.
use gtk::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// So wide is it kept: as wide as the largest desktop in small.
const WIDE: i32 = 1600;
/// A picture with more points than this is left alone (its decoding could take gigabytes).
const MOST: i64 = 120_000_000;

#[derive(Clone)]
pub struct Wall {
    pub sharp: gdk::Texture,
    /// with no detail left: the ground for a thing that is a thin line itself
    pub soft: gdk::Texture,
}

/// Pixels that can cross threads.
struct Raw {
    size: (i32, i32),
    alpha: bool,
    stride: usize,
    bytes: glib::Bytes,
}

type Seen = (PathBuf, Option<SystemTime>);

thread_local! {
    static NOW: RefCell<Option<Wall>> = const { RefCell::new(None) };
    static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) };
    static TURN: Cell<i32> = const { Cell::new(0) };
}

pub fn now() -> Option<Wall> {
    NOW.with_borrow(Clone::clone)
}

/// Goes up with every new wallpaper: what was drawn over an older one is drawn again.
pub fn turn() -> i32 {
    TURN.get()
}

/// Which file it is: Andalus Studio knows (with Noctalia, and without), else Plasma's own setting.
/// Pictures of the app never show it, unless one is named for them.
fn file(studio: bool) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ANDALUS_CENTER_WALL") {
        return Some(p.into());
    }
    if std::env::args().any(|a| a == "--screenshot") {
        return None;
    }
    let asked = || andalus_core::system::output("andalus-desktop", &["wall", "current"], 2);
    let p = studio.then(asked).flatten().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    p.or_else(|| {
        let c = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))?;
        plasma(&std::fs::read_to_string(c.join("plasma-org.kde.plasma.desktop-appletsrc")).ok()?)
    })
    .map(PathBuf::from)
}

/// The first picture in Plasma's settings of the desktops (a folder is a package: not read).
fn plasma(text: &str) -> Option<String> {
    let mut of_picture = false;
    text.lines().find_map(|l| {
        if l.starts_with('[') {
            of_picture = l.contains("[Wallpaper][org.kde.image]");
        }
        l.strip_prefix("Image=").filter(|_| of_picture).map(|v| v.strip_prefix("file://").unwrap_or(v).to_string())
    })
}

fn small(p: &gdk_pixbuf::Pixbuf) -> Raw {
    Raw { size: (p.width(), p.height()), alpha: p.has_alpha(), stride: p.rowstride() as usize, bytes: p.read_pixel_bytes() }
}

fn read(p: &Path) -> Option<[Raw; 2]> {
    if !p.is_file() {
        return None;
    }
    let (_, w, h) = gdk_pixbuf::Pixbuf::file_info(p)?;
    if w < 1 || h < 1 || i64::from(w) * i64::from(h) > MOST {
        return None;
    }
    let sharp = gdk_pixbuf::Pixbuf::from_file_at_scale(p, w.min(WIDE), -1, true).ok()?;
    let sharp = sharp.apply_embedded_orientation().unwrap_or(sharp);
    let soft = soften(&sharp)?;
    Some([small(&sharp), small(&soft)])
}

/// Made tiny and large again.
fn soften(p: &gdk_pixbuf::Pixbuf) -> Option<gdk_pixbuf::Pixbuf> {
    use gdk_pixbuf::InterpType::{Bilinear, Hyper};
    let tall = |w: i32| (w * p.height() / p.width().max(1)).max(1);
    p.scale_simple(28, tall(28), Bilinear)?.scale_simple(420, tall(420), Hyper)
}

fn texture(r: &Raw) -> gdk::Texture {
    let f = if r.alpha { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
    gdk::MemoryTexture::new(r.size.0, r.size.1, f, &r.bytes, r.stride).upcast()
}

/// A photograph of ours without its details.
pub fn softened(t: &gdk::Texture) -> Option<gdk::Texture> {
    thread_local! { static KEPT: RefCell<Vec<(usize, gdk::Texture)>> = const { RefCell::new(vec![]) }; }
    let key = t.as_ptr() as usize;
    if let Some(s) = KEPT.with_borrow(|k| k.iter().find(|(i, _)| *i == key).map(|(_, s)| s.clone())) {
        return Some(s);
    }
    let mut d = gdk::TextureDownloader::new(t);
    d.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = d.download_bytes();
    let p = gdk_pixbuf::Pixbuf::from_bytes(&bytes, gdk_pixbuf::Colorspace::Rgb, true, 8, t.width(), t.height(), stride as i32);
    let s = texture(&small(&soften(&p)?));
    // (there are two photographs, and they live as long as the app)
    KEPT.with_borrow_mut(|k| k.push((key, s.clone())));
    Some(s)
}

/// Look for it; `then` is called when there is another one than before.
pub fn look(studio: bool, then: impl FnOnce() + 'static) {
    let seen = SEEN.with_borrow(Clone::clone);
    glib::spawn_future_local(async move {
        let got = gio::spawn_blocking(move || {
            let f = file(studio)?;
            let key: Seen = (f.clone(), std::fs::metadata(&f).and_then(|m| m.modified()).ok());
            (seen.as_ref() != Some(&key)).then(|| (key, read(&f)))
        })
        .await;
        let Ok(Some((key, raw))) = got else { return };
        SEEN.with_borrow_mut(|s| *s = Some(key));
        NOW.with_borrow_mut(|n| *n = raw.map(|[a, b]| Wall { sharp: texture(&a), soft: texture(&b) }));
        TURN.set(TURN.get() + 1);
        then();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plasmas_picture_is_found() {
        let t = "[Containments][1][General]\nImage=no\n[Containments][1][Wallpaper][org.kde.image][General]\nImage=file:///pictures/a b.jpg\n";
        assert_eq!(plasma(t).as_deref(), Some("/pictures/a b.jpg"));
        assert_eq!(plasma("[Containments][1][Wallpaper][org.kde.color][General]\nImage=/x\n"), None);
    }

    /// Missing, empty, a folder, a text or a video: the court's photographs stand in.
    #[test]
    fn what_is_no_picture_is_left_alone() {
        let d = std::env::temp_dir().join(format!("andalus-wall-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (n, b) in [("empty.jpg", &b""[..]), ("text.png", b"not a picture"), ("film.mp4", b"\0\0\0\x18ftypmp42")] {
            std::fs::write(d.join(n), b).unwrap();
            assert!(read(&d.join(n)).is_none(), "{n}");
            std::fs::remove_file(d.join(n)).unwrap();
        }
        assert!(read(&d).is_none() && read(&d.join("gone.jpg")).is_none());
        std::fs::remove_dir(&d).unwrap();
    }

    #[test]
    fn a_large_picture_is_made_small() {
        let f = std::env::temp_dir().join(format!("andalus-wall-{}.png", std::process::id()));
        gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, false, 8, 3200, 1800).unwrap().savev(&f, "png", &[]).unwrap();
        let [sharp, soft] = read(&f).unwrap();
        std::fs::remove_file(&f).unwrap();
        assert_eq!((sharp.size, soft.size), ((1600, 900), (420, 236)));
    }
}
