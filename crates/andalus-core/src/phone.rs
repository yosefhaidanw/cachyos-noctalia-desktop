//! Phone and PC on one home network: what of it can be seen from this PC, for the page "Phone and
//! sharing". LocalSend and KDE Connect both wait for the phone to knock, so the firewall and the
//! network decide. Everything here only reads files (and asks `ip` for the routes); nothing is sent.
//!
//! The rule that lets the home network in is the tweak "firewall-lan-sharing"; this module only says
//! whether it is needed. ufw's rules are read as ufw writes them: the first that fits decides.
//!
//! `ANDALUS_PHONE_ROOT=<folder>` stands in for this PC (pictures, tests): etc/ufw, etc/default/ufw,
//! sys, proc as on a real one, `routes` (what `ip -4 -o route show` prints) and `network` (the
//! connection's name).
use crate::guard::{ufw_rules, Rule};
use std::path::{Path, PathBuf};

/// The tweak that opens the ports for the home network.
pub const TWEAK: &str = "firewall-lan-sharing";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    LocalSend,
    KdeConnect,
}

impl App {
    pub const ALL: [App; 2] = [App::LocalSend, App::KdeConnect];

    /// Its id in the catalog.
    pub fn id(self) -> &'static str {
        match self {
            App::LocalSend => "localsend",
            App::KdeConnect => "kdeconnect",
        }
    }

    /// The first and the last port it listens on, TCP and UDP.
    pub fn ports(self) -> (u16, u16) {
        match self {
            App::LocalSend => (53317, 53317),
            App::KdeConnect => (1714, 1764),
        }
    }
}

/// The home network this PC is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Net {
    /// "192.168.1.0/24"
    pub range: String,
    pub device: String,
    /// this PC's address there
    pub address: Option<String>,
    pub wifi: bool,
    /// what the connection is called here (for Wi-Fi mostly the network's name)
    pub name: Option<String>,
}

