//! Game launch options: what this PC has for them, the one line its switches compose (the Games
//! page, pages/games.rs), and what MangoHud's settings file says of its keys.
//!
//! Sources (checked 2026-12): Proton-GE and Proton-CachyOS READMEs (PROTON_ENABLE_WAYLAND,
//! DXVK_HDR, PROTON_FSR4_UPGRADE, PROTON_DLSS_UPGRADE, PROTON_LOCAL_SHADER_CACHE,
//! WINE_FULLSCREEN_FSR), the Valve Proton README (PROTON_LOG, PROTON_USE_WINED3D,
//! PROTON_NO_NTSYNC), the CachyOS wiki gaming page (game-performance, the order of a line),
//! MangoHud's README and overlay_params.cpp (keys, MANGOHUD_CONFIG, read_cfg, no_display, fps_only,
//! fps_limit), gamescope's README. The DLL overrides are a switch, off by default: Wine loads those
//! DLLs from the game's folder first (mod loaders bring them) and leaves the Steam overlay's out.
use andalus_core::system::have;
use serde::{Deserialize, Serialize};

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
    /// the screen games run on: width, height, Hz as they are now
    pub screen: Option<(i32, i32, i32)>,
    /// a laptop with an NVIDIA card beside another, and the program that starts something on it
    pub prime: bool,
    pub mango: Mango,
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
        screen: game_screen(),
        prime: have("prime-run") && andalus_core::gameready::second_card(&andalus_core::live::root()).is_some(),
        mango: Mango::read(),
    }
}

/// The screen games run on, as it stands: gamescope without a size makes 1280x720 of every game.
fn game_screen() -> Option<(i32, i32, i32)> {
    let l = andalus_core::screens::read().ok()?;
    let s = andalus_core::screens::game_screen(&l)?;
    let m = s.now().filter(|m| m.w > 0 && m.h > 0 && m.hz >= 1.0)?;
    let (w, h) = if s.turn.sideways() { (m.h, m.w) } else { (m.w, m.h) };
    Some((w, h, m.hz.round() as i32))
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

/// How much MangoHud shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Overlay {
    #[default]
    Off,
    Number,
    All,
}

/// The switches (they are remembered), and what of this PC their words depend on (`mango`, `screen`,
/// `hdr_wsi`: read anew each time).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opts {
    pub overlay: Overlay,
    /// MangoHud's frame limit (0 = off); it works without the overlay too
    pub limit: u32,
    /// "game-performance", "gamemoderun" or empty
    pub perf: String,
    pub wayland: bool,
    pub hdr: bool,
    /// NVIDIA before 595: the Vulkan HDR layer (ENABLE_HDR_WSI=1)
    #[serde(skip)]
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
    /// a laptop's NVIDIA card (`prime-run`)
    pub prime: bool,
    #[serde(skip)]
    pub mango: Mango,
    #[serde(skip)]
    pub screen: Option<(i32, i32, i32)>,
}

/// The DLL overrides: the game's own copies of these DLLs first, the Steam overlay's DLL out.
pub const DLL_OVERRIDES: &str = r#"WINEDLLOVERRIDES="OnlineFix64=n;SteamOverlay64=n;winmm=n,b;dnet=n;steam_api64=n;winhttp=n,b""#;

impl Opts {
    /// What was chosen another time, as far as this PC still has it.
    pub fn fit(mut self, h: &Here) -> Opts {
        self.hdr_wsi = wants_hdr_wsi(h);
        self.mango = h.mango.clone();
        self.screen = h.screen;
        if !h.mangohud {
            (self.overlay, self.limit) = (Overlay::Off, 0);
        }
        self.hdr &= h.hdr_screen;
        self.gamescope &= h.gamescope && h.hdr_screen && h.screen.is_some();
        self.fsr4 &= h.amd;
        self.dlss &= h.nvidia;
        self.prime &= h.prime;
        if self.perf != h.power() {
            self.perf.clear();
        }
        self
    }
}

impl Here {
    /// The program that gives one game full power; empty: none is here.
    pub fn power(&self) -> &'static str {
        match (self.game_performance, self.gamemode) {
            (true, _) => "game-performance",
            (_, true) => "gamemoderun",
            _ => "",
        }
    }
}

