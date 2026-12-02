//! Tests of the wiring in `AppPaths::init` that need a process of their
//! own (`init` resolves once per process): the child runs this very test
//! binary on one test, with the environment under the parent's control.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::AppPaths;

const CHILD_ENV: &str = "DASH_INIT_TESTS_CHILD";
const CHILD_TEST: &str = "paths::init_tests::child_init";

/// Child half: resolve the roots and print the cache root. A refused root
/// panics, which the parent reads from the exit status and stderr.
#[test]
fn child_init() {
    if std::env::var_os(CHILD_ENV).is_none() {
        return;
    }
    println!("CACHE={}", AppPaths::init().cache_dir().display());
}

fn run_child(exe: &Path, envs: &[(&str, &Path)], unset: &[&str]) -> Output {
    let mut cmd = Command::new(exe);
    cmd.args(["--exact", CHILD_TEST, "--nocapture"])
        .env(CHILD_ENV, "1");
    for (key, value) in envs {
        cmd.env(key, value);
    }
    for key in unset {
        cmd.env_remove(key);
    }
    cmd.output().expect("run the child test process")
}

fn scratch_under_target() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    // `<target>/<profile>/deps/<bin>`: a scratch directory beside the
    // profile directories, on the same file system as the binary (so it
    // can be hard-linked).
    let target = exe.parent().and_then(Path::parent).and_then(Path::parent);
    let dir = target
        .expect("a binary under <target>/<profile>/deps")
        .join(format!(
            "init-tests-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fake_home(scratch: &Path) -> PathBuf {
    let home = scratch.join("home");
    for dir in ["config", "data", "state", "cache"] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    home
}

fn xdg(home: &Path) -> Vec<(&'static str, PathBuf)> {
    vec![
        ("HOME", home.to_path_buf()),
        ("XDG_CONFIG_HOME", home.join("config")),
        ("XDG_DATA_HOME", home.join("data")),
        ("XDG_STATE_HOME", home.join("state")),
        ("XDG_CACHE_HOME", home.join("cache")),
    ]
}

fn as_refs<'a>(pairs: &'a [(&'static str, PathBuf)]) -> Vec<(&'static str, &'a Path)> {
    pairs.iter().map(|(k, v)| (*k, v.as_path())).collect()
}

/// Without `DASHBOARD_STATE_DIR` the real `init` resolves a per-process
/// root under `test-roots`, which is gone after the process exits.
#[test]
fn init_without_an_override_resolves_under_test_roots() {
    let out = run_child(
        &std::env::current_exe().unwrap(),
        &[],
        &["DASHBOARD_STATE_DIR"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    let cache = text
        .lines()
        .find_map(|l| l.strip_prefix("CACHE="))
        .expect("child printed its cache root");
    let cache = Path::new(cache);
    assert!(
        cache.components().any(|c| c.as_os_str() == "test-roots"),
        "{}",
        cache.display()
    );
    assert!(!cache.exists(), "the root outlived its process");
}

/// A test root whose parent lies inside a real root is refused before
/// anything is created or swept there. The binary is hard-linked to
/// `<fake real cache root>/target/<profile>/deps/`, so that its derived
/// `test-roots` parent is inside the fake home's real cache root.
#[test]
fn a_test_root_parent_inside_a_real_root_panics_before_creating_anything() {
    let scratch = scratch_under_target();
    let home = fake_home(&scratch);
    let real_cache = home.join("cache/my-dashboard");
    let deps = real_cache.join("target/debug/deps");
    std::fs::create_dir_all(&deps).unwrap();
    let exe = deps.join("probe");
    std::fs::hard_link(std::env::current_exe().unwrap(), &exe)
        .expect("hard-link the test binary next to the target directory");
    let vars = xdg(&home);
    let out = run_child(&exe, &as_refs(&vars), &["DASHBOARD_STATE_DIR"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the child should panic");
    assert!(
        stderr.contains("the test root's parent") && stderr.contains("lies inside"),
        "{stderr}"
    );
    assert!(
        !real_cache.join("target/test-roots").exists(),
        "a directory was created inside the real root"
    );
    std::fs::remove_dir_all(&scratch).unwrap();
}

/// Every resolved root is checked: an override inside a real root panics
/// and names the variable.
#[test]
fn an_override_inside_a_real_root_panics_naming_the_variable() {
    let scratch = scratch_under_target();
    let home = fake_home(&scratch);
    let inside = home.join("data/my-dashboard/sub");
    let mut vars = xdg(&home);
    vars.push(("DASHBOARD_STATE_DIR", inside.clone()));
    let out = run_child(&std::env::current_exe().unwrap(), &as_refs(&vars), &[]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the child should panic");
    assert!(stderr.contains("DASHBOARD_STATE_DIR"), "{stderr}");
    assert!(!inside.exists());
    std::fs::remove_dir_all(&scratch).unwrap();
}

/// docs/0088 D2: `use_dev_profile()` is the first statement of each
/// binary's `main`, so it runs before anything reads the roots. (The
/// panic when it does not is the runtime half.)
#[test]
fn use_dev_profile_is_the_first_statement_of_each_main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    for relative in [
        "../app/src/main.rs",
        "../debug/src/bin/dashboard-debug/main.rs",
        "../agent/src/bin/dashboard-agent-mcp.rs",
    ] {
        let source = std::fs::read_to_string(manifest.join(relative)).unwrap();
        let main = source
            .find("fn main(")
            .unwrap_or_else(|| panic!("{relative} has no fn main"));
        let body = &source[main..];
        let open = body.find('{').expect("main has a body");
        let first = body[open + 1..].trim_start();
        assert!(
            first.starts_with("AppPaths::use_dev_profile();")
                || first.starts_with("dashboard_core::AppPaths::use_dev_profile();"),
            "{relative}: the first statement of main is not use_dev_profile()"
        );
    }
}
