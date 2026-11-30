//! What Escape dismisses on the issue page (docs/0022 §11): the delete
//! confirm, then the open rail picker. Inline editors stay open, so
//! typed text is never lost, and the page itself is never closed.

use gpui::Context;

use super::{ErrorScope, IssueDetailPage};

impl IssueDetailPage {
    /// Dismiss the topmost dismissible surface; `false` when there is
    /// none.
    pub(super) fn dismiss_top_surface(&mut self, cx: &mut Context<Self>) -> bool {
        if self.delete_confirm.take().is_some() {
            cx.notify();
            return true;
        }
        if self.rail_edit.take().is_some() {
            self.ack_error(ErrorScope::Rail, cx);
            cx.notify();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
