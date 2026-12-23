//! Game launch options: where the line goes in Steam, a builder whose switches compose one line
//! (only the options that work on this PC: the GPU, the installed tools), ready lines for common
//! needs, and MangoHud's keys and a simple settings file.
//!
//! Sources (checked 2026-12): Proton-GE and Proton-CachyOS READMEs (PROTON_ENABLE_WAYLAND,
//! DXVK_HDR, PROTON_FSR4_UPGRADE, PROTON_DLSS_UPGRADE, PROTON_LOCAL_SHADER_CACHE,
//! WINE_FULLSCREEN_FSR), the Valve Proton README (PROTON_LOG, PROTON_USE_WINED3D,
//! PROTON_NO_NTSYNC), the CachyOS wiki gaming page (game-performance, the order of a line),
//! MangoHud's README (keys, MANGOHUD_CONFIG, read_cfg, no_display, fps_limit), gamescope's README.
//! The DLL-override line (WINEDLLOVERRIDES: OnlineFix64, SteamOverlay64, winmm, dnet,
//! steam_api64, winhttp) is offered as a switch and a ready line, off by default: it makes Wine
//! load those DLLs from the game's folder first (mod loaders, Online-Fix, Steam API
//! replacements) and keeps the Steam overlay's DLL out.
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::system::have;
use std::cell::RefCell;
use std::rc::Rc;

/// What this PC has, for the options.
#[derive(Debug, Clone, Default)]
pub struct Here {
    pub amd: bool,
    pub nvidia: bool,
    /// the NVIDIA driver's major version (HDR on Wayland needs 595+ without the Vulkan HDR layer)
    pub nvidia_major: Option<u32>,
    /// the Vulkan HDR layer (VkLayer_hdr_wsi, ENABLE_HDR_WSI=1) is installed
    pub hdr_layer: bool,
    pub hdr_screen: bool,
    pub mangohud: bool,
    pub game_performance: bool,
    pub gamemode: bool,
    pub gamescope: bool,
}

fn read_vendors() -> (bool, bool) {
    let (mut amd, mut nv) = (false, false);
    if let Ok(rd) = std::fs::read_dir("/sys/class/drm") {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !n.starts_with("card") || n.contains('-') {
                continue;
            }
            match std::fs::read_to_string(e.path().join("device/vendor")).unwrap_or_default().trim() {
                "0x1002" => amd = true,
                "0x10de" => nv = true,
                _ => {}
            }
        }
    }
    (amd, nv)
}

pub fn probe() -> Here {
    let (amd, nvidia) = read_vendors();
    let nvidia_major = std::fs::read_to_string("/sys/module/nvidia/version").ok().and_then(|v| v.trim().split('.').next().and_then(|m| m.parse().ok()));
    // kscreen-doctor -o: "HDR: enabled" / "disabled" (capable) or "incapable"
    let hdr_screen = have("kscreen-doctor")
        && andalus_core::system::output("kscreen-doctor", &["-o"], 8).is_some_and(|o| {
            o.lines().map(strip_ansi).any(|l| {
                let l = l.trim();
                l.starts_with("HDR:") && !l.contains("incapable")
            })
        });
    Here {
        amd,
        nvidia,
        nvidia_major,
        hdr_layer: hdr_layer(),
        hdr_screen,
        mangohud: have("mangohud"),
        game_performance: have("game-performance"),
        gamemode: have("gamemoderun"),
        gamescope: have("gamescope"),
    }
}

/// The Vulkan HDR layer's manifest (vk-hdr-layer): without it ENABLE_HDR_WSI does nothing.
fn hdr_layer() -> bool {
    ["/usr/share/vulkan/implicit_layer.d", "/usr/share/vulkan/explicit_layer.d", "/etc/vulkan/implicit_layer.d"].iter().any(|d| {
        std::fs::read_dir(d).is_ok_and(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().to_ascii_lowercase().contains("hdr_wsi")))
    })
}

/// NVIDIA before 595 shows HDR through the Vulkan HDR layer (proton-cachyos README), when it is there.
pub fn wants_hdr_wsi(h: &Here) -> bool {
    h.nvidia && h.hdr_layer && h.nvidia_major.is_some_and(|m| m < 595)
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut esc = false;
    for c in s.chars() {
        if esc {
            if c.is_ascii_alphabetic() {
                esc = false;
            }
        } else if c == '\x1b' {
            esc = true;
        } else {
            out.push(c);
        }
    }
    out
}

