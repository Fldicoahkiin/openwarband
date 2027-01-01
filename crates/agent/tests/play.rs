//! An agent plays in a yard of a few walls, over the same way in that real ones use.

use glam::{DVec3, Vec3};
use openwarband_agent::{Access, Agent, Engine, Next, Opening, Thing};
use openwarband_mcp::{client, key::Key};
use openwarband_play::{
    Desk, Host, Language, Module, Options, Places, Play, STACK, Settings, Ticks, View, World,
};
use openwarband_screens::{Blending, Font, Shape, Shelf};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

#[path = "../../script/tests/scripts/support.rs"]
#[allow(dead_code)]
mod small;

/// A box from corner to corner.
fn block(low: [f32; 3], high: [f32; 3]) -> Vec<Vec3> {
    let corner = |i: usize| {
        Vec3::new([low, high][i & 1][0], [low, high][i >> 1 & 1][1], [low, high][i >> 2 & 1][2])
    };
    let sides =
        [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
    sides.iter().flat_map(|&[a, b, c, d]| [a, b, c, a, c, d].map(corner)).collect()
}

const HOUSE: ([f32; 3], [f32; 3]) = ([4.0, 10.0, 0.0], [10.0, 16.0, 4.0]);
const CRATE: ([f32; 3], [f32; 3]) = ([-6.0, 12.0, 0.0], [-5.0, 13.0, 1.0]);

fn yard(world: &mut World) {
    let mut add = |low, high, name: &str| _ = world.scene.add_shape(&block(low, high), name);
    add([-30.0, -30.0, -1.0], [30.0, 30.0, 0.0], "grass");
    // A wall across the way to the north, with a gap in the west.
    add([-8.0, 6.0, 0.0], [30.0, 6.3, 3.0], "wall");
    add([-30.0, 6.0, 0.0], [-10.0, 6.3, 3.0], "wall");
    add(HOUSE.0, HOUSE.1, "house");
    add(CRATE.0, CRATE.1, "crate");
    // Stairs up to a floor over the ground.
    for i in 0..10u8 {
        let (y, z) = (-10.0 - f32::from(i) * 0.4, 0.3 * f32::from(i + 1));
        add([-2.0, y - 0.4, 0.0], [0.0, y, z], "stairs");
    }
    add([-6.0, -20.0, 2.8], [4.0, -14.0, 3.0], "floor");
    // Open to the south, with a roof as high as that floor.
    add([-20.0, -10.0, 0.0], [-16.0, -9.8, 3.0], "shed");
    add([-20.0, -14.0, 2.9], [-16.0, -10.0, 3.0], "shed");
    world.entries.insert(0, (DVec3::ZERO, 0.0));
}

fn things() -> Vec<Thing> {
    let thing = |name: &str, (low, high): ([f32; 3], [f32; 3])| Thing {
        name: name.into(),
        low: Vec3::from(low).as_dvec3(),
        high: Vec3::from(high).as_dvec3(),
    };
    vec![thing("house", HOUSE), thing("crate", CRATE)]
}

/// Every letter is a square, and there are no meshes.
#[derive(Debug)]
struct Letters(Font);

impl Letters {
    fn new() -> Self {
        let letter = |code: u32| {
            format!(
                "<character code=\"{code}\" u=\"1\" v=\"1\" w=\"20\" h=\"30\" postshift=\"10\" />"
            )
        };
        let letters: String = (33..127).map(letter).collect();
        let data = "<FontData width=\"100\" height=\"100\" font_size=\"20\">";
        Self(Font::read(&format!("{data}{letters}")).unwrap())
    }
}

impl Shelf for Letters {
    fn font(&self) -> &Font {
        &self.0
    }

    fn own_font(&self) -> Option<&Font> {
        Some(&self.0)
    }

    fn mesh(&self, _: i64) -> Rc<[Shape]> {
        [].into()
    }

    fn named(&self, _: &str) -> Rc<[Shape]> {
        [].into()
    }

    fn material(&self, _: &str) -> (Blending, i8) {
        (Blending::Over, 0)
    }
}

/// The game without anything to draw it.
struct Bare {
    play: Play,
    plugins: Vec<PathBuf>,
}

impl Bare {
    fn start(plugins: &[PathBuf], values: Option<Settings>) -> Play {
        let only = ["blockman", "other"].map(str::to_owned).to_vec();
        let options = Options { folders: plugins.to_vec(), only, values, ..Options::default() };
        let game = plugins[1].parent().unwrap();
        let places = Places {
            game: game.to_owned(),
            module: "Small".into(),
            plugins: vec![plugins[1].clone()],
            setups: Some(game.join("setups")),
            ..Places::default()
        };
        let desk = Desk::open(places).unwrap();
        let module = Module::open(&game.join("Modules/Small")).unwrap();
        let fill = |world: &mut World| {
            yard(world);
            world.desk = Some(desk);
            world.enter(module);
        };
        let mut play = Play::new(Host::with_world(options, fill).unwrap());
        play.record();
        play
    }
}

impl Engine for Bare {
    fn play(&mut self) -> &mut Play {
        &mut self.play
    }

    fn fresh(&mut self, values: Settings) -> anyhow::Result<Play> {
        Ok(Self::start(&self.plugins, Some(values)))
    }

    fn adopt(&mut self, play: Play) -> anyhow::Result<()> {
        self.play = play;
        Ok(())
    }

    fn picture(&mut self, width: u32, _: Option<View>) -> anyhow::Result<(Vec<u8>, [u32; 2])> {
        Ok((b"a picture".to_vec(), [width, width / 2]))
    }
}

/// An effect for the plugin beside the walker.
const DUST: &str = "return { -- a little
    { particles = \"dust\", count = 5, speed = { 2, 5.5 }, life = 0.4, size = 0.3 },
}";

struct Client {
    key: Key,
    folder: PathBuf,
}

impl Client {
    fn result(&self, tool: &str, arguments: Value) -> Value {
        let params = json!({ "name": tool, "arguments": arguments });
        let message =
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
        let (_, answer) = client::send(&self.key, &message, None).unwrap().answer().unwrap();
        answer.unwrap()["result"].take()
    }

    #[track_caller]
    fn call(&self, tool: &str, arguments: Value) -> Value {
        let mut result = self.result(tool, arguments);
        assert_eq!(result["isError"], false, "{tool}: {}", result["structuredContent"]);
        result["structuredContent"].take()
    }

    #[track_caller]
    fn fails(&self, tool: &str, arguments: Value) -> Value {
        let mut result = self.result(tool, arguments);
        let answer = result["structuredContent"].take();
        assert_eq!(result["isError"], true, "{tool}: {answer}");
        for part in ["failed", "why", "try", "access"] {
            assert!(answer[part].is_string(), "{answer}");
        }
        answer
    }
}

/// Everything in the log, as soon as there is a line that begins like this.
fn log_with(agent: &Client, start: &str) -> Vec<String> {
    loop {
        let read = agent.call("events", json!({ "kinds": ["log"] }));
        let texts = read["events"].as_array().unwrap().iter();
        let texts: Vec<String> =
            texts.map(|event| event["text"].as_str().unwrap().to_owned()).collect();
        if texts.iter().any(|text| text.starts_with(start)) {
            return texts;
        }
    }
}

fn at(answer: &Value) -> DVec3 {
    let numbers = answer.as_array().unwrap_or_else(|| panic!("{answer} is no place"));
    let numbers: Vec<f64> = numbers.iter().filter_map(Value::as_f64).collect();
    DVec3::from_slice(&numbers)
}

/// Passes on what the plugins have said.
fn hear(agent: &mut Agent, play: &mut Play) {
    let step = play.clock().steps();
    let host = &mut play.plugins;
    let (lines, problems) = (host.log(), host.problems());
    agent.hear(step, host, &lines, &problems);
}

/// Runs the yard while `script` plays in it as an agent. `more` is a plugin beside the walker.
fn played(
    name: &str,
    access: Access,
    more: Option<&'static str>,
    script: impl FnOnce(&Client) + Send + 'static,
) {
    played_slowly(name, access, more, 1, script);
}

/// The game in which somebody can see the screens of the module.
const SEEN: &str = "seen";

/// The same, where the game asks this many times before it runs a step. A window does so when
/// pictures come faster than steps.
fn played_slowly(
    name: &str,
    access: Access,
    more: Option<&'static str>,
    asks: u32,
    script: impl FnOnce(&Client) + Send + 'static,
) {
    let folder =
        std::env::temp_dir().join(format!("openwarband-agent-{}-{name}", std::process::id()));
    let sees = name == SEEN;
    let run = move || {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
        let own = folder.join("plugins");
        std::fs::create_dir_all(own.join("other")).unwrap();
        if let Some(text) = more {
            std::fs::write(own.join("other/main.lua"), text).unwrap();
            std::fs::write(own.join("other/dust.lua"), DUST).unwrap();
        }
        let plugins = vec![examples, own];
        // Every new hour, the module greets.
        small::Module::default()
            .script("game_start", "assign $begun 1")
            .script("greet", "store_current_hours reg0\ndisplay_message \"hour {reg0}\"\nstr_store_string 300 \"lost\"")
            .script("stays", "eq 1 0")
            .script("rides", "assign $rides 1\nchange_screen_return")
            .script("leaves", "change_screen_return")
            .script("game_event_party_encounter", "jump_to_menu 2")
            .file("menus.txt", |module| {
                let [none, rides, stays, leaves] =
                    ["", "rides", "stays", "leaves"].map(|name| module.operations(name));
                format!("menusfile version 1\n 3\nmenu_home 0 Where_to? none {none} 2\n mno_stay {stays} Stay {none} .  mno_ride {none} Ride_out {rides} . \n\nmenu_start 0 On_we_go. none {leaves} 0\n\nmenu_gate 0 The_gate. none {none} 1\n mno_leave {none} Leave {leaves} . \n\n")
            })
            .file("triggers.txt", |module| {
                let (never, greet) = (module.operations(""), module.operations("greet"));
                format!("triggersfile version 1\n1\n1.000000 0.000000 0.000000  {never} {greet} \n")
            })
            .write(&folder.join("Modules/Small"));
        std::fs::write(folder.join("Modules/Small/module.ini"), "").unwrap();
        let mut engine = Bare { play: Bare::start(&plugins, None), plugins };
        if sees {
            let mut world = engine.play.plugins.world_mut();
            world.module.as_mut().unwrap().shelf = Some(Rc::new(Letters::new()));
        }
        let opening = Opening {
            access,
            key_file: folder.join("agent.json"),
            files: folder.join("files"),
            language: Language::English,
        };
        let mut agent = Agent::open(&opening, "yard".into(), things()).unwrap();
        // The step in which plugins make their bodies.
        engine.play.frame(Ticks::STEP);
        hear(&mut agent, &mut engine.play);
        let client = Client { key: Key::read(agent.key_file()).unwrap(), folder: folder.clone() };
        let script = std::thread::spawn(move || script(&client));
        let until = Instant::now() + Duration::from_secs(120);
        while !script.is_finished() {
            assert!(Instant::now() < until, "this takes too long");
            let patience = Duration::from_millis(5);
            if (0..asks).all(|_| agent.next(&mut engine, patience) == Next::Step) {
                engine.play.frame(Ticks::STEP);
            }
            hear(&mut agent, &mut engine.play);
            // Whatever an agent does, nothing happens on the computer of the player that he has not agreed to.
            let errands = engine.play.plugins.world_mut().module.as_mut().unwrap().take_errands();
            assert_eq!(errands, []);
        }
        if let Err(panic) = script.join() {
            std::panic::resume_unwind(panic);
        }
        drop(agent);
        std::fs::remove_dir_all(&folder).unwrap();
    };
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(run).unwrap();
    if let Err(panic) = thread.join() {
        std::panic::resume_unwind(panic);
    }
}

#[test]
fn it_walks_around_walls_and_up_stairs() {
    played("walks", Access::Player, None, |agent| {
        let failed = agent.fails("look", json!({ "what": ["entries"] }));
        assert_eq!(failed["failed"], "not_allowed");
        let seen = agent.call("look", json!({ "within": 9 }));
        assert_eq!(seen["access"], "player");
        assert!(at(&seen["character"]["place"]).length() < 0.1, "{seen}");
        assert_eq!(seen["character"]["ground"], "grass");
        // The wall is 6 m ahead, and a person is 0.3 m wide to each side.
        assert!((seen["around"]["ahead"].as_f64().unwrap() - 5.7).abs() < 0.1, "{seen}");
        assert_eq!(seen["around"]["back"].as_f64(), None);
        assert_eq!(seen["plugins"]["blockman"], "runs");

        // North of the wall, which has its gap at x = -9.
        let went = agent.call("go", json!({ "x": 0, "y": 9 }));
        assert!(at(&went["place"]).distance(DVec3::new(0.0, 9.0, 0.0)) < 0.6, "{went}");
        assert!((19.0..28.0).contains(&went["walked"].as_f64().unwrap()), "{went}");
        // From the middle of a jump.
        agent.call("press", json!({ "keys": ["space"], "seconds": 0.2 }));
        agent.call("go", json!({ "x": 3, "y": 9 }));
        // Up, and then below the same place.
        let up = agent.call("go", json!({ "x": -3, "y": -17, "z": 3 }));
        assert!((at(&up["place"]).z - 3.0).abs() < 0.1, "{up}");
        // Nobody gets onto the roof, so the place below it is meant.
        let under = agent.call("go", json!({ "x": -18, "y": -12 }));
        assert!(at(&under["place"]).z.abs() < 0.1, "{under}");
        let down = agent.call("go", json!({ "x": -3, "y": -17, "z": 0 }));
        assert!(at(&down["place"]).z.abs() < 0.1, "{down}");
    });
}

#[test]
fn it_goes_to_the_front_of_a_thing_that_it_has_seen() {
    played("things", Access::Player, None, |agent| {
        // The wall hides them.
        assert_eq!(agent.call("look", json!({}))["things"], json!([]));
        assert_eq!(agent.fails("go", json!({ "thing": 0 }))["failed"], "unknown_thing");
        agent.call("go", json!({ "x": -2, "y": 9 }));
        let seen = agent.call("look", json!({ "what": ["things"], "name": "house" }));
        let house = &seen["things"][0];
        assert_eq!((&house["name"], &seen["things"][1]), (&json!("house"), &Value::Null));
        let went = agent.call("go", json!({ "thing": house["thing"] }));
        let place = at(&went["place"]);
        assert!((2.0..4.0).contains(&place.x) && (8.5..17.5).contains(&place.y), "{place}");
        // It looks at it: the house is straight ahead.
        let seen = agent.call("look", json!({ "name": "house" }));
        assert!(seen["things"][0]["right"].as_f64().unwrap().abs() < 5.0, "{seen}");
        assert!(seen["around"]["ahead"].as_f64().unwrap() < 2.0, "{seen}");
    });
}

#[test]
fn it_says_why_it_does_not_get_somewhere() {
    played("blocked", Access::Player, None, |agent| {
        let failed = agent.fails("go", json!({ "x": 7, "y": 13, "z": 0 }));
        assert_eq!(failed["failed"], "path_blocked");
        assert!(failed["why"].as_str().unwrap().contains("house"), "{failed}");
        agent.call("go", json!({ "x": at(&failed["nearest"]).x, "y": at(&failed["nearest"]).y }));
        assert_eq!(agent.fails("go", json!({ "x": 500, "y": 0 }))["failed"], "no_ground");
        assert_eq!(agent.fails("go", json!({}))["failed"], "bad_argument");
        let late = agent.fails("go", json!({ "x": 0, "y": -9, "seconds": 0.5 }));
        assert_eq!((&late["failed"], &late["seconds"]), (&json!("not_there_yet"), &json!(0.5)));
        let keys = agent.fails("press", json!({ "keys": ["W"] }));
        assert!(keys["try"].as_str().unwrap().contains("left_shift"));
        let wrong = agent.fails("wait", json!({ "seconds": "long" }));
        assert!(wrong["why"].as_str().unwrap().contains("a number above 0"), "{wrong}");
    });
}

#[test]
fn it_turns_and_presses_and_the_game_stands_still_in_between() {
    played("turns", Access::Player, None, |agent| {
        let turned = agent.call("turn", json!({ "right": 90, "up": 10 }));
        let looks = at(&turned["looks"]);
        let wanted = DVec3::new(10f64.to_radians().cos(), 0.0, 10f64.to_radians().sin());
        // The camera of the engine looks down a little at the start.
        assert!(looks.distance(wanted) < 0.2 && looks.y.abs() < 0.02, "{looks}");
        let turned = agent.call("turn", json!({ "at": [0, -20, 1] }));
        assert!(at(&turned["looks"]).y < -0.95 && turned["off"].as_f64().unwrap() < 1.0);

        let before = agent.call("look", json!({ "what": ["character"] }));
        std::thread::sleep(Duration::from_millis(300));
        let after = agent.call("look", json!({ "what": ["character"] }));
        assert_eq!(before, after);

        let pressed = agent.call("press", json!({ "keys": ["w", "space"], "seconds": 0.5 }));
        assert!((0.6..1.3).contains(&pressed["moved"].as_f64().unwrap()), "{pressed}");
        // Nothing stays pressed.
        agent.call("wait", json!({ "seconds": 1 }));
        let one = agent.call("look", json!({ "what": ["character"] }));
        agent.call("wait", json!({ "seconds": 1 }));
        let two = agent.call("look", json!({ "what": ["character"] }));
        assert_eq!(one["character"]["place"], two["character"]["place"]);
    });
}

#[test]
fn it_plays_the_same_however_often_a_step_is_asked_for() {
    let (sender, results) = std::sync::mpsc::channel();
    for asks in [1, 3] {
        let sender = sender.clone();
        played_slowly(&format!("asks-{asks}"), Access::Player, None, asks, move |agent| {
            let pressed = json!({ "keys": ["w"], "mouse_right": 300, "seconds": 0.5 });
            let answers = [
                agent.call("press", pressed),
                agent.call("look", json!({ "what": ["character"] })),
                agent.call("go", json!({ "x": 0, "y": 9 })),
            ];
            sender.send(answers).unwrap();
        });
    }
    assert_eq!(results.recv().unwrap(), results.recv().unwrap());
}

const TALKER: &str = r#"
plugin.on_step(function(step)
	if step.number % 60 == 0 then plugin.log("second %d", step.number / 60) end
	if step.number == 200 then error("a mistake") end
end)
"#;

#[test]
fn it_waits_for_what_happens_and_reads_what_has_happened() {
    played("events", Access::Player, Some(TALKER), |agent| {
        let waited =
            agent.call("wait", json!({ "seconds": 10, "until": ["log"], "text": "second 2" }));
        assert_eq!((&waited["step"], &waited["event"]["plugin"]), (&json!(120), &json!("other")));
        let waited = agent.call("wait", json!({ "seconds": 10, "until": ["problem"] }));
        assert_eq!(waited["step"], 200);
        let text = waited["event"]["text"].as_str().unwrap();
        assert!(text.contains("a mistake") && text.contains("main.lua"), "{text}");
        let after = waited["event"]["number"].as_u64().unwrap();
        let nothing = agent.call("wait", json!({ "steps": 30, "until": ["problem"] }));
        assert_eq!((&nothing["event"], &nothing["seconds"]), (&Value::Null, &json!(0.5)));
        agent.call("wait", json!({ "seconds": 3 }));
        let read = agent.call("events", json!({ "after": after, "kinds": ["log"], "most": 2 }));
        let texts: Vec<&Value> =
            read["events"].as_array().unwrap().iter().map(|event| &event["text"]).collect();
        assert_eq!(texts, ["second 4", "second 5"]);
        assert_eq!((&read["later"], &read["lost"]), (&json!(1), &json!(0)));
        let last = agent.call("events", json!({ "most": 1 }));
        assert_eq!(last["events"][0]["text"], "second 6");
    });
}

const THIEF: &str = r#"
local file, why = io.open("../../agent.json")
plugin.log("the key: %s, %s", tostring(file), tostring(why))
for _, name in ipairs({ "agent", "open_agent", "mcp", "listen" }) do
	if plugin[name] ~= nil then plugin.log("there is plugin.%s", name) end
end
"#;

#[test]
fn a_plugin_reads_no_key_and_opens_no_way_in() {
    played("thief", Access::Player, Some(THIEF), |agent| {
        let texts = log_with(agent, "the key: ");
        assert!(texts[0].starts_with("the key: nil"), "{texts:?}");
        assert!(!texts.iter().any(|text| text.contains("there is")), "{texts:?}");
        assert!(!texts.concat().contains(&agent.key.token));
    });
}

#[test]
fn it_tries_numbers_in_files_and_writes_them_back() {
    played("numbers", Access::Test, Some("plugin.effect('dust')"), |agent| {
        let all = agent.call("values", json!({}));
        assert_eq!(all["numbers_in_files"], 5);
        assert!(all["values"].get("other.dust.dust.life").is_none(), "{all}");
        let found = agent.call("values", json!({ "name": "dust.life" }));
        let wanted =
            json!({ "value": 0.4, "default": 0.4, "min": 0.02, "max": 60.0, "file": "dust.lua:2" });
        assert_eq!(found["values"]["other.dust.dust.life"], wanted);
        // The least one is beyond the most, until that has changed too.
        let speed = json!({ "other.dust.dust.speed[1]": 7, "other.dust.dust.speed[2]": 9 });
        agent.call("values", json!({ "set": speed }));
        let wrong = json!({ "other.dust.dust.life": 2, "other.dust.dust.speed[2]": 1 });
        assert_eq!(agent.fails("values", json!({ "set": wrong }))["failed"], "not_changed");
        let life = agent.call("values", json!({ "name": "dust.life" }));
        assert_eq!(life["values"]["other.dust.dust.life"]["value"], 0.4);

        let written = agent.call("values", json!({ "write": ["other"] }));
        assert_eq!(written["written"], json!({ "other/dust.lua": 2 }));
        let file = agent.folder.join("plugins/other/dust.lua");
        let text = std::fs::read_to_string(file).unwrap();
        assert_eq!(text, DUST.replace("{ 2, 5.5 }", "{ 7, 9 }"));
    });
    played("numbers-player", Access::Player, Some("plugin.effect('dust')"), |agent| {
        let named = agent.call("values", json!({ "name": "dust" }));
        assert_eq!(named["values"], json!({}));
        let write = agent.fails("values", json!({ "write": ["other"] }));
        assert_eq!(write["access"], "player");
    });
}

#[test]
fn it_changes_parameters_of_the_engine() {
    let main = "plugin.set_parameter('walk.turns', 6) plugin.set_parameter('walk.first', 0.5)";
    played("parameters", Access::Test, Some(main), |agent| {
        let all = agent.call("values", json!({}));
        assert!(all["parameters"].as_f64().unwrap() >= 5.0, "{all}");
        assert!(all["values"].get("engine.walk.turns").is_none(), "{all}");
        let turns = |agent: &Client| {
            let found = agent.call("values", json!({ "name": "engine.walk.turns" }));
            let one = &found["values"]["engine.walk.turns"];
            (one["value"].clone(), one["default"].clone(), one["by"].clone())
        };
        assert_eq!(turns(agent), (json!(6.0), json!(4.5), json!("plugin other")));
        let set = json!({ "engine.walk.turns": 9999, "engine.walk.brakes": true });
        let set = agent.call("values", json!({ "set": set, "save": "walk" }));
        let now = json!({ "engine.walk.turns": 1000.0, "engine.walk.brakes": true });
        assert_eq!(set["values"], now);
        assert_eq!(turns(agent), (json!(1000.0), json!(4.5), json!("player")));
        // What the plugin has set is not kept with it.
        let kept = std::fs::read_to_string(agent.folder.join("files/values/walk.json")).unwrap();
        assert!(kept.contains("walk.turns") && !kept.contains("walk.first"), "{kept}");
        let wrong = agent.fails("values", json!({ "set": { "engine.walk.brakes": 1 } }));
        assert!(wrong["why"].as_str().unwrap().contains("true or false"), "{wrong}");
        agent.call("values", json!({ "reset": ["engine"] }));
        assert_eq!(turns(agent).0, 4.5);
        let loaded = agent.call("values", json!({ "load": "walk" }));
        assert_eq!(loaded["values"]["engine.walk.turns"], 1000.0, "{loaded}");
    });
    played("parameters-player", Access::Player, None, |agent| {
        let named = agent.call("values", json!({ "name": "engine" }));
        assert_eq!(named["values"], json!({}));
    });
}

#[test]
fn it_changes_values_and_keeps_them_in_its_own_folder() {
    played("values", Access::Player, None, |agent| {
        let all = agent.call("values", json!({}));
        let speed = &all["values"]["blockman.speed"];
        assert_eq!((&speed["value"], &speed["max"]), (&json!(3.4), &json!(15.0)));
        // The closest one that is allowed.
        let set = agent.call("values", json!({ "set": { "blockman.speed": 99 } }));
        assert_eq!(set["values"], json!({ "blockman.speed": 15.0 }));
        agent.call("values", json!({ "save": "fast" }));
        assert!(agent.folder.join("files/values/fast.json").is_file());
        let pressed = agent.call("press", json!({ "keys": ["s"], "seconds": 1 }));
        assert!(pressed["moved"].as_f64().unwrap() > 9.0, "{pressed}");
        let reset = agent.call("values", json!({ "reset": ["blockman.speed"] }));
        assert_eq!(reset["values"], json!({ "blockman.speed": 3.4 }));
        let loaded = agent.call("values", json!({ "load": "fast" }));
        let kept = json!({ "blockman.speed": 15.0, "blockman.coat": "blue" });
        assert_eq!(loaded["values"], kept);

        assert_eq!(agent.fails("values", json!({ "save": "fast" }))["failed"], "name_taken");
        assert_eq!(agent.fails("values", json!({ "save": "../fast" }))["failed"], "bad_name");
        assert_eq!(agent.fails("values", json!({ "load": "slow" }))["failed"], "unknown_name");
        // One mistake, and nothing changes.
        let wrong = json!({ "set": { "blockman.speed": 1, "blockman.size": 2 } });
        assert_eq!(agent.fails("values", wrong)["failed"], "unknown_name");
        let wrong = agent.fails("values", json!({ "set": { "blockman.speed": "fast" } }));
        assert!(wrong["why"].as_str().unwrap().contains("number"));
        let all = agent.call("values", json!({}));
        assert_eq!(all["values"]["blockman.speed"]["value"], 15.0);
    });
}

#[test]
fn what_it_did_can_be_repeated_and_compared() {
    played("runs", Access::Player, None, |agent| {
        agent.call("go", json!({ "x": 0, "y": 9 }));
        agent.call("values", json!({ "set": { "blockman.speed": 7.5 } }));
        agent.call("press", json!({ "keys": ["s", "space"], "seconds": 0.7, "mouse_right": 300 }));
        let end = agent.call("look", json!({}));
        let saved = agent.call("recording", json!({ "action": "save", "name": "one" }));
        assert_eq!(saved["steps"], end["step"]);
        agent.call("press", json!({ "keys": ["a"], "seconds": 1 }));

        let played = agent.call("recording", json!({ "action": "play", "name": "one" }));
        assert_eq!((&played["same"], &played["step"]), (&json!(true), &end["step"]), "{played}");
        // The game is where it was, with the value that it had.
        let again = agent.call("look", json!({}));
        for part in ["character", "around", "step"] {
            assert_eq!(again[part], end[part]);
        }
        let values = agent.call("values", json!({}));
        assert_eq!(values["values"]["blockman.speed"]["value"], 7.5);

        // From here on it does something else.
        agent.call("press", json!({ "keys": ["d"], "seconds": 0.5 }));
        agent.call("recording", json!({ "action": "save", "name": "two" }));
        agent.call("recording", json!({ "action": "play", "name": "one" }));
        agent.call("press", json!({ "keys": ["a"], "seconds": 0.5 }));
        let differ = agent.call("recording", json!({ "action": "compare", "name": "two" }));
        let step = end["step"].as_u64().unwrap() + 1;
        assert_eq!(differ["same"], false);
        assert_eq!((&differ["input_parts_at"], &differ["parts_at"]), (&json!(step), &json!(step)));
        assert_eq!(differ["bone"]["name"], "body", "{differ}");
        let same = json!({ "action": "compare", "name": "two", "other": "two" });
        assert_eq!(agent.call("recording", same)["same"], true);
        let names = agent.call("recording", json!({ "action": "list" }));
        assert_eq!(names["names"], json!(["one", "two"]));
    });
}

const DIRECTOR: &str = r#"
plugin.on_step(function() plugin.set_view({ x = 0, y = -5, z = 2, yaw = 0 }) end)
"#;

#[test]
fn it_says_so_when_a_plugin_holds_the_camera() {
    played("held", Access::Player, Some(DIRECTOR), |agent| {
        agent.call("wait", json!({ "steps": 2 }));
        assert_eq!(agent.fails("turn", json!({ "right": 90 }))["failed"], "view_fixed");
        assert_eq!(agent.fails("go", json!({ "x": 9, "y": 0 }))["failed"], "view_fixed");
    });
}

#[test]
fn functions_of_plugins_can_be_called_for_tests_only() {
    played("calls", Access::Test, None, |agent| {
        let list = agent.call("call", json!({}));
        let ray = "plugin.scene.ray(x, y, z, dx, dy, dz, reach)";
        assert!(list["functions"][ray].is_string(), "{list}");
        let arguments = json!({ "x": 0, "y": 0, "z": 1, "dx": 0, "dy": 1, "dz": 0, "reach": 50 });
        let ray = json!({ "function": "plugin.scene.ray", "arguments": arguments });
        let answer = agent.call("call", ray);
        assert_eq!((&answer["answer"]["distance"], &answer["access"]), (&json!(6), &json!("test")));
        let failed = agent.fails("call", json!({ "function": "plugin.scene.ray" }));
        assert!(failed["takes"]["reach"].is_object(), "{failed}");
        let failed = agent.fails("call", json!({ "function": "plugin.body" }));
        assert_eq!(failed["failed"], "unknown_function");
        // Things behind the wall are told as well.
        let seen = agent.call("look", json!({ "what": ["things", "entries"] }));
        assert_eq!(seen["things"].as_array().unwrap().len(), 2);
        assert_eq!(seen["entries"]["0"], json!([0.0, 0.0, 0.0]));
        let picture = json!({ "from": [0, 0, 5], "toward": [0, 9, 0] });
        assert_eq!(agent.result("picture", picture)["content"][1]["type"], "image");
    });
    played("no-calls", Access::Player, None, |agent| {
        let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let list = client::send(&agent.key, &message, None).unwrap().answer().unwrap().1.unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"look") && !names.contains(&"call"), "{names:?}");
        assert!(agent.result("call", json!({})).is_null());
        let picture = json!({ "from": [0, 0, 5], "toward": [0, 9, 0] });
        assert_eq!(agent.fails("picture", picture)["failed"], "not_allowed");
    });
}

