//! The change flow's shared pieces (Review, the confirm dialog, Apply and Done): what a plan
//! installs, removes and sets, shown as small cards with the app's own icon or the setting's
//! group icon, so a run can be checked at a glance. The package lists, files and the raw log stay
//! one click away on each page.
use crate::engine::Ctx;
use crate::i18n::tr;
use crate::pic::Pic;
use crate::shelf::Shelf;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::plan::Plan;

pub fn load_css() {
    crate::theme::sheet(include_str!("changes.css"), 13);
}

/// Where an item stands: before (Review), while it runs (Apply) and after (Done).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Review: nothing shown on the icon
    None,
    Waiting,
    Working,
    Done,
    /// already in place, nothing to do
    Same,
    Failed,
    /// will be / was removed
    Remove,
    /// Review: changes system files (asks for the password)
    Lock,
}

impl Mark {
    fn name(self) -> &'static str {
        match self {
            Mark::None => "none",
            Mark::Waiting => "waiting",
            Mark::Working => "working",
            Mark::Done => "done",
            Mark::Same => "same",
            Mark::Failed => "failed",
            Mark::Remove => "remove",
            Mark::Lock => "lock",
        }
    }
}

/// The group icon of a tweak's category (the Tweaks page's tiles use the same set).
pub fn category_icon(cat: &str) -> &'static str {
    match cat {
        "performance" => "studio-power-profile-performance-symbolic",
        "gaming" => "studio-input-gaming-symbolic",
        "security" => "studio-security-high-symbolic",
        "devices" | "drivers" | "hardware" => "studio-cpu-symbolic",
        "desktop" => "studio-preferences-desktop-appearance-symbolic",
        "input" => "studio-input-keyboard-symbolic",
        "browser" => "studio-web-browser-symbolic",
        "access" => "studio-input-mouse-symbolic",
        "maintenance" => "studio-edit-clear-all-symbolic",
        _ => "studio-preferences-system-symbolic",
    }
}

/// The icon for a setting: an app's setup shows the app, a tweak its group; `defaults` (the
/// default apps) a check.
pub fn tweak_icon(ctx: &Ctx, id: &str, size: i32) -> gtk::Widget {
    if let Some(app) = id.strip_prefix("app:").and_then(|a| ctx.cat.app(a)) {
        return widgets::app_icon(app, size);
    }
    let name = match id {
        "defaults" => "studio-object-select-symbolic",
        _ => ctx.tweak(id).map_or("studio-preferences-system-symbolic", crate::visual::icon_of),
    };
    sym_bubble(name)
}

/// How many settings a plan changes, counted the way Review, the confirm dialog and Done all
/// count them: one per setting (tweak or app setup, whatever number of steps it has; look parts
/// included) and one for all the default apps together.
pub fn settings_count(plan: &andalus_core::plan::Plan) -> usize {
    plan.tweaks.len() + usize::from(!plan.defaults.is_empty())
}

/// A symbolic icon on a soft square (a setting), the size of an app icon.
pub fn sym_bubble(name: &str) -> gtk::Widget {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("chg-bubble");
    b.set_size_request(32, 32);
    b.set_valign(gtk::Align::Center);
    b.set_halign(gtk::Align::Center);
    let i = gtk::Image::from_icon_name(name);
    i.set_pixel_size(16);
    i.set_vexpand(true);
    i.set_valign(gtk::Align::Center);
    b.append(&i);
    b.upcast()
}

/// An app's icon by catalog id, else a monogram of its name.
pub fn app_icon(ctx: &Ctx, id: Option<&str>, name: &str, size: i32) -> gtk::Widget {
    match id.and_then(|i| ctx.cat.app(i)) {
        Some(a) => widgets::app_icon(a, size),
        None => widgets::monogram(name, size).upcast(),
    }
}

