//! Selecting and copying on the PR page (docs/0087 §9).

use std::ops::Range;

use gpui::{
    ClipboardItem, Entity, EntityId, Focusable as _, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext, point, px,
};

use super::super::test_rig::{NUMBER, REPO, Rig, server};
use crate::api::PrFile;
use crate::gql;
use crate::http::HttpResult;
use crate::markdown::PageBodies;
use crate::markdown::selection_testing::{
    HasBodies, at, click, clipboard, drag, keys, painted, rooted, secondary, selected,
};
use crate::pr_page::{Fetch, PrDetailPage, PrTab};
use crate::usage::{Origin, Surface, Trigger};

fn detail_json(first: &str, second: &str) -> String {
    serde_json::json!({ "data": { "repository": { "pullRequest": {
        "id": "PR_7", "number": NUMBER, "title": "probe", "url": "u",
        "state": "OPEN", "isDraft": false, "createdAt": "2026-09-01T00:00:00Z",
        "headRefName": "feature", "headRefOid": "a", "mergeable": "MERGEABLE",
        "comments": { "nodes": [
            { "id": "IC_1", "body": first, "createdAt": "2026-09-02T00:00:00Z" },
            { "id": "IC_2", "body": second, "createdAt": "2026-09-03T00:00:00Z" },
        ] },
    } } } })
    .to_string()
}

impl HasBodies for PrDetailPage {
    fn page_bodies(&self) -> &PageBodies {
        &self.bodies
    }
}

struct Opened<'a> {
    rig: Rig,
    page: Entity<PrDetailPage>,
    cx: &'a mut VisualTestContext,
}

impl Opened<'_> {
    /// Lands a detail with these two comments, as a manual refresh does.
    fn land(&mut self, first: &str, second: &str) {
        *self.rig.http.detail_override.lock().unwrap() = Some(HttpResult {
            status: 200,
            etag: None,
            rate: None,
            body: Some(detail_json(first, second)),
        });
        self.page.update(self.cx, |page, cx| {
            page.fetch_detail(Origin::new(Surface::PrPage, Trigger::Manual), cx);
        });
        self.cx.run_until_parked();
    }

    fn at(&mut self, node: &str, leaf: usize, index: usize) -> Point<Pixels> {
        at(&self.page, self.cx, node, leaf, index)
    }

    fn painted(&mut self, node: &str, leaf: usize) -> Option<Range<usize>> {
        painted(&self.page, self.cx, node, leaf)
    }

    fn identity(&mut self, node: &str) -> EntityId {
        self.page
            .read_with(self.cx, |page, _| page.bodies.identity(node))
    }
}

fn open<'a>(first: &str, second: &str, cx: &'a mut TestAppContext) -> Opened<'a> {
    let rig = Rig::new(cx, server("a", "MERGEABLE"), vec![server("a", "MERGEABLE")]);
    let state = rig.state.clone();
    let (page, vcx) = rooted(cx, |window, cx| {
        PrDetailPage::new(state, REPO.into(), NUMBER, None, window, cx)
    });
    let mut opened = Opened { rig, page, cx: vcx };
    opened.land(first, second);
    opened
}

#[gpui::test]
fn a_drag_into_the_next_comment_re_renders_and_copies_the_first(cx: &mut TestAppContext) {
    let mut o = open("```\n    indented code\n```", "lower body", cx);
    let (from, to) = (o.at("IC_1", 0, 0), o.at("IC_2", 0, 5));
    drag(from, to, o.cx);
    // Painted: the page was re-rendered for the selection alone.
    assert_eq!(o.painted("IC_1", 0), Some(0..17));
    assert_eq!(o.painted("IC_2", 0), None);
    keys(&secondary("c"), o.cx);
    // The indentation the window's own Copy would trim stays.
    assert_eq!(clipboard(o.cx).as_deref(), Some("    indented code"));
}

#[gpui::test]
fn select_all_and_copy_take_the_pressed_body_not_the_composer(cx: &mut TestAppContext) {
    let mut o = open("first body", "second body", cx);
    o.cx.update(|window, cx| {
        let composer = o.page.read(cx).comment.focus_handle(cx);
        window.focus(&composer, cx);
    });
    o.cx.simulate_input("draft");
    o.cx.write_to_clipboard(ClipboardItem::new_string("untouched".into()));
    let at = o.at("IC_2", 0, 2);
    click(at, o.cx);
    keys(&secondary("a"), o.cx);
    assert_eq!(o.painted("IC_2", 0), Some(0..11), "re-rendered");
    assert_eq!(o.painted("IC_1", 0), None);
    keys(&secondary("c"), o.cx);
    assert_eq!(clipboard(o.cx).as_deref(), Some("second body"));
}

