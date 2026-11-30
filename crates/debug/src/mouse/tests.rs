use gpui::{MouseButton, OperatingSystem, PlatformInput};

use super::*;
use crate::protocol::{InputEvent, SyntheticInput};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// What the app makes of the event the CLI sends for these arguments.
fn input(action: MouseAction, list: &[&str]) -> PlatformInput {
    let (flags, _) = split_flags(action, &args(list)).expect("flags");
    let wire = event(action, 1., 2., 0., &flags);
    let parsed: InputEvent = serde_json::from_value(wire).expect("wire event");
    match parsed.to_synthetic_input(OperatingSystem::Linux) {
        Ok(SyntheticInput::Event(input)) => input,
        other => panic!("not a pointer event: {other:?}"),
    }
}

#[test]
fn a_held_move_carries_the_left_button() {
    let PlatformInput::MouseMove(held) = input(MouseAction::Move, &["--held"]) else {
        panic!("a move");
    };
    assert_eq!(held.pressed_button, Some(MouseButton::Left));
    let PlatformInput::MouseMove(free) = input(MouseAction::Move, &[]) else {
        panic!("a move");
    };
    assert_eq!(free.pressed_button, None);
}

#[test]
fn clicks_and_modifiers_reach_the_press() {
    let list = ["--clicks=3", "--modifiers=shift,ctrl"];
    let PlatformInput::MouseDown(down) = input(MouseAction::Down, &list) else {
        panic!("a press");
    };
    assert_eq!(down.click_count, 3);
    assert!(down.modifiers.shift && down.modifiers.control && !down.modifiers.alt);
    let PlatformInput::MouseUp(up) = input(MouseAction::Up, &list) else {
        panic!("a release");
    };
    assert_eq!(up.click_count, 3);
}

#[test]
fn flags_that_do_not_fit_the_action_are_refused() {
    for (action, flag) in [
        (MouseAction::Down, "--held"),
        (MouseAction::Move, "--clicks=2"),
        (MouseAction::Down, "--clicks=0"),
        (MouseAction::Down, "--modifiers=hyper"),
    ] {
        assert!(split_flags(action, &args(&[flag])).is_err(), "{flag}");
    }
    let (_, rest) = split_flags(MouseAction::Move, &args(&["1", "--held", "2"])).expect("flags");
    assert_eq!(rest, args(&["1", "2"]));
}
