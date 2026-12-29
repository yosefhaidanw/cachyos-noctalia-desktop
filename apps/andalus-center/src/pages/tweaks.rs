//! Tweaks: every system and desktop setting Andalus knows (the look options have their own page).
//! The heading says how many of the open group are on; under it the groups as tabs, and a card for
//! every setting: a picture of what it gives, its name, whether it is on, and a switch. A switch
//! only chooses: the raised bar then says how many changes wait, and nothing happens before the
//! review. A card opens what there is to know. A small group has room to say it on the card.
use super::home::{heading, room, short};
use super::tweakrow;
use crate::choices;
use crate::engine::{Ctx, TState};
use crate::glyph::Glyph;
use crate::kit::{self, TickFoot};
use crate::i18n::{tr, trf, trn};
use crate::shelf::{self, Card, Head, Shelf};
use crate::studio::{Mode, Studio};
use crate::theme::{self, Width};
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::profile::Profile;
use andalus_core::system::have;
use andalus_core::tweaks::Tweak;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The groups, the ones that matter most first (the home page recommends in this order).
const GROUPS: [&str; 9] = ["performance", "gaming", "security", "hardware", "desktop", "input", "access", "browser", "maintenance"];
/// The same groups as tabs: what one looks for most, first.
const TABS: [&str; 9] = ["input", "desktop", "access", "performance", "gaming", "security", "hardware", "browser", "maintenance"];

/// The keyboard's settings. In the control center they are on the Keyboard page, in the setup they
/// are a tab here.
const INPUT: [&str; 5] = ["windows-shortcuts", "keyd-win-search", "shortcut-guard", "alt-f4-power", "numlock-on"];

/// Up to so many cards say what they do, instead of leaving the page empty.
const FEW: usize = 4;

/// The tab a tweak belongs to: its data category, except that drivers and devices share
/// "Hardware & drivers" and the keyboard settings leave the long desktop list.
pub fn group_of(t: &Tweak) -> &str {
    match (t.id.as_str(), t.category.as_str()) {
        (id, _) if INPUT.contains(&id) => "input",
        (_, "devices" | "drivers") => "hardware",
        (_, c) => c,
    }
}

/// A place of the Keyboard page: its group, or one of its settings.
pub fn is_input(at: &str) -> bool {
    at == "input" || INPUT.contains(&at)
}

pub fn group_name(g: &str) -> String {
    if let Some((_, p)) = crate::order::all().find(|(_, p)| p.page == "tweaks" && p.at == g) {
        return tr(p.name).into();
    }
    crate::i18n::try_tr(&format!("tgrp.{g}")).map(str::to_string).unwrap_or_else(|| tweakrow::section_text(g).0)
}

/// The recommended settings the plan would really change here, in the candidates' order. Already in
/// place, covered by another setting, or not possible on this PC: not among them.
fn left_of(plan: &andalus_core::plan::Plan, candidates: &[String]) -> Vec<String> {
    candidates.iter().filter(|id| plan.tweaks.iter().any(|tc| &tc.id == *id)).cloned().collect()
}

/// Settings the page Speed keeps folded away (how programs share the processor), or that another thing
/// stands for (the power mode): true to say of them that they are there, not to offer them.
pub(crate) const FOLDED: [&str; 2] = ["scx-loader", "performance-power"];

/// The recommended settings that are not on yet and could be, the groups in the tiles' order.
fn candidates(ctx: &Ctx) -> Vec<String> {
    let at = |t: &Tweak| GROUPS.iter().position(|g| *g == group_of(t)).unwrap_or(GROUPS.len());
    let mut v: Vec<&Tweak> = ctx.tweaks.iter().filter(|t| !Ctx::is_look(t) && !FOLDED.contains(&t.id.as_str()) && ctx.andalus_tweaks.contains(&t.id) && !matches!(ctx.state(&t.id), TState::Applied | TState::NotApplicable(_))).collect();
    v.sort_by_key(|t| at(t));
    v.into_iter().map(|t| t.id.clone()).collect()
}

/// Those of them that applying would really change here (the plan's word), for the home page.
pub(crate) async fn recommended_left(ctx: &Rc<Ctx>) -> Vec<String> {
    let c = candidates(ctx);
    if c.is_empty() {
        return c;
    }
    let p = Profile { name: "Tweaks".into(), tweaks: with_looks(ctx, c.clone()), ..Default::default() };
    match crate::engine::plan(ctx, p).await {
        Ok(plan) => left_of(&plan, &c),
        Err(_) => vec![],
    }
}

