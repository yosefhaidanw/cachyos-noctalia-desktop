//! "Where did my space go?", under Performance beside the disk: a basin for every kind of file,
//! filled by its share of all that was counted, and the largest folders below. It counts only after a
//! press (andalus_core::space has the rules) and stops when the page is left. It never deletes or
//! moves anything: a row opens the folder, or the fix that exists already.
use super::home::heading;
use super::part::way;
use super::windows::open_folder;
use crate::court::Basin;
use crate::engine::{self, Level};
use crate::i18n::{tr, trf, try_tr};
use crate::studio::Studio;
use crate::theme::{self, Width};
use crate::widgets::{self, label, ltr, stat_text};
use adw::prelude::*;
use andalus_core::live;
use andalus_core::space::{self, Counting, End, Kind, Report};
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

pub fn load_css() {
    theme::sheet(include_str!("../space.css"), 15);
}

fn icon(k: Kind) -> &'static str {
    match k {
        Kind::Games => "studio-applications-games-symbolic",
        Kind::Videos => "studio-camera-video-symbolic",
        Kind::Pictures => "studio-applications-graphics-symbolic",
        Kind::Downloads => "studio-folder-download-symbolic",
        Kind::Flatpak => "studio-package-x-generic-symbolic",
        Kind::Packages => "studio-archive-symbolic",
        Kind::Machines => "studio-vm-symbolic",
        Kind::Builds => "studio-code-symbolic",
        Kind::Data => "studio-emblem-system-symbolic",
        Kind::Caches => "studio-layers-symbolic",
        Kind::Trash => "studio-user-trash-symbolic",
        Kind::Other => "studio-x-office-document-symbolic",
    }
}

fn named(k: Kind, what: char) -> &'static str {
    try_tr(&format!("sp.{what}_{}", k.id())).unwrap_or("")
}

/// What the fix "Disk full" can empty is opened there.
fn has_fix(k: Kind) -> bool {
    matches!(k, Kind::Packages | Kind::Trash)
}

/// In the units disks are sold in.
fn size(b: u64) -> String {
    let g = b as f64 / 1e9;
    stat_text(&match g {
        g if g >= 1000.0 => format!("{:.2} TB", g / 1000.0),
        g if g >= 9.95 => format!("{g:.0} GB"),
        g if g >= 0.9995 => format!("{g:.1} GB"),
        g => format!("{:.0} MB", (g * 1000.0).ceil()),
    })
}

/// 1811226 → "1,811,226"
fn grouped(n: u64) -> String {
    let d = n.to_string().into_bytes();
    let parts: Vec<String> = d.rchunks(3).rev().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
    stat_text(&parts.join(","))
}

/// "~/Videos"
fn place(p: &Path, home: &Path) -> String {
    ltr(&match p.strip_prefix(home) {
        Ok(r) if r.as_os_str().is_empty() => "~".into(),
        Ok(r) => format!("~/{}", r.display()),
        Err(_) => p.display().to_string(),
    })
}

struct Tile {
    kind: Kind,
    button: gtk::Button,
    size: gtk::Label,
    basin: Basin,
    /// where most of it is
    at: RefCell<Option<PathBuf>>,
}

impl Tile {
    fn new(st: &Rc<Studio>, kind: Kind) -> Rc<Tile> {
        let name = named(kind, 'k');
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let i = gtk::Image::from_icon_name(icon(kind));
        i.set_accessible_role(gtk::AccessibleRole::Presentation);
        head.append(&i);
        head.append(&super::home::short(name, "need-title"));
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.set_valign(gtk::Align::Center);
        let size = label("–", &["sp-size", "none"]);
        size.set_wrap(false);
        words.append(&head);
        words.append(&size);
        let basin = Basin::new(name);
        basin.set_valign(gtk::Align::Center);
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.append(&words);
        b.append(&basin);
        let button = gtk::Button::builder().child(&b).hexpand(true).sensitive(false).build();
        for c in ["ledge", "sp-kind"] {
            button.add_css_class(c);
        }
        let open = if has_fix(kind) { tr("sp.open_fix") } else { tr("sp.open") };
        button.set_tooltip_text(Some(&format!("{}\n{open}", named(kind, 't'))));
        let t = Rc::new(Tile { kind, button, size, basin, at: RefCell::default() });
        let (w, me) = (Rc::downgrade(st), Rc::downgrade(&t));
        t.button.connect_clicked(move |_| {
            let (Some(st), Some(t)) = (w.upgrade(), me.upgrade()) else { return };
            if has_fix(t.kind) {
                st.go_at("troubleshoot", Some("disk-space".into()));
            } else if let Some(p) = t.at.borrow().as_ref() {
                open_folder(&st, p);
            }
        });
        t.set(None, 0);
        t
    }

