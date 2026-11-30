//! Selecting and copying on the issue page (docs/0087 §9).

use gpui::TestAppContext;

use super::super::test_rig::{NUMBER, REPO, Rig, row};
use crate::gql;
use crate::issue_page::IssueDetailPage;
use crate::markdown::PageBodies;
use crate::markdown::selection_testing::{
    HasBodies, at, clipboard, drag, keys, painted, rooted, secondary, selected,
};

impl HasBodies for IssueDetailPage {
    fn page_bodies(&self) -> &PageBodies {
        &self.bodies
    }
}

#[gpui::test]
fn a_selection_stays_in_the_description_and_escape_clears_it(cx: &mut TestAppContext) {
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
    let (page, vcx) = rooted(cx, |window, cx| {
        IssueDetailPage::new(state, REPO.into(), row(), None, window, cx)
    });
    let from = at(&page, vcx, "I_7", 0, 4);
    let to = at(&page, vcx, "IC_1", 0, 1);
    drag(from, to, vcx);
    assert_eq!(painted(&page, vcx, "IC_1", 0), None);
    keys(&secondary("c"), vcx);
    assert_eq!(clipboard(vcx).as_deref(), Some("description"));

    keys("escape", vcx);
    assert_eq!(selected(vcx), "");
    assert_eq!(painted(&page, vcx, "I_7", 0), None);
}
