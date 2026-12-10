//! The repo crumb follows the open page's own repo, wherever the page
//! was opened from (docs/0016 D1, docs/0020 D1), and a click on it is a
//! plain forward visit (docs/0048).

use std::sync::Arc;

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use dashboard_core::module::ModuleNav as _;
use dashboard_core::nav::{Navigator, Page};
use dashboard_core::paths::AppPaths;

use super::{GithubNav, GithubPage};
use crate::auth::MockTokenStore;
use crate::drafts::DraftStore;
use crate::gql;
use crate::markdown::selection_testing::{Offline, rooted};
use crate::service::{AuthStatus, GithubCache, GithubState};

struct Rig<'a> {
    page: Entity<GithubPage>,
    nav: Entity<Navigator>,
    state: Entity<GithubState>,
    vcx: &'a mut VisualTestContext,
}

/// The module on screen, connected, with `acme/one` in the account's
/// repo list and nothing selected: the home view.
fn rig(cx: &mut TestAppContext) -> Rig<'_> {
    rig_with(cx, &["acme/one"])
}

/// The home view with `repos` as the account's repo list.
fn rig_with<'a>(cx: &'a mut TestAppContext, repos: &[&str]) -> Rig<'a> {
    let repos: Vec<gql::Repo> = repos.iter().map(|r| super::tests::repo(r, None)).collect();
    cx.update(gpui_component::init);
    cx.update(dashboard_core::status::init);
    cx.update(dashboard_core::toasts::init);
    cx.update(|cx| cx.background_executor().allow_parking());
    let state = cx.update(|cx| {
        cx.new(|_| {
            let mut state = GithubState::new(
                Arc::new(Offline),
                Arc::new(MockTokenStore::with("t0k".into())),
                Default::default(),
                Default::default(),
                GithubCache::new(AppPaths::init()),
                DraftStore::at_tmp("page-crumbs"),
            );
            state.auth = AuthStatus::Connected;
            state.repos = repos;
            state
        })
    });
    let nav = cx.update(|cx| cx.new(|_| Navigator::default()));
    let (page, vcx) = rooted(cx, {
        let (state, nav) = (state.clone(), nav.clone());
        move |window, cx| GithubPage::new(state, nav, window, cx)
    });
    vcx.update(|_, cx| nav.update(cx, |nav, cx| nav.go(Page::Module("github".into()), cx)));
    vcx.run_until_parked();
    Rig {
        page,
        nav,
        state,
        vcx,
    }
}

fn issue(number: i64) -> gql::Issue {
    gql::Issue {
        key: format!("acme/one#{number}"),
        database_id: None,
        number,
        title: "probe".into(),
        state: None,
        author: None,
        updated_at: None,
        url: "https://probe".into(),
        labels: None,
    }
}

impl Rig<'_> {
    /// The crumb labels, each with whether it is clickable.
    fn crumbs(&mut self) -> Vec<(String, bool)> {
        self.vcx.run_until_parked();
        self.nav.read_with(self.vcx, |nav, _| {
            nav.crumbs()
                .iter()
                .map(|c| (c.label.to_string(), c.on_click.is_some()))
                .collect()
        })
    }

    fn selected(&mut self) -> Option<String> {
        self.state.read_with(self.vcx, |s, _| s.selected.clone())
    }

    fn head(&mut self) -> String {
        self.nav
            .read_with(self.vcx, |nav, _| nav.history_entries_last_key())
    }

    fn open_pr(&mut self, repo: &str, number: i64) {
        let summary = super::tests::pr(number, "probe", None);
        let page = self.page.clone();
        self.vcx.update(|window, cx| {
            page.update(cx, |p, cx| p.open_pr(repo, &summary, None, window, cx))
        });
        self.vcx.run_until_parked();
    }

    fn open_issue(&mut self, repo: &str, number: i64) {
        let issue = issue(number);
        let page = self.page.clone();
        self.vcx.update(|window, cx| {
            page.update(cx, |p, cx| p.open_issue(repo, &issue, None, window, cx))
        });
        self.vcx.run_until_parked();
    }

    fn pr_open(&mut self) -> bool {
        self.page.read_with(self.vcx, |p, _| p.pr.is_some())
    }

    fn click_repo_crumb(&mut self) {
        let nav = self.nav.clone();
        self.vcx.update(|window, cx| {
            let action = nav.read(cx).crumbs()[0]
                .on_click
                .clone()
                .expect("the repo crumb is clickable");
            action(window, cx);
        });
        self.vcx.run_until_parked();
    }

    /// Back, re-activated the way the shell does it: a module place is
    /// restored, the module root collapses. Returns the landed key.
    fn back(&mut self) -> String {
        self.step(false)
    }

    /// Forward, re-activated like [`Self::back`].
    fn forward(&mut self) -> String {
        self.step(true)
    }

    fn step(&mut self, forward: bool) -> String {
        let (nav, page) = (self.nav.clone(), self.page.clone());
        let key = self.vcx.update(|window, cx| {
            let route = nav
                .update(cx, |nav, cx| {
                    if forward {
                        nav.forward(cx)
                    } else {
                        nav.back(cx)
                    }
                })
                .expect("a trail entry");
            let history = GithubNav {
                page: page.downgrade(),
            };
            if route.key() == "mod:github" {
                history.collapse(window, cx);
            } else {
                history.restore(route.payload(), window, cx);
            }
            route.key().to_string()
        });
        self.vcx.run_until_parked();
        key
    }
}

