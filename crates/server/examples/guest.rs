//! Goes to a server of Native without a window, chooses a team and a troop, and plays until the next map has begun:
//! he runs about and strikes. It is there to see whether a server can be reached, and to fill one.
//!
//! `OPENWARBAND_GAME` names the folder of the game:
//! `cargo run -p openwarband-server --example guest -- 10.0.0.7 Ada Swadia Infantry`

use anyhow::{Context, Result, bail};
use openwarband_play::{Language, Places, Ticks, net::Going};
use openwarband_server::{Game, Part, Setup};
use std::{
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let mut words = std::env::args().skip(1);
    let address = words.next().context("the address of the server comes first")?;
    let name = words.next().unwrap_or_else(|| "Guest".into());
    let team = words.next().unwrap_or_else(|| "Swadia".into());
    let troop = words.next().unwrap_or_else(|| "Infantry".into());
    let game: PathBuf = std::env::var_os("OPENWARBAND_GAME").context("OPENWARBAND_GAME")?.into();
    let module = "Native".to_owned();
    let setup = Setup {
        places: Places { game, module, plugins: vec![], only: vec![], setups: None, setup: None },
        keeps: std::env::temp_dir().join(format!("openwarband-guest-{name}")),
        language: Language::English,
    };
    let mut own = Game::open(setup, Part::Guest { address, name, password: String::new() })?;
    let mut wants = [team, troop, "Done".to_owned()].into_iter().peekable();
    let (mut missions, mut told) = (0, String::new());
    let begun = Instant::now();
    for step in 0u64.. {
        own.step().iter().for_each(|line| println!("{line}"));
        if own.quits() {
            bail!("the server is gone");
        }
        if let Some(text) = wants.peek()
            && step.is_multiple_of(30)
            && own.press(text)
        {
            println!("{:.0} s: presses {text}", begun.elapsed().as_secs_f32());
            wants.next();
        }
        if step.is_multiple_of(600)
            && let Some(text) = wants.peek()
        {
            let buttons: Vec<_> = own.buttons().into_iter().map(|(text, _)| text).collect();
            println!("no `{text}` among {buttons:?}");
        }
        // Forwards for four seconds out of five, with a strike each second, and a turn now and then.
        if wants.peek().is_none() {
            own.hold("w", step % 300 < 240);
            own.hold("mouse_left", step % 60 < 40);
            if step % 240 < 30 {
                own.turn([20.0, 0.0]);
            }
        }
        if step.is_multiple_of(300) {
            let line = own.with(|machine| {
                missions = machine.missions_begun();
                let me = machine.online.me.and_then(|me| machine.online.player(me));
                let agents = machine.mission.as_ref().map_or(0, |own| own.agents.iter().count());
                let (kills, deaths, ping) = me.map_or((0, 0, 0), |me| (me.kills, me.deaths, me.ping));
                let mistakes = machine.mistakes().count();
                format!("{agents} agents, {kills} kills, {deaths} deaths, {ping} ms, {mistakes} mistakes")
            });
            let line = format!("{:?}: {}", own.going(), line.unwrap_or_default());
            if line != told {
                println!("{:.0} s: {line}", begun.elapsed().as_secs_f32());
                told = line;
            }
        }
        if missions > 1 && own.going() == Some(Going::Plays) {
            println!("{:.0} s: the next map has begun", begun.elapsed().as_secs_f32());
            return Ok(());
        }
        let due = Duration::from_secs_f64((step + 1) as f64 * Ticks::STEP.seconds());
        sleep(due.saturating_sub(begun.elapsed()));
    }
    Ok(())
}