/// The builder's switches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Opts {
    pub mangohud: bool,
    pub hidden: bool,
    /// MangoHud's frame limit (0 = off)
    pub limit: u32,
    /// "game-performance", "gamemoderun" or empty
    pub perf: String,
    pub wayland: bool,
    pub hdr: bool,
    /// NVIDIA before 595: the Vulkan HDR layer (ENABLE_HDR_WSI=1)
    pub hdr_wsi: bool,
    pub fsr4: bool,
    pub dlss: bool,
    pub fsr1: bool,
    pub cache: bool,
    /// the DLL-override line (see DLL_OVERRIDES)
    pub dll: bool,
}

/// The DLL overrides: the game's own copies of these DLLs first, the Steam overlay's DLL out.
pub const DLL_OVERRIDES: &str = r#"WINEDLLOVERRIDES="OnlineFix64=n;SteamOverlay64=n;winmm=n,b;dnet=n;steam_api64=n;winhttp=n,b""#;

/// One line: variables, then the wrappers, then %command% (the order the CachyOS wiki gives).
pub fn compose(o: &Opts) -> String {
    let mut v: Vec<String> = vec![];
    if o.dll {
        v.push(DLL_OVERRIDES.into());
    }
    if o.wayland || o.hdr {
        v.push("PROTON_ENABLE_WAYLAND=1".into());
    }
    if o.hdr {
        v.push("DXVK_HDR=1".into());
        if o.hdr_wsi {
            v.push("ENABLE_HDR_WSI=1".into());
        }
    }
    if o.fsr4 {
        v.push("PROTON_FSR4_UPGRADE=1".into());
    }
    if o.dlss {
        v.push("PROTON_DLSS_UPGRADE=1".into());
    }
    if o.fsr1 {
        v.push("WINE_FULLSCREEN_FSR=1".into());
    }
    if o.cache {
        v.push("PROTON_LOCAL_SHADER_CACHE=1".into());
    }
    if o.mangohud && (o.hidden || o.limit > 0) {
        // read_cfg: the settings file still counts (MANGOHUD_CONFIG alone replaces it)
        let mut c = vec!["read_cfg".to_string()];
        if o.hidden {
            c.push("no_display".into());
        }
        if o.limit > 0 {
            c.push(format!("fps_limit={}", o.limit));
        }
        v.push(format!("MANGOHUD_CONFIG={}", c.join(",")));
    }
    if !o.perf.is_empty() {
        v.push(o.perf.clone());
    }
    if o.mangohud {
        v.push("mangohud".into());
    }
    v.push("%command%".into());
    v.join(" ")
}

const LIMITS: &[u32] = &[0, 30, 60, 75, 90, 120, 144, 165, 240];

/// A line in monospace, left to right in Arabic too, selectable, wrapping anywhere.
fn cmd_label(text: &str, small: bool) -> gtk::Label {
    let l = label(text, if small { &["lo-cmd", "small"] } else { &["lo-cmd"] });
    l.set_selectable(true);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::Char);
    l.set_direction(gtk::TextDirection::Ltr);
    // a command reads left to right, but sits on the reading side of the page
    l.set_xalign(if crate::i18n::is_arabic() { 1.0 } else { 0.0 });
    l.set_halign(gtk::Align::Fill);
    l
}

fn copy_button(st: &Rc<Studio>, get: Rc<dyn Fn() -> String>, big: bool) -> gtk::Button {
    let b = if big {
        let b = widgets::pill_button(tr("lo.copy"), true);
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        h.append(&gtk::Image::from_icon_name("studio-edit-copy-symbolic"));
        h.append(&gtk::Label::new(Some(tr("lo.copy"))));
        b.set_child(Some(&h));
        b
    } else {
        let b = gtk::Button::from_icon_name("studio-edit-copy-symbolic");
        b.add_css_class("flat");
        b
    };
    b.set_valign(gtk::Align::Center);
    b.set_tooltip_text(Some(tr("common.copy")));
    b.update_property(&[gtk::accessible::Property::Label(tr("common.copy"))]);
    let w = Rc::downgrade(st);
    b.connect_clicked(move |b| {
        b.clipboard().set_text(&get());
        if let Some(st) = w.upgrade() {
            st.toast(tr("lo.copied"));
        }
    });
    b
}

