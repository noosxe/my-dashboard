//! gpui's HTTP client (docs/0088 D5).
//!
//! gpui fetches remote images through its own client (avatars, favicons).
//! A release build is the real app and uses `ReqwestClient`. A sealed
//! (debug) build never reaches the network: it gets [`RefusingClient`],
//! which fails every request and logs the host it was asked for. The
//! reserved `.invalid` names (RFC 2606) are what the committed fixtures
//! use, so a request to one is expected and logs at debug level. Any other
//! host means a fixture or a code path names a real server, and logs an
//! error. Receipts assert that no such error was logged
//! (`assert-no-log error http: refused`).

use std::sync::Arc;

use dashboard_core::identity::{self, Identity};
use futures::future::BoxFuture;
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};

/// The start of the error line a request to a real host logs. Receipts
/// match on it.
pub(crate) const REFUSED_PREFIX: &str = "http: refused request to";

/// The client the app installs: the real one in a release build, the
/// refusing one in a sealed build.
pub(crate) fn client() -> Arc<dyn HttpClient> {
    client_for(identity::current())
}

fn client_for(identity: Identity) -> Arc<dyn HttpClient> {
    match identity {
        Identity::Release => Arc::new(
            reqwest_client::ReqwestClient::user_agent(concat!(
                "my-dashboard/",
                env!("CARGO_PKG_VERSION"),
            ))
            .expect("user agent is valid"),
        ),
        Identity::Debug => Arc::new(RefusingClient),
    }
}

/// True for the reserved `.invalid` top-level domain, with or without a
/// trailing root dot, in any case.
fn is_reserved(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "invalid" || host.ends_with(".invalid")
}

/// The log level for a refused request to `host` (`None`: the URI has no
/// host at all, which is not a reserved name either).
fn level_for(host: Option<&str>) -> log::Level {
    match host {
        Some(host) if is_reserved(host) => log::Level::Debug,
        _ => log::Level::Error,
    }
}

/// An [`HttpClient`] that refuses every request.
pub(crate) struct RefusingClient;

impl HttpClient for RefusingClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        req: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        // The host only: a path or query could carry something private.
        let host = req.uri().host().map(str::to_owned);
        let shown = host.as_deref().unwrap_or("<no host>");
        let level = level_for(host.as_deref());
        log::log!(target: "dashboard_app::http", level, "{REFUSED_PREFIX} {shown}");
        let message = format!("offline: this sealed build makes no HTTP requests ({shown})");
        Box::pin(async move { Err(anyhow::anyhow!(message)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(uri: &str) -> Request<AsyncBody> {
        Request::get(uri).body(AsyncBody::empty()).unwrap()
    }

    /// The refusal's message; the response type has no `Debug`.
    fn refusal(result: anyhow::Result<Response<AsyncBody>>) -> String {
        match result {
            Ok(_) => panic!("a sealed build makes no request"),
            Err(e) => e.to_string(),
        }
    }

    #[test]
    fn reserved_hosts_log_at_debug_and_others_as_errors() {
        for host in [
            "avatars.invalid",
            "AVATARS.Invalid",
            "a.b.invalid.",
            "invalid",
        ] {
            assert_eq!(level_for(Some(host)), log::Level::Debug, "{host}");
        }
        for host in [
            "avatars.githubusercontent.com",
            "invalid.example.com",
            "notinvalid",
            "example.invalid.com",
            "localhost",
            "127.0.0.1",
        ] {
            assert_eq!(level_for(Some(host)), log::Level::Error, "{host}");
        }
        assert_eq!(level_for(None), log::Level::Error);
    }

    #[test]
    fn the_client_refuses_every_request() {
        for uri in ["https://avatars.invalid/u/1", "https://github.com/x.png"] {
            let err = refusal(futures::executor::block_on(RefusingClient.send(get(uri))));
            assert!(err.contains("offline"), "{err}");
        }
        let err = refusal(futures::executor::block_on(RefusingClient.get(
            "/relative",
            AsyncBody::empty(),
            false,
        )));
        assert!(err.contains("<no host>"), "{err}");
    }

    #[test]
    fn this_process_gets_the_refusing_client() {
        let client = client();
        let err = refusal(futures::executor::block_on(
            client.send(get("https://example.com/")),
        ));
        assert!(err.contains("offline"), "{err}");
    }

    /// Every receipt's `assert-no-log error "<needle>"` for this client
    /// must be a prefix of what the client logs, so rewording
    /// `REFUSED_PREFIX` fails here instead of leaving receipts passing
    /// without looking for anything.
    #[test]
    fn receipt_needles_match_the_refusal_line() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../debug/verify");
        let mut seen = 0;
        for entry in std::fs::read_dir(&dir).expect("the receipts directory") {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "txt") {
                continue;
            }
            for line in std::fs::read_to_string(&path).unwrap().lines() {
                let Some(rest) = line.strip_prefix("assert-no-log error ") else {
                    continue;
                };
                let needle = rest.trim().trim_matches('"');
                if needle.starts_with("http:") {
                    assert!(
                        REFUSED_PREFIX.starts_with(needle) && !needle.is_empty(),
                        "{}: {needle:?} is not a prefix of {REFUSED_PREFIX:?}",
                        path.display()
                    );
                    seen += 1;
                }
            }
        }
        assert!(seen >= 1, "no receipt asserts the refusal line");
    }
}
