//! Escape on the GitHub pages: it dismisses what is open on top of a
//! page (a confirm, a menu, a picker) and never closes or navigates the
//! page, which has its own keys (docs/0048). It never closes an inline
//! editor, so typed text is not lost to it.
//!
//! Menus and popovers bind the key themselves in `gpui-component`; a
//! Markdown body binds it to drop its selection (docs/0087). The
//! bindings here are for the pages' own inline surfaces.

use gpui::{App, KeyBinding};

use crate::issue_page::DismissIssueSurface;
use crate::pr_page::DismissPrSurface;

/// `escape` is the name keyboards send; `esc` would never match.
const KEY: &str = "escape";

pub(crate) fn register(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(KEY, DismissPrSurface, Some("GithubPrPage")),
        KeyBinding::new(KEY, DismissIssueSurface, Some("GithubIssuePage")),
    ]);
}
