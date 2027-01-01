//! A server and two players with pictures, who play a round of a module of the game in real time.
//!
//! `OPENWARBAND_GAME` names the folder of the game.

use openwarband_mission::{Control, Status};
use openwarband_play::{Folder, Language, Module, Others, Places, Ticks, net::Going};
use openwarband_render::DeviceOptions;
use openwarband_screens::{Act, Kind, Spot, draw};
use openwarband_script::Machine;
use openwarband_server::{Game, Part, Setup as GameSetup};
use openwarband_site::Visit;
use openwarband_stage::scene::Place;
use openwarband_window::{
    session::{Campaign, Join, Session, Setup},
    sound::Listening,
};
use std::{
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

/// Native without any plugins.
fn places(game: &Path) -> Places {
    let (game, module) = (game.to_owned(), "Native".into());
    Places { game, module, plugins: vec![], only: vec![], setups: None, setup: None }
}

fn player(game: &Path, module: &str, folder: &Path, name: &str, address: &str) -> Setup {
    let join = Join { address: address.into(), name: Some(name.into()), password: String::new() };
    Setup {
        plugins: vec![],
        only: vec![],
        language: Language::English,
        settings: None,
        campaign: Some(Campaign {
            module: Folder::of(game, module),
            files: folder.join("files"),
            saves: None,
            language: "en".into(),
            first_menu: true,
            online: Some(folder.to_owned()),
            join: Some(join),
        }),
        visit: Some(Visit { game: game.into(), module: module.into(), place: Place::default() }),
        over: None,
        remaster: vec![],
        keep: None,
        by_hand: false,
        solid: false,
        still: None,
        replay: None,
        record: None,
        device: DeviceOptions::default(),
        visuals: None,
        size: [640, 360],
        listening: Listening::default(),
        performance: None,
        agent: None,
    }
}

/// The size that screens are laid out for until somebody opens a window.
const WINDOW: [f32; 2] = [1000.0, 750.0];

/// Everything that goes on, in one thread.
struct Round<'a> {
    house: Game,
    players: Vec<Session<'a>>,
    due: Instant,
}

fn module<T>(session: &Session, does: impl FnOnce(&mut Module) -> T) -> T {
    does(session.play.plugins.world_mut().module.as_mut().unwrap())
}

fn number_of(machine: &Machine, kind: &str, wanted: &str) -> i64 {
    let names = &machine.data().names;
    let names = match kind {
        "troop" => &names.troops,
        _ => &names.globals,
    };
    names.iter().position(|own| own == wanted).unwrap_or_else(|| panic!("no {kind} {wanted}"))
        as i64
}

fn global(machine: &Machine, name: &str) -> i64 {
    let at = number_of(machine, "global", name) as usize;
    machine.state.globals.get(at).copied().unwrap_or(0)
}

