//! Driving a page's bodies in a test window: a real `Root` around the page,
//! so the window's selection layer and its own Copy are there, and no
//! redraw but the ones the page asks for.

use std::{cell::Cell, ops::Range, rc::Rc};

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, KeyBinding, Modifiers, MouseButton, Pixels,
    Point, Render, TestAppContext, VisualTestContext, Window,
};
use gpui_base::TextSelection;
use gpui_component::Root;

use super::bodies::PageBodies;
use crate::http::{Http, HttpError, HttpResult, Verb};

/// Opens `build`'s page in a rooted window, the bodies' keys and Escape
/// bound as the module binds them.
pub(crate) fn rooted<V: Render>(
    dismiss: KeyBinding,
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> (Entity<V>, &mut VisualTestContext) {
    cx.update(|cx| {
        super::bind_keys(cx);
        cx.bind_keys([dismiss]);
    });
    let mut page = None;
    let (_, vcx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| build(window, cx));
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    vcx.run_until_parked();
    (page.expect("built with the window"), vcx)
}

/// Counts the events of `page` that `counts` accepts.
pub(crate) fn count_events<V, E>(
    page: &Entity<V>,
    cx: &mut VisualTestContext,
    counts: impl Fn(&E) -> bool + 'static,
) -> Rc<Cell<usize>>
where
    V: EventEmitter<E>,
    E: 'static,
{
    let seen = Rc::new(Cell::new(0));
    let heard = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(page, move |_, event: &E, _| {
            if counts(event) {
                heard.set(heard.get() + 1);
            }
        })
        .detach();
    });
    seen
}

/// A server that is not there, for pages that read while they open.
pub(crate) struct Offline;

impl Http for Offline {
    fn request(
        &self,
        _: Verb,
        _: &str,
        _: Option<&str>,
        _: Option<&str>,
    ) -> Result<HttpResult, HttpError> {
        Err(HttpError("offline".into()))
    }

    fn post_graphql(&self, _: &str, _: &serde_json::Value) -> Result<HttpResult, HttpError> {
        Err(HttpError("offline".into()))
    }
}

/// A page and the bodies it draws.
pub(crate) trait HasBodies: Render {
    fn page_bodies(&self) -> &PageBodies;
}

pub(crate) fn at<V: HasBodies>(
    page: &Entity<V>,
    cx: &mut VisualTestContext,
    node: &str,
    leaf: usize,
    index: usize,
) -> Point<Pixels> {
    page.read_with(cx, |page, _| page.page_bodies().point_at(node, leaf, index))
}

pub(crate) fn painted<V: HasBodies>(
    page: &Entity<V>,
    cx: &mut VisualTestContext,
    node: &str,
    leaf: usize,
) -> Option<Range<usize>> {
    page.read_with(cx, |page, _| page.page_bodies().painted(node, leaf))
}

/// Press, move and release.
pub(crate) fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

pub(crate) fn click(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

pub(crate) fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// A keystroke with the platform's command modifier.
pub(crate) fn secondary(key: &str) -> String {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    format!("{modifier}-{key}")
}

pub(crate) fn selected(cx: &mut VisualTestContext) -> String {
    cx.update(TextSelection::selected_text)
}

pub(crate) fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}
