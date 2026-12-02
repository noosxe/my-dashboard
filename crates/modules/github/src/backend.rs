//! Which GitHub backend a process runs (docs/0088 D1, D5, D6).
//!
//! A release build is the real app: keychain token store, `UreqClient`.
//! A sealed (debug) build never builds either. It serves a fixture
//! directory when `DASHBOARD_GITHUB_FIXTURE` names one, and is signed out
//! otherwise (an empty in-memory token store and a transport that refuses
//! everything). The value `signed-out` asks for that mode explicitly, for
//! the signed-out and connect surfaces.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Mutex;

use dashboard_core::identity::Identity;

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
        // Until fixtures become the default (docs/0088 step 4).
        None => Backend::SignedOut,
    }
}

/// The backend of this process.
pub(crate) fn current() -> Backend {
    select(
        dashboard_core::identity::current(),
        std::env::var_os(FIXTURE_ENV),
    )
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
    use super::*;

    fn pick(identity: Identity, value: Option<&str>) -> Backend {
        select(identity, value.map(OsString::from))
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
    fn sealed_without_a_directory_or_with_signed_out_is_signed_out() {
        for v in [None, Some(""), Some("signed-out")] {
            assert_eq!(pick(Identity::Debug, v), Backend::SignedOut);
        }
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
