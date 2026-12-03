//! docs/0080 D5 seen-set cases: a thread that turns unread again
//! (#1016) and the first landing after a sign-out (#1017).

use std::sync::Arc;

use super::AuthStatus;
use super::tests::{make_state, poll_notif, poll_notifs};
use crate::http::mock::MockHttp;

/// #1016: GitHub reuses one thread id per subject. A thread seen
/// unread, then read (it leaves the unread list), then unread again
/// with new activity announces again — and the set only holds the
/// current unread inbox.
#[test]
fn a_seen_thread_that_turns_unread_again_announces() {
    let http = Arc::new(MockHttp::new(vec![]));
    let mut state = make_state(http.clone());
    state.auth = AuthStatus::Connected;

    // Thread 1 is unread at launch: seeded silently.
    state.apply_notifications(poll_notifs(&[poll_notif("1", "o/r", "opened")]));
    assert!(state.pending_alerts.is_empty());

    // The user reads it: the unread list no longer carries it.
    state.apply_notifications(poll_notifs(&[]));
    assert!(state.pending_alerts.is_empty());
    assert!(
        state.notification_seen.is_empty(),
        "a read thread leaves the set"
    );

    // The PR merges: the same thread id is unread again.
    state.apply_notifications(poll_notifs(&[poll_notif("1", "o/r", "merged")]));
    let alerts = state.take_pending_alerts();
    assert_eq!(alerts.len(), 1, "new activity on a seen thread announces");
    assert_eq!(alerts[0].dedupe_key.as_deref(), Some("github-notif-1"));
    assert_eq!(&alerts[0].message[..], "merged");

    // Still unread on the next landing: no repeat.
    state.apply_notifications(poll_notifs(&[poll_notif("1", "o/r", "merged")]));
    assert!(state.pending_alerts.is_empty());
}

/// #1017: sign-out resets the seen-set. After signing back in (the
/// same account or another), the first landing seeds silently — the
/// inbox's existing threads are not announced as new.
#[test]
fn the_first_landing_after_sign_out_and_sign_in_seeds_silently() {
    let http = Arc::new(MockHttp::new(vec![]));
    let mut state = make_state(http.clone());
    state.auth = AuthStatus::Connected;
    state.apply_notifications(poll_notifs(&[poll_notif("1", "o/r", "t1")]));
    assert!(state.pending_alerts.is_empty(), "the launch seed");

    state.sign_out();
    // Signing in again: auth is connected before any landing.
    state.auth = AuthStatus::Connected;
    state.apply_notifications(poll_notifs(&[
        poll_notif("7", "acme/x", "t7"),
        poll_notif("8", "acme/x", "t8"),
    ]));
    assert!(
        state.pending_alerts.is_empty(),
        "the new session's first landing seeds silently"
    );

    // Later landings in the new session announce as usual.
    state.apply_notifications(poll_notifs(&[
        poll_notif("7", "acme/x", "t7"),
        poll_notif("8", "acme/x", "t8"),
        poll_notif("9", "acme/x", "t9"),
    ]));
    let alerts = state.take_pending_alerts();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].dedupe_key.as_deref(), Some("github-notif-9"));
}
