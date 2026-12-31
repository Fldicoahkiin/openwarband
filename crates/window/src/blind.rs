//! A run without a graphics card: no picture, and no scene of the game. Everything else is as in a window, so tests
//! see what a player would get.

use crate::session::{Files, Setup, Start, tell_plugins};
use anyhow::Result;
use openwarband_play::Ticks;
use std::{cell::Cell, rc::Rc};

/// Runs for so many seconds as fast as it can, and prints what plugins and the module say.
pub fn run(setup: Setup, seconds: f64, rate: f64) -> Result<()> {
    let start = Start {
        plugins: setup.plugins,
        only: setup.only,
        language: setup.language,
        settings: setup.settings,
        campaign: setup.campaign,
        over: setup.over,
        shelf: None,
        solid: None,
        ground: Cell::new(None),
        looks: Rc::default(),
        listening: setup.listening,
    };
    let (mut play, _) = start.play(&Files::default(), None, None)?;
    tell_plugins(&play.plugins);
    loop {
        for line in play.plugins.log() {
            println!("[{}] {}", line.plugin, line.text);
        }
        for problem in play.plugins.problems() {
            eprintln!("{problem}");
        }
        if play.clock().now() >= Ticks::from_seconds(seconds) {
            return Ok(());
        }
        play.frame(Ticks::from_seconds(1.0 / rate));
        play.plugins.world_mut().take_sounds();
    }
}