#[gpui::test]
fn select_all_replaces_a_selection_elsewhere(cx: &mut TestAppContext) {
    let mut o = open("first body", "second body", cx);
    let (from, to) = (o.at("IC_1", 0, 0), o.at("IC_1", 0, 5));
    drag(from, to, o.cx);
    let at = o.at("IC_2", 0, 2);
    click(at, o.cx);
    keys(&secondary("a"), o.cx);
    assert_eq!(selected(o.cx), "second body");
    assert_eq!(o.painted("IC_1", 0), None);
}

#[gpui::test]
fn escape_clears_a_selection(cx: &mut TestAppContext) {
    let mut o = open("first body", "second body", cx);
    let (from, to) = (o.at("IC_1", 0, 0), o.at("IC_1", 0, 5));
    drag(from, to, o.cx);
    assert_eq!(selected(o.cx), "first");
    keys("escape", o.cx);
    assert_eq!(selected(o.cx), "");
    assert_eq!(o.painted("IC_1", 0), None, "re-rendered");

    // A whole body selected from the keyboard goes the same way.
    keys(&secondary("a"), o.cx);
    assert_eq!(o.painted("IC_1", 0), Some(0..10));
    keys("escape", o.cx);
    assert_eq!(o.painted("IC_1", 0), None);
}

#[gpui::test]
fn a_refetch_keeps_a_selection_until_the_text_changes(cx: &mut TestAppContext) {
    let mut o = open("first body", "second body", cx);
    let (from, to) = (o.at("IC_1", 0, 0), o.at("IC_1", 0, 5));
    drag(from, to, o.cx);
    let held = o.identity("IC_1");

    o.land("first body", "second body");
    assert_eq!(selected(o.cx), "first");
    assert_eq!(o.painted("IC_1", 0), Some(0..5));
    o.land("first body", "second body, edited");
    assert_eq!(selected(o.cx), "first", "another body's edit");
    assert_eq!(o.identity("IC_1"), held);

    // The focus stays on the body through its replacement.
    o.land("a new first body", "second body, edited");
    assert_ne!(o.identity("IC_1"), held);
    assert_eq!(selected(o.cx), "");
    keys(&secondary("a"), o.cx);
    assert_eq!(selected(o.cx), "a new first body");
}

// --- Files tab (docs/0087 §9) ----------------------------------------------

fn thread(body: &str) -> gql::PrThread {
    gql::PrThread {
        id: "T_0".into(),
        path: "src/main.rs".into(),
        line: Some(1),
        start_line: None,
        side: gql::DiffSide::Right,
        subject: gql::ThreadSubject::Line,
        is_outdated: false,
        is_resolved: false,
        resolved_by: None,
        viewer_can_reply: false,
        viewer_can_resolve: false,
        viewer_can_unresolve: false,
        comments: vec![gql::PrThreadComment {
            id: "TC_0".into(),
            author: None,
            body: body.into(),
            created_at: None,
            updated_at: None,
            last_edited_at: None,
            url: None,
            viewer_can_update: false,
            viewer_can_delete: false,
            viewer_did_author: false,
        }],
        comments_total: 1,
    }
}

/// The Files tab over one diff with a thread under its first line.
fn open_files<'a>(cx: &'a mut TestAppContext) -> Opened<'a> {
    let o = open("unused", "unused too", cx);
    o.page.update(o.cx, |page, cx| {
        page.tab = PrTab::Files;
        page.files = Fetch::ready(vec![PrFile {
            filename: "src/main.rs".into(),
            status: "modified".into(),
            additions: 2,
            deletions: 0,
            changes: 2,
            patch: Some("@@ -0,0 +1,2 @@\n+alpha alpha alpha\n+omega omega omega".into()),
        }]);
        page.threads = Fetch::ready(gql::PrThreads {
            total_count: 1,
            nodes: vec![thread("card body text")],
        });
        page.sync_bodies(cx);
        page.apply_files_payload(cx);
        cx.notify();
    });
    o.cx.run_until_parked();
    o
}