/// These settings, and where one of them brings a whole look along (the Andalus desktop), the
/// parts of the look the person chose since: applying it again must not put another font back.
fn with_looks(ctx: &Ctx, ids: Vec<String>) -> Vec<String> {
    let had = crate::config::last_profile().map(|p| p.tweaks).unwrap_or_default();
    keep_looks(&ctx.tweaks, ids, &had)
}

fn keep_looks(all: &[Tweak], mut ids: Vec<String>, had: &[String]) -> Vec<String> {
    let find = |id: &String| all.iter().find(|t| &t.id == id);
    let group = |id: &String| find(id).and_then(|t| t.choice.clone());
    let brought: Vec<String> = ids.iter().filter_map(find).flat_map(|t| t.included.iter().filter_map(group)).collect();
    let named: Vec<String> = ids.iter().filter_map(group).collect();
    let keep: Vec<String> = had.iter().filter(|id| group(id).is_some_and(|g| brought.contains(&g) && !named.contains(&g))).cloned().collect();
    ids.extend(keep);
    ids
}

/// Settings that are done once and then are not "running".
fn once(t: &Tweak) -> bool {
    is_once(&t.id)
}

pub(crate) fn is_once(id: &str) -> bool {
    matches!(id, "remove-orphans" | "launcher-cleanup" | "default-apps" | "drivers" | "hello-autostart-off")
}

/// How a setting stands here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stand {
    On,
    Off,
    /// chosen, not reviewed yet
    Waits,
    /// only the review can tell
    Unsure,
    /// this PC cannot have it (now)
    Never,
}

fn stand(st: &Studio, ctx: &Ctx, id: &str) -> Stand {
    match ctx.state(id) {
        TState::Applied => Stand::On,
        TState::Unavailable(_) => Stand::Never,
        // (what it needs may come with an app that is chosen)
        TState::NotApplicable(_) if !choices::possible(&st.waiting.borrow(), ctx, id) => Stand::Never,
        _ if st.waiting.borrow().tweaks.contains(id) => Stand::Waits,
        TState::Unknown(_) => Stand::Unsure,
        TState::Needed(_) | TState::NotApplicable(_) => Stand::Off,
    }
}

/// "14 of 22 are on, one waits for your review."
fn sentence(on: usize, of: usize, waits: usize) -> String {
    let first = match on {
        0 => tr("tk.none_on").to_string(),
        n if n == of => tr("tk.all_on").to_string(),
        _ => trf("tk.n_on", &[&on, &of]),
    };
    if waits == 0 { trf("tk.sentence", &[&first]) } else { trf("tk.sentence_w", &[&first, &trn("tk.wait", waits, &[])]) }
}

/// A card's foot: the state in a word, and a switch where it works at once, a tick box where it waits
/// for the review (crate::now says which).
struct Foot {
    id: String,
    card: Card,
    end: End,
}

enum End {
    Now {
        word: gtk::Label,
        switch: gtk::Switch,
        /// the page moves the switch, not the user
        quiet: Rc<Cell<bool>>,
    },
    Later(TickFoot),
}

impl Foot {
    fn show(&self, st: &Studio, ctx: &Ctx) {
        let s = stand(st, ctx, &self.id);
        self.card.waits(s == Stand::Waits);
        self.card.mark("waits", s == Stand::Waits);
        let why = |s: &TState| match s {
            TState::NotApplicable(p) => trf("tw.needs", &[&widgets::ltr(&p.join(", "))]),
            _ => tr("tk.not_here").into(),
        };
        match &self.end {
            End::Now { word, switch, quiet } => {
                let on = crate::now::shown(st, &self.id);
                word.set_label(&match s {
                    Stand::Waits if !on => tr("wait.word").to_string(),
                    Stand::Never => why(&ctx.state(&self.id)),
                    _ => tr(if on { "kit.on" } else { "kit.off" }).to_string(),
                });
                word.set_tooltip_text(Some(&word.text()));
                quiet.set(true);
                switch.set_active(on);
                quiet.set(false);
                switch.set_visible(s != Stand::Never);
                for (c, on) in [("quiet", !on && s != Stand::Waits), ("waits", !on && s == Stand::Waits)] {
                    if on { word.add_css_class(c) } else { word.remove_css_class(c) }
                }
            }
            End::Later(t) => t.set(match s {
                Stand::On => kit::Stand::On,
                Stand::Off => kit::Stand::Off,
                Stand::Waits => kit::Stand::Chosen,
                Stand::Unsure => kit::Stand::Unsure,
                Stand::Never => kit::Stand::Never(why(&ctx.state(&self.id))),
            }),
        }
    }
}

struct Ui {
    st: std::rc::Weak<Studio>,
    ctx: Rc<Ctx>,
    /// the tabs with their tweaks
    groups: Vec<(String, Vec<String>)>,
    head: Rc<Head>,
    shelf: Shelf,
    open: Cell<usize>,
    feet: RefCell<Vec<Rc<Foot>>>,
    /// the recommended settings the plan would really change here (none: still being checked)
    todo: RefCell<Option<Vec<String>>>,
    guest: bool,
}

