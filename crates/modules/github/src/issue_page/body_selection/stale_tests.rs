//! A stale cached document draws its bodies as markdown while its read
//! flies, and the read's answer replaces them (docs/0017, docs/0072 D3).

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::super::test_rig::{NUMBER, REPO, Reply, Rig, row};
use crate::gql;
use crate::issue_page::IssueDetailPage;
use crate::markdown::selection_testing::{at, click, clipboard, keys, rooted, secondary};
use crate::markdown::{Block, parse_markdown_in_repo};

const STALE_DESCRIPTION: &str = "# Stale heading\n\nsome **bold** text";
const STALE_COMMENT: &str = "- first item\n- second item";

fn issue_json(description: &str, comment: &str) -> serde_json::Value {
    serde_json::json!({ "issue": {
        "id": "I_7", "number": NUMBER, "title": "probe", "url": "u",
        "state": "OPEN", "createdAt": "2026-09-01T00:00:00Z",
        "body": description,
        "comments": { "nodes": [{ "id": "IC_1", "body": comment }] },
    } })
}

/// A store holding a stale document with markdown bodies; the read the
/// page dispatches answers `answer`.
fn stale_rig(cx: &mut TestAppContext, answer: Reply) -> Rig {
    let rig = Rig::new(cx, vec![answer], false);
    let detail = gql::issue_detail_from_value(&issue_json(STALE_DESCRIPTION, STALE_COMMENT))
        .expect("it parses");
    cx.update(|cx| {
        rig.state
            .update(cx, |s, _| s.land_issue_detail(REPO, NUMBER, detail));
    });
    rig.void_freshness(cx);
    rig
}

fn open<'a>(
    rig: &Rig,
    cx: &'a mut TestAppContext,
) -> (Entity<IssueDetailPage>, &'a mut VisualTestContext) {
    let state = rig.state.clone();
    rooted(cx, |window, cx| {
        IssueDetailPage::new(state, REPO.into(), row(), None, window, cx)
    })
}

/// The comment drew as its parsed list, from the store: no draw took the
/// one-frame fallback.
fn assert_drawn_from_the_store(page: &Entity<IssueDetailPage>, vcx: &mut VisualTestContext) {
    page.read_with(vcx, |page, _| {
        assert_eq!(page.bodies.fallbacks(), 0, "no draw parsed on the spot");
        let view = page.bodies.view("IC_1", STALE_COMMENT);
        assert!(view.selected.is_some(), "drawn from the store");
        assert_eq!(
            &*view.blocks,
            &*parse_markdown_in_repo(STALE_COMMENT, Some(REPO))
        );
        assert!(
            matches!(&*view.blocks, [Block::List { items, .. }] if items.len() == 2),
            "{:?}",
            view.blocks
        );
    });
}

/// What Select All and Copy take from the body of `node`.
fn copied(page: &Entity<IssueDetailPage>, vcx: &mut VisualTestContext, node: &str) -> String {
    let point = at(page, vcx, node, 0, 1);
    click(point, vcx);
    keys(&secondary("a"), vcx);
    keys(&secondary("c"), vcx);
    clipboard(vcx).expect("copied")
}

#[gpui::test]
fn a_stale_cached_issue_draws_its_bodies_as_markdown(cx: &mut TestAppContext) {
    // The refresh fails, so what is drawn is the stale document.
    let rig = stale_rig(cx, Reply::Status(500));
    let (page, vcx) = open(&rig, cx);
    assert_eq!(rig.detail_reads(), 1, "the stale document is revalidated");
    // A heading and a paragraph: two leaves, no markdown syntax in the text.
    let _ = at(&page, vcx, "I_7", 1, 0);
    assert_eq!(copied(&page, vcx, "I_7"), "Stale heading\n\nsome bold text");
    // A list of two items: two leaves where raw text would be one.
    let _ = at(&page, vcx, "IC_1", 1, 0);
    assert_drawn_from_the_store(&page, vcx);
}

#[gpui::test]
fn a_stale_cached_issue_swaps_in_the_refreshed_bodies(cx: &mut TestAppContext) {
    let fresh = serde_json::json!({ "data": { "repository":
        issue_json("fresh *body*", STALE_COMMENT) } });
    let rig = stale_rig(cx, Reply::Body(fresh.to_string()));
    let (page, vcx) = open(&rig, cx);
    assert_eq!(rig.detail_reads(), 1);
    assert_eq!(copied(&page, vcx, "I_7"), "fresh body");
}

#[gpui::test]
fn a_document_landed_elsewhere_draws_its_new_bodies_as_markdown(cx: &mut TestAppContext) {
    let rig = stale_rig(cx, Reply::Status(500));
    let (page, vcx) = open(&rig, cx);
    let held = page.read_with(vcx, |page, _| page.bodies.identity("I_7"));
    // Another surface lands a read: the page's own landing never runs.
    let detail =
        gql::issue_detail_from_value(&issue_json("# Elsewhere\n\nnew *text*", STALE_COMMENT))
            .expect("it parses");
    vcx.update(|_, cx| {
        rig.state.update(cx, |s, cx| {
            s.land_issue_detail(REPO, NUMBER, detail);
            cx.notify();
        });
    });
    vcx.run_until_parked();
    assert_ne!(
        page.read_with(vcx, |page, _| page.bodies.identity("I_7")),
        held,
        "the changed body is parsed again"
    );
    let _ = at(&page, vcx, "I_7", 1, 0);
    assert_eq!(copied(&page, vcx, "I_7"), "Elsewhere\n\nnew text");
    assert_drawn_from_the_store(&page, vcx);
}
