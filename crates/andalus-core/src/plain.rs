//! What a step of a run does, as a sentence for a person, in English and Arabic: every operation of
//! the helper ([`RootOp`]), every step of the account ([`Action`]), the way back of every note of a
//! run ([`Entry`]), and why something stays. Commands, ports, files and keys are for the log.
use crate::job::RootOp;
use crate::journal::Entry;
use crate::l10n::{Lang, Text};
use crate::named;
use crate::reach::Known;
use crate::told::{as_is, both, into, ltr, program, Told, Two};
use crate::tweaks::{Action, UnitState};

fn list(v: Vec<Two>) -> Two {
    // (a long list says how many more there are)
    let most = if v.len() > 5 { 4 } else { v.len() };
    let rest = v.len() - most;
    let join = |f: fn(&Two) -> &str, sep: &str| v[..most].iter().map(f).collect::<Vec<_>>().join(sep);
    let (mut en, mut ar) = (join(|x| &x.0, ", "), join(|x| &x.1, "، "));
    if rest > 0 {
        en += &format!(" and {rest} more");
        ar += &format!(" و{rest} غيرها");
    }
    (en, ar)
}

fn service(unit: &str) -> Two {
    let stem = unit.rsplit_once('.').map_or(unit, |x| x.0);
    match named::service(unit) {
        Some((en, ar)) => (en.into(), if en == ar { ltr(ar) } else { ar.into() }),
        None => into("The service {}", "الخدمة {}", &as_is(stem)),
    }
}

/// `running`: None: not said.
fn unit(name: &str, state: UnitState, running: Option<bool>) -> Two {
    let (en, ar) = match (state, running) {
        (UnitState::Masked, _) => ("{}: switched off for good", "إيقاف {} نهائيًا"),
        (UnitState::Enabled, Some(false)) => ("{}: on again from the next start", "تشغيل {} ابتداءً من الإقلاع القادم"),
        (UnitState::Enabled, _) => ("{}: runs in the background", "تشغيل {} في الخلفية"),
        (UnitState::Disabled, Some(true)) => ("{}: no longer starts with the PC, but is not stopped now", "إلغاء بدء {} مع الحاسوب، دون إيقافه الآن"),
        (UnitState::Disabled, _) => ("{}: no longer runs in the background", "إيقاف {} في الخلفية"),
    };
    into(en, ar, &service(name))
}

/// Who listens on these ports; None: only the numbers are known.
fn who(ports: &str, comment: &str) -> Two {
    let mut p = ports.split(':').map(|n| n.parse::<u16>().unwrap_or(0));
    let first = p.next().unwrap_or(0);
    let last = p.next().unwrap_or(first);
    let known = Known::ALL.into_iter().find(|k| k.ports().iter().any(|(a, b, _)| *a <= first && last <= *b));
    match known {
        Some(k) => as_is(k.name()),
        None if !comment.is_empty() => as_is(comment),
        None => into("port {} of this PC", "المنفذ {} في هذا الحاسوب", &as_is(&ports.replace(':', "-"))),
    }
}

fn power(profile: &str) -> Two {
    let mode = match profile {
        "performance" => both("Performance", "الأداء"),
        "power-saver" => both("Power saver", "توفير الطاقة"),
        "balanced" => both("Balanced", "متوازن"),
        p => as_is(p),
    };
    into("Power mode: {}", "وضع الطاقة: {}", &mode)
}

fn login(theme: &str, sync: bool, reset: bool) -> Two {
    match (reset, sync) {
        (true, _) => both("The sign-in screen looks as the system brought it", "تعود شاشة الدخول إلى شكلها الأصلي"),
        (false, true) if theme.is_empty() => both("The sign-in screen gets your pointer, fonts, colours and icons", "تأخذ شاشة الدخول مؤشرك وخطوطك وألوانك وأيقوناتك"),
        (false, true) => into("The sign-in screen: {}, with your pointer, fonts, colours and icons", "شاشة الدخول: {}، بمؤشرك وخطوطك وألوانك وأيقوناتك", &as_is(theme)),
        (false, false) => into("The sign-in screen: {}", "شاشة الدخول: {}", &as_is(theme)),
    }
}

