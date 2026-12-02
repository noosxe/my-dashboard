//! Which GitHub backend a process runs (docs/0088 D1, D5, D6).
//!
//! A release build is the real app: keychain token store, `UreqClient`.
//! A sealed (debug) build never builds either. It serves the fixture
//! directory `DASHBOARD_GITHUB_FIXTURE` names, or, with the variable unset
//! or empty, the committed fixtures of the checkout it was built from
//! (D6). The value `signed-out` asks for an empty in-memory token store
//! and a transport that refuses everything, for the signed-out and connect
//! surfaces.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;

use dashboard_core::identity::Identity;
use dashboard_core::paths::External;

use crate::auth::{StoredCredential, TokenStore};
use crate::http::{Http, HttpError, HttpResult, Verb};

/// The fixture directory variable.
pub(crate) const FIXTURE_ENV: &str = "DASHBOARD_GITHUB_FIXTURE";

/// The `DASHBOARD_GITHUB_FIXTURE` value that selects signed-out mode.
pub(crate) const SIGNED_OUT: &str = "signed-out";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Backend {
    /// Keychain token store and the real transport (release builds).
    Real,
    /// Fixture directory, signed in with a fake token.
    Fixture(PathBuf),
    /// Empty in-memory token store and a refusing transport.
    SignedOut,
}

/// The backend for `identity` and the raw variable value. Pure.
pub(crate) fn select(identity: Identity, value: Option<OsString>) -> Backend {
    if identity == Identity::Release {
        return Backend::Real;
    }
    match value.filter(|v| !v.is_empty()) {
        Some(v) if v == SIGNED_OUT => Backend::SignedOut,
        Some(dir) => Backend::Fixture(PathBuf::from(dir)),
        None => Backend::Fixture(default_fixture_dir()),
    }
}

/// The committed fixtures of the checkout this binary was built from
/// (`crates/debug/verify/fixtures/github`). A compile-time path that exists
/// only in debug builds: a release build never selects it, and embeds no
/// build path. A directory that is missing answers every request 404.
#[cfg(debug_assertions)]
fn default_fixture_dir() -> PathBuf {
    // `crates/modules/github` -> `crates`.
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the github crate sits two levels under crates/");
    crates.join("debug/verify/fixtures/github")
}

#[cfg(not(debug_assertions))]
fn default_fixture_dir() -> PathBuf {
    unreachable!("a release build is always the real backend")
}

/// An error message when `backend` serves a fixture directory that does
/// not exist, which every request would then answer 404 (a binary whose
/// worktree was deleted, or a debug build made elsewhere, such as a Nix
/// one). `None` otherwise.
pub(crate) fn missing_fixture_dir(backend: &Backend) -> Option<String> {
    match backend {
        Backend::Fixture(dir) if !dir.is_dir() => Some(format!(
            "github: the fixture directory {} does not exist; every request answers 404 \
             (set {FIXTURE_ENV} to a fixture directory)",
            dir.display()
        )),
        _ => None,
    }
}

/// Refuse a fixture directory inside the real app's folders (docs/0088
/// D3): the transport only reads it, but a path into the installed app's
/// cache would serve its files as fixtures.
pub(crate) fn vet(external: &External, backend: &Backend) -> Result<(), String> {
    match backend {
        Backend::Fixture(dir) => external.check(FIXTURE_ENV, dir),
        Backend::Real | Backend::SignedOut => Ok(()),
    }
}

/// The backend of this process. Panics on a fixture directory that
/// reaches a real folder.
pub(crate) fn current() -> Backend {
    let backend = select(
        dashboard_core::identity::current(),
        std::env::var_os(FIXTURE_ENV),
    );
    if let Err(message) = vet(&External::from_env(), &backend) {
        panic!("{message}");
    }
    backend
}

/// A token store that holds nothing between runs and never touches the
/// keychain.
#[derive(Default)]
pub(crate) struct MemoryTokenStore {
    slot: Mutex<Option<StoredCredential>>,
}

impl TokenStore for MemoryTokenStore {
    fn save(&self, cred: &StoredCredential) -> Result<(), String> {
        *self.slot.lock().unwrap() = Some(cred.clone());
        Ok(())
    }
    fn load(&self) -> Result<Option<StoredCredential>, String> {
        Ok(self.slot.lock().unwrap().clone())
    }
    fn delete(&self) -> Result<(), String> {
        *self.slot.lock().unwrap() = None;
        Ok(())
    }
}

/// A transport that refuses every request, like an offline machine.
pub(crate) struct RefusingHttp;

const REFUSED: &str = "offline: this sealed build makes no GitHub requests";

impl Http for RefusingHttp {
    fn request(
        &self,
        _verb: Verb,
        url: &str,
        _body: Option<&str>,
        _etag: Option<&str>,
    ) -> Result<HttpResult, HttpError> {
        log::debug!("github: refused {url}");
        Err(HttpError(REFUSED.into()))
    }

    fn post_graphql(
        &self,
        _query: &str,
        _variables: &serde_json::Value,
    ) -> Result<HttpResult, HttpError> {
        Err(HttpError(REFUSED.into()))
    }
}

#[cfg(test)]
mod tests {
    const CHILD_ENV: &str = "DASH_BACKEND_TESTS_CHILD";
    const CHILD_TEST: &str = "backend::tests::child_current";

    /// Child half: select the backend of this process. A fixture
    /// directory in a real folder panics.
    #[test]
    fn child_current() {
        if std::env::var_os(CHILD_ENV).is_some() {
            println!("BACKEND={:?}", current());
        }
    }

