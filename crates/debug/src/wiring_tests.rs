//! The composed entry points of the D3 checks (docs/0088 §5), each run in a
//! process of its own with a made-up home: the child runs this test binary
//! on one test, the parent reads the exit status and stderr. They fail if a
//! call to the check is deleted from `panel::run`, `bridge_endpoint_here`
//! or `read_record_here`, which the pure-helper tests cannot see.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CHILD_ENV: &str = "DASH_WIRING_CHILD_CASE";
const CHILD_TEST: &str = "wiring_tests::child";

/// Child half: run the entry point the case names, with paths from
/// `DASH_WIRING_PATH`.
#[test]
fn child() {
    let Ok(case) = std::env::var(CHILD_ENV) else {
        return;
    };
    let path = PathBuf::from(std::env::var("DASH_WIRING_PATH").unwrap());
    match case.as_str() {
        "panel-judges" => {
            let invocation = crate::panel::PanelInvocation {
                image: "/nonexistent/frame.png".into(),
                label: "x".into(),
                out_dir: path.with_file_name("out"),
                judges_path: path,
                brief_path: None,
            };
            // The check runs before the image is looked at.
            let _ = crate::panel::run(&invocation);
        }
        "panel-out" => {
            let invocation = crate::panel::PanelInvocation {
                image: "/nonexistent/frame.png".into(),
                label: "x".into(),
                out_dir: path,
                judges_path: "/w/judges.json".into(),
                brief_path: None,
            };
            let _ = crate::panel::run(&invocation);
        }
        "bridge" => {
            let _ = crate::session::bridge_endpoint_here(&path);
        }
        "record" => {
            let _ = crate::session::read_record_here(&path);
        }
        other => panic!("unknown case {other}"),
    }
    println!("RETURNED");
}

struct Home {
    root: PathBuf,
}

impl Home {
    fn new(tag: &str) -> Self {
        let exe = std::env::current_exe().unwrap();
        let target = exe.parent().and_then(Path::parent).unwrap();
        let root = target.join(format!("wiring-{tag}-{}", std::process::id()));
        for dir in ["config", "data", "state", "cache"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        Self { root }
    }

    fn run(&self, case: &str, path: &Path) -> Output {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", CHILD_TEST, "--nocapture"])
            .env(CHILD_ENV, case)
            .env("DASH_WIRING_PATH", path)
            .env("HOME", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("XDG_STATE_HOME", self.root.join("state"))
            .env("XDG_CACHE_HOME", self.root.join("cache"))
            .env_remove("XDG_RUNTIME_DIR")
            .output()
            .expect("run the child test process")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn refused(out: &Output, what: &str) {
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{what} must panic: {err}");
    assert!(err.contains(what), "{err}");
    assert!(err.contains("the real app's folder"), "{err}");
}

fn passed(out: &Output) {
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("RETURNED"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_panel_refuses_a_judges_file_and_an_out_dir_in_the_real_app() {
    let home = Home::new("panel");
    let real = home.root.join("config/my-dashboard/judges.json");
    refused(&home.run("panel-judges", &real), "the panel's judges file");
    let real_out = home.root.join("cache/my-dashboard/panel");
    refused(
        &home.run("panel-out", &real_out),
        "the panel's output directory",
    );
    // The lineup's default place is not the app's folder.
    passed(&home.run(
        "panel-judges",
        &home.root.join("config/dashboard/panel-judges.json"),
    ));
}

#[test]
fn a_bridge_client_refuses_the_installed_apps_socket() {
    let home = Home::new("bridge");
    // No XDG_RUNTIME_DIR: the runtime root falls back under the state root.
    let real = home.root.join("state/my-dashboard/runtime");
    refused(&home.run("bridge", &real), "the bridge socket");
    passed(&home.run("bridge", &home.root.join("session/state/runtime")));
}

#[test]
fn a_record_naming_the_real_app_is_refused_when_read() {
    let home = Home::new("record");
    let dir = home.root.join("sessions/t");
    std::fs::create_dir_all(&dir).unwrap();
    let record = format!(
        r#"{{"name":"t","created_at":0,"binary":"/bin/app","size":[1,1],"app_pid":null,"sway_pid":null,"a11y_launcher_pids":[],"wayland_display":null,"state_dir":"{}","screen_reader_at_start":null,"frame_at_ready":null}}"#,
        home.root.join("state/my-dashboard").display()
    );
    std::fs::write(dir.join("session.json"), record).unwrap();
    refused(
        &home.run("record", &dir.join("session.json")),
        "the session record's state_dir",
    );
}
