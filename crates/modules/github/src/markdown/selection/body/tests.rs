//! Gestures on a rendered body, through the window's selection layer.

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    Context, IntoElement, KeyBinding, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    ParentElement, Pixels, Point, Render, Styled, TestAppContext, VisualTestContext, Window,
    actions, div, point, px,
};
use gpui_base::{TextSelection, TextSelectionLayer};

use super::super::{bind_keys, compose, state::BodySelection};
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
                        render_blocks(blocks, &format!("body-{ix}"), Some(selection), cx)
                    }),
            ),
        )
    }
}

fn open<'a>(
    sources: &[&str],
    cx: &'a mut TestAppContext,
) -> (Vec<BodySelection>, &'a mut VisualTestContext) {
    cx.update(gpui_component::init);
    let parsed: Vec<_> = sources
        .iter()
        .map(|source| parse_markdown_in_repo(source, None))
        .collect();
    let (view, cx) = cx.add_window_view(|_, cx| {
        let owner = cx.entity_id();
        let bodies = parsed
            .into_iter()
            .map(|blocks| {
                let selection = BodySelection::new(&blocks, owner, None, cx);
                (blocks, selection)
            })
            .collect();
        Bodies { bodies }
    });
    let selections = view.read_with(cx, |view, _| {
        view.bodies.iter().map(|(_, s)| s.clone()).collect()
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
fn a_drag_never_leaves_the_body_it_started_in(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&["upper body", "middle body", "lower body"], cx);
    let [upper, middle, lower] = &bodies[..] else {
        panic!("three bodies");
    };
    let painted = |body: &BodySelection| body.state.borrow().ranges.first().cloned().flatten();

    // Down, past the next body into the one after.
    drag(at(upper, 0, 6), at(lower, 0, 5), cx);
    assert_eq!(selected(cx), "body");
    assert_eq!(painted(middle), None);
    assert_eq!(painted(lower), None);

    // And up.
    drag(at(lower, 0, 5), at(upper, 0, 6), cx);
    assert_eq!(selected(cx), "lower");
    assert_eq!(painted(upper), None);
    assert_eq!(painted(middle), None);

    // Shift-click elsewhere extends to the end of the first body only.
    press(at(upper, 0, 0), 1, false, cx);
    press(at(middle, 0, 3), 1, true, cx);
    assert_eq!(selected(cx), "upper body");
    assert_eq!(painted(middle), None);

    // So does a drag by words after a double-click.
    press(at(upper, 0, 7), 1, false, cx);
    cx.simulate_event(MouseDownEvent {
        position: at(upper, 0, 7),
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    draw(cx);
    cx.simulate_mouse_move(
        at(middle, 0, 8),
        Some(MouseButton::Left),
        Modifiers::default(),
    );
    draw(cx);
    assert_eq!(selected(cx), "body");
    assert_eq!(painted(middle), None);
}

#[gpui::test]
fn a_drag_from_outside_every_body_selects_nothing(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&["upper body", "lower body"], cx);
    let [upper, lower] = &bodies[..] else {
        panic!("two bodies");
    };
    let (first, second) = (at(upper, 0, 3), at(lower, 0, 5));
    // The gap between the bodies, the margin beside one, and below both.
    for from in [
        point(first.x, (first.y + second.y) / 2.),
        point(px(700.), first.y),
        point(first.x, second.y + px(200.)),
    ] {
        drag(from, first, cx);
        assert_eq!(selected(cx), "", "from {from:?} up");
        drag(from, second, cx);
        assert_eq!(selected(cx), "", "from {from:?} down");
    }
}

#[gpui::test]
fn code_keeps_its_indentation(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[BODY], cx);
    let second = "first line\n".len();
    let end = second + "    second line".len();
    drag(at(&bodies[0], CODE, second), at(&bodies[0], CODE, end), cx);
    assert_eq!(selected(cx), "    second line");
}

// A code block of five lines, one of them empty (docs/0087 §7).
const LINES: &str = "```\nfn a() {\n\n    b é;\n}\nlast\n```";
const THIRD: usize = "fn a() {\n\n".len();

#[gpui::test]
fn a_code_block_reports_one_run_per_line(cx: &mut TestAppContext) {
    let (bodies, _) = open(&[LINES], cx);
    let state = bodies[0].state.borrow();
    assert_eq!(state.leaves.len(), 1);
    assert_eq!(state.layouts[0].as_ref().expect("laid out").run_count(), 5);
}

#[gpui::test]
fn a_drag_across_code_lines_copies_them_as_written(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[LINES], cx);
    let body = &bodies[0];
    let from = at(body, 0, "fn ".len());
    let to = at(body, 0, THIRD + "    b".len());
    drag(from, to, cx);
    assert_eq!(selected(cx), "a() {\n\n    b");
    // One range of the leaf, newlines included.
    assert_eq!(body.state.borrow().ranges[0], Some(3..THIRD + 5));
    drag(to, from, cx);
    assert_eq!(selected(cx), "a() {\n\n    b");
}

#[gpui::test]
fn a_newline_is_taken_by_where_the_drag_passes_its_line_end(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[LINES], cx);
    let body = &bodies[0];
    let end = at(body, 0, "fn a() {".len());
    let to = at(body, 0, THIRD + "    b".len());
    // From just past the first line's end, its newline is still ahead; from
    // well past it, it is behind.
    drag(end, to, cx);
    assert_eq!(selected(cx), "\n\n    b");
    drag(point(end.x + px(300.), end.y), to, cx);
    assert_eq!(
        body.state.borrow().ranges[0],
        Some("fn a() {\n".len()..THIRD + 5)
    );
    // Down to well past the third line's end takes its newline too, which a
    // copy then drops.
    drag(at(body, 0, THIRD), point(end.x + px(300.), to.y), cx);
    assert_eq!(
        body.state.borrow().ranges[0],
        Some(THIRD..THIRD + "    b é;\n".len())
    );
    assert_eq!(selected(cx), "    b é;");
}

