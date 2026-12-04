//! A body is always drawn parsed: from the store when it holds the text,
//! parsed on the spot when it does not (docs/0017).

use std::sync::Arc;

use gpui::{AppContext as _, TestAppContext};

use super::{BodySource, PageBodies};
use crate::markdown::parse_markdown_in_repo;

const REPO: &str = "o/r";

fn source(node: &str, text: &str) -> BodySource {
    BodySource {
        node: node.into(),
        text: text.into(),
    }
}

#[test]
fn a_body_the_store_does_not_hold_is_parsed_on_the_spot() {
    let bodies = PageBodies::in_repo(REPO);
    let view = bodies.view("IC_1", "some **bold** and #12");
    assert_eq!(
        &*view.blocks,
        &*parse_markdown_in_repo("some **bold** and #12", Some(REPO))
    );
    assert!(view.selected.is_none());
}

#[gpui::test]
fn a_synced_body_draws_its_parsed_blocks_and_its_selection(cx: &mut TestAppContext) {
    let mut bodies = PageBodies::in_repo(REPO);
    let owner = cx.update(|cx| cx.new(|_| ()).entity_id());
    cx.update(|cx| bodies.sync([source("IC_1", "# title")], owner, cx));
    assert!(bodies.is_current([("IC_1", "# title")]));
    let view = bodies.view("IC_1", "# title");
    assert!(view.selected.is_some());
    let held = view.blocks.clone();
    // The same text again: the same parse.
    cx.update(|cx| bodies.sync([source("IC_1", "# title")], owner, cx));
    assert!(Arc::ptr_eq(&bodies.view("IC_1", "# title").blocks, &held));
}

#[gpui::test]
fn a_body_whose_text_moved_on_is_parsed_from_the_new_text(cx: &mut TestAppContext) {
    let mut bodies = PageBodies::in_repo(REPO);
    let owner = cx.update(|cx| cx.new(|_| ()).entity_id());
    cx.update(|cx| bodies.sync([source("IC_1", "old *text*")], owner, cx));
    assert!(!bodies.is_current([("IC_1", "new **text**")]));
    // Drawn before the page syncs: the new text, parsed, not selectable.
    let view = bodies.view("IC_1", "new **text**");
    assert_eq!(
        &*view.blocks,
        &*parse_markdown_in_repo("new **text**", Some(REPO))
    );
    assert!(view.selected.is_none());
    // A body no longer listed is dropped.
    assert!(!bodies.is_current(std::iter::empty()));
}
