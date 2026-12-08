//! Lists (docs/0017 D4): one row per item, a marker column and the item's
//! blocks. Every marker column of a list is as wide as the widest marker in
//! it, so the items' text shares one left edge.

use std::{cell::OnceCell, rc::Rc};

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
};
use gpui_component::{ActiveTheme, h_flex, v_flex};

use super::{LeafBuilder, ListItem, render_block};
use widest::WidestMarker;

#[cfg(test)]
mod tests;
mod widest;

pub(super) fn render_list(
    ordered: bool,
    start: u64,
    items: &[ListItem],
    leaves: &mut LeafBuilder,
    cx: &App,
) -> AnyElement {
    let markers: Rc<[SharedString]> = items
        .iter()
        .enumerate()
        .map(|(ix, item)| match (ordered, item.task) {
            (_, Some(true)) => "✓".into(),
            (_, Some(false)) => " ".into(),
            (true, None) => format!("{}.", start.saturating_add(ix as u64)).into(),
            (false, None) => "•".into(),
        })
        .collect();
    let widest = Rc::new(OnceCell::new());
    let right_aligned = ordered && reaches_two_digits(start, items);
    let (prefix, list) = leaves.next_list();
    v_flex()
        .gap_1()
        .children(items.iter().enumerate().map(|(ix, item)| {
            let prefix = prefix.clone();
            let marker = div()
                .debug_selector(move || format!("{prefix}-list-{list}-marker-{ix}"))
                .child(markers[ix].clone());
            let mut column = v_flex()
                .flex_none()
                .min_w_4()
                .whitespace_nowrap()
                .text_color(cx.theme().muted_foreground);
            if right_aligned {
                column = column.items_end();
            }
            h_flex()
                .items_start()
                .gap_2()
                .child(column.child(marker).child(WidestMarker {
                    markers: markers.clone(),
                    found: widest.clone(),
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .children(item.blocks.iter().map(|b| render_block(b, leaves, cx))),
                )
        }))
        .into_any_element()
}

/// Whether an ordered list draws a number of 10 or more. Such markers are
/// right-aligned, so their periods line up; task items draw no number.
fn reaches_two_digits(start: u64, items: &[ListItem]) -> bool {
    items
        .iter()
        .rposition(|item| item.task.is_none())
        .is_some_and(|last| start.saturating_add(last as u64) >= 10)
}
