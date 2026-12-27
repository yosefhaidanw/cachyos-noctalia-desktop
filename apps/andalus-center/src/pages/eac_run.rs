//! Easy Anti-Cheat: the steps the Center can run itself, through the root helper (pkexec +
//! andalus-helper, typed operations only): the system update that brings a newer cachyos-settings,
//! the read-only `eac-status` check, and taking the EAC setup out again. Each asks first and lists
//! what will change, shows its progress, then the result; the command stays one click away
//! ("Show command"). Steps that touch the firmware (keys, boot entries), Windows or BitLocker are
//! not here: the guide keeps them as instructions.
//!
//! ANDALUS_CENTER_FAKE_APPLY plays a simulated run instead (nothing executed);
//! ANDALUS_CENTER_EAC_RUN=<update|status|remove>[-go] opens that step's confirmation, `-go` runs it
//! (with FAKE_APPLY: screenshots of the progress and the result).
use crate::engine::Level;
use crate::i18n::{tr, trf};
use crate::studio::Studio;
use crate::widgets::{self, label};
use adw::prelude::*;
use andalus_core::eac::{status_line, StatusMark};
use andalus_core::job::{Event, Job, RootOp};
use gtk::glib;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    /// `pacman -Syu`: a newer cachyos-settings with eac-setup
    Update,
    /// `eac-status`
    Status,
    /// take the EAC setup out (packages, ESP files, launcher, GRUB menu)
    Remove,
}

impl What {
    fn id(self) -> &'static str {
        match self {
            What::Update => "update",
            What::Status => "status",
            What::Remove => "remove",
        }
    }

    fn ops(self) -> Vec<RootOp> {
        match self {
            What::Update => vec![RootOp::Upgrade],
            What::Status => vec![RootOp::EacStatus],
            What::Remove => vec![RootOp::EacRemove],
        }
    }

    fn title(self) -> &'static str {
        match self {
            What::Update => tr("eac7.update_t"),
            What::Status => tr("eac7.status_t"),
            What::Remove => tr("eac7.remove_t"),
        }
    }
}