    /// Its bytes (None: not counted yet) of so many in all.
    fn set(&self, bytes: Option<u64>, all: u64) {
        let text = match bytes {
            None => "–".into(),
            Some(0) => tr("sp.nothing").to_string(),
            Some(b) => size(b),
        };
        self.size.set_text(&text);
        if bytes.unwrap_or(0) > 0 { self.size.remove_css_class("none") } else { self.size.add_css_class("none") }
        self.basin.set(bytes.filter(|b| *b > 0 && all > 0).map(|b| b as f64 / all as f64));
        self.button.update_property(&[gtk::accessible::Property::Label(named(self.kind, 'k')), gtk::accessible::Property::Description(&text)]);
    }
}

struct Page {
    st: std::rc::Weak<Studio>,
    tiles: Vec<Rc<Tile>>,
    below: gtk::Box,
    basin: Basin,
    sum: gtk::Label,
    files: gtk::Label,
    used: gtk::Label,
    of: gtk::Label,
    go: gtk::Button,
    when: gtk::Label,
    shares: gtk::Label,
    runs: RefCell<Option<Counting>>,
    /// used on the disk, the measure while it counts
    disk: Cell<Option<(u64, u64)>>,
}

impl Page {
    fn sums(&self, bytes: u64, files: u64) {
        self.sum.set_text(&size(bytes));
        self.files.set_text(&trf("sp.of_files", &[&grouped(files)]));
        self.basin.set(Some(self.disk.get().filter(|d| d.1 > 0).map_or(0.0, |d| (bytes as f64 / d.1 as f64).clamp(0.0, 1.0))));
    }

    fn set_disk(&self, d: Option<(u64, u64)>) {
        self.disk.set(d);
        if let Some((all, used)) = d {
            self.used.set_text(&size(used));
            self.of.set_text(&trf("sp.uses", &[&size(all)]));
        }
    }

    /// Nothing is counted yet.
    fn empty(&self) {
        self.tiles.iter().for_each(|t| t.set(None, 0));
        self.sum.set_text("–");
        self.files.set_text(tr("sp.ready_d"));
        self.basin.set(None);
        self.wait();
    }

    fn wait(&self) {
        self.tiles.iter().for_each(|t| t.button.set_sensitive(false));
        widgets::clear(&self.below);
        self.below.append(&title(tr("sp.folders")));
        self.below.append(&label(tr("sp.folders_wait"), &["need-sub"]));
    }

    fn button(&self, text: &str, main: bool) {
        self.go.set_label(text);
        self.go.set_css_classes(&[if main { "basket-go" } else { "ledge" }, "sp-go"]);
    }

    fn begin(self: &Rc<Self>) {
        self.wait();
        self.runs.replace(Some(space::start()));
        self.button(tr("sp.stop"), false);
        self.basin.filling(true);
        let me = Rc::downgrade(self);
        // (it looks at counters in memory, and only until the count is over or the page is left)
        glib::spawn_future_local(async move {
            loop {
                let Some(p) = me.upgrade() else { return };
                let Some((end, n)) = p.runs.borrow().as_ref().map(|c| (c.end(), c.so_far())) else { return };
                match end {
                    None => {
                        if let Some(c) = p.runs.borrow().as_ref() {
                            // (nothing met yet is not "nothing")
                            p.tiles.iter().for_each(|t| t.set(Some(c.kind(t.kind)).filter(|b| *b > 0), n.1));
                        }
                        p.sums(n.1, n.0);
                    }
                    Some(end) => {
                        p.runs.replace(None);
                        p.basin.filling(false);
                        match end {
                            End::Done(r) => p.show(&r),
                            End::Stopped => p.rest(),
                            End::Failed(e) => {
                                p.empty();
                                p.button(tr("sp.count"), true);
                                widgets::clear(&p.below);
                                p.below.append(&widgets::notice(Level::Fail, tr("sp.failed"), &ltr(&e)));
                            }
                        }
                        return;
                    }
                }
                drop(p);
                glib::timeout_future(Duration::from_millis(150)).await;
            }
        });
    }