fn drivers() -> Two {
    both("The drivers that fit this PC are installed", "تُثبَّت التعريفات المناسبة لهذا الحاسوب")
}

fn names() -> Two {
    both("Devices in your network are found by their name, printers too", "يُعثر على أجهزة شبكتك بأسمائها، ومنها الطابعات")
}

fn rights() -> Two {
    both("Your account gets the right it needs, from the next sign-in on", "يحصل حسابك على الصلاحية اللازمة، ابتداءً من الدخول القادم")
}

fn firewall_on() -> Two {
    both("The firewall is on: only what you allow gets in", "يعمل الجدار الناري: لا يدخل إلا ما تسمح به")
}

fn a_setting() -> Two {
    both("A setting of the desktop changes", "يتغيّر إعداد في سطح المكتب")
}

fn a_file() -> Two {
    both("A settings file is written; what was there is kept", "يُكتب ملف إعدادات، ويُحفظ ما كان فيه")
}

impl Told {
    fn packages(&self, p: &[String]) -> Two {
        list(p.iter().map(|p| self.package(p)).collect())
    }

    fn change(&self, install: &[String], remove: &[String]) -> Two {
        let came = || into("Installed: {}", "يُثبَّت: {}", &self.packages(install));
        let went = || into("Removed: {}", "يُزال: {}", &self.packages(remove));
        match (install.is_empty(), remove.is_empty()) {
            (false, false) => {
                let (a, b) = (came(), went());
                (format!("{}. {}", a.0, b.0), format!("{}. {}", a.1, b.1))
            }
            (true, _) => went(),
            _ => came(),
        }
    }

    /// `all`: the operations it is one of (what the firewall does in the end depends on them).
    pub fn op(&self, op: &RootOp, all: &[RootOp]) -> Two {
        match op {
            RootOp::Snapshot { .. } => both("First a snapshot of the system is taken", "تُؤخذ لقطة للنظام أولًا"),
            RootOp::Upgrade => both("The whole system is updated", "يُحدَّث النظام كله"),
            RootOp::Install { packages } => self.change(packages, &[]),
            RootOp::Remove { packages } => self.change(&[], packages),
            RootOp::RemoveNamed { packages, along } => self.change(&[], &[packages.as_slice(), along].concat()),
            RootOp::Flatpak { apps } => into("Installed: {}", "يُثبَّت: {}", &list(apps.iter().map(|a| self.flatpak(a)).collect())),
            RootOp::FlatpakRemove { apps } => into("Removed: {}", "يُزال: {}", &list(apps.iter().map(|a| self.flatpak(a)).collect())),
            RootOp::Drivers => drivers(),
            RootOp::Service { unit: u, state } => unit(u, *state, None),
            RootOp::RestoreService { unit: u, before, active } => {
                let state = if before.starts_with("masked") {
                    UnitState::Masked
                } else if before.starts_with("enabled") || before == "static" {
                    UnitState::Enabled
                } else {
                    UnitState::Disabled
                };
                unit(u, state, *active)
            }
            RootOp::TweakFile { tweak, .. } => into("{}: its settings are written", "{}: تُكتب إعداداته", &self.setting(tweak, tweak)),
            RootOp::RestoreFile { path, .. } => self.back(&Entry::new("", "file", path.as_str(), None)),
            RootOp::PowerProfile { profile } => power(profile),
            RootOp::UfwAllow { ports, comment, .. } => into("Devices in your network can reach {}", "تستطيع أجهزة شبكتك الوصول إلى {}", &who(ports, comment)),
            // (with the firewall off everything gets in: "can no longer reach" would be untrue)
            RootOp::UfwDelete { ports, .. } if all.contains(&RootOp::UfwDisable) => into("The firewall's exception for {} goes", "يُحذف استثناء {} من الجدار الناري", &who(ports, "")),
            RootOp::UfwDelete { ports, .. } => into("Devices in your network can no longer reach {}", "لا تستطيع أجهزة شبكتك الوصول إلى {} بعد الآن", &who(ports, "")),
            RootOp::GroupAdd { .. } => rights(),
            RootOp::UfwEnable => firewall_on(),
            RootOp::UfwDisable => both("The firewall is switched off, as it was before", "يُطفأ الجدار الناري كما كان من قبل"),
            RootOp::PrinterNames => names(),
            RootOp::PrinterNamesBack => both("Devices in your network are looked up as they were before", "يُبحث عن أجهزة شبكتك كما كان من قبل"),
            RootOp::LoginScreen { theme, sync, reset, .. } => login(theme, *sync, *reset),
            RootOp::Troubleshoot { .. } => both("A repair from Help is carried out", "يُنفَّذ إصلاح من صفحة المساعدة"),
            RootOp::EacRemove => both("What was set up for Easy Anti-Cheat is taken out", "يُزال ما أُعدّ لـ Easy Anti-Cheat"),
            RootOp::EacStatus => both("The setup for Easy Anti-Cheat is checked", "يُفحص إعداد Easy Anti-Cheat"),
            RootOp::PlymouthTheme { theme } => self.splash(theme),
        }
    }