fn crumb(label: &str, clickable: bool) -> (String, bool) {
    (label.to_string(), clickable)
}

#[gpui::test]
fn a_pr_opened_from_home_names_its_repo(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    assert_eq!(rig.crumbs(), vec![], "home: no repo crumb");
    rig.open_pr("acme/one", 7);
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#7", false)]);
    assert_eq!(rig.selected(), None, "opening a PR selects nothing");
}

#[gpui::test]
fn an_issue_opened_from_home_names_its_repo(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    let page = rig.page.clone();
    rig.vcx.update(|window, cx| {
        page.update(cx, |p, cx| {
            p.open_issue("acme/one", &issue(9), None, window, cx)
        })
    });
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#9", false)]);
}

#[gpui::test]
fn a_notification_hand_off_names_its_repo(cx: &mut TestAppContext) {
    // The notification page's subject hand-off goes through
    // `open_subject`, the same path as cross-reference rows.
    let mut rig = rig(cx);
    let page = rig.page.clone();
    rig.vcx.update(|window, cx| {
        page.update(cx, |p, cx| {
            p.open_subject("acme/one", 4, true, "probe", None, window, cx)
        })
    });
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#4", false)]);
}

#[gpui::test]
fn a_pr_opened_from_its_repo_view_is_unchanged(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.page
        .update(rig.vcx, |p, cx| p.select_repo("acme/one".into(), cx));
    assert_eq!(rig.crumbs(), vec![crumb("one", false)]);
    rig.open_pr("acme/one", 7);
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#7", false)]);

    // The crumb lands back on the repo view; the trail head is the
    // repo place again, so Back returns to the PR.
    rig.click_repo_crumb();
    assert!(rig.page.read_with(rig.vcx, |p, _| p.pr.is_none()));
    assert_eq!(rig.crumbs(), vec![crumb("one", false)]);
    assert_eq!(rig.head(), "github:repo:acme/one:pulls");
    assert_eq!(rig.back(), "github:pr:acme/one#7");
    assert!(rig.page.read_with(rig.vcx, |p, _| p.pr.is_some()));
}

#[gpui::test]
fn the_crumb_from_a_home_opened_pr_is_a_forward_visit(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.open_pr("acme/one", 7);
    assert_eq!(rig.head(), "github:pr:acme/one#7");

    // The click opens that repo's view as a new visit.
    rig.click_repo_crumb();
    assert!(rig.page.read_with(rig.vcx, |p, _| p.pr.is_none()));
    assert_eq!(rig.selected().as_deref(), Some("acme/one"));
    assert_eq!(rig.crumbs(), vec![crumb("one", false)]);
    assert_eq!(rig.head(), "github:repo:acme/one:pulls");

    // Back returns to the PR, which restores with its repo crumb.
    assert_eq!(rig.back(), "github:pr:acme/one#7");
    assert!(rig.page.read_with(rig.vcx, |p, _| p.pr.is_some()));
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#7", false)]);

    // Nothing was inserted behind the PR: Back from it is home, and the
    // module root clears the selection as always.
    assert_eq!(rig.back(), "mod:github");
    assert!(rig.page.read_with(rig.vcx, |p, _| p.pr.is_none()));
    assert_eq!(rig.selected(), None);
    assert_eq!(rig.crumbs(), vec![]);
}

