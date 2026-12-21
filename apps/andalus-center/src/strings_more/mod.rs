//! Further string tables, one file per area so parallel work does not collide in strings.rs.
pub mod apply6;
pub mod apps;
pub mod eac;
pub mod grids;
pub mod look;
pub mod look_qa;
pub mod plural;
pub mod system;
pub mod ui;
pub mod wallpaper;

/// Every table, strings.rs first.
pub fn all() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> {
    crate::strings::STRINGS.iter().chain(apply6::STRINGS).chain(apps::STRINGS).chain(eac::STRINGS).chain(grids::STRINGS).chain(look::STRINGS).chain(look_qa::STRINGS).chain(system::STRINGS).chain(ui::STRINGS).chain(wallpaper::STRINGS)
}