impl Ui {
    /// Choose a setting or take it back; it is only carried out by the review.
    fn wait(&self, id: &str, on: bool) {
        let Some(st) = self.st.upgrade() else { return };
        if on {
            st.waiting.borrow_mut().tweaks.insert(id.to_string());
        } else {
            st.waiting.borrow_mut().tweaks.remove(id);
        }
        self.sync();
    }

    /// The recommended ones of the open tab that could be chosen now.
    fn recommended(&self, st: &Studio) -> Vec<String> {
        let todo = self.todo.borrow();
        let Some(todo) = todo.as_ref() else { return vec![] };
        let ids = &self.groups[self.open.get()].1;
        ids.iter().filter(|id| todo.contains(id) && matches!(stand(st, &self.ctx, id), Stand::Off | Stand::Unsure)).cloned().collect()
    }

    /// Say again what is on and what waits.
    fn sync(&self) {
        let Some(st) = self.st.upgrade() else { return };
        for f in self.feet.borrow().iter() {
            f.show(&st, &self.ctx);
        }
        // (cards on a page of something else: its heading is not about them)
        if self.guest {
            st.show_waiting();
            return;
        }
        let (g, ids) = &self.groups[self.open.get()];
        let count = |s: Stand| ids.iter().filter(|id| stand(&st, &self.ctx, id) == s).count();
        self.head.say(&group_name(g), &sentence(count(Stand::On), ids.len() - count(Stand::Never), count(Stand::Waits)));
        if self.todo.borrow().is_none() {
            // (it is still being found out how many there are: the room for the link is kept)
            self.head.link_room(&trf("tk.pick_rec", &[&ids.len()]));
        }
        let rec = self.recommended(&st).len();
        self.head.set_link((rec > 0).then(|| trf("tk.pick_rec", &[&rec])).as_deref());
        st.show_waiting();
    }
}

/// The switch of a setting that is on: back to how it was, as far as that is known.
pub(crate) fn turn_off(st: &Rc<Studio>, id: &str) {
    let (w, id) = (Rc::downgrade(st), id.to_string());
    st.spawn(async move {
        let (run, alone) = crate::engine::bg(move || {
            let run = crate::lookdata::tweak_run(&id);
            // turned on with others: alone, where that is certain
            let alone = run.as_ref().filter(|r| !r.alone).map(|r| super::center::one_undo(&r.run, &id));
            (run, alone)
        })
        .await;
        let Some(st) = w.upgrade() else { return };
        match (run, alone) {
            (Some(r), _) if r.alone => super::center::confirm_undo(&st, r.run),
            (_, Some(Ok(asked))) => super::center::ask_undo(&st, asked),
            (r, alone) => {
                let mixed = r.is_some();
                let why = format!("{}\n\n{}", alone.and_then(Result::err).unwrap_or_default(), tr("fx.off_mixed_d"));
                let d = adw::AlertDialog::new(Some(tr(if mixed { "tk.off_mixed" } else { "tk.off_foreign" })), Some(if mixed { &why } else { tr("tk.off_foreign_d") }));
                d.add_response("close", tr("common.close"));
                if mixed {
                    d.add_response("history", tr("tk.history"));
                    d.set_response_appearance("history", adw::ResponseAppearance::Suggested);
                }
                d.set_close_response("close");
                let w = Rc::downgrade(&st);
                d.connect_response(Some("history"), move |_, _| {
                    if let Some(st) = w.upgrade() {
                        st.go("history");
                    }
                });
                d.present(Some(&st.host));
            }
        }
    });
}

