//! Selecting and copying rendered bodies (docs/0087).
//!
//! [`plan`] lists a body's selectable leaves and [`compose`] turns selected
//! byte ranges into clipboard text; both are pure. [`render`] hands the
//! renderer a [`leaf`] element per text node, and with a [`BodySelection`]
//! wraps them in the one participant of the window's selection ([`body`]).

mod body;
pub(crate) mod compose;
mod leaf;
pub(crate) mod plan;
mod render;
mod state;

pub(crate) use render::{LeafBuilder, render, render_raw};
pub(crate) use state::BodySelection;
