//! A server and its guests, each with a machine of its own that runs the scripts of a module, over a bad network.

#[allow(dead_code, reason = "these tests use a part of it")]
mod yard;

use glam::{Vec2, Vec3};
use openwarband_mission::{Blow, Control, Defence, Frame, Hurts, Sort, Status, Way};
use openwarband_net::{Console, Edition, Going, Key, Note, Server, Visitor};
use openwarband_script::{Machine, Struck};
use yard::{Game, way};

fn at(machine: &Machine, id: usize) -> Vec3 {
    machine.mission.as_ref().unwrap().agents.bodies[id].at
}

#[test]
fn everybody_sees_where_the_others_go_and_himself_at_once() {
    let mut game = Game::with_two("goes", way());
    assert_eq!([0, 1].map(|guest| game.of_guest(guest, "$told")), [77, 77]);
    assert_eq!([0, 1].map(|guest| game.of_guest(guest, "$came")), [2, 2]);
    [0, 1].into_iter().for_each(|guest| game.call(guest, "counts"));
    assert_eq!([0, 1].map(|guest| game.of_guest(guest, "$me")), [1, 2]);
    assert_eq!([0, 1].map(|guest| game.of_guest(guest, "$agent")), [0, 1]);

    let before = at(&game.guests[0].machine, 0);
    let ahead = Control { go: Vec2::Y, look: Vec2::new(0.5, 0.0), ..Control::default() };
    game.guests[0].wants = ahead;
    game.run(0.05);
    // He does not wait for the server.
    assert!(at(&game.guests[0].machine, 0).distance(before) > 0.0);
    game.run(2.0);
    // While he runs, the other one sees where he was a moment ago.
    let (own, seen) = (at(&game.guests[0].machine, 0), at(&game.guests[1].machine, 0));
    let behind = own.distance(seen);
    assert!((0.3..2.0).contains(&behind), "{behind}");
    game.guests[0].wants = Control { go: Vec2::ZERO, ..ahead };
    game.run(1.5);
    let there = at(&game.house, 0);
    assert!(there.distance(before) > 4.0, "{there}");
    game.run_until(|game| {
        game.guests.iter().all(|guest| at(&guest.machine, 0).distance(there) < 0.05)
    });
    for guest in &game.guests {
        let here = at(&guest.machine, 0);
        assert!(here.distance(there) < 0.05, "{here} and not {there}");
    }
    let mistakes: Vec<_> = game.guests[0].machine.mistakes().collect();
    assert!(mistakes.is_empty(), "{mistakes:?}");
}

#[test]
fn what_scripts_say_as_somebody_comes_in_is_heard() {
    let mut game = Game::new("early", way());
    game.enter(&Key::new().unwrap(), Game::visitor("Ada"));
    game.run_until_settled(0);
    // It leaves together with the word that his mission is loaded.
    game.call(0, "chooses");
    game.run_until(|game| game.global(&game.house, "$letters") == 1);
    // The server has told the module of him before.
    assert_eq!(game.global(&game.house, "$joined"), 1);
}

#[test]
fn a_blow_on_the_server_has_the_same_effect_for_all() {
    let mut game = Game::with_two("strikes", way());
    let blow = Blow {
        by: 0,
        to: 1,
        weapon: None,
        missile: None,
        horse: None,
        way: Way::Right,
        hurts: Hurts::Cut,
        raw: 500.0,
        damage: 500.0,
        at: Vec3::Z,
        from: Vec3::Y,
        along: Vec3::NEG_Y,
        bone: 9,
        blocked: false,
        beyond: 0.0,
        met: Defence::None,
        pierces: false,
        how: Default::default(),
    };
    game.house.receive_blow(&Struck { blow, damage: 500.0, health: 0.0, falls: true });
    // The mission goes on, so that the one who has fallen gets another agent only when a script says so.
    game.run_until(|game| (0..2).all(|guest| game.of_guest(guest, "$falls") == 1));
    for guest in 0..2 {
        let machine = &game.guests[guest].machine;
        assert_eq!(machine.mission.as_ref().unwrap().agents.lives[1].status, Status::Dead);
        assert_eq!(
            ["$falls", "$fallen", "$killer"].map(|name| game.of_guest(guest, name)),
            [1, 1, 0]
        );
        game.call(guest, "counts");
        // Scripts count here and on the server, and yet it is one.
        assert_eq!(game.of_guest(guest, "$kills"), 1);
    }
}

