//! The module's breadcrumb chain (docs/0014, amended by docs/0016 D1
//! and docs/0020 D1): `[repo]` on the repo view, `[repo, suffix]` with a
//! sub-page open.
//!
//! The repo crumb names the repo of whatever the module shows: the open
//! sub-page's own repo, or the selected repo on the repo view. It never
//! comes from the selection alone while a sub-page is open (a PR opened
//! from the home view has no selection; a cross-reference row can open a
//! PR of another repo), and never from history (docs/0048).

use std::sync::Arc;

use gpui::{Context, SharedString};

use dashboard_core::nav::{Crumb, Page};

use super::{GithubPage, GithubPlace, reconcile_repo_crumb};
use crate::gql;
use crate::pr_page::leave_guard::LeaveIntent;

/// The repo crumb, resolved against the account's repo list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RepoCrumb {
    /// A repo in the list: its short `name`. Clickable while a sub-page
    /// is open — the click opens its repo view.
    Listed(SharedString),
    /// A sub-page's repo outside the list (a cross-reference into another
    /// account): the full `owner/name`, never clickable — the module has
    /// no repo view to open for it.
    Unlisted(SharedString),
}

impl RepoCrumb {
    fn label(&self) -> SharedString {
        match self {
            Self::Listed(label) | Self::Unlisted(label) => label.clone(),
        }
    }
}

/// Resolve the repo crumb for `repo` (`owner/name`). The lookup is the
/// one the right column uses: the selected repo outside the list is no
/// crumb on the repo view (the pane shows "Select a repository"; the
/// chrome agrees), while a sub-page's repo outside the list is still
/// named, in full. Disconnected states carry no repo crumb. Pure —
/// table-tested.
pub(super) fn repo_crumb(
    repo: Option<&str>,
    repos: &[gql::Repo],
    connected: bool,
    sub_page: bool,
) -> Option<RepoCrumb> {
    if !connected {
        return None;
    }
    let full = repo?;
    match repos.iter().find(|r| r.full_name == full) {
        Some(r) => Some(RepoCrumb::Listed(r.name.clone().into())),
        None if sub_page => Some(RepoCrumb::Unlisted(full.to_string().into())),
        None => None,
    }
}

impl GithubPage {
    /// The open sub-page's own repo (`owner/name`); `None` on the repo
    /// and home views. Only one sub-page is ever open (docs/0020 D1).
    fn sub_page_repo(&self, cx: &Context<Self>) -> Option<String> {
        if let Some(page) = &self.pr {
            return Some(page.read(cx).repo().to_string());
        }
        if let Some(page) = &self.issue {
            return Some(page.read(cx).repo().to_string());
        }
        if let Some(page) = &self.notification {
            return Some(page.read(cx).repo().to_string());
        }
        if self.creator_open
            && let Some(page) = &self.creator
        {
            return Some(page.read(cx).repo.clone());
        }
        if self.creator_pr_open
            && let Some(page) = &self.creator_pr
        {
            return Some(page.read(cx).repo.clone());
        }
        None
    }

    /// Derive the module's full crumb chain and reconcile it against the
    /// navigator (docs/0014 D1/D3, amended by 0016 D1). Called on data
    /// changes (end of `sync_from_state_in`), on page (re)activation (the
    /// nav observer), and on every sub-page open/close; compare-first, so
    /// idle ticks write nothing.
    pub(super) fn sync_repo_crumb(&mut self, cx: &mut Context<Self>) {
        // Gate: never touch crumbs while another page owns the chrome
        // ("github" literal — card.rs:36 precedent).
        let active = matches!(
            self.nav.read(cx).page,
            Page::Module(ref id) if id.as_ref() == "github"
        );
        if !active {
            return;
        }
        let sub_repo = self.sub_page_repo(cx);
        let sub_page_open = sub_repo.is_some();
        let repo_crumb = {
            let s = self.state.read(cx);
            let repo = sub_repo.as_deref().or(s.selected.as_deref());
            repo_crumb(repo, &s.repos, s.auth.connected(), sub_page_open)
        };
        let number = self
            .pr
            .as_ref()
            .map(|p| p.read(cx).number)
            .or(self.issue.as_ref().map(|p| p.read(cx).number));
        let mut derived: Vec<SharedString> = Vec::new();
        if let Some(crumb) = &repo_crumb {
            derived.push(crumb.label());
        }
        if self.notification.is_some() {
            // docs/0026 D1: no number — thread ids are huge REST ids,
            // not human labels.
            derived.push("· notification".into());
        } else if let Some(number) = number {
            derived.push(format!("#{number}").into());
        } else if self.creator_open && self.creator.is_some() {
            // The creator's suffix (docs/0024 D3) — no number yet.
            derived.push("#new".into());
        } else if self.creator_pr_open && self.creator_pr.is_some() {
            // The PR creator's suffix (docs/0044 D3) — no number yet.
            derived.push("#new-pr".into());
        }
        let current: Vec<SharedString> = self
            .nav
            .read(cx)
            .crumbs()
            .iter()
            .map(|c| c.label.clone())
            .collect();
        // Labels decide the rewrite: a listed repo shows its short name
        // and an unlisted one its `owner/name`, so clickability never
        // changes under an unchanged label.
        let Some(labels) = reconcile_repo_crumb(&derived, &current) else {
            return;
        };
        log::debug!("repo crumb synced: {current:?} -> {labels:?}");
        // With a sub-page open, a listed repo crumb is the way to its
        // repo view. The suffix crumb is the current location,
        // non-clickable.
        let clickable = sub_page_open && matches!(repo_crumb, Some(RepoCrumb::Listed(_)));
        let page = cx.entity();
        let crumbs: Vec<Crumb> = labels
            .into_iter()
            .enumerate()
            .map(|(ix, label)| {
                if ix == 0 && clickable {
                    let page = page.clone();
                    Crumb::action(
                        label,
                        Arc::new(move |window, cx| {
                            page.update(cx, |this, cx| {
                                // #744: unsent review drafts ask first.
                                if this.pr_may_leave(LeaveIntent::RepoCrumb, window, cx) {
                                    this.show_repo_view(cx);
                                }
                            });
                        }),
                    )
                } else {
                    Crumb::label(label)
                }
            })
            .collect();
        self.nav.update(cx, |nav, cx| {
            nav.set_crumbs(crumbs, cx);
        });
    }

