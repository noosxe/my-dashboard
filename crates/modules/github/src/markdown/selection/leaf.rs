//! One selectable text node: its slice of the selection under the glyphs,
//! the I-beam, its a11y node, and the plain-click rule for links. Code is
//! drawn as one text per line and stays one node.

use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, App, Bounds, CursorStyle, DispatchPhase, Element, ElementId, Global,
    GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, InteractiveText, IntoElement,
    LayoutId, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, SharedString, StyledText,
    Window,
    accesskit::{Node, Role},
    div, fill, point, px,
};
use gpui_component::ActiveTheme;

use super::{
    lines::{LeafLayout, Line},
    state::BodyState,
};

/// How far the pointer may travel between press and release and still count
/// as a click on a link.
const CLICK_SLOP: f32 = 4.;

/// The last left press, as links need to judge their click.
#[derive(Clone, Copy)]
struct LinkPress {
    position: Point<Pixels>,
    /// A single click without Shift; anything else selects.
    plain: bool,
}

impl Global for LinkPress {}

/// Whether a release at `released` makes a click of `press`.
fn is_click(press: LinkPress, released: Point<Pixels>) -> bool {
    let (dx, dy) = (
        f32::from(released.x - press.position.x),
        f32::from(released.y - press.position.y),
    );
    press.plain && dx.hypot(dy) < CLICK_SLOP
}

pub(crate) struct LeafElement {
    id: ElementId,
    index: usize,
    text: SharedString,
    lines: Rc<[Line]>,
    has_links: bool,
    child: AnyElement,
    /// `None` for a body nothing can select.
    state: Option<Rc<RefCell<BodyState>>>,
}

impl LeafElement {
    pub(super) fn new(
        id: SharedString,
        index: usize,
        text: SharedString,
        styled: StyledText,
        links: Vec<(Range<usize>, String)>,
        state: Option<Rc<RefCell<BodyState>>>,
    ) -> Self {
        let layout = styled.layout().clone();
        let has_links = !links.is_empty();
        let lines = Line::whole(text.clone(), layout);
        let child = if has_links {
            let (ranges, urls): (Vec<_>, Vec<_>) = links.into_iter().unzip();
            let urls: Arc<[String]> = urls.into();
            InteractiveText::new("link", styled)
                .on_click(ranges, move |ix, window, cx| {
                    let clicked = cx
                        .try_global::<LinkPress>()
                        .is_some_and(|press| is_click(*press, window.mouse_position()));
                    if let (true, Some(url)) = (clicked, urls.get(ix)) {
                        dashboard_core::url_opener::open_url(cx, url);
                    }
                })
                .into_any_element()
        } else {
            styled.into_any_element()
        };
        Self {
            id: id.into(),
            index,
            text,
            lines,
            has_links,
            child,
            state,
        }
    }

    /// Plain text drawn as one text per line, each its own selection run
    /// (docs/0087 §7). For code, which can be thousands of lines long.
    pub(super) fn by_line(
        id: SharedString,
        index: usize,
        text: SharedString,
        state: Option<Rc<RefCell<BodyState>>>,
    ) -> Self {
        let (texts, lines) = Line::stack(&text);
        Self {
            id: id.into(),
            index,
            text,
            lines,
            has_links: false,
            child: div().children(texts).into_any_element(),
            state,
        }
    }

    fn layout(&self, bounds: Bounds<Pixels>) -> LeafLayout {
        LeafLayout::new(self.lines.clone(), bounds)
    }
}

impl Element for LeafElement {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<Role> {
        // A leaf with links is announced by its `InteractiveText`.
        (!self.has_links).then_some(Role::Label)
    }

    fn write_a11y_info(&self, node: &mut Node) {
        node.set_value(self.text.to_string());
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
        // Before the child, so that a link's hand wins over the I-beam.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.child.prepaint(window, cx);
        if let Some(state) = &self.state
            && let Some(slot) = state.borrow_mut().layouts.get_mut(self.index)
        {
            *slot = Some(self.layout(bounds));
        }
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
        if self.state.is_some() {
            window.set_cursor_style(CursorStyle::IBeam, hitbox);
        }
        let selected = self.state.as_ref().and_then(|state| {
            state
                .borrow()
                .ranges
                .get(self.index)
                .cloned()
                .flatten()
                .filter(|range| !range.is_empty())
        });
        if let Some(range) = selected {
            for quad in selection_quads(&self.layout(bounds), range) {
                window.paint_quad(fill(quad, cx.theme().selection));
            }
        }
        if self.has_links {
            window.on_mouse_event(|event: &MouseDownEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    cx.set_global(LinkPress {
                        position: event.position,
                        plain: event.click_count == 1 && !event.modifiers.shift,
                    });
                }
            });
        }
        self.child.paint(window, cx);
    }
}

/// The rectangles covering `range`: one on a single row, else the rest of
/// the first row, the full rows between and the start of the last.
fn selection_quads(layout: &LeafLayout, range: Range<usize>) -> Vec<Bounds<Pixels>> {
    let (Some(start), Some(end)) = (
        layout.position_for_index(range.start),
        layout.position_for_index(range.end),
    ) else {
        return Vec::new();
    };
    let (bounds, line) = (layout.bounds(), layout.line_height());
    if start.y == end.y {
        return vec![Bounds::from_corners(start, point(end.x, end.y + line))];
    }
    let mut quads = vec![Bounds::from_corners(
        start,
        point(bounds.right().max(start.x), start.y + line),
    )];
    if end.y > start.y + line {
        quads.push(Bounds::from_corners(
            point(bounds.left(), start.y + line),
            point(bounds.right(), end.y),
        ));
    }
    if end.x > bounds.left() + px(0.) {
        quads.push(Bounds::from_corners(
            point(bounds.left(), end.y),
            point(end.x, end.y + line),
        ));
    }
    quads
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_still_plain_press_is_a_click() {
        let press = |plain| LinkPress {
            position: point(px(10.), px(10.)),
            plain,
        };
        assert!(is_click(press(true), point(px(10.), px(10.))));
        assert!(is_click(press(true), point(px(12.), px(12.))));
        assert!(!is_click(press(true), point(px(15.), px(10.))));
        assert!(!is_click(press(false), point(px(10.), px(10.))));
    }
}
