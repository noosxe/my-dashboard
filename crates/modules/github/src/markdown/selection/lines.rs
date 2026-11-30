//! Where a leaf's text was laid out: one layout, or one per source line
//! (docs/0087 §7). Upstream walks every character of a run holding an end of
//! the selection, scanning the layout's lines for each, so a code block laid
//! out as one text costs characters times lines on every frame of a drag.
//! One run per line walks only the two lines the selection ends on.
//!
//! Everything outside speaks in byte offsets of the whole leaf.

use std::{ops::Range, rc::Rc};

use gpui::{Bounds, Half, Pixels, Point, SharedString, StyledText, TextLayout};
use gpui_base::TextSelectionRun;

/// One separately laid-out piece of a leaf's text.
#[derive(Clone)]
pub(super) struct Line {
    /// Where its text starts within the leaf's.
    start: usize,
    /// Its text, without the newline that ends it.
    text: SharedString,
    layout: TextLayout,
}

impl Line {
    /// The whole of a leaf laid out as one text.
    pub(super) fn whole(text: SharedString, layout: TextLayout) -> Rc<[Line]> {
        Rc::new([Line {
            start: 0,
            text,
            layout,
        }])
    }

    /// One text per line of `text`, to be stacked in order, and the lines
    /// they report as. The lines are cut as gpui cuts them within one text,
    /// so the stack lays out like it.
    pub(super) fn stack(text: &str) -> (Vec<StyledText>, Rc<[Line]>) {
        let (texts, lines): (Vec<StyledText>, Vec<Line>) = split(text)
            .map(|(start, line)| {
                let text = SharedString::from(line.to_string());
                let styled = StyledText::new(text.clone());
                let layout = styled.layout().clone();
                let line = Line {
                    start,
                    text,
                    layout,
                };
                (styled, line)
            })
            .unzip();
        (texts, lines.into())
    }
}

/// The lines of one leaf, as laid out in the frame being drawn.
#[derive(Clone)]
pub(super) struct LeafLayout {
    /// At least one, in order.
    lines: Rc<[Line]>,
    /// The leaf's own, around all of them.
    bounds: Bounds<Pixels>,
}

impl LeafLayout {
    pub(super) fn new(lines: Rc<[Line]>, bounds: Bounds<Pixels>) -> Self {
        Self { lines, bounds }
    }

    pub(super) fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    pub(super) fn line_height(&self) -> Pixels {
        self.lines[0].layout.line_height()
    }

    /// As [`TextLayout::position_for_index`] on the whole text: the offset
    /// of a newline is the end of the line it ends.
    pub(super) fn position_for_index(&self, index: usize) -> Option<Point<Pixels>> {
        let after = self.lines.partition_point(|line| line.start <= index);
        let line = &self.lines[after.checked_sub(1)?];
        line.layout.position_for_index(index - line.start)
    }

    /// The runs to report to the window's selection, one per line.
    pub(super) fn runs(&self) -> impl Iterator<Item = TextSelectionRun> {
        self.lines.iter().map(|line| {
            let layout = line.layout.clone();
            let bounds = layout.bounds();
            TextSelectionRun::new(line.text.clone(), layout, bounds)
        })
    }

    /// How many runs [`Self::runs`] gives.
    pub(super) fn run_count(&self) -> usize {
        self.lines.len()
    }

    /// The selected bytes of the leaf, from the selected bytes of each of
    /// its runs and the window points the selection runs between. The
    /// newlines belong to no run and are judged here.
    pub(super) fn selected(
        &self,
        ranges: &[Option<Range<usize>>],
        anchor: Point<Pixels>,
        cursor: Point<Pixels>,
    ) -> Option<Range<usize>> {
        let newlines = self.lines.len() - 1;
        let line_height = self.line_height();
        let parts = self.lines.iter().zip(ranges).enumerate();
        join(parts.map(|(ix, (line, range))| {
            let end = line.text.len();
            let text = range
                .as_ref()
                .map(|range| line.start + range.start..line.start + range.end);
            let newline = (ix < newlines)
                .then(|| line.layout.position_for_index(end))
                .flatten()
                .filter(|at| newline_in_band(*at, anchor, cursor, line_height))
                .map(|_| line.start + end..line.start + end + 1);
            [text, newline]
        }))
    }
}