/// The three steps in Steam, as small numbered cards.
fn steps() -> gtk::Widget {
    let fb = gtk::FlowBox::new();
    fb.set_selection_mode(gtk::SelectionMode::None);
    fb.set_homogeneous(true);
    fb.set_min_children_per_line(1);
    fb.set_max_children_per_line(3);
    fb.set_column_spacing(8);
    fb.set_row_spacing(8);
    for (n, k) in [(1, "lo.step1"), (2, "lo.step2"), (3, "lo.step3")] {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        b.add_css_class("card");
        b.add_css_class("lo-step");
        let num = label(&n.to_string(), &["lo-step-n"]);
        num.set_xalign(0.5);
        num.set_valign(gtk::Align::Center);
        b.append(&num);
        let t = label(tr(k), &["lo-step-text"]);
        t.set_hexpand(true);
        t.set_valign(gtk::Align::Center);
        b.append(&t);
        fb.append(&b);
    }
    widgets::balance_grid(&fb, 200, 8);
    fb.upcast()
}

/// A key combination as keycaps, e.g. [Ctrl] + [Shift] + [F10]; read left to right in Arabic too.
pub fn keys(combo: &[&str]) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    b.set_valign(gtk::Align::Center);
    b.set_direction(gtk::TextDirection::Ltr);
    for (i, k) in combo.iter().enumerate() {
        if i > 0 {
            b.append(&label("+", &["dim-label"]));
        }
        let c = gtk::Label::new(Some(k));
        c.add_css_class("keycap");
        b.append(&c);
    }
    b.update_property(&[gtk::accessible::Property::Label(&combo.join(" + "))]);
    b
}

/// The overlay's show / hide keys (toggle_hud in MANGO_CONF and the mangohud-config tweak).
/// Not F12: Steam takes screenshots on F12 whatever else is held.
pub fn toggle_keys() -> gtk::Box {
    keys(&[tr("lo.key_lctrl"), tr("lo.key_lshift"), "F10"])
}

/// A ready line: name, one sentence, the line, Copy.
fn ready_row(st: &Rc<Studio>, title: &str, desc: &str, cmd: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.add_css_class("lo-ready");
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 3);
    v.set_hexpand(true);
    v.append(&label(title, &["lo-ready-title"]));
    if !desc.is_empty() {
        v.append(&label(desc, &["lo-ready-desc"]));
    }
    let c = cmd_label(cmd, true);
    c.set_margin_top(4);
    v.append(&c);
    h.append(&v);
    let s = cmd.to_string();
    h.append(&copy_button(st, Rc::new(move || s.clone()), false));
    row.set_child(Some(&h));
    row
}

/// An option whose program is missing: its name, "Not installed", Install (the Apps flow).
fn install_row(st: &Rc<Studio>, title: &str, desc: &str, app: &'static str) -> adw::ActionRow {
    let r = widgets::action_row(title, desc);
    r.add_suffix(&widgets::status(tr("lo.not_installed"), crate::engine::Level::Info));
    let b = widgets::row_button(tr("lo.install"));
    let w = Rc::downgrade(st);
    let name = title.to_string();
    b.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            let p = andalus_core::profile::Profile { name: name.clone(), apps: vec![app.to_string()], ..Default::default() };
            st.review(p, name.clone());
        }
    });
    r.add_suffix(&b);
    r
}

pub fn build(st: &Rc<Studio>) -> gtk::Widget {
    let (sc, body) = widgets::page(tr("lo.title"), tr("lo.sub"));
    if st.mode.get() == crate::studio::Mode::Wizard {
        // reached from Gaming: Back returns there
        st.show_back(true);
        st.show_next(false);
    }
    let spin = widgets::spinner_box(tr("common.looking"));
    body.append(&spin);
    let (st2, body2) = (st.clone(), body.clone());
    st.spawn(async move {
        let here = crate::engine::bg(probe).await;
        body2.remove(&spin);
        fill(&st2, &body2, here);
    });
    sc.upcast()
}

