//! No sealed path may reach a real one (docs/0088 D3).
//!
//! A sealed process computes where the real app's roots are (the release
//! arm of the same resolution, with both possible runtime roots) and
//! refuses a path that equals one, lies inside one or contains one.
//! Paths are compared by components after resolving symlinks in the part
//! that exists, ignoring case on macOS. Pure functions of an identity, a
//! platform, the OS folders and the runtime variable.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use super::resolve::{APP_DIR_NAME, OsFolders, Platform, Roots, try_os_roots};
use crate::identity::Identity;

/// How a path relates to a real root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Equal,
    Inside,
    Contains,
}

/// The real app's roots: the release arm of the resolution, with the
/// runtime root both from `XDG_RUNTIME_DIR` and from the state fallback.
/// Roots the OS cannot resolve (no home, a minimal container) are skipped:
/// there is nothing real to protect there.
pub fn real_roots(
    platform: Platform,
    folders: &OsFolders,
    runtime_var: Option<&Path>,
) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for var in [runtime_var, None] {
        let Ok(Roots {
            config,
            data,
            state,
            cache,
            runtime,
        }) = try_os_roots(platform, folders, var, APP_DIR_NAME)
        else {
            continue;
        };
        all.extend([config, data, state, cache, runtime]);
    }
    all.sort();
    all.dedup();
    all
}

/// Components of `path` after resolving symlinks in the part that
/// exists (the rest is taken as written), lower-cased on macOS.
///
/// The raw path is walked component by component and every existing
/// prefix is canonicalised before the next component is applied, so a
/// `..` after a symlink goes to the link target's parent, as the OS does,
/// not to the link's lexical parent.
fn normalize(path: &Path, platform: Platform) -> Vec<OsString> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut current = PathBuf::new();
    let mut exists = true;
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                current.pop();
            }
            Component::Normal(name) => {
                current.push(name);
                if exists {
                    match current.canonicalize() {
                        Ok(real) => current = real,
                        Err(_) => exists = false,
                    }
                }
            }
            other => current.push(other.as_os_str()),
        }
    }
    let mut parts: Vec<OsString> = current
        .components()
        .map(|c| c.as_os_str().to_os_string())
        .collect();
    if platform == Platform::MacOs {
        for part in &mut parts {
            *part = part.to_string_lossy().to_lowercase().into();
        }
    }
    parts
}

fn relation(path: &[OsString], real: &[OsString]) -> Option<Relation> {
    if path == real {
        Some(Relation::Equal)
    } else if path.starts_with(real) {
        Some(Relation::Inside)
    } else if real.starts_with(path) {
        Some(Relation::Contains)
    } else {
        None
    }
}

/// How `path` relates to the real roots, if it does. `what` names the
/// input in the error. A release identity always passes: the guard is for
/// sealed processes.
pub fn check(
    identity: Identity,
    platform: Platform,
    folders: &OsFolders,
    runtime_var: Option<&Path>,
    what: &str,
    path: &Path,
) -> Result<(), String> {
    if identity == Identity::Release {
        return Ok(());
    }
    let normalized = normalize(path, platform);
    for real in real_roots(platform, folders, runtime_var) {
        if let Some(kind) = relation(&normalized, &normalize(&real, platform)) {
            let how = match kind {
                Relation::Equal => "is",
                Relation::Inside => "lies inside",
                Relation::Contains => "contains",
            };
            return Err(format!(
                "{what} {} {how} the real app's folder {}; a sealed (debug) process never reaches the installed app (docs/0088 D3)",
                path.display(),
                real.display()
            ));
        }
    }
    Ok(())
}

