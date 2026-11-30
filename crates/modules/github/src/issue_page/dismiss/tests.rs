//! A real `escape` keystroke on the issue page (docs/0022 §11).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{Entity, Focusable as _, TestAppContext, VisualTestContext};

use super::super::test_rig::{NUMBER, REPO, Rig, row};
use crate::gql;
use crate::issue_page::{IssueDetailPage, IssuePageEvent};
use crate::markdown::selection_testing::{keys, rooted};

fn open(
    cx: &mut TestAppContext,
) -> (
    Entity<IssueDetailPage>,
    &mut VisualTestContext,
    Rc<Cell<usize>>,
) {
    cx.update(crate::escape::register);
    let rig = Rig::new(cx, Vec::new(), false);
    let detail = gql::issue_detail_from_value(&serde_json::json!({ "issue": {
        "id": "I_7", "number": NUMBER, "title": "probe", "url": "u",
        "state": "OPEN", "createdAt": "2026-09-01T00:00:00Z",
        "viewerCanUpdate": true,
        "comments": { "nodes": [{
            "id": "IC_1", "body": "a comment",
            "viewerCanUpdate": true, "viewerCanDelete": true,
        }] },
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
    let events = Rc::new(Cell::new(0));
    let count = events.clone();
    vcx.update(|window, cx| {
        cx.subscribe(&page, move |_, _: &IssuePageEvent, _| {
            count.set(count.get() + 1)
        })
        .detach();
        let handle = page.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    });
    vcx.run_until_parked();
    (page, vcx, events)
}

#[gpui::test]
fn escape_closes_the_delete_confirm_and_then_does_nothing(cx: &mut TestAppContext) {
    let (page, vcx, events) = open(cx);
    page.update(vcx, |p, cx| p.start_delete_confirm("IC_1".into(), cx));
    vcx.run_until_parked();
    keys("escape", vcx);
    page.read_with(vcx, |p, _| assert!(p.delete_confirm.is_none()));
    keys("escape", vcx);
    assert_eq!(events.get(), 0, "the page asks nothing of its host");
}

#[gpui::test]
fn escape_leaves_editors_and_their_text(cx: &mut TestAppContext) {
    let (page, vcx, events) = open(cx);
    vcx.update(|window, cx| page.update(cx, |p, cx| p.start_edit_description(window, cx)));
    vcx.run_until_parked();
    let editor = page.read_with(vcx, |p, _| p.description_edit.clone().expect("editor"));
    vcx.update(|window, cx| {
        let handle = editor.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    });
    vcx.simulate_input("typed");
    keys("escape", vcx);
    keys("escape", vcx);
    page.read_with(vcx, |p, _| assert!(p.description_edit.is_some()));
    editor.read_with(vcx, |s, _| assert!(s.value().contains("typed")));
    assert_eq!(events.get(), 0);
}
