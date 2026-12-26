//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod calc;
pub mod codes;
pub mod config;
pub mod date;
pub mod edit;
pub mod feeds;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod mode;
pub mod profile;
pub mod quickadd;
pub mod recovery;
pub mod release;
pub mod removal;
pub mod search;
pub mod standalone;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod toast;
pub mod tray_menu;
pub mod usage;

pub use smooth_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Wisp";
/// Internal namespaces. Kept apart from the legacy Wisp 0.5.0 profile and registry entries.
pub const APP_ID: &str = "WispDesktop";
/// Portable override for the data folder.
pub const HOME_VAR: &str = "WISP_HOME";
