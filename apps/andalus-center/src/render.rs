//! `andalus-center --render-previews <dir>`: draws the previews of the look options whose font,
//! icon or cursor theme is installed here, with the same widgets the Look page uses, and writes
//! them as lossless WebP at 2× (`<dir>/fonts|icons|cursors/<name>.webp`). Run in a VM where the
//! candidate packages are installed (scripts/render-look-previews.sh); the Look page shows these
//! images for what the user's PC does not have yet. Font specimens are dark ink on transparent
//! (the dark theme inverts them), icons and cursors keep their colours.
use crate::lookdata::LookCtx;
use adw::prelude::*;
use gtk::{gdk, glib, graphene};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

pub fn run(app: &adw::Application, dir: String) {
    crate::studio::apply_appearance("light");
    let win = adw::ApplicationWindow::builder().application(app).title("Andalus Center previews").default_width(1100).default_height(900).build();
    let col = gtk::Box::new(gtk::Orientation::Vertical, 24);
    col.set_margin_top(24);
    col.set_margin_start(24);
    col.set_margin_end(24);
    let sc = gtk::ScrolledWindow::builder().child(&col).build();
    win.set_content(Some(&sc));
    win.present();
    let app = app.clone();
    glib::spawn_future_local(async move {
        let r = crate::engine::bg(|| -> Result<LookCtx, String> {
            let look = Arc::new(andalus_core::look::load()?);
            let tw = Arc::new(andalus_core::tweaks::load()?);
            let sys = Arc::new(andalus_core::system::System::probe());
            crate::lookdata::load(look, tw, sys)
        })
        .await;
        let lc = match r {
            Ok(lc) => Rc::new(lc),
            Err(e) => {
                eprintln!("andalus-center: {e}");
                app.quit();
                return;
            }
        };
        let tweaks = andalus_core::tweaks::load().unwrap_or_default();
        // (output file, widget)
        let mut jobs: Vec<(PathBuf, gtk::Widget)> = vec![];
        let mut missing: Vec<String> = vec![];
        let mut seen = std::collections::BTreeSet::new();
        for t in tweaks.iter().filter(|t| t.choice.is_some()) {
            let Some(p) = &t.preview else { continue };
            let v = |k: &str| p.values.get(k).cloned().unwrap_or_default();
            let (kind, name, w): (&str, String, Option<gtk::Widget>) = match p.kind.as_str() {
                "font" => {
                    let f = v("family");
                    let w = lc.has_font(&f).then(|| {
                        let (text, size, ar) = match v("sample").as_str() {
                            "code" => (crate::preview::SAMPLE_CODE, 12.5, false),
                            "arabic" => (crate::preview::SAMPLE_AR, 16.0, true),
                            _ => (crate::preview::SAMPLE_UI, 13.5, false),
                        };
                        let l = crate::preview::specimen_label(&f, text, size, ar);
                        l.set_wrap(false);
                        l.set_halign(gtk::Align::Start);
                        l.upcast()
                    });
                    ("fonts", f, w)
                }
                "icons" => {
                    let th = v("theme");
                    let w = lc.has_icons(&th).then(|| crate::preview::icon_grid(&lc, &th));
                    ("icons", th, w)
                }
                "cursor" => {
                    let th = v("theme");
                    let w = lc.cursors.contains_key(&th).then(|| crate::preview::cursor_row(&lc, &th));
                    ("cursors", th, w)
                }
                _ => continue,
            };
            if !seen.insert(format!("{kind}/{name}")) {
                continue;
            }
            match w {
                Some(w) => {
                    w.set_halign(gtk::Align::Start);
                    col.append(&w);
                    jobs.push((Path::new(&dir).join(crate::preview::asset_path(kind, &name)), w));
                }
                None => missing.push(format!("{kind}/{name}")),
            }
        }
        // let everything lay out and the icon themes load
        glib::timeout_future(std::time::Duration::from_millis(1500)).await;
        for (path, w) in &jobs {
            match capture2(w).and_then(|(wd, ht, px)| write_webp(path, wd, ht, &px)) {
                Ok(()) => println!("{}", path.display()),
                Err(e) => eprintln!("{}: {e}", path.display()),
            }
        }
        for m in missing {
            println!("not installed here: {m}");
        }
        app.quit();
    });
}

/// A widget at twice its size, as straight RGBA.
fn capture2(w: &gtk::Widget) -> Result<(u32, u32, Vec<u8>), String> {
    let (width, height) = (w.width(), w.height());
    if width <= 0 || height <= 0 {
        return Err("not laid out".into());
    }
    let paintable = gtk::WidgetPaintable::new(Some(w));
    let snap = gtk::Snapshot::new();
    snap.scale(2.0, 2.0);
    paintable.snapshot(&snap, width as f64, height as f64);
    let node = snap.to_node().ok_or("nothing drawn")?;
    let renderer = w.native().and_then(|n| n.renderer()).ok_or("no renderer")?;
    let tex: gdk::Texture = renderer.render_texture(&node, Some(&graphene::Rect::new(0.0, 0.0, (width * 2) as f32, (height * 2) as f32)));
    let mut dl = gdk::TextureDownloader::new(&tex);
    dl.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = dl.download_bytes();
    let (tw, th) = (tex.width() as usize, tex.height() as usize);
    let mut px = Vec::with_capacity(tw * th * 4);
    for row in 0..th {
        px.extend_from_slice(&bytes[row * stride..row * stride + tw * 4]);
    }
    Ok((tw as u32, th as u32, px))
}

fn write_webp(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    image_webp::WebPEncoder::new(std::io::BufWriter::new(f)).encode(rgba, w, h, image_webp::ColorType::Rgba8).map_err(|e| e.to_string())
}