#[test]
fn things_that_scripts_put_up_and_move_are_the_same_for_all() {
    let mut game = Game::with_two("things", way());
    let frame = |x: f32| Frame::upright(Vec3::new(x, 0.0, 1.0), 0.5);
    let mission = |machine: &mut Machine| machine.mission.take().unwrap();
    let mut own = mission(&mut game.house);
    let [gate, chest] = [0.0, 5.0].map(|x| own.spawn(Sort::SpawnedProp, 3, frame(x)).unwrap());
    own.send_thing(gate, frame(4.0), 2.0, 0.0);
    own.things.remove(chest);
    game.house.mission = Some(own);
    game.run(1.2);
    let at = |machine: &Machine, id: usize| {
        let things = &machine.mission.as_ref().unwrap().things;
        things.get(id).map(|thing| (thing.there, thing.at.at.x))
    };
    // It is on its way, a moment behind the server.
    let (_, there) = at(&game.house, gate).unwrap();
    let (_, here) = at(&game.guests[0].machine, gate).unwrap();
    assert!(there > here && there - here < 0.6 && here > 1.0, "{here} and {there}");
    game.run(2.0);
    // Somebody who comes later finds everything as it is now.
    game.enter(&Key::new().unwrap(), Game::visitor("Cy"));
    game.run_until_settled(2);
    game.run_until(|game| {
        game.guests.iter().all(|guest| at(&guest.machine, gate) == Some((true, 4.0)))
    });
    for guest in &game.guests {
        assert_eq!(at(&guest.machine, gate), Some((true, 4.0)));
        assert!(!at(&guest.machine, chest).is_some_and(|(there, _)| there));
    }
}

#[test]
fn whoever_loses_his_connection_finds_his_place_again() {
    let mut game = Game::with_two("returns", way());
    game.guests[0].wants = Control { go: Vec2::Y, ..Control::default() };
    game.run(1.0);
    game.net.cut = true;
    game.run(12.0);
    assert_eq!(game.notes.iter().filter(|note| matches!(note, Note::Lost { .. })).count(), 2);
    let stands = at(&game.house, 0);
    game.run(1.0);
    assert_eq!(at(&game.house, 0), stands);
    game.net.cut = false;
    game.run(16.0);
    game.run_until_settled(0);
    assert_eq!(game.guests[0].client.going, Going::Plays);
    game.call(0, "counts");
    assert_eq!((game.of_guest(0, "$me"), game.of_guest(0, "$agent")), (1, 0));
    // He is not announced once more, and nobody has left.
    assert_eq!((game.global(&game.house, "$joined"), game.global(&game.house, "$left")), (2, 0));

    game.net.cut = true;
    game.run(80.0);
    assert!(matches!(game.guests[0].client.going, Going::Over(_)));
    assert_eq!((game.global(&game.house, "$left"), game.server.guests()), (2, 0));
    assert!(!game.house.mission.as_ref().unwrap().agents.there[0]);
}

#[test]
fn a_server_says_no_to_those_who_do_not_fit_and_leaders_are_those_it_knows() {
    let mut game = Game::new("refuses", way());
    let leader = Key::new().unwrap();
    game.server.lead(leader.identity(), true, &mut game.house).unwrap();
    game.house.online.hosting.password = "open".into();
    let with = |password: &str, edition: Edition| Visitor {
        password: password.into(),
        edition,
        ..Game::visitor("Ada")
    };
    let other = Edition::of(&openwarband_module::Folder::new(&game.folder)).unwrap();
    game.enter(&Key::new().unwrap(), with("shut", Edition::default()));
    game.enter(&Key::new().unwrap(), with("open", other));
    game.enter(&Key::new().unwrap(), with("open", Edition::default()));
    game.enter(&leader, with("open", Edition::default()));
    (0..4).for_each(|guest| game.run_until_settled(guest));
    let over = |guest: usize| match &game.guests[guest].client.going {
        Going::Over(why) => why.en.clone(),
        going => format!("{going:?}"),
    };
    assert_eq!(over(0), "the password is wrong");
    assert!(over(1).contains("another version"), "{}", over(1));
    assert_eq!((over(2), over(3)), ("Plays".into(), "Plays".into()));
    // Both have said that they lead the server.
    let leads = |number| game.house.online.player(number).unwrap().about.is_admin;
    let numbers: Vec<_> = game
        .notes
        .iter()
        .filter_map(|note| match note {
            Note::Came { number, identity, .. } => Some((*number, *identity == leader.identity())),
            _ => None,
        })
        .collect();
    assert_eq!(numbers.len(), 2);
    numbers.into_iter().for_each(|(number, is_leader)| assert_eq!(leads(number), is_leader));
}

