//! Selecting and copying in the preview (docs/0087 §9).

use std::sync::Arc;

use gpui::{AppContext as _, KeyBinding, TestAppContext};

use super::{DismissNewIssuePage, NewIssuePage, NewIssuePageEvent, PREVIEW};
use crate::drafts::DraftStore;
use crate::markdown::PageBodies;
use crate::markdown::selection_testing::{
    HasBodies, Offline, at, click, clipboard, count_events, drag, keys, rooted, secondary, selected,
};
use crate::service::{GithubCache, GithubState};

impl HasBodies for NewIssuePage {
    fn page_bodies(&self) -> &PageBodies {
        &self.bodies
    }
}

#[gpui::test]
fn the_preview_selects_copies_and_escapes(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    cx.update(dashboard_core::status::init);
    cx.update(|cx| cx.background_executor().allow_parking());
    let state = cx.update(|cx| {
        cx.new(|_| {
            GithubState::new(
                Arc::new(Offline),
                Arc::new(crate::auth::MockTokenStore::with("t0k".into())),
                Default::default(),
                Default::default(),
                GithubCache::new(dashboard_core::paths::AppPaths::init()),
                DraftStore::at_tmp("new_issue_page-selection"),
            )
        })
    });
    let dismiss = KeyBinding::new("esc", DismissNewIssuePage, Some("GithubNewIssuePage"));
    let (page, vcx) = rooted(dismiss, cx, |window, cx| {
        NewIssuePage::new(state, "o/r".into(), "R_9".into(), window, cx)
    });
    let closed = count_events(&page, vcx, |event| {
        matches!(event, NewIssuePageEvent::CloseRequested)
    });
    vcx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.body
                .update(cx, |s, cx| s.set_value("preview body", window, cx));
            page.toggle_preview(cx);
        });
    });
    vcx.run_until_parked();

    let from = at(&page, vcx, PREVIEW, 0, 0);
    let to = at(&page, vcx, PREVIEW, 0, 7);
    drag(from, to, vcx);
    keys(&secondary("c"), vcx);
    assert_eq!(clipboard(vcx).as_deref(), Some("preview"));

    keys("esc", vcx);
    assert_eq!(selected(vcx), "");
    assert_eq!(closed.get(), 0, "the first Escape only clears");

    click(from, vcx);
    keys(&secondary("a"), vcx);
    keys(&secondary("c"), vcx);
    assert_eq!(clipboard(vcx).as_deref(), Some("preview body"));
    keys("esc", vcx);
    keys("esc", vcx);
    assert_eq!(closed.get(), 1);
}
