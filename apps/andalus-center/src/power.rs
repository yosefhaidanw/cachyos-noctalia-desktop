//! The PC's own power modes (power-profiles-daemon, or tuned's stand-in for it): quiet, balanced,
//! performance. The desktop's battery menu sets the same thing. Only the modes the service offers
//! are shown; when it does not run, none are, and it is never started or replaced from here.
use crate::i18n::tr;
use crate::studio::Studio;
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

const NAME: &str = "org.freedesktop.UPower.PowerProfiles";
const PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

/// The service's names, from quiet to fast.
pub(crate) const MODES: [(&str, &str); 3] = [("power-saver", "mode.quiet"), ("balanced", "mode.balanced"), ("performance", "mode.fast")];

/// Who keeps the mode where it is for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// a game: through GameMode, or our own "full power while a game runs"
    Game,
    /// another app (a video call, a system update)
    App,
}

/// `who`: the names the holders gave themselves.
fn hold_of(who: &[String]) -> Option<Hold> {
    let game = |w: &String| ["gamemode", "game", "steam"].iter().any(|g| w.to_lowercase().contains(g));
    (!who.is_empty()).then(|| if who.iter().any(game) { Hold::Game } else { Hold::App })
}

/// Told about every change; false = what it shows is gone, forget it.
type Changed = Box<dyn Fn(&Power) -> bool>;

/// What the service says now; one for the whole window.
pub struct Power {
    proxy: RefCell<Option<gio::DBusProxy>>,
    offered: RefCell<Vec<&'static str>>,
    active: RefCell<String>,
    held: Cell<Option<Hold>>,
    fake: bool,
    watchers: RefCell<Vec<Changed>>,
}

impl Power {
    pub fn new() -> Rc<Power> {
        // screenshots: ANDALUS_CENTER_POWER=<mode> stands in for the service
        // (<mode>:game or <mode>:app: held by one)
        let fake = std::env::var("ANDALUS_CENTER_POWER").ok().filter(|v| !v.is_empty());
        let (fake, held) = match fake.as_deref().and_then(|f| f.split_once(':')) {
            Some((m, who)) => (Some(m.to_string()), hold_of(&[who.to_string()])),
            None => (fake, None),
        };
        let p = Rc::new(Power {
            proxy: RefCell::new(None),
            offered: RefCell::new(if fake.is_some() { MODES.iter().map(|m| m.0).collect() } else { vec![] }),
            active: RefCell::new(fake.clone().unwrap_or_default()),
            held: Cell::new(held),
            fake: fake.is_some(),
            watchers: RefCell::new(vec![]),
        });
        if !p.fake {
            let w = Rc::downgrade(&p);
            glib::spawn_future_local(async move {
                // the "do not start it" flag: a service somebody switched off stays off
                let r = gio::DBusProxy::for_bus_future(gio::BusType::System, gio::DBusProxyFlags::DO_NOT_AUTO_START, None, NAME, PATH, NAME).await;
                if let (Some(p), Ok(proxy)) = (w.upgrade(), r) {
                    for signal in ["g-properties-changed", "notify::g-name-owner"] {
                        let w = Rc::downgrade(&p);
                        proxy.connect_local(signal, false, move |_| {
                            if let Some(p) = w.upgrade() {
                                p.read();
                            }
                            None
                        });
                    }
                    p.proxy.replace(Some(proxy));
                    p.read();
                }
            });
        }
        p
    }

    fn read(&self) {
        {
            let proxy = self.proxy.borrow();
            let Some(p) = proxy.as_ref() else { return };
            let alive = p.g_name_owner().is_some();
            let listed: Vec<String> = p
                .cached_property("Profiles")
                .map(|v| v.iter().filter_map(|d| glib::VariantDict::new(Some(&d)).lookup::<String>("Profile").ok().flatten()).collect())
                .unwrap_or_default();
            self.offered.replace(if alive { MODES.iter().map(|m| m.0).filter(|m| listed.iter().any(|l| l == m)).collect() } else { vec![] });
            self.active.replace(p.cached_property("ActiveProfile").and_then(|v| v.get::<String>()).unwrap_or_default());
            let who = p.cached_property("ActiveProfileHolds").map_or_else(Vec::new, |v| v.iter().map(|h| glib::VariantDict::new(Some(&h)).lookup::<String>("ApplicationId").ok().flatten().unwrap_or_default()).collect::<Vec<_>>());
            self.held.set(hold_of(&who));
        }
        self.tell();
    }

    fn tell(&self) {
        let mut v = self.watchers.take();
        v.retain(|f| f(self));
        // (one of them may have added another meanwhile)
        v.append(&mut self.watchers.borrow_mut());
        self.watchers.replace(v);
    }

    /// Call `f` now and after every change, as long as it returns true. It must hold its widgets
    /// weakly.
    pub fn watch(&self, f: impl Fn(&Power) -> bool + 'static) {
        self.watchers.borrow_mut().push(Box::new(f));
        self.tell();
    }

    pub fn active(&self) -> String {
        self.active.borrow().clone()
    }

