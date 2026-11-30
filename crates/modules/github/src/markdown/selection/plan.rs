//! The leaf plan of a body (docs/0087 D1): one [`Leaf`] per text node, in
//! reading order, each carrying what it adds to a copy besides its own text.

use gpui::SharedString;

use crate::markdown::{Alert, Block, ListItem, Run};

/// What goes between a leaf and the selected text before it (docs/0087 §5).
/// Ignored on the first selected leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Separator {
    /// Between blocks.
    Blank,
    /// Between list items, between table rows, after an alert label.
    Newline,
    /// Between the cells of a table row.
    Tab,
}

/// A table cell, unique within one body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CellId {
    pub table: usize,
    /// The head is row 0.
    pub row: usize,
    pub column: usize,
}

/// One selectable text node.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Leaf {
    /// Exactly the text the node draws.
    pub text: SharedString,
    pub separator: Separator,
    /// List or task markers, copied only with the item's first character.
    /// Empty for every other leaf.
    pub prefix: String,
    pub cell: Option<CellId>,
}

/// The label an alert shows above its text.
pub(crate) fn alert_label(alert: Alert) -> &'static str {
    match alert {
        Alert::Warning => "Warning",
        Alert::Caution => "Caution",
        Alert::Note | Alert::Tip | Alert::Important => "Note",
    }
}

/// The leaves of a body, in the order the renderer draws them. Rules have
/// no text and produce none.
pub(crate) fn plan(blocks: &[Block]) -> Vec<Leaf> {
    let mut planner = Planner::default();
    planner.blocks(blocks);
    planner.leaves
}

#[derive(Default)]
struct Planner {
    leaves: Vec<Leaf>,
    /// Overrides [`Separator::Blank`] for the next leaf.
    separator: Option<Separator>,
    /// Markers waiting for the next leaf.
    prefix: String,
    list_depth: usize,
    tables: usize,
}

impl Planner {
    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Paragraph(runs) | Block::Heading { runs, .. } => {
                self.leaf(run_text(runs), None);
            }
            Block::Code { code, .. } => self.leaf(code.clone().into(), None),
            Block::Quote { alert, blocks } => {
                if let Some(alert) = alert {
                    self.leaf(alert_label(*alert).into(), None);
                    self.separator = Some(Separator::Newline);
                }
                self.blocks(blocks);
            }
            Block::List {
                ordered,
                start,
                items,
            } => self.list(*ordered, *start, items),
            Block::Table { head, rows } => self.table(head, rows),
            Block::Rule => {}
        }
    }

    fn list(&mut self, ordered: bool, start: u64, items: &[ListItem]) {
        for (ix, item) in items.iter().enumerate() {
            let before = (self.leaves.len(), self.separator, self.prefix.len());
            // The first item of an outermost list starts a block; every
            // other item sits one line below the text before it.
            if self.list_depth > 0 || ix > 0 {
                self.separator = Some(Separator::Newline);
            }
            // An item that opens with a list shares that list's first line,
            // so only the outer marker is indented.
            if self.prefix.is_empty() {
                self.prefix = "  ".repeat(self.list_depth);
            }
            if ordered {
                self.prefix
                    .push_str(&format!("{}. ", start.saturating_add(ix as u64)));
            } else {
                self.prefix.push_str("- ");
            }
            match item.task {
                Some(true) => self.prefix.push_str("[x] "),
                Some(false) => self.prefix.push_str("[ ] "),
                None => {}
            }

            self.list_depth += 1;
            self.blocks(&item.blocks);
            self.list_depth -= 1;

            // An item without text leaves nothing behind for the next leaf.
            let (leaves, separator, prefix) = before;
            if self.leaves.len() == leaves {
                self.separator = separator;
                self.prefix.truncate(prefix);
            }
        }
    }

    fn table(&mut self, head: &[Vec<Run>], rows: &[Vec<Vec<Run>>]) {
        let table = self.tables;
        self.tables += 1;
        let first = self.leaves.len();
        let all = std::iter::once(head).chain(rows.iter().map(Vec::as_slice));
        for (row, cells) in all.enumerate() {
            for (column, runs) in cells.iter().enumerate() {
                // The table's first cell keeps the separator of a block.
                if self.leaves.len() > first {
                    self.separator = Some(if column == 0 {
                        Separator::Newline
                    } else {
                        Separator::Tab
                    });
                }
                let cell = CellId { table, row, column };
                self.leaf(run_text(runs), Some(cell));
            }
        }
    }

    fn leaf(&mut self, text: SharedString, cell: Option<CellId>) {
        self.leaves.push(Leaf {
            text,
            separator: self.separator.take().unwrap_or(Separator::Blank),
            prefix: std::mem::take(&mut self.prefix),
            cell,
        });
    }
}

/// The text one paragraph, heading or cell draws.
fn run_text(runs: &[Run]) -> SharedString {
    runs.iter()
        .map(|run| run.text.as_str())
        .collect::<String>()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse_markdown_in_repo;

    fn planned(body: &str) -> Vec<Leaf> {
        plan(&parse_markdown_in_repo(body, None))
    }

    fn texts(body: &str) -> Vec<String> {
        planned(body).iter().map(|l| l.text.to_string()).collect()
    }

    #[test]
    fn leaves_follow_reading_order() {
        assert_eq!(
            texts(
                "# h\n\np\n\n> [!TIP]\n> q\n\n- a\n  - b\n\n|c|d|\n|-|-|\n|e|f|\n\n---\n\n```\ng\n```"
            ),
            ["h", "p", "Note", "q", "a", "b", "c", "d", "e", "f", "g"]
        );
    }

    #[test]
    fn table_cells_are_numbered_per_table() {
        let cells: Vec<_> = planned("|a|b|\n|-|-|\n|c|d|\n\n|e|\n|-|")
            .iter()
            .map(|l| l.cell.map(|c| (c.table, c.row, c.column)))
            .collect();
        assert_eq!(
            cells,
            [
                Some((0, 0, 0)),
                Some((0, 0, 1)),
                Some((0, 1, 0)),
                Some((0, 1, 1)),
                Some((1, 0, 0)),
            ]
        );
    }

    #[test]
    fn an_item_without_text_hands_nothing_on() {
        let leaves = planned("-\n\ntail");
        assert_eq!(leaves.len(), 1);
        assert_eq!(leaves[0].prefix, "");
        assert_eq!(leaves[0].separator, Separator::Blank);
    }
}