#[gpui::test]
fn a_drag_inside_one_code_line_stays_in_it(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[LINES], cx);
    let body = &bodies[0];
    let b = THIRD + "    ".len();
    drag(at(body, 0, b), at(body, 0, b + "b é".len()), cx);
    assert_eq!(selected(cx), "b é");
    assert_eq!(body.state.borrow().ranges[0], Some(b..b + "b é".len()));
    // Three clicks take the line, no newline with it.
    press(at(body, 0, b), 3, false, cx);
    assert_eq!(selected(cx), "    b é;");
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
    let opened = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| dashboard_core::url_opener::recorder(cx).and_then(|r| r.last()))
    };
    drag(at(body, LINKED, 6), at(body, LINKED, 10), cx);
    assert_eq!(opened(cx), None, "a drag inside the link selects");
    assert_eq!(selected(cx), "delt");

    press(at(body, LINKED, 8), 1, true, cx);
    assert_eq!(opened(cx), None, "shift-click extends");

    // Elsewhere first: a press on the selection's own spot starts over.
    press(at(body, ALPHA, 0), 1, false, cx);
    press(at(body, LINKED, 8), 1, false, cx);
    assert_eq!(opened(cx).as_deref(), Some("https://example.com/d"));
    assert_eq!(cx.opened_url(), None, "the host browser is never asked");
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
    cx.update(|window, cx| bodies[0].select_all(window, cx));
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

actions!(body_tests, [OuterEscape]);

#[gpui::test]
fn escape_drops_the_selection_and_otherwise_goes_on_up(cx: &mut TestAppContext) {
    let outer = Rc::new(Cell::new(0));
    let heard = outer.clone();
    cx.update(|cx| {
        // Bound first: a binding with no context ranks with the deepest,
        // and among those the later one is tried first.
        cx.bind_keys([KeyBinding::new("escape", OuterEscape, None)]);
        bind_keys(cx);
        cx.on_action(move |_: &OuterEscape, _| heard.set(heard.get() + 1));
    });
    let (bodies, cx) = open(&["some text"], cx);
    let body = &bodies[0];

    drag(at(body, 0, 0), at(body, 0, 4), cx);
    cx.simulate_keystrokes("escape");
    draw(cx);
    assert_eq!(selected(cx), "");
    assert_eq!(outer.get(), 0, "spent on the selection");
    cx.simulate_keystrokes("escape");
    assert_eq!(outer.get(), 1);

    // A plain click leaves a selection with no text in it.
    press(at(body, 0, 2), 1, false, cx);
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    assert_eq!(outer.get(), 2);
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
    let (view, cx) = cx.add_window_view(|_, cx| {
        let owner = cx.entity_id();
        Raw(BodySelection::new(&[], owner, None, cx))
    });
    let selection = view.read_with(cx, |view, _| view.0.clone());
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
            .child(render_raw("**raw** body", "raw", Some(&self.0)))
    }
}

#[gpui::test]
fn a_re_render_does_not_plan_again(cx: &mut TestAppContext) {
    let (bodies, cx) = open(&[BODY], cx);
    let body = &bodies[0];
    // A drag re-renders the view on every move.
    drag(at(body, ALPHA, 0), at(body, ALPHA, 5), cx);
    assert!(Rc::ptr_eq(&body.state.borrow().leaves, &body.leaves));
}