#[gpui::test]
fn a_restored_pr_names_its_repo(cx: &mut TestAppContext) {
    // Leave the module from a home-opened PR, come Back: the restored
    // page carries its repo crumb.
    let mut rig = rig(cx);
    rig.open_pr("acme/one", 7);
    let nav = rig.nav.clone();
    rig.vcx
        .update(|_, cx| nav.update(cx, |nav, cx| nav.go(Page::Settings, cx)));
    assert_eq!(rig.back(), "github:pr:acme/one#7");
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#7", false)]);
}

#[gpui::test]
fn a_cross_reference_names_its_own_repo(cx: &mut TestAppContext) {
    // A PR of another listed repo, opened from acme/one's view: the crumb
    // is the PR's repo, not the selection, and the click switches to it.
    let mut rig = rig(cx);
    rig.state.update(rig.vcx, |s, _| {
        s.repos.push(super::tests::repo("acme/two", None))
    });
    rig.page
        .update(rig.vcx, |p, cx| p.select_repo("acme/one".into(), cx));
    rig.open_pr("acme/two", 3);
    assert_eq!(rig.crumbs(), vec![crumb("two", true), crumb("#3", false)]);
    rig.click_repo_crumb();
    assert_eq!(rig.selected().as_deref(), Some("acme/two"));
    assert_eq!(rig.head(), "github:repo:acme/two:pulls");
}

#[gpui::test]
fn a_repo_outside_the_list_is_named_in_full_and_not_a_link(cx: &mut TestAppContext) {
    // The module has no repo view for a repo outside the account's list:
    // the crumb names it as `owner/name` (its short name may collide with
    // a listed repo) and is never clickable.
    let mut rig = rig(cx);
    rig.page
        .update(rig.vcx, |p, cx| p.select_repo("acme/one".into(), cx));
    rig.open_pr("other/one", 5);
    assert_eq!(
        rig.crumbs(),
        vec![crumb("other/one", false), crumb("#5", false)]
    );
    // The crumb's body is a no-op for it (belt for the leave-guard path).
    rig.page.update(rig.vcx, |p, cx| p.show_repo_view(cx));
    assert!(rig.page.read_with(rig.vcx, |p, _| p.pr.is_some()));
    assert_eq!(rig.selected().as_deref(), Some("acme/one"));
}

#[gpui::test]
fn the_crumb_from_a_home_opened_issue_is_a_forward_visit(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.open_issue("acme/one", 9);
    rig.click_repo_crumb();
    assert!(rig.page.read_with(rig.vcx, |p, _| p.issue.is_none()));
    assert_eq!(rig.selected().as_deref(), Some("acme/one"));
    assert_eq!(rig.crumbs(), vec![crumb("one", false)]);
    assert_eq!(rig.head(), "github:repo:acme/one:pulls");

    assert_eq!(rig.back(), "github:issue:acme/one#9");
    assert!(rig.page.read_with(rig.vcx, |p, _| p.issue.is_some()));
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#9", false)]);
    assert_eq!(rig.back(), "mod:github");
    assert_eq!(rig.selected(), None);
}

#[gpui::test]
fn the_crumb_after_a_notification_hand_off_is_a_forward_visit(cx: &mut TestAppContext) {
    // The notification page hands its subject over (docs/0026 D6): it
    // closes, and `open_subject` opens the native page.
    let mut rig = rig(cx);
    let thread = crate::api::Notification {
        id: "1".into(),
        subject: crate::api::Subject {
            title: "probe".into(),
            kind: "PullRequest".into(),
            url: None,
            latest_comment_url: None,
        },
        repository: crate::api::RepoRef {
            full_name: "acme/one".into(),
        },
        updated_at: None,
        unread: true,
        reason: None,
    };
    let page = rig.page.clone();
    rig.vcx
        .update(|window, cx| page.update(cx, |p, cx| p.open_notification(thread, window, cx)));
    assert_eq!(
        rig.crumbs(),
        vec![crumb("one", true), crumb("· notification", false)]
    );
    rig.vcx.update(|window, cx| {
        page.update(cx, |p, cx| {
            p.close_notification(cx);
            p.open_subject("acme/one", 4, true, "probe", None, window, cx)
        })
    });
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#4", false)]);

    rig.click_repo_crumb();
    assert!(!rig.pr_open());
    assert_eq!(rig.head(), "github:repo:acme/one:pulls");
    assert_eq!(rig.back(), "github:pr:acme/one#4");
    assert!(rig.pr_open());
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#4", false)]);
}