/// Everything there is to know about a setting, and its switch in words.
fn details(ui: &Rc<Ui>, st: &Rc<Studio>, t: &Tweak) {
    let d = adw::Dialog::new();
    d.set_content_width(theme::rem(34.0));
    d.set_title(&t.name_in(crate::i18n::lang()));
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("about-it");
    let pic = crate::visual::pic(t).sized(30.0, 13.5);
    pic.add_css_class("about-pic");
    b.append(&pic);
    let title = label(&t.name_in(crate::i18n::lang()), &["about-title"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    b.append(&title);
    let s = stand(st, &ui.ctx, &t.id);
    if ui.ctx.andalus_tweaks.contains(&t.id) && s != Stand::On {
        b.append(&label(tr("tiles.recommended"), &["about-rec"]));
    }
    b.append(&tweakrow::about(&ui.ctx, t));
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.add_css_class("about-end");
    line.set_halign(gtk::Align::End);
    let close = gtk::Button::with_label(tr("common.close"));
    close.add_css_class("flat");
    close.add_css_class("more-link");
    let d2 = d.downgrade();
    close.connect_clicked(move |_| {
        if let Some(d) = d2.upgrade() {
            d.close();
        }
    });
    line.append(&close);
    if s != Stand::Never && (s != Stand::On || st.mode.get() == Mode::Center) {
        let now = crate::now::can_be_now(st, &t.id);
        let go = gtk::Button::with_label(tr(match s {
            Stand::On if now => "fr.turn_off",
            Stand::On => "tk.undo",
            _ if now => "fr.turn_on",
            Stand::Waits => "tk.unchoose",
            _ => "tk.choose",
        }));
        go.add_css_class("ledge");
        let (u, w, d2, id) = (Rc::downgrade(ui), Rc::downgrade(st), d.downgrade(), t.id.clone());
        go.connect_clicked(move |_| {
            if let Some(d) = d2.upgrade() {
                d.close();
            }
            let (Some(u), Some(st)) = (u.upgrade(), w.upgrade()) else { return };
            if now { at_once(&st, &id, s != Stand::On) } else if s == Stand::On { turn_off(&st, &id) } else { u.wait(&id, s != Stand::Waits) }
        });
        line.append(&go);
        d.set_default_widget(Some(&go));
        d.set_focus(Some(&go));
    }
    b.append(&line);
    let sc = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&b).build();
    d.set_child(Some(&sc));
    d.present(Some(&st.host));
}

fn foot(ui: &Rc<Ui>, st: &Rc<Studio>, t: &Tweak) -> (gtk::Widget, impl FnOnce(&Card) -> Rc<Foot>) {
    let (id, once, name) = (t.id.clone(), once(t), t.name_in(crate::i18n::lang()).to_string());
    let (u, w) = (Rc::downgrade(ui), Rc::downgrade(st));
    let (root, end) = if crate::now::can_be_now(st, &id) {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        b.add_css_class("card-foot");
        let word = short("", "card-word");
        word.set_hexpand(true);
        let switch = gtk::Switch::builder().valign(gtk::Align::Center).css_classes(["sw"]).build();
        switch.update_property(&[gtk::accessible::Property::Label(&name)]);
        b.append(&word);
        b.append(&switch);
        let quiet = Rc::new(Cell::new(false));
        let (q, id) = (quiet.clone(), id.clone());
        switch.connect_active_notify(move |s| {
            if let (false, Some(st)) = (q.get(), w.upgrade()) {
                at_once(&st, &id, s.is_active());
            }
        });
        (b.upcast(), End::Now { word, switch, quiet })
    } else {
        let f = kit::tick_foot(&name, kit::Stand::Off);
        if once {
            f.words(tr("kit.not_done"), tr("kit.will_do"), tr("kit.done"));
            f.off_word(tr("kit.undo"), &name);
        }
        // (the setup only adds: what is on is taken back in the control center)
        f.can_turn_off(st.mode.get() == Mode::Center);
        let id2 = id.clone();
        f.on_choose(move |on| {
            // (not from inside the box's own signal)
            let (u, id) = (u.clone(), id2.clone());
            glib::idle_add_local_once(move || {
                if let Some(u) = u.upgrade() {
                    u.wait(&id, on);
                }
            });
        });
        let id2 = id.clone();
        f.on_off(move || {
            if let Some(st) = w.upgrade() {
                turn_off(&st, &id2);
            }
        });
        (f.root.clone().upcast(), End::Later(f))
    };
    (root, move |card: &Card| Rc::new(Foot { id, card: card.clone(), end }))
}

/// It works at once; what was chosen of it before waits no longer.
pub(crate) fn at_once(st: &Rc<Studio>, id: &str, on: bool) {
    if st.waiting.borrow_mut().tweaks.remove(id) {
        st.show_waiting();
    }
    crate::now::do_now(st, &[id.to_string()], on);
}

/// The running sched-ext scheduler, read from sysfs (nothing is started or asked over D-Bus):
/// None = the kernel's own scheduler; Some("") = sched-ext is on but its name is unknown.
fn sched_ext() -> Option<String> {
    let state = std::fs::read_to_string("/sys/kernel/sched_ext/state").ok()?;
    if state.trim() != "enabled" {
        return None;
    }
    Some(std::fs::read_to_string("/sys/kernel/sched_ext/root/ops").map(|s| s.trim().to_string()).unwrap_or_default())
}

/// What the CPU scheduler is, where the tool that sets it is there to open.
pub(super) fn scheduler_state() -> Option<String> {
    if !std::path::Path::new("/sys/kernel/sched_ext").exists() || !have("cachyos-kernel-manager") {
        return None;
    }
    Some(match sched_ext() {
        Some(n) => trf("sys.sched_on", &[&if n.is_empty() { "sched-ext".to_string() } else { n }]),
        None => tr("sys.sched_off").to_string(),
    })
}

/// The CPU scheduler, which has a tool of its own instead of a switch.
fn scheduler(st: &Rc<Studio>) -> Option<Card> {
    let sub = scheduler_state()?;
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("card-foot");
    let w = short(tr("tk.sched_open"), "card-word");
    w.set_hexpand(true);
    b.append(&w);
    b.append(&Glyph::new("ext", 17));
    let face = gtk::Button::new();
    let c = Card::beside(&face, &crate::visual::scheduler_pic(), tr("sys.sched"), Some(b.upcast_ref()), move |_| sub.clone());
    let w = Rc::downgrade(st);
    face.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            widgets::launch(&st, "cachyos-kernel-manager");
        }
    });
    Some(c)
}

