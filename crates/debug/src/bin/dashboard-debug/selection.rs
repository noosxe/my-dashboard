//! The `selected-text` and `assert-selected` verbs (docs/0010 D13).

use serde_json::{Value, json};

use crate::{Conn, report};

/// The window's selected text, as the app answers it.
pub(crate) fn fetch(conn: &mut Conn, window: &Option<u64>) -> Result<String, i32> {
    let mut params = json!({});
    if let Some(window) = window {
        params["window"] = json!(window);
    }
    let response = conn.call("window.selected_text", params)?;
    match response["result"]["text"].as_str() {
        Some(text) => Ok(text.to_string()),
        None => Err(report(&response)),
    }
}

/// `selected-text`: one line, the text as a JSON string.
pub(crate) fn print(conn: &mut Conn, window: &Option<u64>) -> i32 {
    match fetch(conn, window) {
        Ok(text) => {
            println!("{}", Value::String(text));
            0
        }
        Err(code) => code,
    }
}

/// `assert-selected`: the receipt line, or what is selected instead.
pub(crate) fn assert(conn: &mut Conn, expected: Option<&str>) -> Result<String, String> {
    let text =
        fetch(conn, &None).map_err(|code| format!("window.selected_text failed (exit {code})"))?;
    dashboard_debug::selection::check(&text, expected)
}
