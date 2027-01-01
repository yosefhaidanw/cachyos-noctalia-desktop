//! Andalus Center core (docs/10-andalus-platform-plan.md).
//!
//! Everything here runs as the user and only *reads* the system: the catalog of apps and presets,
//! profiles (what a machine should look like), tweaks (typed system/desktop settings, each with a
//! read-only `check`), a probe of the installed system, and the [`plan::Plan`] that turns a
//! profile into the list of changes that would be needed. Changes are made later by the restricted
//! root helper (phase 3); nothing in this crate writes outside `~/.local/state/andalus`.
/// `t!("key", "English {} template", arg, …)`: an engine text ([`l10n::Text`]) whose template
/// `template.<key>` the translation files may translate; each argument is anything that converts
/// into an [`l10n::Arg`] (strings and numbers become [`l10n::Arg::Code`]).
#[macro_export]
macro_rules! t {
    ($key:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        $crate::l10n::Text { key: $key, en: $en, args: vec![$($crate::l10n::Arg::from($arg)),*] }
    };
}

pub mod anticheat;
pub mod apply;
pub mod brightness;
pub mod audio;
pub mod catalog;
pub mod cities;
pub mod data;
pub mod datacheck;
pub mod drivers;
pub mod eac;
pub mod gamedb;
pub mod gameready;
pub mod gameword;
pub mod gear;
pub mod guard;
pub mod guide;
pub mod hardware;
pub mod heroic;
pub mod health;
pub mod hosts;
pub mod idle;
pub mod firststep;
pub mod installed;
pub mod instep;
pub mod job;
pub mod journal;
pub mod kconfig;
pub mod keep;
pub mod paclog;
pub mod part;
mod kdebus;
pub mod keyboard;
pub mod keylight;
pub mod l10n;
pub mod lab;
pub mod langkeys;
pub mod listen;
pub mod link;
pub mod live;
pub mod login;
pub mod look;
pub mod opens;
pub mod lock;
pub mod pack;
pub mod pclang;
pub mod phone;
pub mod plain;
pub mod plan;
pub mod printing;
pub mod pointer;
pub mod powermode;
pub mod procs;
pub mod profile;
pub mod reach;
pub mod report;
pub mod named;
pub mod news;
pub mod nightlight;
pub mod now;
pub mod roles;
#[doc(hidden)]
pub mod say;
pub mod scratch;
pub mod safetynet;
pub mod screenguard;
pub mod screens;
pub mod scrub;
pub mod sensors;
pub mod settings;
pub mod shape;
pub mod shell;
pub mod space;
pub mod startup;
pub mod state;
pub mod steamlib;
pub mod symptom;
pub mod sysupdates;
pub mod system;
pub mod tailscale;
pub mod times;
pub mod tour;
pub mod told;
pub mod trouble;
pub mod ttest;
pub mod tweaks;
pub mod updates;
pub mod windisk;
pub mod wishes;
pub mod winexe;

pub type Result<T> = std::result::Result<T, String>;
