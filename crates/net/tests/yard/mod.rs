//! A game with a server and its guests in one program.

#[path = "../../../script/tests/scripts/support.rs"]
mod support;
#[path = "../web/mod.rs"]
mod web;

use glam::{Vec2, Vec3};
use openwarband_mission::{Actions, Control, Frame, ItemKind, Level, Rulebook};
use openwarband_net::{About, Client, Edition, Going, Key, Note, Server, Visitor};
use openwarband_script::{Machine, Stage, Thing, Troop};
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
        .script("talks", "multiplayer_send_chat_message_to_player 1 2 \"for the first\"")
        .script("greets", "multiplayer_send_chat_message_to_player 1 0 \"from the server\"")
        .script("wse_chat_message_received", "val_add $chats 1\nstr_store_string s9 s0\ntry_begin\nstr_equals s0 \"hush\"\nset_trigger_result 1\ntry_end")
        .script("ends", "val_add $ended 1")
        .script("spawns", "multiplayer_is_server\ntry_for_range :who 1 10\nplayer_is_active :who\nplayer_get_team_no :team :who\nlt :team 2\nplayer_get_agent_id :agent :who\nlt :agent 0\nplayer_spawn_new_agent :who 0\ntry_end")
        .script("chooses", "multiplayer_send_int_to_server 1 0")
        .script("floods", "try_for_range :n 0 5000\nmultiplayer_send_int_to_server 1 0\ntry_end")
        .script("next", "start_multiplayer_mission 0 2 1")
        .script("goes_on", "start_multiplayer_mission 0 0 0")
        .script("game_get_console_command", "store_script_param $command 1\nstore_script_param $value 2\ntry_begin\neq $command 20\nexecute_server_console_command s5 \"set_valid_vote_ratio 1\"\ntry_end\nstr_store_string s0 \"noted\"")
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

pub struct Game {
    pub folder: PathBuf,
    pub globals: Vec<String>,
    pub rules: Arc<Rulebook>,
    pub net: Net,
    pub server: Server,
    pub house: Machine,
    pub guests: Vec<Guest>,
    pub notes: Vec<Note>,
}

pub struct Guest {
    pub at: usize,
    pub client: Client,
    pub machine: Machine,
    pub wants: Control,
}

pub const STEP: Duration = Duration::from_nanos(16_666_667);

impl Game {
    pub fn new(name: &str, way: Road) -> Self {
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

    pub fn visitor(name: &str) -> Visitor {
        let about = About { name: name.into(), is_admin: true, ..About::default() };
        Visitor { about, password: String::new(), edition: Edition::default(), trusts: None }
    }

    pub fn enter(&mut self, key: &Key, visitor: Visitor) -> usize {
        let at = self.net.place(self.guests.len() as u8 + 2);
        let client = Client::new(self.net.now, key, self.net.address(0), visitor).unwrap();
        let machine = open(&self.folder);
        self.guests.push(Guest { at, client, machine, wants: Control::default() });
        self.guests.len() - 1
    }

    pub fn call_house(&mut self, script: &str) {
        let part = self.house.program().named(script).unwrap();
        assert!(self.house.run(part, &[]));
    }

    pub fn call(&mut self, guest: usize, script: &str) {
        let machine = &mut self.guests[guest].machine;
        let part = machine.program().named(script).unwrap();
        assert!(machine.run(part, &[]));
    }

    pub fn global(&self, machine: &Machine, name: &str) -> i64 {
        let at = self.globals.iter().position(|own| own == name).unwrap();
        machine.state.globals.get(at).copied().unwrap_or(0)
    }

    pub fn of_guest(&self, guest: usize, name: &str) -> i64 {
        self.global(&self.guests[guest].machine, name)
    }

    pub fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0) as u32 {
            self.net.now += STEP;
            let now = self.net.now;
            self.net.bring(0, self.server.link());
            self.server.before(now, &mut self.house);
            step(&mut self.house, &self.rules, |machine| _ = machine.step_mission(&Level));
            self.server.after(now, &mut self.house);
            self.net.take(0, self.server.link());
            self.notes.extend(self.server.take_notes());
            (0..self.guests.len()).for_each(|guest| self.step_guest(guest));
        }
    }

    /// Goes on until something is so. What is said over the network has random parts, so nobody knows which packets
    /// get lost and how long it takes.
    pub fn run_until(&mut self, is_so: impl Fn(&Self) -> bool) {
        const MOST: u32 = 60 * 60;
        for _ in 0..MOST {
            if is_so(self) {
                return;
            }
            self.run(1.0 / 60.0);
        }
        let going: Vec<_> = self.guests.iter().map(|guest| &guest.client.going).collect();
        panic!("it is not so after a minute: {going:?}");
    }

    /// Goes on until a guest plays or has been sent away.
    pub fn run_until_settled(&mut self, guest: usize) {
        self.run_until(|game| {
            matches!(game.guests[guest].client.going, Going::Plays | Going::Over(_))
        });
    }

    /// One step of one guest.
    pub fn step_guest(&mut self, guest: usize) {
        let now = self.net.now;
        let Guest { at, client, machine, wants } = &mut self.guests[guest];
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

    /// Two who have come in and have an agent each.
    pub fn with_two(name: &str, way: Road) -> Self {
        let mut game = Self::new(name, way);
        for name in ["Ada", "Bo"] {
            game.enter(&Key::new().unwrap(), Self::visitor(name));
            let guest = game.guests.len() - 1;
            game.run_until_settled(guest);
            assert_eq!(game.guests[guest].client.going, Going::Plays);
            game.call(guest, "chooses");
            // Everybody has heard of his agent, and that it has come.
            let all = guest as i64 + 1;
            game.run_until(|game| (0..=guest).all(|own| game.of_guest(own, "$came") == all));
            game.run_until(|game| game.of_guest(guest, "$told") == 77);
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

pub fn way() -> Road {
    Road {
        delay: Duration::from_millis(40),
        spread: Duration::from_millis(20),
        lost: 0.03,
        doubled: 0.01,
    }
}
