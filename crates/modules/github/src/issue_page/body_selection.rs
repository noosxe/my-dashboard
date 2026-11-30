//! The issue page's selectable bodies (docs/0087 D2): the description and
//! the comments.

use std::sync::Arc;

use gpui::Context;

use super::IssueDetailPage;
use crate::markdown::{Block, BodySource};

impl IssueDetailPage {
    /// Matches the selections to the bodies the page now draws. Call after
    /// every rebuild of `md`.
    pub(super) fn sync_bodies(&mut self, cx: &mut Context<Self>) {
        let sources = self.body_sources(cx);
        let owner = cx.entity_id();
        self.bodies.sync(sources, owner, cx);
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
                sources.push(source(&d.id, body, "issue-description".into()));
            }
            for (ix, c) in d.comments.nodes.iter().enumerate() {
                sources.push(source(&c.id, &c.body, format!("issue-comment-{ix}")));
            }
        }
        sources
    }
}

#[cfg(test)]
mod tests;
