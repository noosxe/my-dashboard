//! The PR page's bodies (docs/0017, docs/0087 D2): the description,
//! comments and reviews of the detail, the review thread comments and the
//! queued review drafts, each parsed once per text and selectable.

use std::borrow::Cow;

use gpui::{App, Context};

use super::PrDetailPage;
use crate::markdown::BodySource;

impl PrDetailPage {
    /// Brings the parsed bodies and their selections in line with the
    /// document the page draws: the store's detail and the page's threads.
    /// Cheap when nothing changed, so call it wherever either may have.
    ///
    /// This runs on every store notification and compares every body's
    /// text, with no version stamp to skip it: the store replaces a detail
    /// whole, but a stamp would add fields to its entries and an invariant
    /// that nothing patches bodies in place. Measured at 400 bodies and
    /// 743 KB, far past the newest-100 comment window, the check takes
    /// about 34 µs at opt-level 3 (184 µs in a plain dev build), next to
    /// a re-render that every notification costs anyway.
    pub(crate) fn sync_bodies(&mut self, cx: &mut Context<Self>) {
        let sources: Vec<BodySource> = {
            let texts = self.body_texts(cx);
            if self
                .bodies
                .is_current(texts.iter().map(|(node, text)| (node.as_ref(), *text)))
            {
                return;
            }
            texts
                .into_iter()
                .map(|(node, text)| BodySource {
                    node: node.into_owned(),
                    text: text.to_string(),
                })
                .collect()
        };
        let owner = cx.entity_id();
        self.bodies.sync(sources, owner, cx);
    }

    /// The body id of the queued review draft at `ix`. A draft has no node
    /// on GitHub until the review is submitted, and `LineDraft` carries no
    /// id of its own, so the key is its position. Known limitation:
    /// discarding an earlier draft shifts the later ones down a key. A
    /// shifted draft whose text differs gets a fresh selection, keeping
    /// only the focus handle; one with the same text as the draft it
    /// replaces keeps that draft's selection.
    pub(crate) fn draft_node(ix: usize) -> String {
        format!("draft-{ix}")
    }

    /// Every body the page can draw, as `(node id, markdown)`.
    fn body_texts<'a>(&'a self, cx: &'a App) -> Vec<(Cow<'a, str>, &'a str)> {
        let mut texts = Vec::new();
        if let Some(d) = self.detail(cx) {
            if let Some(body) = &d.body {
                texts.push((d.id.as_str().into(), body.as_str()));
            }
            for c in &d.comments.nodes {
                texts.push((c.id.as_str().into(), c.body.as_str()));
            }
            for r in &d.reviews.nodes {
                if let Some(body) = r.body.as_deref().filter(|b| !b.is_empty()) {
                    texts.push((r.id.as_str().into(), body));
                }
            }
        }
        for thread in self.threads_nodes() {
            for c in &thread.comments {
                texts.push((c.id.as_str().into(), c.body.as_str()));
            }
        }
        for (ix, draft) in self.drafts.iter().enumerate() {
            texts.push((Self::draft_node(ix).into(), draft.body.as_str()));
        }
        texts
    }
}

#[cfg(test)]
mod draft_tests;
#[cfg(test)]
mod stale_tests;
#[cfg(test)]
mod tests;
