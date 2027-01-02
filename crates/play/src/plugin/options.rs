//! The screen of the options: what the player has chosen, and where that goes.

use super::{Choice, ENGINE, Host};
use crate::module::Front;
use openwarband_screens::{Data, Datum};
use openwarband_table::Given;

/// The options of the original stand under this name in the settings, where plugins have theirs.
const OPTIONS: &str = "options";
/// The line of the screen for the size of the picture, and the parameters that it changes.
const SIZE: &str = "picture.size";
const WIDTH: &str = "picture.width";
const HEIGHT: &str = "picture.height";

impl Host {
    /// Hands the options that the player has set before to the module.
    pub(super) fn begin_options(&mut self) {
        let Some(set) = self.settings.get(OPTIONS).cloned() else { return };
        let mut world = self.world_mut();
        let Some(module) = &mut world.module else { return };
        for (name, value) in &set {
            // Something that this engine does not know any more stays in the file.
            if let Choice::Number(value) = value {
                module.machine.options.choose(name, *value);
            }
        }
    }

    /// Gives the screen of the options the present values: what the engine does itself, and all parameters.
    pub(super) fn show_options(&mut self) {
        let mut world = self.world_mut();
        let parameters: Vec<_> = {
            let shown = world.module.as_ref().is_some_and(|module| module.front == Front::Options);
            if !shown {
                return;
            }
            let all = world.parameters.iter();
            all.map(|present| (present.name().to_string(), present.value)).collect()
        };
        let sizes = world.sizes.clone();
        let Some(module) = &mut world.module else { return };
        let own = module.machine.options.all().into_iter();
        let own = own.map(|(name, value)| (name.to_owned(), value as f64));
        let numbers = parameters.into_iter().chain(own);
        let mut data: Data = numbers.map(|(name, value)| (name, Datum::Number(value))).collect();
        data.insert("keys".into(), Datum::Lines(module.keys_shown()));
        // What the screen can show, and which of that it does: the first one is what it shows outside of the game.
        let number = |name: &str| match data.get(name) {
            Some(Datum::Number(number)) => *number as u32,
            _ => 0,
        };
        let now = [number(WIDTH), number(HEIGHT)];
        let at = sizes.iter().position(|size| *size == now).map_or(0, |at| at + 1);
        let line = |[width, height]: &[u32; 2]| {
            [("text".to_owned(), Datum::Text(format!("{width} x {height}")))].into()
        };
        let lines = sizes.iter().map(line).collect();
        data.insert("sizes".into(), Datum::Lines(lines));
        data.insert(SIZE.into(), Datum::Number(at as f64));
        module.given = data;
    }

    /// Keeps what the player has chosen in this step.
    pub(super) fn take_options(&mut self) {
        let chosen = {
            let mut world = self.world_mut();
            let Some(module) = &mut world.module else { return };
            let chosen = std::mem::take(&mut module.chosen);
            let size = |at: f64| (at as usize).checked_sub(1).and_then(|at| world.sizes.get(at));
            let each = |(name, value): (String, f64)| match name == SIZE {
                true => {
                    let [width, height] = size(value).copied().unwrap_or_default().map(f64::from);
                    vec![(WIDTH.to_owned(), width), (HEIGHT.to_owned(), height)]
                }
                false => vec![(name, value)],
            };
            chosen.into_iter().flat_map(each).collect::<Vec<_>>()
        };
        for (name, value) in chosen {
            let own = {
                let mut world = self.world_mut();
                let module = world.module.as_mut();
                module.is_some_and(|module| module.machine.options.choose(&name, value))
            };
            let set = if own {
                let kept = self.settings.entry(OPTIONS.to_owned()).or_default();
                kept.insert(name, Choice::Number(value));
                self.keep_settings()
            } else {
                let given = {
                    let world = self.world();
                    world.parameters.find(&name).map(|parameter| parameter.given(value))
                };
                let value = match given {
                    Some(Given::Flag(on)) => Choice::Flag(on),
                    _ => Choice::Number(value),
                };
                self.set(ENGINE, &name, value).map(|_| ())
            };
            if let Err(error) = set {
                let mut shared = self.shared.borrow_mut();
                shared.log_line(OPTIONS, &error.to_string());
            }
        }
    }
}
