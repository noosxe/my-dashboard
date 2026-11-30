//! What outlives a frame for one selectable body (docs/0087 D2).

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{App, Bounds, EntityId, FocusHandle, Pixels, Point, Subscription, Window};
use gpui_base::{TextSelection, TextSelectionHandle};

use super::{
    compose,
    lines::LeafLayout,
    plan::{CellId, Leaf, plan},
};
use crate::markdown::Block;

/// One body's part in the window's selection. A page holds one per body and
/// makes a new one only when the body's text changes, so the body is planned
/// once, not on every frame of a drag.
#[derive(Clone)]
pub(crate) struct BodySelection {
    pub(super) handle: TextSelectionHandle,
    /// Taken by a press in the body, so keys reach it and not a composer.
    pub(super) focus: FocusHandle,
    pub(super) state: Rc<RefCell<BodyState>>,
    /// The leaves of the body this was made for.
    pub(super) leaves: Rc<[Leaf]>,
    /// The view that draws the body.
    owner: EntityId,
    /// Re-renders the owner on every change; a retained view neither paints
    /// nor copies a range it was not told about (docs/0087 D3).
    _changes: Rc<Subscription>,
}

/// What the last drawn frame knows about the body.
#[derive(Default)]
pub(super) struct BodyState {
    pub leaves: Rc<[Leaf]>,
    /// By leaf; `None` for a leaf that has not been laid out.
    pub layouts: Vec<Option<LeafLayout>>,
    pub cells: Vec<(CellId, Bounds<Pixels>)>,
    /// The selected bytes of each leaf, as painted.
    pub ranges: Vec<Option<Range<usize>>>,
    /// Select-all: the whole body, whatever the pointer did.
    pub all: bool,
    /// Where the last left press that landed on this body went down.
    pub pressed_at: Option<Point<Pixels>>,
}

impl BodyState {
    /// What this body adds to the window's selected text.
    fn copy_text(&self) -> String {
        if self.all {
            compose::compose_all(&self.leaves)
        } else {
            compose::compose(&self.leaves, &self.ranges)
        }
    }
}

impl BodySelection {
    /// For the body `blocks`, drawn by `owner`. `focus` is the handle of the
    /// body it replaces, if any, so that keyboard focus stays put.
    pub(crate) fn new(
        blocks: &[Block],
        owner: EntityId,
        focus: Option<FocusHandle>,
        cx: &mut App,
    ) -> Self {
        let handle = TextSelectionHandle::new("", cx);
        let focus = focus.unwrap_or_else(|| cx.focus_handle());
        let state = Rc::new(RefCell::new(BodyState::default()));
        let changes = handle.subscribe(move |_, cx| cx.notify(owner), cx);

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
            leaves: plan(blocks).into(),
            owner,
            _changes: Rc::new(changes),
        }
    }

    /// Selects the whole body, and nothing else in the window.
    pub(super) fn select_all(&self, window: &mut Window, cx: &mut App) {
        TextSelection::clear(window, cx);
        self.state.borrow_mut().all = true;
        self.handle.set_local_selection(true, cx);
        // The handle says nothing of this on its own.
        cx.notify(self.owner);
    }
}