/// Nothing was chosen: there is no line to copy.
pub fn is_empty(o: &Opts) -> bool {
    let (v, w) = halves(o);
    v.is_empty() && w.is_empty()
}

/// One line: variables, then the wrappers, then %command% (the order the CachyOS wiki gives).
pub fn compose(o: &Opts) -> String {
    let (mut v, w) = halves(o);
    v.extend(w);
    v.push("%command%".into());
    v.join(" ")
}

/// The variables and the programs around the game: Heroic and Lutris have a place for each.
pub fn halves(o: &Opts) -> (Vec<String>, Vec<String>) {
    let mut v: Vec<String> = vec![];
    let mut w: Vec<String> = vec![];
    let scope = o.screen.filter(|_| o.gamescope);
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
    if (o.wayland || o.hdr) && scope.is_none() {
        v.push("PROTON_ENABLE_WAYLAND=1".into());
    }
    if o.hdr || scope.is_some() {
        v.push("DXVK_HDR=1".into());
        if o.hdr_wsi && scope.is_none() {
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
    let mango = (o.overlay != Overlay::Off || o.limit > 0) && scope.is_none();
    if mango {
        // read_cfg: the settings file still counts (MANGOHUD_CONFIG alone replaces it). The number
        // alone goes without the file: MangoHud does not mean fps_only to stand with other parts.
        let mut c: Vec<String> = vec![];
        match o.overlay {
            Overlay::Off => c.extend(["read_cfg".into(), "no_display".into()]),
            Overlay::Number => c.push("fps_only".into()),
            Overlay::All if o.mango.hidden => c.extend(["read_cfg".into(), "no_display=0".into()]),
            Overlay::All if o.limit > 0 => c.push("read_cfg".into()),
            Overlay::All => {}
        }
        if o.limit > 0 {
            c.push(format!("fps_limit={}", o.limit));
        }
        if let (Overlay::Number, Some(k)) = (o.overlay, o.mango.own_toggle()) {
            c.push(format!("toggle_hud={k}"));
        }
        if !c.is_empty() {
            v.push(format!("MANGOHUD_CONFIG={}", c.join(",")));
        }
    }
    if !o.perf.is_empty() {
        w.push(o.perf.clone());
    }
    if o.prime {
        w.push("prime-run".into());
    }
    if let Some((x, y, hz)) = scope {
        w.push(format!("gamescope -W {x} -H {y} -r {hz} -f --hdr-enabled --"));
    }
    if mango {
        w.push("mangohud".into());
    }
    (v, w)
}

pub fn mango_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| andalus_core::data::home().join(".config"));
    base.join("MangoHud/MangoHud.conf")
}

// ------------------------------------------------------------------------- MangoHud's own settings

/// What MangoHud's settings file says that matters here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mango {
    /// as the file has them; empty: MangoHud's own keys
    keys: [String; 5],
    /// it starts hidden
    pub hidden: bool,
    /// more than one frame limit to switch between
    pub limits: bool,
}

/// What a key does, in the order of [`Mango::keys`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Toggle,
    Position,
    Limit,
    Log,
    Reload,
}

/// The names in the file and the keys MangoHud has when it names none (its overlay_params.cpp).
const KEYS: [(&str, &str); 5] = [
    ("toggle_hud", "Shift_R+F12"),
    ("toggle_hud_position", "Shift_R+F11"),
    ("toggle_fps_limit", "Shift_L+F1"),
    ("toggle_logging", "Shift_L+F2"),
    ("reload_cfg", "Shift_L+F4"),
];

impl Mango {
    pub fn parse(text: &str) -> Mango {
        let mut m = Mango::default();
        for l in text.lines() {
            let l = l.split('#').next().unwrap_or_default().trim();
            let (k, v) = l.split_once('=').map_or((l, ""), |(k, v)| (k.trim(), v.trim()));
            if let Some(i) = KEYS.iter().position(|(n, _)| *n == k) {
                m.keys[i] = v.chars().filter(|c| !c.is_whitespace()).collect();
            } else if k == "no_display" {
                m.hidden = v != "0";
            } else if k == "fps_limit" {
                m.limits = v.split([',', '+']).filter(|n| !n.trim().is_empty()).count() > 1;
            }
        }
        m
    }