#[test]
fn whoever_sends_too_much_is_out_and_the_others_do_not_notice() {
    let mut game = Game::with_two("floods", way());
    game.call(0, "floods");
    game.run_until(|game| matches!(game.guests[0].client.going, Going::Over(_)));
    let has_gone = |game: &Game| {
        let mission = game.guests[1].machine.mission.as_ref().unwrap();
        mission.agents.there == [false, true]
    };
    game.run_until(has_gone);
    let going = &game.guests[0].client.going;
    assert!(matches!(going, Going::Over(why) if why.en.contains("too much")), "{going:?}");
    assert!(game.global(&game.house, "$letters") < 600);
    assert_eq!(game.guests[1].client.going, Going::Plays);
    let mission = game.guests[1].machine.mission.as_ref().unwrap();
    assert_eq!(mission.agents.there, [false, true]);
}

#[test]
fn guests_go_on_to_the_next_mission() {
    let mut game = Game::with_two("next", way());
    game.call_house("next");
    let have_followed = |game: &Game| {
        let begun = |guest: usize| game.guests[guest].machine.missions_begun() == 2;
        (0..2).all(|guest| begun(guest) && game.guests[guest].client.going == Going::Plays)
    };
    game.run_until(have_followed);
    let ids =
        |machine: &Machine| machine.mission.as_ref().unwrap().agents.iter().collect::<Vec<_>>();
    game.run_until(|game| ids(&game.guests[0].machine).len() == 2 && ids(&game.house).len() == 2);
    for guest in 0..2 {
        assert_eq!(game.guests[guest].client.going, Going::Plays);
        assert_eq!(game.of_guest(guest, "$ended"), 1);
        assert_eq!(game.guests[guest].machine.missions_begun(), 2);
    }
    assert_eq!(ids(&game.guests[0].machine), ids(&game.house));
    assert_eq!(ids(&game.house).len(), 2);
}

/// Runs a line of the console.
fn tell(game: &mut Game, console: &mut Console, line: &str) -> Result<String, String> {
    let said = console.run(game.net.now, line, &mut game.server, &mut game.house);
    said.map(|words| words.en).map_err(|words| words.en)
}

#[test]
fn the_console_begins_a_game_and_scenes_follow_each_other() {
    let mut game = Game::new("console", way());
    let mut console = Console::default();
    let mut tell = |game: &mut Game, line: &str| tell(game, &mut console, line);
    assert!(tell(&mut game, "start").unwrap_err().contains("set_mission"));
    for line in [
        "set_server_name The Yard",
        "set_mission one",
        "set_map ruins",
        "add_map scn_town",
        "set_factions none town",
        "set_max_players 32",
    ] {
        assert_eq!(tell(&mut game, line).unwrap(), "done", "{line}");
    }
    assert!(tell(&mut game, "add_map moon").unwrap_err().contains("moon"));
    assert!(tell(&mut game, "set_nothing 1").unwrap_err().contains("help"));
    assert_eq!(tell(&mut game, "set_friendly_fire 1").unwrap(), "friendly_fire is 1");
    // The module answers for what is its own.
    assert_eq!(tell(&mut game, "set_respawn_period 7").unwrap(), "noted");
    assert_eq!(["$command", "$value"].map(|name| game.global(&game.house, name)), [6, 7]);
    tell(&mut game, "start").unwrap();
    game.run(0.5);
    let scene = |game: &Game| game.house.mission.as_ref().unwrap().scene;
    assert_eq!((scene(&game), game.house.online.tallies[1].faction), (1, 1));
    for wanted in [2, 1, 2] {
        game.call_house("goes_on");
        game.run(0.5);
        assert_eq!(scene(&game), wanted);
    }
    let sign = game.server.sign(&game.house);
    assert_eq!(
        (&*sign.name, &*sign.mission, &*sign.scene, sign.most),
        ("The Yard", "mst_one", "scn_town", 33)
    );
}

