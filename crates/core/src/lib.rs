//! my-dashboard core: module framework, navigation, home grid, app shell.

// Tests run only with debug assertions on (docs/0088 D8): a build that
// switches them off has release semantics and would reach the real app.
#[cfg(all(test, not(debug_assertions)))]
compile_error!(
    "tests must run in a debug build with debug assertions on; a release build is the real app (docs/0088 D8)"
);

pub mod app_db;
mod app_db_name;
pub mod data_color;
pub mod fixture_control;
pub mod freshness;
pub mod home;
pub mod identity;
pub mod logging;
pub mod module;
pub mod nav;
pub mod panes;
pub mod paths;
pub mod registry;
pub mod settings;
pub mod shell;
pub mod status;
pub mod store;
pub(crate) mod theme_presets;
#[cfg(test)]
mod theme_refresh_tests;
pub mod toast_placement;
pub mod toasts;
pub mod ui;
pub mod url_opener;
pub mod usage_analytics;
pub mod usage_records;
pub mod write_log;

pub use module::{Module, ModuleEntry, ModuleMeta};
pub use nav::{Crumb, Navigator, Page};
pub use paths::AppPaths;
pub use registry::ModuleRegistry;
pub use shell::{DashboardShell, ShellState};
pub use store::{DebouncedSave, load_json, save_json_atomic};