    /// What there is without counting: the last answer, or nothing yet.
    fn rest(&self) {
        match space::last() {
            Some(r) => self.show(&r),
            None => {
                self.empty();
                self.button(tr("sp.count"), true);
            }
        }
    }

    fn show(&self, r: &Arc<Report>) {
        let Some(st) = self.st.upgrade() else { return };
        self.set_disk(r.disk);
        self.sums(r.bytes, r.files);
        self.shares.set_visible(r.shares);
        self.button(tr("sp.again"), false);
        let at = glib::DateTime::from_unix_local(r.at as i64).ok().and_then(|t| t.format("%H:%M").ok());
        self.when.set_text(&at.map(|t| trf("sp.at", &[&t])).unwrap_or_default());
        for (t, (_, bytes, at)) in self.tiles.iter().zip(&r.kinds) {
            t.set(Some(*bytes), r.bytes);
            t.button.set_sensitive(*bytes > 0);
            t.at.replace(at.clone());
        }
        widgets::clear(&self.below);
        self.below.append(&title(tr("sp.folders")));
        if r.folders.is_empty() {
            self.below.append(&label(tr("sp.folders_none"), &["need-sub"]));
        }
        let most = r.folders.first().map_or(1, |f| f.bytes);
        for f in &r.folders {
            self.below.append(&row(&st, &f.path, f.bytes, most, &r.home));
        }
        // what the sum leaves out is said, not hidden
        let name = |p: &Path| place(p, &r.home);
        let mut left: Vec<String> = r.system_closed.iter().map(|p| trf("sp.root_only", &[&name(p)])).collect();
        left.extend(r.mounts.iter().map(|p| trf("sp.mount", &[&name(p)])));
        left.extend(r.closed_in.iter().take(CLOSED).map(|(p, n)| trf("sp.closed_in", &[&grouped(*n), &name(p)])));
        let more = r.closed.saturating_sub(r.closed_in.iter().take(CLOSED).map(|c| c.1).sum());
        if more > 0 {
            left.push(trf("sp.closed_more", &[&grouped(more)]));
        }
        if left.is_empty() && r.snapshots.is_empty() {
            return;
        }
        self.below.append(&title(tr("sp.not")));
        if !r.snapshots.is_empty() {
            self.below.append(&label(tr("sp.snaps"), &["sp-note"]));
            if super::dashboard::has_snapshots_app() {
                self.below.append(&way(&st, tr("dash6.snaps"), tr("part.snaps_d"), "ext", super::dashboard::open_snapshots));
            }
        }
        left.iter().for_each(|t| self.below.append(&label(t, &["sp-note"])));
    }
}

/// So many places with closed folders are named.
const CLOSED: usize = 4;

fn title(text: &str) -> gtk::Label {
    let h = heading(text);
    h.add_css_class("sp-head");
    h
}

