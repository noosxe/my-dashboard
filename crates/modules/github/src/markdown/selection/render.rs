//! What the renderer calls: it takes the leaves of a body one by one, in the
//! order [`plan`] lists them, and gets the whole wrapped as one participant.

use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{
    AnyElement, Bounds, Div, HighlightStyle, InteractiveElement, IntoElement, ParentElement,
    Pixels, SharedString, StatefulInteractiveElement, Styled, StyledText, accesskit::Role, div,
    point,
};
use gpui_component::input::SelectAll;

use super::{
    bodies::clear_selection,
    body::SelectableBody,
    leaf::LeafElement,
    plan::{CellId, Leaf, Separator, plan},
    state::{BodySelection, BodyState},
};
use crate::markdown::Block;

pub(crate) struct LeafBuilder {
    id_prefix: SharedString,
    leaves: Rc<[Leaf]>,
    next: usize,
    state: Option<Rc<RefCell<BodyState>>>,
}

impl LeafBuilder {
    /// The next leaf of the plan, drawn with `highlights`; `links` are the
    /// ranges that open a URL on a plain click.
    pub(crate) fn leaf(
        &mut self,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
        links: Vec<(Range<usize>, String)>,
    ) -> LeafElement {
        let (id, index, text) = self.take();
        let styled = StyledText::new(text.clone()).with_highlights(highlights);
        LeafElement::new(id, index, text, styled, links, self.state.clone())
    }

    /// The next leaf of the plan, preformatted: drawn plain, and selected
    /// line by line (docs/0087 §7).
    pub(crate) fn code_leaf(&mut self) -> LeafElement {
        let (id, index, text) = self.take();
        LeafElement::by_line(id, index, text, self.state.clone())
    }

    /// The node id, number and text of the next leaf of the plan.
    fn take(&mut self) -> (SharedString, usize, SharedString) {
        let index = self.next;
        self.next += 1;
        // A renderer that draws more than was planned shows nothing there.
        debug_assert!(index < self.leaves.len(), "leaf {index} was not planned");
        let text = self
            .leaves
            .get(index)
            .map(|leaf| leaf.text.clone())
            .unwrap_or_default();
        let id = format!("{}-text-{index}", self.id_prefix).into();
        (id, index, text)
    }

    /// `row`, a table row whose next `cells` children each hold the next
    /// leaves, reporting where those cells are.
    pub(crate) fn table_row(&self, row: Div, cells: usize) -> Div {
        let Some(state) = self.state.clone() else {
            return row;
        };
        let ids: Vec<CellId> = self
            .leaves
            .iter()
            .skip(self.next)
            .take(cells)
            .filter_map(|leaf| leaf.cell)
            .collect();
        row.on_children_prepainted(move |children, _, _| {
            state
                .borrow_mut()
                .cells
                .extend(ids.iter().copied().zip(row_cells(&children)));
        })
    }
}

/// The cells of one row, each as tall as the row: a short cell is centred in
/// it, and a drag in the space around it is still a drag in that cell.
fn row_cells(children: &[Bounds<Pixels>]) -> Vec<Bounds<Pixels>> {
    let Some(first) = children.first() else {
        return Vec::new();
    };
    let (top, bottom) = children
        .iter()
        .fold((first.top(), first.bottom()), |(top, bottom), cell| {
            (top.min(cell.top()), bottom.max(cell.bottom()))
        });
    children
        .iter()
        .map(|cell| Bounds::from_corners(point(cell.left(), top), point(cell.right(), bottom)))
        .collect()
}

/// The key context of a selectable body: Cmd/Ctrl+A there selects it and
/// Escape drops its selection.
pub(super) const KEY_CONTEXT: &str = "MarkdownBody";

/// Draws `blocks` through `build`, which must take their leaves in plan
/// order. With a selection, which must be the one made for `blocks`, the
/// result selects and copies; without, or with no leaf to select, it only
/// draws.
pub(crate) fn render(
    blocks: &[Block],
    id_prefix: &str,
    selected: Option<&BodySelection>,
    build: impl FnOnce(&mut LeafBuilder) -> AnyElement,
) -> AnyElement {
    let leaves = match selected {
        Some(selection) => selection.leaves.clone(),
        None => plan(blocks).into(),
    };
    render_leaves(leaves, id_prefix, selected, build)
}

/// A body shown as unparsed text: one leaf.
pub(crate) fn render_raw(
    body: &str,
    id_prefix: &str,
    selected: Option<&BodySelection>,
) -> AnyElement {
    let leaf = Leaf {
        text: body.to_string().into(),
        separator: Separator::Blank,
        prefix: String::new(),
        cell: None,
    };
    render_leaves(vec![leaf].into(), id_prefix, selected, |leaves| {
        div().w_full().child(leaves.code_leaf()).into_any_element()
    })
}

fn render_leaves(
    leaves: Rc<[Leaf]>,
    id_prefix: &str,
    selected: Option<&BodySelection>,
    build: impl FnOnce(&mut LeafBuilder) -> AnyElement,
) -> AnyElement {
    if let Some(selection) = selected {
        selection.state.borrow_mut().leaves = leaves.clone();
    }
    let mut builder = LeafBuilder {
        id_prefix: id_prefix.to_string().into(),
        leaves,
        next: 0,
        state: selected.map(|selection| selection.state.clone()),
    };
    let child = build(&mut builder);
    debug_assert_eq!(builder.next, builder.leaves.len(), "leaves left undrawn");
    // A body with no text would be an empty, zero-height group.
    let Some(selection) = selected.filter(|_| !builder.leaves.is_empty()) else {
        return child;
    };
    let all = selection.clone();
    let name = format!("{id_prefix}-body");
    // A focused element needs a role to have an a11y node (#360).
    div()
        .id(SharedString::from(name.clone()))
        .debug_selector(move || name)
        .role(Role::Group)
        .w_full()
        .min_w_0()
        .key_context(KEY_CONTEXT)
        .track_focus(&selection.focus)
        .on_action(move |_: &SelectAll, window, cx| all.select_all(window, cx))
        .on_action(clear_selection)
        .child(SelectableBody {
            selection: selection.clone(),
            child,
        })
        .into_any_element()
}
