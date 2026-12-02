//! OS-appropriate storage roots (docs/0004 §4.1).
//!
//! Linux: the four XDG roots (`$XDG_{CONFIG,DATA,STATE,CACHE}_HOME`).
//! macOS: native locations — config/data in `~/Library/Application
//! Support`, cache in `~/Library/Caches`; state has no native slot
//! (`dirs::state_dir()` is `None` there), so it falls back to the data
//! root (decision 0004 Q2 — native locations, not Zed's
//! `~/.local/state` deviation).
//!
//! `DASHBOARD_STATE_DIR` redirects all roots under itself
//! (`{root}/{config,data,state,cache,runtime}`) for tests, dev runs and
//! Nix isolation — same shape as Zed's `set_custom_data_dir`.
//!
//! The runtime root (docs/0010 D2) is the volatile per-user slot for the
//! debug bridge's socket + token: `$XDG_RUNTIME_DIR/my-dashboard` on Linux,
//! with the state root as fallback when the session has no runtime dir.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::identity;

pub mod external;
pub mod guard;
#[cfg(test)]
mod init_tests;
mod resolve;
mod test_root;

pub use external::External;
pub use resolve::{Inputs, OsFolders, Platform, Roots, os_roots, resolve, try_os_roots};

const STATE_DIR_ENV: &str = "DASHBOARD_STATE_DIR";

static DEV_PROFILE: AtomicBool = AtomicBool::new(false);
static ROOTS_READ: AtomicBool = AtomicBool::new(false);

pub struct AppPaths {
    config: PathBuf,
    data: PathBuf,
    state: PathBuf,
    cache: PathBuf,
    runtime: PathBuf,
}

impl AppPaths {
    /// Resolve once at startup, before any entity is built. Panics only
    /// if the OS cannot answer where the user's home is — same stance
    /// as Zed's `crates/paths`.
    pub fn init() -> &'static AppPaths {
        static PATHS: OnceLock<AppPaths> = OnceLock::new();
        PATHS.get_or_init(|| {
            ROOTS_READ.store(true, Ordering::SeqCst);
            let dev_profile = DEV_PROFILE.load(Ordering::SeqCst);
            let non_empty = |v: std::ffi::OsString| (!v.is_empty()).then(|| PathBuf::from(v));
            let override_dir = std::env::var_os(STATE_DIR_ENV).and_then(non_empty);
            // The same inputs the external-path checks use (docs/0088 D3),
            // so the two cannot drift.
            let External {
                identity,
                platform,
                folders,
                runtime_var,
            } = External::from_env();
            let check = |what: &str, path: &Path| {
                guard::assert_clear(
                    identity,
                    platform,
                    &folders,
                    runtime_var.as_deref(),
                    what,
                    path,
                )
            };
            // Only a sealed process with neither an override nor the dev
            // profile needs a test root. Its parent is checked before
            // anything is created there (a `TMPDIR` inside a real root).
            let sealed_root =
                (identity == identity::Identity::Debug && override_dir.is_none() && !dev_profile)
                    .then(|| {
                        test_root::get(&|parent| {
                            check("the test root's parent (TMPDIR or target)", parent)
                        })
                        .to_path_buf()
                    });
            let roots = resolve(&Inputs {
                identity,
                platform,
                folders: &folders,
                runtime_var: runtime_var.clone(),
                override_dir: override_dir.clone(),
                dev_profile,
                sealed_root,
            });
            let source = if override_dir.is_some() {
                STATE_DIR_ENV
            } else if dev_profile {
                "the dev profile"
            } else {
                "the test root"
            };
            for (name, root) in [
                ("config", &roots.config),
                ("data", &roots.data),
                ("state", &roots.state),
                ("cache", &roots.cache),
                ("runtime", &roots.runtime),
            ] {
                check(&format!("{source} ({name} root)"), root);
            }
            Self::from_roots(roots)
        })
    }

    /// Choose the dev profile for this process (docs/0088 D2): the
    /// `my-dashboard-dev` OS folders instead of a per-process test root.
    /// It is the first statement of the app, `dashboard-debug` and
    /// `dashboard-agent-mcp` mains. A release build ignores it and always
    /// resolves the real folders; `DASHBOARD_STATE_DIR` still wins.
    ///
    /// Panics when the roots were already read: the process would be
    /// using a test root while believing it has the dev profile.
    pub fn use_dev_profile() {
        assert!(
            !ROOTS_READ.load(Ordering::SeqCst),
            "AppPaths::use_dev_profile() must run before AppPaths::init() (docs/0088 D2)"
        );
        DEV_PROFILE.store(true, Ordering::SeqCst);
    }

    fn from_roots(roots: Roots) -> AppPaths {
        AppPaths {
            config: roots.config,
            data: roots.data,
            state: roots.state,
            cache: roots.cache,
            runtime: roots.runtime,
        }
    }

    /// Roots under one directory (`{root}/{config,data,state,cache,runtime}`).
    #[cfg(test)]
    fn under(root: PathBuf) -> AppPaths {
        Self::from_roots(resolve::under(&root))
    }

    pub fn config_dir(&self) -> &Path {
        &self.config
    }

    pub fn data_dir(&self) -> &Path {
        &self.data
    }

    /// Log directory `<data>/logs` (docs/0008 D4) — app-level diagnostics,
    /// not module state and not re-derivable cache; bounded by the rotation
    /// cap. Created by the logging init (flexi_logger `FileSpec` creates the
    /// directory on demand).
    pub fn logs_dir(&self) -> PathBuf {
        self.data.join("logs")
    }

    pub fn state_dir(&self) -> &Path {
        &self.state
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache
    }

    /// Volatile per-user root for the debug bridge socket + token
    /// (docs/0010 D2). Created by the debug server on demand.
    pub fn runtime_dir(&self) -> &Path {
        &self.runtime
    }

    /// App settings file (`<state>/settings.json`, docs/0006 §4.4).
    pub fn settings_file(&self) -> PathBuf {
        self.state.join("settings.json")
    }

    /// User theme files (`<config>/themes/`, docs/0025 D1). Created on
    /// demand by the theme watcher.
    pub fn themes_dir(&self) -> PathBuf {
        self.config.join("themes")
    }

    /// Shell UI state file (`<state>/shell.json`, docs/0004 §4.3).
    pub fn shell_state_file(&self) -> PathBuf {
        self.state.join("shell.json")
    }
    /// Per-module data directory `<data>/modules/<sanitized-id>/`,
    /// created on demand. Ids are stable module keys, not user input,
    /// but sanitize anyway so a bad id can never escape the root.
    pub fn module_data_dir(&self, id: &str) -> PathBuf {
        let dir = self.data.join("modules").join(sanitize_id(id));
        if let Err(err) = std::fs::create_dir_all(&dir) {
            log::warn!("failed to create module data dir {}: {err}", dir.display());
        }
        dir
    }

    /// Per-module settings directory `<state>/modules/<sanitized-id>/`
    /// (docs/0006 Q3) — settings are user state, not data; mirror of
    /// [`Self::module_data_dir`], created on demand.
    pub fn module_state_dir(&self, id: &str) -> PathBuf {
        let dir = self.state.join("modules").join(sanitize_id(id));
        if let Err(err) = std::fs::create_dir_all(&dir) {
            log::warn!("failed to create module state dir {}: {err}", dir.display());
        }
        dir
    }
}

