//! A game pad as a wireless remote control, so that nobody has to touch the computer or
//! walk up to it while a piano is being tuned.

use crate::{
    state::{Intent, Screen, State},
    view::{close_topmost, go_on, toggle_far},
};
use eframe::egui::{Event, FocusDirection, Key, Modifiers, Popup, Ui};
use std::sync::mpsc::{Receiver, channel};

/// Named as on an Xbox pad. The sticks are left out on purpose: they drift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Whether any pad is connected now.
    Connected(bool),
    Pressed(Button),
}

/// Waits for the pad on a thread of its own. `wake` is called after every signal.
pub fn listen(wake: impl Fn() + Send + 'static) -> Receiver<Signal> {
    let (signals, received) = channel();
    let send = move |signal| {
        let heard = signals.send(signal).is_ok();
        wake();
        heard
    };
    // Without a pad, or without the thread, the keyboard and the mouse still work.
    let _ = std::thread::Builder::new().name("pad".into()).spawn(move || device::run(send));
    received
}

#[cfg(windows)]
mod device {
    use super::{Button, Signal};
    use gilrs::{EventType, Gilrs};

    /// Returns when `send` says that nobody listens any more.
    pub fn run(send: impl Fn(Signal) -> bool) {
        let Ok(mut pads) = Gilrs::new() else { return };
        let mut connected = false;
        loop {
            let event = pads.next_event_blocking(None);
            let now = pads.gamepads().next().is_some();
            if now != connected && !send(Signal::Connected(now)) {
                return;
            }
            connected = now;
            if let Some(EventType::ButtonPressed(button, _)) = event.map(|e| e.event)
                && let Some(button) = named(button)
                && !send(Signal::Pressed(button))
            {
                return;
            }
        }
    }

    fn named(button: gilrs::Button) -> Option<Button> {
        Some(match button {
            gilrs::Button::DPadUp => Button::Up,
            gilrs::Button::DPadDown => Button::Down,
            gilrs::Button::DPadLeft => Button::Left,
            gilrs::Button::DPadRight => Button::Right,
            gilrs::Button::South => Button::A,
            gilrs::Button::East => Button::B,
            gilrs::Button::West => Button::X,
            gilrs::Button::North => Button::Y,
            gilrs::Button::Start => Button::Menu,
            _ => return None,
        })
    }
}

/// The program is made for Windows; WSL does not see pads at all.
#[cfg(not(windows))]
mod device {
    pub fn run(_: impl Fn(super::Signal) -> bool) {}
}

/// Carries out the oldest press that still waits. One per frame, because what a button
/// means depends on what the one before it has changed.
pub fn act(ui: &Ui, state: &mut State, intents: &mut Vec<Intent>) {
    if state.pad.is_empty() {
        return;
    }
    let button = state.pad.remove(0);
    ui.ctx().request_repaint();
    match state.screen {
        Screen::Profile
        | Screen::Summary
        | Screen::Checklist
        | Screen::Outcome
        | Screen::Microphone => {
            on_form(ui, button, intents);
        }
        _ if state.tutorial.is_some() => match button {
            Button::A | Button::Right => press(ui, Key::ArrowRight),
            Button::Left => press(ui, Key::ArrowLeft),
            Button::B => close_topmost(state),
            _ => {}
        },
        Screen::Meter | Screen::Guide => on_meter(button, state, intents),
        Screen::Tune => on_tuning(button, state, intents),
    }
}

fn press(ui: &Ui, key: Key) {
    let event = Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    ui.input_mut(|i| i.events.push(event));
}

/// Presses of an arrow that change a number by one: every number field here moves by 0.1.
const STEP: usize = 10;

/// Up and down walk over the fields, left and right change a number.
fn on_form(ui: &Ui, button: Button, intents: &mut Vec<Intent>) {
    let walk = |direction| ui.memory_mut(|m| m.move_focus(direction));
    match button {
        Button::Up => walk(FocusDirection::Previous),
        Button::Down => walk(FocusDirection::Next),
        Button::Left => (0..STEP).for_each(|_| press(ui, Key::ArrowDown)),
        Button::Right => (0..STEP).for_each(|_| press(ui, Key::ArrowUp)),
        Button::A => press(ui, Key::Enter),
        Button::B if Popup::is_any_open(ui.ctx()) => press(ui, Key::Escape),
        Button::B => intents.push(Intent::Show(Screen::Meter)),
        Button::X | Button::Y | Button::Menu => {}
    }
}

fn on_meter(button: Button, state: &mut State, intents: &mut Vec<Intent>) {
    let guided = state.screen == Screen::Guide;
    let by = |keys| state.neighbour(keys).map(Intent::SelectKey);
    match button {
        Button::Left => intents.extend(by(-1)),
        Button::Right => intents.extend(by(1)),
        Button::Down => intents.extend(by(-12)),
        Button::Up => intents.extend(by(12)),
        Button::B => close_topmost(state),
        Button::X if guided => intents.push(Intent::TakeBack),
        Button::X if state.can_report => intents.push(Intent::Report),
        Button::Y if guided => intents.push(Intent::Skip),
        Button::Y => state.sheet = !state.sheet,
        Button::Menu if guided => intents.push(Intent::Finish),
        Button::Menu => intents.push(Intent::Show(Screen::Profile)),
        Button::A | Button::X => {}
    }
}

/// The arrows do nothing here: a pad in a pocket must not change the string under the lever.
fn on_tuning(button: Button, state: &mut State, intents: &mut Vec<Intent>) {
    match button {
        Button::A => go_on(state, false, intents),
        Button::B => close_topmost(state),
        Button::X => intents.push(Intent::RepeatSignal),
        Button::Menu => toggle_far(state, intents),
        // After a stop the pin has to be looked at first (ADR 0009, 0011).
        Button::Y if state.tuned().is_some_and(|w| !w.is_stopped()) => {
            intents.push(Intent::SkipString);
        }
        _ => {}
    }
}
