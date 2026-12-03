//! docs/0058 D5: the toast stack's bottom margin clears the status bar as
//! the shell really lays it out, with a gap — measured from the window,
//! not from the constants the margin is built from. docs/0013 D5 pins the
//! bar's height, so a status item taller than its row can't push the bar
//! up under the toasts.

use std::sync::Arc;

use gpui::{
    App, AppContext as _, Context, InteractiveElement as _, IntoElement, Render, Styled as _,
    TestAppContext, Window, div, px,
};
use gpui_component::Root;

use super::DashboardShell;
use crate::ShellState;
use crate::module::{Module, ModuleEntry, ModuleMeta};
use crate::nav::Navigator;
use crate::paths::AppPaths;
use crate::registry::ModuleRegistry;

struct Blank;

impl Render for Blank {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// A module whose status item is taller than the bar's row.
struct TallItemModule;

impl Module for TallItemModule {
    fn meta() -> ModuleMeta {
        ModuleMeta {
            id: "tall".into(),
            title: "Tall".into(),
            icon: None,
        }
    }

    fn init(
        _nav: &gpui::Entity<Navigator>,
        _window: &mut Window,
        _paths: &AppPaths,
        cx: &mut App,
    ) -> ModuleEntry {
        ModuleEntry {
            meta: Self::meta(),
            overview: cx.new(|_| Blank).into(),
            main_page: cx.new(|_| Blank).into(),
            settings: None,
            nav: None,
            status_item: Some(Arc::new(|_page: &crate::nav::Page, _cx: &App| {
                Some(
                    div()
                        .debug_selector(|| "tall-item".into())
                        .w(px(40.))
                        .h(px(40.))
                        .into_any_element(),
                )
            })),
        }
    }
}

#[gpui::test]
fn the_toast_stack_sits_the_gap_above_the_status_bar(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::settings::init(None, None, cx);
        crate::status::init(cx);
        crate::toasts::init(cx);
    });
    let nav = cx.update(|cx| cx.new(|_| Navigator::default()));
    let (_root, vcx) = cx.add_window_view(|window, cx| {
        let registry =
            ModuleRegistry::new().with::<TallItemModule>(&nav, window, AppPaths::init(), cx);
        let shell = cx
            .new(|cx| DashboardShell::new(registry, nav, ShellState::default(), None, window, cx));
        Root::new(shell, window, cx)
    });
    // A spinner too: every kind of bar item is up.
    vcx.update(|_, cx| {
        crate::status::begin(cx, "tall".into());
    });
    vcx.update(|window, cx| window.draw(cx).clear(cx));

    let bell = vcx
        .debug_bounds("status-notifications")
        .expect("bell bounds");
    let height = vcx.update(|window, _| window.viewport_size().height);
    // The bell fills the bar's row when the bar keeps its pinned height:
    // the bar's top border and `py_1` sit above it, `py_1` below. A bar
    // grown by a taller item centres the bell higher than that.
    let bar_top = bell.top() - px(1. + 4.);
    let bar_bottom = bell.bottom() + px(4.);
    assert_eq!(
        height - bar_bottom,
        px(16. + 1.),
        "the bar sits on the frame: the window padding and the frame border below it"
    );
    // The tall item is laid out at 40 px, but its clip stays inside the
    // bar's content row.
    let tall = vcx.debug_bounds("tall-item").expect("tall item bounds");
    assert_eq!(tall.size.height, px(40.));
    let clip = vcx
        .debug_bounds("status-item-0")
        .expect("status item wrapper bounds");
    assert!(
        clip.top() >= bar_top && clip.bottom() <= bar_bottom,
        "the item's clip {clip:?} stays inside the bar ({bar_top:?}..{bar_bottom:?})"
    );
    let stack_bottom = height - crate::toast_placement::BOTTOM_MARGIN;
    assert_eq!(
        bar_top - stack_bottom,
        px(8.),
        "the stack's bottom edge sits the 8 px gap above the bar"
    );
}
