//! A server and its guests, each with a machine of its own that runs the scripts of a module, over a bad network.

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code, reason = "these tests use a part of it")]
mod support;
mod web;

use glam::{Vec2, Vec3};
use openwarband_mission::{
    Actions, Blow, Control, Frame, Hurts, ItemKind, Level, Rulebook, Sort, Status, Way,
};
use openwarband_net::{About, Client, Console, Edition, Going, Key, Note, Server, Visitor};
use openwarband_script::{Machine, Stage, Struck, Thing, Troop};
use std::{path::PathBuf, sync::Arc, time::Duration};
use support::Module;
use web::{Net, Way as Road};

const ITEMS: &str = "itemsfile version 3
2
 itm_sword Sword Swords 1 sword 0 541065218 0 100 0 1.5 100 0 0 0 0 0 95 0 100 0 280 28 
 0
0
 itm_horse Horse Horses 1 horse 0 1 0 100 0 0.0 100 0 20 0 2 120 40 0 0 0 15 0 
 0
0
";

const ACTIONS: &str = "1
 stand 0 16777216  1
  3.000000 anim_human 50 52 1342177280 0 0.000000 0.000000 0.000000  0.250000 
";

/// Guests choose a team, and whoever has one and no agent gets one.
fn module(name: &str) -> (PathBuf, Vec<String>) {
    let module = Module::default()
        .script("game_receive_network_message", "store_script_param :from 1\nstore_script_param :kind 2\nstore_script_param :value 3\ntry_begin\neq :kind 1\nval_add $letters 1\nplayer_set_team_no :from :value\nplayer_set_troop_id :from trp_1\nelse_try\neq :kind 2\nassign $told :value\ntry_end")
        .script("comes", "store_trigger_param_1 :who\nval_add $came 1\ntry_begin\nagent_is_human :who\nassign $last :who\ntry_end")
        .script("falls", "store_trigger_param_1 $fallen\nstore_trigger_param_2 $killer\nval_add $falls 1\ntry_begin\nagent_get_player_id :by $killer\nplayer_is_active :by\nplayer_get_kill_count :kills :by\nval_add :kills 1\nplayer_set_kill_count :by :kills\ntry_end")
        .script("joins", "store_trigger_param_1 :who\nval_add $joined 1\nmultiplayer_send_int_to_player :who 2 77")
        .script("leaves", "val_add $left 1")
        .script("ends", "val_add $ended 1")
        .script("spawns", "multiplayer_is_server\ntry_for_range :who 1 10\nplayer_is_active :who\nplayer_get_team_no :team :who\nlt :team 2\nplayer_get_agent_id :agent :who\nlt :agent 0\nplayer_spawn_new_agent :who 0\ntry_end")
        .script("chooses", "multiplayer_send_int_to_server 1 0")
        .script("floods", "try_for_range :n 0 5000\nmultiplayer_send_int_to_server 1 0\ntry_end")
        .script("next", "start_multiplayer_mission 0 7 1")
        .script("goes_on", "start_multiplayer_mission 0 0 0")
        .script("game_get_console_command", "store_script_param $command 1\nstore_script_param $value 2\nstr_store_string s0 \"noted\"")
        .script("counts", "multiplayer_get_my_player $me\nplayer_get_kill_count $kills 1\nget_player_agent_no $agent")
        .file("item_kinds1.txt", |_| ITEMS.into())
        .file("scenes.txt", |_| {
            let scene = |name: &str| format!("scn_{name} {name} 0 none none -100.0 -100.0 100.0 100.0 -100.0 0x0 \n  0 \n  0 \n outer \n");
            format!("scenesfile version 1\n 3\n{}{}{}", scene("field"), scene("ruins"), scene("town"))
        })
        .file("mission_templates.txt", |module| {
            let events = [(-25, "comes"), (-26, "falls"), (-15, "joins"), (-29, "leaves"), (-16, "ends"), (0, "spawns")];
            let line = |(kind, script): (i64, &str)| {
                format!("{kind}.000000 0.000000 0.000000 0 {}\n", module.operations(script))
            };
            let lines = events.map(line).concat();
            format!("missionsfile version 1\n 1\nmst_one one 2  -1\nOne \n\n1 0 4112 0 16 1 0 \n6\n{lines}\n\n")
        });
    let folder =
        std::env::temp_dir().join(format!("openwarband-net-{name}-{}", std::process::id()));
    module.write(&folder);
    (folder, module.globals().to_vec())
}

struct Game {
    folder: PathBuf,
    globals: Vec<String>,
    rules: Arc<Rulebook>,
    net: Net,
    server: Server,
    house: Machine,
    guests: Vec<Guest>,
    notes: Vec<Note>,
}

struct Guest {
    at: usize,
    client: Client,
    machine: Machine,
    wants: Control,
}

const STEP: Duration = Duration::from_nanos(16_666_667);

impl Game {
    fn new(name: &str, way: Road) -> Self {
        let (folder, globals) = module(name);
        let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
        let actions = Actions::new(&table("actions.txt", ACTIONS)).unwrap();
        let items = ItemKind::all(&table("item_kinds1.txt", ITEMS));
        let mut net = Net::new(way);
        net.place(1);
        let mut game = Self {
            house: open(&folder),
            rules: Arc::new(Rulebook::new(actions, items)),
            folder,
            globals,
            server: Server::new(net.now, &Key::new().unwrap(), Edition::default()).unwrap(),
            net,
            guests: vec![],
            notes: vec![],
        };
        game.house.host(None);
        game.house.quick_start();
        game.call_house("next");
        game
    }

