//! The hidden copy of a list's widest marker that sizes each marker column.

use std::{cell::OnceCell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, ParentElement, Pixels, SharedString, Styled, Window, div,
};

/// Takes the width of the widest of `markers` as the window shapes them in
/// the text style around it, with no height and nothing drawn.
pub(super) struct WidestMarker {
    pub(super) markers: Rc<[SharedString]>,
    /// Shared by the rows of one list, so a draw measures its markers once.
    pub(super) found: Rc<OnceCell<SharedString>>,
}

fn widest(markers: &[SharedString], window: &Window) -> SharedString {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let width = |marker: &SharedString| {
        let run = style.to_run(marker.len());
        f32::from(
            window
                .text_system()
                .shape_line(marker.clone(), size, &[run], None)
                .width,
        )
    };
    markers
        .iter()
        .map(|marker| (width(marker), marker))
        .max_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, marker)| marker.clone())
        .unwrap_or_default()
}

impl Element for WidestMarker {
    type RequestLayoutState = AnyElement;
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
        let marker = self.found.get_or_init(|| widest(&self.markers, window));
        let mut child = div()
            .invisible()
            .h_0()
            .child(marker.clone())
            .into_any_element();
        (child.request_layout(window, cx), child)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        child.paint(window, cx);
    }
}
