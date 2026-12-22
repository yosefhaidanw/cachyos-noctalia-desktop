//! Compiles the bundled symbolic icons (data/icons, see data/icons/NOTICE) into a GResource that
//! main.rs registers; GTK finds them under /org/andalus/Center/icons.
use std::path::Path;
use std::process::Command;

fn main() {
    let dir = Path::new("data/icons");
    println!("cargo:rerun-if-changed=data/icons");
    let mut files: Vec<String> = std::fs::read_dir(dir.join("scalable/actions"))
        .expect("data/icons/scalable/actions")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".svg"))
        .collect();
    files.sort();
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gresources>\n  <gresource prefix=\"/org/andalus/Center/icons/scalable/actions\">\n");
    for f in &files {
        xml.push_str(&format!("    <file alias=\"{f}\" compressed=\"true\" preprocess=\"xml-stripblanks\">scalable/actions/{f}</file>\n"));
    }
    xml.push_str("  </gresource>\n</gresources>\n");
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    let spec = Path::new(&out).join("icons.gresource.xml");
    std::fs::write(&spec, xml).expect("write the gresource spec");
    let target = Path::new(&out).join("icons.gresource");
    let st = Command::new("glib-compile-resources")
        .arg(format!("--sourcedir={}", dir.display()))
        .arg(format!("--target={}", target.display()))
        .arg(&spec)
        .status()
        .expect("glib-compile-resources (glib2) is needed to build andalus-center");
    assert!(st.success(), "glib-compile-resources failed");
    logos(Path::new(&out));
}

/// The two SVG logos as 128 px PNGs (their own size), drawn by librsvg like GTK's SVG loader does:
/// GTK decodes a PNG in-process, while an SVG texture starts a sandboxed glycin loader (bwrap and
/// glycin-svg, ~70 ms and ~23 MB that stay around). An empty file when rsvg-convert (librsvg,
/// which GTK 4 depends on) is not there: the app then uses the SVG as before.
fn logos(out: &Path) {
    for (svg, png) in [("data/andalus-center.svg", "andalus-center-128.png"), ("../andalus-desktop/data/andalus-desktop.svg", "andalus-desktop-128.png")] {
        println!("cargo:rerun-if-changed={svg}");
        let target = out.join(png);
        let ok = Command::new("rsvg-convert").args(["--width", "128", "--height", "128", "--format", "png", "--output"]).arg(&target).arg(svg).status().is_ok_and(|s| s.success());
        if !ok {
            println!("cargo:warning=rsvg-convert could not draw {svg}: the app loads the SVG instead");
            std::fs::write(&target, b"").expect("write the logo placeholder");
        }
    }
}