impl Round<'_> {
    /// Lets time pass until something has come about, or fails after so many seconds.
    fn until(&mut self, what: &str, seconds: u64, mut done: impl FnMut(&mut Self) -> bool) {
        let begun = Instant::now();
        while !done(self) {
            if begun.elapsed() >= Duration::from_secs(seconds) {
                self.describe();
                panic!("not after {seconds} s: {what}");
            }
            self.step();
        }
        println!("{what}: after {:.1} s", begun.elapsed().as_secs_f32());
    }

    /// Prints how it is with everybody.
    fn describe(&mut self) {
        let tell = |who: &str, machine: &Machine| {
            for number in 0..4 {
                let Some(own) = machine.online.player(number) else { continue };
                let (team, troop, agent) = (own.team, own.troop, own.agent);
                let (kills, deaths, busy) = (own.kills, own.deaths, own.is_busy);
                println!(
                    "{who}: {number} {} team {team} troop {troop} agent {agent:?} kills {kills} deaths {deaths} busy {busy}",
                    own.about.name
                );
            }
            let agents = machine.mission.as_ref().map(|mission| &mission.agents);
            let count = agents.map_or(0, |agents| agents.iter().count());
            println!("{who}: {count} agents, {} mistakes", machine.mistakes().count());
            machine.mistakes().take(15).for_each(|own| println!("  {}", own.said()));
            machine.missing().take(25).for_each(|own| println!("  missing {own:?}"));
        };
        self.house.with(|machine| tell("server", machine));
        for (n, session) in self.players.iter().enumerate() {
            module(session, |module| tell(&format!("player {n}"), &module.machine));
        }
    }

    fn pass(&mut self, seconds: f32) {
        (0..(seconds * 60.0) as u32).for_each(|_| self.step());
    }

    fn step(&mut self) {
        for line in self.house.step() {
            println!("server: {line}");
        }
        for (n, session) in self.players.iter_mut().enumerate() {
            session.play.frame(Ticks::STEP);
            session.follow_mission();
            for line in session.play.plugins.log() {
                println!("player {n}: [{}] {}", line.plugin, line.text);
            }
            session.draw(1.0).unwrap();
        }
        self.due += Duration::from_secs_f64(Ticks::STEP.seconds());
        match self.due.checked_duration_since(Instant::now()) {
            Some(early) => sleep(early),
            // Loading takes longer than a step.
            None => self.due = self.due.max(Instant::now() - Duration::from_millis(100)),
        }
    }

    fn going(&self, player: usize) -> Option<Going> {
        module(&self.players[player], |module| match &module.others {
            Some(Others::Guest(away)) => Some(away.client.going.clone()),
            _ => None,
        })
    }

    /// The buttons that a player can press now, by their texts, and where they are.
    fn buttons(&self, player: usize) -> Vec<(String, [f32; 2])> {
        module(&self.players[player], |module| {
            let Some(shelf) = module.shelf.clone() else { return vec![] };
            let screens = &module.machine.screens;
            let Some(screen) = screens.screens().iter().rev().find(|screen| !screen.read_only)
            else {
                return vec![];
            };
            let spots = draw(screens, &*shelf, WINDOW).spots;
            let spots = spots.iter().filter(|spot| spot.presentation == screen.presentation);
            let button = |spot: &Spot| {
                let part = screen.parts().get(spot.part as usize)?;
                let [left, lower, right, upper] = spot.edges;
                let middle = [(left + right) / 2.0, (lower + upper) / 2.0];
                let is_button =
                    matches!(part.kind, Kind::Button(_) | Kind::GameButton | Kind::InGameButton)
                        && part.shown;
                is_button.then(|| (part.text.clone(), middle))
            };
            spots.filter_map(button).collect()
        })
    }

    /// Presses the first button of a player with this in its text, as he does with the mouse.
    fn press(&mut self, player: usize, text: &str) {
        self.until(&format!("player {player} can press `{text}`"), 20, |round| {
            round.buttons(player).iter().any(|(own, _)| own.contains(text))
        });
        let buttons = self.buttons(player);
        let (_, middle) = buttons.iter().find(|(own, _)| own.contains(text)).unwrap();
        for act in [Act::Move(*middle), Act::Down(0), Act::Up(0)] {
            module(&self.players[player], |module| {
                let shelf = module.shelf.clone().unwrap();
                let spots = draw(&module.machine.screens, &*shelf, WINDOW).spots;
                module.machine.touch(&act, &spots);
            });
        }
        self.step();
    }

    /// The agent of a player, if he lives, as his machine has it.
    fn agent(&self, player: usize) -> Option<usize> {
        module(&self.players[player], |module| {
            let mission = module.machine.mission.as_ref()?;
            mission.player.filter(|own| mission.agents.is_alive(*own))
        })
    }
}

