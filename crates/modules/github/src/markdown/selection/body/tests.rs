//! Gestures on a rendered body, through the window's selection layer.

use std::sync::Arc;

use gpui::{
    Context, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement,
    Pixels, Point, Render, Styled, TestAppContext, VisualTestContext, Window, div, point, px,
};
use gpui_base::{TextSelection, TextSelectionLayer};

use super::super::{compose, state::BodySelection};
use crate::markdown::{Block, parse_markdown_in_repo, render_blocks, render_raw};

const BODY: &str = "alpha beta\n\ngamma [delta](https://example.com/d) end\n\n\
                    ```\nfirst line\n    second line\n```\n\n\
                    |one|two|\n|-|-|\n|three four|five|";

// Leaves of `BODY`.
const ALPHA: usize = 0;
const LINKED: usize = 1;
const CODE: usize = 2;
const THREE: usize = 5;
const FIVE: usize = 6;

struct Bodies {
    bodies: Vec<(Arc<[Block]>, BodySelection)>,
}

impl Render for Bodies {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(TextSelectionLayer).child(
            div().w(px(600.)).flex().flex_col().gap_4().children(
                self.bodies
                    .iter()
                    .enumerate()
                    .map(|(ix, (blocks, selection))| {
                        let order = ix as u64;
                        render_blocks(blocks, &format!("body-{ix}"), Some((selection, order)), cx)
                    }),
            ),
        )
    }
}

/// As a page does: a changed selection re-renders what draws it.
fn notify_on_change<V: 'static>(selection: &BodySelection, cx: &mut Context<V>) {
    let view = cx.entity().downgrade();
    selection
        .handle
        .subscribe(
            move |_, cx| {
                let _ = view.update(cx, |_, cx| cx.notify());
            },
            cx,
        )
        .detach();
}

fn open<'a>(
    sources: &[&str],
    cx: &'a mut TestAppContext,
) -> (Vec<BodySelection>, &'a mut VisualTestContext) {
    cx.update(gpui_component::init);
    let bodies: Vec<_> = sources
        .iter()
        .map(|source| {
            let blocks = parse_markdown_in_repo(source, None);
            (blocks, cx.update(BodySelection::new))
        })
        .collect();
    let selections = bodies.iter().map(|(_, s)| s.clone()).collect();
    let (_, cx) = cx.add_window_view(|_, cx| {
        for (_, selection) in &bodies {
            notify_on_change(selection, cx);
        }
        Bodies { bodies }
    });
    draw(cx);
    (selections, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        let _ = window.draw(cx);
    });
}

/// The middle of the row at byte `index` of a leaf, just right of the caret.
fn at(selection: &BodySelection, leaf: usize, index: usize) -> Point<Pixels> {
    let state = selection.state.borrow();
    let layout = state.layouts[leaf].as_ref().expect("laid out");
    let caret = layout.position_for_index(index).expect("index");
    point(caret.x + px(1.), caret.y + layout.line_height() / 2.)
}

fn drag(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    draw(cx);
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
    draw(cx);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    draw(cx);
}

fn press(position: Point<Pixels>, click_count: usize, shift: bool, cx: &mut VisualTestContext) {
    let modifiers = Modifiers {
        shift,
        ..Modifiers::default()
    };
    cx.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        modifiers,
        click_count,
        first_mouse: false,
    });
    draw(cx);
    cx.simulate_event(MouseUpEvent {
        position,
        button: MouseButton::Left,
        modifiers,
        click_count,
    });
    draw(cx);
}

fn selected(cx: &mut VisualTestContext) -> String {
    cx.update(|window, cx| compose::clipboard_text(TextSelection::selected_text(window, cx)))
}

#[gpui::test]
fn a_drag_selects_across_blocks(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[BODY], cx);
    let body = &bodies[0];
    drag(at(body, ALPHA, 6), at(body, LINKED, 5), cx);
    assert_eq!(selected(cx), "beta\n\ngamma");
    // What the leaves paint is what is copied.
    let state = body.state.borrow();
    assert_eq!(state.ranges[ALPHA], Some(6..10));
    assert_eq!(state.ranges[LINKED], Some(0..5));
    assert_eq!(state.ranges[CODE], None);
}

#[gpui::test]
fn a_drag_selects_across_bodies_a_blank_line_apart(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&["upper body", "lower body"], cx);
    drag(at(&bodies[0], 0, 6), at(&bodies[1], 0, 5), cx);
    assert_eq!(selected(cx), "body\n\nlower");
}

#[gpui::test]
fn code_keeps_its_indentation(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[BODY], cx);
    let second = "first line\n".len();
    let end = second + "    second line".len();
    drag(at(&bodies[0], CODE, second), at(&bodies[0], CODE, end), cx);
    assert_eq!(selected(cx), "    second line");
}

#[gpui::test]
fn double_triple_and_shift_click(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[BODY], cx);
    let body = &bodies[0];

    press(at(body, ALPHA, 7), 1, false, cx);
    press(at(body, ALPHA, 7), 2, false, cx);
    assert_eq!(selected(cx), "beta");

    // One line of a code block.
    let second = "first line\n".len() + 6;
    press(at(body, CODE, second), 1, false, cx);
    press(at(body, CODE, second), 2, false, cx);
    press(at(body, CODE, second), 3, false, cx);
    assert_eq!(selected(cx), "    second line");

    press(at(body, ALPHA, 0), 1, false, cx);
    press(at(body, LINKED, 5), 1, true, cx);
    assert_eq!(selected(cx), "alpha beta\n\ngamma");
}

