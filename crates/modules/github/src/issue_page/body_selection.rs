//! The issue page's bodies (docs/0017, docs/0087 D2): the description and
//! the comments, each parsed once per text and selectable.

use gpui::{App, Context};

use super::IssueDetailPage;
use crate::markdown::BodySource;

impl IssueDetailPage {
    /// Brings the parsed bodies and their selections in line with the
    /// store's detail. Cheap when nothing changed, so call it wherever the
    /// detail may have.
    ///
    /// Runs on every store notification; see the PR page's `sync_bodies`
    /// for why a full text compare needs no version stamp.
    pub(super) fn sync_bodies(&mut self, cx: &mut Context<Self>) {
        let sources: Vec<BodySource> = {
            let texts = self.body_texts(cx);
            if self.bodies.is_current(texts.iter().copied()) {
                return;
            }
            texts
                .into_iter()
                .map(|(node, text)| BodySource {
                    node: node.to_string(),
                    text: text.to_string(),
                })
                .collect()
        };
        let owner = cx.entity_id();
        self.bodies.sync(sources, owner, cx);
    }

    /// Every body the page can draw, as `(node id, markdown)`.
    fn body_texts<'a>(&'a self, cx: &'a App) -> Vec<(&'a str, &'a str)> {
        let mut texts = Vec::new();
        if let Some(d) = self.detail(cx) {
            if let Some(body) = &d.body {
                texts.push((d.id.as_str(), body.as_str()));
            }
            for c in &d.comments.nodes {
                texts.push((c.id.as_str(), c.body.as_str()));
            }
        }
        texts
    }
}

#[cfg(test)]
mod stale_tests;
#[cfg(test)]
mod tests;
