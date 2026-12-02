//! The per-process root of a sealed process that has no override and no
//! dev profile (docs/0088 D2): `<target>/test-roots/<pid>-<nonce>`, mode
//! 0700, removed when the process exits, with older siblings swept.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

const ROOTS_DIR: &str = "test-roots";
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// This process's root, created on first use.
pub(super) fn get(check_parent: &dyn Fn(&Path)) -> &'static Path {
    ROOT.get_or_init(|| {
        let exe = std::env::current_exe().ok();
        let parent = parent_dir(exe.as_deref(), &std::env::temp_dir());
        check_parent(&parent);
        let root = create_in(&parent);
        // SAFETY: registering a plain `extern "C"` function.
        unsafe { libc::atexit(remove_at_exit) };
        root
    })
}

extern "C" fn remove_at_exit() {
    if let Some(root) = ROOT.get() {
        let _ = std::fs::remove_dir_all(root);
    }
}

/// `<target>/test-roots` for a binary run from `<target>/<profile>/deps/`
/// (or `<target>/<triple>/<profile>/deps/`); `<tmp>/test-roots`
/// otherwise (doctests, binaries run from elsewhere).
pub(super) fn parent_dir(exe: Option<&Path>, tmp: &Path) -> PathBuf {
    let from_deps = exe
        .and_then(Path::parent)
        .filter(|dir| dir.file_name().is_some_and(|n| n == "deps"))
        .and_then(Path::parent)
        .and_then(Path::parent);
    match from_deps {
        // Beside the profile dirs: `<target>/test-roots`, or
        // `<target>/<triple>/test-roots` for a cross build.
        Some(target) => target.join(ROOTS_DIR),
        None => tmp.join(ROOTS_DIR),
    }
}

/// Create a fresh `<pid>-<nonce>` root under `parent` (0700) and sweep
/// siblings older than a day.
pub(super) fn create_in(parent: &Path) -> PathBuf {
    sweep(parent, SystemTime::now(), MAX_AGE);
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = parent.join(format!("{}-{nonce:x}", std::process::id()));
    make_private_dir(&root)
        .unwrap_or_else(|err| panic!("cannot create the test root {}: {err}", root.display()));
    root
}

fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// Remove entries of `parent` last modified more than `max_age` before
/// `now`. The root's own mtime is its age: a process that runs longer
/// than `max_age` without touching its root's top level looks stale to a
/// sibling's sweep and loses its root. Test runs are far shorter.
pub(super) fn sweep(parent: &Path, now: SystemTime, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > max_age);
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn deps_binary_roots_under_target() {
        let exe = Path::new("/w/target/debug/deps/x-1");
        assert_eq!(
            parent_dir(Some(exe), Path::new("/t")),
            Path::new("/w/target/test-roots")
        );
    }

    #[test]
    fn other_binaries_use_the_temp_dir() {
        let tmp = Path::new("/t");
        assert_eq!(
            parent_dir(Some(Path::new("/w/target/debug/app")), tmp),
            Path::new("/t/test-roots")
        );
        assert_eq!(parent_dir(None, tmp), Path::new("/t/test-roots"));
    }

    #[test]
    fn create_makes_a_private_pid_named_dir_and_sweeps_old_siblings() {
        let parent = get_scratch("create");
        let old = parent.join("old");
        std::fs::create_dir_all(&old).unwrap();
        let fresh = parent.join("fresh");
        std::fs::create_dir_all(&fresh).unwrap();
        // Treat "now" as two days ahead: both siblings count as old…
        sweep(&parent, SystemTime::now() + 2 * MAX_AGE, MAX_AGE);
        assert!(!old.exists() && !fresh.exists());
        // …and with the real clock a fresh one survives.
        std::fs::create_dir_all(&fresh).unwrap();
        let root = create_in(&parent);
        assert!(fresh.exists());
        let name = root.file_name().unwrap().to_str().unwrap().to_owned();
        assert!(name.starts_with(&format!("{}-", std::process::id())));
        let mode = std::fs::metadata(&root).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        std::fs::remove_dir_all(&parent).unwrap();
    }

    fn get_scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "dash-test-root-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Child half of the cleanup test: prints the root this process got.
    #[test]
    fn child_prints_its_root() {
        if std::env::var_os("DASH_TEST_ROOT_CHILD").is_none() {
            return;
        }
        println!("ROOT={}", get(&|_| {}).display());
    }

    #[test]
    fn a_child_process_root_is_gone_after_it_exits() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "paths::test_root::tests::child_prints_its_root",
                "--nocapture",
            ])
            .env("DASH_TEST_ROOT_CHILD", "1")
            .env_remove("DASHBOARD_STATE_DIR")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let root = text
            .lines()
            .find_map(|l| l.strip_prefix("ROOT="))
            .expect("child printed its root");
        let root = Path::new(root);
        assert!(root.to_string_lossy().contains("test-roots"));
        assert!(!root.exists(), "{} left behind", root.display());
    }
}