#[test]
#[ignore = "needs OPENWARBAND_GAME and a graphics card, and takes minutes"]
fn two_players_and_bots_fight_a_deathmatch_to_its_end() {
    let game: PathBuf =
        std::env::var_os("OPENWARBAND_GAME").expect("the folder of the game").into();
    let folder = std::env::temp_dir().join(format!("openwarband-round-{}", std::process::id()));
    let setup = GameSetup {
        places: places(&game),
        keeps: folder.join("server"),
        language: Language::English,
    };
    let mut house = Game::open(setup, Part::Server(([127, 0, 0, 1], 0).into())).unwrap();
    let address = house.address().unwrap().to_string();
    for line in [
        "set_server_name The Yard",
        "set_mission multiplayer_dm",
        "set_map multi_scene_1",
        "add_map multi_scene_2",
        "set_factions kingdom_1 kingdom_2",
        "set_num_bots_in_team 1 4",
        "set_num_bots_in_team 2 4",
        "start",
    ] {
        println!("> {line}: {}", house.command(line, Language::English).unwrap());
    }
    let mut setups =
        ["Ada", "Bo"].map(|name| player(&game, "Native", &folder.join(name), name, &address));
    let games = setups.each_mut().map(|setup| setup.game().unwrap());
    let sessions = setups.into_iter().zip(&games).map(|(setup, (library, _))| {
        let mut session = Session::new(setup, library.as_ref(), None).unwrap();
        session.drawer.hurry();
        session
    });
    let players = sessions.collect();
    let mut round = Round { house, players, due: Instant::now() };
    round.until("both are in the mission", 60, |round| {
        (0..2).all(|player| round.going(player) == Some(Going::Plays))
    });
    round.pass(3.0);

    for player in 0..2 {
        println!(
            "player {player}: {:?}",
            round.buttons(player).iter().map(|own| &own.0).collect::<Vec<_>>()
        );
    }
    round.press(0, "Swadia");
    round.press(1, "Vaegir");
    round.pass(1.0);
    for player in 0..2 {
        println!(
            "player {player}: {:?}",
            round.buttons(player).iter().map(|own| &own.0).collect::<Vec<_>>()
        );
    }
    round.press(0, "Infantry");
    round.press(1, "Archer");
    // What they carry is chosen for them already.
    (0..2).for_each(|player| round.press(player, "Done"));
    round.until("both have an agent", 30, |round| {
        (0..2).all(|player| round.agent(player).is_some())
    });
    round.pass(2.0);

    // One of them runs. All see him where the server has him.
    let runner = round.agent(0).unwrap();
    let place = |session: &Session| {
        let world = session.play.plugins.world();
        world.mission().unwrap().agents.frame(runner).at
    };
    let before = place(&round.players[0]);
    let press = |round: &Round, down: bool| {
        module(&round.players[0], |module| {
            let keys = &mut module.machine.keys.down;
            // W, by the numbers of `header_triggers.py`.
            _ = if down { keys.insert(0x11) } else { keys.remove(&0x11) };
        });
    };
    press(&round, true);
    round.pass(2.0);
    press(&round, false);
    round.pass(1.5);
    let [own, seen] = [0, 1].map(|player| place(&round.players[player]));
    println!(
        "he has run {:.1} m; the other one sees him {:.2} m off",
        own.distance(before),
        own.distance(seen)
    );

    // The end of the round is near.
    round.house.with(|machine| {
        let at = number_of(machine, "global", "g_multiplayer_game_max_minutes") as usize;
        machine.state.globals[at] = 1;
    });
    let falls = |round: &Round| -> Vec<usize> {
        (0..2)
            .map(|player| {
                let world = round.players[player].play.plugins.world();
                world.mission().map_or(0, |mission| {
                    mission
                        .agents
                        .iter()
                        .filter(|id| mission.agents.lives[*id].status == Status::Dead)
                        .count()
                })
            })
            .collect()
    };
    round.until("somebody has fallen", 60, |round| falls(round).iter().all(|falls| *falls > 0));
    let scene = |round: &Round, player: usize| {
        round.players[player].play.plugins.world().mission().map(|mission| mission.scene)
    };
    let first = scene(&round, 0);
    round.until("the next map has begun for both", 90, |round| {
        (0..2).all(|player| {
            round.going(player) == Some(Going::Plays)
                && scene(round, player).is_some_and(|own| Some(own) != first)
        })
    });
    round.pass(3.0);
    round.describe();
    _ = (Control::default(), global);
    _ = std::fs::remove_dir_all(&folder);
}