/// What the Look page has already (text size, pointer size), found here too: a card that leads there.
fn in_look(st: &Rc<Studio>, title: &str, pic: &crate::pic::Pic, at: &'static str) -> Card {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("card-foot");
    let w = short(tr("tk.in_look"), "card-word");
    w.set_hexpand(true);
    b.append(&w);
    b.append(&Glyph::new("chev", 17));
    let face = gtk::Button::new();
    let c = Card::new(&face, pic, title, Some(b.upcast_ref()));
    let w = Rc::downgrade(st);
    face.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            // (in the setup the look is a step of its own)
            st.go_at(if st.mode.get() == crate::studio::Mode::Center { "center-look" } else { "look" }, Some(at.into()));
        }
    });
    c
}

/// Every shortcut the setup makes, by what it is for (docs/02-desktop-spec.md, section 8).
const KEYS: [(&str, &[(&str, &str)]); 4] = [
    ("key.g_windows", &[("Alt Tab", "key.switch"), ("Win Tab", "key.overview"), ("Alt F4", "key.close"), ("Win D", "key.desktop"), ("Win ↑ ↓", "key.max"), ("Win ← →", "key.half")]),
    ("key.g_panels", &[("Win S", "key.search"), ("Win A", "key.control"), ("Win N", "key.notes"), ("Win V", "key.clip"), ("Win X", "key.power"), ("Win R", "key.run")]),
    ("key.g_apps", &[("Win E", "key.files"), ("Ctrl Shift Esc", "key.monitor"), ("Print", "key.shot"), ("Win Shift S", "key.part"), ("Win Space", "key.lang"), ("Alt Shift", "key.lang2")]),
    ("key.g_studio", &[("Win Alt W", "key.wall"), ("Win Alt L", "key.layouts"), ("Win Alt B", "key.bars"), ("Win Alt E", "key.widgets")]),
];
/// The rows of the longest column, and how much higher than its least a row would like to be (rem).
const KEY_ROWS: f64 = 6.0;
const KEY_MORE: f64 = 1.05;

/// The room with all of them, a column for each kind.
fn all_keys(ctx: &Ctx) -> gtk::Box {
    let r = room();
    r.add_css_class("keys");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let h = heading(tr("tk.keys"));
    line.append(&h);
    let works = ctx.state("windows-shortcuts") == TState::Applied;
    let name = ctx.tweak("windows-shortcuts").map(|t| t.name_in(crate::i18n::lang()).to_string()).unwrap_or_default();
    let s = short(&if works { tr("tk.keys_on").to_string() } else { trf("tk.keys_off", &[&name]) }, "keys-sub");
    s.set_hexpand(true);
    line.append(&s);
    r.append(&line);
    let cols = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    // (each as wide as its words, what is left shared)
    cols.set_vexpand(true);
    cols.add_css_class("key-cols");
    for (g, keys) in KEYS {
        let c = gtk::Box::new(gtk::Orientation::Vertical, 0);
        c.set_hexpand(true);
        c.append(&short(tr(g), "key-group"));
        // every column has the same rows, so that they lie side by side
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rows.set_homogeneous(true);
        rows.set_vexpand(true);
        for i in 0..KEY_ROWS as usize {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            row.add_css_class("key-row");
            if let Some((caps, what)) = keys.get(i) {
                let w = short(tr(what), "key-what");
                w.set_hexpand(true);
                row.append(&w);
                let k = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                // a shortcut reads left to right in Arabic too
                k.set_direction(gtk::TextDirection::Ltr);
                k.add_css_class("caps");
                k.set_valign(gtk::Align::Center);
                for cap in caps.split(' ') {
                    let l = gtk::Label::new(Some(cap));
                    l.add_css_class("cap");
                    k.append(&l);
                }
                row.append(&k);
            } else {
                row.add_css_class("none");
            }
            rows.append(&row);
        }
        c.append(&rows);
        cols.append(&c);
    }
    r.append(&cols);
    r
}

