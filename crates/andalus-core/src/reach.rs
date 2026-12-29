//! What on this PC waits for others to knock, and whether the firewall lets them. For the page
//! "Firewall": who can be reached, who waits but is kept out, and what to say when a friend cannot
//! join a game.
//!
//! `ss` names the program behind every socket by its control group, root's too, without a password;
//! ufw's rules are files everybody may read. Nothing is changed or sent from here.
//!
//! A verdict is about ufw only. Tailscale and Docker put rules of their own before ufw's: the page
//! says so, [`View::docker`] tells it when.
use crate::guard::{ufw_rules, Rule};
use crate::phone::{self, Net};
use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;

/// A program whose ports are known, and the setting that opens them for the home network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Known {
    KdeConnect,
    LocalSend,
    Steam,
    /// a Minecraft world or server on its usual port
    Minecraft,
    Sunshine,
}

/// first port, last port, TCP
type Span = (u16, u16, bool);

impl Known {
    pub const ALL: [Known; 5] = [Known::KdeConnect, Known::LocalSend, Known::Steam, Known::Minecraft, Known::Sunshine];

    /// The program's own name.
    pub fn name(self) -> &'static str {
        match self {
            Known::KdeConnect => "KDE Connect",
            Known::LocalSend => "LocalSend",
            Known::Steam => "Steam",
            Known::Minecraft => "Minecraft",
            Known::Sunshine => "Sunshine",
        }
    }

    /// The setting (data/tweaks/system.toml) that lets the home network in.
    pub fn setting(self) -> &'static str {
        match self {
            Known::KdeConnect => "firewall-kdeconnect",
            Known::LocalSend => "firewall-localsend",
            Known::Steam => "firewall-steam",
            Known::Minecraft => "firewall-minecraft",
            Known::Sunshine => "firewall-sunshine",
        }
    }

    /// The ports the setting opens. (Sunshine's 47990 is its settings page: it stays closed.)
    pub fn ports(self) -> &'static [Span] {
        match self {
            Known::KdeConnect => &[(1714, 1764, true), (1714, 1764, false)],
            Known::LocalSend => &[(53317, 53317, true), (53317, 53317, false)],
            Known::Steam => &[(27040, 27040, true), (27036, 27037, true), (27031, 27036, false)],
            Known::Minecraft => &[(MINECRAFT, MINECRAFT, true)],
            Known::Sunshine => &[(47984, 47984, true), (47989, 47989, true), (48010, 48010, true), (47998, 48000, false)],
        }
    }

    /// Whose socket is this? A port alone proves nothing, but Minecraft's: its server is only "java".
    fn of(id: &str, port: u16, tcp: bool) -> Option<Known> {
        let id = id.to_lowercase();
        Known::ALL.into_iter().find(|k| {
            let named = match k {
                Known::KdeConnect => id.contains("kdeconnect"),
                Known::LocalSend => id.contains("localsend"),
                Known::Steam => id == "steam" || id.ends_with(".steam"),
                Known::Minecraft => true,
                Known::Sunshine => id.contains("sunshine"),
            };
            named && k.ports().iter().any(|(a, b, t)| *t == tcp && (*a..=*b).contains(&port))
        })
    }
}

/// The port of a Minecraft server, and the one to type into "Open to LAN".
pub const MINECRAFT: u16 = 25565;

/// Programs that start Minecraft: what waits on another port of theirs is a world opened to the
/// network, whose port is a new one every time.
const LAUNCHERS: [&str; 6] = ["prismlauncher", "minecraft", "multimc", "atlauncher", "modrinth", "polymc"];

/// The PC's own housekeeping: it listens on every PC, and no person has to decide about it.
const HOUSE: [&str; 10] = ["systemd-resolved", "avahi-daemon", "NetworkManager", "systemd-networkd", "dhcpcd", "tailscaled", "chronyd", "systemd-timesyncd", "ntpd", "iwd"];
/// … and its ports: DHCP, the names of the neighbours, their services.
const HOUSE_PORTS: [u16; 5] = [68, 546, 1900, 5353, 5355];

/// How far a port can be reached from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    /// kept out
    Closed,
    /// kept out here; let in at another network this PC was on
    Elsewhere(String),
    Home,
    /// from anywhere: perhaps the internet too
    World,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    pub port: u16,
    pub tcp: bool,
    /// None: no verdict (no firewall, another one, or its rules cannot be read)
    pub reach: Option<Reach>,
}

