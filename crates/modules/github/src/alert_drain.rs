//! Raise staged GitHub alerts as soon as the state changes (docs/0058
//! §13, docs/0080 D4/D6).
//!
//! `GithubState::apply` and `apply_refresh` run without an `App`, so they
//! stage toasts in `pending_alerts` instead of raising them. Many callers
//! apply results besides the tick loop (the page, the card, the
//! notification page, commits, the PR and issue pages), and each follows
//! with `cx.notify()` on the state entity. Observing that entity drains
//! the queue after every landing, whoever drove it, so a landing while
//! the window is focused raises its alert at once instead of waiting for
//! the next tick that runs a spec.

use gpui::{App, Entity};

use crate::service::GithubState;

/// Install the drain: every notify on `state` raises whatever its
/// landings staged. Call once, right after the state entity exists. The
/// subscription lives as long as the entity.
pub fn observe(state: &Entity<GithubState>, cx: &mut App) {
    cx.observe(state, |state, cx| raise_pending(&state, cx))
        .detach();
}

/// Drain and raise; a no-op when nothing is staged.
pub fn raise_pending(state: &Entity<GithubState>, cx: &mut App) {
    let alerts = state.update(cx, |s, _| s.take_pending_alerts());
    for toast in alerts {
        dashboard_core::toasts::raise(cx, toast);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::MockTokenStore;
    use crate::drafts::DraftStore;
    use crate::http::mock::MockHttp;
    use crate::service::{AuthStatus, GithubCache, Kind, SpecResult};
    use gpui::AppContext as _;
    use std::sync::Arc;

    fn inbox(ids: &[&str]) -> SpecResult {
        let items: Vec<String> = ids
            .iter()
            .map(|id| {
                format!(
                    r#"{{"id":"{id}","unread":true,"subject":{{"title":"t{id}","type":"Issue","url":"u"}},"repository":{{"full_name":"o/r"}}}}"#
                )
            })
            .collect();
        SpecResult {
            kind: Kind::Notifications,
            ident: None,
            status: 200,
            etag: None,
            rate: None,
            body: Some(format!("[{}]", items.join(","))),
            network: None,
            cursor: None,
        }
    }

    /// #1015: a landing the card or page drives (not the tick loop),
    /// while the window is focused, raises its announce right away.
    #[gpui::test]
    fn a_focused_non_tick_landing_raises_its_alert(cx: &mut gpui::TestAppContext) {
        cx.update(dashboard_core::toasts::init);
        let state = cx.update(|cx| {
            let state = cx.new(|_| {
                GithubState::new(
                    Arc::new(MockHttp::new(vec![])),
                    Arc::new(MockTokenStore::with("t0k".into())),
                    Default::default(),
                    Default::default(),
                    GithubCache::at_tmp("alert-drain"),
                    DraftStore::at_tmp("alert-drain"),
                )
            });
            state.update(cx, |s, _| s.auth = AuthStatus::Connected);
            observe(&state, cx);
            state
        });
        // The way the card's view-shown landing applies: apply + notify,
        // no drain of its own.
        let land = |cx: &mut gpui::TestAppContext, result: SpecResult| {
            cx.update(|cx| {
                state.update(cx, |s, cx| {
                    s.apply(result);
                    cx.notify();
                })
            });
            cx.run_until_parked();
        };
        land(cx, inbox(&["1"]));
        cx.update(|cx| {
            assert!(
                state.read(cx).window_active,
                "the landing happens while focused"
            );
            assert_eq!(
                dashboard_core::toasts::hub(cx).read(cx).unread_count(),
                0,
                "the first landing seeds silently (docs/0080 D5)"
            );
        });
        land(cx, inbox(&["1", "2"]));
        cx.update(|cx| {
            let hub = dashboard_core::toasts::hub(cx);
            let log = hub.read(cx).log();
            assert_eq!(log.len(), 1, "the new thread is announced at once");
            assert_eq!(log[0].toast.dedupe_key.as_deref(), Some("github-notif-2"));
            assert!(
                state.read(cx).pending_alerts.is_empty(),
                "the queue drained"
            );
        });
    }
}
