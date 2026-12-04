//! A page's selectable bodies and its keys (docs/0087 D2): one
//! [`BodySelection`] per body, kept for as long as the body's text is the
//! same, and the Copy, SelectAll and Escape behaviour around them. Each body
//! is its own context: a selection never leaves the one it started in.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gpui::{App, ClipboardItem, EntityId, KeyBinding, Window, actions};
use gpui_base::TextSelection;
use gpui_component::input::SelectAll;

use super::{compose, render::KEY_CONTEXT, state::BodySelection};
use crate::markdown::{Block, parse_markdown_in_repo};

// Escape in a body: drops its selected text. It never closes anything.
actions!(markdown_body, [ClearSelection]);

/// What a page knows about one body it can draw.
pub(crate) struct BodySource {
    /// The comment's node id. A list index would hand a selection to another
    /// comment when the window of fetched comments moves.
    pub node: String,
    /// The body's markdown source.
    pub text: String,
}

/// What to draw a body with: always parsed blocks, never the raw source.
#[derive(Clone)]
pub(crate) struct BodyView<'a> {
    pub blocks: Arc<[Block]>,
    pub selected: Option<&'a BodySelection>,
}

struct Body {
    text: String,
    /// `text` parsed; what `selection` was planned from, so what it must be
    /// drawn with.
    blocks: Arc<[Block]>,
    selection: BodySelection,
}

/// A page's bodies by node id, each parsed once per text (docs/0017 D6).
///
/// A body without a usable id (the payload omitted it, so it is empty, or an
/// earlier body already has it) is still parsed once per text, into
/// `loose`, but cannot be selected: two bodies must never share a selection.
#[derive(Default)]
pub(crate) struct PageBodies {
    /// The ambient repo for bare `#123` refs (docs/0017 D1 extension).
    repo: Option<String>,
    bodies: HashMap<String, Body>,
    /// Parsed bodies without a usable id, by text.
    loose: HashMap<String, Arc<[Block]>>,
    /// How many draws took the one-frame fallback.
    #[cfg(test)]
    fallbacks: std::cell::Cell<usize>,
}

impl PageBodies {
    /// The bodies of a page about `repo`.
    pub(crate) fn in_repo(repo: &str) -> Self {
        Self {
            repo: Some(repo.to_string()),
            ..Self::default()
        }
    }

    fn parse(&self, text: &str) -> Arc<[Block]> {
        parse_markdown_in_repo(text, self.repo.as_deref())
    }

    /// Whether the store already holds exactly these `(node, text)` bodies,
    /// so a [`sync`](Self::sync) would change nothing.
    pub(crate) fn is_current<'s>(
        &self,
        sources: impl IntoIterator<Item = (&'s str, &'s str)>,
    ) -> bool {
        let mut nodes = HashSet::new();
        let mut loose = HashSet::new();
        for (node, text) in sources {
            if !node.is_empty() && nodes.insert(node) {
                if self.bodies.get(node).is_none_or(|body| body.text != text) {
                    return false;
                }
            } else if self.loose.contains_key(text) {
                loose.insert(text);
            } else {
                return false;
            }
        }
        nodes.len() == self.bodies.len() && loose.len() == self.loose.len()
    }

    /// Brings the store in line with the bodies the page now has, all drawn
    /// by `owner`. A body whose text is unchanged keeps its blocks and its
    /// selection; a changed or new one is parsed; one no longer listed is
    /// dropped. Call whenever the document the bodies come from may have
    /// changed.
    pub(crate) fn sync(
        &mut self,
        sources: impl IntoIterator<Item = BodySource>,
        owner: EntityId,
        cx: &mut App,
    ) {
        let mut old = std::mem::take(&mut self.bodies);
        let mut old_loose = std::mem::take(&mut self.loose);
        for source in sources {
            // Without an id of its own a body could end up sharing a
            // selection: it is parsed, but not selectable.
            if source.node.is_empty() || self.bodies.contains_key(&source.node) {
                if !self.loose.contains_key(&source.text) {
                    let blocks = old_loose
                        .remove(&source.text)
                        .unwrap_or_else(|| self.parse(&source.text));
                    self.loose.insert(source.text, blocks);
                }
                continue;
            }
            let body = match old.remove(&source.node) {
                Some(body) if body.text == source.text => body,
                replaced => {
                    let focus = replaced.map(|body| body.selection.focus);
                    let blocks = self.parse(&source.text);
                    Body {
                        text: source.text,
                        selection: BodySelection::new(&blocks, owner, focus, cx),
                        blocks,
                    }
                }
            };
            self.bodies.insert(source.node, body);
        }
    }

    /// How to draw `text`, the body of `node`. The store's blocks and
    /// selection when it holds that text (blocks alone for a body without a
    /// usable id); otherwise `text` parsed here,
    /// which cannot be selected until the next [`sync`](Self::sync). Either
    /// way the body draws as markdown.
    ///
    /// A repeated id whose later holder has the same text as the first is
    /// drawn with the first holder's selection: the two cannot be told
    /// apart here. Harmless, since they are the same text.
    ///
    /// The parse here is a one-frame fallback, not a cache: every change to
    /// what a page draws must reach [`sync`](Self::sync) before its next
    /// render (docs/0017 D6). The debug line names a path that forgot to.
    pub(crate) fn view<'a>(&'a self, node: &str, text: &str) -> BodyView<'a> {
        match self.bodies.get(node).filter(|body| body.text == text) {
            Some(body) => BodyView {
                blocks: body.blocks.clone(),
                selected: Some(&body.selection),
            },
            None => match self.loose.get(text) {
                Some(blocks) => BodyView {
                    blocks: blocks.clone(),
                    selected: None,
                },
                None => self.fallback(node, text),
            },
        }
    }

    /// The one-frame fallback: `text` parsed here, not selectable.
    fn fallback<'a>(&self, node: &str, text: &str) -> BodyView<'a> {
        log::debug!("markdown: body {node} drawn before a sync, parsed on the spot");
        #[cfg(test)]
        self.fallbacks.set(self.fallbacks.get() + 1);
        BodyView {
            blocks: self.parse(text),
            selected: None,
        }
    }
}

