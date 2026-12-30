//! Gamepads.

use crate::{keys, window::Pad};
use gilrs::{Axis, Button, EventType, Gilrs};
use openwarband_play::Key;
use std::{collections::HashMap, time::Duration};

/// A stick that is let go does not come back to exactly 0.
const REST: f32 = 0.12;

/// Watches all gamepads from a thread of its own until nobody listens any more.
pub fn watch(listener: impl Into<Pad>) {
    let pad: Pad = listener.into();
    let look = move || {
        let mut gamepads = match Gilrs::new() {
            Ok(gamepads) => gamepads,
            Err(error) => return eprintln!("no gamepads: {error}"),
        };
        let mut sticks: HashMap<&str, [f32; 2]> = HashMap::new();
        loop {
            // Comes back now and then to see whether the game still runs.
            let Some(event) = gamepads.next_event_blocking(Some(Duration::from_millis(500))) else {
                continue;
            };
            let heard = match event.event {
                EventType::ButtonPressed(button, _) => {
                    keys::pad(button).is_none_or(|key| pad.button(key, true))
                }
                EventType::ButtonReleased(button, _) => {
                    keys::pad(button).is_none_or(|key| pad.button(key, false))
                }
                EventType::ButtonChanged(button, value, _) => {
                    let name = match button {
                        Button::LeftTrigger2 => "trigger_left",
                        Button::RightTrigger2 => "trigger_right",
                        _ => continue,
                    };
                    Key::named(name).is_none_or(|key| pad.moved(key, [f64::from(value), 0.0]))
                }
                EventType::AxisChanged(axis, value, _) => {
                    let (name, part) = match axis {
                        Axis::LeftStickX => ("stick_left", 0),
                        Axis::LeftStickY => ("stick_left", 1),
                        Axis::RightStickX => ("stick_right", 0),
                        Axis::RightStickY => ("stick_right", 1),
                        _ => continue,
                    };
                    let stick = sticks.entry(name).or_default();
                    stick[part] = value;
                    let away = stick[0].hypot(stick[1]) > REST;
                    let to = if away { stick.map(f64::from) } else { [0.0; 2] };
                    Key::named(name).is_none_or(|key| pad.moved(key, to))
                }
                _ => true,
            };
            if !heard {
                return;
            }
        }
    };
    let thread = std::thread::Builder::new().name("openwarband gamepads".into()).spawn(look);
    if let Err(error) = thread {
        eprintln!("no gamepads: {error}");
    }
}
