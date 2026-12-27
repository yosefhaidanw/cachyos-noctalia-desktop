//! What starts with the session, on a made-up machine: listed, switched, undone byte for byte. One
//! process, one test after the other: they share the environment.
use andalus_core::apply;
use andalus_core::l10n::Lang;
use andalus_core::scratch::Scratch;
use andalus_core::startup::{self, Held, Kind, Program, Switched};
use std::collections::BTreeMap;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

const DISCORD: &str = "[Desktop Entry]\r\n# my own words\r\nName=Discord\r\nName[ar]=ديسكورد\r\nExec=/usr/bin/discord --start-minimized\r\nIcon=discord\r\n\r\n[Desktop Action x]\r\nHidden=false";
const CONNECT: &str = "[Desktop Entry]\nExec=/usr/bin/kdeconnectd\nX-KDE-autostart-phase=1\nNoDisplay=true\nIcon=kdeconnect\nName=KDE Connect\n";

struct Pc {
    root: Scratch,
    home: PathBuf,
}

impl Pc {
    fn file(&self, p: &str, text: &str) {
        let p = if let Some(r) = p.strip_prefix("~/") { self.home.join(r) } else { self.root.join(p) };
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// Everything under ~/.config: names, kinds, rights and bytes.
    fn all(&self) -> BTreeMap<PathBuf, String> {
        fn walk(d: &Path, out: &mut BTreeMap<PathBuf, String>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let (p, m) = (e.path(), e.metadata().unwrap());
                let what = if m.is_symlink() {
                    format!("-> {}", std::fs::read_link(&p).unwrap().display())
                } else if m.is_dir() {
                    walk(&p, out);
                    "folder".into()
                } else {
                    format!("{:o} {:?}", m.permissions().mode(), std::fs::read(&p).unwrap())
                };
                out.insert(p, what);
            }
        }
        let mut v = BTreeMap::new();
        walk(&self.home.join(".config"), &mut v);
        v
    }

    fn get(&self, id: &str) -> Program {
        startup::read(Lang::En).unwrap().into_iter().find(|p| p.id == id).unwrap_or_else(|| panic!("{id} is not listed"))
    }

    fn off(&self, kind: Kind, id: &str) -> String {
        match startup::switch(kind, id, false).unwrap() {
            Switched::New(r) => r,
            x => panic!("{id}: {x:?}"),
        }
    }
}