/// A point on the diff line just above or below the thread card.
fn diff_line(o: &mut Opened<'_>, below: bool, x: Pixels) -> Point<Pixels> {
    let card = o.cx.debug_bounds("pr-thread-0-card").expect("the card");
    // Past the annotation's own padding, onto the neighbouring code line.
    let y = if below {
        card.bottom() + px(13.)
    } else {
        card.top() - px(34.)
    };
    point(card.left() + x, y)
}

#[gpui::test]
fn the_diff_alone_still_selects_and_copies(cx: &mut TestAppContext) {
    let mut o = open_files(cx);
    let (from, to) = (
        diff_line(&mut o, false, px(40.)),
        diff_line(&mut o, false, px(900.)),
    );
    drag(from, to, o.cx);
    keys(&secondary("c"), o.cx);
    // The diff's own Copy: the source line, newline and all.
    assert_eq!(clipboard(o.cx).as_deref(), Some("alpha alpha alpha\n"));
}

#[gpui::test]
fn a_drag_from_a_diff_line_into_a_card_copies_only_the_diff(cx: &mut TestAppContext) {
    let mut o = open_files(cx);
    let (from, to) = (diff_line(&mut o, false, px(40.)), o.at("TC_0", 0, 4));
    drag(from, to, o.cx);
    assert_eq!(o.painted("TC_0", 0), None);
    keys(&secondary("c"), o.cx);
    assert_eq!(clipboard(o.cx).as_deref(), Some("alpha alpha alpha\n"));
}

#[gpui::test]
fn a_drag_from_a_card_onto_a_diff_line_copies_only_the_card(cx: &mut TestAppContext) {
    let mut o = open_files(cx);
    let (from, to) = (o.at("TC_0", 0, 5), diff_line(&mut o, true, px(900.)));
    drag(from, to, o.cx);
    assert_eq!(o.painted("TC_0", 0), Some(5..14));
    keys(&secondary("c"), o.cx);
    assert_eq!(clipboard(o.cx).as_deref(), Some("body text"));
}

#[gpui::test]
fn select_all_in_a_card_takes_the_card_not_the_diff(cx: &mut TestAppContext) {
    let mut o = open_files(cx);
    let at = o.at("TC_0", 0, 2);
    click(at, o.cx);
    keys(&secondary("a"), o.cx);
    keys(&secondary("c"), o.cx);
    assert_eq!(clipboard(o.cx).as_deref(), Some("card body text"));
}

/// The gutter selects whole lines; this starts inside the first line's code,
/// where a drag selects text.
const IN_CODE: f32 = 130.;

#[gpui::test]
fn a_diff_drag_keeps_its_selection_over_a_card(cx: &mut TestAppContext) {
    let mut o = open_files(cx);
    let from = diff_line(&mut o, false, px(IN_CODE));
    let card = o.at("TC_0", 0, 4);
    o.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    o.cx.run_until_parked();
    // Twice: the first move may still meet the card as it was drawn before
    // the press.
    for to in [card, card + point(px(2.), px(0.))] {
        o.cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
        o.cx.run_until_parked();
    }
    let held = selected(o.cx);
    assert!(held.starts_with("pha alpha"), "held: {held:?}");
    assert_eq!(o.painted("TC_0", 0), None);
    o.cx.simulate_mouse_up(card, MouseButton::Left, Modifiers::default());
    o.cx.run_until_parked();
    assert_eq!(selected(o.cx), held, "released over the card");

    // The card takes part again once the button is up.
    let (from, to) = (o.at("TC_0", 0, 0), o.at("TC_0", 0, 4));
    drag(from, to, o.cx);
    assert_eq!(selected(o.cx), "card");
}

#[gpui::test]
fn a_queued_review_draft_draws_as_markdown(cx: &mut TestAppContext) {
    let mut o = open_files(cx);
    o.page.update(o.cx, |page, cx| {
        page.drafts.push(crate::pr_page::LineDraft {
            path: "src/main.rs".into(),
            side: gql::DiffSide::Right,
            line: 2,
            start: None,
            body: "# Draft heading\n\nsome **bold** text".into(),
        });
        page.sync_bodies(cx);
        cx.notify();
    });
    o.cx.run_until_parked();
    let node = PrDetailPage::draft_node(0);
    // A heading and a paragraph: two leaves, no markdown syntax in the text.
    let _ = o.at(&node, 1, 0);
    let at = o.at(&node, 0, 2);
    click(at, o.cx);
    keys(&secondary("a"), o.cx);
    keys(&secondary("c"), o.cx);
    assert_eq!(
        clipboard(o.cx).as_deref(),
        Some("Draft heading\n\nsome bold text")
    );
}