fn fill(st: &Rc<Studio>, body: &gtk::Box, here: Here) {
    // the line first: it is what the page is for
    let o = Rc::new(RefCell::new(Opts {
        mangohud: here.mangohud,
        perf: if here.game_performance { "game-performance".into() } else if here.gamemode { "gamemoderun".into() } else { String::new() },
        hdr_wsi: wants_hdr_wsi(&here),
        ..Default::default()
    }));
    let line_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
    line_box.add_css_class("card");
    line_box.add_css_class("lo-line");
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let lv = gtk::Box::new(gtk::Orientation::Vertical, 6);
    lv.set_hexpand(true);
    lv.append(&label(tr("lo.your_line"), &["lo-line-label"]));
    let line = cmd_label(&compose(&o.borrow()), false);
    lv.append(&line);
    top.append(&lv);
    let o2 = o.clone();
    top.append(&copy_button(st, Rc::new(move || compose(&o2.borrow())), true));
    line_box.append(&top);
    // the question everyone has about the overlay, answered where the line is
    let hint = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    hint.add_css_class("lo-hint");
    hint.append(&label(tr("lo.hint_toggle"), &["lo-hint-text"]));
    hint.append(&toggle_keys());
    hint.set_visible(here.mangohud);
    line_box.append(&hint);
    body.append(&line_box);

    // where it goes
    let g = widgets::group(tr("lo.where"), "");
    g.add(&steps());
    body.append(&g);

    let refresh: Rc<dyn Fn()> = {
        let (o, line, hint) = (o.clone(), line.clone(), hint.clone());
        Rc::new(move || {
            line.set_label(&compose(&o.borrow()));
            hint.set_visible(o.borrow().mangohud);
        })
    };
    // a switch bound to one field of the options
    let switch = |title: &str, desc: &str, on: bool, set: fn(&mut Opts, bool)| -> adw::SwitchRow {
        let r = widgets::switch_row(title, desc, on);
        let (o, f) = (o.clone(), refresh.clone());
        r.connect_active_notify(move |r| {
            set(&mut o.borrow_mut(), r.is_active());
            f();
        });
        r
    };
    let cols = crate::column::Cols::new();
    body.append(&cols);
    // the options for every game
    let g = widgets::group(tr("lo.builder"), tr("lo.builder_d"));
    if here.mangohud {
        g.add(&switch(tr("lo.o_mangohud"), tr("lo.o_mangohud_d"), true, |o, v| o.mangohud = v));
        g.add(&switch(tr("lo.o_hidden"), tr("lo.o_hidden_d"), false, |o, v| o.hidden = v));
        // frame limit (MangoHud)
        let names: Vec<String> = LIMITS.iter().map(|l| if *l == 0 { tr("lo.o_limit_off").to_string() } else { format!("{l} FPS") }).collect();
        let sl = gtk::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let cr = adw::ComboRow::builder().title(tr("lo.o_limit")).subtitle(tr("lo.o_limit_d")).model(&sl).build();
        cr.set_use_subtitle(false);
        let (o3, f) = (o.clone(), refresh.clone());
        cr.connect_selected_notify(move |c| {
            o3.borrow_mut().limit = LIMITS.get(c.selected() as usize).copied().unwrap_or(0);
            f();
        });
        g.add(&cr);
    } else {
        g.add(&install_row(st, tr("lo.o_mangohud"), tr("lo.o_mangohud_d"), "mangohud"));
    }
    if here.game_performance || here.gamemode {
        let d = if here.game_performance { tr("lo.o_perf_cachy") } else { tr("lo.o_perf_gamemode") };
        let tool = if here.game_performance { "game-performance" } else { "gamemoderun" };
        let r = widgets::switch_row(tr("lo.o_perf"), d, true);
        let (o4, f) = (o.clone(), refresh.clone());
        r.connect_active_notify(move |r| {
            o4.borrow_mut().perf = if r.is_active() { tool.to_string() } else { String::new() };
            f();
        });
        g.add(&r);
    } else {
        g.add(&install_row(st, tr("lo.o_perf"), tr("lo.o_perf_gamemode"), "gamemode"));
    }
    g.add(&switch(tr("lo.o_dll"), tr("lo.o_dll_d"), false, |o, v| o.dll = v));
    cols.append(&g);
    // the options that need a newer Proton: said once, not on every row
    let g = widgets::group(tr("lo.proton"), tr("lo.proton_d"));
    let hdr_d = if here.hdr_screen { tr("lo.o_hdr_screen") } else { tr("lo.o_hdr_noscreen") };
    g.add(&switch(tr("lo.o_hdr"), &format!("{hdr_d} · {}", tr("lo.o_hdr_d")), false, |o, v| o.hdr = v));
    g.add(&switch(tr("lo.o_wayland"), tr("lo.o_wayland_d"), false, |o, v| o.wayland = v));
    if here.amd {
        g.add(&switch(tr("lo.o_fsr4"), tr("lo.o_fsr4_d"), false, |o, v| o.fsr4 = v));
    }
    if here.nvidia {
        g.add(&switch(tr("lo.o_dlss"), tr("lo.o_dlss_d"), false, |o, v| o.dlss = v));
    }
    g.add(&switch(tr("lo.o_fsr1"), &format!("{} · {}", tr("lo.o_fsr1_d"), tr("lo.ge_only")), false, |o, v| o.fsr1 = v));
    g.add(&switch(tr("lo.o_cache"), &format!("{} · {}", tr("lo.o_cache_d"), tr("lo.cachy_only")), false, |o, v| o.cache = v));
    let part = gtk::Box::new(gtk::Orientation::Vertical, 14);
    part.append(&g);
    part.append(&label(tr("lo.order"), &["lo-note"]));
    cols.append(&part);

    // MangoHud: its keys, its file, a simple setup (before the ready lines: people look for it)
    let g = widgets::group(tr("lo.mango"), tr("lo.mango_d"));
    let lc = tr("lo.key_lctrl");
    let ls = tr("lo.key_lshift");
    for (combo, what) in [([lc, ls, "F10"], tr("lo.k_toggle")), ([lc, ls, "F8"], tr("lo.k_position")), ([lc, ls, "F7"], tr("lo.k_limit")), ([lc, ls, "F6"], tr("lo.k_log")), ([lc, ls, "F4"], tr("lo.k_reload"))] {
        let r = widgets::action_row(what, "");
        r.add_suffix(&keys(&combo));
        g.add(&r);
    }
    let fl = widgets::boxed_list();
    fl.append(&ready_row(st, tr("lo.mango_file"), tr("lo.mango_file_d"), "~/.config/MangoHud/MangoHud.conf"));
    if here.mangohud {
        let w = widgets::action_row(tr("lo.mango_write"), tr("lo.mango_write_d"));
        w.add_prefix(&widgets::sym("studio-document-save-symbolic"));
        let b = widgets::row_button(tr("lo.write"));
        let ws = Rc::downgrade(st);
        b.connect_clicked(move |_| {
            if let Some(st) = ws.upgrade() {
                confirm_mango(&st);
            }
        });
        w.add_suffix(&b);
        w.set_activatable_widget(Some(&b));
        fl.append(&w);
    } else {
        fl.append(&install_row(st, "MangoHud", tr("lo.o_mangohud_d"), "mangohud"));
    }
    let fg = widgets::group("", "");
    fg.add(&fl);
    let part = gtk::Box::new(gtk::Orientation::Vertical, 24);
    part.append(&g);
    part.append(&fg);
    cols.append(&part);

    // ready lines
    let g = widgets::group(tr("lo.ready"), tr("lo.ready_d"));
    let rl = widgets::boxed_list();
    if here.mangohud || here.game_performance || here.gamemode {
        rl.append(&ready_row(st, tr("lo.r_everyday"), tr("lo.r_everyday_d"), &recommended(&here)));
    }
    rl.append(&ready_row(st, tr("lo.r_dll"), tr("lo.o_dll_d"), &format!("{DLL_OVERRIDES} {}", recommended(&here))));
    let wsi = if wants_hdr_wsi(&here) { "ENABLE_HDR_WSI=1 " } else { "" };
    let perf = if here.game_performance { "game-performance " } else if here.gamemode { "gamemoderun " } else { "" };
    let mango = if here.mangohud { "mangohud " } else { "" };
    rl.append(&ready_row(st, tr("lo.r_hdr"), &format!("{} · {}", tr("lo.r_hdr_d"), tr("lo.ge_cachy")), &format!("PROTON_ENABLE_WAYLAND=1 DXVK_HDR=1 {wsi}{perf}{mango}%command%")));
    if here.gamescope {
        rl.append(&ready_row(st, tr("lo.r_hdr_gs"), tr("lo.r_hdr_gs_d"), "DXVK_HDR=1 gamescope -f --hdr-enabled -- %command%"));
    }
    if here.mangohud {
        rl.append(&ready_row(st, tr("lo.r_hidden"), tr("lo.r_hidden_d"), &format!("MANGOHUD_CONFIG=read_cfg,no_display {perf}mangohud %command%")));
    }
    if here.amd {
        rl.append(&ready_row(st, tr("lo.r_fsr4"), &format!("{} · {}", tr("lo.o_fsr4_d"), tr("lo.ge_cachy")), "PROTON_FSR4_UPGRADE=1 %command%"));
    }
    if here.nvidia {
        rl.append(&ready_row(st, tr("lo.r_dlss"), &format!("{} · {}", tr("lo.o_dlss_d"), tr("lo.ge_cachy")), "PROTON_DLSS_UPGRADE=1 %command%"));
    }
    rl.append(&ready_row(st, tr("lo.r_ntsync"), tr("lo.r_ntsync_d"), "PROTON_NO_NTSYNC=1 %command%"));
    rl.append(&ready_row(st, tr("lo.r_log"), tr("lo.r_log_d"), "PROTON_LOG=1 %command%"));
    rl.append(&ready_row(st, tr("lo.r_wined3d"), tr("lo.r_wined3d_d"), "PROTON_USE_WINED3D=1 %command%"));
    g.add(&rl);
    cols.append(&g);
}

