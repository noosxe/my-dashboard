//! A page's selectable bodies and its keys (docs/0087 D2): one
//! [`BodySelection`] per body, kept for as long as the body's text is the
//! same, and the Copy, SelectAll and Escape behaviour around them. Each body
//! is its own context: a selection never leaves the one it started in.

use std::{collections::HashMap, sync::Arc};

use gpui::{App, ClipboardItem, EntityId, KeyBinding, Window, actions};
use gpui_base::TextSelection;
use gpui_component::input::SelectAll;

use super::{compose, render::KEY_CONTEXT, state::BodySelection};
use crate::markdown::Block;

// Escape in a body: drops its selected text. It never closes anything.
actions!(markdown_body, [ClearSelection]);

/// What a page knows about one body it can draw.
pub(crate) struct BodySource {
    /// The comment's node id. A list index would hand a selection to another
    /// comment when the window of fetched comments moves.
    pub node: String,
    pub text: String,
    /// The parsed body; `None` draws as raw text.
    pub blocks: Option<Arc<[Block]>>,
}

/// What to draw a body with.
#[derive(Clone, Copy)]
pub(crate) struct BodyView<'a> {
    pub blocks: Option<&'a Arc<[Block]>>,
    pub selected: Option<&'a BodySelection>,
}

struct Body {
    text: String,
    /// What `selection` was planned from, so what it must be drawn with.
    blocks: Option<Arc<[Block]>>,
    selection: BodySelection,
}

/// A page's bodies by node id.
#[derive(Default)]
pub(crate) struct PageBodies {
    bodies: HashMap<String, Body>,
}

impl PageBodies {
    /// Brings the store in line with the bodies the page now has, all drawn
    /// by `owner`. A body whose text is unchanged keeps its selection; a
    /// body no longer listed is dropped. Call wherever the parsed bodies are
    /// rebuilt.
    pub(crate) fn sync(
        &mut self,
        sources: impl IntoIterator<Item = BodySource>,
        owner: EntityId,
        cx: &mut App,
    ) {
        let mut old = std::mem::take(&mut self.bodies);
        for source in sources {
            // Without an id two bodies could end up sharing a selection.
            if source.node.is_empty() {
                continue;
            }
            let body = match old.remove(&source.node) {
                Some(body)
                    if body.text == source.text
                        && body.blocks.is_some() == source.blocks.is_some() =>
                {
                    body
                }
                replaced => {
                    let focus = replaced.map(|body| body.selection.focus);
                    let blocks = source.blocks;
                    Body {
                        text: source.text,
                        selection: BodySelection::new(
                            blocks.as_deref().unwrap_or_default(),
                            owner,
                            focus,
                            cx,
                        ),
                        blocks,
                    }
                }
            };
            self.bodies.insert(source.node, body);
        }
    }

    /// How to draw the body of `node`. One the store does not hold draws
    /// `parsed` and cannot be selected.
    pub(crate) fn view<'a>(&'a self, node: &str, parsed: Option<&'a Arc<[Block]>>) -> BodyView<'a> {
        match self.bodies.get(node) {
            Some(body) => BodyView {
                blocks: body.blocks.as_ref(),
                selected: Some(&body.selection),
            },
            None => BodyView {
                blocks: parsed,
                selected: None,
            },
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

    /// Which selection holds the body of `node`.
    pub(crate) fn identity(&self, node: &str) -> gpui::EntityId {
        self.bodies[node].selection.handle.entity_id()
    }
}
