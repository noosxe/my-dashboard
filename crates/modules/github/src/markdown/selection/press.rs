//! Keeps bodies out of a drag that started outside them, next to a selection
//! participant of another kind: the diff (docs/0087 §4).
//!
//! The window gives the moving end of a drag to the smallest participant
//! under the pointer, and a diff drops its whole selection when that is not
//! the diff itself, as with a thread card inside it. So while a button is
//! down, a body that was not pressed registers in a selection scope of its
//! own, where the drag cannot see it. It stays registered: dropping it would
//! make the window clear whatever it was an end of.

use std::sync::LazyLock;

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, Element, ElementId, EntityId, Global, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Window,
};
use gpui_base::TextSelectionScopeId;

/// The scope no drag is ever made in.
static ASIDE: LazyLock<TextSelectionScopeId> = LazyLock::new(TextSelectionScopeId::new);

/// Where the left button now held went down, when a guard saw it.
#[derive(Default)]
struct HeldPress(Option<Point<Pixels>>);

impl Global for HeldPress {}

/// The scope a body registers in instead of the window's, if it must stand
/// aside: a press is held that did not land on it (`pressed_at` is the last
/// press that did) and it holds no end of the selection to extend from
/// (`anchored`).
pub(super) fn aside(
    pressed_at: Option<Point<Pixels>>,
    anchored: bool,
    cx: &App,
) -> Option<TextSelectionScopeId> {
    let held = cx.try_global::<HeldPress>()?.0?;
    (!anchored && pressed_at != Some(held)).then(|| *ASIDE)
}

/// Records the release of the held press, if there is one.
fn release(cx: &mut App) -> bool {
    let held = cx.try_global::<HeldPress>().is_some_and(|p| p.0.is_some());
    if held {
        cx.global_mut::<HeldPress>().0 = None;
    }
    held
}

/// Calls `released` when the left button comes up, or is found to be up
/// after a release the window never got.
fn on_release(window: &mut Window, released: impl Fn(&mut App) + Clone + 'static) {
    let up = released.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
            up(cx);
        }
    });
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture && event.pressed_button != Some(MouseButton::Left) {
            released(cx);
        }
    });
}

/// Forgets the held press on release. A body listens too, in case the guard
/// that saw the press is no longer drawn by then.
pub(super) fn forget_on_release(window: &mut Window) {
    on_release(window, |cx| {
        release(cx);
    });
}

/// Wraps a surface that has its own selection and bodies drawn inside it.
/// `owner` is the view that draws those bodies: it is re-rendered when a
/// press starts and ends, so that they re-register.
pub(crate) fn guard_presses(owner: EntityId, child: impl IntoElement) -> AnyElement {
    PressGuard {
        owner,
        child: child.into_any_element(),
    }
    .into_any_element()
}

struct PressGuard {
    owner: EntityId,
    child: AnyElement,
}

impl Element for PressGuard {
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
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child.prepaint(window, cx);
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
        let owner = self.owner;
        window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                cx.set_global(HeldPress(Some(event.position)));
                cx.notify(owner);
            }
        });
        // Painted before the child, so this hears a release before any body
        // forgets the press.
        on_release(window, move |cx| {
            if release(cx) {
                cx.notify(owner);
            }
        });
        self.child.paint(window, cx);
    }
}
