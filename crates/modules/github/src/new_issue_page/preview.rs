//! The body preview (docs/0024 D4): the body field's text, parsed once per text
//! into the page's bodies (docs/0017 D6) and selectable (docs/0087).

use gpui::Context;

use super::{NewIssuePage, PREVIEW};
use crate::markdown::BodySource;

impl NewIssuePage {
    /// Preview toggle: swaps the body field for its parsed blocks; toggling
    /// back re-mounts the field with the same draft.
    pub(super) fn toggle_preview(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.preview = !self.preview;
        self.sync_preview(cx);
        cx.notify();
    }

    /// While the preview shows, brings its parsed body in line with the
    /// body field. `set_value` sends no change event, so anything that sets
    /// the field's value calls this.
    pub(super) fn sync_preview(&mut self, cx: &mut Context<Self>) {
        if !self.preview {
            return;
        }
        let text = self.body.read(cx).value().trim().to_string();
        if self.bodies.is_current([(PREVIEW, text.as_str())]) {
            return;
        }
        let source = BodySource {
            node: PREVIEW.to_string(),
            text,
        };
        let owner = cx.entity_id();
        self.bodies.sync([source], owner, cx);
    }
}
