//! Live debug session model (docs/0055 D1–D5): the pure half — record
//! shape, name validation, directory layout, sway config text. Process
//! spawning, zbus and signalling live in the CLI's `session` module
//! (D14: I/O in the thin bin layer).

use std::path::{Path, PathBuf};

/// A session name MUST match this shape (path safety, greppable
/// receipts — D1).
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        _ => return false,
    }
    let rest: usize = chars
        .filter(|c| !c.is_ascii_lowercase() && !c.is_ascii_digit() && *c != '-')
        .count();
    let len = name.chars().count();
    rest == 0 && len <= 32
}

/// The managed root all sessions live under (D1):
/// `$XDG_RUNTIME_DIR/dashboard-debug/sessions`, `/tmp` fallback.
pub fn sessions_root() -> PathBuf {
    sessions_root_checked(
        &dashboard_core::paths::External::from_env(),
        std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
    )
}

/// [`sessions_root`] with its inputs given. Panics in a sealed build when
/// the directory reaches the real app's folders (docs/0088 D3).
pub fn sessions_root_checked(
    external: &dashboard_core::paths::External,
    xdg: Option<&std::ffi::OsStr>,
) -> PathBuf {
    let root = sessions_root_from(xdg);
    external.assert_clear("the debug-session directory", &root);
    root
}

/// [`sessions_root`] with an explicit `XDG_RUNTIME_DIR` value, so the
/// redirect is testable without touching the environment.
pub fn sessions_root_from(xdg: Option<&std::ffi::OsStr>) -> PathBuf {
    let base = xdg
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("dashboard-debug").join("sessions")
}

/// Why `DASHBOARD_GITHUB_FIXTURE` cannot be passed on to a session's app:
/// a directory inside the real app's folders. The app panics on it at
/// startup, which a person would only see as a readiness timeout, so
/// `session start` asks first (docs/0088 D3). `None` for unset, empty,
/// `signed-out` and any other path.
pub fn fixture_env_refusal(
    external: &dashboard_core::paths::External,
    value: Option<&std::ffi::OsStr>,
) -> Option<String> {
    let value = value.filter(|v| !v.is_empty() && *v != "signed-out")?;
    external
        .check("DASHBOARD_GITHUB_FIXTURE", Path::new(value))
        .err()
}

/// [`read_record`], then refuse a record whose `state_dir` reaches the real
/// app's folders (docs/0088 D3), before any verb acts on it: `stop` would
/// otherwise remove what the record names. Panics in a sealed build.
pub fn read_record_vetted(
    path: &Path,
    external: &dashboard_core::paths::External,
) -> std::io::Result<Option<SessionRecord>> {
    let record = read_record(path)?;
    if let Some(record) = &record {
        assert_state_dir_clear(external, &record.state_dir);
    }
    Ok(record)
}

/// [`read_record_vetted`] for this process.
pub fn read_record_here(path: &Path) -> std::io::Result<Option<SessionRecord>> {
    read_record_vetted(path, &dashboard_core::paths::External::from_env())
}

/// What `stop` may remove: the session's own directory, and only when the
/// record's `state_dir` sits directly in it (`<session>/state`). A record
/// that points anywhere else removes nothing.
pub fn purge_target(session_dir: &Path, state_dir: &str) -> Option<PathBuf> {
    (Path::new(state_dir).parent() == Some(session_dir)).then(|| session_dir.to_path_buf())
}

/// The socket and token a bridge client is about to use under
/// `runtime_dir`, in that order. Panics in a sealed build when either lies
/// in the real app's folders, so a client can never reach the installed
/// app (docs/0088 D3).
pub fn bridge_endpoint(
    runtime_dir: &Path,
    external: &dashboard_core::paths::External,
) -> (PathBuf, PathBuf) {
    let socket = runtime_dir.join("debug.sock");
    let token = runtime_dir.join("debug.token");
    external.assert_clear("the bridge socket", &socket);
    external.assert_clear("the bridge token", &token);
    (socket, token)
}

/// [`bridge_endpoint`] for this process.
pub fn bridge_endpoint_here(runtime_dir: &Path) -> (PathBuf, PathBuf) {
    bridge_endpoint(runtime_dir, &dashboard_core::paths::External::from_env())
}