/// The line for every game on this PC: performance mode and the overlay, each only when it is
/// installed (a wrapper Steam cannot find stops the game from starting).
pub fn recommended(here: &Here) -> String {
    let perf = if here.game_performance { "game-performance " } else if here.gamemode { "gamemoderun " } else { "" };
    let mango = if here.mangohud { "mangohud " } else { "" };
    format!("{perf}{mango}%command%")
}

/// What `recommended` needs, without the slower GPU and screen probes.
pub fn tools_here() -> Here {
    Here { mangohud: have("mangohud"), game_performance: have("game-performance"), gamemode: have("gamemoderun"), ..Default::default() }
}

/// The simple MangoHud setup this page writes.
pub const MANGO_CONF: &str = "# Andalus Center (Game launch options): a simple MangoHud setup.\n\
# Left Ctrl + Left Shift + F10 shows or hides it; delete no_display to see it from the start.\n\
# (Not F12: Steam takes a screenshot on F12. Not F5/F9: quick save/load in many games.)\n\
no_display\n\
toggle_hud=Control_L+Shift_L+F10\n\
toggle_hud_position=Control_L+Shift_L+F8\n\
toggle_fps_limit=Control_L+Shift_L+F7\n\
toggle_logging=Control_L+Shift_L+F6\n\
reload_cfg=Control_L+Shift_L+F4\n\
position=top-left\n\
fps\n\
frametime\n\
frame_timing\n\
gpu_stats\n\
gpu_temp\n\
cpu_stats\n\
cpu_temp\n\
ram\n\
vram\n";