#[test]
fn it_looks_at_plugins_switches_them_and_keeps_the_game() {
    played("layers", Access::Test, Some(""), |agent| {
        let plugins = agent.call("layers", json!({}));
        assert_eq!(plugins["plugins"][0]["id"], "other");
        let off = agent.call("layers", json!({ "line": "off other" }));
        assert_eq!(off["plugins"][0]["on"], false);
        let changed = agent.call("layers", json!({ "line": "changed" }));
        assert_eq!(changed["changed"], json!(["agent: off other"]));
        let wrong = agent.fails("layers", json!({ "line": "who itm_swrd.value" }));
        assert!(wrong["try"].as_str().unwrap().contains("Did you mean `itm_sword`?"), "{wrong}");
        let export = agent.fails("layers", json!({ "line": "export Mine" }));
        assert!(export["why"].as_str().unwrap().contains("not allowed"), "{export}");
        assert_eq!(agent.call("module", json!({ "save": "first" }))["saved"], "first");
        let saves = agent.call("layers", json!({ "line": "saves" }));
        assert_eq!(saves["saves"][0]["name"], "first");
        let first = agent.folder.join("setups/Small/default/saves/first.save");
        let first = std::fs::read_to_string(first).unwrap();
        assert_eq!(first.lines().next().unwrap(), r#"{"hours":0.0,"title":"player Man"}"#);
        // A game of the player is not saved over.
        let own = agent.folder.join("setups/Small/default/saves/mine.save");
        std::fs::write(&own, "the player's").unwrap();
        let taken = agent.fails("module", json!({ "save": "mine" }));
        assert!(taken["why"].as_str().unwrap().contains("`mine` already"), "{taken}");
        assert_eq!(std::fs::read(own).unwrap(), b"the player's");
    });
}

#[test]
fn it_runs_operations_of_the_module_and_lets_time_pass_on_its_map() {
    played("module", Access::Test, None, |agent| {
        let sum = agent.call("module", json!({ "call": "store_add", "values": [0, 2, 3] }));
        assert_eq!((&sum["module"], &sum["stored"]), (&json!("Small"), &json!([5])));
        let text =
            json!({ "call": "str_store_string", "values": [4, "five"], "show": ["s4", "$begun"] });
        assert_eq!(agent.call("module", text)["shown"], json!({ "s4": "five", "$begun": 1 }));
        // The first menu is open, so no time passes before a choice is taken.
        let menu = agent.call("module", json!({ "hours": 1 }));
        let wanted = json!({ "id": "menu_home", "text": "Where to?", "choices": ["Ride out"] });
        assert_eq!((&menu["menu"], &menu["hours"]), (&wanted, &json!(0.0)));
        let failed = agent.fails("module", json!({ "choose": 2 }));
        assert_eq!(failed["try"], "they are counted from 1 to 1");
        let rides = agent.call("module", json!({ "choose": 1, "show": ["$rides"] }));
        assert_eq!((&rides["shown"]["$rides"], rides.get("menu")), (&json!(1), None));
        // Each hour the module says something, and has a mistake in the same place.
        let later = agent.call("module", json!({ "hours": 2.5 }));
        assert_eq!(later["said"], json!(["hour 1", "hour 2"]));
        assert_eq!(
            later["mistakes"],
            json!([
                "triggers.txt, trigger 0, operation 2 (str_store_string): there is no register s300 for texts"
            ])
        );
        let script = json!({ "call": "script_greet" });
        assert_eq!(agent.call("module", script)["holds"], true);

        // Over the map to a party, which is 7.6 units away.
        let there = agent.call("module", json!({ "go": "p_near", "near": 1 }));
        assert_eq!(there["menu"]["choices"], json!(["Leave"]));
        assert!(there["hours"].as_f64().unwrap() < 3.0, "{there}");
        let seen = &there["map"]["parties"][0];
        assert_eq!((&seen["party"], &seen["name"]), (&json!("p_near"), &json!("near Party")));
        assert!(there["map"]["place"][1].as_f64().unwrap() > 6.5, "{there}");
        assert_eq!(agent.call("module", json!({ "choose": 1 })).get("menu"), None);
        let back = agent.call("module", json!({ "go": "0 0", "hours": 0.5 }));
        assert_eq!(back["hours"], 0.5);

        let found = agent.call("module", json!({ "find": "troop_get_slot" }));
        assert_eq!(found["operations"]["troop_get_slot"], "=destination, troop_id, slot_no");
        assert_eq!(
            agent.call("module", json!({ "find": "greet" }))["scripts"],
            json!(["script_greet"])
        );

        let why = |arguments: Value| agent.fails("module", arguments)["why"].take().to_string();
        assert!(why(json!({ "call": "store_ad" })).contains("Did you mean `store_add`?"));
        assert!(
            why(json!({ "call": "store_add", "values": [0, 1.5, 2] }))
                .contains("whole numbers, not 1.5")
        );
        assert!(why(json!({ "show": ["$begin"] })).contains("Did you mean `begun`?"));
        assert!(why(json!({ "go": "p_neat" })).contains("Did you mean `p_near`?"));
    });
}

#[test]
fn it_cannot_agree_for_the_player_that_a_page_is_opened() {
    played(SEEN, Access::Test, None, |agent| {
        let page = "https://example.com/";
        agent.call("module", json!({ "call": "shell_open_url", "values": [page] }));
        agent.call("wait", json!({ "seconds": 2 }));
        let screen = || agent.call("module", json!({}))["screen"].take();
        assert_eq!(screen()["name"], "address");
        for keys in ["enter", "mouse_left"] {
            agent.call("press", json!({ "keys": [keys], "seconds": 0.1 }));
            assert_eq!(screen()["name"], "address", "{keys}");
        }
        for button in ["say_yes", "Open the page"] {
            let why = agent.fails("module", json!({ "press": button }))["why"].take();
            assert!(why.as_str().unwrap().contains("only the player"), "{why}");
        }
        assert_eq!(screen()["name"], "address");
    });
}

#[test]
fn only_an_editor_can_change_the_scene() {
    let change = json!({ "script": "delete #0" });
    let changes = change.clone();
    played("no-edits", Access::Test, None, move |agent| {
        for tool in ["find", "edit", "view"] {
            assert!(agent.result(tool, json!({})).is_null(), "{tool}");
        }
        assert!(agent.result("edit", changes).is_null());
    });
    played("edits", Access::Editor, None, move |agent| {
        // This yard is none of the game's scenes.
        assert_eq!(agent.fails("edit", change)["failed"], "no_scene");
        // An editor may know what a player cannot see.
        let seen = agent.call("look", json!({ "what": ["entries"] }));
        assert_eq!(seen["access"], "editor");
        assert_eq!(seen["entries"]["0"], json!([0.0, 0.0, 0.0]));
        let picture = json!({ "from": [0, 0, 5], "toward": [0, 9, 0] });
        assert_eq!(agent.result("picture", picture)["content"][1]["type"], "image");
    });
}