    fn read() -> Mango {
        Mango::parse(&std::fs::read_to_string(mango_path()).unwrap_or_default())
    }

    /// The keys of an action as X names them.
    pub fn keys(&self, a: Act) -> Vec<&str> {
        let own = self.keys[a as usize].as_str();
        (if own.is_empty() { KEYS[a as usize].1 } else { own }).split('+').filter(|k| !k.is_empty()).collect()
    }

    /// The person's own key for showing it, when it can stand in a line.
    fn own_toggle(&self) -> Option<&str> {
        Some(self.keys[Act::Toggle as usize].as_str()).filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b"_+".contains(&b)))
    }
}

/// The side a key is on, and what stands on it: "Control_L" → (left, "Ctrl").
pub fn key_name(x: &str) -> (Option<bool>, String) {
    let (left, base) = match (x.strip_suffix("_L"), x.strip_suffix("_R")) {
        (Some(b), _) => (Some(true), b),
        (_, Some(b)) => (Some(false), b),
        _ => (None, x),
    };
    let base = match base {
        "Control" => "Ctrl",
        "Super" | "Meta" => "Win",
        "ISO_Level3_Shift" => "AltGr",
        b => b,
    };
    (left, base.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_in_order() {
        assert_eq!(compose(&Opts::default()), "%command%");
        assert!(is_empty(&Opts { hdr_wsi: true, screen: Some((1, 1, 1)), ..Default::default() }), "what this PC has is no choice");
        let o = Opts { overlay: Overlay::All, perf: "game-performance".into(), ..Default::default() };
        assert_eq!(compose(&o), "game-performance mangohud %command%");
        // Wayland once for Wayland and HDR
        let o = Opts { wayland: true, hdr: true, hdr_wsi: true, ..Default::default() };
        assert_eq!(compose(&o), "PROTON_ENABLE_WAYLAND=1 DXVK_HDR=1 ENABLE_HDR_WSI=1 %command%");
        let o = Opts { fsr4: true, dlss: true, fsr1: true, cache: true, perf: "gamemoderun".into(), ..Default::default() };
        assert_eq!(compose(&o), "PROTON_FSR4_UPGRADE=1 PROTON_DLSS_UPGRADE=1 WINE_FULLSCREEN_FSR=1 PROTON_LOCAL_SHADER_CACHE=1 gamemoderun %command%");
        let o = Opts { no_ntsync: true, wined3d: true, log: true, ..Default::default() };
        assert_eq!(compose(&o), "PROTON_NO_NTSYNC=1 PROTON_USE_WINED3D=1 PROTON_LOG=1 %command%");
        // the DLL overrides only when asked for, first; %command% exactly once
        for line in [compose(&o), compose(&Opts::default())] {
            assert_eq!(line.matches("%command%").count(), 1);
            assert!(!line.contains("DLLOVERRIDES"));
        }
        let o = Opts { dll: true, overlay: Overlay::All, ..Default::default() };
        assert_eq!(compose(&o), format!("{DLL_OVERRIDES} mangohud %command%"));
    }

    #[test]
    fn the_overlay_and_the_frame_limit() {
        let of = |overlay, limit, conf: &str| compose(&Opts { overlay, limit, mango: Mango::parse(conf), ..Default::default() });
        // a limit alone: MangoHud keeps it and shows nothing
        assert_eq!(of(Overlay::Off, 60, ""), "MANGOHUD_CONFIG=read_cfg,no_display,fps_limit=60 mangohud %command%");
        assert_eq!(of(Overlay::Off, 0, ""), "%command%");
        // the number alone: without the file's other settings, but with the person's key
        assert_eq!(of(Overlay::Number, 0, ""), "MANGOHUD_CONFIG=fps_only mangohud %command%");
        assert_eq!(of(Overlay::Number, 90, "toggle_hud = Control_L + F9"), "MANGOHUD_CONFIG=fps_only,fps_limit=90,toggle_hud=Control_L+F9 mangohud %command%");
        assert_eq!(of(Overlay::Number, 0, "toggle_hud=$(x) y"), "MANGOHUD_CONFIG=fps_only mangohud %command%", "nothing strange gets into the line");
        // everything: also when the file hides it at the start
        assert_eq!(of(Overlay::All, 0, "fps\n"), "mangohud %command%");
        assert_eq!(of(Overlay::All, 60, "no_display"), "MANGOHUD_CONFIG=read_cfg,no_display=0,fps_limit=60 mangohud %command%");
    }

    #[test]
    fn what_was_chosen_is_kept_as_far_as_the_pc_has_it() {
        let o = Opts { overlay: Overlay::Number, limit: 60, hdr: true, fsr4: true, dlss: true, dll: true, prime: true, perf: "gamemoderun".into(), ..Default::default() };
        let back: Opts = serde_json::from_str(&serde_json::to_string(&o).unwrap()).unwrap();
        assert_eq!(back, o);
        assert_eq!(serde_json::from_str::<Opts>(r#"{"limit":30,"later":1}"#).unwrap().limit, 30);
        let h = Here { mangohud: true, amd: true, game_performance: true, ..Default::default() };
        assert_eq!(compose(&back.clone().fit(&h)), format!("{DLL_OVERRIDES} PROTON_FSR4_UPGRADE=1 MANGOHUD_CONFIG=fps_only,fps_limit=60 mangohud %command%"));
        assert_eq!(compose(&back.fit(&Here::default())), format!("{DLL_OVERRIDES} %command%"));
        assert_eq!(compose(&Opts { prime: true, perf: "game-performance".into(), ..Default::default() }), "game-performance prime-run %command%");
    }

    #[test]
    fn gamescope_gets_the_screens_size() {
        let o = Opts { gamescope: true, overlay: Overlay::All, limit: 60, wayland: true, perf: "game-performance".into(), screen: Some((3440, 1440, 175)), ..Default::default() };
        // around the game, without MangoHud and without a Wayland window inside
        assert_eq!(compose(&o), "DXVK_HDR=1 game-performance gamescope -W 3440 -H 1440 -r 175 -f --hdr-enabled -- %command%");
        assert_eq!(compose(&Opts { gamescope: true, ..Default::default() }), "%command%", "no reading, no gamescope");
    }

    #[test]
    fn the_line_in_two_halves_for_other_launchers() {
        let o = Opts { dll: true, overlay: Overlay::All, limit: 60, perf: "game-performance".into(), ..Default::default() };
        let (vars, wrap) = halves(&o);
        assert_eq!(vars, [DLL_OVERRIDES, "MANGOHUD_CONFIG=read_cfg,fps_limit=60"]);
        assert_eq!(wrap, ["game-performance", "mangohud"]);
        assert_eq!(compose(&o), format!("{} {} %command%", vars.join(" "), wrap.join(" ")));
    }

    #[test]
    fn mangohuds_keys_are_the_ones_in_its_file() {
        let m = Mango::parse("# toggle_hud=Shift_R+F1\ntoggle_hud=Alt_L+F3\n toggle_hud = Control_L+Shift_L+F10 # mine\ntoggle_logging=\nfps_limit=0,60\n");
        assert_eq!(m.keys(Act::Toggle), ["Control_L", "Shift_L", "F10"], "the last one counts");
        assert_eq!((m.keys(Act::Log), m.keys(Act::Limit), m.limits, m.hidden), (vec!["Shift_L", "F2"], vec!["Shift_L", "F1"], true, false));
        let m = Mango::parse("");
        assert_eq!((m.keys(Act::Toggle), m.keys(Act::Position), m.keys(Act::Reload), m.limits), (vec!["Shift_R", "F12"], vec!["Shift_R", "F11"], vec!["Shift_L", "F4"], false));
        assert!(!Mango::parse("fps_limit=60").limits && Mango::parse("no_display").hidden && !Mango::parse("no_display=0").hidden);
        assert_eq!([key_name("Control_L"), key_name("Shift_R"), key_name("F10"), key_name("Super_L")], [(Some(true), "Ctrl".into()), (Some(false), "Shift".into()), (None, "F10".into()), (Some(true), "Win".into())]);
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
