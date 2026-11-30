//! Clipboard text of a selection (docs/0087 §5): plain rendered text, built
//! from the leaf plan and the selected byte range of each leaf.

use std::ops::Range;

use gpui::{Bounds, Pixels, Point};

use super::plan::{CellId, Leaf, Separator};

/// The text of one body's selection. `ranges` pairs with `leaves`; a leaf
/// with no range, or an empty one, contributes nothing. Leading whitespace
/// is kept and trailing newlines are dropped.
pub(crate) fn compose(leaves: &[Leaf], ranges: &[Option<Range<usize>>]) -> String {
    let mut out = String::new();
    let mut started = false;
    for (leaf, range) in leaves.iter().zip(ranges) {
        let Some(range) = range.clone().filter(|r| !r.is_empty()) else {
            continue;
        };
        let Some(selected) = leaf.text.get(range.clone()) else {
            continue;
        };
        if started {
            separate(&mut out, leaf.separator);
        }
        started = true;
        if range.start == 0 {
            out.push_str(&leaf.prefix);
        }
        out.push_str(selected);
    }
    trim_trailing_newlines(&mut out);
    out
}

/// The whole body, as select-all copies it.
pub(crate) fn compose_all(leaves: &[Leaf]) -> String {
    let ranges: Vec<_> = leaves.iter().map(|l| Some(0..l.text.len())).collect();
    compose(leaves, &ranges)
}

/// What one body hands to the window's selection. The window joins bodies
/// with a single newline, so each ends with one of its own to leave a blank
/// line between them.
pub(crate) fn participant_text(mut composed: String) -> String {
    if !composed.is_empty() {
        composed.push('\n');
    }
    composed
}

/// What a page writes to the clipboard from the window's selected text.
/// Only trailing newlines go: leading indentation is part of the selection.
// The page's Copy action arrives with the page wiring.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn clipboard_text(mut selected: String) -> String {
    trim_trailing_newlines(&mut selected);
    selected
}

/// The cell holding both ends of a drag, if one cell holds both
/// (docs/0087 §4).
pub(crate) fn cell_of_both(
    cells: impl IntoIterator<Item = (CellId, Bounds<Pixels>)>,
    anchor: Point<Pixels>,
    cursor: Point<Pixels>,
) -> Option<CellId> {
    cells
        .into_iter()
        .find(|(_, bounds)| bounds.contains(&anchor) && bounds.contains(&cursor))
        .map(|(cell, _)| cell)
}

/// Drops every range outside `cell`. The selection band alone would reach
/// into the neighbours of a wrapped row.
pub(crate) fn clamp_to_cell(leaves: &[Leaf], ranges: &mut [Option<Range<usize>>], cell: CellId) {
    for (leaf, range) in leaves.iter().zip(ranges) {
        if leaf.cell != Some(cell) {
            *range = None;
        }
    }
}

/// Ends `out` with `separator`, not doubling newlines the text before it
/// already ends with.
fn separate(out: &mut String, separator: Separator) {
    let newlines = match separator {
        Separator::Tab => return out.push('\t'),
        Separator::Newline => 1,
        Separator::Blank => 2,
    };
    let present = out.len() - out.trim_end_matches('\n').len();
    out.extend(std::iter::repeat_n(
        '\n',
        usize::saturating_sub(newlines, present),
    ));
}

fn trim_trailing_newlines(text: &mut String) {
    text.truncate(text.trim_end_matches('\n').len());
}

#[cfg(test)]
mod tests;
