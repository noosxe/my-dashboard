//! What Escape dismisses on the PR page (docs/0043 D7): confirms and
//! pickers, topmost first. Inline editors stay open, so typed text is
//! never lost, and the page itself is never closed.

use gpui::{Context, Window};

use super::PrDetailPage;

impl PrDetailPage {
    /// Dismiss the topmost dismissible surface; `false` when there is
    /// none. A surface added to the page joins this list, unless it
    /// holds typed text.
    pub(super) fn dismiss_top_surface(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.cancel_leave_confirm(window, cx) || self.cancel_merge_confirm(window, cx) {
            return true;
        }
        if self.update_rebase_confirm {
            self.cancel_update_rebase(cx);
            self.refocus_page(window, cx);
            return true;
        }
        // The gated-runs panel has a comment box: once something is
        // typed there it counts as an editor.
        if self
            .gate_review
            .as_ref()
            .is_some_and(|review| review.comment.read(cx).value().trim().is_empty())
        {
            self.dismiss_gate_review(cx);
            self.refocus_page(window, cx);
            return true;
        }
        if self.delete_confirm.take().is_some() || self.thread_delete_confirm.take().is_some() {
            cx.notify();
            return true;
        }
        if self.resolve_picker.is_some() {
            self.cancel_resolve_picker(cx);
            return true;
        }
        if self.meta_edit.is_some() {
            self.close_meta_editor();
            self.mutation_error = None;
            cx.notify();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