/// The lines of `text` with where each starts.
fn split(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split('\n').scan(0, |next, line| {
        let start = *next;
        *next += line.len() + 1;
        Some((start, line))
    })
}

/// One range from the first selected byte to the last, as upstream makes of
/// the characters of a single run. `parts` come in ascending order.
fn join(parts: impl Iterator<Item = [Option<Range<usize>>; 2]>) -> Option<Range<usize>> {
    parts
        .flatten()
        .flatten()
        .filter(|range| !range.is_empty())
        .reduce(|all, range| all.start..range.end)
}

/// Whether the selection takes the newline drawn at `at`, by the test
/// upstream puts every character to (`point_in_selection_band`, private
/// there), a newline being half a line wide.
fn newline_in_band(
    at: Point<Pixels>,
    anchor: Point<Pixels>,
    cursor: Point<Pixels>,
    line_height: Pixels,
) -> bool {
    let on_row = |point: Point<Pixels>| point.y >= at.y && point.y < at.y + line_height;
    let x = at.x + line_height.half().half();
    if at.y + line_height <= anchor.y.min(cursor.y) || at.y > anchor.y.max(cursor.y) {
        return false;
    }
    if on_row(anchor) && on_row(cursor) {
        return x >= anchor.x.min(cursor.x) && x <= anchor.x.max(cursor.x);
    }
    let (top, bottom) = if anchor.y < cursor.y {
        (anchor, cursor)
    } else {
        (cursor, anchor)
    };
    if on_row(top) {
        x >= top.x
    } else if on_row(bottom) {
        x <= bottom.x
    } else {
        true
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px};

    use super::*;

    #[test]
    fn lines_keep_their_offsets_and_empty_ones() {
        let lines: Vec<_> = split("a\n\n  é\r\n").collect();
        assert_eq!(lines, [(0, "a"), (2, ""), (3, "  é\r"), (9, "")]);
        assert_eq!(split("").collect::<Vec<_>>(), [(0, "")]);
    }

    #[test]
    fn parts_join_from_the_first_selected_byte_to_the_last() {
        // An empty line between two selected newlines, then half a line.
        let parts = [
            [Some(2..4), Some(4..5)],
            [None, Some(5..6)],
            [Some(6..8), None],
        ];
        assert_eq!(join(parts.into_iter()), Some(2..8));
        assert_eq!(join([[None, Some(3..4)]].into_iter()), Some(3..4));
        assert_eq!(join([[None, None]].into_iter()), None);
        assert_eq!(join([[Some(1..1), None]].into_iter()), None);
    }

    #[test]
    fn a_newline_is_selected_like_a_character_half_a_line_wide() {
        let line = px(20.);
        let at = point(px(100.), px(40.));
        let band = |from: (f32, f32), to: (f32, f32)| {
            newline_in_band(
                at,
                point(px(from.0), px(from.1)),
                point(px(to.0), px(to.1)),
                line,
            )
        };
        // Both ends on its row: its middle, at 105, has to lie between.
        assert!(band((0., 50.), (106., 50.)));
        assert!(!band((0., 50.), (104., 50.)));
        // Starting on its row and going down.
        assert!(band((104., 50.), (0., 90.)));
        assert!(!band((106., 50.), (0., 90.)));
        // Ending on its row, from above.
        assert!(band((0., 10.), (106., 50.)));
        assert!(!band((0., 10.), (104., 50.)));
        // Strictly inside, and wholly outside.
        assert!(band((0., 10.), (0., 90.)));
        assert!(!band((0., 70.), (200., 90.)));
        assert!(!band((0., 0.), (200., 30.)));
    }
}
