//! Further string tables, one file per area so parallel work does not collide in strings.rs.
pub mod apply6;
pub mod apps;
pub mod apps7;
pub mod center6;
pub mod dash6;
pub mod devices;
pub mod eac;
pub mod everyday;
pub mod fixes;
pub mod gear;
pub mod frame7;
pub mod games7;
pub mod grids;
pub mod input7;
pub mod help7;
pub mod home7;
pub mod keyboard;
pub mod kit;
pub mod lab;
pub mod look;
pub mod look6;
pub mod look7;
pub mod look_qa;
pub mod network7;
pub mod order;
pub mod packs;
pub mod plural;
pub mod phone;
pub mod report;
pub mod sensors;
pub mod sound7;
pub mod space;
pub mod stage;
pub mod startup;
pub mod polish6;
pub mod redesign;
pub mod computer7;
pub mod safety;
pub mod system;
pub mod tour;
pub mod trouble;
pub mod ttests;
pub mod ui;
pub mod undo7;
pub mod updates;
pub mod wallpaper;
pub mod windows;

/// Every table, strings.rs first.
pub fn all() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> {
    crate::strings::STRINGS
        .iter()
        .chain(apply6::STRINGS)
        .chain(apps::STRINGS)
        .chain(center6::STRINGS)
        .chain(dash6::STRINGS)
        .chain(eac::STRINGS)
        .chain(frame7::STRINGS)
        .chain(grids::STRINGS)
        .chain(look::STRINGS)
        .chain(look6::STRINGS)
        .chain(look7::STRINGS)
        .chain(look_qa::STRINGS)
        .chain(system::STRINGS)
        .chain(ui::STRINGS)
        .chain(wallpaper::STRINGS)
        .chain(polish6::STRINGS)
        .chain(trouble::STRINGS)
        .chain(ttests::STRINGS)
        .chain(sensors::STRINGS)
        .chain(report::STRINGS)
        .chain(redesign::STRINGS)
        .chain(stage::STRINGS)
        .chain(keyboard::STRINGS)
        .chain(windows::STRINGS)
        .chain(phone::STRINGS)
        .chain(devices::STRINGS)
        .chain(gear::STRINGS)
        .chain(everyday::STRINGS)
        .chain(startup::STRINGS)
        .chain(space::STRINGS)
        .chain(updates::STRINGS)
        .chain(safety::STRINGS)
        .chain(packs::STRINGS)
        .chain(lab::STRINGS)
        .chain(tour::STRINGS)
        .chain(order::STRINGS)
        .chain(fixes::STRINGS)
        .chain(kit::STRINGS)
        .chain(undo7::STRINGS)
        .chain(input7::STRINGS)
        .chain(sound7::STRINGS)
        .chain(games7::STRINGS)
        .chain(computer7::STRINGS)
        .chain(home7::STRINGS)
        .chain(help7::STRINGS)
        .chain(apps7::STRINGS)
        .chain(network7::STRINGS)
}
