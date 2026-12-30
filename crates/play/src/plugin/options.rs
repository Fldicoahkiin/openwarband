//! The screen of the options: what the player has chosen, and where that goes.

use super::{Choice, ENGINE, Host};
use crate::module::Front;
use openwarband_screens::{Data, Datum};
use openwarband_table::Given;

/// The options of the original stand under this name in the settings, where plugins have theirs.
const OPTIONS: &str = "options";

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
        let Some(module) = &mut world.module else { return };
        let own = module.machine.options.all().into_iter();
        let own = own.map(|(name, value)| (name.to_owned(), value as f64));
        let numbers = parameters.into_iter().chain(own);
        let mut data: Data = numbers.map(|(name, value)| (name, Datum::Number(value))).collect();
        data.insert("keys".into(), Datum::Lines(module.keys_shown()));
        module.given = data;
    }

    /// Keeps what the player has chosen in this step.
    pub(super) fn take_options(&mut self) {
        let chosen = {
            let mut world = self.world_mut();
            let Some(module) = &mut world.module else { return };
            std::mem::take(&mut module.chosen)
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