/// Does a firewall here keep the phone out?
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wall {
    /// none is on
    Off,
    /// it is on and lets the home network in
    Open,
    /// it is on and does not
    Closed,
    /// it lets another network in: the one this PC was on
    Moved(String),
    /// another program is the firewall; what it lets in is not readable without the password
    Other(&'static str),
    /// it is on, but this PC is on no home network now
    NoNet,
    /// its files cannot be read
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub net: Option<Net>,
    /// the VPN's network devices that are up
    pub vpn: Vec<String>,
    pub localsend_runs: bool,
    /// something listens on LocalSend's port
    pub localsend_listens: bool,
    walls: [Wall; 2],
}

impl Seen {
    /// Made up (tests): the walls as LocalSend and KDE Connect meet them.
    pub fn new(net: Option<Net>, vpn: Vec<String>, localsend_runs: bool, localsend_listens: bool, walls: [Wall; 2]) -> Seen {
        Seen { net, vpn, localsend_runs, localsend_listens, walls }
    }

    pub fn wall(&self, a: App) -> &Wall {
        &self.walls[usize::from(a == App::KdeConnect)]
    }
}

pub(crate) fn stand_in() -> Option<PathBuf> {
    std::env::var_os("ANDALUS_PHONE_ROOT").filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Look now. Starts `ip` and `nmcli`: not on the UI thread.
pub fn read() -> Seen {
    if let Some(r) = stand_in() {
        let text = |f: &str| std::fs::read_to_string(r.join(f)).unwrap_or_default();
        return read_from(&r, &text("routes"), |_| Some(text("network")));
    }
    let routes = crate::system::output_c("ip", &["-4", "-o", "route", "show"], 5).unwrap_or_default();
    // (a question to NetworkManager about what it knows: it does not look for networks)
    read_from(Path::new("/"), &routes, |dev| crate::system::output("nmcli", &["-g", "GENERAL.CONNECTION", "device", "show", dev], 5))
}

fn read_from(root: &Path, routes: &str, name: impl Fn(&str) -> Option<String>) -> Seen {
    let net = crate::job::lan_line(routes).map(|(l, device)| {
        let mut w = l.split_whitespace();
        let range = w.next().unwrap_or("").to_string();
        let address = w.skip_while(|x| *x != "src").nth(1).map(str::to_string);
        let dir = root.join("sys/class/net").join(&device);
        let wifi = dir.join("wireless").exists() || dir.join("phy80211").exists();
        // (nmcli's short form writes "\:" for ":")
        let name = name(&device).map(|n| clean_name(&n.replace("\\:", ":").replace("\\\\", "\\"))).filter(|n| !n.is_empty() && n != "--");
        Net { range, device, address, wifi, name }
    });
    Seen {
        vpn: vpns(root),
        localsend_runs: runs(root, &["localsend", "localsend_app"]),
        localsend_listens: listens(root, App::LocalSend.ports().0),
        walls: App::ALL.map(|a| wall(root, net.as_ref(), a.ports())),
        net,
    }
}

// ------------------------------------------------------------------------------------ the firewall

/// Programs that are the firewall when they run, or when they are switched on: they leave nothing
/// running, only their rules.
pub(crate) fn other_wall(root: &Path) -> Option<&'static str> {
    if root.join("sys/fs/cgroup/system.slice/firewalld.service").is_dir() {
        return Some("firewalld");
    }
    ["nftables", "iptables"].into_iter().find(|n| ["multi-user", "sysinit", "network-pre", "basic"].iter().any(|t| root.join(format!("etc/systemd/system/{t}.target.wants/{n}.service")).symlink_metadata().is_ok()))
}

fn wall(root: &Path, net: Option<&Net>, ports: (u16, u16)) -> Wall {
    if let Some(o) = other_wall(root) {
        return Wall::Other(o);
    }
    let read = |f: &str| std::fs::read_to_string(root.join(f));
    match read("etc/ufw/ufw.conf") {
        Ok(t) if t.lines().any(|l| l.trim() == "ENABLED=yes") => {}
        Ok(_) => return Wall::Off,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Wall::Off,
        Err(_) => return Wall::Unknown,
    }
    let Ok(rules) = read("etc/ufw/user.rules") else { return Wall::Unknown };
    let Some(net) = net else { return Wall::NoNet };
    judge(&rules, net, ports, lets_all(root))
}

/// ufw's own answer to what no rule speaks of is yes.
pub(crate) fn lets_all(root: &Path) -> bool {
    std::fs::read_to_string(root.join("etc/default/ufw")).is_ok_and(|t| t.lines().filter_map(|l| l.trim().strip_prefix("DEFAULT_INPUT_POLICY=")).next_back().is_some_and(|v| v.trim_matches('"').eq_ignore_ascii_case("ACCEPT")))
}

/// The ports of a rule: "any", "53317", "1714:1764", "80,443,6000:6010".
pub(crate) fn spans(ports: &str) -> Vec<(u16, u16)> {
    if ports == "any" {
        return vec![(0, u16::MAX)];
    }
    ports
        .split(',')
        .filter_map(|p| match p.split_once(':') {
            Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
            None => p.parse().ok().map(|p| (p, p)),
        })
        .collect()
}

/// An address range as its first address and its length.
fn range(c: &str) -> Option<(u32, u32)> {
    let (ip, len) = c.split_once('/').unwrap_or((c, "32"));
    let ip: std::net::Ipv4Addr = ip.parse().ok()?;
    let len: u32 = len.parse().ok().filter(|l| *l <= 32)?;
    let mask = u32::MAX.checked_shl(32 - len).unwrap_or(0);
    Some((u32::from(ip) & mask, len))
}

fn holds(outer: &str, inner: &str) -> bool {
    let (Some((a, la)), Some((b, lb))) = (range(outer), range(inner)) else { return false };
    la <= lb && b & u32::MAX.checked_shl(32 - la).unwrap_or(0) == a
}

pub(crate) fn meets(a: &str, b: &str) -> bool {
    holds(a, b) || holds(b, a)
}

fn anywhere(to: &str) -> bool {
    to == "any" || to == "0.0.0.0/0"
}

/// Do ufw's rules let this network reach these ports by this protocol? The first rule that is about
/// them decides.
pub(crate) fn passes(all: &[Rule], net: &Net, want: (u16, u16), proto: &str, lets_all: bool) -> bool {
    let from = |r: &Rule| if r.from == "any" { "0.0.0.0/0".to_string() } else { r.from.to_string() };
    for r in all.iter().filter(|r| here(r, net) && (r.proto == proto || r.proto == "any")) {
        let s = spans(r.ports);
        let whole = s.iter().any(|(a, b)| *a <= want.0 && want.1 <= *b);
        let part = s.iter().any(|(a, b)| *a <= want.1 && want.0 <= *b);
        if allows(r) {
            if whole && anywhere(r.to) && holds(&from(r), &net.range) {
                return true;
            }
        } else if part && meets(&from(r), &net.range) {
            return false;
        }
    }
    lets_all
}

/// The rule holds on the network device in use.
pub(crate) fn here(r: &Rule, net: &Net) -> bool {
    r.on.is_none_or(|d| d.split('!').next() == Some(net.device.as_str()))
}

pub(crate) fn allows(r: &Rule) -> bool {
    r.action.starts_with("allow") || r.action.starts_with("limit")
}

fn judge(rules: &str, net: &Net, want: (u16, u16), lets_all: bool) -> Wall {
    let all: Vec<Rule> = ufw_rules(rules).collect();
    if ["tcp", "udp"].iter().all(|p| passes(&all, net, want, p, lets_all)) {
        return Wall::Open;
    }
    let old = all.iter().find(|r| allows(r) && spans(r.ports) == [want] && crate::job::private_cidr(r.from) && !meets(r.from, &net.range));
    old.map_or(Wall::Closed, |r| Wall::Moved(r.from.to_string()))
}

// ----------------------------------------------------------------------------- the rest of this PC

/// The network devices of VPNs that are up: WireGuard's, and tunnels that carry addresses (a virtual
/// machine's carry whole frames).
fn vpns(root: &Path) -> Vec<String> {
    let dir = root.join("sys/class/net");
    let hex = |p: PathBuf| std::fs::read_to_string(p).ok().and_then(|t| u32::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok());
    let mut v: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let (n, p) = (e.file_name().into_string().ok()?, e.path());
            let kind = std::fs::read_to_string(p.join("uevent")).is_ok_and(|t| t.lines().any(|l| l == "DEVTYPE=wireguard"));
            let tunnel = hex(p.join("tun_flags")).is_some_and(|f| f & 1 == 1);
            ((kind || tunnel || n.starts_with("ppp")) && hex(p.join("flags")).is_some_and(|f| f & 1 == 1)).then_some(n)
        })
        .collect();
    v.sort();
    v
}

