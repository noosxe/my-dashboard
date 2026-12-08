//! The marker column as a window lays it out.

use std::sync::Arc;

use gpui::{
    Bounds, Context, IntoElement, ParentElement, Pixels, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, px,
};

use super::reaches_two_digits;
use crate::markdown::{Block, BodySelection, ListItem, parse_markdown_in_repo, render_blocks};

struct Body {
    blocks: Arc<[Block]>,
    selection: BodySelection,
    large: bool,
}

impl Render for Body {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = div().w(px(600.));
        if self.large {
            page = page.text_3xl();
        }
        page.child(render_blocks(
            &self.blocks,
            "body",
            Some(&self.selection),
            cx,
        ))
    }
}

/// Draws `source` and returns the left edge of each of its texts.
fn open<'a>(source: &str, cx: &'a mut TestAppContext) -> (Vec<Pixels>, &'a mut VisualTestContext) {
    open_sized(source, false, cx)
}

fn open_sized<'a>(
    source: &str,
    large: bool,
    cx: &'a mut TestAppContext,
) -> (Vec<Pixels>, &'a mut VisualTestContext) {
    cx.update(gpui_component::init);
    let blocks = parse_markdown_in_repo(source, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let selection = BodySelection::new(&blocks, cx.entity_id(), None, cx);
        Body {
            blocks,
            selection,
            large,
        }
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
    let lefts = view.read_with(cx, |view, _| view.selection.text_lefts());
    (lefts, cx)
}

/// The marker of item `item` in the body's list number `list`.
fn marker(list: usize, item: usize, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    let name = format!("body-list-{list}-marker-{item}");
    // `debug_bounds` wants a static name; a test can spare the bytes.
    cx.debug_bounds(name.clone().leak()).expect(&name)
}

/// One line each, one text edge, and the periods of the numbers in a column.
fn assert_aligned(items: usize, lefts: &[Pixels], cx: &mut VisualTestContext) {
    assert_eq!(lefts.len(), items);
    assert!(lefts.iter().all(|left| *left == lefts[0]), "{lefts:?}");
    let first = marker(0, 0, cx);
    for item in 1..items {
        let bounds = marker(0, item, cx);
        assert_eq!(bounds.size.height, first.size.height, "item {item}");
        assert_eq!(bounds.right(), first.right(), "item {item}");
    }
}

fn numbered(numbers: impl Iterator<Item = u64>) -> String {
    numbers.map(|n| format!("{n}. item\n")).collect()
}

#[gpui::test]
fn markers_past_nine_stay_on_one_line(cx: &mut TestAppContext) {
    let (lefts, cx) = open(&numbered(1..=12), cx);
    assert_aligned(12, &lefts, cx);
}

#[gpui::test]
fn a_list_from_eight_crosses_ten_aligned(cx: &mut TestAppContext) {
    let (lefts, cx) = open(&numbered(8..=12), cx);
    assert_aligned(5, &lefts, cx);
}

#[gpui::test]
fn a_list_reaching_three_digits_aligns_too(cx: &mut TestAppContext) {
    let (lefts, cx) = open(&numbered(98..=101), cx);
    assert_aligned(4, &lefts, cx);
}

#[gpui::test]
fn task_items_share_the_column_of_the_numbers(cx: &mut TestAppContext) {
    let source = "9. nine\n10. [x] done\n11. [ ] open\n12. twelve";
    let (lefts, cx) = open(source, cx);
    assert_aligned(4, &lefts, cx);
}

#[gpui::test]
fn a_short_list_in_large_text_outgrows_the_minimum_together(cx: &mut TestAppContext) {
    let source = "1. [x] done\n2. two";
    let (lefts, cx) = open_sized(source, true, cx);
    let [done, two] = lefts[..] else {
        panic!("two texts: {lefts:?}");
    };
    // The check alone would fit the minimum (`w_4`, 16 px); its column is as
    // wide as the one of "2.", which does not.
    assert!(marker(0, 0, cx).size.width > px(16.));
    assert_eq!(done, two);
}

#[gpui::test]
fn each_list_sizes_its_own_column(cx: &mut TestAppContext) {
    let source = "9. nine\n10. ten\n    - bullet\n    - [x] done\n\ntail\n\n- plain";
    let (lefts, _) = open(source, cx);
    let [nine, ten, bullet, done, _, plain] = lefts[..] else {
        panic!("six texts: {lefts:?}");
    };
    assert_eq!(nine, ten);
    assert_eq!(bullet, done);
    assert!(bullet > ten);
    // A list without long numbers keeps the narrow column.
    assert!(plain < nine);
}

#[test]
fn only_a_number_of_ten_or_more_right_aligns() {
    let items = |tasks: &[Option<bool>]| -> Vec<ListItem> {
        tasks
            .iter()
            .map(|&task| ListItem {
                task,
                blocks: Vec::new(),
            })
            .collect()
    };
    let three = items(&[None; 3]);
    assert!(!reaches_two_digits(1, &three));
    assert!(!reaches_two_digits(7, &three));
    assert!(reaches_two_digits(8, &three));
    // Task items draw no number.
    assert!(!reaches_two_digits(10, &items(&[Some(true), Some(false)])));
    assert!(!reaches_two_digits(9, &items(&[None, Some(true)])));
}