#[test]
fn a_script_gets_the_answer_of_the_console_but_does_not_lead_the_server() {
    let mut game = Game::new("script-console", Default::default());
    game.house.console = Some(openwarband_net::for_scripts);
    let mut says = |line: &str| {
        let values =
            [openwarband_script::Handed::Number(7), openwarband_script::Handed::Text(line.into())];
        game.house.call("execute_server_console_command", &values).unwrap();
        game.house.state.strings[7].clone()
    };
    assert_eq!(says("set_combat_speed 3"), "combat_speed is 3");
    assert_eq!(says("get_combat_speed"), "combat_speed is 3");
    assert_eq!(says("set_respawn_period 7"), "noted");
    assert!(says("set_combat_speed fast").contains("not a number"));
    // Whoever runs the server says who leads it, who goes and when it ends.
    for line in ["add_admin 1", "ban_player 1", "quit", "say hello", "set_port 1"] {
        assert!(!["done", ""].contains(&says(line).as_str()), "{line}");
    }
    // A command that asks for itself comes to an end.
    assert!(says("set_valid_vote_ratio 1").len() < 100);
}

#[test]
fn a_server_knows_its_guests_again_after_it_has_ended() {
    let folder = std::env::temp_dir().join(format!("openwarband-server-{}", std::process::id()));
    let (ada, bo) = (Key::new().unwrap(), Key::new().unwrap());
    let mut console = Console::default();
    let mut run = |guests: &[&Key], line: &str| {
        let mut game = Game::new("again", way());
        game.server =
            Server::open(game.net.now, &folder, Edition::default(), &mut game.house).unwrap();
        for key in guests {
            game.enter(key, Game::visitor("somebody"));
            game.run_until_settled(game.guests.len() - 1);
        }
        _ = tell(&mut game, &mut console, line);
        game.run(1.0);
        let about = |number| game.house.online.player(number).map(|player| player.about.clone());
        [1, 2].map(|number| about(number).map(|about| (about.unique.unwrap(), about.is_admin)))
    };
    assert_eq!(run(&[&ada, &bo], "add_admin 2"), [Some((1, false)), Some((2, true))]);
    assert_eq!(run(&[&bo, &ada], "ban_player 2"), [Some((2, true)), None]);
    assert_eq!(run(&[&ada, &bo], ""), [Some((2, true)), None]);
    _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn what_somebody_has_said_goes_with_him_and_is_from_nobody_else() {
    let mut game = Game::new("gone", Default::default());
    game.enter(&Key::new().unwrap(), Game::visitor("Ada"));
    game.run(0.5);
    let named = |name: &str| openwarband_script::Newcomer {
        name: name.into(),
        identity: name.into(),
        ..Default::default()
    };
    let runs = |game: &mut Game, script: &str| {
        let script = game.house.program().named(script).unwrap();
        assert!(game.house.run(script, &[]));
    };
    let heard = |game: &mut Game| {
        game.run(0.3);
        let said = game.guests[0].client.take_said().into_iter();
        said.map(|line| (line.from, line.text)).collect::<Vec<_>>()
    };
    // Whoever is there is heard.
    assert_eq!(game.house.join(named("Bo")).unwrap().number, 2);
    runs(&mut game, "talks");
    assert_eq!(heard(&mut game), [(2, "for the first".to_owned())]);
    // He says something, goes, and nobody comes.
    runs(&mut game, "talks");
    game.house.drop_player(2);
    assert_eq!(heard(&mut game), []);
    // The next time, somebody else gets his number at once.
    assert_eq!(game.house.join(named("Bo")).unwrap().number, 2);
    runs(&mut game, "talks");
    game.house.drop_player(2);
    assert_eq!(game.house.join(named("Cy")).unwrap().number, 2);
    assert_eq!(heard(&mut game), []);
    // What scripts say for player 0 is from the server, at which nobody plays.
    runs(&mut game, "greets");
    assert_eq!(heard(&mut game), [(-1, "from the server".to_owned())]);
}