/// The first sentence of a description, short enough for a card's second line.
pub fn one_line(s: &str) -> String {
    let s = s.trim();
    // a sentence ends at ". " before a capital (not "incl. Arabic"), or at "؛ ", a new line or " — "
    let mut end = s.len();
    for (i, _) in s.match_indices(". ") {
        let word = s[..i].rsplit(' ').next().unwrap_or("");
        if ["incl", "e.g", "i.e", "etc", "vs", "approx"].contains(&word) {
            continue;
        }
        if s[i + 2..].chars().next().is_some_and(|c| c.is_uppercase() || ('\u{0600}'..='\u{06FF}').contains(&c)) {
            end = end.min(i);
            break;
        }
    }
    for p in ["؛ ", "\n", " — "] {
        if let Some(i) = s.find(p) {
            end = end.min(i);
        }
    }
    let mut t = s[..end].trim_end_matches('.').to_string();
    if t.chars().count() > 90 {
        t = t.chars().take(88).collect::<String>().trim_end().to_string() + "…";
    }
    t
}

/// A card: icon (with a state mark at its corner), a name and one or two lines under it.
pub struct Card {
    pub child: gtk::Box,
    mark: gtk::Stack,
    caption: gtk::Label,
}

impl Card {
    pub fn new(icon: gtk::Widget, title: &str, caption: &str, mark: Mark) -> Card {
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        holder.set_size_request(36, 36);
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);
        icon.set_vexpand(true);
        holder.append(&icon);
        Card::of(&holder, title, caption, mark)
    }

    /// A picture of what it gives instead of an icon; `lines` for what is under the name.
    pub fn pictured(picture: &impl IsA<gtk::Widget>, title: &str, caption: &str, mark: Mark, lines: i32) -> Card {
        let c = Card::of(picture, title, caption, mark);
        c.child.add_css_class("chg-pictured");
        c.caption.set_lines(lines);
        if let Some(t) = c.caption.prev_sibling().and_downcast::<gtk::Label>().filter(|_| lines > 1) {
            t.set_wrap(true);
            t.set_lines(2);
        }
        c
    }

    fn of(face: &impl IsA<gtk::Widget>, title: &str, caption: &str, mark: Mark) -> Card {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        h.add_css_class("chg-card");
        let ov = gtk::Overlay::new();
        ov.set_valign(gtk::Align::Center);
        ov.set_child(Some(face));
        let m = gtk::Stack::new();
        m.add_css_class("chg-mark");
        m.set_halign(gtk::Align::End);
        m.set_valign(gtk::Align::End);
        m.add_named(&gtk::Box::new(gtk::Orientation::Horizontal, 0), Some("none"));
        m.add_named(&gtk::Box::new(gtk::Orientation::Horizontal, 0), Some("waiting"));
        let sp = adw::Spinner::new();
        sp.set_size_request(12, 12);
        m.add_named(&sp, Some("working"));
        // failed: an exclamation mark, so it never looks like the minus of a removal
        let bang = gtk::Label::new(Some("!"));
        bang.add_css_class("chg-bang");
        m.add_named(&bang, Some("failed"));
        for (n, icon) in [("done", "studio-object-select-symbolic"), ("same", "studio-object-select-symbolic"), ("remove", "studio-list-remove-symbolic"), ("lock", "studio-system-lock-screen-symbolic")] {
            let i = gtk::Image::from_icon_name(icon);
            i.set_pixel_size(10);
            m.add_named(&i, Some(n));
        }
        ov.add_overlay(&m);
        h.append(&ov);
        let v = gtk::Box::new(gtk::Orientation::Vertical, 1);
        v.set_valign(gtk::Align::Center);
        v.set_hexpand(true);
        let t = label(title, &["chg-title"]);
        t.set_wrap(false);
        t.set_ellipsize(gtk::pango::EllipsizeMode::End);
        t.set_max_width_chars(18);
        t.set_width_chars(8);
        t.set_tooltip_text(Some(title));
        v.append(&t);
        let c = label(caption, &["chg-caption"]);
        // a small natural width: the grid sizes its columns from it, the cards then share the line
        c.set_max_width_chars(22);
        c.set_width_chars(10);
        c.set_lines(1);
        c.set_ellipsize(gtk::pango::EllipsizeMode::End);
        c.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        c.set_visible(!caption.is_empty());
        if !caption.is_empty() {
            c.set_tooltip_text(Some(caption));
        }
        v.append(&c);
        h.append(&v);
        let card = Card { child: h, mark: m, caption: c };
        card.set_mark(mark);
        card
    }

    /// A small cross at the end that leaves this out of the review.
    pub fn leave_out(&self, name: &str, f: impl Fn() + 'static) {
        let b = gtk::Button::builder().child(&crate::glyph::Glyph::new("win-close", 16)).valign(gtk::Align::Center).tooltip_text(crate::i18n::trf("rev.out", &[&name])).build();
        b.add_css_class("flat");
        b.add_css_class("chg-out");
        b.connect_clicked(move |_| f());
        self.child.append(&b);
    }

    pub fn set_mark(&self, mark: Mark) {
        self.mark.set_visible_child_name(mark.name());
        self.mark.set_visible(!matches!(mark, Mark::None | Mark::Waiting));
        for m in [Mark::Waiting, Mark::Working, Mark::Done, Mark::Same, Mark::Failed, Mark::Remove, Mark::Lock] {
            self.child.remove_css_class(&format!("chg-{}", m.name()));
            self.mark.remove_css_class(&format!("chg-{}", m.name()));
        }
        if mark != Mark::None {
            self.child.add_css_class(&format!("chg-{}", mark.name()));
            self.mark.add_css_class(&format!("chg-{}", mark.name()));
        }
    }

    pub fn set_caption(&self, s: &str) {
        self.caption.set_label(s);
        self.caption.set_tooltip_text(Some(s));
        self.caption.set_visible(!s.is_empty());
    }
}

