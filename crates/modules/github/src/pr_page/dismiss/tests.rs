//! A real `escape` keystroke on the PR page (docs/0043 D7).

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AppContext as _, Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext};
use gpui_component::input::TextareaState;

use super::super::test_rig::{NUMBER, REPO, Rig, server};
use crate::http::HttpResult;
use crate::markdown::selection_testing::{HasBodies as _, at, click, drag, keys, rooted, selected};
use crate::pr_page::merge_confirm::ConfirmKind;
use crate::pr_page::{GateReview, PrDetailPage, PrMetaEditor, PrPageEvent};
use crate::usage::{Origin, Surface, Trigger};

struct Opened<'a> {
    rig: Rig,
    page: Entity<PrDetailPage>,
    cx: &'a mut VisualTestContext,
    /// Every event the page sent its host: any of them would move away.
    left: Rc<Cell<usize>>,
}

impl Opened<'_> {
    fn escape(&mut self) {
        keys("escape", self.cx);
        assert_eq!(self.left.get(), 0, "Escape never asks to leave");
    }

    fn shown(&mut self, selector: &'static str) -> bool {
        self.cx.run_until_parked();
        self.cx.debug_bounds(selector).is_some()
    }

    fn click_on(&mut self, selector: &'static str) {
        self.cx.run_until_parked();
        let bounds = self.cx.debug_bounds(selector).expect(selector);
        self.cx
            .simulate_click(bounds.center(), Modifiers::default());
        self.cx.run_until_parked();
    }

    fn update(&mut self, f: impl FnOnce(&mut PrDetailPage, &mut gpui::Context<PrDetailPage>)) {
        self.page.update(self.cx, |page, cx| {
            f(page, cx);
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn focus(&mut self, editor: &Entity<TextareaState>) {
        self.cx.update(|window, cx| {
            let handle = editor.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        });
        self.cx.run_until_parked();
    }
}

fn open(cx: &mut TestAppContext) -> Opened<'_> {
    cx.update(crate::escape::register);
    let rig = Rig::new(cx, server("a", "MERGEABLE"), vec![server("a", "MERGEABLE")]);
    let detail = serde_json::json!({ "data": { "repository": { "pullRequest": {
        "id": "PR_7", "number": NUMBER, "title": "probe", "url": "u",
        "state": "OPEN", "isDraft": false, "createdAt": "2026-09-01T00:00:00Z",
        "headRefName": "feature", "headRefOid": "a", "mergeable": "MERGEABLE",
        "viewerCanUpdate": true,
        "comments": { "nodes": [{
            "id": "IC_1", "body": "a comment", "createdAt": "2026-09-02T00:00:00Z",
            "viewerCanUpdate": true, "viewerCanDelete": true,
        }] },
    } } } });
    *rig.http.detail_override.lock().unwrap() = Some(HttpResult {
        status: 200,
        etag: None,
        rate: None,
        body: Some(detail.to_string()),
    });
    let state = rig.state.clone();
    let (page, vcx) = rooted(cx, |window, cx| {
        PrDetailPage::new(state, REPO.into(), NUMBER, None, window, cx)
    });
    page.update(vcx, |page, cx| {
        page.fetch_detail(Origin::new(Surface::PrPage, Trigger::Manual), cx);
    });
    vcx.run_until_parked();
    let left = Rc::new(Cell::new(0));
    let count = left.clone();
    vcx.update(|window, cx| {
        cx.subscribe(&page, move |_, _: &PrPageEvent, _| {
            count.set(count.get() + 1)
        })
        .detach();
        let handle = page.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    });
    vcx.run_until_parked();
    Opened {
        rig,
        page,
        cx: vcx,
        left,
    }
}

#[gpui::test]
fn with_nothing_open_escape_does_nothing(cx: &mut TestAppContext) {
    let mut o = open(cx);
    o.escape();
    o.escape();
    assert_eq!(o.rig.mutations(), 0);
}

#[gpui::test]
fn escape_with_unsent_drafts_asks_nothing(cx: &mut TestAppContext) {
    let mut o = open(cx);
    o.update(|p, _| p.seed_review_draft("a"));
    o.escape();
    assert!(!o.shown("pr-discard-confirm"));
}

#[gpui::test]
fn escape_closes_a_delete_confirm_opened_from_the_menu(cx: &mut TestAppContext) {
    let mut o = open(cx);
    o.click_on("pr-comment-0-actions");
    // Edit, then Delete.
    keys("down down enter", o.cx);
    o.page.read_with(o.cx, |p, _| {
        assert_eq!(p.delete_confirm.as_deref(), Some("IC_1"))
    });
    o.escape();
    o.page
        .read_with(o.cx, |p, _| assert!(p.delete_confirm.is_none()));
    assert_eq!(o.rig.mutations(), 0, "Escape sends nothing");
}

#[gpui::test]
fn escape_closes_an_open_menu_before_the_confirm_under_it(cx: &mut TestAppContext) {
    let mut o = open(cx);
    o.update(|p, _| p.update_rebase_confirm = true);
    o.click_on("pr-comment-0-actions");
    o.escape();
    o.page.read_with(o.cx, |p, _| {
        assert!(p.update_rebase_confirm, "the menu took the key");
    });
    o.escape();
    o.page
        .read_with(o.cx, |p, _| assert!(!p.update_rebase_confirm));
}

#[gpui::test]
fn escape_closes_confirms_and_pickers_one_at_a_time(cx: &mut TestAppContext) {
    let mut o = open(cx);
    o.update(|p, _| {
        p.update_rebase_confirm = true;
        p.resolve_picker = Some("T_0".into());
        p.meta_edit = Some(PrMetaEditor::Milestone {
            rows: Vec::new(),
            chosen: None,
        });
    });
    let open = |o: &mut Opened| {
        o.page.read_with(o.cx, |p, _| {
            (
                p.update_rebase_confirm,
                p.resolve_picker.is_some(),
                p.meta_edit.is_some(),
            )
        })
    };
    assert_eq!(open(&mut o), (true, true, true));
    o.escape();
    assert_eq!(open(&mut o), (false, true, true));
    o.escape();
    assert_eq!(open(&mut o), (false, false, true));
    o.escape();
    assert_eq!(open(&mut o), (false, false, false));
}

#[gpui::test]
fn escape_closes_a_rail_action_confirm(cx: &mut TestAppContext) {
    let mut o = open(cx);
    o.cx.update(|window, cx| {
        o.page.update(cx, |p, cx| {
            p.open_merge_confirm(ConfirmKind::ConvertToDraft, window, cx)
        })
    });
    let confirm = |o: &mut Opened| o.page.read_with(o.cx, |p, _| p.merge_confirm.current());
    assert_eq!(confirm(&mut o), Some(ConfirmKind::ConvertToDraft));
    o.escape();
    assert_eq!(confirm(&mut o), None);
    assert_eq!(o.rig.mutations(), 0);
}

#[gpui::test]
fn escape_leaves_editors_and_their_text(cx: &mut TestAppContext) {
    let mut o = open(cx);

    let comment = o.page.read_with(o.cx, |p, _| p.comment.clone());
    o.focus(&comment);
    o.cx.simulate_input("unsent comment");
    o.escape();
    comment.read_with(o.cx, |s, _| assert_eq!(s.value(), "unsent comment"));

    o.cx.update(|window, cx| {
        o.page
            .update(cx, |p, cx| p.start_edit_description(window, cx))
    });
    let editor = o
        .page
        .read_with(o.cx, |p, _| p.description_edit.clone().expect("editor"));
    o.focus(&editor);
    o.cx.simulate_input("new description");
    o.escape();
    o.page
        .read_with(o.cx, |p, _| assert!(p.description_edit.is_some()));
    editor.read_with(o.cx, |s, _| assert_eq!(s.value(), "new description"));

    o.cx.update(|window, cx| {
        o.page.update(cx, |p, cx| {
            p.start_edit_row("IC_1".into(), "a comment".into(), window, cx)
        })
    });
    let (_, row) = o
        .page
        .read_with(o.cx, |p, _| p.timeline_edit.clone().expect("row editor"));
    o.focus(&row);
    o.escape();
    o.page
        .read_with(o.cx, |p, _| assert!(p.timeline_edit.is_some()));
}

#[gpui::test]
fn escape_from_an_editor_still_closes_a_confirm(cx: &mut TestAppContext) {
    let mut o = open(cx);
    let comment = o.page.read_with(o.cx, |p, _| p.comment.clone());
    o.focus(&comment);
    o.cx.simulate_input("unsent");
    o.update(|p, _| p.update_rebase_confirm = true);
    o.focus(&comment);
    o.escape();
    o.page
        .read_with(o.cx, |p, _| assert!(!p.update_rebase_confirm));
    comment.read_with(o.cx, |s, _| assert_eq!(s.value(), "unsent"));
}

#[gpui::test]
fn the_gated_runs_panel_closes_only_while_its_comment_is_empty(cx: &mut TestAppContext) {
    let mut o = open(cx);
    let comment = o.cx.update(|window, cx| {
        let comment = cx.new(|cx| TextareaState::new(window, cx));
        o.page.update(cx, |p, _| {
            p.gate_review = Some(GateReview {
                run_id: 1,
                environments: Vec::new(),
                approvals: None,
                comment: comment.clone(),
            });
        });
        comment
    });
    o.cx.update(|window, cx| {
        comment.update(cx, |s, cx| s.set_value("looks fine", window, cx));
    });
    o.escape();
    o.page
        .read_with(o.cx, |p, _| assert!(p.gate_review.is_some()));
    o.cx.update(|window, cx| {
        comment.update(cx, |s, cx| s.set_value("", window, cx));
    });
    o.escape();
    o.page
        .read_with(o.cx, |p, _| assert!(p.gate_review.is_none()));
}

#[gpui::test]
fn a_body_selection_takes_escape_before_the_page(cx: &mut TestAppContext) {
    let mut o = open(cx);
    o.update(|p, _| p.update_rebase_confirm = true);
    assert!(
        o.page
            .read_with(o.cx, |p, _| p.page_bodies().painted("IC_1", 0))
            .is_none()
    );
    let from = at(&o.page, o.cx, "IC_1", 0, 0);
    let to = at(&o.page, o.cx, "IC_1", 0, 4);
    drag(from, to, o.cx);
    assert_eq!(selected(o.cx), "a co");

    o.escape();
    assert_eq!(selected(o.cx), "");
    o.page.read_with(o.cx, |p, _| {
        assert!(p.update_rebase_confirm, "spent on the selection");
    });

    // The body keeps focus and nothing is selected: the key goes on up.
    click(from, o.cx);
    o.escape();
    o.page
        .read_with(o.cx, |p, _| assert!(!p.update_rebase_confirm));
    // And with nothing left it closes nothing.
    o.escape();
}
