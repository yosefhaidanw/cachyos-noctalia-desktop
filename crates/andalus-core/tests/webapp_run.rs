//! A web page as a program: set up, taken out with its start at login, and undone byte for byte, on a
//! made-up home. One process, one test: it sets the environment.
use andalus_core::apply;
use andalus_core::installed::remove_webapp;
use andalus_core::scratch::Scratch;
use std::path::PathBuf;

#[test]
fn a_web_app_goes_and_comes_back() {
    let root = Scratch::new("webapp");
    let home = root.join("home/x");
    for (k, v) in [("HOME", home.clone()), ("ANDALUS_LIVE_ROOT", root.to_path_buf()), ("XDG_STATE_HOME", home.join("state"))] {
        std::env::set_var(k, v);
    }
    std::env::remove_var("XDG_CONFIG_HOME");
    std::env::remove_var("XDG_DATA_HOME");
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "disabled:");
    let put = |p: PathBuf, t: &str| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, t).unwrap();
    };
    let menu = apply::install_webapp("20260101-000001", "whatsapp-web", "WhatsApp", "https://web.whatsapp.com", Some("whatsapp")).unwrap();
    let text = std::fs::read_to_string(&menu).unwrap();
    let start = home.join(".config/autostart/andalus-webapp-whatsapp-web.desktop");
    put(start.clone(), &text);
    // what the browser keeps, and Brave's own app for the same page
    let profile = home.join(".config/BraveSoftware/Brave-Browser/Default/Preferences");
    let braves = menu.with_file_name("brave-abc-Default.desktop");
    put(profile.clone(), "{}");
    put(braves.clone(), "[Desktop Entry]\nName=WhatsApp\n");

    let run = "20260101-000002";
    remove_webapp(run, "whatsapp-web").unwrap();
    assert!(!menu.exists() && !start.exists(), "the launcher and its start");
    assert!(profile.exists() && braves.exists(), "nothing of the browser's");
    assert!(remove_webapp(run, "whatsapp-web").is_err(), "there is none any more");

    let u = apply::plan_undo(run);
    assert_eq!((u.user.len(), u.job.ops.len()), (2, 0), "no password");
    u.user.iter().for_each(|e| apply::undo_user(run, e).unwrap());
    assert_eq!(std::fs::read_to_string(&menu).unwrap(), text);
    assert_eq!(std::fs::read_to_string(&start).unwrap(), text);

    // a start of something else stays, and a launcher that was changed is not ours any more
    put(start.clone(), "[Desktop Entry]\nExec=/usr/bin/other\n");
    remove_webapp("20260101-000003", "whatsapp-web").unwrap();
    assert!(start.exists() && !menu.exists());
    put(menu.clone(), &text.replace("Exec=brave", "Exec=my-script"));
    assert!(remove_webapp("20260101-000004", "whatsapp-web").is_err() && menu.exists());
    for bad in ["", "../x", "A", "x.desktop"] {
        assert!(remove_webapp("20260101-000004", bad).is_err(), "{bad:?}");
    }
}
