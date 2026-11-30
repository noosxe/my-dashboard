//! One test per row of docs/0087 §5, then partial selections and cells.

use gpui::{point, px, size};

use super::*;
use crate::markdown::{parse_markdown_in_repo, selection::plan::plan};

fn leaves(body: &str) -> Vec<Leaf> {
    plan(&parse_markdown_in_repo(body, Some("acme/one")))
}

fn all(body: &str) -> String {
    compose_all(&leaves(body))
}

/// A selection from the first occurrence of `from` to the end of the first
/// following occurrence of `to`, across leaves in reading order.
fn between(body: &str, from: &str, to: &str) -> String {
    let leaves = leaves(body);
    let (first, start) = leaves
        .iter()
        .enumerate()
        .find_map(|(ix, l)| l.text.find(from).map(|at| (ix, at)))
        .expect("start text");
    let (last, end) = leaves
        .iter()
        .enumerate()
        .skip(first)
        .find_map(|(ix, l)| l.text.find(to).map(|at| (ix, at + to.len())))
        .expect("end text");
    let ranges: Vec<_> = leaves
        .iter()
        .enumerate()
        .map(|(ix, l)| {
            (first..=last).contains(&ix).then(|| {
                let from = if ix == first { start } else { 0 };
                let to = if ix == last { end } else { l.text.len() };
                from..to
            })
        })
        .collect();
    compose(&leaves, &ranges)
}

#[test]
fn paragraphs_and_headings_keep_their_text() {
    assert_eq!(all("# Title\n\nbody\n\n### Sub"), "Title\n\nbody\n\nSub");
}

#[test]
fn soft_break_is_a_space_and_hard_break_a_newline() {
    assert_eq!(all("one\ntwo  \nthree"), "one two\nthree");
}

#[test]
fn emphasis_strike_and_inline_code_lose_their_delimiters() {
    assert_eq!(all("**bold** *em* ~~gone~~ `code`"), "bold em gone code");
}

#[test]
fn links_autolinks_and_cross_references_copy_as_shown() {
    assert_eq!(
        all("[docs](https://example.com/d) <https://example.com/a> #12 acme/two#3 @octocat"),
        "docs https://example.com/a #12 acme/two#3 @octocat"
    );
}

#[test]
fn images_copy_their_alt_text() {
    assert_eq!(
        all("see ![a chart](https://example.com/c.png)"),
        "see a chart"
    );
}

#[test]
fn list_items_are_prefixed_and_one_line_apart() {
    assert_eq!(all("- a\n- b"), "- a\n- b");
    assert_eq!(all("3. c\n4. d"), "3. c\n4. d");
    // A loose list reads the same.
    assert_eq!(all("- a\n\n- b"), "- a\n- b");
}

#[test]
fn nested_lists_indent_two_spaces_per_level() {
    assert_eq!(
        all("- a\n  - b\n    1. c\n- d"),
        "- a\n  - b\n    1. c\n- d"
    );
}

#[test]
fn an_item_opening_with_a_list_shares_its_line() {
    assert_eq!(all("- - x\n  - y"), "- - x\n  - y");
}

#[test]
fn blocks_inside_an_item_are_a_blank_line_apart() {
    assert_eq!(all("- a\n\n  more\n- b"), "- a\n\nmore\n- b");
}

#[test]
fn task_items_carry_their_box() {
    assert_eq!(all("- [x] done\n- [ ] todo"), "- [x] done\n- [ ] todo");
    assert_eq!(all("1. [x] done"), "1. [x] done");
}

#[test]
fn code_blocks_copy_exactly_without_fences() {
    let body = "```rust\n    if a {\n\n\tb();\n    }\n```";
    assert_eq!(all(body), "    if a {\n\n\tb();\n    }");
}

#[test]
fn suggestions_copy_like_code() {
    assert_eq!(all("```suggestion\n  fixed()\n```"), "  fixed()");
}

#[test]
fn a_partial_code_selection_keeps_leading_space_and_drops_trailing_newlines() {
    let leaves = leaves("```\na\n    b\nc\n```");
    // From the indentation of the second line to just past its newline.
    assert_eq!(compose(&leaves, &[Some(2..8)]), "    b");
}

