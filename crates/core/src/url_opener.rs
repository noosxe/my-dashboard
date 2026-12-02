//! Opening a URL (docs/0088 D7).
//!
//! `App::open_url` hands the URL to the host's browser, signed in as the
//! person, and the pinned Linux backend does so even in a headless
//! session. Every link therefore goes through [`open_url`] and the
//! [`UrlOpener`] global instead. The app installs the real opener in a
//! release build and a [`UrlRecorder`] in a sealed (debug) one: the
//! recorder stores and logs the URL and calls nothing. With no opener
//! installed the helper behaves as the identity says, so a test needs no
//! setup and can never reach the host browser.

use std::sync::{Arc, Mutex};

use gpui::{App, Global};

use crate::identity::{self, Identity};

/// Log target of the recorder's line. Receipts assert on it.
pub const LOG_TARGET: &str = "dashboard_core::url_opener";

/// The start of the line the recorder logs for each URL.
pub const RECORDED_PREFIX: &str = "url_opener: recorded, not opened:";

/// Something that opens a URL.
pub trait UrlOpener: Send + Sync {
    fn open(&self, url: &str, cx: &mut App);
}

/// The release opener: the host's browser through gpui. Private, so
/// nothing outside this module can install it, and it refuses to run when
/// built for a sealed identity: a debug build can never reach the host
/// browser through it (docs/0088 D7).
struct HostOpener(Identity);

impl UrlOpener for HostOpener {
    fn open(&self, url: &str, cx: &mut App) {
        assert!(
            self.0 == Identity::Release,
            "a sealed (debug) build never opens the host browser (docs/0088 D7)"
        );
        cx.open_url(url);
    }
}

/// The sealed opener: remembers every URL, opens none.
#[derive(Default)]
pub struct UrlRecorder {
    urls: Mutex<Vec<String>>,
}

impl UrlRecorder {
    /// The URLs recorded so far, oldest first.
    pub fn urls(&self) -> Vec<String> {
        self.urls.lock().unwrap().clone()
    }

    /// The most recent URL.
    pub fn last(&self) -> Option<String> {
        self.urls.lock().unwrap().last().cloned()
    }
}

impl UrlOpener for UrlRecorder {
    fn open(&self, url: &str, _cx: &mut App) {
        log::info!(target: LOG_TARGET, "{RECORDED_PREFIX} {url}");
        self.urls.lock().unwrap().push(url.to_owned());
    }
}

struct Installed {
    opener: Arc<dyn UrlOpener>,
    /// The same object as `opener` when it is a recorder.
    recorder: Option<Arc<UrlRecorder>>,
}

impl Global for Installed {}

fn installed_for(identity: Identity) -> Installed {
    match identity {
        Identity::Release => Installed {
            opener: Arc::new(HostOpener(Identity::Release)),
            recorder: None,
        },
        Identity::Debug => recording(),
    }
}

fn recording() -> Installed {
    let recorder = Arc::new(UrlRecorder::default());
    Installed {
        opener: recorder.clone(),
        recorder: Some(recorder),
    }
}

/// Install the opener of this build's identity: the real one in a release
/// build, a recorder in a sealed one. The app calls it once at startup.
pub fn install(cx: &mut App) {
    cx.set_global(installed_for(identity::current()));
}

/// Install a specific opener (a test's own fake, say). The host opener
/// cannot be built outside this module, so a sealed build has no way to
/// route to the browser. It records nothing itself, so [`recorder`]
/// answers `None`.
pub fn install_with(cx: &mut App, opener: Arc<dyn UrlOpener>) {
    cx.set_global(Installed {
        opener,
        recorder: None,
    });
}

/// Install a fresh recorder and return it. Replaces any opener installed
/// before.
pub fn install_recorder(cx: &mut App) -> Arc<UrlRecorder> {
    let installed = recording();
    let recorder = installed.recorder.clone().expect("recording() has one");
    cx.set_global(installed);
    recorder
}

/// The installed state, installing the identity's default first when
/// nothing is: a test or a bare context behaves as the build says, and the
/// choice sticks so a recorder keeps its list.
fn installed(cx: &mut App) -> &Installed {
    if !cx.has_global::<Installed>() {
        install(cx);
    }
    cx.global::<Installed>()
}

/// Open `url`. The one call every link uses.
pub fn open_url(cx: &mut App, url: &str) {
    let opener = installed(cx).opener.clone();
    opener.open(url, cx);
}

/// The recorder [`open_url`] uses in this context. `None` in a release
/// build, or when another opener is installed.
pub fn recorder(cx: &mut App) -> Option<Arc<UrlRecorder>> {
    installed(cx).recorder.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Counting(Mutex<Vec<String>>);

    impl UrlOpener for Counting {
        fn open(&self, url: &str, _cx: &mut App) {
            self.0.lock().unwrap().push(url.to_owned());
        }
    }

    #[gpui::test]
    fn a_sealed_context_records_and_opens_nothing(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            open_url(cx, "https://example.com/a");
            open_url(cx, "https://example.com/b");
            let recorded = recorder(cx).expect("sealed builds record").urls();
            assert_eq!(recorded, ["https://example.com/a", "https://example.com/b"]);
        });
        // The platform saw nothing: the host browser was never asked.
        assert_eq!(cx.opened_url(), None);
    }

    #[gpui::test]
    fn an_installed_recorder_is_the_one_read_back(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let recorder = install_recorder(cx);
            open_url(cx, "https://example.com/c");
            assert_eq!(recorder.last().as_deref(), Some("https://example.com/c"));
            let fresh = install_recorder(cx);
            assert_eq!(recorder.urls().len(), 1, "the old recorder keeps its URL");
            assert!(fresh.urls().is_empty(), "a new recorder starts empty");
        });
    }

    #[gpui::test]
    fn another_opener_gets_the_calls(cx: &mut gpui::TestAppContext) {
        let counting = Arc::new(Counting(Mutex::default()));
        cx.update(|cx| {
            install_with(cx, counting.clone());
            open_url(cx, "https://example.com/d");
            assert!(recorder(cx).is_none());
        });
        assert_eq!(*counting.0.lock().unwrap(), ["https://example.com/d"]);
        assert_eq!(cx.opened_url(), None);
    }

    #[gpui::test]
    fn the_host_opener_is_what_asks_the_platform(cx: &mut gpui::TestAppContext) {
        // The release arm, run against gpui's test platform, which records
        // instead of opening anything.
        cx.update(|cx| {
            install_with(cx, Arc::new(HostOpener(Identity::Release)));
            open_url(cx, "https://example.com/e");
        });
        assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/e"));
    }

    #[gpui::test]
    fn the_host_opener_refuses_a_sealed_identity(cx: &mut gpui::TestAppContext) {
        let refused = cx.update(|cx| {
            let opener = HostOpener(Identity::Debug);
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                opener.open("https://example.com/f", cx)
            }))
            .is_err()
        });
        assert!(refused);
        assert_eq!(cx.opened_url(), None, "the platform was never asked");
    }

    #[gpui::test]
    fn what_this_build_installs_never_reaches_the_platform(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            install(cx);
            open_url(cx, "https://example.com/g");
            assert!(
                recorder(cx).is_some(),
                "a debug build installs the recorder"
            );
        });
        assert_eq!(cx.opened_url(), None);
    }

    #[test]
    fn the_release_identity_gets_the_host_opener() {
        assert!(installed_for(Identity::Release).recorder.is_none());
        assert!(installed_for(Identity::Debug).recorder.is_some());
    }
}