/// A session record's `state_dir`, which is read from a file and becomes
/// `DASHBOARD_STATE_DIR`. Panics in a sealed build when it reaches the
/// real app's folders.
pub fn assert_state_dir_clear(external: &dashboard_core::paths::External, state_dir: &str) {
    external.assert_clear("the session record's state_dir", Path::new(state_dir));
}

/// The on-disk record of one session (D1): everything later verbs must
/// reconstruct, everything the archaeology wanted. Written incrementally
/// during `start` (each milestone updates the file) so a crashed start is
/// still stoppable — hence the `Option` fields.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SessionRecord {
    pub name: String,
    pub created_at: u64,
    /// Absolute path of the app binary the session spawned.
    pub binary: String,
    /// Headless output size, `--size WxH`.
    pub size: (u32, u32),
    pub app_pid: Option<u32>,
    pub sway_pid: Option<u32>,
    /// PIDs of a11y bus launchers this session spawned (empty when the
    /// dev shell's bus was already up — D3 kill discipline).
    pub a11y_launcher_pids: Vec<u32>,
    /// The `wayland-N` socket headless sway created (never assumed).
    pub wayland_display: Option<String>,
    /// The `DASHBOARD_STATE_DIR` the app runs under.
    pub state_dir: String,
    /// `ScreenReaderEnabled` sampled before any bridge call could flip
    /// it (D3 restore target). `None` until sampled.
    pub screen_reader_at_start: Option<bool>,
    /// Frame number of the first successful `tree.dump` — the "ready"
    /// watermark.
    pub frame_at_ready: Option<u64>,
}

/// Read a session record; `None` when the file is absent.
pub fn read_record(path: &Path) -> std::io::Result<Option<SessionRecord>> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|err| std::io::Error::other(format!("corrupt session record: {err}"))),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Write a session record (pretty JSON — it is meant to be read).
pub fn write_record(path: &Path, record: &SessionRecord) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(record).expect("serialize session record");
    std::fs::write(path, format!("{text}\n"))
}

/// Directory layout of one session (D1). All paths derive from
/// `root/<name>`; `create_all` also makes the artifact subdirs so a
/// session dir is complete from the first write on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDirs {
    pub dir: PathBuf,
}

impl SessionDirs {
    pub fn at(root: impl AsRef<Path>, name: &str) -> Self {
        Self {
            dir: root.as_ref().join(name),
        }
    }

    /// The session's `DASHBOARD_STATE_DIR` — every `AppPaths` root of the
    /// app (including the bridge runtime dir) lands under it.
    pub fn state_dir(&self) -> PathBuf {
        self.dir.join("state")
    }

    pub fn session_json(&self) -> PathBuf {
        self.dir.join("session.json")
    }

    pub fn sway_conf(&self) -> PathBuf {
        self.dir.join("sway.conf")
    }

    /// Process output capture (implementation note to D1: named logs are
    /// what makes a failed `start` diagnosable).
    pub fn app_log(&self) -> PathBuf {
        self.dir.join("app.log")
    }

    pub fn sway_log(&self) -> PathBuf {
        self.dir.join("sway.log")
    }

    pub fn a11y_log(&self) -> PathBuf {
        self.dir.join("a11y.log")
    }

    pub fn screenshots(&self) -> PathBuf {
        self.dir.join("screenshots")
    }

    pub fn snapshots(&self) -> PathBuf {
        self.dir.join("snapshots")
    }

    pub fn transcripts(&self) -> PathBuf {
        self.dir.join("transcripts")
    }