    /// A step of a setting (under the setting's own name).
    pub fn action(&self, a: &Action) -> Two {
        match a {
            Action::Packages { install, remove } => self.change(install, remove),
            Action::Service { unit: u, state, .. } => unit(u, *state, None),
            Action::File { .. } | Action::Template { .. } => a_file(),
            Action::Kconfig { .. } | Action::KconfigUnset { .. } | Action::Gsettings { .. } | Action::Keyfile { .. } => a_setting(),
            Action::KeyboardLayout { .. } => both("A keyboard language is added; yours stay", "تُضاف لغة إلى لوحة المفاتيح، وتبقى لغاتك"),
            Action::PowerProfile { profile } => power(profile),
            Action::GroupAdd { .. } => rights(),
            Action::PrinterNames => names(),
            Action::DefaultApp { .. } => both("The app that opens such files changes", "يتغيّر التطبيق الذي يفتح هذا النوع من الملفات"),
            Action::RoleDefault { app, .. } => into("{} becomes the default app", "يصبح {} التطبيق الافتراضي", &as_is(app)),
            Action::UfwEnable => firewall_on(),
            Action::Drivers => drivers(),
            Action::RemoveOrphans => both("Packages that nothing needs any more are removed", "تُزال الحزم التي لم يعد شيء يحتاجها"),
            Action::Task { script } => self.task(script),
            Action::UfwAllow { ports, comment, .. } => into("Devices in your network can reach {}", "تستطيع أجهزة شبكتك الوصول إلى {}", &who(ports, comment)),
            Action::Font { role, family, size } => {
                let what = match (family.is_empty(), *size) {
                    (false, 0) => family.clone(),
                    (true, n) => n.to_string(),
                    (false, n) => format!("{family} {n}"),
                };
                let (en, ar) = if role == "mono" { ("The font of code and terminals: {}", "خط الشيفرة والطرفية: {}") } else { ("The font of menus and windows: {}", "خط القوائم والنوافذ: {}") };
                into(en, ar, &as_is(&what))
            }
            Action::Theme { kind, name, size } => {
                let what = as_is(&if name.is_empty() { size.to_string() } else { name.clone() });
                let (en, ar) = match kind.as_str() {
                    "colors" => ("Colours: {}", "الألوان: {}"),
                    "cursor" => ("Pointer: {}", "المؤشر: {}"),
                    "icons" => ("Icons: {}", "الأيقونات: {}"),
                    _ => ("Style of the desktop: {}", "نمط سطح المكتب: {}"),
                };
                into(en, ar, &what)
            }
            Action::LoginScreen { theme, sync, reset } => login(theme, *sync, *reset),
            Action::Plymouth { theme } => self.splash(theme),
            Action::RemoveFile { .. } => both("A settings file is taken away; a copy is kept", "يُزال ملف إعدادات، وتُحفظ نسخة منه"),
            Action::Shell { set, value } => match (set.as_str(), value.as_str()) {
                ("mode", "light") => both("The taskbar and apps turn light", "يصبح شريط المهام والتطبيقات بلون فاتح"),
                ("mode", _) => both("The taskbar and apps turn dark", "يصبح شريط المهام والتطبيقات بلون داكن"),
                _ => both("The taskbar changes", "يتغيّر شريط المهام"),
            },
        }
    }