/// [`check`] for a root-like input, panicking on a violation.
pub fn assert_clear(
    identity: Identity,
    platform: Platform,
    folders: &OsFolders,
    runtime_var: Option<&Path>,
    what: &str,
    path: &Path,
) {
    if let Err(message) = check(identity, platform, folders, runtime_var, what, path) {
        panic!("{message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folders(base: &Path) -> OsFolders {
        OsFolders {
            config: Some(base.join("config")),
            data_local: Some(base.join("data")),
            state: Some(base.join("state")),
            cache: Some(base.join("cache")),
        }
    }

    fn run(base: &Path, runtime: Option<&Path>, path: &Path) -> Result<(), String> {
        check(
            Identity::Debug,
            Platform::Linux,
            &folders(base),
            runtime,
            "X",
            path,
        )
    }

    #[test]
    fn each_real_root_a_child_and_a_parent_are_refused() {
        let base = Path::new("/h");
        let runtime = Path::new("/run/user/1");
        for real in [
            "/h/config/my-dashboard",
            "/h/data/my-dashboard",
            "/h/state/my-dashboard",
            "/h/cache/my-dashboard",
            "/run/user/1/my-dashboard",
            "/h/state/my-dashboard/runtime",
        ] {
            let real = Path::new(real);
            assert!(run(base, Some(runtime), real).is_err(), "{real:?}");
            assert!(run(base, Some(runtime), &real.join("x/y")).is_err());
        }
        // A parent of a real root.
        assert!(run(base, Some(runtime), Path::new("/h/cache")).is_err());
        assert!(run(base, Some(runtime), Path::new("/h")).is_err());
        assert!(run(base, Some(runtime), Path::new("/")).is_err());
    }

    #[test]
    fn the_dev_profile_and_unrelated_paths_pass() {
        let base = Path::new("/h");
        let runtime = Path::new("/run/user/1");
        for ok in [
            "/h/cache/my-dashboard-dev",
            "/h/cache/my-dashboard-dev/x",
            "/run/user/1/my-dashboard-dev",
            "/elsewhere/my-dashboard",
            "/w/target/test-roots/1-ab",
        ] {
            assert_eq!(run(base, Some(runtime), Path::new(ok)), Ok(()), "{ok}");
        }
    }

    #[test]
    fn the_state_runtime_fallback_is_a_real_root_too() {
        // XDG_RUNTIME_DIR is unset in this process, set in the app's:
        // both runtime roots count.
        let base = Path::new("/h");
        assert!(run(base, None, Path::new("/run/user/1/my-dashboard")).is_ok());
        assert!(
            run(
                base,
                Some(Path::new("/run/user/1")),
                Path::new("/h/state/my-dashboard/runtime")
            )
            .is_err()
        );
    }

    #[test]
    fn release_always_passes() {
        let base = Path::new("/h");
        let r = check(
            Identity::Release,
            Platform::Linux,
            &folders(base),
            None,
            "X",
            Path::new("/h/cache/my-dashboard"),
        );
        assert_eq!(r, Ok(()));
    }

    #[test]
    fn macos_ignores_case_and_linux_does_not() {
        let base = Path::new("/h");
        let upper = Path::new("/H/Cache/My-Dashboard");
        let mac = check(
            Identity::Debug,
            Platform::MacOs,
            &OsFolders {
                config: Some("/h/config".into()),
                data_local: Some("/h/data".into()),
                state: None,
                cache: Some("/h/cache".into()),
            },
            None,
            "X",
            upper,
        );
        assert!(mac.is_err());
        assert_eq!(run(base, None, upper), Ok(()));
    }

    #[test]
    fn dot_dot_cannot_hide_a_real_root() {
        let base = Path::new("/h");
        assert!(run(base, None, Path::new("/w/../h/cache/my-dashboard")).is_err());
    }

    #[test]
    fn a_symlink_followed_by_dot_dot_goes_to_the_targets_parent() {
        let scratch = scratch_dir("dotdot");
        // `link` points into the real root; `link/..` is the real root's
        // parent (the OS), not the scratch directory (lexically).
        let real = scratch.join("cache/my-dashboard/inner");
        std::fs::create_dir_all(&real).unwrap();
        let link = scratch.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        // `link/..` is `<scratch>/cache/my-dashboard`: the real root itself.
        assert!(run(&scratch, None, &link.join("..")).is_err());
        // `link/../x` lies inside it.
        assert!(run(&scratch, None, &link.join("../x")).is_err());
        // The lexical reading, `<scratch>/x`, is fine.
        assert_eq!(run(&scratch, None, &scratch.join("x")), Ok(()));
        std::fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn folders_that_cannot_be_resolved_leave_no_real_roots() {
        assert!(real_roots(Platform::Linux, &OsFolders::default(), None).is_empty());
        assert!(real_roots(Platform::MacOs, &OsFolders::default(), None).is_empty());
        // So nothing is refused, and nothing panics.
        let r = check(
            Identity::Debug,
            Platform::Linux,
            &OsFolders::default(),
            None,
            "X",
            Path::new("/anywhere"),
        );
        assert_eq!(r, Ok(()));
        // All or nothing, as the release arm itself: a partial set names
        // no complete root.
        let partial = OsFolders {
            cache: Some("/h/cache".into()),
            ..OsFolders::default()
        };
        assert!(real_roots(Platform::Linux, &partial, None).is_empty());
    }

    fn scratch_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dash-guard-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_symlink_to_a_real_root_is_refused() {
        let scratch = std::env::temp_dir().join(format!(
            "dash-guard-symlink-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let real = scratch.join("cache/my-dashboard");
        std::fs::create_dir_all(&real).unwrap();
        let link = scratch.join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let base = &scratch;
        // The link, and a path below it that does not exist yet.
        assert!(run(base, None, &link).is_err());
        assert!(run(base, None, &link.join("new/dir")).is_err());
        // A link to a parent of a real root is refused as a containing path.
        let up = scratch.join("up");
        std::os::unix::fs::symlink(scratch.join("cache"), &up).unwrap();
        assert!(run(base, None, &up).is_err());
        std::fs::remove_dir_all(&scratch).unwrap();
    }
}
