//! What the disks say about themselves (SMART), through udisks: it answers everybody, without a
//! password. Read only, from what udisks has noted already: no disk is asked, woken or tested, and
//! the service is not started when it does not run.
use andalus_core::health::Reports;
use andalus_core::live::{self, Values};
use gtk::{gio, glib, prelude::*};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const NAME: &str = "org.freedesktop.UDisks2";
/// udisks itself looks every ten minutes.
const EVERY: Duration = Duration::from_secs(600);

#[derive(Default)]
struct Kept {
    reports: Reports,
    /// how long each has been in use
    hours: BTreeMap<String, u64>,
    asked: Option<Instant>,
}

thread_local!(static KEPT: RefCell<Kept> = RefCell::default());

/// What is known now. Asks again now and then, off to the side; the next call has the answer.
pub fn reports(v: &Values) -> Reports {
    // pictures and tests: ANDALUS_CENTER_SMART=ok|fault stands in for the disks' answers
    if let Ok(f) = std::env::var("ANDALUS_CENTER_SMART") {
        return v.disks.iter().map(|d| (d.dev.clone(), f == "fault" && d.system)).collect();
    }
    let due = KEPT.with(|k| k.borrow().asked.is_none_or(|t| t.elapsed() > EVERY));
    // (a made-up machine has no disks that could be asked)
    if due && !v.disks.is_empty() && live::root() == std::path::Path::new("/") {
        KEPT.with(|k| k.borrow_mut().asked = Some(Instant::now()));
        let devs: Vec<String> = v.disks.iter().map(|d| d.dev.clone()).collect();
        glib::spawn_future_local(async move {
            let (mut r, mut h) = (Reports::new(), BTreeMap::new());
            for d in devs {
                if let Some((bad, hours)) = ask(&d).await {
                    h.extend(hours.map(|n| (d.clone(), n)));
                    r.insert(d, bad);
                }
            }
            KEPT.with(|k| {
                let mut k = k.borrow_mut();
                (k.reports, k.hours) = (r, h);
            });
        });
    }
    KEPT.with(|k| k.borrow().reports.clone())
}

/// The hours a disk has been in use, when it says so ([`reports`] asks).
pub fn hours(dev: &str) -> Option<u64> {
    if std::env::var_os("ANDALUS_CENTER_SMART").is_some() {
        return Some(4210);
    }
    KEPT.with(|k| k.borrow().hours.get(dev).copied())
}

async fn ask(dev: &str) -> Option<(bool, Option<u64>)> {
    let bus = gio::bus_get_future(gio::BusType::System).await.ok()?;
    let all = |path: String, iface: &'static str| {
        let bus = bus.clone();
        async move {
            let r = bus.call_future(Some(NAME), &path, "org.freedesktop.DBus.Properties", "GetAll", Some(&(format!("{NAME}.{iface}"),).to_variant()), None, gio::DBusCallFlags::NO_AUTO_START, 3000).await.ok()?;
            Some(glib::VariantDict::new(Some(&r.try_child_value(0)?)))
        }
    };
    // (udisks writes other characters than letters and digits another way; a disk's name has none)
    let name = Some(dev).filter(|d| d.chars().all(|c| c.is_ascii_alphanumeric()))?;
    let drive = all(format!("/org/freedesktop/UDisks2/block_devices/{name}"), "Block").await?.lookup_value("Drive", None)?.str()?.to_string();
    if let Some(d) = all(drive.clone(), "NVMe.Controller").await {
        if let Some(a) = nvme(&d) {
            return Some((a, d.lookup::<u64>("SmartPowerOnHours").ok().flatten().filter(|n| *n > 0)));
        }
    }
    let d = all(drive, "Drive.Ata").await?;
    Some((ata(&d)?, d.lookup::<u64>("SmartPowerOnSeconds").ok().flatten().map(|s| s / 3600).filter(|n| *n > 0)))
}

/// Updated 0: it was never read.
fn read(d: &glib::VariantDict) -> bool {
    d.lookup::<u64>("SmartUpdated").ok().flatten().is_some_and(|t| t > 0)
}

fn nvme(d: &glib::VariantDict) -> Option<bool> {
    d.lookup::<Vec<String>>("SmartCriticalWarning").ok().flatten().filter(|_| read(d)).map(|w| !w.is_empty())
}

fn ata(d: &glib::VariantDict) -> Option<bool> {
    let on = d.lookup::<bool>("SmartEnabled").ok().flatten() == Some(true);
    d.lookup::<bool>("SmartFailing").ok().flatten().filter(|_| on && read(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_is_not_healthy() {
        let d = |updated: u64, w: &[&str]| {
            let d = glib::VariantDict::new(None);
            d.insert("SmartUpdated", updated);
            d.insert("SmartCriticalWarning", w.iter().map(|s| s.to_string()).collect::<Vec<_>>());
            d
        };
        assert_eq!(nvme(&d(0, &[])), None);
        assert_eq!(nvme(&d(9, &[])), Some(false));
        assert_eq!(nvme(&d(9, &["spare"])), Some(true));
        assert_eq!(nvme(&glib::VariantDict::new(None)), None);
        let a = |on: bool, bad: bool| {
            let d = glib::VariantDict::new(None);
            d.insert("SmartUpdated", 9u64);
            d.insert("SmartEnabled", on);
            d.insert("SmartFailing", bad);
            d
        };
        assert_eq!([ata(&a(true, false)), ata(&a(true, true)), ata(&a(false, false))], [Some(false), Some(true), None]);
    }
}