    /// The mode in words; empty while there is nothing to choose from.
    pub fn name(&self) -> &'static str {
        let active = self.active.borrow();
        MODES.iter().find(|m| m.0 == active.as_str() && self.offered.borrow().len() > 1).map_or("", |m| tr(m.1))
    }

    /// Somebody holds the mode; choosing one ends that.
    pub fn hold(&self) -> Option<Hold> {
        self.held.get()
    }

    pub fn offers(&self, mode: &str) -> bool {
        self.offered.borrow().contains(&mode)
    }

    /// Ask for a mode; what the service then reports is what the window shows.
    pub fn set(self: &Rc<Self>, st: &Rc<Studio>, mode: &'static str) {
        if self.fake {
            self.active.replace(mode.to_string());
            self.held.set(None);
            self.tell();
            return;
        }
        let Some(p) = self.proxy.borrow().clone() else { return };
        if !self.offers(mode) || *self.active.borrow() == mode {
            return;
        }
        let (st, me) = (st.clone(), self.clone());
        glib::spawn_future_local(async move {
            // (interface, property, the value in a variant)
            let args = glib::Variant::tuple_from_iter([NAME.to_variant(), "ActiveProfile".to_variant(), glib::Variant::from_variant(&mode.to_variant())]);
            if let Err(e) = p.call_future("org.freedesktop.DBus.Properties.Set", Some(&args), gio::DBusCallFlags::NO_AUTO_START, 5000).await {
                eprintln!("andalus-center: power mode: {e}");
                st.toast(tr("mode.failed"));
                me.tell();
            }
        });
    }

    /// The switch, a room of the home page: a row per mode with what it means, side by
    /// side and names only in a small window. Hidden while there is nothing to choose.
    #[allow(dead_code)] // the segments of mode.rs take its place
    pub fn room(self: &Rc<Self>, st: &Rc<Studio>) -> gtk::Box {
        let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
        room.add_css_class("room");
        let h = crate::widgets::label(tr("home.run"), &["room-h"]);
        h.set_accessible_role(gtk::AccessibleRole::Heading);
        room.append(&h);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.add_css_class("run");
        list.set_vexpand(true);
        list.set_homogeneous(true);
        list.set_accessible_role(gtk::AccessibleRole::RadioGroup);
        list.update_property(&[gtk::accessible::Property::Label(tr("mode.title"))]);
        room.append(&list);
        let mut buttons: Vec<(&'static str, glib::WeakRef<gtk::ToggleButton>)> = vec![];
        for (i, (id, key)) in MODES.iter().enumerate() {
            let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            inner.append(&bars(i + 1));
            let t = gtk::Box::new(gtk::Orientation::Vertical, 0);
            t.set_valign(gtk::Align::Center);
            t.set_hexpand(true);
            t.append(&crate::widgets::label(tr(key), &["run-name"]));
            let what = tr(["mode.quiet_d", "mode.balanced_d", "mode.fast_d"][i]);
            t.append(&crate::widgets::label(what, &["run-what"]));
            inner.append(&t);
            let tick = crate::glyph::Glyph::new("check", 20);
            tick.add_css_class("run-tick");
            inner.append(&tick);
            let b = gtk::ToggleButton::builder().child(&inner).build();
            b.add_css_class("run-row");
            b.update_property(&[gtk::accessible::Property::Label(tr(key)), gtk::accessible::Property::Description(what)]);
            if let Some(first) = buttons.first().and_then(|(_, f)| f.upgrade()) {
                b.set_group(Some(&first));
            }
            let (me, w): (Weak<Power>, Weak<Studio>) = (Rc::downgrade(self), Rc::downgrade(st));
            b.connect_clicked(move |_| {
                if let (Some(me), Some(st)) = (me.upgrade(), w.upgrade()) {
                    me.set(&st, id);
                }
            });
            list.append(&b);
            buttons.push((id, b.downgrade()));
        }
        let l = list.downgrade();
        crate::theme::follow(&list, move |w| {
            if let Some(l) = l.upgrade() {
                l.set_orientation(if w == crate::theme::Width::Small { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical });
            }
        });
        let rw = room.downgrade();
        self.watch(move |me| {
            let Some(room) = rw.upgrade() else { return false };
            let active = me.active();
            for (id, t) in &buttons {
                let Some(t) = t.upgrade() else { continue };
                t.set_visible(me.offers(id));
                t.set_active(*id == active.as_str());
            }
            room.set_visible(me.offered.borrow().len() > 1);
            room.set_tooltip_text(if me.held.get().is_some() { Some(tr("mode.held")) } else { None });
            true
        });
        room
    }
}

/// Three bars, `n` of them full.
#[allow(dead_code)]
fn bars(n: usize) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    b.add_css_class("mode-bars");
    b.set_valign(gtk::Align::Center);
    b.set_direction(gtk::TextDirection::Ltr);
    for i in 0..3 {
        let x = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        x.add_css_class("mode-bar");
        x.add_css_class(["one", "two", "three"][i as usize]);
        x.set_valign(gtk::Align::End);
        if i as usize >= n {
            x.add_css_class("off");
        }
        b.append(&x);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_told_from_other_apps() {
        let of = |w: &[&str]| hold_of(&w.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&[]), None);
        assert_eq!(of(&["com.feralinteractive.GameMode"]), Some(Hold::Game));
        assert_eq!(of(&["org.example.Calls"]), Some(Hold::App));
        assert_eq!(of(&["org.example.Calls", "gamemoded"]), Some(Hold::Game));
        assert_eq!(of(&[""]), Some(Hold::App), "somebody without a name");
    }
}
