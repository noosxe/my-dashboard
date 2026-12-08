//! Lists (docs/0017 D4): one row per item, a marker column and the item's
//! blocks. Every marker column of a list is as wide as the widest marker in
//! it, so the items' text shares one left edge.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, FontFeatures, InteractiveElement, IntoElement, ParentElement, Styled, div,
};
use gpui_component::{ActiveTheme, h_flex, v_flex};

use super::{LeafBuilder, ListItem, render_block};

#[cfg(test)]
mod tests;

pub(super) fn render_list(
    ordered: bool,
    start: u64,
    items: &[ListItem],
    leaves: &mut LeafBuilder,
    cx: &App,
) -> AnyElement {
    let sizer = ordered.then(|| sizer(start, items)).flatten();
    v_flex()
        .gap_1()
        .children(items.iter().enumerate().map(|(ix, item)| {
            let marker = match (ordered, item.task) {
                (_, Some(true)) => "✓".to_string(),
                (_, Some(false)) => " ".to_string(),
                (true, None) => format!("{}.", start.saturating_add(ix as u64)),
                (false, None) => "•".to_string(),
            };
            h_flex()
                .items_start()
                .gap_2()
                .child(marker_column(marker, sizer.as_deref(), cx))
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

/// A stand-in as wide as the widest number the list draws, when that number
/// has two digits or more; a shorter one fits the column's minimum width.
fn sizer(start: u64, items: &[ListItem]) -> Option<String> {
    let last = items.iter().rposition(|item| item.task.is_none())?;
    let digits = start.saturating_add(last as u64).to_string().len();
    (digits > 1).then(|| format!("{}.", "0".repeat(digits)))
}

/// The marker, never wrapped. With a `sizer` the column takes its width,
/// from a copy that is laid out but neither drawn nor given any height, and
/// the markers line up on their right edge.
fn marker_column(marker: String, sizer: Option<&str>, cx: &App) -> Div {
    let mut column = v_flex()
        .flex_none()
        .min_w_4()
        .whitespace_nowrap()
        .text_color(cx.theme().muted_foreground);
    // Digits of one width, so the stand-in's zeros measure any number.
    column.text_style().font_features = Some(FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    let name = format!("markdown-marker-{marker}");
    let drawn = div().debug_selector(move || name).child(marker);
    match sizer {
        Some(sizer) => column
            .items_end()
            .child(drawn)
            .child(div().invisible().h_0().child(sizer.to_string())),
        None => column.child(drawn),
    }
}

#[cfg(test)]
mod sizer_tests {
    use super::*;

    fn items(tasks: &[Option<bool>]) -> Vec<ListItem> {
        tasks
            .iter()
            .map(|&task| ListItem {
                task,
                blocks: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn only_a_number_of_two_digits_or_more_sizes_the_column() {
        let three = items(&[None; 3]);
        assert_eq!(sizer(1, &three), None);
        assert_eq!(sizer(7, &three), None);
        assert_eq!(sizer(8, &three).as_deref(), Some("00."));
        assert_eq!(sizer(98, &three).as_deref(), Some("000."));
    }

    #[test]
    fn task_items_draw_no_number() {
        assert_eq!(sizer(10, &items(&[Some(true), Some(false)])), None);
        assert_eq!(sizer(9, &items(&[None, Some(true)])), None);
    }
}
