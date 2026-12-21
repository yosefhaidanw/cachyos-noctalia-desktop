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
}