/// A summary tile: a large icon with its state mark and the name under it (Done's installed
/// apps: a grid to scan in two seconds, not a wall of descriptions).
pub fn icon_tile(icon: gtk::Widget, name: &str, mark: Mark, tooltip: Option<&str>) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    v.add_css_class("chg-icon-tile");
    let ov = gtk::Overlay::new();
    ov.set_halign(gtk::Align::Center);
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.set_size_request(48, 48);
    icon.set_halign(gtk::Align::Center);
    icon.set_valign(gtk::Align::Center);
    icon.set_vexpand(true);
    holder.append(&icon);
    ov.set_child(Some(&holder));
    if matches!(mark, Mark::Done | Mark::Same | Mark::Failed | Mark::Remove) {
        let m = gtk::Stack::new();
        m.add_css_class("chg-mark");
        m.add_css_class(&format!("chg-{}", mark.name()));
        m.set_halign(gtk::Align::End);
        m.set_valign(gtk::Align::End);
        let w: gtk::Widget = if mark == Mark::Failed {
            let bang = gtk::Label::new(Some("!"));
            bang.add_css_class("chg-bang");
            bang.upcast()
        } else {
            let i = gtk::Image::from_icon_name(if mark == Mark::Remove { "studio-list-remove-symbolic" } else { "studio-object-select-symbolic" });
            i.set_pixel_size(10);
            i.upcast()
        };
        m.add_child(&w);
        ov.add_overlay(&m);
    }
    v.append(&ov);
    let t = label(name, &["chg-icon-name"]);
    t.set_xalign(0.5);
    t.set_justify(gtk::Justification::Center);
    t.set_lines(2);
    t.set_wrap(true);
    t.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    t.set_ellipsize(gtk::pango::EllipsizeMode::End);
    t.set_max_width_chars(12);
    t.set_width_chars(8);
    t.set_tooltip_text(Some(tooltip.unwrap_or(name)));
    v.append(&t);
    v.set_tooltip_text(Some(tooltip.unwrap_or(name)));
    v
}

/// Icon tiles side by side.
pub fn icon_grid() -> Shelf {
    let f = Shelf::new(8.5, 6.6);
    f.set_gaps(0.4, 0.4);
    f
}

/// Changes side by side, as many a line as there is room for.
pub fn grid() -> Shelf {
    let f = Shelf::new(20.0, 14.5);
    f.set_gaps(1.4, 0.0);
    f
}

/// Changes with their pictures side by side.
pub fn picture_grid(few: bool) -> Shelf {
    let f = if few { Shelf::new(27.0, 20.0) } else { Shelf::new(23.0, 17.0) };
    f.set_gaps(1.4, 0.0);
    f
}

