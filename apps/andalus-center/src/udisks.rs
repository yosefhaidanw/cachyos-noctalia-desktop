//! Opening a Windows disk for reading, through udisks (the same service the file manager uses).
//! See `andalus_core::windisk` for the rule: never written to, never repaired, never forced.
use andalus_core::windisk::{self, Disk, Kind};
use gtk::{gio, glib};

const NAME: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2/Manager";
/// The person may be typing the system's password.
const PATIENT: i32 = 5 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// udisks does not answer
    Missing,
    /// the password was not given, or it is not allowed here
    NotAllowed,
    /// it is another disk now, or it is open meanwhile
    Changed,
    /// the system's own list (/etc/fstab) would open it for writing
    Listed,
    /// it was not read-only and was closed again at once
    Writable,
    Other(String),
}

fn failed(e: &glib::Error) -> Fail {
    let m = e.message();
    if m.contains("NotAuthorized") {
        Fail::NotAllowed
    } else if e.matches(gio::DBusError::ServiceUnknown) || e.matches(gio::DBusError::NameHasNoOwner) || e.is::<gio::IOErrorEnum>() {
        Fail::Missing
    } else {
        // ("GDBus.Error:org.freedesktop.UDisks2.Error.Failed: …")
        Fail::Other(m.rsplit_once("Error.Failed: ").map_or(m, |x| x.1).chars().take(300).collect())
    }
}

async fn call(bus: &gio::DBusConnection, path: &str, iface: &str, method: &str, args: glib::Variant, ask: bool) -> Result<glib::Variant, Fail> {
    let (flags, wait) = if ask { (gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION, PATIENT) } else { (gio::DBusCallFlags::NONE, 20_000) };
    bus.call_future(Some(NAME), path, iface, method, Some(&args), None, flags, wait).await.map_err(|e| failed(&e))
}

fn none() -> glib::Variant {
    glib::VariantDict::new(None).end()
}

async fn bus() -> Result<gio::DBusConnection, Fail> {
    // (pictures and tests have disks that are not real: never ask the real service about them)
    if windisk::fake().is_some() && std::env::var_os("DBUS_SYSTEM_BUS_ADDRESS").is_none() {
        return Err(Fail::Missing);
    }
    gio::bus_get_future(gio::BusType::System).await.map_err(|_| Fail::Missing)
}

/// udisks' name for a device.
async fn object(bus: &gio::DBusConnection, dev: &str) -> Result<String, Fail> {
    let d = glib::VariantDict::new(None);
    d.insert("path", dev);
    let r = call(bus, ROOT, "org.freedesktop.UDisks2.Manager", "ResolveDevice", glib::Variant::tuple_from_iter([d.end(), none()]), false).await?;
    let list = r.try_child_value(0).ok_or(Fail::Changed)?;
    // (exactly one, or it is not clear which is meant)
    match (list.n_children(), list.try_child_value(0)) {
        (1, Some(o)) => o.str().map(str::to_string).ok_or(Fail::Changed),
        _ => Err(Fail::Changed),
    }
}

async fn property(bus: &gio::DBusConnection, obj: &str, iface: &str, name: &str) -> Result<glib::Variant, Fail> {
    let r = call(bus, obj, "org.freedesktop.DBus.Properties", "Get", (format!("{NAME}.{iface}"), name).to_variant(), false).await?;
    r.try_child_value(0).and_then(|v| v.as_variant()).ok_or(Fail::Changed)
}

/// Does the system's own list name this disk without "ro"? udisks then takes the options from
/// there and not ours. (`Configuration` is a(sa{sv}), with ("fstab", {"opts": ay, …}).)
fn listed_for_writing(conf: &glib::Variant) -> bool {
    conf.iter().any(|e| {
        let kind = e.try_child_value(0);
        if kind.as_ref().and_then(|k| k.str()) != Some("fstab") {
            return false;
        }
        let opts = e.try_child_value(1).and_then(|d| glib::VariantDict::new(Some(&d)).lookup_value("opts", None));
        let opts: Vec<u8> = opts.and_then(|o| o.get::<Vec<u8>>()).unwrap_or_default();
        !String::from_utf8_lossy(&opts).trim_end_matches('\0').split(',').any(|o| o == "ro")
    })
}

/// Open the disk read-only; where it is then.
pub async fn open(d: &Disk) -> Result<String, Fail> {
    if d.kind != Kind::Ntfs {
        return Err(Fail::Changed);
    }
    let bus = bus().await?;
    let obj = object(&bus, &d.path).await?;
    // still the disk that was shown?
    let is = |v: glib::Variant, s: &str| v.str().is_some_and(|x| x.eq_ignore_ascii_case(s));
    if d.uuid.is_empty() || !is(property(&bus, &obj, "Block", "IdUUID").await?, &d.uuid) || !is(property(&bus, &obj, "Block", "IdType").await?, "ntfs") {
        return Err(Fail::Changed);
    }
    if listed_for_writing(&property(&bus, &obj, "Block", "Configuration").await?) {
        return Err(Fail::Listed);
    }
    if property(&bus, &obj, "Filesystem", "MountPoints").await?.n_children() > 0 {
        return Err(Fail::Changed);
    }
    let o = glib::VariantDict::new(None);
    o.insert("options", windisk::OPTIONS);
    let r = call(&bus, &obj, "org.freedesktop.UDisks2.Filesystem", "Mount", glib::Variant::tuple_from_iter([o.end()]), true).await?;
    let at = r.try_child_value(0).and_then(|s| s.str().map(str::to_string)).ok_or(Fail::Changed)?;
    // what was asked for is not enough: the kernel says how it is
    if windisk::read_only(&at) != Some(true) {
        let _ = call(&bus, &obj, "org.freedesktop.UDisks2.Filesystem", "Unmount", glib::Variant::tuple_from_iter([none()]), true).await;
        return Err(Fail::Writable);
    }
    Ok(at)
}

/// Close a disk again that was opened here (never by force).
pub async fn close(d: &Disk) -> Result<(), Fail> {
    let bus = bus().await?;
    let obj = object(&bus, &d.path).await?;
    call(&bus, &obj, "org.freedesktop.UDisks2.Filesystem", "Unmount", glib::Variant::tuple_from_iter([none()]), true).await.map(|_| ())
}

use glib::variant::ToVariant;

#[cfg(test)]
mod tests {
    use super::*;

    fn conf(kind: &str, opts: &str) -> glib::Variant {
        let d = glib::VariantDict::new(None);
        let mut b = opts.as_bytes().to_vec();
        b.push(0);
        d.insert_value("opts", &b.to_variant());
        let e = glib::Variant::tuple_from_iter([kind.to_variant(), d.end()]);
        glib::Variant::array_from_iter_with_type(e.clone().type_(), [e])
    }

    #[test]
    fn a_disk_the_system_opens_for_writing_is_left_alone() {
        assert!(listed_for_writing(&conf("fstab", "defaults,uid=1000")));
        assert!(listed_for_writing(&conf("fstab", "rw,errors=remount-ro")));
        assert!(!listed_for_writing(&conf("fstab", "noauto,ro")));
        assert!(!listed_for_writing(&conf("crypttab", "")));
    }
}
