//! Selecting and copying on the issue page (docs/0087 §9).

use gpui::{KeyBinding, TestAppContext};

use super::super::test_rig::{NUMBER, REPO, Rig, row};
use crate::gql;
use crate::issue_page::{DismissIssuePage, IssueDetailPage, IssuePageEvent};
use crate::markdown::PageBodies;
use crate::markdown::selection_testing::{
    HasBodies, at, clipboard, count_events, drag, keys, painted, rooted, secondary, selected,
};

impl HasBodies for IssueDetailPage {
    fn page_bodies(&self) -> &PageBodies {
        &self.bodies
    }
}

#[gpui::test]
fn description_and_comment_select_copy_and_escape(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Vec::new(), false);
    let detail = gql::issue_detail_from_value(&serde_json::json!({ "issue": {
        "id": "I_7", "number": NUMBER, "title": "probe", "url": "u",
        "state": "OPEN", "createdAt": "2026-09-01T00:00:00Z",
        "body": "the description",
        "comments": { "nodes": [{ "id": "IC_1", "body": "a comment" }] },
    } }))
    .expect("the detail parses");
    cx.update(|cx| {
        rig.state
            .update(cx, |s, _| s.land_issue_detail(REPO, NUMBER, detail));
    });
    let state = rig.state.clone();
    let dismiss = KeyBinding::new("esc", DismissIssuePage, Some("GithubIssuePage"));
    let (page, vcx) = rooted(dismiss, cx, |window, cx| {
        IssueDetailPage::new(state, REPO.into(), row(), None, window, cx)
    });
    let closed = count_events(&page, vcx, |event| {
        matches!(event, IssuePageEvent::CloseRequested)
    });

    let from = at(&page, vcx, "I_7", 0, 4);
    let to = at(&page, vcx, "IC_1", 0, 1);
    drag(from, to, vcx);
    assert_eq!(painted(&page, vcx, "IC_1", 0), Some(0..1));
    keys(&secondary("c"), vcx);
    assert_eq!(clipboard(vcx).as_deref(), Some("description\n\na"));

    keys("esc", vcx);
    assert_eq!(selected(vcx), "");
    assert_eq!(closed.get(), 0);
    keys("esc", vcx);
    assert_eq!(closed.get(), 1);
}