    /// The start screen, by the name its setting has.
    fn splash(&self, theme: &str) -> Two {
        let by = self.tweaks().iter().find(|t| t.actions.iter().any(|a| matches!(a, Action::Plymouth { theme: x } if x == theme)));
        by.map_or_else(|| into("Start screen: {}", "شاشة الإقلاع: {}", &as_is(theme)), |t| self.setting(&t.id, &t.name))
    }

    fn task(&self, script: &str) -> Two {
        self.task_name(script).unwrap_or_else(|| both("A part of the desktop is set up", "يُعدّ جزء من سطح المكتب"))
    }

    /// The way back of one change.
    pub fn back(&self, e: &Entry) -> Two {
        match e.kind.as_str() {
            "autostart" | "autostart_unit" => into("{}: starts with the PC as it did before", "{}: يبدأ مع الحاسوب أو لا يبدأ كما كان من قبل", &program(&e.key)),
            "screens" => both("The screens go back to how they were", "تعود الشاشات كما كانت"),
            _ => match self.known(e) {
                Some(n) => into("{}: back to how it was", "{}: كما كان من قبل", &n),
                None if matches!(e.kind.as_str(), "file" | "user_file") => both("A settings file goes back to how it was", "يعود ملف إعدادات كما كان"),
                None => both("A setting of the desktop goes back to how it was", "يعود إعداد في سطح المكتب كما كان"),
            },
        }
    }

