//! Queued review drafts draw as markdown (docs/0017 D6, docs/0030 D4) and
//! keep their parsed bodies in step as drafts come and go.

use gpui::{Entity, TestAppContext, VisualTestContext};

use super::super::test_rig::{Rig, server};
use super::tests::{Opened, open_files};
use crate::gql;
use crate::markdown::selection_testing::{click, clipboard, keys, secondary};
use crate::pr_page::{LineDraft, PrDetailPage};

fn draft(line: u32, body: &str) -> LineDraft {
    LineDraft {
        path: "src/main.rs".into(),
        side: gql::DiffSide::Right,
        line,
        start: None,
        body: body.into(),
    }
}

/// Queues `drafts` on the Files tab, as the composer does.
fn queue(o: &mut Opened<'_>, drafts: Vec<LineDraft>) {
    o.page.update(o.cx, |page, cx| {
        page.drafts.extend(drafts);
        page.sync_bodies(cx);
        cx.notify();
    });
    o.cx.run_until_parked();
}

/// What Select All and Copy take from the draft at `ix`.
fn copied(o: &mut Opened<'_>, ix: usize) -> String {
    let at = o.at(&PrDetailPage::draft_node(ix), 0, 2);
    click(at, o.cx);
    keys(&secondary("a"), o.cx);
    keys(&secondary("c"), o.cx);
    clipboard(o.cx).expect("copied")
}

/// The page's bodies hold exactly what it draws, and no draw parsed on the
/// spot.
fn assert_in_step(page: &Entity<PrDetailPage>, cx: &mut VisualTestContext) {
    page.read_with(cx, |page, cx| {
        let texts = page.body_texts(cx);
        assert!(
            page.bodies
                .is_current(texts.iter().map(|(node, text)| (node.as_ref(), *text))),
            "the bodies are in step with the page"
        );
        assert_eq!(page.bodies.fallbacks(), 0, "no draw parsed on the spot");
    });
}

#[gpui::test]
fn a_queued_review_draft_draws_as_markdown(cx: &mut TestAppContext) {
    let mut o = open_files(cx);
    queue(
        &mut o,
        vec![draft(2, "# Draft heading\n\nsome **bold** text")],
    );
    // A heading and a paragraph: two leaves, no markdown syntax in the text.
    let _ = o.at(&PrDetailPage::draft_node(0), 1, 0);
    assert_eq!(copied(&mut o, 0), "Draft heading\n\nsome bold text");
    assert_in_step(&o.page, o.cx);
}

#[gpui::test]
fn discarding_a_draft_moves_the_next_one_into_its_key(cx: &mut TestAppContext) {
    let mut o = open_files(cx);
    queue(
        &mut o,
        vec![draft(1, "first **draft**"), draft(2, "second *draft*")],
    );
    let second = PrDetailPage::draft_node(1);
    assert!(o.page.read_with(o.cx, |page, _| page.bodies.holds(&second)));

    // The first chip's own Discard.
    let discard = o.cx.debug_bounds("pr-draft-0-discard").expect("the button");
    click(discard.center(), o.cx);

    o.page.read_with(o.cx, |page, _| {
        assert_eq!(page.drafts.len(), 1);
        assert!(!page.bodies.holds(&second), "the last key is gone");
        let view = page
            .bodies
            .view(&PrDetailPage::draft_node(0), "second *draft*");
        assert!(view.selected.is_some(), "the shifted draft is selectable");
    });
    assert_eq!(copied(&mut o, 0), "second draft");
    assert_in_step(&o.page, o.cx);
}

#[gpui::test]
fn a_confirmed_review_drops_the_drafts_it_carried(cx: &mut TestAppContext) {
    let rig = Rig::new(
        cx,
        server("aaa", "MERGEABLE"),
        vec![server("aaa", "MERGEABLE")],
    );
    let window = rig.open_droppable(cx);
    cx.run_until_parked();
    cx.update(|cx| {
        window
            .update(cx, |page, window, cx| {
                page.drafts.push(draft(1, "queued **draft**"));
                page.sync_bodies(cx);
                assert!(page.bodies.holds(&PrDetailPage::draft_node(0)));
                page.submit_review(window, cx);
            })
            .unwrap();
    });
    cx.run_until_parked();
    assert_eq!(rig.mutations(), 1, "the batch was sent");
    cx.update(|cx| {
        window
            .update(cx, |page, _, cx| {
                assert!(page.drafts.is_empty(), "the batch consumed the draft");
                assert!(
                    !page.bodies.holds(&PrDetailPage::draft_node(0)),
                    "its body went with it"
                );
                let texts = page.body_texts(cx);
                assert!(
                    page.bodies
                        .is_current(texts.iter().map(|(node, text)| (node.as_ref(), *text)))
                );
            })
            .unwrap();
    });
}