thread_local! {
    static SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A step's own button: Run (or the text given), then "Show command" with the command to copy.
/// `items` is what the confirmation lists (icon, words); `after` runs when it finished (look at the PC again).
pub fn run_box(st: &Rc<Studio>, what: What, button: &str, cmds: &[String], items: Vec<(&'static str, String)>, enabled: Result<(), &str>, after: Rc<dyn Fn()>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    b.add_css_class("eac-run");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let go = widgets::pill_button(button, true);
    go.set_halign(gtk::Align::Start);
    go.set_hexpand(false);
    if let Err(why) = enabled {
        go.set_sensitive(false);
        row.append(&go);
        let l = label(why, &["eac-run-why"]);
        l.set_wrap(true);
        l.set_hexpand(true);
        row.append(&l);
    } else {
        row.append(&go);
    }
    b.append(&row);
    let ex = gtk::Expander::new(Some(tr("eac7.show_cmd")));
    ex.add_css_class("eac-cmd-expander");
    let cb = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for c in cmds {
        cb.append(&super::eac::command(st, c));
    }
    ex.set_child(Some(&cb));
    b.append(&ex);
    let (w, items2, after2) = (Rc::downgrade(st), items.clone(), after.clone());
    go.connect_clicked(move |_| {
        if let Some(st) = w.upgrade() {
            ask(&st, what, items2.clone(), after2.clone());
        }
    });
    // screenshots: ANDALUS_CENTER_EAC_RUN=<what>[-go], once per run of the app; "-go" only plays
    // the simulated run (FAKE_APPLY), never a real one
    if let Ok(v) = std::env::var("ANDALUS_CENTER_EAC_RUN") {
        let (id, now) = v.strip_suffix("-go").map_or((v.as_str(), false), |i| (i, true));
        let now = now && st.fake.is_some();
        if id == what.id() && enabled.is_ok() && !SHOWN.with(|s| s.replace(true)) {
            let (st, items) = (st.clone(), items.clone());
            glib::idle_add_local_once(move || if now { run(&st, what, after) } else { ask(&st, what, items, after) });
        }
    }
    b
}

/// The confirmation: what will change, then Run / Cancel. The read-only check asks nothing.
fn ask(st: &Rc<Studio>, what: What, items: Vec<(&'static str, String)>, after: Rc<dyn Fn()>) {
    if what == What::Status {
        run(st, what, after);
        return;
    }
    let body = match what {
        What::Update => tr("eac7.update_q_d"),
        _ => tr("eac7.remove_q_d"),
    };
    let d = adw::AlertDialog::new(Some(what.title()), Some(body));
    if !items.is_empty() {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
        list.add_css_class("eac-run-list");
        for (icon, it) in &items {
            let r = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let i = gtk::Image::from_icon_name(icon);
            i.add_css_class("dimmed");
            i.set_valign(gtk::Align::Start);
            i.set_margin_top(2);
            r.append(&i);
            // names and paths as labels of their own: a wrapped Arabic line never cuts one
            let l = widgets::rich(it, &["eac-run-item"]);
            l.set_hexpand(true);
            r.append(&l);
            list.append(&r);
        }
        let sw = gtk::ScrolledWindow::new();
        sw.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        sw.set_propagate_natural_height(true);
        sw.set_max_content_height(300);
        sw.set_child(Some(&list));
        d.set_extra_child(Some(&sw));
    }
    d.add_response("cancel", tr("common.cancel"));
    d.add_response("go", if what == What::Remove { tr("eac7.remove_go") } else { tr("eac7.run") });
    d.set_response_appearance("go", if what == What::Remove { adw::ResponseAppearance::Destructive } else { adw::ResponseAppearance::Suggested });
    d.set_default_response(Some("cancel"));
    d.set_close_response("cancel");
    let w = Rc::downgrade(st);
    d.connect_response(None, move |_, r| {
        if r != "go" {
            return;
        }
        if let Some(st) = w.upgrade() {
            run(&st, what, after.clone());
        }
    });
    d.present(Some(&st.host));
}

enum Msg {
    Line(String),
    /// (ok, error in words)
    End(bool, Option<String>),
}

/// The progress dialog: a spinner and the live output, then the result (for the check: its lines
/// as status rows). Close is there once it ended; the page then looks at the PC again.
fn run(st: &Rc<Studio>, what: What, after: Rc<dyn Fn()>) {
    let d = adw::AlertDialog::new(Some(what.title()), Some(tr("eac7.running")));
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let state = gtk::Stack::new();
    let sp = adw::Spinner::new();
    sp.set_size_request(20, 20);
    state.add_named(&sp, Some("running"));
    for (n, l) in [("ok", Level::Ok), ("warn", Level::Warn), ("fail", Level::Fail)] {
        let i = widgets::level_icon(l);
        i.set_pixel_size(20);
        state.add_named(&i, Some(n));
    }
    head.append(&state);
    let now = label(tr("eac7.wait"), &["eac-run-now"]);
    now.set_hexpand(true);
    now.set_wrap(true);
    head.append(&now);
    body.append(&head);
    // the check's lines, as status rows (filled at the end)
    let result = gtk::Box::new(gtk::Orientation::Vertical, 6);
    result.add_css_class("eac-facts");
    result.set_visible(false);
    body.append(&result);
    let log = label("", &["mono", "plan-text"]);
    log.set_selectable(true);
    log.set_direction(gtk::TextDirection::Ltr);
    log.set_xalign(0.0);
    log.set_valign(gtk::Align::Start);
    log.set_wrap(true);
    log.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    log.set_margin_start(10);
    log.set_margin_end(10);
    log.set_margin_top(8);
    log.set_margin_bottom(8);
    let sw = gtk::ScrolledWindow::builder().child(&log).min_content_height(160).max_content_height(260).min_content_width(480).build();
    let fr = gtk::Frame::new(None);
    fr.add_css_class("log-frame");
    fr.set_child(Some(&sw));
    let ex = gtk::Expander::new(Some(tr("eac7.output")));
    ex.set_child(Some(&fr));
    // the update's output is what there is to watch; the check's lines are shown as rows
    ex.set_expanded(what == What::Update);
    body.append(&ex);
    d.set_extra_child(Some(&body));
    d.add_response("close", tr("common.close"));
    d.set_response_enabled("close", false);
    d.set_close_response("close");
    d.set_can_close(false);
    d.present(Some(&st.host));

    let (tx, rx) = async_channel::unbounded::<Msg>();
    let fake = st.fake.is_some();
    std::thread::spawn(move || {
        if fake {
            simulate(what, &tx);
            return;
        }
        let run = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).to_string();
        let job = Job { run, ops: what.ops() };
        let mut err: Option<String> = None;
        let r = andalus_core::apply::run_root(&job, |e| match e {
            Event::Log { line, .. } => {
                let _ = tx.send_blocking(Msg::Line(line.clone()));
            }
            Event::Done { ok: false, error, .. } => err = error.clone(),
            _ => {}
        });
        let end = match r {
            Err(e) if e.contains("cancelled") => Msg::End(false, Some(tr("eac7.cancelled").to_string())),
            Err(e) => Msg::End(false, Some(e)),
            Ok(_) => Msg::End(err.is_none(), err),
        };
        let _ = tx.send_blocking(end);
    });
    let mut text = String::new();
    glib::spawn_future_local(async move {
        while let Ok(m) = rx.recv().await {
            match m {
                Msg::Line(l) => {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&l);
                    log.set_label(&text);
                    let adj = sw.vadjustment();
                    glib::idle_add_local_once(move || adj.set_value(adj.upper()));
                }
                Msg::End(ok, err) => {
                    state.set_visible_child_name(if ok { "ok" } else { "fail" });
                    d.set_body("");
                    let said = match (what, ok) {
                        (What::Status, true) => {
                            let (l, t) = status_rows(&result, &text);
                            state.set_visible_child_name(match l {
                                Level::Fail => "fail",
                                Level::Warn | Level::Info => "warn",
                                _ => "ok",
                            });
                            t
                        }
                        (What::Update, true) => tr("eac7.update_ok").to_string(),
                        (What::Remove, true) => tr("eac7.remove_ok").to_string(),
                        (_, false) => err.map(|e| trf("eac7.failed", &[&widgets::ltr(&e)])).unwrap_or_else(|| tr("eac7.failed_plain").to_string()),
                    };
                    now.set_label(&said);
                    if !ok {
                        ex.set_expanded(true);
                    }
                    d.set_can_close(true);
                    d.set_response_enabled("close", true);
                    after();
                    break;
                }
            }
        }
    });
}

/// eac-status's "[ OK ] …" / "[WARN] …" / "[FAIL] …" lines as status rows, its hints under them;
/// returns the overall level and the summary line.
fn status_rows(list: &gtk::Box, text: &str) -> (Level, String) {
    widgets::clear(list);
    let (mut fails, mut warns, mut any) = (0, 0, false);
    let mut last: Option<gtk::Box> = None;
    for l in text.lines() {
        let Some((m, t)) = status_line(l) else { continue };
        let lvl = match m {
            StatusMark::Ok => Level::Ok,
            StatusMark::Warn => Level::Warn,
            StatusMark::Fail => Level::Fail,
            StatusMark::Hint => {
                if let Some(b) = &last {
                    let h = label(&widgets::ltr(&t), &["eac-fact-value"]);
                    h.set_wrap(true);
                    b.append(&h);
                }
                continue;
            }
        };
        any = true;
        match lvl {
            Level::Fail => fails += 1,
            Level::Warn => warns += 1,
            _ => {}
        }
        let r = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let i = widgets::level_icon(lvl);
        i.set_valign(gtk::Align::Start);
        i.set_margin_top(2);
        r.append(&i);
        let t2 = gtk::Box::new(gtk::Orientation::Vertical, 0);
        t2.set_hexpand(true);
        // eac-status speaks English: its words read left to right in an Arabic window too
        let tl = label(&widgets::ltr(&t), &["eac-fact-title"]);
        tl.set_wrap(true);
        t2.append(&tl);
        r.append(&t2);
        list.append(&r);
        last = Some(t2);
    }
    list.set_visible(any);
    if !any {
        (Level::Info, tr("eac7.status_none").to_string())
    } else if fails > 0 {
        (Level::Fail, tr("eac7.status_fail").to_string())
    } else if warns > 0 {
        (Level::Warn, tr("eac7.status_warn").to_string())
    } else {
        (Level::Ok, tr("eac7.status_ok").to_string())
    }
}

/// FAKE_APPLY: a believable run, nothing executed.
fn simulate(what: What, tx: &async_channel::Sender<Msg>) {
    let lines: &[&str] = match what {
        What::Update => &[":: Synchronizing package databases...", ":: Starting full system upgrade...", "upgrading cachyos-settings...", "[simulated] nothing was run"],
        What::Status => &[
            "[ OK ] Secure Boot is enabled",
            "[ OK ] Setup Mode is disabled",
            "[ OK ] The CachyOS EAC CA is enrolled in db",
            "[ OK ] The EAC kernel is signed only by CachyOS",
            "[WARN] The kernel running now is not linux-cachyos-eac",
            "       Boot into EAC with: sudo eac-setup boot",
            "exit 0",
        ],
        What::Remove => &["$ pacman -Rns --noconfirm -- linux-cachyos-eac systemd-boot-cachyos-signed", "removed /boot/loader/entries/cachyos-eac.conf", "removed /boot/EFI/cachyos-eac", "removed /boot/loader/loader.conf", "[simulated] nothing was run"],
    };
    for l in lines {
        std::thread::sleep(std::time::Duration::from_millis(120));
        let _ = tx.send_blocking(Msg::Line((*l).to_string()));
    }
    let _ = tx.send_blocking(Msg::End(true, None));
}

/// An item the confirmation lists: what goes, what changes, what stays.
pub const GOES: &str = "studio-list-remove-symbolic";
pub const CHANGES: &str = "studio-update-symbolic";
pub const STAYS: &str = "studio-status-ok-symbolic";
