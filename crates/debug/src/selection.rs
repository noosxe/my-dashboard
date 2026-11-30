//! `window.selected_text` (docs/0010 D13): what the window's text selection
//! holds, and the `assert-selected` expectation over it.

use gpui::App;
use gpui_base::TextSelection;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::jobs::resolve_window;
use crate::protocol::{RpcError, error_code};

#[derive(Debug, Deserialize)]
pub(crate) struct SelectedTextParams {
    pub window: Option<u64>,
}

/// The window's selected text as the last drawn frame has it, untrimmed;
/// empty with nothing selected. Text inputs keep their own selection and do
/// not show here.
pub(crate) fn selected_text(app: &mut App, params: SelectedTextParams) -> Result<Value, RpcError> {
    resolve_window(app, params.window)?
        .update(
            app,
            |_, window, cx| json!({"text": TextSelection::selected_text(window, cx)}),
        )
        .map_err(|err| RpcError::new(error_code::INTERNAL, err.to_string()))
}

/// The argument of `assert-selected`: `--none`, or the exact text, with
/// `\n`, `\t` and `\\` written out so that it fits one script line.
pub fn parse_expected(args: &[String]) -> Result<Option<String>, String> {
    let [arg] = args else {
        return Err("assert-selected needs exactly one <text> (quote spaces) or --none".into());
    };
    if arg == "--none" {
        return Ok(None);
    }
    let mut text = String::new();
    let mut chars = arg.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('\\') => text.push('\\'),
            other => return Err(format!("unknown escape \\{}", other.unwrap_or(' '))),
        }
    }
    Ok(Some(text))
}

/// Whether the selected text is what was expected, exactly.
pub fn check(selected: &str, expected: Option<&str>) -> Result<String, String> {
    let expected = expected.unwrap_or_default();
    if selected == expected {
        Ok(format!(" selected {selected:?}"))
    } else {
        Err(format!(
            "selected text is {selected:?}, expected {expected:?}"
        ))
    }
}

#[cfg(test)]
mod tests;
