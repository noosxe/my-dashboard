//! Selecting and copying rendered bodies (docs/0087). [`plan`] lists a
//! body's selectable leaves; [`compose`] turns the selected byte ranges of
//! those leaves into clipboard text. Both are pure: no window, no layout.

// Nothing draws the leaves yet; this goes with the wrapper element.
#![cfg_attr(not(test), expect(dead_code))]

pub(crate) mod compose;
pub(crate) mod plan;
