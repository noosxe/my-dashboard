//! Toast stack placement (docs/0058 D5): bottom right, above the status
//! bar, next to the bell.
//!
//! The upstream default (top right, under the title bar) covered the
//! fixed header actions of every GitHub page (#1018). The bottom-right
//! corner only ever overlaps content that scrolls. The margins are
//! measured from the window edge, so the bottom one clears the chrome the
//! shell draws below the content: its window padding, the framed panel's
//! border and the status bar.

use gpui::{Anchor, Pixels, px};
use gpui_component::{Edges, notification::NotificationSettings};

/// The shell's window padding (`p_4` around the framed panel).
const WINDOW_PADDING: f32 = 16.;
/// The framed panel's border (`border_1`).
const FRAME_BORDER: f32 = 1.;
/// The status bar: `min_h_6` content, `py_1` padding, a 1 px top border
/// (docs/0013 D5 pins it to this height whether or not it has items).
const STATUS_BAR_HEIGHT: f32 = 24. + 2. * 4. + 1.;
/// The gap between the stack and the frame it sits inside.
const GAP: f32 = 8.;

/// Visible toasts at once (docs/0058 D5).
pub const MAX_ITEMS: usize = 3;

/// The distance from the window's bottom edge to the bottom of the stack.
pub const BOTTOM_MARGIN: Pixels = px(WINDOW_PADDING + FRAME_BORDER + STATUS_BAR_HEIGHT + GAP);
/// The distance from the window's right edge: inside the frame, by the
/// same gap.
pub const RIGHT_MARGIN: Pixels = px(WINDOW_PADDING + FRAME_BORDER + GAP);

/// Apply the app's toast geometry to the theme's notification settings.
/// `main` calls this once; `Theme::change` only recolors, so it survives
/// appearance flips.
pub fn apply(settings: &mut NotificationSettings) {
    settings.placement = Anchor::BottomRight;
    settings.margins = Edges {
        top: settings.margins.top,
        right: RIGHT_MARGIN,
        bottom: BOTTOM_MARGIN,
        left: settings.margins.left,
    };
    settings.max_items = MAX_ITEMS;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stack_sits_bottom_right_above_the_status_bar() {
        let mut settings = NotificationSettings::default();
        apply(&mut settings);
        assert_eq!(settings.placement, Anchor::BottomRight);
        assert_eq!(settings.max_items, 3);
        // 16 padding + 1 border + 33 status bar + 8 gap.
        assert_eq!(settings.margins.bottom, px(58.));
        assert_eq!(settings.margins.right, px(25.));
    }
}
