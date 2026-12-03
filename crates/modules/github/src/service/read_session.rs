//! Reads and the signed-in session (#1017 review). A read dispatched
//! before a sign-out can land after a quick sign-in, with the previous
//! account's data: it must not apply, and its in-flight hold must not
//! block the new session's reads. `sign_out` bumps
//! [`GithubState::session_epoch`] and clears the holds; a read records
//! the epoch when it is dispatched and is dropped when it lands in a
//! later one.

use super::{GithubState, InFlightKey};

/// What [`GithubState::begin_read`] hands the dispatch, for
/// [`GithubState::end_read`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReadTicket {
    /// The dispatch holds the key (docs/0031 D1/D2); a Manual rider
    /// doesn't.
    pub(crate) armed: bool,
    epoch: u64,
}

impl GithubState {
    /// A read is about to dispatch: try to hold its key and record the
    /// session it belongs to.
    pub(crate) fn begin_read(&mut self, key: InFlightKey) -> ReadTicket {
        ReadTicket {
            armed: self.in_flight_arm(key),
            epoch: self.session_epoch,
        }
    }

    /// The read landed. Returns whether it belongs to the current
    /// session and may apply. Only a holder of the current session
    /// clears the key: after a sign-out the key may be held by the new
    /// session's own read.
    pub(crate) fn end_read(&mut self, key: &InFlightKey, ticket: ReadTicket) -> bool {
        let current = ticket.epoch == self.session_epoch;
        if ticket.armed && current {
            self.in_flight_clear(key);
        }
        current
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::auth::MockTokenStore;
    use crate::drafts::DraftStore;
    use crate::http::mock::MockHttp;
    use crate::service::{AuthStatus, GithubCache, Kind};

    fn state() -> GithubState {
        let mut state = GithubState::new(
            Arc::new(MockHttp::new(vec![])),
            Arc::new(MockTokenStore::with("t0k".into())),
            Default::default(),
            Default::default(),
            GithubCache::at_tmp("read-session"),
            DraftStore::at_tmp("read-session"),
        );
        state.auth = AuthStatus::Connected;
        state
    }

    #[test]
    fn a_read_from_before_a_sign_out_is_dropped_and_frees_its_key() {
        let mut state = state();
        let key: InFlightKey = (Kind::Notifications, None);
        let old = state.begin_read(key.clone());
        assert!(old.armed);

        // Sign out and straight back in while the read is in flight.
        state.sign_out();
        state.auth = AuthStatus::Connected;

        // The new session's own read isn't blocked by the old hold.
        let new = state.begin_read(key.clone());
        assert!(new.armed, "the old session's hold is gone");

        // The old read lands: dropped, and it leaves the new hold alone.
        assert!(
            !state.end_read(&key, old),
            "a read from an earlier session is dropped"
        );
        assert!(
            state.in_flight.contains(&key),
            "the new session's hold stays"
        );

        // The new read lands: applies, and frees its key.
        assert!(state.end_read(&key, new));
        assert!(state.in_flight.is_empty());
    }

    #[test]
    fn a_read_in_the_same_session_lands_and_frees_its_key() {
        let mut state = state();
        let key: InFlightKey = (Kind::Notifications, None);
        let ticket = state.begin_read(key.clone());
        assert!(state.end_read(&key, ticket));
        assert!(state.in_flight.is_empty());
    }
}