fn pc() -> Pc {
    let root = Scratch::new("startup");
    let home = root.join("home/x");
    let pc = Pc { home, root };
    for (k, v) in [("HOME", pc.home.clone()), ("ANDALUS_LIVE_ROOT", pc.root.to_path_buf()), ("XDG_STATE_HOME", pc.home.join("state")), ("XDG_CONFIG_DIRS", pc.root.join("etc/xdg"))] {
        std::env::set_var(k, v);
    }
    std::env::remove_var("XDG_CONFIG_HOME");
    // nothing here may speak to the session of whoever runs the tests
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "disabled:");
    std::env::set_var("XDG_CURRENT_DESKTOP", "KDE");
    for b in ["discord", "kdeconnectd", "plasmashell", "syncthing", "baloo_file", "kaccess", "zoom", "noctalia"] {
        pc.file(&format!("usr/bin/{b}"), "");
    }
    pc.file("~/.config/autostart/discord.desktop", DISCORD);
    std::fs::set_permissions(pc.home.join(".config/autostart/discord.desktop"), std::fs::Permissions::from_mode(0o600)).unwrap();
    pc.file("etc/xdg/autostart/org.kde.kdeconnect.daemon.desktop", CONNECT);
    pc.file("etc/xdg/autostart/org.kde.plasmashell.desktop", "[Desktop Entry]\nExec=/usr/bin/plasmashell\nName=Plasma\nOnlyShowIn=KDE;\nX-systemd-skip=true\n");
    pc.file("etc/xdg/autostart/own-part.desktop", "[Desktop Entry]\nExec=plasmashell --x\nName=Some part\nOnlyShowIn=KDE;\n");
    pc.file("etc/xdg/autostart/gnome-only.desktop", "[Desktop Entry]\nExec=/usr/bin/zoom\nName=G\nOnlyShowIn=GNOME;Unity;\n");
    pc.file("etc/xdg/autostart/not-kde.desktop", "[Desktop Entry]\nExec=/usr/bin/zoom\nName=N\nNotShowIn=KDE\n");
    pc.file("etc/xdg/autostart/try.desktop", "[Desktop Entry]\nExec=/usr/bin/zoom\nTryExec=not-here\nName=T\n");
    pc.file("etc/xdg/autostart/gone.desktop", "[Desktop Entry]\nExec=/usr/bin/not-here\nName=Gone\n");
    pc.file("etc/xdg/autostart/masked.desktop", "[Desktop Entry]\nExec=/usr/bin/zoom\nName=Zoom\n");
    pc.file("~/.config/autostart/masked.desktop", "[Desktop Entry]\nHidden=true\n");
    pc.file("~/.config/autostart/old.desktop", "[Desktop Entry]\nExec=/usr/bin/not-here\nName=Old\n");
    pc.file("~/.local/share/applications/zoom.desktop", "[Desktop Entry]\nExec=/usr/bin/zoom\nName=Linked\n");
    symlink("../../.local/share/applications/zoom.desktop", pc.home.join(".config/autostart/linked.desktop")).unwrap();
    // services
    let unit = |d: &str, exec: &str| format!("[Unit]\nDescription={d}\n[Service]\nExecStart={exec}\n[Install]\nWantedBy=default.target\n");
    pc.file("usr/lib/systemd/user/syncthing.service", &unit("Syncthing", "/usr/bin/syncthing serve"));
    pc.file("usr/lib/systemd/user/unused.service", &unit("Nobody turned this on", "/usr/bin/zoom"));
    pc.file("~/.config/systemd/user/mine.service", &unit("My backup", "/usr/bin/zoom --now"));
    pc.file("~/.config/systemd/user/noctalia.service", &unit("Shell", "/usr/bin/noctalia"));
    pc.file("~/.config/systemd/user/called.service", "[Service]\nExecStart=/usr/bin/zoom\n");
    let wants = pc.home.join(".config/systemd/user/default.target.wants");
    std::fs::create_dir_all(&wants).unwrap();
    symlink("/usr/lib/systemd/user/syncthing.service", wants.join("syncthing.service")).unwrap();
    symlink("../noctalia.service", wants.join("noctalia.service")).unwrap();
    // (a link of a person's own, where [Install] would not put one)
    let odd = pc.home.join(".config/systemd/user/odd.target.wants");
    std::fs::create_dir_all(&odd).unwrap();
    symlink("../mine.service", odd.join("mine.service")).unwrap();
    // discord runs, in the unit the session made for it
    pc.file("proc/50/status", "Name:\tdiscord\nPPid:\t1\nVmRSS:\t900 kB\n");
    pc.file("proc/50/cgroup", "0::/app.slice/app-discord@autostart.service\n");
    pc.file("proc/50/smaps_rollup", "Pss: 700 kB\n");
    pc
}