/// `[A-Za-z0-9-]`; everything else collapses to `-`.
fn sanitize_id(id: &str) -> String {
    let sanitized: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if sanitized.is_empty() {
        "module".into()
    } else {
        sanitized
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "use_dev_profile() must run before")]
    fn use_dev_profile_after_the_roots_were_read_panics() {
        AppPaths::init();
        AppPaths::use_dev_profile();
    }

    #[test]
    fn env_override_redirects_all_roots() {
        let paths = AppPaths::under(PathBuf::from("/tmp/dash-test-root"));
        assert_eq!(paths.config_dir(), Path::new("/tmp/dash-test-root/config"));
        assert_eq!(paths.data_dir(), Path::new("/tmp/dash-test-root/data"));
        assert_eq!(paths.state_dir(), Path::new("/tmp/dash-test-root/state"));
        assert_eq!(paths.cache_dir(), Path::new("/tmp/dash-test-root/cache"));
        assert_eq!(
            paths.runtime_dir(),
            Path::new("/tmp/dash-test-root/runtime")
        );
    }

    #[test]
    fn logs_dir_lives_under_data_root() {
        // docs/0008 D4: app-level diagnostics, deliberately under data (not
        // state or cache — logs are neither user state nor re-derivable).
        let paths = AppPaths::under(PathBuf::from("/tmp/dash-test-root"));
        assert_eq!(paths.logs_dir(), Path::new("/tmp/dash-test-root/data/logs"));
    }

    #[test]
    fn shell_state_file_lives_in_state_root() {
        let paths = AppPaths::under(PathBuf::from("/tmp/dash-test-root"));
        assert_eq!(
            paths.shell_state_file(),
            Path::new("/tmp/dash-test-root/state/shell.json")
        );
    }

    #[test]
    fn settings_file_lives_in_state_root() {
        let paths = AppPaths::under(PathBuf::from("/tmp/dash-test-root"));
        assert_eq!(
            paths.settings_file(),
            Path::new("/tmp/dash-test-root/state/settings.json")
        );
    }

    #[test]
    fn module_state_dir_mirrors_data_dir_layout() {
        let root = std::env::temp_dir().join(format!(
            "dash-paths-test-module-state-{}",
            std::process::id()
        ));
        let paths = AppPaths::under(root.clone());
        let dir = paths.module_state_dir("../notes evil/..");
        assert!(dir.starts_with(root.join("state/modules")));
        assert_eq!(
            dir.file_name().unwrap().to_str().unwrap(),
            "---notes-evil---"
        );
        assert!(dir.is_dir(), "module state dir must be created on demand");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn module_data_dir_is_sanitized_and_created() {
        let root = std::env::temp_dir().join(format!(
            "dash-paths-test-module-data-{}",
            std::process::id()
        ));
        let paths = AppPaths::under(root.clone());
        let dir = paths.module_data_dir("../notes evil/..");
        assert!(dir.starts_with(root.join("data/modules")));
        assert_eq!(
            dir.file_name().unwrap().to_str().unwrap(),
            "---notes-evil---"
        );
        assert!(dir.is_dir(), "module data dir must be created on demand");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn empty_id_sanitizes_to_module() {
        assert_eq!(sanitize_id(""), "module");
        assert_eq!(sanitize_id("---"), "---");
    }
}
