//! The wrapper element: one participant of the window's selection per body
//! (docs/0087 D1). A handle keeps only the runs of its last report, so the
//! leaves hand their layouts here and one call covers them all.

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, LayoutId, Pixels, Window,
};
use gpui_base::{TextSelectionRegistration, TextSelectionRun};

use super::{compose, state::BodySelection};

pub(super) struct SelectableBody {
    pub selection: BodySelection,
    pub child: AnyElement,
}

impl Element for SelectableBody {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        // Before the children, so that theirs lie on top.
        let hitbox: Hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        {
            let mut state = self.selection.state.borrow_mut();
            let count = state.leaves.len();
            state.layouts.clear();
            state.layouts.resize(count, None);
            state.cells.clear();
        }
        self.child.prepaint(window, cx);
        let text_bounds = self
            .selection
            .state
            .borrow()
            .layouts
            .iter()
            .flatten()
            .map(|layout| layout.bounds())
            .collect();
        let registration = TextSelectionRegistration::new(hitbox, bounds)
            .with_document_order(document_order(bounds))
            .with_text_bounds(text_bounds)
            .with_rendered_element(&self.selection.handle, window, cx);
        self.selection.handle.register(registration, window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.project(cx);
        self.child.paint(window, cx);
    }
}

/// A body's place among the window's selected text: by where it is painted,
/// which is the order the bodies are read in, whatever order a list built
/// them in. Never 0: that is a participant which sets no order, as the diff
/// does, and a body must not tie with it.
fn document_order(bounds: Bounds<Pixels>) -> u64 {
    // Far enough that anything scrolled above the window stays positive.
    const ABOVE: f64 = 1e9;
    (f64::from(f32::from(bounds.top())) + ABOVE).max(1.) as u64
}

impl SelectableBody {
    /// Reports every laid-out leaf to the window's selection and keeps the
    /// selected range of each for the leaves to paint and for copying.
    fn project(&self, cx: &mut App) {
        let (indices, runs): (Vec<usize>, Vec<TextSelectionRun>) = {
            let state = self.selection.state.borrow();
            state
                .layouts
                .iter()
                .enumerate()
                .filter_map(|(ix, layout)| {
                    let layout = layout.clone()?;
                    let bounds = layout.bounds();
                    let text = state.leaves[ix].text.clone();
                    let run =
                        TextSelectionRun::new(text, layout, bounds).with_document_order(ix as u64);
                    Some((ix, run))
                })
                .unzip()
        };
        let projection = self.selection.handle.update_runs(&runs, cx);
        let points = self
            .selection
            .handle
            .snapshot(cx)
            .and_then(|snapshot| snapshot.window_points());

        let mut state = self.selection.state.borrow_mut();
        let state = &mut *state;
        state.ranges.clear();
        if state.all {
            state
                .ranges
                .extend(state.leaves.iter().map(|l| Some(0..l.text.len())));
            return;
        }
        state.ranges.resize(state.leaves.len(), None);
        for (ix, range) in indices.into_iter().zip(projection.ranges()) {
            state.ranges[ix] = range.clone();
        }
        let held = points.and_then(|points| {
            compose::cell_of_both(
                state.cells.iter().copied(),
                points.anchor(),
                points.cursor(),
            )
        });
        if let Some(cell) = held {
            compose::clamp_to_cell(&state.leaves, &mut state.ranges, cell);
        }
    }
}

#[cfg(test)]
mod tests;
