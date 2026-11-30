//! The PR page's selectable bodies (docs/0087 D2): the description, comments
//! and reviews of the detail, and the review thread comments.

use std::sync::Arc;

use gpui::{Context, Focusable as _, Window};
use gpui_component::input::Copy;

use super::PrDetailPage;
use crate::markdown::{Block, BodySource};

impl PrDetailPage {
    /// Matches the selections to the bodies the page now draws. Call after
    /// every rebuild of `md`.
    pub(super) fn sync_bodies(&mut self, cx: &mut Context<Self>) {
        let sources = self.body_sources(cx);
        let owner = cx.entity_id();
        self.bodies.sync(sources, owner, cx);
    }

    /// Copy on its way down (the capture phase). A focused diff copies only
    /// its own lines, so when the selection a drag started there also takes
    /// in a thread body, the page copies the whole of it instead.
    pub(super) fn copy_across_the_diff(
        &mut self,
        _: &Copy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let in_diff = self.diff.read(cx).focus_handle(cx).is_focused(window);
        if in_diff && self.bodies.any_selected() {
            crate::markdown::copy_selection(window, cx);
            cx.stop_propagation();
        }
    }

    fn body_sources(&self, cx: &Context<Self>) -> Vec<BodySource> {
        let source = |node: &str, text: &str, key: String| BodySource {
            node: node.to_string(),
            text: text.to_string(),
            blocks: self.md.get(&key).map(Arc::<[Block]>::clone),
        };
        let mut sources = Vec::new();
        if let Some(d) = self.detail(cx) {
            if let Some(body) = &d.body {
                sources.push(source(&d.id, body, "pr-description".into()));
            }
            for (ix, c) in d.comments.nodes.iter().enumerate() {
                sources.push(source(&c.id, &c.body, format!("pr-comment-{ix}")));
            }
            for (ix, r) in d.reviews.nodes.iter().enumerate() {
                if let Some(body) = r.body.as_deref().filter(|b| !b.is_empty()) {
                    sources.push(source(&r.id, body, format!("pr-review-{ix}")));
                }
            }
        }
        for (ix, thread) in self.threads_nodes().iter().enumerate() {
            for (m, c) in thread.comments.iter().enumerate() {
                sources.push(source(&c.id, &c.body, format!("thread-{ix}-comment-{m}")));
            }
        }
        sources
    }
}

#[cfg(test)]
mod tests;