/// A program that waits for others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Door {
    /// the id of its menu entry or its unit; empty: not known
    pub id: String,
    /// a service of the system
    pub system: bool,
    pub known: Option<Known>,
    /// Minecraft on a port that will be another one next time
    pub world: bool,
    pub ports: Vec<Port>,
}

impl Door {
    /// The farthest any of its ports can be reached from.
    pub fn reach(&self) -> Option<&Reach> {
        self.ports.iter().filter_map(|p| p.reach.as_ref()).max()
    }
}

/// A rule that lets somebody in, whoever made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Let {
    /// as ufw writes them: "25565", "1714:1764", "80,443", "any"
    pub ports: String,
    /// tcp, udp or any
    pub proto: String,
    pub from: String,
    pub world: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guard {
    On,
    Off,
    Other(&'static str),
    /// its files cannot be read
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub guard: Guard,
    pub net: Option<Net>,
    /// what a person may have to decide about
    pub doors: Vec<Door>,
    /// the PC's own housekeeping, and programs that only have a passing UDP port open
    pub quiet: Vec<Door>,
    pub lets: Vec<Let>,
    /// how far each program that has a setting may be reached from, whether it runs or not; empty: no
    /// verdict
    pub stands: Vec<(Known, Reach)>,
    /// Docker opens ports here: they go past ufw
    pub docker: bool,
}

impl View {
    /// How far this program may be reached from, whether it runs now or not.
    pub fn stands(&self, k: Known) -> Option<&Reach> {
        self.stands.iter().find(|s| s.0 == k).map(|s| &s.1)
    }

    /// The game a friend may want to join, if one waits: its port, and whether that port stays.
    pub fn game(&self) -> Option<(u16, bool)> {
        let port = |d: &Door| d.ports.iter().find(|p| p.tcp).map(|p| p.port);
        let of = |f: &dyn Fn(&Door) -> bool| self.doors.iter().filter(|d| f(d)).find_map(port);
        of(&|d| d.known == Some(Known::Minecraft)).map(|p| (p, true)).or_else(|| of(&|d| d.world).map(|p| (p, false)))
    }
}

// ------------------------------------------------------------------------------------ who listens

#[derive(Debug, Clone, PartialEq, Eq)]
struct Socket {
    port: u16,
    tcp: bool,
    /// reached by these addresses
    v4: bool,
    v6: bool,
    group: String,
}

/// A line of `ss -tulnH -e --cgroup`; None: nobody outside can reach it, or it is no such line.
fn socket(line: &str, net: Option<&Net>) -> Option<Socket> {
    let f: Vec<&str> = line.split_whitespace().collect();
    let tcp = match (*f.first()?, *f.get(1)?) {
        ("tcp", "LISTEN") => true,
        ("udp", "UNCONN") => false,
        _ => return None,
    };
    let (at, port) = f.get(4)?.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    let (at, dev) = at.split_once('%').map_or((at, None), |(a, d)| (a, Some(d)));
    // (bound to one device: loopback, a VPN's …)
    if dev.is_some_and(|d| net.is_none_or(|n| n.device != d)) {
        return None;
    }
    let (v4, v6) = match at.trim_matches(['[', ']']) {
        "*" => (true, true),
        a => match a.parse::<IpAddr>().ok()? {
            IpAddr::V4(a) => {
                let mine = net.and_then(|n| n.address.as_ref()).and_then(|m| m.parse::<Ipv4Addr>().ok()) == Some(a);
                (a.is_unspecified() || mine, false)
            }
            IpAddr::V6(a) => {
                let global = a.segments()[0] & 0xe000 == 0x2000;
                (false, a.is_unspecified() || global)
            }
        },
    };
    let group = f.iter().find_map(|w| w.strip_prefix("cgroup:")).unwrap_or("").to_string();
    (v4 || v6).then_some(Socket { port, tcp, v4, v6, group })
}

/// systemd writes other signs in a unit's name as "\x2d".
fn unescape(s: &str) -> String {
    let (mut out, mut rest) = (Vec::with_capacity(s.len()), s.as_bytes());
    while let Some((&c, tail)) = rest.split_first() {
        let code = tail.strip_prefix(b"x").and_then(|h| h.get(..2)).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match code.filter(|_| c == b'\\') {
            Some(b) => {
                out.push(b);
                rest = &tail[3..];
            }
            None => {
                out.push(c);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The program behind a control group: its id, and whether the system runs it. "docker" for a
/// container's.
fn who(group: &str) -> (String, bool) {
    let system = group.starts_with("/system.slice/");
    let unit = group.split('/').rev().find(|s| (s.ends_with(".service") || s.ends_with(".scope")) && !s.starts_with("user@") && !s.starts_with("session-"));
    let Some(unit) = unit else { return (String::new(), system) };
    let scope = unit.ends_with(".scope");
    let name = unescape(unit.trim_end_matches(".service").trim_end_matches(".scope"));
    if name == "docker" || scope && ["docker-", "libpod-", "crio-"].iter().any(|p| name.starts_with(p)) {
        return ("docker".into(), true);
    }
    let name = name.split('@').next().unwrap_or("");
    // "dbus-:1.2-org.kde.kdeconnect": started by the bus
    if let Some(n) = name.strip_prefix("dbus-").and_then(|n| n.split_once('-')).filter(|(a, _)| a.starts_with(':')) {
        return (phone::clean_name(n.1), false);
    }
    let Some(app) = name.strip_prefix("app-") else { return (phone::clean_name(name), system) };
    let app = ["flatpak-", "gnome-"].iter().find_map(|p| app.strip_prefix(p)).unwrap_or(app);
    // a scope ends with the number of its process
    let app = app.rsplit_once('-').filter(|(_, n)| scope && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map_or(app, |(a, _)| a);
    (phone::clean_name(app), false)
}

// ------------------------------------------------------------------------------------- the verdict

/// ufw's rules as read.
struct Rules<'a> {
    v4: Vec<Rule<'a>>,
    v6: Vec<Rule<'a>>,
    /// what no rule speaks of is let in
    all: bool,
}

/// Is this a range of addresses out in the internet (or everything)?
fn public(from: &str) -> bool {
    let ip = from.split('/').next().unwrap_or(from);
    match ip.parse::<IpAddr>() {
        _ if from == "any" => true,
        Ok(IpAddr::V4(a)) => !(a.is_private() || a.is_loopback() || a.is_link_local() || crate::tailscale::is_address(a)),
        // (fe80::/10 and fc00::/7 stay at home)
        Ok(IpAddr::V6(a)) => !(a.is_loopback() || a.segments()[0] & 0xffc0 == 0xfe80 || a.segments()[0] & 0xfe00 == 0xfc00),
        Err(_) => false,
    }
}

impl Rules<'_> {
    fn whole(from: &str) -> bool {
        from == "any" || from.ends_with("/0")
    }

    /// Does the first of the rules about this port and the whole world let it in?
    fn world(&self, rules: &[Rule], net: Option<&Net>, port: u16, proto: &str) -> bool {
        for r in rules.iter().filter(|r| net.is_none_or(|n| phone::here(r, n)) && (r.proto == proto || r.proto == "any")) {
            if !phone::spans(r.ports).iter().any(|(a, b)| (*a..=*b).contains(&port)) {
                continue;
            }
            if phone::allows(r) && public(r.from) {
                return true;
            }
            if !phone::allows(r) && Self::whole(r.from) {
                return false;
            }
        }
        self.all
    }

    fn reach(&self, net: Option<&Net>, s: &Socket) -> Reach {
        let proto = if s.tcp { "tcp" } else { "udp" };
        if s.v4 && self.world(&self.v4, net, s.port, proto) || s.v6 && self.world(&self.v6, net, s.port, proto) {
            return Reach::World;
        }
        let Some(net) = net.filter(|_| s.v4) else { return Reach::Closed };
        let want = (s.port, s.port);
        if phone::passes(&self.v4, net, want, proto, self.all) {
            return Reach::Home;
        }
        let old = self.v4.iter().find(|r| {
            phone::allows(r) && (r.proto == proto || r.proto == "any") && phone::spans(r.ports).iter().any(|(a, b)| (*a..=*b).contains(&s.port)) && crate::job::private_cidr(r.from) && !phone::meets(r.from, &net.range)
        });
        old.map_or(Reach::Closed, |r| Reach::Elsewhere(r.from.to_string()))
    }
}

/// Does ufw turn away the guests of a hotspot of this PC? They ask for an address before they have
/// one (UDP 67, from 0.0.0.0), and get none unless a rule lets that in. Seen with ufw 0.36 and
/// `NetworkManager`'s hotspot; false where it cannot be told.
pub fn turns_guests_away() -> bool {
    let root = phone::stand_in();
    let text = |f: &str| std::fs::read_to_string(root.as_deref().unwrap_or(Path::new("/")).join(f)).ok();
    match (text("etc/ufw/ufw.conf"), text("etc/ufw/user.rules")) {
        (Some(c), Some(r)) => c.lines().any(|l| l.trim() == "ENABLED=yes") && !phone::lets_all(root.as_deref().unwrap_or(Path::new("/"))) && !lets_guests(&r),
        _ => false,
    }
}

fn lets_guests(rules: &str) -> bool {
    let first = ufw_rules(rules).find(|r| ["udp", "any"].contains(&r.proto) && (Rules::whole(r.from) || r.from == "0.0.0.0") && phone::spans(r.ports).iter().any(|(a, b)| (*a..=*b).contains(&67)));
    first.is_some_and(|r| phone::allows(&r))
}

/// Look now. Starts `ss`, `ip` and `nmcli`: not on the UI thread.
pub fn read() -> View {
    let root = phone::stand_in();
    let net = phone::read().net;
    let ss = crate::system::output_c("ss", &["-tulnH", "-e", "--cgroup"], 5).unwrap_or_default();
    view(root.as_deref().unwrap_or(Path::new("/")), net, &ss)
}

fn view(root: &Path, net: Option<Net>, ss: &str) -> View {
    let text = |f: &str| std::fs::read_to_string(root.join(f));
    let (r4, r6) = (text("etc/ufw/user.rules"), text("etc/ufw/user6.rules"));
    let missing = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    let guard = match (phone::other_wall(root), text("etc/ufw/ufw.conf")) {
        (Some(o), _) => Guard::Other(o),
        (_, Ok(t)) if !t.lines().any(|l| l.trim() == "ENABLED=yes") => Guard::Off,
        (_, Err(e)) if missing(&e) => Guard::Off,
        (_, Err(_)) => Guard::Unknown,
        // (without the second file nothing is let in by the newer addresses)
        _ if r4.is_err() || r6.as_ref().is_err_and(|e| !missing(e)) => Guard::Unknown,
        _ => Guard::On,
    };
    let (r4, r6) = (r4.unwrap_or_default(), r6.unwrap_or_default());
    let rules = (guard == Guard::On).then(|| Rules { v4: ufw_rules(&r4).collect(), v6: ufw_rules(&r6).collect(), all: phone::lets_all(root) });

    // (the port that is hardest to reach decides: a program that is let in by half does not work)
    let stands = rules.iter().flat_map(|r| {
        let least = |k: Known| k.ports().iter().map(|(port, _, tcp)| r.reach(net.as_ref(), &Socket { port: *port, tcp: *tcp, v4: true, v6: true, group: String::new() })).min();
        Known::ALL.into_iter().filter_map(move |k| Some((k, least(k)?))).collect::<Vec<_>>()
    });
    let stands = stands.collect();
    let mut found: BTreeMap<(String, Option<Known>, bool), Door> = BTreeMap::new();
    for s in ss.lines().filter_map(|l| socket(l, net.as_ref())) {
        let (id, system) = who(&s.group);
        let known = Known::of(&id, s.port, s.tcp);
        let world = s.tcp && known.is_none() && LAUNCHERS.iter().any(|l| id.to_lowercase().contains(l));
        let reach = rules.as_ref().map(|r| r.reach(net.as_ref(), &s));
        let d = found.entry((id.clone(), known, world)).or_insert_with(|| Door { id, system, known, world, ports: vec![] });
        match d.ports.iter_mut().find(|p| (p.port, p.tcp) == (s.port, s.tcp)) {
            // (once for each kind of address)
            Some(p) => p.reach = p.reach.take().max(reach),
            None => d.ports.push(Port { port: s.port, tcp: s.tcp, reach }),
        }
    }
    for d in found.values_mut() {
        d.ports.sort_by_key(|p| (!p.tcp, p.port));
    }
    let house = |d: &Door| d.known.is_none() && (HOUSE.contains(&d.id.as_str()) || d.ports.iter().all(|p| !p.tcp || HOUSE_PORTS.contains(&p.port)));
    let docker = found.values().any(|d| d.id == "docker");
    let (quiet, doors) = found.into_values().partition(house);
    let lets = rules.iter().flat_map(|r| r.v4.iter().chain(&r.v6)).filter(|r| phone::allows(r)).map(|r| Let { ports: r.ports.into(), proto: r.proto.into(), from: r.from.into(), world: public(r.from) }).collect();
    View { guard, net, doors, quiet, lets, stands, docker }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net() -> Net {
        Net { range: "192.168.1.0/24".into(), device: "wlan0".into(), address: Some("192.168.1.23".into()), wifi: true, name: None }
    }

    const APP: &str = "/user.slice/user-1000.slice/user@1000.service/app.slice/";

    fn line(tcp: bool, at: &str, group: &str) -> String {
        format!("{} 0      4096   {at}  *:*    uid:1000 ino:1 sk:1 cgroup:{group} <-> cgroup:{group}\n", if tcp { "tcp   LISTEN" } else { "udp   UNCONN" })
    }

    fn tuple(l: &[&str]) -> String {
        l.iter().map(|l| format!("### tuple ### {l}\n-A ufw-user-input …\n")).collect()
    }

    fn look(rules: &[&str], rules6: &[&str], ss: &str) -> View {
        let d = crate::scratch::Scratch::new("reach");
        std::fs::create_dir_all(d.join("etc/ufw")).unwrap();
        std::fs::write(d.join("etc/ufw/ufw.conf"), "ENABLED=yes\n").unwrap();
        std::fs::write(d.join("etc/ufw/user.rules"), tuple(rules)).unwrap();
        std::fs::write(d.join("etc/ufw/user6.rules"), tuple(rules6)).unwrap();
        view(&d, Some(net()), ss)
    }

    #[test]
    fn a_hotspots_guests() {
        let lets = |r: &[&str]| lets_guests(&tuple(r));
        assert!(!lets(&[]));
        assert!(!lets(&["allow udp 67 0.0.0.0/0 any 10.42.0.0/24 in"]), "they have no address yet");
        assert!(lets(&["allow udp 67 0.0.0.0/0 any 0.0.0.0 in"]));
        assert!(lets(&["allow any 67 0.0.0.0/0 any 0.0.0.0/0 in"]));
        assert!(lets(&["allow any any 0.0.0.0/0 any 0.0.0.0/0 in_wlan0"]));
        assert!(!lets(&["deny udp 67 0.0.0.0/0 any 0.0.0.0/0 in", "allow udp 67 0.0.0.0/0 any 0.0.0.0/0 in"]));
        assert!(!lets(&["allow tcp 67 0.0.0.0/0 any 0.0.0.0/0 in"]));
    }

    #[test]
    fn the_program_behind_a_socket() {
        let app = |s: &str| who(&format!("{APP}{s}"));
        for (g, id) in [
            ("app-steam@1.service", "steam"),
            (r"app-dbus\x2d:1.2\x2dorg.kde.kdeconnect.slice/dbus-:1.2-org.kde.kdeconnect@1.service", "org.kde.kdeconnect"),
            ("app-org.prismlauncher.PrismLauncher@0a1b.service", "org.prismlauncher.PrismLauncher"),
            ("app-com.example.App.slice/app-com.example.App-12171.scope", "com.example.App"),
            ("app-flatpak-org.x.Y-77.scope", "org.x.Y"),
            (r"app-my\x2dtool@1.service", "my-tool"),
            (r"app-odd\x2@1.service", r"odd\x2"),
            ("sunshine.service", "sunshine"),
        ] {
            assert_eq!(app(g), (id.to_string(), false), "{g}");
        }
        assert_eq!(who("/system.slice/sshd.service"), ("sshd".into(), true));
        assert_eq!(who("/system.slice/docker-0af.scope").0, "docker");
        // a program started in a terminal of the login itself, and none at all
        assert_eq!(who("/user.slice/user-1000.slice/session-2.scope"), (String::new(), false));
        assert_eq!(who(""), (String::new(), false));
    }

    #[test]
    fn only_what_others_can_reach() {
        let n = net();
        let at = |a: &str| socket(&line(true, a, "/x"), Some(&n)).map(|s| (s.port, s.v4, s.v6));
        assert_eq!(at("*:1716"), Some((1716, true, true)));
        assert_eq!(at("0.0.0.0:22"), Some((22, true, false)));
        assert_eq!(at("[::]:22"), Some((22, false, true)));
        assert_eq!(at("192.168.1.23:80"), Some((80, true, false)));
        assert_eq!(at("0.0.0.0%wlan0:80"), Some((80, true, false)));
        for a in ["127.0.0.1:631", "127.0.0.53%lo:53", "[::1]:631", "172.17.0.1:80", "0.0.0.0%tailscale0:443", "[fe80::1]%wlan0:546", "*:*", "garbage"] {
            assert_eq!(at(a), None, "{a}");
        }
        for l in ["", "garbage", "tcp LISTEN", "tcp ESTAB 0 0 *:1 *:*", "udp UNCONN 0 0 *:99999 *:*"] {
            assert_eq!(socket(l, Some(&n)), None, "{l}");
        }
    }

    #[test]
    fn how_far_a_port_can_be_reached_from() {
        let of = |r4: &[&str], r6: &[&str], at: &str| look(r4, r6, &line(true, at, &format!("{APP}app-x@1.service"))).doors[0].reach().cloned().unwrap();
        let home = "allow tcp 22 0.0.0.0/0 any 192.168.1.0/24 in";
        assert_eq!(of(&[], &[], "*:22"), Reach::Closed);
        assert_eq!(of(&[home], &[], "*:22"), Reach::Home);
        assert_eq!(of(&["allow udp 22 0.0.0.0/0 any 192.168.1.0/24 in"], &[], "*:22"), Reach::Closed);
        assert_eq!(of(&["allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 in"], &[], "*:22"), Reach::World);
        assert_eq!(of(&["deny tcp 22 0.0.0.0/0 any 0.0.0.0/0 in", "allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 in"], &[], "*:22"), Reach::Closed);
        assert_eq!(of(&["allow tcp 22 0.0.0.0/0 any 10.0.0.0/24 in"], &[], "*:22"), Reach::Elsewhere("10.0.0.0/24".into()));
        // open only by the newer addresses, and only where the program listens on them
        let six = "allow tcp 22 ::/0 any ::/0 in";
        assert_eq!(of(&[home], &[six], "*:22"), Reach::World);
        assert_eq!(of(&[home], &[six], "0.0.0.0:22"), Reach::Home);
        assert_eq!(of(&[], &["allow tcp 22 ::/0 any fe80::/10 in"], "*:22"), Reach::Closed);
    }

    #[test]
    fn a_program_that_does_not_run_has_a_verdict_too() {
        let of = |r4: &[&str], k| look(r4, &[], "").stands(k).cloned();
        let any = |from: &str| [format!("allow tcp 53317 0.0.0.0/0 any {from} in"), format!("allow udp 53317 0.0.0.0/0 any {from} in")];
        let (home, old) = (any("192.168.1.0/24"), any("10.0.0.0/24"));
        assert_eq!(of(&[], Known::LocalSend), Some(Reach::Closed));
        assert_eq!(of(&[&home[0], &home[1]], Known::LocalSend), Some(Reach::Home));
        assert_eq!(of(&[&home[0]], Known::LocalSend), Some(Reach::Closed), "by half is not in");
        assert_eq!(of(&[&old[0], &old[1]], Known::LocalSend), Some(Reach::Elsewhere("10.0.0.0/24".into())), "it was another network");
        assert_eq!(of(&[&home[0], &home[1]], Known::Steam), Some(Reach::Closed));
    }

    #[test]
    fn a_minecraft_world() {
        let mc = |port: u16| line(true, &format!("*:{port}"), &format!("{APP}app-org.prismlauncher.PrismLauncher@1.service"));
        let v = look(&[], &[], &mc(25565));
        assert_eq!((v.doors[0].known, v.game()), (Some(Known::Minecraft), Some((25565, true))));
        let v = look(&[], &[], &mc(51234));
        assert_eq!((v.doors[0].known, v.doors[0].world, v.game()), (None, true, Some((51234, false))));
        // a server from a terminal is only a port
        let v = look(&[], &[], &line(true, "*:25565", "/user.slice/user-1000.slice/session-2.scope"));
        assert_eq!((v.doors[0].known, v.doors[0].id.as_str()), (Some(Known::Minecraft), ""));
        assert_eq!(look(&[], &[], "").game(), None, "nothing to say about friends");
    }

    #[test]
    fn the_settings_open_these_ports_for_the_home_network() {
        let all = crate::tweaks::load().unwrap();
        for k in Known::ALL {
            let t = all.iter().find(|t| t.id == k.setting()).unwrap();
            let mut open: Vec<Span> = vec![];
            for a in &t.actions {
                let crate::tweaks::Action::UfwAllow { ports, proto, from, .. } = a else { panic!("{k:?}: only openings") };
                assert_eq!(from, "lan", "{k:?}");
                let s = phone::spans(ports)[0];
                open.extend([true, false].into_iter().filter(|t| proto == "any" || (proto == "tcp") == *t).map(|t| (s.0, s.1, t)));
            }
            assert_eq!(open, k.ports(), "{k:?}");
            assert!(!open.iter().any(|(a, b, _)| (*a..=*b).contains(&47990)), "Sunshine's settings page");
        }
    }

    #[test]
    fn housekeeping_is_not_a_question() {
        let app = |n: &str| format!("{APP}app-{n}@1.service");
        let ss = [
            line(false, "0.0.0.0:5355", "/system.slice/systemd-resolved.service"),
            line(false, "0.0.0.0:41641", "/system.slice/tailscaled.service"),
            line(false, "*:51000", &app("browser")),
            line(true, "0.0.0.0:27036", &app("steam")),
            line(false, "0.0.0.0:27036", &app("steam")),
            line(true, "0.0.0.0:30000", &app("steam")),
            line(true, "0.0.0.0:47990", &app("sunshine")),
            line(true, "0.0.0.0:47989", &app("sunshine")),
            line(true, "0.0.0.0:8080", "/system.slice/docker.service"),
        ]
        .concat();
        let v = look(&[], &[], &ss);
        let ids = |v: &[Door]| v.iter().map(|d| (d.id.clone(), d.known, d.ports.len())).collect::<Vec<_>>();
        let s = |x: &str| x.to_string();
        assert_eq!(ids(&v.doors), [(s("docker"), None, 1), (s("steam"), None, 1), (s("steam"), Some(Known::Steam), 2), (s("sunshine"), None, 1), (s("sunshine"), Some(Known::Sunshine), 1)]);
        assert_eq!(v.quiet.len(), 3);
        assert!(v.docker);
    }

    #[test]
    fn without_ufw_there_is_no_verdict() {
        let d = crate::scratch::Scratch::new("reach-off");
        let ss = line(true, "*:22", "/system.slice/sshd.service");
        let v = view(&d, None, &ss);
        assert_eq!((v.guard, v.doors[0].reach()), (Guard::Off, None));
        std::fs::create_dir_all(d.join("sys/fs/cgroup/system.slice/firewalld.service")).unwrap();
        assert_eq!(view(&d, None, &ss).guard, Guard::Other("firewalld"));
    }

    /// With stand-ins for `ss` and `tailscale` first in the PATH, and `ANDALUS_PHONE_ROOT`.
    #[test]
    #[ignore = "needs stand-ins for ss and tailscale"]
    fn on_a_stand_in() {
        assert!(std::env::var_os("FAKE_LOG").is_some() && std::env::var_os("ANDALUS_PHONE_ROOT").is_some());
        let v = read();
        let doors: Vec<String> = v.doors.iter().map(|d| format!("{}{}={:?}", d.id, d.known.map_or(String::new(), |k| format!("/{k:?}")), d.reach())).collect();
        let t = crate::tailscale::read().map(|t| (t.state, t.others.iter().map(|d| (d.name.clone(), d.also.clone(), d.online, d.exit)).collect::<Vec<_>>()));
        println!("SAID guard {:?} game {:?} docker {} quiet {} doors {doors:?} tailscale {t:?}", v.guard, v.game(), v.docker, v.quiet.len());
    }
}
