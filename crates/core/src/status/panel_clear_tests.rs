//! docs/0058 D5, docs/0059 D4: opening the notification panel clears the
//! visible toasts — the panel opens into their corner and lists the same
//! entries.

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Modifiers, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div,
};
use gpui_component::{Root, WindowExt as _, notification::Notification};

use crate::nav::Navigator;

/// Just the bell, as the status bar renders it.
struct BellHost {
    nav: Entity<Navigator>,
}

impl Render for BellHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(super::notifications_indicator(cx, &self.nav))
    }
}

fn open_bell_host(cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::settings::init(None, None, cx);
        crate::toasts::init(cx);
    });
    let nav = cx.update(|cx| cx.new(|_| Navigator::default()));
    let (_root, vcx) = cx.add_window_view(|window, cx| {
        let host = cx.new(|_| BellHost { nav });
        Root::new(host, window, cx)
    });
    vcx
}

#[gpui::test]
fn opening_the_panel_clears_the_visible_toasts(cx: &mut TestAppContext) {
    let vcx = open_bell_host(cx);
    vcx.update(|window, cx| {
        crate::toasts::error(cx, "Couldn't mark the notification as read — try again.");
        window.push_notification(Notification::error("visible").autohide(false), cx);
    });
    vcx.run_until_parked();
    vcx.update(|window, cx| window.draw(cx).clear(cx));
    vcx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1));

    let bell = vcx
        .debug_bounds("status-notifications")
        .expect("bell bounds");
    vcx.simulate_click(bell.center(), Modifiers::default());
    // The toast leaves through its exit transition, with slack.
    vcx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    vcx.run_until_parked();
    vcx.update(|window, cx| {
        assert!(crate::toasts::hub(cx).read(cx).panel_open());
        assert_eq!(
            window.notifications(cx).len(),
            0,
            "the panel replaces the toasts"
        );
    });
}