/// Open a tab. The cards of a small group also say what the setting does.
fn open_card(ui: &Rc<Ui>, st: &Rc<Studio>, i: usize) {
    ui.open.set(i);
    ui.shelf.clear();
    ui.feet.borrow_mut().clear();
    let (g, ids) = &ui.groups[i];
    st.waiting.borrow_mut().tweaks_tab = Some(g.clone());
    let few = ids.len() <= FEW && g != "access";
    put_cards(ui, st, ids, few);
    if g == "performance" {
        if let Some(c) = scheduler(st) {
            ui.shelf.put(&c);
        }
    }
    if g == "access" {
        ui.shelf.put(&in_look(st, tr("tk.text_size"), &crate::visual::text_size_pic(), "ui-font-size"));
        ui.shelf.put(&in_look(st, tr("tk.pointer_size"), &crate::visual::pointer_size_pic(), "cursor-size"));
    }
    if g == "input" {
        ui.shelf.set_columns(17.0, 8.6, Some(ids.len()));
        ui.shelf.put_below(&all_keys(&ui.ctx), KEY_ROWS * KEY_MORE);
    } else if few {
        ui.shelf.set_columns(34.0, 22.0, None);
    } else {
        ui.shelf.set_columns(15.0, 8.6, None);
    }
    ui.sync();
}

/// A card for each of these settings, on the page's shelf.
fn put_cards(ui: &Rc<Ui>, st: &Rc<Studio>, ids: &[String], few: bool) {
    let mut feet = vec![];
    for t in ids.iter().filter_map(|id| ui.ctx.tweak(id)) {
        let (b, done) = foot(ui, st, t);
        let face = gtk::Button::new();
        let pic = crate::visual::pic(t);
        let c = if few {
            // the whole description, in a small window the one line
            let (all, one) = (t.description_in(crate::i18n::lang()).to_string(), crate::visual::short(t));
            Card::beside(&face, &pic, &t.name_in(crate::i18n::lang()), Some(&b), move |w| if w == Width::Small { one.clone() } else { all.clone() })
        } else {
            Card::new(&face, &pic, &t.name_in(crate::i18n::lang()), Some(&b))
        };
        c.set_widget_name(&t.id);
        let (u, w, id) = (Rc::downgrade(ui), Rc::downgrade(st), t.id.clone());
        face.connect_clicked(move |_| {
            let (Some(u), Some(st)) = (u.upgrade(), w.upgrade()) else { return };
            if let Some(t) = u.ctx.tweak(&id) {
                details(&u, &st, t);
            }
        });
        ui.shelf.put(&c);
        feet.push(done(&c));
    }
    ui.feet.replace(feet);
    // (after a change, a failure or an Undo they follow by themselves)
    let u = Rc::downgrade(ui);
    crate::now::listen(st, &ui.shelf, move || {
        if let Some(u) = u.upgrade() {
            u.sync();
        }
    });
}

/// The cards of some settings on the page of what they are about (the taskbar's with the taskbar).
pub(crate) struct Guests(Rc<Ui>);

impl Guests {
    /// Put them on `shelf`; None: this PC has none of them.
    pub fn put(st: &Rc<Studio>, ctx: &Rc<Ctx>, ids: &[&str], shelf: &Shelf, few: bool) -> Option<Guests> {
        let ids: Vec<String> = ids.iter().filter(|id| ctx.tweak(id).is_some()).map(|s| s.to_string()).collect();
        if ids.is_empty() {
            return None;
        }
        let ui = Rc::new(Ui { st: Rc::downgrade(st), ctx: ctx.clone(), groups: vec![(String::new(), ids.clone())], head: Head::new(&[], |_| {}), shelf: shelf.clone(), open: Cell::new(0), feet: RefCell::default(), todo: RefCell::new(None), guest: true });
        put_cards(&ui, st, &ids, few);
        ui.feet.borrow().iter().for_each(|f| f.show(st, ctx));
        Some(Guests(ui))
    }

    /// On a shelf of their own, for a page that has none. The page keeps what comes back.
    pub fn shelf(st: &Rc<Studio>, body: &gtk::Box, ids: &'static [&'static str]) {
        let body = body.clone();
        st.with_ctx(move |st, ctx| {
            let shelf = Shelf::new(34.0, 22.0);
            shelf.set_margin_top(theme::rem(1.2));
            let Some(g) = Guests::put(st, ctx, ids, &shelf, true) else { return };
            body.append(&shelf);
            let u = Rc::downgrade(&g.0);
            st.waits(move || {
                if let Some(u) = u.upgrade() {
                    u.sync();
                }
            });
            st.show_waiting();
            st.keep(g.0);
        });
    }

    pub fn sync(&self) {
        self.0.sync();
    }

    pub fn find(&self, id: &str) -> bool {
        let c = self.0.feet.borrow().iter().find(|f| f.id == id).map(|f| f.card.clone());
        c.map(|c| {
            c.mark("found", true);
            c.grab();
            shelf::show(&c);
        })
        .is_some()
    }
}