#[gpui::test]
fn a_link_opens_on_a_plain_click_only(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[BODY], cx);
    let body = &bodies[0];
    // "gamma " puts the link at bytes 6..11.
    drag(at(body, LINKED, 6), at(body, LINKED, 10), cx);
    assert_eq!(cx.opened_url(), None, "a drag inside the link selects");
    assert_eq!(selected(cx), "delt");

    press(at(body, LINKED, 8), 1, true, cx);
    assert_eq!(cx.opened_url(), None, "shift-click extends");

    // Elsewhere first: a press on the selection's own spot starts over.
    press(at(body, ALPHA, 0), 1, false, cx);
    press(at(body, LINKED, 8), 1, false, cx);
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/d"));
}

#[gpui::test]
fn a_drag_inside_a_cell_stays_in_it(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[BODY], cx);
    let body = &bodies[0];
    drag(at(body, THREE, 0), at(body, THREE, 5), cx);
    assert_eq!(selected(cx), "three");
    drag(at(body, THREE, 6), at(body, FIVE, 4), cx);
    assert_eq!(selected(cx), "four\tfive");
}

#[gpui::test]
fn select_all_takes_the_body_and_a_press_clears_it(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&["- a\n- b", "other"], cx);
    cx.update(|window, cx| {
        bodies[0].select_all(cx);
        // The caller notifies; the handle says nothing of its own.
        #[allow(clippy::disallowed_methods)] // no page to notify here
        window.refresh();
    });
    draw(cx);
    assert_eq!(selected(cx), "- a\n- b");
    assert_eq!(bodies[0].state.borrow().ranges.len(), 2);

    press(at(&bodies[1], 0, 1), 1, false, cx);
    assert_eq!(selected(cx), "");
    assert!(!bodies[0].state.borrow().all);
}

#[gpui::test]
fn a_press_focuses_the_body(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&["some text"], cx);
    cx.update(|window, _| assert!(!bodies[0].focus.is_focused(window)));
    press(at(&bodies[0], 0, 2), 1, false, cx);
    cx.run_until_parked();
    cx.update(|window, _| assert!(bodies[0].focus.is_focused(window)));
}

#[gpui::test]
fn a_wrapped_cell_does_not_pick_up_its_neighbour(cx: &mut TestAppContext) {
    let long = "word ".repeat(40);
    let source = format!("|a|b|\n|-|-|\n|{long}|short|");
    let (bodies, cx) = open(&[source.as_str()], cx);
    let body = &bodies[0];
    let end = long.trim_end().len();
    // From the middle of the first row of the cell to its last row.
    let (from, to) = (at(body, 2, 10), at(body, 2, end - 4));
    assert!(to.y > from.y, "the cell wraps");
    drag(from, to, cx);
    assert_eq!(selected(cx), long[10..end - 4]);

    // The short cell sits mid-row; the space above it is still its own.
    let short = at(body, 3, 0);
    let above = point(short.x, from.y);
    assert!(above.y < short.y);
    drag(above, at(body, 3, 5), cx);
    assert_eq!(selected(cx), "short");
}

#[gpui::test]
fn every_element_is_drawn_in_plan_order(cx: &mut TestAppContext) {
    let source = "# head\n\ntext `code` ![alt](https://example.com/i.png)\n\n\
                  > quoted\n\n> [!WARNING]\n> careful\n\n\
                  1. one\n   - [x] nested\n2. two\n\n\
                  |a|b|\n|-|-|\n|c|d|\n|e|f|\n\n---\n\n\
                  ```\n  code\n```\n\ntail";
    let (bodies, cx) = open(&[source], cx);
    let body = &bodies[0];
    let (leaves, laid_out) = {
        let state = body.state.borrow();
        (state.leaves.clone(), state.layouts.iter().flatten().count())
    };
    assert_eq!(laid_out, leaves.len());
    // Reading order is top to bottom, then left to right.
    let tops: Vec<_> = (0..leaves.len()).map(|ix| at(body, ix, 0)).collect();
    assert!(
        tops.windows(2)
            .all(|w| w[1].y > w[0].y || (w[1].y == w[0].y && w[1].x > w[0].x)),
        "{tops:?}"
    );
    // Dragging from the first character to the last copies everything.
    let last = leaves.len() - 1;
    drag(at(body, 0, 0), at(body, last, "tail".len()), cx);
    assert_eq!(selected(cx), compose::compose_all(&leaves));
}

#[gpui::test]
fn the_raw_fallback_selects_as_one_leaf(cx: &mut TestAppContext) {
    cx.update(gpui_component::init);
    let selection = cx.update(BodySelection::new);
    let held = selection.clone();
    let (_, cx) = cx.add_window_view(|_, cx| {
        notify_on_change(&held, cx);
        Raw(held)
    });
    draw(cx);
    drag(at(&selection, 0, 0), at(&selection, 0, 5), cx);
    assert_eq!(selected(cx), "**raw");
}

struct Raw(BodySelection);

impl Render for Raw {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(TextSelectionLayer)
            .child(render_raw("**raw** body", "raw", Some((&self.0, 0))))
    }
}
