//! Selecting and copying rendered bodies (docs/0087).
//!
//! [`plan`] lists a body's selectable leaves and [`compose`] turns selected
//! byte ranges into clipboard text; both are pure. [`render`] hands the
//! renderer a [`leaf`] element per text node, and with a [`BodySelection`]
//! wraps them in the one participant of the window's selection ([`body`]).
//! A code block's leaf reports one run per line ([`lines`]).
//! [`press`] keeps them out of a drag that started on a diff around them.

mod bodies;
mod body;
pub(crate) mod compose;
mod leaf;
mod lines;
pub(crate) mod plan;
mod press;
mod render;
mod state;
#[cfg(test)]
pub(crate) mod testing;

pub(crate) use bodies::{BodySource, BodyView, PageBodies, bind_keys, copy_selection};
pub(crate) use press::guard_presses;
pub(crate) use render::{LeafBuilder, render, render_raw};
pub(crate) use state::BodySelection;