    fn visitor(name: &str) -> Visitor {
        let about = About { name: name.into(), is_admin: true, ..About::default() };
        Visitor { about, password: String::new(), edition: Edition::default(), trusts: None }
    }

    fn enter(&mut self, key: &Key, visitor: Visitor) -> usize {
        let at = self.net.place(self.guests.len() as u8 + 2);
        let client = Client::new(self.net.now, key, self.net.address(0), visitor).unwrap();
        let machine = open(&self.folder);
        self.guests.push(Guest { at, client, machine, wants: Control::default() });
        self.guests.len() - 1
    }

    fn call_house(&mut self, script: &str) {
        let part = self.house.program().named(script).unwrap();
        assert!(self.house.run(part, &[]));
    }

    fn call(&mut self, guest: usize, script: &str) {
        let machine = &mut self.guests[guest].machine;
        let part = machine.program().named(script).unwrap();
        assert!(machine.run(part, &[]));
    }

    fn global(&self, machine: &Machine, name: &str) -> i64 {
        let at = self.globals.iter().position(|own| own == name).unwrap();
        machine.state.globals.get(at).copied().unwrap_or(0)
    }

    fn of_guest(&self, guest: usize, name: &str) -> i64 {
        self.global(&self.guests[guest].machine, name)
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0) as u32 {
            self.net.now += STEP;
            let now = self.net.now;
            self.net.bring(0, self.server.link());
            self.server.before(now, &mut self.house);
            step(&mut self.house, &self.rules, |machine| _ = machine.step_mission(&Level));
            self.server.after(now, &mut self.house);
            self.net.take(0, self.server.link());
            self.notes.extend(self.server.take_notes());
            for guest in &mut self.guests {
                let Guest { at, client, machine, wants } = guest;
                self.net.bring(*at, client.link());
                client.before(now, machine);
                step(machine, &self.rules, |machine| {
                    if let Some(mission) = &mut machine.mission
                        && let Some(me) = mission.player
                    {
                        mission.agents.controls[me] = *wants;
                    }
                    client.step(machine, &Level);
                });
                client.after(now, machine);
                self.net.take(*at, client.link());
            }
        }
    }

    /// Two who have come in and have an agent each.
    fn with_two(name: &str, way: Road) -> Self {
        let mut game = Self::new(name, way);
        for name in ["Ada", "Bo"] {
            game.enter(&Key::new().unwrap(), Self::visitor(name));
            game.run(3.0);
            let guest = game.guests.len() - 1;
            assert_eq!(game.guests[guest].client.going, Going::Plays);
            game.call(guest, "chooses");
            game.run(1.0);
        }
        game
    }
}

fn open(folder: &std::path::Path) -> Machine {
    let mut machine = Machine::open(folder).unwrap();
    let thing = |item: i64| Some(Thing { item, modifier: 0, amount: 0 });
    let hero = Troop { things: vec![thing(0)], flags: 0x10, ..Troop::default() };
    let rider = Troop { flags: 0, attributes: vec![10], ..hero.clone() };
    machine.state.campaign.troops = vec![hero, rider];
    machine
}

/// A step of a machine: loads the mission that it wants, and lets it go on.
fn step(machine: &mut Machine, rules: &Arc<Rulebook>, goes: impl FnOnce(&mut Machine)) {
    if machine.take_mission() {
        let entries = [(0, Frame::upright(Vec3::new(10.0, 20.0, 0.0), 0.0))].into();
        let stage = Stage {
            entries,
            bounds: [Vec2::splat(-100.0), Vec2::splat(100.0)],
            ..Stage::default()
        };
        machine.begin_mission(rules.clone(), &stage).unwrap();
    }
    if machine.mission.is_some() {
        goes(machine);
        machine.tell_mission();
    }
    machine.step(STEP.as_secs_f64() * 1000.0);
}

fn way() -> Road {
    Road {
        delay: Duration::from_millis(40),
        spread: Duration::from_millis(20),
        lost: 0.03,
        doubled: 0.01,
    }
}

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
    for guest in &game.guests {
        let here = at(&guest.machine, 0);
        assert!(here.distance(there) < 0.05, "{here} and not {there}");
    }
    let mistakes: Vec<_> = game.guests[0].machine.mistakes().collect();
    assert!(mistakes.is_empty(), "{mistakes:?}");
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
        bone: 9,
        blocked: false,
    };
    game.house.receive_blow(&Struck { blow, damage: 500.0, health: 0.0, falls: true });
    // The mission goes on, so that the one who has fallen gets another agent only when a script says so.
    game.run(1.0);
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
    game.run(3.0);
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
    game.run(4.0);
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
    game.run(3.0);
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
    game.run(3.0);
    for guest in 0..2 {
        assert_eq!(game.guests[guest].client.going, Going::Plays);
        assert_eq!(game.of_guest(guest, "$ended"), 1);
        assert_eq!(game.guests[guest].machine.missions_begun(), 2);
    }
    let ids =
        |machine: &Machine| machine.mission.as_ref().unwrap().agents.iter().collect::<Vec<_>>();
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
            game.run(2.0);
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