#[test]
fn listed_switched_and_undone() {
    let pc = pc();
    let v = startup::read(Lang::En).unwrap();
    let ids: Vec<&str> = v.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["discord.desktop", "org.kde.kdeconnect.daemon.desktop", "linked.desktop", "noctalia.service", "old.desktop", "org.kde.plasmashell.desktop", "own-part.desktop", "syncthing.service", "masked.desktop", "mine.service"]);
    let on: Vec<&str> = v.iter().filter(|p| p.on).map(|p| p.id.as_str()).collect();
    assert_eq!(on.len(), 9, "{on:?}");
    assert!(!pc.get("masked.desktop").on && pc.get("masked.desktop").name == "Zoom", "the words of the system's file");
    assert!(pc.get("old.desktop").gone);
    assert_eq!(pc.get("discord.desktop").usage.map(|u| (u.bytes, u.exact)), Some((700 * 1024, true)));
    assert_eq!(startup::read(Lang::Ar).unwrap().iter().find(|p| p.id == "discord.desktop").unwrap().name, "ديسكورد");

    // what every session needs is refused, and nothing is written
    let before = pc.all();
    for (k, id, h) in [(Kind::File, "org.kde.plasmashell.desktop", Held::Desktop), (Kind::File, "own-part.desktop", Held::Desktop), (Kind::Service, "noctalia.service", Held::Andalus)] {
        assert_eq!(pc.get(id).held, Some(h));
        assert!(startup::switch(k, id, false).is_err());
    }
    for bad in ["../x.desktop", "", ".hidden", "none.desktop"] {
        assert!(startup::switch(Kind::File, bad, false).is_err());
    }
    assert_eq!(startup::switch(Kind::File, "discord.desktop", true).unwrap(), Switched::Same);
    assert_eq!(pc.all(), before);
    // (the machine's own journal, root's, is read as well: only the kinds of this test count)
    assert!(!apply::read_journal().iter().any(|e| e.kind == startup::FILE || e.kind == startup::UNIT));

    // off and undone: the same bytes, rights and links as before, for every kind of entry
    for (k, id) in [(Kind::File, "discord.desktop"), (Kind::File, "org.kde.kdeconnect.daemon.desktop"), (Kind::File, "linked.desktop"), (Kind::File, "old.desktop"), (Kind::Service, "syncthing.service"), (Kind::Service, "mine.service")] {
        let run = pc.off(k, id);
        assert_ne!(pc.all(), before, "{id}");
        assert!(!pc.get(id).on, "{id} is off and still listed");
        startup::take_back(&run).unwrap();
        assert_eq!(pc.all(), before, "{id}: undo");
        assert!(startup::take_back(&run).is_err(), "nothing left to undo");
        // the switch back is that undo
        let run = pc.off(k, id);
        assert_eq!(startup::switch(k, id, true).unwrap(), Switched::Back(run));
        assert_eq!(pc.all(), before, "{id}: on again");
    }
    // turning something on is undone too
    let Switched::New(run) = startup::switch(Kind::File, "masked.desktop", true).unwrap() else { panic!() };
    assert!(pc.get("masked.desktop").on);
    assert_eq!(startup::switch(Kind::File, "masked.desktop", false).unwrap(), Switched::Back(run));
    assert_eq!(pc.all(), before);

    // exactly what off writes
    let run = pc.off(Kind::File, "org.kde.kdeconnect.daemon.desktop");
    let own = pc.home.join(".config/autostart/org.kde.kdeconnect.daemon.desktop");
    assert_eq!(std::fs::read_to_string(&own).unwrap(), CONNECT.replacen("[Desktop Entry]\n", "[Desktop Entry]\nHidden=true\n", 1));
    assert_eq!(std::fs::read_to_string(pc.root.join("etc/xdg/autostart/org.kde.kdeconnect.daemon.desktop")).unwrap(), CONNECT, "the system's own file is never touched");
    // somebody changed it since: undo leaves it alone, and the switch still works
    std::fs::write(&own, "[Desktop Entry]\nName=Mine now\nExec=/usr/bin/kdeconnectd\nHidden=true\n").unwrap();
    assert!(startup::take_back(&run).is_err());
    assert!(std::fs::read_to_string(&own).unwrap().contains("Mine now"));
    assert!(matches!(startup::switch(Kind::File, "org.kde.kdeconnect.daemon.desktop", true).unwrap(), Switched::New(_)));
    assert_eq!(std::fs::read_to_string(&own).unwrap(), "[Desktop Entry]\nName=Mine now\nExec=/usr/bin/kdeconnectd\n");
    std::fs::remove_file(&own).unwrap();

    // the link's target, the program's own entry in the menu, was not written through
    pc.off(Kind::File, "linked.desktop");
    assert!(!std::fs::read_to_string(pc.home.join(".local/share/applications/zoom.desktop")).unwrap().contains("Hidden"));

    // the journal cannot be written: nothing is changed
    let now = pc.all();
    std::env::set_var("XDG_STATE_HOME", "/proc/none");
    assert!(startup::switch(Kind::File, "discord.desktop", false).is_err());
    assert!(startup::switch(Kind::Service, "syncthing.service", false).is_err());
    std::env::set_var("XDG_STATE_HOME", pc.home.join("state"));
    assert_eq!(pc.all(), now);

    // KDE's condition: a program's own setting says no
    pc.file("etc/xdg/autostart/cond.desktop", "[Desktop Entry]\nExec=/usr/bin/zoom\nName=C\nX-KDE-autostart-condition=condrc:General:Autostart:false\n");
    assert!(pc.get("cond.desktop").waits || !andalus_core::system::have("kreadconfig6"));

    // the task that switches off CachyOS Hello sees that it is off already, and leaves it
    pc.file("usr/bin/cachyos-hello", "");
    pc.file("~/.config/autostart/cachyos-hello.desktop", "[Desktop Entry]\nName=CachyOS Hello\nExec=cachyos-hello\n");
    let task = || std::process::Command::new("bash").arg(andalus_core::data::dir().join("tasks/hello-autostart-off.sh")).arg("--check").output().unwrap().status.code();
    assert_eq!(task(), Some(1));
    pc.off(Kind::File, "cachyos-hello.desktop");
    assert_eq!(task(), Some(0));

    // a program is added: a copy of its menu entry, without its window where it knows how
    pc.file("usr/bin/steam", "");
    pc.file("usr/share/applications/steam.desktop", "[Desktop Entry]\nName=Steam\nExec=/usr/bin/steam %U\n[Desktop Action Store]\nExec=/usr/bin/steam steam://store\n");
    pc.file("usr/share/applications/game.desktop", "[Desktop Entry]\nName=A game\nExec=steam steam://rungameid/1\n");
    pc.file("usr/share/applications/discord.desktop", "[Desktop Entry]\nName=Discord\nExec=/usr/bin/discord\n");
    pc.file("usr/share/applications/away.desktop", "[Desktop Entry]\nName=Away\nExec=/usr/bin/not-here\n");
    pc.file("usr/share/applications/helper.desktop", "[Desktop Entry]\nName=Helper\nNoDisplay=true\nExec=/usr/bin/steam\n");
    pc.file("usr/share/applications/plasma.desktop", "[Desktop Entry]\nName=Part\nExec=/usr/bin/andalus-desktop\n");
    pc.file("usr/bin/andalus-desktop", "");
    let offered = || startup::offers(Lang::En).unwrap().into_iter().map(|o| (o.id, o.quiet)).collect::<Vec<_>>();
    assert_eq!(offered(), [("game.desktop".to_string(), false), ("steam.desktop".to_string(), true)], "not what is in the list, gone, hidden or the desktop's");
    let before = pc.all();
    let run = startup::add("steam.desktop", true).unwrap();
    let own = pc.home.join(".config/autostart/steam.desktop");
    assert_eq!(std::fs::read_to_string(&own).unwrap(), "[Desktop Entry]\nName=Steam\nExec=/usr/bin/steam -silent %U\n[Desktop Action Store]\nExec=/usr/bin/steam steam://store\n");
    assert!(pc.get("steam.desktop").added && pc.get("steam.desktop").on && !pc.get("discord.desktop").added);
    assert!(startup::add("steam.desktop", true).is_err(), "never over what is there");
    startup::take_back(&run).unwrap();
    assert_eq!(pc.all(), before);
    // off, it stays in the list; on again; and taken out from either state
    startup::add("steam.desktop", false).unwrap();
    let off = pc.off(Kind::File, "steam.desktop");
    assert!(!pc.get("steam.desktop").on && pc.get("steam.desktop").added);
    assert_eq!(startup::switch(Kind::File, "steam.desktop", true).unwrap(), Switched::Back(off));
    assert!(pc.get("steam.desktop").on && pc.get("steam.desktop").added);
    pc.off(Kind::File, "steam.desktop");
    startup::remove("steam.desktop").unwrap();
    assert_eq!(pc.all(), before);
    // changed by somebody: it is theirs now
    startup::add("steam.desktop", false).unwrap();
    std::fs::write(&own, "[Desktop Entry]\nName=Mine\nExec=/usr/bin/steam -x\n").unwrap();
    assert!(!pc.get("steam.desktop").added && startup::remove("steam.desktop").is_err());
    pc.off(Kind::File, "steam.desktop");
    assert!(!pc.get("steam.desktop").added && startup::remove("steam.desktop").is_err() && own.exists());
    for bad in ["../x.desktop", "none.desktop", "discord.desktop", "away.desktop"] {
        assert!(startup::add(bad, false).is_err(), "{bad}");
    }
}
