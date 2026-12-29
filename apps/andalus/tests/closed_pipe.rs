//! Nobody listens any more (`andalus … | head -5`): what only reads ends quietly, what changes
//! something does all of it. In a home of its own; no other program of the PC is asked.
use andalus_core::scratch::Scratch;
use std::io::Read;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Command, Stdio};

const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn andalus(home: &Path, data: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_andalus"));
    c.args(args).env_clear().env("HOME", home).env("PATH", "/usr/bin").env("LC_ALL", "C.UTF-8").env("ANDALUS_DATA", data).env("ANDALUS_NO_ROOT", "1").env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent").env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent");
    c.stdin(Stdio::null());
    c
}

/// 40 runs, each with a file it made; the last one has a talkative script as well.
fn history(home: &Path) {
    let state = home.join(".local/state/andalus");
    std::fs::create_dir_all(&state).unwrap();
    let mut j = String::new();
    for i in 0..40 {
        let run = 1_790_000_000 + i;
        std::fs::write(home.join(format!("made-{i}")), "x").unwrap();
        j += &format!("{{\"run\":\"{run}\",\"time\":{run},\"kind\":\"user_file\",\"key\":\"~/made-{i}\",\"before\":null}}\n");
    }
    j += "{\"run\":\"1790000039\",\"time\":1790000039,\"kind\":\"task\",\"key\":\"talks.sh\",\"before\":null}\n";
    std::fs::write(state.join("journal.jsonl"), j).unwrap();
}

/// The project's data, and one more script: its last line is reached only when it can go on writing.
fn data(at: &Path) {
    std::fs::create_dir_all(at.join("tasks")).unwrap();
    for (from, to) in [("data", at.to_path_buf()), ("data/tasks", at.join("tasks"))] {
        for e in std::fs::read_dir(Path::new(REPO).join(from)).unwrap().flatten().filter(|e| e.file_name() != "tasks") {
            symlink(e.path().canonicalize().unwrap(), to.join(e.file_name())).unwrap();
        }
    }
    std::fs::write(at.join("tasks/talks.sh"), "TASK_CAN_UNDO=1\nset -e\nfor i in 1 2 3; do echo \"line $i\"; echo \"line $i\" >&2; sleep 0.05; done\n/usr/bin/echo from a program >&2\necho \"$1\" > \"$HOME/went-through\"\n").unwrap();
}

#[test]
fn a_command_that_reads_ends_quietly() {
    let s = Scratch::new("pipe-reads");
    let (home, d) = (s.join("home"), Path::new(REPO).join("data"));
    history(&home);
    for args in [&["history"][..], &["catalog"], &["presets"], &["nonsense"], &["undo", "1790000039"]] {
        let (r, w) = std::io::pipe().unwrap();
        drop(r);
        let mut c = andalus(&home, &d, args).stdout(w).stderr(Stdio::piped()).spawn().unwrap();
        let mut said = String::new();
        c.stderr.take().unwrap().read_to_string(&mut said).unwrap();
        assert_eq!((said.as_str(), c.wait().unwrap().code()), ("", Some(0)), "{args:?}");
    }
    // (a question nobody can see is no yes)
    assert!(home.join("made-39").exists());
}

#[test]
fn a_command_that_changes_something_goes_on() {
    for listens in [true, false] {
        let s = Scratch::new("pipe-goes-on");
        let (home, d) = (s.join("home"), s.join("data"));
        history(&home);
        data(&d);
        let (mut r, w) = std::io::pipe().unwrap();
        // both in the same pipe: `2>&1 | head`
        let mut cmd = andalus(&home, &d, &["undo", "1790000039", "--yes"]);
        let mut c = cmd.stdout(w.try_clone().unwrap()).stderr(w).spawn().unwrap();
        drop(cmd);
        let mut said = String::new();
        if listens {
            r.read_to_string(&mut said).unwrap();
        }
        drop(r);
        let code = c.wait().unwrap().code();
        assert_eq!(code, Some(0), "{said}");
        assert_eq!(std::fs::read_to_string(home.join("went-through")).unwrap_or_else(|_| said.clone()), "--undo\n", "the script came to its end");
        assert!(!home.join("made-39").exists() && home.join("made-38").exists(), "and what came after it");
        let kept = std::fs::read_dir(home.join(".local/state/andalus/runs")).unwrap().count();
        assert_eq!(kept, 1, "it is noted as undone");
        // who does listen hears all of it, to the last word
        if listens {
            assert_eq!((said.matches("line 3").count(), said.matches("from a program").count()), (2, 1), "{said}");
        }
    }
}