/// The bodies' own key bindings.
pub(crate) fn bind_keys(cx: &mut App) {
    // `KeyBinding::new` does not know the platform, so `secondary-` is out.
    let select_all = if cx.platform_info().is_mac() {
        "cmd-a"
    } else {
        "ctrl-a"
    };
    cx.bind_keys([
        KeyBinding::new(select_all, SelectAll, Some(KEY_CONTEXT)),
        // `escape` is what a keyboard sends; `esc` would never match.
        KeyBinding::new("escape", ClearSelection, Some(KEY_CONTEXT)),
    ]);
}

/// A page's Copy: the window's selected text with its leading whitespace
/// kept, which the window's own Copy would trim away. With nothing selected
/// the action goes on up.
pub(crate) fn copy_selection(window: &mut Window, cx: &mut App) {
    let text = compose::clipboard_text(TextSelection::selected_text(window, cx));
    if text.trim().is_empty() {
        cx.propagate();
    } else {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

/// A body's Escape: drops selected text. With none (a plain click leaves a
/// selection with no text in it) the key goes on up.
pub(super) fn clear_selection(_: &ClearSelection, window: &mut Window, cx: &mut App) {
    if TextSelection::selected_text(window, cx).is_empty() {
        cx.propagate();
    } else {
        TextSelection::clear(window, cx);
    }
}

/// Where the pages' tests find the text of a drawn body.
#[cfg(test)]
impl PageBodies {
    /// The middle of the row at byte `index` of a leaf, just right of the
    /// caret.
    pub(crate) fn point_at(
        &self,
        node: &str,
        leaf: usize,
        index: usize,
    ) -> gpui::Point<gpui::Pixels> {
        let state = self.bodies[node].selection.state.borrow();
        let layout = state.layouts[leaf].as_ref().expect("laid out");
        let caret = layout.position_for_index(index).expect("index");
        gpui::point(caret.x + gpui::px(1.), caret.y + layout.line_height() / 2.)
    }

    /// The bytes of a leaf painted as selected.
    pub(crate) fn painted(&self, node: &str, leaf: usize) -> Option<std::ops::Range<usize>> {
        let state = self.bodies[node].selection.state.borrow();
        state.ranges.get(leaf).cloned().flatten()
    }

    /// How many draws so far parsed a body on the spot.
    pub(crate) fn fallbacks(&self) -> usize {
        self.fallbacks.get()
    }

    /// Whether the store holds a selectable body for `node`.
    pub(crate) fn holds(&self, node: &str) -> bool {
        self.bodies.contains_key(node)
    }

    /// Which selection holds the body of `node`.
    pub(crate) fn identity(&self, node: &str) -> gpui::EntityId {
        self.bodies[node].selection.handle.entity_id()
    }
}

#[cfg(test)]
mod tests;
