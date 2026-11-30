//! The wrapper element: one participant of the window's selection per body
//! (docs/0087 D1). A handle keeps only the runs of its last report, so the
//! leaves hand their layouts here and one call covers them all.

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, LayoutId, Pixels, Point, Size, Window, px,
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
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.project(bounds, cx);
        self.child.paint(window, cx);
    }
}

/// A body's place among the window's participants: by where it is painted,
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
    /// selected range of each for the leaves to paint and for copying. Only
    /// a drag that started in this body selects in it (docs/0087 §4).
    fn project(&self, bounds: Bounds<Pixels>, cx: &mut App) {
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
        // The window offers a selection to every participant between its two
        // ends, and hands a press beside all of them to a neighbour; both
        // are dropped here.
        let body = self.selection.handle.entity_id();
        let points = self
            .selection
            .handle
            .snapshot(cx)
            .filter(|snapshot| {
                let anchor = snapshot.anchor();
                anchor.entity_id() == Some(body) && within(anchor.content_point(), bounds.size)
            })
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
        let Some(points) = points else {
            return;
        };
        for (ix, range) in indices.into_iter().zip(projection.ranges()) {
            state.ranges[ix] = range.clone();
        }
        let held = compose::cell_of_both(
            state.cells.iter().copied(),
            points.anchor(),
            points.cursor(),
        );
        if let Some(cell) = held {
            compose::clamp_to_cell(&state.leaves, &mut state.ranges, cell);
        }
    }
}

/// Whether a point relative to a body's origin is on the body, edges
/// included: the end of a selected word or line may sit on the right edge.
fn within(point: Point<Pixels>, size: Size<Pixels>) -> bool {
    (px(0.)..=size.width).contains(&point.x) && (px(0.)..=size.height).contains(&point.y)
}

#[cfg(test)]
mod tests;