#[test]
fn quotes_carry_no_marker() {
    assert_eq!(all("> one\n>\n> two"), "one\n\ntwo");
}

#[test]
fn alerts_put_their_label_on_its_own_line() {
    assert_eq!(all("> [!WARNING]\n> careful"), "Warning\ncareful");
    assert_eq!(all("> [!CAUTION]\n> - a"), "Caution\n- a");
    // The label that is shown, whatever the tag.
    assert_eq!(all("above\n\n> [!TIP]\n> t"), "above\n\nNote\nt");
}

#[test]
fn tables_join_cells_with_tabs_and_rows_with_newlines() {
    assert_eq!(
        all("before\n\n|a|b|\n|-|-|\n|c|d|\n|e|f|\n\nafter"),
        "before\n\na\tb\nc\td\ne\tf\n\nafter"
    );
}

#[test]
fn rules_copy_nothing() {
    assert_eq!(all("above\n\n---\n\nbelow"), "above\n\nbelow");
}

#[test]
fn lists_are_a_blank_line_from_other_blocks() {
    assert_eq!(all("p\n\n- a\n- b\n\nq"), "p\n\n- a\n- b\n\nq");
}

#[test]
fn partial_selection_at_both_ends() {
    assert_eq!(
        between("alpha beta\n\ngamma delta", "beta", "gamma"),
        "beta\n\ngamma"
    );
}

#[test]
fn a_prefix_needs_the_items_first_character() {
    let body = "- first\n- second";
    assert_eq!(between(body, "rst", "second"), "rst\n- second");
    assert_eq!(between(body, "first", "sec"), "- first\n- sec");
}

#[test]
fn multi_byte_text_slices_on_its_ranges() {
    assert_eq!(
        between("naïve — 日本語 🎉\n\nend", "— 日本", "end"),
        "— 日本語 🎉\n\nend"
    );
    // A range off a character boundary copies nothing, and does not panic.
    assert_eq!(compose(&leaves("é"), &[Some(0..1)]), "");
}

#[test]
fn unselected_and_empty_ranges_contribute_nothing() {
    let leaves = leaves("- a\n- b\n- c");
    assert_eq!(compose(&leaves, &[None, Some(0..0), Some(0..1)]), "- c");
    assert_eq!(compose(&leaves, &[None, None, None]), "");
}

#[test]
fn a_selected_newline_is_not_doubled_by_the_separator() {
    let leaves = leaves("```\na\n\nb\n```\n\nafter");
    // The code selection ends on its blank line.
    assert_eq!(compose(&leaves, &[Some(0..3), Some(0..5)]), "a\n\nafter");
}

#[test]
fn bodies_are_a_blank_line_apart_and_the_end_is_trimmed() {
    let first = participant_text(all("    code first"));
    let second = participant_text(all("- a"));
    // The window joins participants with one newline.
    let selected = [first, second].join("\n");
    assert_eq!(clipboard_text(selected), "code first\n\n- a");
    // Indentation of a first selected line survives.
    assert_eq!(clipboard_text("    x\n".into()), "    x");
    assert_eq!(participant_text(String::new()), "");
}

#[test]
fn a_drag_inside_one_cell_selects_only_that_cell() {
    let leaves = leaves("|a|b|\n|-|-|\n|left|right|");
    let cell = |ix: usize, x: f32, y: f32| {
        (
            leaves[ix].cell.expect("cell"),
            Bounds::new(point(px(x), px(y)), size(px(100.), px(40.))),
        )
    };
    let cells = [
        cell(0, 0., 0.),
        cell(1, 100., 0.),
        cell(2, 0., 40.),
        cell(3, 100., 40.),
    ];

    // Both ends in the lower left cell, the second on a wrapped row.
    let held = cell_of_both(cells, point(px(60.), px(45.)), point(px(10.), px(70.)));
    assert_eq!(held, leaves[2].cell);
    let mut ranges = vec![None, None, Some(1..4), Some(0..3)];
    clamp_to_cell(&leaves, &mut ranges, held.expect("held"));
    assert_eq!(compose(&leaves, &ranges), "eft");

    // Ends in two cells: no clamp, reading order.
    let across = cell_of_both(cells, point(px(60.), px(45.)), point(px(110.), px(45.)));
    assert_eq!(across, None);
}
