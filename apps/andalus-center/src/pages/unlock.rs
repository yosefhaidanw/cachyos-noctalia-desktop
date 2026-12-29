//! pacman's lock, before anything that installs or removes: at work means wait, left over means the
//! repair, right there and with its usual question ([`andalus_core::lock`]). Nothing is started that
//! would only fail.
use super::{dashinfo, trouble};
use crate::engine;
use crate::i18n::tr;
use crate::studio::Studio;
use adw::prelude::*;
use andalus_core::job::RootOp;
use andalus_core::lock::Lock;
use andalus_core::trouble::{Action, Level, Manifest};
use andalus_core::updates::{self, Env};
use gtk::glib;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// What comes after it.
type Then = Rc<dyn Fn(&Rc<Studio>)>;

const TOOL: &str = "pacman-lock";
const REPAIR: &str = "remove-lock";

/// (pictures: the made-up lock was removed)
static GONE: AtomicBool = AtomicBool::new(false);

/// Pictures: ANDALUS_CENTER_FAKE_LOCK=left|work. Else a run that only pretends has none.
fn made_up() -> Option<Lock> {
    let v = std::env::var("ANDALUS_CENTER_FAKE_LOCK").ok();
    match v.as_deref() {
        Some("left") if !GONE.load(Ordering::Relaxed) => Some(Lock::LeftOver),
        Some("work") => Some(Lock::AtWork),
        Some(_) => Some(Lock::None),
        None if std::env::var_os("ANDALUS_UPDATES_ROOT").is_some() => None,
        None => (dashinfo::fake() || std::env::var_os("ANDALUS_CENTER_FAKE_APPLY").is_some()).then_some(Lock::None),
    }
}

/// (Reads /proc: off the window's thread.)
pub fn now() -> Lock {
    made_up().unwrap_or_else(|| updates::lock(&Env::here()))
}

/// Does this need pacman's lock?
pub fn needs(ops: &[RootOp]) -> bool {
    ops.iter().any(|o| match o {
        RootOp::Upgrade | RootOp::Install { .. } | RootOp::Remove { .. } | RootOp::RemoveNamed { .. } | RootOp::Drivers | RootOp::EacRemove => true,
        RootOp::Troubleshoot { tool, action } => fix_needs(tool, action),
        _ => false,
    })
}

/// The repairs that begin with `need_no_lock` or `need_update_ready` (data/troubleshoot).
pub fn fix_needs(tool: &str, action: &str) -> bool {
    matches!((tool, action), ("keyring", "refresh") | ("packages", "reinstall") | ("mirrors", "rank") | ("boot", "rebuild" | "update-menu"))
}

/// Go on as soon as packages can be changed: at once when nothing is in the way.
pub fn when_free(st: &Rc<Studio>, go: impl Fn(&Rc<Studio>) + 'static) {
    let (st, go) = (st.clone(), Rc::new(go));
    st.clone().spawn(async move {
        match engine::bg(now).await {
            Lock::None => go(&st),
            Lock::LeftOver => remove(&st, move |st| go(st)),
            Lock::AtWork => wait(&st, go),
        }
    });
}

/// Something else changes packages: it goes on by itself, or is given up.
fn wait(st: &Rc<Studio>, go: Then) {
    let d = adw::AlertDialog::new(Some(tr("ut.u_busy")), Some(tr("ul.wait_d")));
    let s = adw::Spinner::new();
    s.set_size_request(32, 32);
    d.set_extra_child(Some(&s));
    d.add_response("cancel", tr("common.cancel"));
    d.set_close_response("cancel");
    let open = Rc::new(Cell::new(true));
    let o = open.clone();
    d.connect_response(None, move |_, _| o.set(false));
    d.present(Some(&st.host));
    let st = st.clone();
    // (not counted as work of ours: it may take long)
    glib::spawn_future_local(async move {
        loop {
            glib::timeout_future(Duration::from_secs(2)).await;
            if !open.get() {
                return;
            }
            let l = engine::bg(now).await;
            if l == Lock::AtWork {
                continue;
            }
            if open.replace(false) {
                d.force_close();
                if l == Lock::None { go(&st) } else { remove(&st, move |st| go(st)) }
            }
            return;
        }
    });
}

