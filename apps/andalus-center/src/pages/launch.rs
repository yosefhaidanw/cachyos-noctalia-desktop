//! Game launch options: what this PC has for them, the one line its switches compose (the Games
//! page, pages/games.rs), and MangoHud's simple settings file.
//!
//! Sources (checked 2026-12): Proton-GE and Proton-CachyOS READMEs (PROTON_ENABLE_WAYLAND,
//! DXVK_HDR, PROTON_FSR4_UPGRADE, PROTON_DLSS_UPGRADE, PROTON_LOCAL_SHADER_CACHE,
//! WINE_FULLSCREEN_FSR), the Valve Proton README (PROTON_LOG, PROTON_USE_WINED3D,
//! PROTON_NO_NTSYNC), the CachyOS wiki gaming page (game-performance, the order of a line),
//! MangoHud's README (keys, MANGOHUD_CONFIG, read_cfg, no_display, fps_limit), gamescope's README.
//! The DLL-override line (WINEDLLOVERRIDES: OnlineFix64, SteamOverlay64, winmm, dnet,
//! steam_api64, winhttp) is offered as a switch, off by default: it makes Wine
//! load those DLLs from the game's folder first (mod loaders, Online-Fix, Steam API
//! replacements) and keeps the Steam overlay's DLL out.
use andalus_core::system::have;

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

/// The switches.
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
    /// HDR through gamescope, for a game that shows no HDR otherwise (instead of `hdr`)
    pub gamescope: bool,
    /// without NTSync: a game that freezes at the start
    pub no_ntsync: bool,
    /// OpenGL instead of Vulkan: a black screen in an old game
    pub wined3d: bool,
    /// Proton writes a log into the home folder
    pub log: bool,
}

/// The DLL overrides: the game's own copies of these DLLs first, the Steam overlay's DLL out.
pub const DLL_OVERRIDES: &str = r#"WINEDLLOVERRIDES="OnlineFix64=n;SteamOverlay64=n;winmm=n,b;dnet=n;steam_api64=n;winhttp=n,b""#;

/// One line: variables, then the wrappers, then %command% (the order the CachyOS wiki gives).
pub fn compose(o: &Opts) -> String {
    let mut v: Vec<String> = vec![];
    if o.dll {
        v.push(DLL_OVERRIDES.into());
    }
    if o.no_ntsync {
        v.push("PROTON_NO_NTSYNC=1".into());
    }
    if o.wined3d {
        v.push("PROTON_USE_WINED3D=1".into());
    }
    if o.log {
        v.push("PROTON_LOG=1".into());
    }
    // (inside gamescope the game is not a Wayland window of its own)
    if (o.wayland || o.hdr) && !o.gamescope {
        v.push("PROTON_ENABLE_WAYLAND=1".into());
    }
    if o.hdr || o.gamescope {
        v.push("DXVK_HDR=1".into());
        if o.hdr_wsi && !o.gamescope {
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
    // (MangoHud's README: not around or inside gamescope)
    let mango = o.mangohud && !o.gamescope;
    if mango && (o.hidden || o.limit > 0) {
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
    if o.gamescope {
        v.push("gamescope -f --hdr-enabled --".into());
    }
    if mango {
        v.push("mangohud".into());
    }
    v.push("%command%".into());
    v.join(" ")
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

pub fn mango_path() -> std::path::PathBuf {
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
        // gamescope is around the game, without MangoHud and without a Wayland window inside
        let o = Opts { gamescope: true, mangohud: true, limit: 60, wayland: true, perf: "game-performance".into(), ..Default::default() };
        assert_eq!(compose(&o), "DXVK_HDR=1 game-performance gamescope -f --hdr-enabled -- %command%");
        let o = Opts { no_ntsync: true, wined3d: true, log: true, ..Default::default() };
        assert_eq!(compose(&o), "PROTON_NO_NTSYNC=1 PROTON_USE_WINED3D=1 PROTON_LOG=1 %command%");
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