#[gpui::test]
fn creators_name_their_repo_without_a_selection(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    let mut repo = super::tests::repo("acme/one", None);
    repo.node_id = Some("R_1".into());
    let page = rig.page.clone();
    rig.vcx
        .update(|window, cx| page.update(cx, |p, cx| p.open_creator(&repo, window, cx)));
    assert_eq!(rig.selected(), None);
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#new", false)]);
    rig.vcx
        .update(|window, cx| page.update(cx, |p, cx| p.open_creator_pr(&repo, window, cx)));
    assert_eq!(rig.selected(), None);
    assert_eq!(
        rig.crumbs(),
        vec![crumb("one", true), crumb("#new-pr", false)]
    );
    rig.click_repo_crumb();
    assert!(rig.page.read_with(rig.vcx, |p, _| !p.creator_pr_open));
    assert_eq!(rig.selected().as_deref(), Some("acme/one"));
    assert_eq!(rig.crumbs(), vec![crumb("one", false)]);
}

#[gpui::test]
fn a_late_repo_list_turns_the_full_name_into_a_link(cx: &mut TestAppContext) {
    // Opened before the repo list landed: named in full, not a link; once
    // the list lands, the short name, clickable.
    let mut rig = rig_with(cx, &[]);
    rig.open_pr("acme/one", 7);
    assert_eq!(
        rig.crumbs(),
        vec![crumb("acme/one", false), crumb("#7", false)]
    );
    rig.state.update(rig.vcx, |s, cx| {
        s.repos = vec![super::tests::repo("acme/one", None)];
        cx.notify();
    });
    assert_eq!(rig.crumbs(), vec![crumb("one", true), crumb("#7", false)]);
}

#[gpui::test]
fn forward_after_the_crumb_and_back_lands_on_the_repo_view(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.open_pr("acme/one", 7);
    rig.click_repo_crumb();
    assert_eq!(rig.back(), "github:pr:acme/one#7");
    assert_eq!(rig.forward(), "github:repo:acme/one:pulls");
    assert!(!rig.pr_open());
    assert_eq!(rig.selected().as_deref(), Some("acme/one"));
    assert_eq!(rig.crumbs(), vec![crumb("one", false)]);
}

#[gpui::test]
fn a_restored_pr_whose_repo_left_the_list_is_named_in_full(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.open_pr("acme/one", 7);
    let nav = rig.nav.clone();
    rig.vcx
        .update(|_, cx| nav.update(cx, |nav, cx| nav.go(Page::Settings, cx)));
    rig.state.update(rig.vcx, |s, cx| {
        s.repos.clear();
        cx.notify();
    });
    assert_eq!(rig.back(), "github:pr:acme/one#7");
    assert!(rig.pr_open());
    assert_eq!(
        rig.crumbs(),
        vec![crumb("acme/one", false), crumb("#7", false)]
    );
}

#[gpui::test]
fn the_crumb_keeps_the_repo_views_tab(cx: &mut TestAppContext) {
    // A page of the selected repo: the crumb returns to the repo view at
    // the tab it was left on (docs/0077 D1).
    let mut rig = rig(cx);
    rig.page
        .update(rig.vcx, |p, cx| p.select_repo("acme/one".into(), cx));
    let page = rig.page.clone();
    rig.vcx.update(|window, cx| {
        page.update(cx, |p, cx| {
            p.switch_repo_tab(super::RepoTab::Commits, window, cx)
        })
    });
    rig.open_pr("acme/one", 7);
    rig.click_repo_crumb();
    assert!(!rig.pr_open());
    assert_eq!(
        rig.page.read_with(rig.vcx, |p, _| p.tab),
        super::RepoTab::Commits
    );
    assert_eq!(rig.head(), "github:repo:acme/one:commits");
}