    pub fn create_all(&self) -> std::io::Result<()> {
        for dir in [
            self.state_dir(),
            self.screenshots(),
            self.snapshots(),
            self.transcripts(),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

/// The entire sway config for one session (D2): a headless output of the
/// requested size, nothing else.
pub fn sway_config(width: u32, height: u32) -> String {
    format!("output HEADLESS-1 mode {width}x{height}\n")
}

/// `--size WxH` (D5). Positive dimensions only.
pub fn parse_size(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.split_once('x')?;
    let width = width.parse::<u32>().ok()?;
    let height = height.parse::<u32>().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

/// Resolve an executable by name against an explicit `PATH` value (D5's
/// discoverable-failure requirement). `None` when not found.
pub fn find_in_path(name: &str, path_value: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return (Path::new(name).is_file()).then(|| PathBuf::from(name));
    }
    path_value
        .split(':')
        .filter(|entry| !entry.is_empty())
        .find_map(|entry| {
            let candidate = Path::new(entry).join(name);
            candidate.is_file().then_some(candidate)
        })
}

/// The string every debug build carries (docs/0088 D8). Joined at run
/// time from its reverse, so this binary does not carry the string by
/// accident (the linker merges adjacent literals, so splitting is not
/// enough).
fn debug_marker() -> Vec<u8> {
    let mut marker = b"dliub-gubed-draobhsad-ym".to_vec();
    marker.reverse();
    marker
}

/// True when the reader's bytes contain the debug-build marker. Streams in
/// chunks: a debug app binary is hundreds of megabytes.
pub fn reader_has_debug_marker(mut reader: impl std::io::Read) -> std::io::Result<bool> {
    let needle = debug_marker();
    let finder = memchr::memmem::Finder::new(&needle);
    let keep = needle.len() - 1;
    let mut buf = vec![0u8; 1 << 20];
    let mut filled = 0;
    loop {
        let n = match reader.read(&mut buf[filled..]) {
            Ok(n) => n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        };
        if n == 0 {
            return Ok(false);
        }
        let end = filled + n;
        if finder.find(&buf[..end]).is_some() {
            return Ok(true);
        }
        // Keep the tail so a marker split across two reads is found.
        let tail = keep.min(end);
        buf.copy_within(end - tail..end, 0);
        filled = tail;
    }
}

/// Why `session start --binary` refuses a file, or `None` when it has the
/// debug-build marker. Reads the file; never launches it.
pub fn binary_refusal(path: &Path) -> Option<String> {
    let verdict = std::fs::File::open(path).and_then(reader_has_debug_marker);
    match verdict {
        Ok(true) => None,
        Ok(false) => Some(format!(
            "{} is not a debug build of the app (no debug marker): a release build, a build with \
             debug assertions off and the installed app's wrapper script all lack it. A release \
             build is the real app (docs/0088 D8); build with plain `cargo build`",
            path.display()
        )),
        Err(err) => Some(format!("cannot read {}: {err}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_fixture_variable_in_the_real_app_is_refused_before_spawning() {
        let e = external();
        let os = std::ffi::OsStr::new;
        let msg = fixture_env_refusal(&e, Some(os("/h/cache/my-dashboard/github"))).unwrap();
        assert!(msg.starts_with("DASHBOARD_GITHUB_FIXTURE "), "{msg}");
        for ok in [
            None,
            Some(os("")),
            Some(os("signed-out")),
            Some(os("/w/fixtures")),
        ] {
            assert_eq!(fixture_env_refusal(&e, ok), None, "{ok:?}");
        }
    }

    #[test]
    fn the_sessions_root_passes_under_the_runtime_dir_and_the_fallback() {
        let e = external();
        assert_eq!(
            sessions_root_checked(&e, Some("/run/user/1".as_ref())),
            Path::new("/run/user/1/dashboard-debug/sessions")
        );
        assert_eq!(
            sessions_root_checked(&e, None),
            Path::new("/tmp/dashboard-debug/sessions")
        );
    }

    #[test]
    #[should_panic(expected = "the debug-session directory")]
    fn a_sessions_root_inside_the_real_app_is_refused() {
        // `XDG_RUNTIME_DIR` pointing at the real state fallback.
        sessions_root_checked(&external(), Some("/h/state/my-dashboard".as_ref()));
    }

    #[test]
    #[should_panic(expected = "the debug-session directory")]
    fn a_sessions_root_that_contains_the_real_app_is_refused() {
        // `/h/cache/my-dashboard` is a real root; the sessions root is
        // `/h/cache/my-dashboard/dashboard-debug/sessions`, inside it.
        sessions_root_checked(&external(), Some("/h/cache/my-dashboard".as_ref()));
    }

    #[test]
    fn purge_removes_only_the_sessions_own_directory() {
        let dir = Path::new("/sessions/t");
        assert_eq!(
            purge_target(dir, "/sessions/t/state"),
            Some(dir.to_path_buf())
        );
        // A record that names a real app folder, a sibling session or a
        // parent removes nothing.
        for bad in [
            "/h/state/my-dashboard",
            "/sessions/other/state",
            "/sessions/t",
            "/sessions/t/state/deeper",
            "/sessions/t/../x/state",
            "",
        ] {
            assert_eq!(purge_target(dir, bad), None, "{bad:?}");
        }
    }

    #[test]
    #[should_panic(expected = "the session record's state_dir")]
    fn a_record_that_names_the_real_app_is_refused_on_read() {
        let dir = std::env::temp_dir().join(format!("dash-rec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        let record = SessionRecord {
            name: "t".into(),
            created_at: 0,
            binary: "/bin/app".into(),
            size: (1, 1),
            app_pid: None,
            sway_pid: None,
            a11y_launcher_pids: vec![],
            wayland_display: None,
            state_dir: "/h/state/my-dashboard".into(),
            screen_reader_at_start: None,
            frame_at_ready: None,
        };
        write_record(&path, &record).unwrap();
        let result = std::panic::catch_unwind(|| read_record_vetted(&path, &external()));
        let _ = std::fs::remove_dir_all(&dir);
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }

    fn external() -> dashboard_core::paths::External {
        use dashboard_core::paths::{External, OsFolders, Platform};
        External {
            identity: dashboard_core::identity::Identity::Debug,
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
    fn a_bridge_endpoint_in_a_session_passes() {
        let (socket, token) = bridge_endpoint(Path::new("/w/s/state/runtime"), &external());
        assert_eq!(socket, Path::new("/w/s/state/runtime/debug.sock"));
        assert_eq!(token, Path::new("/w/s/state/runtime/debug.token"));
    }

    #[test]
    #[should_panic(expected = "the bridge socket")]
    fn the_installed_apps_socket_is_refused() {
        bridge_endpoint(Path::new("/run/user/1/my-dashboard"), &external());
    }

    #[test]
    #[should_panic(expected = "the session record's state_dir")]
    fn a_state_dir_at_the_installed_app_is_refused() {
        assert_state_dir_clear(&external(), "/h/cache/my-dashboard");
    }
    use super::*;

    #[test]
    fn session_name_shape() {
        for good in ["a", "qa", "bridge-verify", "s1", "0abc", &"x".repeat(32)] {
            assert!(valid_name(good), "{good:?} should be valid");
        }
        for bad in [
            "",
            "-lead",
            "Upper",
            "under_score",
            "sp ace",
            &"x".repeat(33),
            "dot.name",
        ] {
            assert!(!valid_name(bad), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn sessions_root_uses_xdg_runtime_dir_with_tmp_fallback() {
        assert_eq!(
            sessions_root_from(Some("/run/user/1000".as_ref())),
            PathBuf::from("/run/user/1000/dashboard-debug/sessions")
        );
        assert_eq!(
            sessions_root_from(None),
            PathBuf::from("/tmp/dashboard-debug/sessions")
        );
    }

    #[test]
    fn record_round_trips_with_partial_fields() {
        let record = SessionRecord {
            name: "qa".into(),
            created_at: 1739990000,
            binary: "/abs/my-dashboard".into(),
            size: (1920, 1080),
            app_pid: None,
            sway_pid: Some(4241),
            a11y_launcher_pids: vec![4240],
            wayland_display: Some("wayland-3".into()),
            state_dir: "/tmp/qa/state".into(),
            screen_reader_at_start: Some(false),
            frame_at_ready: None,
        };
        let text = serde_json::to_string(&record).expect("serialize");
        assert_eq!(
            serde_json::from_str::<SessionRecord>(&text).unwrap(),
            record
        );
        // The sampled flag is the restore target: it must survive as bool,
        // not stringified.
        assert!(text.contains("\"screen_reader_at_start\":false"));
    }

    #[test]
    fn sway_config_is_one_headless_output_line() {
        assert_eq!(
            sway_config(1920, 1080),
            "output HEADLESS-1 mode 1920x1080\n"
        );
        assert_eq!(sway_config(800, 600), "output HEADLESS-1 mode 800x600\n");
    }

    #[test]
    fn size_parsing() {
        assert_eq!(parse_size("1920x1080"), Some((1920, 1080)));
        assert_eq!(parse_size("1x1"), Some((1, 1)));
        for bad in [
            "1920",
            "x1080",
            "1920X1080",
            "0x100",
            "100x0",
            "",
            "axb",
            "-1x5",
        ] {
            assert_eq!(parse_size(bad), None, "{bad:?} should not parse");
        }
    }

    #[test]
    fn session_dirs_layout() {
        let dirs = SessionDirs::at("/run/user/1000/dashboard-debug/sessions", "qa");
        assert_eq!(
            dirs.dir,
            PathBuf::from("/run/user/1000/dashboard-debug/sessions/qa")
        );
        assert_eq!(
            dirs.state_dir(),
            PathBuf::from("/run/user/1000/dashboard-debug/sessions/qa/state")
        );
        assert!(dirs.session_json().ends_with("qa/session.json"));
        assert!(dirs.sway_conf().ends_with("qa/sway.conf"));
        assert!(dirs.app_log().ends_with("qa/app.log"));
        assert!(dirs.snapshots().ends_with("qa/snapshots"));
        assert!(dirs.transcripts().ends_with("qa/transcripts"));
        assert!(dirs.screenshots().ends_with("qa/screenshots"));
    }

    #[test]
    fn path_lookup_walks_entries_in_order() {
        let base = std::env::temp_dir().join(format!(
            "dash-debug-path-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = base.join("first");
        let second = base.join("second");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        std::fs::write(first.join("sway"), b"#!/bin/sh\n").unwrap();
        std::fs::write(second.join("grim"), b"#!/bin/sh\n").unwrap();

        let path_value = format!("{}:{}", first.display(), second.display());
        assert_eq!(find_in_path("sway", &path_value), Some(first.join("sway")));
        assert_eq!(find_in_path("grim", &path_value), Some(second.join("grim")));
        assert_eq!(find_in_path("missing", &path_value), None);
        assert_eq!(find_in_path("", &path_value), None);
        // Absolute names bypass the walk.
        let abs = first.join("sway");
        assert_eq!(
            find_in_path(&abs.display().to_string(), "irrelevant"),
            Some(abs)
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn marker_found_in_synthetic_binary() {
        let mut bytes = vec![0u8; 3 << 20];
        bytes.extend(b"xx my-dashboard-debug-build yy");
        bytes.extend(vec![1u8; 100]);
        assert!(reader_has_debug_marker(&bytes[..]).unwrap());
    }

    #[test]
    fn marker_split_across_reads_is_found() {
        struct OneByte<'a>(&'a [u8]);
        impl std::io::Read for OneByte<'_> {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                let n = self.0.len().min(1).min(out.len());
                out[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        assert!(reader_has_debug_marker(OneByte(b"..my-dashboard-debug-build..")).unwrap());
    }

    #[test]
    fn needle_is_the_documented_marker() {
        assert_eq!(debug_marker(), b"my-dashboard-debug-build");
    }

    #[test]
    fn marker_absent_is_refused() {
        assert!(!reader_has_debug_marker(&b"ELF release my-dashboard-debug"[..]).unwrap());
    }

    #[test]
    fn binary_refusal_on_files() {
        let dir = std::env::temp_dir().join(format!("marker-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good");
        std::fs::write(&good, b"\x7fELF..my-dashboard-debug-build..").unwrap();
        let release = dir.join("release");
        std::fs::write(&release, b"\x7fELF..nothing here..").unwrap();
        let wrapper = dir.join("wrapper");
        std::fs::write(
            &wrapper,
            b"#!/bin/sh\nexec /nix/store/x/bin/.my-dashboard-wrapped \"$@\"\n",
        )
        .unwrap();
        assert_eq!(binary_refusal(&good), None);
        assert!(
            binary_refusal(&release)
                .unwrap()
                .contains("no debug marker")
        );
        assert!(
            binary_refusal(&wrapper)
                .unwrap()
                .contains("no debug marker")
        );
        assert!(
            binary_refusal(&dir.join("missing"))
                .unwrap()
                .contains("cannot read")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn interrupted_reads_are_retried() {
        struct Flaky<'a>(bool, &'a [u8]);
        impl std::io::Read for Flaky<'_> {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                if !self.0 {
                    self.0 = true;
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                let n = self.1.len().min(out.len());
                out[..n].copy_from_slice(&self.1[..n]);
                self.1 = &self.1[n..];
                Ok(n)
            }
        }
        let mut reader = Flaky(false, b"..my-dashboard-debug-build..");
        assert!(reader_has_debug_marker(&mut reader).unwrap());
    }
}
