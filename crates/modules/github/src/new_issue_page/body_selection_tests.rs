//! Selecting and copying in the preview (docs/0087 §9).

use std::sync::Arc;

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::{NewIssuePage, PREVIEW};
use crate::drafts::DraftStore;
use crate::markdown::PageBodies;
use crate::markdown::selection_testing::{
    HasBodies, Offline, at, click, clipboard, drag, keys, rooted, secondary, selected,
};
use crate::service::{GithubCache, GithubState};

const WRAPPER: &str = "new-issue-body-preview-body";

impl HasBodies for NewIssuePage {
    fn page_bodies(&self) -> &PageBodies {
        &self.bodies
    }
}

/// The page with `text` typed and the preview shown.
fn previewing<'a>(
    text: &'static str,
    cx: &'a mut TestAppContext,
) -> (Entity<NewIssuePage>, &'a mut VisualTestContext) {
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
    let (page, vcx) = rooted(cx, |window, cx| {
        NewIssuePage::new(state, "o/r".into(), "R_9".into(), window, cx)
    });
    vcx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.body.update(cx, |s, cx| s.set_value(text, window, cx));
            page.toggle_preview(cx);
        });
    });
    vcx.run_until_parked();
    (page, vcx)
}

#[gpui::test]
fn the_preview_selects_copies_and_clears_on_escape(cx: &mut TestAppContext) {
    let (page, vcx) = previewing("preview body", cx);
    assert!(vcx.debug_bounds(WRAPPER).is_some());

    let from = at(&page, vcx, PREVIEW, 0, 0);
    let to = at(&page, vcx, PREVIEW, 0, 7);
    drag(from, to, vcx);
    keys(&secondary("c"), vcx);
    assert_eq!(clipboard(vcx).as_deref(), Some("preview"));

    keys("escape", vcx);
    assert_eq!(selected(vcx), "");

    click(from, vcx);
    keys(&secondary("a"), vcx);
    keys(&secondary("c"), vcx);
    assert_eq!(clipboard(vcx).as_deref(), Some("preview body"));
}

#[gpui::test]
fn an_empty_preview_has_no_selectable_body(cx: &mut TestAppContext) {
    let (_, vcx) = previewing("", cx);
    assert!(vcx.debug_bounds(WRAPPER).is_none());
}

#[gpui::test]
fn a_template_or_blank_picked_while_previewing_resyncs_the_preview(cx: &mut TestAppContext) {
    let (page, vcx) = previewing("old body", cx);
    vcx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.apply_template(
                crate::gql::IssueTemplate {
                    name: "Bug".into(),
                    title: None,
                    about: None,
                    body: Some("# Template\n\nsome **bold** text".into()),
                },
                window,
                cx,
            );
        });
    });
    vcx.run_until_parked();
    let current = page.read_with(vcx, |page, _| {
        page.bodies
            .is_current([(PREVIEW, "# Template\n\nsome **bold** text")])
    });
    assert!(current, "the preview holds the template's parse");
    // Drawn from the store: a heading and a paragraph, selectable.
    let point = at(&page, vcx, PREVIEW, 1, 1);
    click(point, vcx);
    keys(&secondary("a"), vcx);
    keys(&secondary("c"), vcx);
    assert_eq!(
        clipboard(vcx).as_deref(),
        Some("Template\n\nsome bold text")
    );

    vcx.update(|window, cx| page.update(cx, |page, cx| page.pick_blank(window, cx)));
    vcx.run_until_parked();
    let current = page.read_with(vcx, |page, _| page.bodies.is_current([(PREVIEW, "")]));
    assert!(current, "Blank empties the preview");
}
