//! Selecting and copying in the preview (docs/0087 §9).

use std::sync::Arc;

use gpui::{AppContext as _, TestAppContext};

use super::{NewPrPage, PREVIEW};
use crate::drafts::DraftStore;
use crate::markdown::PageBodies;
use crate::markdown::selection_testing::{
    HasBodies, Offline, at, click, clipboard, drag, keys, rooted, secondary, selected,
};
use crate::service::{GithubCache, GithubState};

impl HasBodies for NewPrPage {
    fn page_bodies(&self) -> &PageBodies {
        &self.bodies
    }
}

#[gpui::test]
fn the_preview_selects_copies_and_clears_on_escape(cx: &mut TestAppContext) {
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
                DraftStore::at_tmp("new_pr_page-selection"),
            )
        })
    });
    let (page, vcx) = rooted(cx, |window, cx| {
        NewPrPage::new(state, "o/r".into(), "R_9".into(), window, cx)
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

    keys("escape", vcx);
    assert_eq!(selected(vcx), "");

    click(from, vcx);
    keys(&secondary("a"), vcx);
    keys(&secondary("c"), vcx);
    assert_eq!(clipboard(vcx).as_deref(), Some("preview body"));
}

#[gpui::test]
fn a_template_landing_while_previewing_resyncs_the_preview(cx: &mut TestAppContext) {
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
                DraftStore::at_tmp("new_pr_page-preview-template"),
            )
        })
    });
    let (page, vcx) = rooted(cx, |window, cx| {
        NewPrPage::new(state, "o/r".into(), "R_9".into(), window, cx)
    });
    // The preview of an empty body is up when the template lands.
    page.update(vcx, |page, cx| page.toggle_preview(cx));
    vcx.run_until_parked();
    let template = "# Template\n\nsome **bold** text";
    let body = serde_json::json!({ "data": { "repository": {
        "pullRequestTemplates": [{ "body": template }]
    } } });
    vcx.update(|window, cx| {
        page.update(cx, |page, cx| {
            page.apply_pr_template(
                crate::service::SpecResult {
                    kind: crate::service::Kind::RepoPrTemplates,
                    ident: None,
                    status: 200,
                    etag: None,
                    rate: None,
                    body: Some(body.to_string()),
                    network: None,
                    cursor: None,
                },
                window,
                cx,
            );
        });
    });
    vcx.run_until_parked();
    let current = page.read_with(vcx, |page, _| page.bodies.is_current([(PREVIEW, template)]));
    assert!(current, "the preview holds the template's parse");
    let point = at(&page, vcx, PREVIEW, 1, 1);
    click(point, vcx);
    keys(&secondary("a"), vcx);
    keys(&secondary("c"), vcx);
    assert_eq!(
        clipboard(vcx).as_deref(),
        Some("Template\n\nsome bold text")
    );
}