    /// What is not undone, under the words "These stay as they are" ([`crate::apply::Undo::not_undone`]).
    pub fn stays(&self, t: &Text) -> Two {
        let words = |i: usize| -> Vec<String> { t.arg(i).unwrap_or_default().split_whitespace().map(String::from).collect() };
        let task = || self.task_name(&t.arg(0).unwrap_or_default()).unwrap_or_else(|| (t.arg_in(0, Lang::En).unwrap_or_default(), t.arg_in(0, Lang::Ar).unwrap_or_default()));
        match t.key {
            "undo_changed" => both("What was changed since", "ما تغيّر بعد ذلك"),
            "undo_changed_file" => both("A settings file that was changed since. The one from before is kept, too", "ملف إعدادات تغيّر بعد ذلك. والنسخة السابقة محفوظة أيضًا"),
            "undo_packages" => into("What was installed: {}", "ما ثُبّت: {}", &self.packages(&words(0))),
            "undo_removed" => into("Removed, until you install it again: {}", "ما أُزيل، إلى أن تثبّته من جديد: {}", &self.packages(&words(0))),
            "undo_removed_flatpak" => into("Removed, until you install it again; what it kept is still there: {}", "ما أُزيل، إلى أن تثبّته من جديد، وما حفظه ما زال موجودًا: {}", &list(words(0).iter().map(|a| self.flatpak(a)).collect())),
            "undo_drivers" => both("The drivers that were installed", "التعريفات التي ثُبّتت"),
            "undo_group" => both("The right your account got", "الصلاحية التي حصل عليها حسابك"),
            "undo_task_shared" => into("{}: another change still uses it, so it goes back together with that one", "{}: ما زال تغيير آخر يستخدمه، فيعود معه", &task()),
            "undo_task" => into("{}: does not go back by itself. What it replaced is in the folder Backups of your home folder", "{}: لا يعود وحده. وما استبدله موجود في مجلد Backups داخل مجلدك الشخصي", &task()),
            // (its reason is written for people already: data/tasks/tasks.toml)
            _ => (t.to_string(), t.render(Lang::Ar)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::RootOp as R;

    /// Nothing of the machine's own language: paths, keys, commands, units, addresses.
    fn plain(what: &str, t: &Two) {
        for s in [&t.0, &t.1] {
            assert!(!s.trim().is_empty() && !s.contains("{}"), "{what}: {s}");
            for raw in ["/", "|", "[", "=", "ufw", "sudo", "systemctl", "pacman -", "chwd", ".service", ".sh", "flatpak ", "192.168", " tcp", "allow any", "gsettings", "kwinrc"] {
                assert!(!s.contains(raw), "{what}: “{raw}” in “{s}”");
            }
        }
        // (a program's own name alone is the same in both)
        assert!(t.1 == ltr(&t.0) || t.1.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c)), "{what}: no Arabic: {}", t.1);
    }

    fn told() -> Told {
        crate::data::force_dir(std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")));
        Told::read()
    }

    /// The names in `text` between `from` and `to`, by a rule.
    fn part<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
        let a = text.find(from).unwrap_or_else(|| panic!("{from}"));
        &text[a..a + text[a..].find(to).unwrap_or(text.len() - a)]
    }

    fn ops() -> Vec<R> {
        let v = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let svc = |before: &str, active| R::RestoreService { unit: "home-made.service".into(), before: before.into(), active };
        let login = |theme: &str, sync, reset| R::LoginScreen { theme: theme.into(), sync, reset, keys: vec![] };
        vec![
            R::Snapshot { description: "andalus: before undo of 1".into() },
            R::Upgrade,
            R::Install { packages: v("vlc libone") },
            R::Remove { packages: v("vlc") },
            R::RemoveNamed { packages: v("vlc"), along: v("a b c d e f") },
            R::Flatpak { apps: v("org.localsend.localsend_app") },
            R::FlatpakRemove { apps: v("org.some.App") },
            R::Drivers,
            R::Service { unit: "bluetooth.service".into(), state: UnitState::Enabled },
            R::Service { unit: "home-made.service".into(), state: UnitState::Masked },
            svc("enabled", Some(false)),
            svc("enabled", Some(true)),
            svc("disabled", Some(true)),
            svc("disabled", None),
            svc("masked", None),
            R::TweakFile { tweak: "numlock-on".into(), index: 0 },
            R::RestoreFile { run: "1".into(), path: "/etc/keyd/default.conf".into(), existed: true },
            R::RestoreFile { run: "1".into(), path: "/etc/unknown/thing.conf".into(), existed: false },
            R::PowerProfile { profile: "power-saver".into() },
            R::UfwAllow { ports: "53317".into(), proto: "any".into(), from: "192.168.1.0/24".into(), comment: "LocalSend".into() },
            R::UfwAllow { ports: "8080".into(), proto: "tcp".into(), from: "192.168.1.0/24".into(), comment: String::new() },
            R::UfwEnable,
            R::UfwDisable,
            R::PrinterNames,
            R::PrinterNamesBack,
            R::UfwDelete { ports: "1714:1764".into(), proto: "tcp".into(), from: "192.168.1.0/24".into() },
            R::GroupAdd { group: "gamemode".into() },
            login("", true, false),
            login("breeze", true, false),
            login("breeze", false, false),
            login("", false, true),
            R::PlymouthTheme { theme: "bgrt".into() },
            R::Troubleshoot { tool: "sound".into(), action: "restart".into() },
            R::EacRemove,
            R::EacStatus,
        ]
    }

    /// The compiler asks for a sentence for every kind; this looks that each is one, and that every
    /// kind was looked at.
    #[test]
    fn every_operation_of_the_helper_has_a_sentence() {
        let (t, all) = (told(), ops());
        for o in &all {
            plain(&format!("{o:?}"), &t.op(o, &[]));
        }
        let src = include_str!("job.rs");
        let kinds: Vec<&str> = part(src, "pub enum RootOp {", "\n}").lines().filter_map(|l| l.strip_prefix("    ")).filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase())).map(|l| l.split([' ', ',', '{', '(']).next().unwrap()).collect();
        assert!(kinds.len() > 15, "{kinds:?}");
        for k in kinds {
            assert!(all.iter().any(|o| format!("{o:?}").split([' ', '{']).next() == Some(k)), "{k}: not looked at");
        }
    }

    #[test]
    fn the_firewall_says_who_is_meant() {
        let t = told();
        let del = |p: &str| R::UfwDelete { ports: p.into(), proto: "any".into(), from: "192.168.1.0/24".into() };
        assert_eq!(t.op(&del("53317"), &[]).0, "Devices in your network can no longer reach LocalSend");
        assert_eq!(t.op(&del("1714:1764"), &[]).0, "Devices in your network can no longer reach KDE Connect");
        assert_eq!(t.op(&del("8080"), &[]).0, "Devices in your network can no longer reach port 8080 of this PC");
        // the firewall goes off with it: then they can
        assert!(!t.op(&del("53317"), &[del("53317"), R::UfwDisable]).0.contains("no longer"));
    }

    /// Every step of every setting that is shipped.
    #[test]
    fn every_step_of_a_setting_has_a_sentence() {
        let t = told();
        for w in crate::tweaks::load().unwrap() {
            for a in &w.actions {
                plain(&format!("{}: {a:?}", w.id), &t.action(a));
            }
        }
    }

    /// Every kind `undo_user` and `plan_undo_of` know, and an unknown one.
    #[test]
    fn every_way_back_has_a_sentence() {
        let t = told();
        let src = include_str!("apply.rs");
        let mut kinds: Vec<String> = [part(src, "pub fn undo_user(", "\n}\n"), part(src, "pub(crate) fn plan_undo_of(", "\n}\n")]
            .iter()
            .flat_map(|s| s.lines())
            .map(str::trim)
            .filter(|l| l.starts_with('"') && l.contains("=>"))
            .filter_map(|l| l.split('"').nth(1))
            .map(String::from)
            .collect();
        assert!(kinds.iter().any(|k| k == "keyfile") && kinds.iter().any(|k| k == "ufw_state"), "{kinds:?}");
        kinds.extend([crate::langkeys::KIND, crate::startup::FILE, crate::startup::UNIT, crate::hosts::KIND, "of tomorrow"].map(String::from));
        for k in &kinds {
            // (these are names of programs)
            if matches!(k.as_str(), "packages" | "removed" | "removed_flatpak" | "group" | "drivers") {
                plain(k, &t.back(&Entry::new("1", k, "vlc", None)));
                continue;
            }
            let keys: &[&str] = if k.starts_with("autostart") { &["~/.config/autostart/signal.desktop"] } else { &["some/file.conf|A|b", "kwinrc|TabBox|LayoutName"] };
            for key in keys {
                plain(k, &t.back(&Entry::new("1", k, *key, None)));
            }
        }
    }

    #[test]
    fn what_stays_is_said_too() {
        let t = told();
        let src = part(include_str!("apply.rs"), "pub(crate) fn plan_undo_of(", "\n}\n");
        let keys: Vec<String> = src.split("t!(\"undo_").skip(1).filter_map(|x| x.split('"').next()).map(|k| format!("undo_{k}")).collect();
        assert!(keys.len() >= 8, "{keys:?}");
        for k in keys {
            if k != "undo_task_why" {
                let key: &'static str = Box::leak(k.clone().into_boxed_str());
                plain(&k, &t.stays(&Text { key, en: "{} /raw: {}", args: vec![if k.starts_with("undo_task") { "noctalia.sh" } else { "vlc" }.into(), "/raw".into()] }));
            }
        }
    }
}
