//! The main screen changes at once, and History takes it back long after. One test, alone in its
//! program: it sets the environment. The screens are made up.
use andalus_core::scratch::Scratch;
use andalus_core::{apply, journal, screenguard, screens};

#[test]
fn another_main_screen_can_be_undone_from_the_history() {
    let home = Scratch::new("main-screen");
    std::env::set_var("HOME", &*home);
    std::env::set_var("XDG_STATE_HOME", home.join("state"));
    std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "disabled:");
    std::env::set_var("ANDALUS_SCREENS_FAKE", concat!(env!("CARGO_MANIFEST_DIR"), "/samples/screens/three.json"));
    let main = || screens::read().unwrap().main().unwrap().key.clone();
    let (first, whole) = (main(), screens::read().unwrap().setup());
    let other = whole.placed().map(|w| w.key.clone()).find(|k| *k != first).unwrap();

    let run = screenguard::main_now(&other).unwrap();
    assert_eq!(main(), other);
    // no question is open: nothing goes back by itself, and the next change is free
    assert!(screenguard::left_over(&screens::read().unwrap()).is_none());
    assert!(matches!(screenguard::go_back(), Err(screenguard::Stop::TooLate)));
    // as the History does it, without the toast
    assert!(apply::runs().contains(&run));
    let u = apply::plan_undo(&run);
    assert_eq!((u.user.len(), u.user[0].kind.as_str(), u.not_undone.len()), (1, "screens", 0));
    apply::undo_user(&run, &u.user[0]).unwrap();
    assert!(screens::read().unwrap().setup().same(&whole), "every screen as it was");
    assert_eq!(main(), first);

    // the toast's way: the same, and it is noted
    let run = screenguard::main_now(&other).unwrap();
    screenguard::undo_now(&run).unwrap();
    assert!(screens::read().unwrap().setup().same(&whole) && apply::plan_undo(&run).user.is_empty());

    // it is the main one already, or not there: nothing happens and nothing is noted
    let notes = journal::read().len();
    assert!(screenguard::main_now(&first).is_err() && screenguard::main_now("nobody").is_err());
    assert_eq!(journal::read().len(), notes);
}