fn mango_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| andalus_core::data::home().join(".config"));
    base.join("MangoHud/MangoHud.conf")
}

/// Write MangoHud.conf; an existing one is kept as MangoHud.conf.bak-<time>. Returns the backup.
pub fn write_mango(path: &std::path::Path) -> Result<Option<std::path::PathBuf>, String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let mut backup = None;
    if path.exists() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let b = path.with_file_name(format!("MangoHud.conf.bak-{t}"));
        std::fs::copy(path, &b).map_err(|e| e.to_string())?;
        backup = Some(b);
    }
    std::fs::write(path, MANGO_CONF).map_err(|e| e.to_string())?;
    Ok(backup)
}

fn confirm_mango(st: &Rc<Studio>) {
    let d = adw::AlertDialog::new(Some(tr("lo.mango_confirm")), Some(tr("lo.mango_confirm_d")));
    d.add_response("cancel", tr("common.cancel"));
    d.add_response("write", tr("lo.write"));
    d.set_response_appearance("write", adw::ResponseAppearance::Suggested);
    d.set_close_response("cancel");
    let w = Rc::downgrade(st);
    d.connect_response(None, move |_, r| {
        if r != "write" {
            return;
        }
        let Some(st) = w.upgrade() else { return };
        match write_mango(&mango_path()) {
            Ok(Some(b)) => st.toast(&format!("{} · {}", tr("lo.mango_written"), trf("lo.mango_backup", &[&b.display()]))),
            Ok(None) => st.toast(tr("lo.mango_written")),
            Err(e) => st.toast(&e),
        }
    });
    d.present(Some(&st.win));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_in_order() {
        assert_eq!(compose(&Opts::default()), "%command%");
        let o = Opts { mangohud: true, perf: "game-performance".into(), ..Default::default() };
        assert_eq!(compose(&o), "game-performance mangohud %command%");
        let o = Opts { mangohud: true, hidden: true, limit: 60, hdr: true, ..Default::default() };
        assert_eq!(compose(&o), "PROTON_ENABLE_WAYLAND=1 DXVK_HDR=1 MANGOHUD_CONFIG=read_cfg,no_display,fps_limit=60 mangohud %command%");
        // the overlay settings only with the overlay; Wayland once for Wayland and HDR
        let o = Opts { hidden: true, limit: 60, wayland: true, hdr: true, hdr_wsi: true, ..Default::default() };
        assert_eq!(compose(&o), "PROTON_ENABLE_WAYLAND=1 DXVK_HDR=1 ENABLE_HDR_WSI=1 %command%");
        let o = Opts { fsr4: true, dlss: true, fsr1: true, cache: true, perf: "gamemoderun".into(), ..Default::default() };
        assert_eq!(compose(&o), "PROTON_FSR4_UPGRADE=1 PROTON_DLSS_UPGRADE=1 WINE_FULLSCREEN_FSR=1 PROTON_LOCAL_SHADER_CACHE=1 gamemoderun %command%");
        // the DLL overrides only when asked for, first; %command% exactly once
        for line in [compose(&o), compose(&Opts::default())] {
            assert_eq!(line.matches("%command%").count(), 1);
            assert!(!line.contains("DLLOVERRIDES"));
        }
        let o = Opts { dll: true, mangohud: true, ..Default::default() };
        assert_eq!(compose(&o), r#"WINEDLLOVERRIDES="OnlineFix64=n;SteamOverlay64=n;winmm=n,b;dnet=n;steam_api64=n;winhttp=n,b" mangohud %command%"#);
    }

    #[test]
    fn writes_mango_with_a_backup() {
        let d = std::env::temp_dir().join(format!("andalus-mango-test-{}", std::process::id()));
        let p = d.join("MangoHud/MangoHud.conf");
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(write_mango(&p).unwrap(), None);
        assert!(std::fs::read_to_string(&p).unwrap().contains("toggle_hud=Control_L+Shift_L+F10"));
        std::fs::write(&p, "fps\n").unwrap();
        let b = write_mango(&p).unwrap().expect("a backup");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "fps\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn recommended_uses_only_what_is_here() {
        let h = Here { mangohud: true, game_performance: true, gamemode: true, ..Default::default() };
        assert_eq!(recommended(&h), "game-performance mangohud %command%");
        let h = Here { mangohud: true, ..Default::default() };
        assert_eq!(recommended(&h), "mangohud %command%");
        let h = Here { gamemode: true, ..Default::default() };
        assert_eq!(recommended(&h), "gamemoderun %command%");
        assert!(!recommended(&Here::default()).contains("DLLOVERRIDES"));
    }

    #[test]
    fn hdr_layer_only_when_it_helps() {
        let h = Here { nvidia: true, nvidia_major: Some(580), hdr_layer: true, ..Default::default() };
        assert!(wants_hdr_wsi(&h));
        assert!(!wants_hdr_wsi(&Here { hdr_layer: false, ..h.clone() }), "no layer: the variable does nothing");
        assert!(!wants_hdr_wsi(&Here { nvidia_major: Some(595), ..h.clone() }));
        assert!(!wants_hdr_wsi(&Here { nvidia: false, amd: true, ..h }));
    }

    #[test]
    fn ansi_is_stripped() {
        assert_eq!(strip_ansi("\x1b[01;32mHDR:\x1b[0m enabled"), "HDR: enabled");
    }
}
