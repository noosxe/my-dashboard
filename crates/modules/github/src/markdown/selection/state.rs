//! What outlives a frame for one selectable body (docs/0087 D2).

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{App, Bounds, FocusHandle, Pixels, TextLayout};
use gpui_base::TextSelectionHandle;

use super::{
    compose,
    plan::{CellId, Leaf},
};

/// One body's part in the window's selection. A page holds one per body and
/// makes a new one only when the body's text changes.
#[derive(Clone)]
pub(crate) struct BodySelection {
    pub(super) handle: TextSelectionHandle,
    /// Taken by a press in the body, so keys reach it and not a composer.
    pub(super) focus: FocusHandle,
    pub(super) state: Rc<RefCell<BodyState>>,
}

/// What the last drawn frame knows about the body.
#[derive(Default)]
pub(super) struct BodyState {
    pub leaves: Rc<[Leaf]>,
    /// By leaf; `None` for a leaf that has not been laid out.
    pub layouts: Vec<Option<TextLayout>>,
    pub cells: Vec<(CellId, Bounds<Pixels>)>,
    /// The selected bytes of each leaf, as painted.
    pub ranges: Vec<Option<Range<usize>>>,
    /// Select-all: the whole body, whatever the pointer did.
    pub all: bool,
}

impl BodyState {
    /// What this body adds to the window's selected text.
    fn copy_text(&self) -> String {
        compose::participant_text(if self.all {
            compose::compose_all(&self.leaves)
        } else {
            compose::compose(&self.leaves, &self.ranges)
        })
    }
}

impl BodySelection {
    // Pages do not hold handles yet.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn new(cx: &mut App) -> Self {
        let handle = TextSelectionHandle::new("", cx);
        let focus = cx.focus_handle();
        let state = Rc::new(RefCell::new(BodyState::default()));

        // The callbacks live in the handle's own entity, so they take the
        // state and never the handle.
        let copied = state.clone();
        handle.copy_with(move |_| copied.borrow().copy_text(), cx);
        let cleared = state.clone();
        handle.clear_with(
            move |_| {
                let mut state = cleared.borrow_mut();
                state.all = false;
                state.ranges.clear();
            },
            cx,
        );
        let focused = focus.clone();
        handle.focus_with(move |window, cx| window.focus(&focused, cx), cx);

        Self {
            handle,
            focus,
            state,
        }
    }

    /// Selects the whole body. The caller clears the window's selection
    /// first and notifies the view that draws the body.
    // The SelectAll action arrives with the page wiring.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn select_all(&self, cx: &mut App) {
        self.state.borrow_mut().all = true;
        self.handle.set_local_selection(true, cx);
    }
}
