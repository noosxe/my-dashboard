//! The `mouse` verb's flags and wire events (docs/0010 D9), shared by the
//! CLI and `run` scripts.

use serde_json::{Value, json};

use crate::cli::MouseAction;
use crate::protocol::Modifier;

/// What a pointer step carries beyond its coordinates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MouseFlags {
    /// `--held`: a move with the left button down, which is a drag. A move
    /// without it ends a selection drag.
    pub held: bool,
    /// `--clicks=N`: the click count of a press or release.
    pub clicks: Option<u32>,
    /// `--modifiers=shift,cmd`, in wire names.
    pub modifiers: Vec<String>,
}

/// Takes the mouse flags out of the arguments after the action; whatever
/// else is there comes back in order.
pub fn split_flags(
    action: MouseAction,
    args: &[String],
) -> Result<(MouseFlags, Vec<String>), String> {
    let mut flags = MouseFlags::default();
    let mut rest = Vec::new();
    for arg in args {
        if arg == "--held" {
            if action != MouseAction::Move {
                return Err("--held goes with mouse move".into());
            }
            flags.held = true;
        } else if let Some(value) = arg.strip_prefix("--clicks=") {
            if !matches!(action, MouseAction::Down | MouseAction::Up) {
                return Err("--clicks goes with mouse down|up".into());
            }
            let count = value.parse().ok().filter(|count| *count > 0);
            flags.clicks = Some(count.ok_or_else(|| format!("bad --clicks {value:?}"))?);
        } else if let Some(value) = arg.strip_prefix("--modifiers=") {
            for name in value.split(',') {
                serde_json::from_value::<Modifier>(json!(name))
                    .map_err(|_| format!("unknown modifier {name:?} (ctrl|alt|shift|cmd|fn)"))?;
                flags.modifiers.push(name.to_string());
            }
        } else {
            rest.push(arg.clone());
        }
    }
    Ok((flags, rest))
}

/// The `input.dispatch` event of one pointer step. Unset flags are left off
/// the wire, where they default.
pub fn event(action: MouseAction, x: f32, y: f32, dy: f32, flags: &MouseFlags) -> Value {
    let kind = match action {
        MouseAction::Move => "mouse_move",
        MouseAction::Down => "mouse_down",
        MouseAction::Up => "mouse_up",
        MouseAction::Scroll => "scroll_wheel",
    };
    let mut event = json!({"type": kind, "x": x, "y": y});
    if action == MouseAction::Scroll {
        event["dx"] = json!(0.0);
        event["dy"] = json!(dy);
    }
    if flags.held {
        event["pressed_button"] = json!("left");
    }
    if let Some(clicks) = flags.clicks {
        event["click_count"] = json!(clicks);
    }
    if !flags.modifiers.is_empty() {
        event["modifiers"] = json!(flags.modifiers);
    }
    event
}

#[cfg(test)]
mod tests;