    /// The repo crumb's body: open the repo view of the repo the crumb
    /// names — the open sub-page's own repo — as a new visit (docs/0048
    /// D4). Nothing is inserted behind the sub-page: Back from the repo
    /// view returns to it, and Back from it still returns to wherever it
    /// was opened from. A repo outside the list has no repo view; its
    /// crumb is never clickable, and this is a no-op for it.
    pub(super) fn show_repo_view(&mut self, cx: &mut Context<Self>) {
        let target = self
            .sub_page_repo(cx)
            .or_else(|| self.state.read(cx).selected.clone());
        let Some(name) = target else {
            return;
        };
        let (listed, selected) = {
            let s = self.state.read(cx);
            (
                s.repos.iter().any(|r| r.full_name == name),
                s.selected.clone(),
            )
        };
        if !listed {
            return;
        }
        // Selected first, so the list the closing page returns to is the
        // target repo's (the docs/0031 dedup absorbs the double offer).
        // The same repo keeps its tab (docs/0077 D1); another repo lands
        // on Open PRs like any repo selection.
        if selected.as_deref() != Some(name.as_str()) {
            self.select_repo_inner(SharedString::from(name.clone()), cx);
        }
        self.close_pr(cx);
        self.close_issue(cx);
        self.close_notification(cx);
        self.close_creator(cx);
        self.close_creator_pr(cx);
        self.record_place(GithubPlace::Repo(name, self.tab), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{RepoCrumb, repo_crumb};
    use crate::page::tests::repo;

    #[test]
    fn listed_repo_shows_its_short_name() {
        let repos = vec![repo("acme/widget", None), repo("acme/gadget", None)];
        for sub_page in [false, true] {
            assert_eq!(
                repo_crumb(Some("acme/widget"), &repos, true, sub_page),
                Some(RepoCrumb::Listed("widget".into()))
            );
        }
    }

    #[test]
    fn no_repo_no_crumb() {
        let repos = vec![repo("acme/widget", None)];
        assert_eq!(repo_crumb(None, &repos, true, false), None);
    }

    #[test]
    fn selected_repo_missing_from_the_list_is_no_crumb() {
        // Same lookup predicate as the right column (docs/0014 D2): a
        // dropped repo is "Select a repository" in the pane and no crumb
        // in the chrome.
        let repos = vec![repo("acme/widget", None)];
        assert_eq!(repo_crumb(Some("acme/ghost"), &repos, true, false), None);
    }

    #[test]
    fn sub_page_repo_outside_the_list_shows_owner_and_name() {
        // A cross-reference into another account: named in full (its
        // short name could collide with a listed repo), never a link.
        let repos = vec![repo("acme/one", None)];
        assert_eq!(
            repo_crumb(Some("other/one"), &repos, true, true),
            Some(RepoCrumb::Unlisted("other/one".into()))
        );
    }

    #[test]
    fn disconnected_is_no_crumb() {
        let repos = vec![repo("acme/widget", None)];
        for sub_page in [false, true] {
            assert_eq!(
                repo_crumb(Some("acme/widget"), &repos, false, sub_page),
                None
            );
        }
    }
}
