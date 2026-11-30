//! The wrapper element: one participant of the window's selection per body
//! (docs/0087 D1). A handle keeps only the runs of its last report, so the
//! leaves hand their layouts here and one call covers them all.

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox,
    HitboxBehavior, InspectorElementId, LayoutId, MouseButton, MouseDownEvent, Pixels, Point, Size,
    Window, px,
};
use gpui_base::{TextSelectionRegistration, TextSelectionRun, TextSelectionScopeId};

use super::{compose, lines::LeafLayout, press, state::BodySelection};

pub(super) struct SelectableBody {
    pub selection: BodySelection,
    pub child: AnyElement,
}

impl Element for SelectableBody {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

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
        let mut registration = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_text_bounds(text_bounds)
            .with_rendered_element(&self.selection.handle, window, cx);
        if let Some(scope) = self.aside(cx) {
            registration = registration.with_scope(scope);
        }
        self.selection.handle.register(registration, window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.project(bounds, cx);
        self.listen_for_presses(hitbox.clone(), window);
        self.child.paint(window, cx);
    }
}

impl SelectableBody {
    /// The scope to register in while a drag from elsewhere is going on.
    fn aside(&self, cx: &App) -> Option<TextSelectionScopeId> {
        let handle = &self.selection.handle;
        let anchored = handle
            .snapshot(cx)
            .is_some_and(|s| s.anchor().entity_id() == Some(handle.entity_id()));
        press::aside(self.selection.state.borrow().pressed_at, anchored, cx)
    }

    /// Notes the presses that land on this body.
    fn listen_for_presses(&self, hitbox: Hitbox, window: &mut Window) {
        let state = self.selection.state.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && hitbox.is_hovered(window)
            {
                state.borrow_mut().pressed_at = Some(event.position);
            }
        });
        press::forget_on_release(window);
    }

    /// Reports every laid-out leaf to the window's selection and keeps the
    /// selected range of each for the leaves to paint and for copying. Only
    /// a drag that started in this body selects in it (docs/0087 §4).
    fn project(&self, bounds: Bounds<Pixels>, cx: &mut App) {
        // Every laid-out leaf, and the runs of them all in one list.
        let laid_out: Vec<(usize, LeafLayout)> = {
            let state = self.selection.state.borrow();
            state
                .layouts
                .iter()
                .enumerate()
                .filter_map(|(ix, layout)| Some((ix, layout.clone()?)))
                .collect()
        };
        let runs: Vec<TextSelectionRun> = laid_out
            .iter()
            .flat_map(|(_, layout)| layout.runs())
            .enumerate()
            .map(|(order, run)| run.with_document_order(order as u64))
            .collect();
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
        let mut ranges = projection.ranges();
        for (ix, layout) in laid_out {
            let (of_leaf, rest) = ranges.split_at(layout.run_count().min(ranges.len()));
            ranges = rest;
            state.ranges[ix] = layout.selected(of_leaf, points.anchor(), points.cursor());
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