/// The repair with its usual question; `then` only when the lock is gone.
pub fn remove(st: &Rc<Studio>, then: impl Fn(&Rc<Studio>) + 'static) {
    let (st, then) = (st.clone(), Rc::new(then));
    st.clone().spawn(async move {
        let read = || {
            let m = Manifest::load().ok()?;
            let a = m.tool(TOOL)?.action(REPAIR)?.clone();
            Some((m, a))
        };
        let Some((m, a)) = engine::bg(read).await else { return st.toast(tr("ts.failed")) };
        let (w, m, a2) = (Rc::downgrade(&st), Rc::new(m), a.clone());
        trouble::question(&st, &a, vec![], move |_| {
            if let Some(st) = w.upgrade() {
                carry_out(&st, m.clone(), a2.clone(), then.clone());
            }
        });
    });
}

fn carry_out(st: &Rc<Studio>, m: Rc<Manifest>, a: Action, then: Then) {
    let st = st.clone();
    st.clone().spawn(async move {
        let (rep, error, left) = engine::bg(move || {
            if made_up().is_some() {
                std::thread::sleep(Duration::from_millis(400));
                GONE.store(true, Ordering::Relaxed);
                return (Default::default(), None, now());
            }
            let (rep, error, _) = trouble::perform(TOOL.into(), &a, vec![]);
            (rep, error, now())
        })
        .await;
        if left == Lock::None {
            st.toast(tr("ul.gone"));
            return then(&st);
        }
        if error.as_deref() == Some(tr("ts.cancelled")) {
            return st.toast(tr("ts.cancelled"));
        }
        // (the script says what keeps it: a program at work, or the file itself)
        let why: Vec<String> = rep.statuses.iter().filter(|s| s.level == Level::Fail).map(|s| trouble::msg(&m, &s.key, &s.args)).chain(error).collect();
        let d = adw::AlertDialog::new(Some(tr("ul.not_gone")), Some(&why.join("\n")));
        d.add_response("close", tr("common.close"));
        d.set_close_response("close");
        d.present(Some(&st.host));
    });
}

/// The line for the room of a review: only when something is in the way.
pub fn line_for(l: Lock) -> Option<(String, String)> {
    match l {
        Lock::None => None,
        Lock::AtWork => Some((tr("ut.u_busy").into(), tr("ul.line_work").into())),
        Lock::LeftOver => Some((tr("ul.left").into(), tr("ul.line_left").into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every repair that asks for a free lock is asked for here, and no other.
    #[test]
    fn the_repairs_that_need_the_packages() {
        let m = Manifest::load().unwrap();
        let mut n = 0;
        for t in &m.tool {
            let text = std::fs::read_to_string(andalus_core::trouble::script(&t.id)).unwrap();
            for a in &t.action {
                // the part of the script for this action
                let part = text.split_once(&format!("\n    {})", a.id)).map(|x| x.1.split("\n        ;;").next().unwrap_or_default()).unwrap_or_default();
                let asks = part.contains("need_no_lock") || part.contains("need_update_ready");
                assert_eq!(asks, fix_needs(&t.id, &a.id), "{}.{}", t.id, a.id);
                n += usize::from(asks);
            }
        }
        assert_eq!(n, 5);
        assert!(m.tool(TOOL).and_then(|t| t.action(REPAIR)).is_some_and(|a| a.root && a.confirm.is_some()));
    }

    #[test]
    fn what_needs_pacman() {
        let v = || vec!["vlc".to_string()];
        assert!(needs(&[RootOp::Snapshot { description: "x".into() }, RootOp::Install { packages: v() }]));
        assert!(needs(&[RootOp::Remove { packages: v() }]) && !needs(&[RootOp::Flatpak { apps: v() }, RootOp::UfwEnable]));
        assert!(!needs(&[RootOp::Troubleshoot { tool: TOOL.into(), action: REPAIR.into() }]));
    }
}