/// The cards of the shortcuts with the table of them all, for the Keyboard page.
pub(crate) struct Shortcuts {
    pub shelf: Shelf,
    ui: Rc<Ui>,
}

impl Shortcuts {
    pub fn new(st: &Rc<Studio>, ctx: &Rc<Ctx>) -> Shortcuts {
        let ids: Vec<String> = ctx.tweaks.iter().filter(|t| group_of(t) == "input").map(|t| t.id.clone()).collect();
        let ui = Rc::new(Ui { st: Rc::downgrade(st), ctx: ctx.clone(), groups: vec![("input".into(), ids)], head: Head::new(&[], |_| {}), shelf: Shelf::new(15.0, 8.6), open: Cell::new(0), feet: RefCell::default(), todo: RefCell::new(None), guest: false });
        open_card(&ui, st, 0);
        Shortcuts { shelf: ui.shelf.clone(), ui }
    }

    pub fn sync(&self) {
        self.ui.sync();
    }

    pub fn find(&self, id: &str) {
        if let Some(c) = self.ui.feet.borrow().iter().find(|f| f.id == id).map(|f| f.card.clone()) {
            c.mark("found", true);
            c.grab();
            shelf::show(&c);
        }
    }
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let at = st.take_at();
    st.fill_when_ready(&holder, move |st, ctx, holder| {
        let setup = st.mode.get() == Mode::Wizard;
        let all: Vec<&Tweak> = ctx.tweaks.iter().filter(|t| !Ctx::is_look(t) && (setup || group_of(t) != "input")).collect();
        st.waiting_from_env(ctx);
        // what was carried out meanwhile waits no longer
        let gone: Vec<String> = {
            let w = st.waiting.borrow();
            w.tweaks.iter().filter(|id| !choices::possible(&w, ctx, id)).cloned().collect()
        };
        st.waiting.borrow_mut().tweaks.retain(|id| !gone.contains(id));
        // the tabs that have tweaks (unknown categories at the end)
        let mut names: Vec<String> = TABS.iter().map(|g| g.to_string()).collect();
        for t in &all {
            if !names.iter().any(|g| g == group_of(t)) {
                names.push(group_of(t).to_string());
            }
        }
        let groups: Vec<(String, Vec<String>)> = names
            .into_iter()
            .map(|g| {
                let ids = all.iter().filter(|t| group_of(t) == g).map(|t| t.id.clone()).collect::<Vec<_>>();
                (g, ids)
            })
            .filter(|(_, ids)| !ids.is_empty())
            .collect();
        // (in the control center this page shows one part of a place: order.rs)
        let groups = match crate::order::find("tweaks", at.as_deref(), None).filter(|_| !setup) {
            Some((_, p)) => vec![(p.at.to_string(), p.tweaks.iter().filter(|id| ctx.tweak(id).is_some()).map(|s| s.to_string()).collect::<Vec<_>>())],
            None => groups,
        };
        if groups.iter().all(|(_, ids)| ids.is_empty()) {
            return;
        }
        let tabs: Vec<(String, Option<usize>)> = if setup { groups.iter().map(|(g, ids)| (group_name(g), Some(ids.len()))).collect() } else { vec![] };
        // opened at a tab, or at a tweak; else where one was
        let last = st.waiting.borrow().tweaks_tab.clone();
        let first = at.as_ref().or(last.as_ref()).and_then(|w| groups.iter().position(|(g, ids)| g == w || ids.contains(w))).unwrap_or(0);
        let shelf = Shelf::new(15.0, 8.6);
        let slot: Rc<RefCell<std::rc::Weak<Ui>>> = Rc::default();
        let s2 = slot.clone();
        let head = Head::new(&tabs, move |i| {
            let u = s2.borrow().upgrade();
            if let Some((u, st)) = u.and_then(|u| u.st.upgrade().map(|st| (u, st))) {
                open_card(&u, &st, i);
            }
        });
        let ui = Rc::new(Ui { st: Rc::downgrade(st), ctx: ctx.clone(), groups, head, shelf, open: Cell::new(first), feet: RefCell::default(), todo: RefCell::new(None), guest: false });
        slot.replace(Rc::downgrade(&ui));
        let page = shelf::page(&ui.head.root, &ui.shelf);
        page.set_vexpand(true);
        holder.append(&page);
        let u = Rc::downgrade(&ui);
        ui.head.link.connect_clicked(move |_| {
            let Some((u, st)) = u.upgrade().and_then(|u| u.st.upgrade().map(|st| (u, st))) else { return };
            let ids = u.recommended(&st);
            st.waiting.borrow_mut().tweaks.extend(ids);
            u.sync();
        });
        let u = Rc::downgrade(&ui);
        st.waits(move || {
            if let Some(u) = u.upgrade() {
                u.sync();
            }
        });
        ui.head.light(first);
        open_card(&ui, st, first);
        // the one that was looked for
        if let Some(c) = at.and_then(|id| ui.feet.borrow().iter().find(|f| f.id == id).map(|f| f.card.clone())) {
            c.mark("found", true);
            c.grab();
            shelf::show(&c);
        }
        if let Some(t) = std::env::var("ANDALUS_CENTER_DETAILS").ok().and_then(|id| ctx.tweak(&id).cloned()) {
            details(&ui, st, &t);
        }
        // which recommended ones are left is the plan's word (on a worker thread)
        let (c, u) = (ctx.clone(), Rc::downgrade(&ui));
        st.spawn(async move {
            let left = recommended_left(&c).await;
            if let Some(u) = u.upgrade() {
                u.todo.replace(Some(left));
                u.sync();
            }
        });
        st.keep(ui);
    });
    holder.upcast()
}

