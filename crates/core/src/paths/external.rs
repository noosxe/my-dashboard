//! Paths that come from outside the process (docs/0088 D3).
//!
//! Besides the storage roots, a sealed process takes paths from the
//! environment, the command line and files: the fixture directory, the
//! MCP binary's `--runtime-dir`, the socket and token a bridge client
//! connects to, the debug-session directory, the judge panel's files and
//! the favicon export directory. None may equal a real root or lie inside
//! one. [`External`] holds what the check needs, so a site can use
//! [`External::from_env`] and a test can use made-up folders.

use std::path::{Path, PathBuf};

use super::guard;
use super::resolve::{OsFolders, Platform};
use crate::identity::{self, Identity};

/// The inputs of the real-root computation (docs/0088 D3).
#[derive(Clone, Debug)]
pub struct External {
    pub identity: Identity,
    pub platform: Platform,
    pub folders: OsFolders,
    pub runtime_var: Option<PathBuf>,
}

impl External {
    /// This process: its identity, platform, OS folders and
    /// `XDG_RUNTIME_DIR`.
    pub fn from_env() -> Self {
        Self {
            identity: identity::current(),
            platform: Platform::current(),
            folders: OsFolders::from_dirs(),
            runtime_var: std::env::var_os("XDG_RUNTIME_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
        }
    }

    /// `Err` with a message naming `what` when `path` reaches a real
    /// root. A release identity always passes.
    pub fn check(&self, what: &str, path: &Path) -> Result<(), String> {
        guard::check(
            self.identity,
            self.platform,
            &self.folders,
            self.runtime_var.as_deref(),
            what,
            path,
        )
    }

    /// [`check`](Self::check), panicking on a violation.
    pub fn assert_clear(&self, what: &str, path: &Path) {
        if let Err(message) = self.check(what, path) {
            panic!("{message}");
        }
    }
}

/// Panic when `path` (named `what` in the message) reaches a real root of
/// this machine. The check most sites need.
pub fn assert_clear(what: &str, path: &Path) {
    External::from_env().assert_clear(what, path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ext(identity: Identity) -> External {
        External {
            identity,
            platform: Platform::Linux,
            folders: OsFolders {
                config: Some("/h/config".into()),
                data_local: Some("/h/data".into()),
                state: Some("/h/state".into()),
                cache: Some("/h/cache".into()),
            },
            runtime_var: Some("/run/user/1".into()),
        }
    }

    #[test]
    fn a_sealed_check_refuses_real_roots_and_names_the_input() {
        let e = ext(Identity::Debug);
        let err = e
            .check("--runtime-dir", Path::new("/run/user/1/my-dashboard"))
            .unwrap_err();
        assert!(
            err.starts_with("--runtime-dir /run/user/1/my-dashboard is"),
            "{err}"
        );
        assert!(
            e.check("x", Path::new("/h/cache/my-dashboard/github"))
                .is_err()
        );
        assert!(e.check("x", Path::new("/h/cache/my-dashboard-dev")).is_ok());
    }

    #[test]
    #[should_panic(expected = "the real app's folder")]
    fn assert_clear_panics_on_a_real_root() {
        ext(Identity::Debug).assert_clear("x", Path::new("/h/data/my-dashboard"));
    }

    #[test]
    fn release_is_never_refused() {
        assert!(
            ext(Identity::Release)
                .check("x", Path::new("/h/data/my-dashboard"))
                .is_ok()
        );
    }
}
