//! A real `escape` keystroke on each sub-page with nothing open: the
//! page stays (it has its own navigation keys, docs/0048).

use std::sync::Arc;

use gpui::{AppContext as _, Entity, Focusable as _, TestAppContext, VisualTestContext};

use dashboard_core::nav::Navigator;
use dashboard_core::paths::AppPaths;

use super::GithubPage;
use crate::auth::MockTokenStore;
use crate::drafts::DraftStore;
use crate::markdown::selection_testing::{Offline, keys, rooted};
use crate::service::{AuthStatus, GithubCache, GithubState};
use crate::{api, gql};

fn host(cx: &mut TestAppContext) -> (Entity<GithubPage>, &mut VisualTestContext) {
    cx.update(gpui_component::init);
    cx.update(dashboard_core::status::init);
    cx.update(dashboard_core::toasts::init);
    cx.update(crate::escape::register);
    cx.update(|cx| cx.background_executor().allow_parking());
    let state = cx.update(|cx| {
        cx.new(|_| {
            let mut state = GithubState::new(
                Arc::new(Offline),
                Arc::new(MockTokenStore::with("t0k".into())),
                Default::default(),
                Default::default(),
                GithubCache::new(AppPaths::init()),
                DraftStore::at_tmp("page-escape"),
            );
            state.auth = AuthStatus::Connected;
            state
        })
    });
    rooted(cx, |window, cx| {
        let nav = cx.new(|_| Navigator::default());
        GithubPage::new(state, nav, window, cx)
    })
}

fn repo() -> gql::Repo {
    let mut repo = super::tests::repo("acme/one", None);
    repo.node_id = Some("R_1".into());
    repo
}

/// Escape twice: neither press may take the page away.
fn press_escape(vcx: &mut VisualTestContext) {
    vcx.run_until_parked();
    keys("escape", vcx);
    keys("escape", vcx);
}

#[gpui::test]
fn the_pr_page_stays(cx: &mut TestAppContext) {
    let (page, vcx) = host(cx);
    let summary = super::tests::pr(7, "probe", None);
    vcx.update(|window, cx| {
        page.update(cx, |p, cx| {
            p.open_pr("acme/one", &summary, None, window, cx)
        })
    });
    press_escape(vcx);
    page.read_with(vcx, |p, _| assert!(p.pr.is_some()));
}

#[gpui::test]
fn the_issue_page_stays(cx: &mut TestAppContext) {
    let (page, vcx) = host(cx);
    let issue = gql::Issue {
        key: "acme/one#7".into(),
        database_id: None,
        number: 7,
        title: "probe".into(),
        state: None,
        author: None,
        updated_at: None,
        url: "https://probe".into(),
        labels: None,
    };
    vcx.update(|window, cx| {
        page.update(cx, |p, cx| {
            p.open_issue("acme/one", &issue, None, window, cx)
        })
    });
    press_escape(vcx);
    page.read_with(vcx, |p, _| assert!(p.issue.is_some()));
}

#[gpui::test]
fn the_notification_page_stays(cx: &mut TestAppContext) {
    let (page, vcx) = host(cx);
    let thread = api::Notification {
        id: "1".into(),
        subject: api::Subject {
            title: "probe".into(),
            kind: "Discussion".into(),
            url: None,
            latest_comment_url: None,
        },
        repository: api::RepoRef {
            full_name: "acme/one".into(),
        },
        updated_at: None,
        unread: true,
        reason: None,
    };
    vcx.update(|window, cx| page.update(cx, |p, cx| p.open_notification(thread, window, cx)));
    press_escape(vcx);
    page.read_with(vcx, |p, _| assert!(p.notification.is_some()));
}

#[gpui::test]
fn the_issue_creator_stays_with_its_text(cx: &mut TestAppContext) {
    let (page, vcx) = host(cx);
    vcx.update(|window, cx| page.update(cx, |p, cx| p.open_creator(&repo(), window, cx)));
    vcx.run_until_parked();
    let creator = page.read_with(vcx, |p, _| p.creator.clone().expect("creator"));
    // From the page itself and from inside the title field.
    press_escape(vcx);
    vcx.update(|window, cx| {
        let title = creator.read(cx).title.focus_handle(cx);
        window.focus(&title, cx);
    });
    vcx.simulate_input("typed");
    press_escape(vcx);
    page.read_with(vcx, |p, _| assert!(p.creator_open));
    creator.read_with(vcx, |c, cx| assert_eq!(c.title.read(cx).value(), "typed"));
}

#[gpui::test]
fn the_pr_creator_stays_with_its_text(cx: &mut TestAppContext) {
    let (page, vcx) = host(cx);
    vcx.update(|window, cx| page.update(cx, |p, cx| p.open_creator_pr(&repo(), window, cx)));
    vcx.run_until_parked();
    let creator = page.read_with(vcx, |p, _| p.creator_pr.clone().expect("creator"));
    press_escape(vcx);
    vcx.update(|window, cx| {
        let title = creator.read(cx).title.focus_handle(cx);
        window.focus(&title, cx);
    });
    vcx.simulate_input("typed");
    press_escape(vcx);
    page.read_with(vcx, |p, _| assert!(p.creator_pr_open));
    creator.read_with(vcx, |c, cx| assert_eq!(c.title.read(cx).value(), "typed"));
}