/// Does this person have a program of one of these names running?
fn runs(root: &Path, names: &[&str]) -> bool {
    use std::os::unix::fs::MetadataExt;
    let me = std::fs::metadata("/proc/self").map(|m| m.uid()).ok();
    std::fs::read_dir(root.join("proc")).into_iter().flatten().flatten().any(|e| {
        e.file_name().to_str().is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
            && std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| names.contains(&c.trim()))
            && e.metadata().ok().map(|m| m.uid()) == me
    })
}

/// Does something here wait for connections on this TCP port?
fn listens(root: &Path, port: u16) -> bool {
    let end = format!(":{port:04X}");
    ["proc/net/tcp", "proc/net/tcp6"].iter().filter_map(|f| std::fs::read_to_string(root.join(f)).ok()).any(|t| {
        t.lines().skip(1).any(|l| {
            let f: Vec<&str> = l.split_whitespace().take(4).collect();
            // (0A: listening)
            f.len() == 4 && f[1].ends_with(&end) && f[3] == "0A"
        })
    })
}

// ------------------------------------------------------------------------------- names from outside

/// The longest name that is shown.
const NAME: usize = 40;

/// A name that another device chose for itself (anyone on the network can), fit to be shown: one
/// line, no signs that hide or turn text, not longer than a line. Empty when nothing is left.
pub fn clean_name(s: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{00AD}' | '\u{061C}' | '\u{115F}' | '\u{1160}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFF}' | '\u{E000}'..='\u{F8FF}' | '\u{E0000}'..='\u{10FFFF}')
    };
    // (letters under many marks climb over the lines above: a few are enough for every language)
    let mut marks = 0;
    let kept: String = s
        .chars()
        .take(1000)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !hidden(*c))
        .filter(|c| {
            let mark = matches!(c, '\u{0300}'..='\u{036F}' | '\u{0483}'..='\u{0489}' | '\u{064B}'..='\u{065F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}');
            marks = if mark { marks + 1 } else { 0 };
            marks <= 2
        })
        .collect();
    let one = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= NAME {
        return one;
    }
    let cut: String = one.chars().take(NAME - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTES: &str = "default via 192.168.1.1 dev wlan0 proto dhcp src 192.168.1.23 metric 600\n172.17.0.0/16 dev docker0 proto kernel scope link src 172.17.0.1 linkdown\n192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.23 metric 600\n";

    fn net() -> Net {
        Net { range: "192.168.1.0/24".into(), device: "wlan0".into(), address: Some("192.168.1.23".into()), wifi: true, name: None }
    }

    fn rules(l: &[&str]) -> String {
        l.iter().map(|l| format!("### tuple ### {l}\n-A ufw-user-input …\n")).collect()
    }

    fn of(l: &[&str], a: App) -> Wall {
        judge(&rules(l), &net(), a.ports(), false)
    }

    #[test]
    fn what_ufw_lets_in() {
        use App::*;
        let ls = "allow any 53317 0.0.0.0/0 any 192.168.1.0/24 in comment=4c6f63616c53656e64";
        assert_eq!(of(&[ls], LocalSend), Wall::Open);
        assert_eq!(of(&[ls], KdeConnect), Wall::Closed);
        assert_eq!(of(&[], LocalSend), Wall::Closed);
        let (t, u) = ("allow tcp 1714:1764 0.0.0.0/0 any 192.168.1.0/24 in", "allow udp 1714:1764 0.0.0.0/0 any 192.168.1.0/24 KDEConnect - in");
        assert_eq!(of(&[t, u], KdeConnect), Wall::Open);
        assert_eq!(of(&[t], KdeConnect), Wall::Closed, "both protocols are needed");
        // a rule of the person's own: everything, or all of the home network
        assert_eq!(of(&["allow any 1714:1764 0.0.0.0/0 any 0.0.0.0/0 in"], KdeConnect), Wall::Open);
        assert_eq!(of(&["allow any any 0.0.0.0/0 any 192.168.0.0/16 in"], KdeConnect), Wall::Open);
        // one address of the network is not the network; a part of the ports is not all
        assert_eq!(of(&["allow any 53317 0.0.0.0/0 any 192.168.1.7 in"], LocalSend), Wall::Closed);
        assert_eq!(of(&["allow any 1714:1720 0.0.0.0/0 any 192.168.1.0/24 in"], KdeConnect), Wall::Closed);
        // the way out, and another network device
        assert_eq!(of(&["allow any 53317 0.0.0.0/0 any 192.168.1.0/24 out"], LocalSend), Wall::Closed);
        assert_eq!(of(&["allow any 53317 0.0.0.0/0 any 0.0.0.0/0 in_eth0"], LocalSend), Wall::Closed);
        assert_eq!(of(&["allow any 53317 0.0.0.0/0 any 0.0.0.0/0 in_wlan0"], LocalSend), Wall::Open);
    }

    #[test]
    fn the_first_rule_that_fits_decides() {
        let (no, yes) = ("deny any 1720 0.0.0.0/0 any 0.0.0.0/0 in", "allow any 1714:1764 0.0.0.0/0 any 192.168.1.0/24 in");
        assert_eq!(of(&[no, yes], App::KdeConnect), Wall::Closed);
        assert_eq!(of(&[yes, no], App::KdeConnect), Wall::Open);
        assert_eq!(of(&["reject tcp 53317 0.0.0.0/0 any 10.0.0.0/8 in", "allow any 53317 0.0.0.0/0 any 192.168.1.0/24 in"], App::LocalSend), Wall::Open, "that one is about another network");
        // everything is let in unless a rule says no
        assert_eq!(judge("", &net(), (53317, 53317), true), Wall::Open);
        assert_eq!(judge(&rules(&["deny udp 53317 0.0.0.0/0 any 0.0.0.0/0 in"]), &net(), (53317, 53317), true), Wall::Closed);
    }

    #[test]
    fn the_rule_of_the_network_before() {
        let old = "allow any 53317 0.0.0.0/0 any 10.0.0.0/24 in";
        assert_eq!(of(&[old], App::LocalSend), Wall::Moved("10.0.0.0/24".into()));
        assert_eq!(of(&[old, "allow any 53317 0.0.0.0/0 any 192.168.1.0/24 in"], App::LocalSend), Wall::Open);
        assert_eq!(of(&["allow any 80 0.0.0.0/0 any 10.0.0.0/24 in"], App::LocalSend), Wall::Closed);
    }

    #[test]
    fn a_whole_pc() {
        let d = crate::scratch::Scratch::new("phone");
        let put = |f: &str, t: &str| {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        let look = |routes: &str| read_from(&d, routes, |dev| (dev == "wlan0").then(|| "Home\\: 5G\n".into()));
        put("sys/class/net/wlan0/wireless/x", "");
        put("sys/class/net/wlan0/flags", "0x1003\n");
        let s = look(ROUTES);
        assert_eq!(s.net, Some(Net { name: Some("Home: 5G".into()), ..net() }));
        assert_eq!((s.wall(App::LocalSend), &s.vpn[..], s.localsend_runs, s.localsend_listens), (&Wall::Off, &[][..], false, false));
        // a VPN, one that is down, a virtual machine's
        put("sys/class/net/wg0/uevent", "DEVTYPE=wireguard\nINTERFACE=wg0\n");
        put("sys/class/net/wg0/flags", "0x10091\n");
        put("sys/class/net/tun1/tun_flags", "0x1001\n");
        put("sys/class/net/tun1/flags", "0x1090\n");
        put("sys/class/net/vnet0/tun_flags", "0x5002\n");
        put("sys/class/net/vnet0/flags", "0x1003\n");
        // LocalSend is open
        put("proc/4242/comm", "localsend_app\n");
        put("proc/net/tcp", "  sl  local_address rem_address   st\n   0: 0100007F:0277 00000000:0000 0A 0\n");
        put("proc/net/tcp6", "  sl  local_address rem_address   st\n   0: 00000000000000000000000000000000:D045 00000000000000000000000000000000:0000 0A 0\n");
        put("etc/ufw/ufw.conf", "ENABLED=yes\n");
        put("etc/ufw/user.rules", &rules(&["allow any 53317 0.0.0.0/0 any 192.168.1.0/24 in"]));
        let s = look(ROUTES);
        assert_eq!((&s.vpn[..], s.localsend_runs, s.localsend_listens), (&["wg0".to_string()][..], true, true));
        assert_eq!((s.wall(App::LocalSend), s.wall(App::KdeConnect)), (&Wall::Open, &Wall::Closed));
        assert_eq!(look("").wall(App::LocalSend), &Wall::NoNet);
        put("etc/default/ufw", "DEFAULT_INPUT_POLICY=\"ACCEPT\"\n");
        assert_eq!(look(ROUTES).wall(App::KdeConnect), &Wall::Open);
        // another firewall is in charge
        std::fs::create_dir_all(d.join("sys/fs/cgroup/system.slice/firewalld.service")).unwrap();
        assert_eq!(look(ROUTES).wall(App::KdeConnect), &Wall::Other("firewalld"));
    }

    #[test]
    fn the_ports_are_the_ones_the_tweak_opens() {
        let all = crate::tweaks::load().unwrap();
        let t = all.iter().find(|t| t.id == TWEAK).unwrap();
        for a in App::ALL {
            let open = t.actions.iter().any(|x| matches!(x, crate::tweaks::Action::UfwAllow { ports, proto, from, .. } if spans(ports) == [a.ports()] && proto == "any" && from == "lan"));
            assert!(open, "{a:?}");
        }
    }

    #[test]
    fn names_from_outside_are_only_names() {
        assert_eq!(clean_name("  Sara's\n phone\t"), "Sara's phone");
        assert_eq!(clean_name("هاتف سارة"), "هاتف سارة");
        assert_eq!(clean_name("a\u{202E}gpj.exe\u{2066}\u{200B}\u{1b}[31m"), "agpj.exe[31m");
        assert_eq!(clean_name("\u{200B}\u{3164} \u{FEFF}"), "");
        assert_eq!(clean_name(&["Z", &"\u{0301}".repeat(50), "!"].concat()), "Z\u{0301}\u{0301}!");
        let long = clean_name(&"x".repeat(5000));
        assert!(long.chars().count() == NAME && long.ends_with('…'));
    }
}