    /// The composed entry point, in a process of its own with a made-up
    /// home: `current()` reads `DASHBOARD_GITHUB_FIXTURE` and refuses a
    /// directory in the real app's folders.
    #[test]
    fn current_refuses_a_fixture_directory_in_the_real_cache() {
        let exe = std::env::current_exe().unwrap();
        let target = exe.parent().and_then(std::path::Path::parent).unwrap();
        let home = target.join(format!("backend-tests-{}", std::process::id()));
        let cache = home.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let run = |fixture: &std::path::Path| {
            std::process::Command::new(&exe)
                .args(["--exact", CHILD_TEST, "--nocapture"])
                .env(CHILD_ENV, "1")
                .env("HOME", &home)
                .env("XDG_CACHE_HOME", &cache)
                .env("XDG_CONFIG_HOME", home.join("config"))
                .env("XDG_DATA_HOME", home.join("data"))
                .env("XDG_STATE_HOME", home.join("state"))
                .env_remove("XDG_RUNTIME_DIR")
                .env(FIXTURE_ENV, fixture)
                .output()
                .expect("run the child test process")
        };
        let refused = run(&cache.join("my-dashboard/github"));
        let ok = run(&home.join("fixtures"));
        let _ = std::fs::remove_dir_all(&home);
        assert!(
            !refused.status.success(),
            "a real-root fixture dir must panic"
        );
        let err = String::from_utf8_lossy(&refused.stderr);
        assert!(err.contains("DASHBOARD_GITHUB_FIXTURE"), "{err}");
        assert!(err.contains("the real app's folder"), "{err}");
        assert!(
            ok.status.success(),
            "{}",
            String::from_utf8_lossy(&ok.stderr)
        );
    }

    use super::*;

    fn pick(identity: Identity, value: Option<&str>) -> Backend {
        select(identity, value.map(OsString::from))
    }

    fn external() -> External {
        use dashboard_core::paths::{OsFolders, Platform};
        External {
            identity: Identity::Debug,
            platform: Platform::Linux,
            folders: OsFolders {
                config: Some("/h/config".into()),
                data_local: Some("/h/data".into()),
                state: Some("/h/state".into()),
                cache: Some("/h/cache".into()),
            },
            runtime_var: None,
        }
    }

    #[test]
    fn a_fixture_directory_in_a_real_folder_is_refused() {
        let ext = external();
        for bad in [
            "/h/cache/my-dashboard",
            "/h/cache/my-dashboard/github",
            "/h/cache",
        ] {
            let backend = pick(Identity::Debug, Some(bad));
            let err = vet(&ext, &backend).unwrap_err();
            assert!(err.starts_with("DASHBOARD_GITHUB_FIXTURE "), "{err}");
        }
        for ok in [Some("/w/fixtures"), Some("signed-out"), None] {
            assert_eq!(vet(&ext, &pick(Identity::Debug, ok)), Ok(()));
        }
    }

    #[test]
    fn release_is_always_real() {
        for v in [None, Some(""), Some("signed-out"), Some("/fixtures")] {
            assert_eq!(pick(Identity::Release, v), Backend::Real);
        }
    }

    #[test]
    fn sealed_serves_a_named_directory() {
        assert_eq!(
            pick(Identity::Debug, Some("/fixtures")),
            Backend::Fixture("/fixtures".into())
        );
    }

    #[test]
    fn sealed_without_a_directory_serves_the_committed_fixtures() {
        for v in [None, Some("")] {
            let Backend::Fixture(dir) = pick(Identity::Debug, v) else {
                panic!("no variable must mean fixtures");
            };
            assert!(
                dir.ends_with("crates/debug/verify/fixtures/github"),
                "{dir:?}"
            );
            assert!(
                dir.join("graphql").is_dir(),
                "{dir:?} is not the fixture tree"
            );
        }
    }

    #[test]
    fn a_missing_fixture_directory_is_reported() {
        let absent = Backend::Fixture("/nonexistent/fixtures".into());
        let msg = missing_fixture_dir(&absent).expect("missing directory");
        assert!(
            msg.contains("/nonexistent/fixtures") && msg.contains(FIXTURE_ENV),
            "{msg}"
        );
        assert_eq!(missing_fixture_dir(&Backend::SignedOut), None);
        assert_eq!(missing_fixture_dir(&Backend::Real), None);
        // The committed tree exists in this checkout.
        assert_eq!(missing_fixture_dir(&select(Identity::Debug, None)), None);
    }

    #[test]
    fn signed_out_is_explicit() {
        assert_eq!(
            pick(Identity::Debug, Some("signed-out")),
            Backend::SignedOut
        );
    }

    #[test]
    fn this_process_is_sealed_and_never_real() {
        assert_ne!(current(), Backend::Real);
    }

    #[test]
    fn the_signed_out_parts_hold_and_refuse() {
        let store = MemoryTokenStore::default();
        assert_eq!(store.load().unwrap().map(|c| c.access_token), None);
        let cred = StoredCredential {
            access_token: "t".into(),
            refresh_token: None,
            access_expires_at: None,
        };
        store.save(&cred).unwrap();
        assert_eq!(store.load().unwrap().unwrap().access_token, "t");
        store.delete().unwrap();
        assert!(store.load().unwrap().is_none());

        assert!(
            RefusingHttp
                .request(Verb::Get, "https://x.invalid/", None, None)
                .is_err()
        );
        assert!(
            RefusingHttp
                .post_graphql("q", &serde_json::Value::Null)
                .is_err()
        );
    }
}