/// The Review page for these tweaks (the profile keeps the English name: it names the snapshot).
pub(crate) fn review(st: &Rc<Studio>, ids: Vec<String>, title: &str) {
    let ctx = st.ctx.borrow().clone();
    let ids = match ctx {
        Some(ctx) => with_looks(&ctx, ids),
        None => ids,
    };
    let p = Profile { name: "Tweaks".into(), tweaks: ids, ..Default::default() };
    st.review(p, title.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use andalus_core::l10n::Text;
    use andalus_core::plan::{Plan, TweakChange};

    #[test]
    fn the_sentence_says_what_is_on_and_what_waits() {
        assert_eq!(sentence(14, 22, 1), "14 of 22 are on, one waits for your review.");
        assert_eq!(sentence(5, 5, 0), "Everything here is on.");
        assert_eq!(sentence(0, 4, 2), "None of these is on yet, 2 wait for your review.");
    }

    #[test]
    fn every_group_has_a_tab() {
        let sort = |l: [&'static str; 9]| std::collections::BTreeSet::from(l);
        assert_eq!(sort(TABS), sort(GROUPS));
    }

    /// The owner chose Fira Sans; "Andalus desktop" put Inter back, the saved setup Fira, for ever.
    #[test]
    fn a_bundle_keeps_the_look_that_was_chosen() {
        let t = |id: &str, choice: Option<&str>, included: &[&str]| Tweak { id: id.into(), choice: choice.map(Into::into), included: included.iter().map(|s| s.to_string()).collect(), ..Default::default() };
        let all = [t("inter", Some("font"), &[]), t("fira", Some("font"), &[]), t("grid", Some("switcher"), &[]), t("desk", None, &["inter"]), t("numlock", None, &[])];
        let v = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(keep_looks(&all, v("desk"), &v("desk fira grid")), v("desk fira"));
        assert_eq!(keep_looks(&all, v("numlock"), &v("fira")), v("numlock"), "nothing brings a look");
        assert_eq!(keep_looks(&all, v("desk inter"), &v("fira")), v("desk inter"), "chosen just now");
    }

    fn change(id: &str) -> TweakChange {
        TweakChange { id: id.into(), name: id.into(), root: false, risk: vec![], steps: vec![], actions: vec![0] }
    }

    /// The owner kept pressing "Apply recommended" because the count never reached 0: the count
    /// now comes from the very plan the button applies.
    #[test]
    fn recommended_count_is_what_the_button_plans() {
        let candidates: Vec<String> = ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect();
        let plan = Plan {
            tweaks: vec![change("b"), change("e")],
            // fine already (its checks could not say "applied", the plan finds nothing to do)
            tweaks_ok: vec!["a".into()],
            // not possible on this PC: never counted as "not applied"
            tweaks_skipped: vec![("c".into(), Text::plain("needs Brave"))],
            // done by another setting of the same run
            tweaks_covered: vec![("d".into(), Text::plain("B"))],
            ..Default::default()
        };
        assert_eq!(left_of(&plan, &candidates), ["b", "e"], "only what the review would change is left");
        // applying it all: the next plan has nothing left, so the count is 0
        let after = Plan { tweaks_ok: candidates.clone(), ..Default::default() };
        assert!(left_of(&after, &candidates).is_empty());
    }
}