/// The picture of a setting: what it gives, or the app it sets up.
pub fn tweak_picture(ctx: &Ctx, id: &str) -> Pic {
    if let Some(app) = id.strip_prefix("app:").and_then(|a| ctx.cat.app(a)) {
        let i = widgets::app_icon(app, 56);
        i.set_halign(gtk::Align::Center);
        i.set_valign(gtk::Align::Center);
        i.set_hexpand(true);
        i.set_vexpand(true);
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.append(&i);
        return Pic::around(&b, 160.0, 100.0);
    }
    ctx.tweak(id).map_or_else(|| Pic::tweak("", None, "studio-preferences-system-symbolic"), crate::visual::pic)
}

/// A section: its title with a count, an optional line under it, then `child`.
pub fn section(title: &str, count: usize, hint: &str, child: &impl IsA<gtk::Widget>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.add_css_class("chg-section");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let t = label(title, &["chg-head"]);
    t.set_wrap(false);
    t.set_accessible_role(gtk::AccessibleRole::Heading);
    head.append(&t);
    if count > 0 {
        let n = gtk::Label::new(Some(&count.to_string()));
        n.add_css_class("chg-count");
        n.add_css_class("numeric");
        n.set_valign(gtk::Align::Center);
        head.append(&n);
    }
    b.append(&head);
    if !hint.is_empty() {
        b.append(&label(hint, &["chg-hint"]));
    }
    b.append(child);
    b
}

/// A removed app (one entry per app, its packages together).
#[derive(Debug, Clone)]
pub struct Removed {
    pub name: String,
    pub app: Option<String>,
    pub why: String,
    pub packages: Vec<String>,
}

/// The plan's removals by app: the catalog app or the distribution's own app a package belongs
/// to, else the package itself; in plan order.
pub fn removed(ctx: &Ctx, plan: &Plan) -> Vec<Removed> {
    let lang = crate::i18n::lang();
    let mut v: Vec<Removed> = vec![];
    for r in &plan.remove {
        let app = ctx.cat.apps.iter().find(|a| a.packages.pacman.iter().chain(&a.packages.aur).any(|p| p == &r.package));
        let name = if let Some(a) = app {
            crate::i18n::app_name(a)
        } else if let Some(p) = ctx.cat.preinstalled.iter().find(|p| p.packages.iter().any(|x| x == &r.package)) {
            let n = p.name_in(lang);
            if n.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)) { n.to_string() } else { widgets::ltr(n) }
        } else {
            widgets::ltr(&r.package)
        };
        let why = match r.reason.key {
            "replaced_by" => crate::i18n::trf("apps.replaced_by", &[&r.reason.arg_in(0, lang).unwrap_or_default()]),
            "in_profile" => tr("rev.why_profile").into(),
            "orphan" => tr("rev.why_orphan").into(),
            _ => crate::i18n::tx(&r.reason),
        };
        match v.iter_mut().find(|x| x.name == name) {
            Some(x) => x.packages.push(r.package.clone()),
            None => v.push(Removed { name, app: app.map(|a| a.id.clone()), why, packages: vec![r.package.clone()] }),
        }
    }
    v
}

/// An app's card caption, one short line: where it comes from (when not the repositories) and
/// its category. What it does is the card's tooltip ([`app_tooltip`]).
pub fn app_caption(ctx: &Ctx, id: &str, via: &str) -> String {
    let what = ctx.cat.app(id).map(|a| {
        let c = ctx.cat.categories.iter().find(|c| c.id == a.category);
        widgets::cat_name(&a.category, c.map_or("", |c| c.name_in(crate::i18n::lang())))
    }).unwrap_or_default();
    let from = match via {
        "aur" => tr("a6.via_aur"),
        "flatpak" => tr("a6.via_flatpak"),
        "webapp" => tr("apps.webapp"),
        _ => "",
    };
    match (from.is_empty(), what.is_empty()) {
        (true, _) => what,
        (false, true) => from.to_string(),
        (false, false) => format!("{from} · {what}"),
    }
}

/// An app's card tooltip: the first sentence of its description.
pub fn app_tooltip(ctx: &Ctx, id: &str) -> Option<String> {
    ctx.cat.app(id).map(|a| one_line(a.description_in(crate::i18n::lang()))).filter(|s| !s.is_empty())
}