/// A folder: its name, its share of the largest, its size. It opens in the file manager.
fn row(st: &Rc<Studio>, p: &Path, bytes: u64, most: u64, home: &Path) -> gtk::Button {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let i = gtk::Image::from_icon_name("studio-document-open-symbolic");
    i.set_accessible_role(gtk::AccessibleRole::Presentation);
    b.append(&i);
    let name = place(p, home);
    let l = gtk::Label::new(Some(&name));
    l.set_xalign(0.0);
    l.set_hexpand(true);
    l.set_width_chars(10);
    l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    b.append(&l);
    let bar = gtk::LevelBar::new();
    bar.add_css_class("use");
    for o in ["low", "high", "full"] {
        bar.remove_offset_value(Some(o));
    }
    bar.set_width_request(if theme::width() == Width::Small { 70 } else { 170 });
    bar.set_margin_start(12);
    bar.set_valign(gtk::Align::Center);
    bar.set_value(bytes as f64 / most.max(1) as f64);
    bar.set_accessible_role(gtk::AccessibleRole::Presentation);
    b.append(&bar);
    let v = gtk::Label::new(Some(&size(bytes)));
    v.set_width_chars(8);
    v.set_xalign(1.0);
    b.append(&v);
    let r = gtk::Button::builder().child(&b).tooltip_text(&name).build();
    for c in ["flat", "sp-row"] {
        r.add_css_class(c);
    }
    r.update_property(&[gtk::accessible::Property::Label(&name), gtk::accessible::Property::Description(&size(bytes))]);
    let (w, p) = (Rc::downgrade(st), p.to_path_buf());
    r.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            open_folder(&st, &p);
        }
    });
    r
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (areas, court, room) = super::court_and_room(&super::title(tr("page.space"), tr("sp.sub")));
    let tiles: Vec<Rc<Tile>> = Kind::ALL.into_iter().map(|k| Tile::new(st, k)).collect();
    let grid = gtk::Grid::builder().column_spacing(10).row_spacing(10).column_homogeneous(true).build();
    grid.add_css_class("sp-kinds");
    let (all, g) = (tiles.clone(), grid.downgrade());
    theme::follow(&grid, move |w| {
        let Some(grid) = g.upgrade() else { return };
        let cols = match w {
            Width::Small => 2,
            Width::Normal | Width::Wide => 3,
            Width::Widest => 4,
        };
        for (i, t) in all.iter().enumerate() {
            if t.button.parent().is_some() {
                grid.remove(&t.button);
            }
            grid.attach(&t.button, i as i32 % cols, i as i32 / cols, 1, 1);
        }
    });
    let below = gtk::Box::new(gtk::Orientation::Vertical, 0);
    court.append(&grid);
    court.append(&below);
    super::tweaks::Guests::shelf(st, &court, &["remove-orphans"]);

    room.add_css_class("sp-side");
    room.append(&heading(tr("sp.room")));
    let basin = Basin::new(tr("sp.room"));
    room.append(&basin);
    let val = |n: &gtk::Label, k: &gtk::Label| {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
        b.add_css_class("val");
        b.append(n);
        b.append(k);
        room.append(&b);
    };
    let words = || (label("–", &["val-n"]), label(" ", &["val-k"]));
    let ((sum, files), (used, of)) = (words(), words());
    val(&sum, &files);
    val(&used, &of);
    let go = gtk::Button::builder().label(tr("sp.count")).build();
    room.append(&go);
    let when = label(tr("sp.gentle"), &["know-d"]);
    room.append(&when);
    let shares = label(tr("sp.shares"), &["know-d"]);
    shares.set_visible(false);
    room.append(&shares);
    room.append(&way(st, tr("sp.make"), tr("sp.make_d"), "chev", |st| st.go_at("troubleshoot", Some("disk-space".into()))));
    areas.put("r", &gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&room).build());

    let page = Rc::new(Page { st: Rc::downgrade(st), tiles, below, basin, sum, files, used, of, go, when, shares, runs: RefCell::default(), disk: Cell::new(None) });
    let me = Rc::downgrade(&page);
    page.go.connect_clicked(move |_| {
        let Some(p) = me.upgrade() else { return };
        // (what counts is told to stop, and says itself when it has)
        let runs = p.runs.borrow().as_ref().map(Counting::stop).is_some();
        if !runs {
            p.begin();
        }
    });
    page.rest();
    let me = Rc::downgrade(&page);
    st.spawn(async move {
        let (d, shares) = engine::bg(|| (live::disk_of(&live::root(), &andalus_core::data::home()), space::shares(&live::root(), &andalus_core::data::home()))).await;
        if let Some(p) = me.upgrade().filter(|p| p.disk.get().is_none()) {
            p.set_disk(d);
            p.shares.set_visible(shares);
        }
    });
    st.keep(page.clone());
    if let Ok(v) = std::env::var("ANDALUS_CENTER_SPACE_RUN") {
        page.begin();
        let go = page.go.downgrade();
        glib::timeout_add_local_once(Duration::from_millis(600), move || {
            if let Some(b) = go.upgrade().filter(|_| v == "stop") {
                b.emit_clicked();
            }
        });
    }
    areas.upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_people_read_them() {
        let t = |s: String| s.trim_matches(|c| ('\u{200e}'..='\u{200f}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c)).replace('\u{a0}', " ");
        assert_eq!([0, 7, 999, 1000, 65_536, 1_811_226].map(|n| t(grouped(n))), ["0", "7", "999", "1,000", "65,536", "1,811,226"]);
        assert_eq!([1, 512_000_000, 999_600_000, 1_540_000_000, 166_754_000_000, 1_250_000_000_000].map(|n| t(size(n))), ["1 MB", "512 MB", "1.0 GB", "1.5 GB", "167 GB", "1.25 TB"]);
    }

    #[test]
    fn every_kind_has_its_words() {
        for k in Kind::ALL {
            assert!(!named(k, 'k').is_empty() && !named(k, 't').is_empty(), "{k:?}");
        }
    }
}
