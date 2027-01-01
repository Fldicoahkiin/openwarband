//! How an agent plays a campaign: menus, talks, the making of a character, and the numbers of things in the tables.

use crate::support::{Game, named};
use serde_json::{Value, json};

pub async fn module(game: &Game, arguments: Value) -> Value {
    game.call("module", arguments).await
}

pub async fn call(game: &Game, name: &str, values: &[i64]) -> Value {
    module(game, json!({ "call": name, "values": values })).await
}

/// The number of something in a table of the module, by its name.
pub fn number(module: &str, table: &str, name: &str) -> i64 {
    let file = named("OPENWARBAND_GAME").join("Modules").join(module).join(table);
    let text = String::from_utf8_lossy(&std::fs::read(file).unwrap()).into_owned();
    let kind = &name[..name.find('_').unwrap() + 1];
    // Parties have three numbers before their names.
    let word = |line: &str| {
        let mut words = line.split_whitespace().take(4);
        words.find(|own| own.starts_with(kind)).map(str::to_owned)
    };
    let at = text.lines().filter_map(word).position(|own| own == name);
    at.unwrap_or_else(|| panic!("there is no {name}")) as i64
}

/// What the game says under this name, up to where a number or a name is put in: a choice of a menu (`mno_`), a line of a
/// talk (`dlga_`), or words of the windows (`ui_`). No sentence of the game stands in the tests.
pub fn says(module: &str, name: &str) -> String {
    let game = named("OPENWARBAND_GAME");
    let read = |file: std::path::PathBuf| {
        String::from_utf8_lossy(&std::fs::read(file).unwrap()).into_owned()
    };
    let up_to_a_value = |text: &str| {
        let end = text.find(['{', '%']).unwrap_or(text.len());
        text[..end].trim().to_owned()
    };
    if name.starts_with("ui_") {
        let words = read(game.join("languages/en/ui.csv"));
        let line = words.lines().find_map(|line| line.split_once('|').filter(|own| own.0 == name));
        return up_to_a_value(line.unwrap_or_else(|| panic!("there is no {name}")).1);
    }
    // Two numbers of a line of a talk stand before its conditions.
    let (file, before) =
        if name.starts_with("dlga_") { ("conversation.txt", 2) } else { ("menus.txt", 0) };
    let table = read(game.join("Modules").join(module).join(file));
    let mut words = table.split_whitespace().skip_while(|word| *word != name).skip(1 + before);
    let mut number = || words.next().and_then(|word| word.parse::<usize>().ok());
    // Each condition is an operation, how many values it takes, and those.
    let conditions = number().unwrap_or_else(|| panic!("there is no {name}"));
    for _ in 0..conditions {
        number().unwrap();
        let values = number().unwrap();
        (0..values).for_each(|_| _ = number());
    }
    up_to_a_value(&words.next().unwrap().replace('_', " "))
}

/// Which choice of a menu leads to the map: the first one while a campaign begins, and later the last one, which
/// leaves.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    First,
    Last,
}

/// How often the player waits five seconds for a fight to be over.
const PATIENCE: u32 = 15;

/// Makes a character as the player would, if the window for that is open: whatever can be learnt, until no point
/// is left, and a name.
pub async fn make_character(game: &Game, told: &Value) {
    let mut screen = told["screen"].clone();
    while screen["name"] == "character" {
        let buttons = || screen["buttons"].as_array().into_iter().flatten();
        let can = |name: &str| {
            let mut can = buttons().filter(|button| button["press"] == name);
            can.find(|button| button["off"] != true).map(|button| button["line"].clone())
        };
        let learn = ["raise_attribute", "raise_skill"];
        let learn = learn.iter().find_map(|name| Some((*name, can(name)?)));
        let press = match learn {
            Some((name, line)) => json!({ "press": name, "line": line.as_u64().unwrap_or(1) }),
            None => json!({ "write": { "name": "Ada" }, "press": "done" }),
        };
        screen = game.call("module", press).await["screen"].clone();
    }
}

/// Takes one choice of each menu, goes on in each talk, and stays in each scene until it is over, up to the moment at
/// which the player is on the map with nothing over it.
pub async fn to_the_map(game: &Game, takes: Takes) {
    // How often he has waited in the present scene.
    let mut waited = 0;
    // Nothing was there the last time. What a script has asked for opens with the next step.
    let mut is_quiet = false;
    for _ in 0..200 {
        let told = module(game, json!({ "call": "get_player_agent_no", "values": [0] })).await;
        let choices = told["menu"]["choices"].as_array().map_or(1, Vec::len);
        if told["talk"].is_object() {
            module(game, json!({ "choose": 1 })).await;
        } else if told["stored"][0].as_i64().is_some_and(|agent| agent >= 0) {
            waited += 1;
            if waited == PATIENCE {
                // Nobody has attacked him, so somebody waits for him.
                let call = json!({ "call": "agent_get_troop_id", "values": [0, 1] });
                let troop = module(game, call).await["stored"][0].clone();
                let call = json!({ "call": "start_mission_conversation", "values": [troop] });
                module(game, call).await;
            } else if waited > 2 * PATIENCE {
                // What he has to do here is not for him.
                module(game, json!({ "call": "finish_mission", "values": [0] })).await;
            } else if waited > PATIENCE {
                game.call("press", json!({ "keys": ["tab"] })).await;
            }
            game.call("wait", json!({ "seconds": 5 })).await;
        } else if told["menu"]["id"] == "menu_simple_encounter" {
            // Whoever stops him on his way lets him go.
            let met = json!({ "call": "store_encountered_party", "values": [0] });
            let met = module(game, met).await["stored"][0].clone();
            module(game, json!({ "call": "party_ignore_player", "values": [met, 48] })).await;
            module(game, json!({ "call": "change_screen_return" })).await;
        } else if ["inventory", "party"].contains(&told["screen"]["name"].as_str().unwrap_or("")) {
            // He takes nothing along.
            module(game, json!({ "press": "done" })).await;
        } else if told["screen"]["name"] == "character" {
            make_character(game, &told).await;
        } else if told["screen"]["name"].as_str().is_some_and(|name| name.parse::<i64>().is_ok()) {
            // A presentation of the module. Some characters choose a banner behind the last menu, and the window in
            // which they are made comes after that.
            let buttons = told["screen"]["buttons"].as_array().unwrap();
            let goes_on = |button: &&Value| {
                let text = button["text"].as_str().unwrap_or("").to_lowercase();
                ["done", "continue", "start", "accept"].iter().any(|word| text.starts_with(word))
            };
            let done = buttons.iter().rev().find(goes_on).map(|button| button["text"].clone());
            let ends = json!({ "call": "presentation_set_duration", "values": [0] });
            module(game, done.map_or(ends, |text| json!({ "press": text }))).await;
        } else if told["menu"].is_object() {
            waited = 0;
            module(game, json!({ "choose": if takes == Takes::First { 1 } else { choices } }))
                .await;
        } else if is_quiet {
            return;
        }
        is_quiet = told["menu"].is_null()
            && told["talk"].is_null()
            && told["screen"]["name"].as_str().is_none_or(|name| name == "messages");
        // Scenes are loaded, and left, between two steps.
        game.call("wait", json!({ "steps": 3 })).await;
    }
    let events = game.call("events", json!({ "after": 0 })).await;
    panic!("the menus come to no end: {events}");
}