/// A setting's one line: what it does, from its description.
pub fn tweak_caption(ctx: &Ctx, id: &str) -> String {
    if let Some(app) = id.strip_prefix("app:") {
        return ctx.cat.app(app).map(|_| tr("a6.app_setup").to_string()).unwrap_or_default();
    }
    if id == "defaults" {
        return tr("a6.defaults_cap").to_string();
    }
    ctx.tweak(id).map(|t| one_line(t.description_in(crate::i18n::lang()))).unwrap_or_default()
}

/// What a finished run did, for the Done page.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// (catalog app id, name, how it ended)
    pub apps: Vec<(String, String, Mark)>,
    /// apps that were not tried (the AUR builds when turned off, or a stopped run)
    pub apps_not_run: Vec<(String, String)>,
    pub removed: Vec<(Option<String>, String, Mark)>,
    /// (tweak id, name, how it ended, why it failed)
    pub settings: Vec<(Option<String>, String, Mark, String)>,
    /// (what, why, the icon: an app id or a tweak id)
    pub failed: Vec<(String, String, Option<String>)>,
    pub log: String,
}

/// The first line of an error, short enough to read in a row; the whole text is in the log.
pub fn short_reason(s: &str) -> String {
    if let Some(k) = reason_key(s) {
        return crate::i18n::tr(k).to_string();
    }
    let l = raw_reason(s);
    // Arabic never shows a tool's English line as the reason: the line is in Details
    if crate::i18n::is_arabic() && !l.is_empty() {
        return crate::i18n::tr("p6.r_other").to_string();
    }
    l
}

/// The first line of a failure, as the tool wrote it (for tooltips and the log).
pub fn raw_reason(s: &str) -> String {
    let l = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let l = l.trim_start_matches("error: ").trim_start_matches("Error: ");
    if l.chars().count() > 140 { l.chars().take(138).collect::<String>() + "…" } else { l.to_string() }
}

/// A known failure, in words (string key); None for one we do not recognise.
pub fn reason_key(s: &str) -> Option<&'static str> {
    let l = s.to_lowercase();
    let has = |k: &[&str]| k.iter().any(|k| l.contains(k));
    Some(if has(&["simulated failure"]) {
        "p6.r_simulated"
    } else if has(&["target not found", "could not find", "no such package"]) {
        "p6.r_not_found"
    } else if has(&["could not resolve host", "failed to retrieve", "failed to connect", "timed out", "network is unreachable", "download failed"]) {
        "p6.r_network"
    } else if has(&["unable to lock database", "db.lck"]) {
        "p6.r_locked"
    } else if has(&["not enough free disk space", "no space left"]) {
        "p6.r_disk"
    } else if has(&["exists in filesystem", "conflicting files"]) {
        "p6.r_conflict"
    } else if has(&["signature", "invalid or corrupted package", "unknown trust"]) {
        "p6.r_signature"
    } else if has(&["not authorized", "authentication", "dismissed", "request dismissed", "password"]) {
        "p6.r_password"
    } else if has(&["unresolvable", "breaks dependency", "could not satisfy dependencies"]) {
        "p6.r_deps"
    } else {
        return None;
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_keeps_the_first_sentence() {
        assert_eq!(one_line("Plays everything. Also DVDs."), "Plays everything");
        // an abbreviation or a lower-case word after the dot is not a sentence end
        assert_eq!(one_line("Noto fonts incl. CJK and emoji"), "Noto fonts incl. CJK and emoji");
        assert_eq!(one_line("Version 2.0. Fast"), "Version 2.0");
        assert_eq!(one_line("Short — and the rest"), "Short");
        assert!(one_line(&"x".repeat(200)).chars().count() <= 90);
    }

    #[test]
    fn short_reason_is_the_first_line() {
        assert_eq!(raw_reason("\nerror: target not found: foo\nmore"), "target not found: foo");
        assert!(raw_reason(&"y".repeat(300)).ends_with('…'));
        assert_eq!(reason_key("error: target not found: foo"), Some("p6.r_not_found"));
        assert_eq!(reason_key("error: failed to retrieve some files"), Some("p6.r_network"));
        assert_eq!(reason_key("error: failed to commit transaction (conflicting files)\nfoo: /usr/bin/x exists in filesystem"), Some("p6.r_conflict"));
        assert_eq!(reason_key("something new"), None);
    }
}
