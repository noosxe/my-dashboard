//! The marker column as a window lays it out.

use std::sync::Arc;

use gpui::{
    Bounds, Context, IntoElement, ParentElement, Pixels, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, px,
};

use crate::markdown::{Block, BodySelection, parse_markdown_in_repo, render_blocks};

struct Body {
    blocks: Arc<[Block]>,
    selection: BodySelection,
}

impl Render for Body {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(600.)).child(render_blocks(
            &self.blocks,
            "body",
            Some(&self.selection),
            cx,
        ))
    }
}

/// Draws `source` and returns the left edge of each of its texts.
fn open<'a>(source: &str, cx: &'a mut TestAppContext) -> (Vec<Pixels>, &'a mut VisualTestContext) {
    cx.update(gpui_component::init);
    let blocks = parse_markdown_in_repo(source, None);
    let (view, cx) = cx.add_window_view(|_, cx| {
        let selection = BodySelection::new(&blocks, cx.entity_id(), None, cx);
        Body { blocks, selection }
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
    let lefts = view.read_with(cx, |view, _| view.selection.text_lefts());
    (lefts, cx)
}

fn marker(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(name).expect(name)
}

fn numbered(numbers: impl Iterator<Item = u64>) -> String {
    numbers.map(|n| format!("{n}. item\n")).collect()
}

#[gpui::test]
fn markers_past_nine_stay_on_one_line(cx: &mut TestAppContext) {
    let (lefts, cx) = open(&numbered(1..=12), cx);
    let one_line = marker("markdown-marker-1.", cx).size.height;
    for name in [
        "markdown-marker-9.",
        "markdown-marker-10.",
        "markdown-marker-12.",
    ] {
        assert_eq!(marker(name, cx).size.height, one_line, "{name}");
    }
    assert_eq!(lefts.len(), 12);
    assert!(lefts.iter().all(|left| *left == lefts[0]), "{lefts:?}");
    // Right-aligned, so the periods line up.
    assert_eq!(
        marker("markdown-marker-9.", cx).right(),
        marker("markdown-marker-10.", cx).right()
    );
}

#[gpui::test]
fn a_list_from_a_later_number_aligns_too(cx: &mut TestAppContext) {
    let (lefts, cx) = open(&numbered(98..=101), cx);
    assert_eq!(
        marker("markdown-marker-100.", cx).size.height,
        marker("markdown-marker-98.", cx).size.height
    );
    assert!(lefts.iter().all(|left| *left == lefts[0]), "{lefts:?}");
}

#[gpui::test]
fn each_list_sizes_its_own_column(cx: &mut TestAppContext) {
    let source = "9. nine\n10. ten\n    - bullet\n    - [x] done\n\ntail\n\n- plain";
    let (lefts, _) = open(source, cx);
    let [nine, ten, bullet, done, tail, plain] = lefts[..] else {
        panic!("six texts: {lefts:?}");
    };
    assert_eq!(nine, ten);
    assert_eq!(bullet, done);
    assert!(bullet > ten);
    // A list without long numbers keeps the narrow column.
    assert!(plain - tail < nine - tail);
}
