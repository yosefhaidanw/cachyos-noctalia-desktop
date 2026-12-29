//! The person's other devices, as Tailscale knows them: name, address, there or not. It is only
//! asked (`tailscale status --json`, which every user of the PC may), never switched on or off:
//! that needs root or an operator, and signing in belongs to the browser.
//!
//! Names and addresses are the person's own: they are shown, and never written to a log or a report.
use crate::phone::clean_name;
use serde::Deserialize;
use std::collections::HashMap;
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Running,
    /// no account
    SignedOut,
    /// paused by the person
    Stopped,
    Starting,
    /// the account's owner has to let this PC in
    Waits,
    /// installed, and its service does not run
    Off,
    /// too slow, or an answer that cannot be read: nothing can be said
    Unclear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Windows,
    Mac,
    Linux,
    /// a phone or a tablet
    Hand,
    Other,
}

impl Kind {
    fn of(os: &str) -> Kind {
        match os.to_ascii_lowercase().as_str() {
            "windows" => Kind::Windows,
            "macos" => Kind::Mac,
            "linux" => Kind::Linux,
            "android" | "ios" | "ipados" => Kind::Hand,
            _ => Kind::Other,
        }
    }

    /// Can its screen be reached with RustDesk?
    pub fn desk(self) -> bool {
        matches!(self, Kind::Windows | Kind::Mac | Kind::Linux)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// what it calls itself; cleaned
    pub name: String,
    /// its name in Tailscale ("office-1"), where another device calls itself the same
    pub also: Option<String>,
    pub address: Ipv4Addr,
    pub kind: Kind,
    pub online: bool,
    /// when it was last seen (seconds since 1970), if it is not there
    pub seen: Option<i64>,
    /// all of this PC's internet goes through it
    pub exit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    /// this PC's own address
    pub me: Option<Ipv4Addr>,
    /// the others, those that are there first, then by name
    pub others: Vec<Device>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Raw {
    backend_state: String,
    #[serde(rename = "TailscaleIPs", default)]
    ips: Option<Vec<String>>,
    #[serde(default)]
    peer: Option<HashMap<String, Peer>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", default)]
#[derive(Default)]
struct Peer {
    host_name: String,
    #[serde(rename = "DNSName")]
    dns: String,
    #[serde(rename = "OS")]
    os: String,
    online: bool,
    last_seen: String,
    #[serde(rename = "TailscaleIPs")]
    ips: Option<Vec<String>>,
    exit_node: bool,
}

/// An address Tailscale gives to devices (100.64.0.0/10). Nothing else is ever handed to another
/// program as one.
pub fn is_address(a: Ipv4Addr) -> bool {
    a.octets()[0] == 100 && a.octets()[1] & 0xc0 == 64
}

fn first(ips: Option<&Vec<String>>) -> Option<Ipv4Addr> {
    ips?.iter().filter_map(|i| i.parse().ok()).find(|a| is_address(*a))
}

pub fn parse(json: &str) -> Option<Status> {
    let r: Raw = serde_json::from_str(json).ok()?;
    let state = match r.backend_state.as_str() {
        "Running" => State::Running,
        "Stopped" => State::Stopped,
        "Starting" => State::Starting,
        "NeedsMachineAuth" => State::Waits,
        _ => State::SignedOut,
    };
    if state != State::Running {
        // (what it still remembers of the others cannot be reached now)
        return Some(Status { state, me: None, others: vec![] });
    }
    let me = first(r.ips.as_ref());
    let mut v: Vec<(Device, String)> = r
        .peer
        .unwrap_or_default()
        .into_values()
        .filter_map(|p| {
            let address = first(p.ips.as_ref()).filter(|a| Some(*a) != me)?;
            let short = clean_name(p.dns.split('.').next().unwrap_or(""));
            let name = Some(clean_name(&p.host_name)).filter(|n| !n.is_empty()).unwrap_or_else(|| short.clone());
            let seen = if p.online { None } else { crate::times::iso(&p.last_seen).filter(|t| *t > 0) };
            Some((Device { name, also: None, address, kind: Kind::of(&p.os), online: p.online, seen, exit: p.exit_node }, short))
        })
        .collect();
    let names: Vec<String> = v.iter().map(|(d, _)| d.name.to_lowercase()).collect();
    for (d, short) in &mut v {
        if names.iter().filter(|n| **n == d.name.to_lowercase()).count() > 1 && !short.is_empty() {
            d.also = Some(short.clone());
        }
    }
    v.sort_by_cached_key(|(d, _)| (!d.online, d.name.to_lowercase(), d.address));
    Some(Status { state, me, others: v.into_iter().map(|x| x.0).collect() })
}

const WAIT: u64 = 3;

/// Ask now. None: not installed. Up to three seconds: not on the UI thread.
pub fn read() -> Option<Status> {
    if !crate::system::have("tailscale") {
        return None;
    }
    let since = std::time::Instant::now();
    let none = |state| Status { state, me: None, others: vec![] };
    Some(match crate::system::output("tailscale", &["status", "--json"], WAIT) {
        Some(t) => parse(&t).unwrap_or(none(State::Unclear)),
        None => none(if since.elapsed().as_secs() < WAIT { State::Off } else { State::Unclear }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(host: &str, dns: &str, os: &str, ip: &str, online: bool) -> serde_json::Value {
        serde_json::json!({"HostName": host, "DNSName": format!("{dns}.tail0000.ts.net."), "OS": os, "TailscaleIPs": [ip, "fd7a:115c:a1e0::9"], "Online": online, "LastSeen": "2026-12-28T20:00:00Z", "ExitNode": false})
    }

    fn status(peers: &[serde_json::Value]) -> Status {
        let m: serde_json::Map<String, serde_json::Value> = peers.iter().enumerate().map(|(i, p)| (i.to_string(), p.clone())).collect();
        parse(&serde_json::json!({"BackendState": "Running", "TailscaleIPs": ["100.64.0.1", "fd7a::1"], "Peer": m, "New": 1}).to_string()).unwrap()
    }

    #[test]
    fn two_pcs_of_one_name_can_be_told_apart() {
        let s = status(&[peer("OFFICE", "office", "windows", "100.64.0.2", true), peer("Office", "office-1", "windows", "100.64.0.5", true), peer("Lap", "lap", "macOS", "100.64.0.3", false)]);
        let v: Vec<_> = s.others.iter().map(|d| (d.name.as_str(), d.also.as_deref(), d.online)).collect();
        assert_eq!(v, [("OFFICE", Some("office"), true), ("Office", Some("office-1"), true), ("Lap", None, false)]);
        assert_eq!((s.others[0].seen, s.others[2].seen), (None, crate::times::iso("2026-12-28T20:00:00Z")));
        assert!(s.others[0].kind.desk() && s.others[2].kind == Kind::Mac);
    }

    #[test]
    fn only_addresses_of_tailscale_and_never_this_pcs_own() {
        let s = status(&[
            peer("me", "me", "linux", "100.64.0.1", true),
            peer("home", "home", "linux", "192.168.1.5", true),
            peer("bad", "bad", "linux", "--password", true),
            peer("near", "near", "linux", "100.128.0.1", true),
            peer("\u{202e}x\n", "y", "android", "100.127.255.254", true),
        ]);
        assert_eq!(s.others.len(), 1);
        assert_eq!((s.others[0].name.as_str(), s.others[0].kind), ("x", Kind::Hand));
        assert_eq!(s.me, Some(Ipv4Addr::new(100, 64, 0, 1)));
    }

    #[test]
    fn when_it_is_not_running() {
        let of = |j: &str| parse(j).map(|s| (s.state, s.others.len()));
        assert_eq!(of(r#"{"BackendState":"NeedsLogin","TailscaleIPs":null,"Peer":null}"#), Some((State::SignedOut, 0)));
        assert_eq!(of(r#"{"BackendState":"NoState"}"#), Some((State::SignedOut, 0)));
        assert_eq!(of(r#"{"BackendState":"Stopped","Peer":{"a":{"HostName":"x","TailscaleIPs":["100.64.0.2"]}}}"#), Some((State::Stopped, 0)));
        assert_eq!(of(r#"{"BackendState":"NeedsMachineAuth"}"#), Some((State::Waits, 0)));
        assert_eq!(of(r#"{"BackendState":"Running","Peer":null}"#), Some((State::Running, 0)));
        assert_eq!(of(r#"{"BackendState":"#), None);
    }
}
