//! An agent plays a campaign through the windows of things and of the party: it buys something in a town and wears it,
//! hires, sends people up in rank, fights, takes along whom and what is left behind, dresses a companion, sells its
//! prisoners, and finds all of that again in a saved game.
//!
//! Needs `OPENWARBAND_GAME`, a graphics card, and `cargo build -p openwarband-mcp`. `OPENWARBAND_OUT` names a folder
//! for the pictures.

#[allow(dead_code)]
#[path = "support/campaign.rs"]
mod campaign;
#[allow(dead_code)]
mod support;

use campaign::{Takes, call, module, number, to_the_map};
use serde_json::{Value, json};
use support::{Game, named};

/// Presses a button of the uppermost screen, in this line if there are several.
async fn press(game: &Game, name: &str, line: u64) -> Value {
    module(game, json!({ "press": name, "line": line })).await
}

/// Presses a key as the player does, and says what is there then.
async fn key(game: &Game, name: &str) -> Value {
    game.call("press", json!({ "keys": [name] })).await;
    game.call("wait", json!({ "steps": 3 })).await;
    module(game, json!({})).await
}

/// Takes the choice of the menu or of the talk that has this in it.
async fn choose(game: &Game, text: &str) -> Value {
    let told = module(game, json!({})).await;
    let all = told["menu"]["choices"].as_array().or(told["talk"]["answers"].as_array());
    let all = all.unwrap_or_else(|| panic!("nothing to choose: {told}"));
    let at = all.iter().position(|own| own.as_str().unwrap().contains(text));
    let at = at.unwrap_or_else(|| panic!("no `{text}` among {all:?}"));
    module(game, json!({ "choose": at + 1 })).await
}

/// The first number that an operation stores.
async fn stored(game: &Game, name: &str, values: &[i64]) -> i64 {
    call(game, name, values).await["stored"][0].as_i64().unwrap()
}

async fn picture(game: &Game, name: &str) {
    game.call("wait", json!({ "seconds": 0.5 })).await;
    game.seen(name, "picture", json!({ "width": 1280 })).await;
}

/// The name of the window that is open.
fn window(told: &Value) -> &str {
    told["screen"]["name"].as_str().unwrap_or("")
}

/// The buttons of the uppermost screen that do this.
fn buttons<'a>(told: &'a Value, name: &str) -> Vec<&'a Value> {
    let all = told["screen"]["buttons"].as_array().into_iter().flatten();
    all.filter(|button| button["press"] == name).collect()
}

/// The row of the party that begins with this.
fn row(told: &Value, name: &str) -> String {
    let all = told["screen"]["buttons"].as_array().into_iter().flatten();
    let mut texts = all.filter_map(|button| button["text"].as_str());
    let found = texts.find(|text| text.starts_with(name));
    found.unwrap_or_else(|| panic!("no {name} in {told}")).to_owned()
}

const PLAYER: i64 = 0;
const PARTY: i64 = 0;
/// `ek_` in `header_items.py`.
const GLOVES: i64 = 7;
const BAGGAGE: i64 = 10;
/// `itp_type_hand_armor`.
const IS_GLOVE: i64 = 15;
const TOWN: &str = "p_town_6";

/// Goes to a town and opens its menu.
async fn go_to_town(game: &Game) {
    for _ in 0..20 {
        to_the_map(game, Takes::Last).await;
        let went = module(game, json!({ "go": TOWN })).await;
        if went["menu"]["id"] == "menu_town" {
            return;
        }
    }
    panic!("the town is too far away");
}

/// Buys gloves from the merchant for armour, and puts them on at once.
async fn buy_gloves(game: &Game) -> i64 {
    choose(game, "Go to the marketplace").await;
    let merchant = number("Native", "troops.txt", "trp_town_6_armorer");
    let told = choose(game, "Trade with the armor merchant").await;
    assert_eq!(window(&told), "inventory", "{told}");
    picture(game, "play-1-trade").await;
    let count = buttons(&told, "theirs").len() as i64;
    let mut found = None;
    for at in 0..count {
        let item = stored(game, "troop_get_inventory_slot", &[0, merchant, BAGGAGE + at]).await;
        if item >= 0 && stored(game, "item_get_type", &[0, item]).await == IS_GLOVE {
            found = Some((at, item));
            break;
        }
    }
    let (at, item) = found.expect("he sells gloves");
    let gold = stored(game, "store_troop_gold", &[0, PLAYER]).await;
    press(game, "theirs", at as u64 + 1).await;
    let told = press(game, "own_7", 1).await;
    let texts = told["screen"]["texts"].to_string();
    assert!(texts.contains("You must pay"), "{texts}");
    picture(game, "play-2-not-paid-yet").await;
    // It is paid for when the window closes, and Escape does not close it before that.
    assert_eq!(stored(game, "store_troop_gold", &[0, PLAYER]).await, gold);
    assert_eq!(window(&key(game, "escape").await), "inventory");
    let told = press(game, "done", 1).await;
    assert_eq!(told["menu"]["id"], "menu_town_trade", "{told}");
    assert!(stored(game, "store_troop_gold", &[0, PLAYER]).await < gold);
    assert_eq!(stored(game, "troop_get_inventory_slot", &[0, PLAYER, GLOVES]).await, item);
    item
}

/// Takes volunteers of a village along, if it has any.
async fn hire_volunteers(game: &Game) {
    let near = module(game, json!({ "near": 200 })).await;
    let parties = near["map"]["parties"].as_array().unwrap();
    let names = parties.iter().filter_map(|party| party["party"].as_str());
    let villages: Vec<_> = names.filter(|name| name.starts_with("p_village_")).collect();
    for village in villages.into_iter().take(6) {
        for _ in 0..10 {
            to_the_map(game, Takes::Last).await;
            let went = module(game, json!({ "go": village })).await;
            if went["menu"]["id"] == "menu_village" {
                break;
            }
        }
        let told = module(game, json!({})).await;
        let choices = told["menu"]["choices"].to_string();
        if !choices.contains("Recruit Volunteers") {
            continue;
        }
        let told = choose(game, "Recruit Volunteers").await;
        if told["menu"]["choices"].to_string().contains("Recruit them") {
            let told = choose(game, "Recruit them").await;
            assert_eq!(told["menu"]["id"], "menu_village", "{told}");
            return;
        }
    }
    panic!("nobody volunteers");
}

/// How many members there are of a troop.
async fn count(game: &Game, troop: i64) -> i64 {
    stored(game, "party_count_members_of_type", &[0, PARTY, troop]).await
}

/// Lets the second row, which are the volunteers, become something better, and puts another one before them.
async fn order_the_party(game: &Game) {
    let recruit = stored(game, "party_stack_get_troop_id", &[0, PARTY, 1]).await;
    // A village may have given him only one.
    call(game, "party_add_members", &[PARTY, recruit, 4]).await;
    let recruits = count(game, recruit).await;
    call(game, "party_add_xp_to_stack", &[PARTY, 1, 100_000]).await;
    let told = key(game, "p").await;
    assert_eq!(window(&told), "party", "{told}");
    let name = stored_name(game, recruit).await;
    let told = module(game, json!({ "press": row(&told, &name) })).await;
    picture(game, "play-3-party").await;
    let gold = stored(game, "store_troop_gold", &[0, PLAYER]).await;
    assert!(!buttons(&told, "promote").is_empty(), "{told}");
    press(game, "promote", 1).await;
    assert!(stored(game, "store_troop_gold", &[0, PLAYER]).await < gold);
    assert_eq!(count(game, recruit).await, recruits - 1);
    let better = stored(game, "party_stack_get_troop_id", &[0, PARTY, 2]).await;
    let name = stored_name(game, better).await;
    let told = module(game, json!({})).await;
    module(game, json!({ "press": row(&told, &name) })).await;
    press(game, "move_up", 1).await;
    assert_eq!(stored(game, "party_stack_get_troop_id", &[0, PARTY, 1]).await, better);
    let told = press(game, "done", 1).await;
    assert!(told["screen"].is_null() || window(&told) == "map", "{told}");
}

async fn stored_name(game: &Game, troop: i64) -> String {
    let told = json!({ "call": "str_store_troop_name", "values": [40, troop], "show": ["s40"] });
    module(game, told).await["shown"]["s40"].as_str().unwrap().trim().to_owned()
}

/// Meets bandits, beats them, and takes along whoever can still walk and something of what they had.
async fn beat_bandits(game: &Game) -> i64 {
    let looter = number("Native", "troops.txt", "trp_looter");
    let knight = number("Native", "troops.txt", "trp_swadian_knight");
    call(
        game,
        "troop_raise_skill",
        &[PLAYER, number("Native", "skills.txt", "skl_prisoner_management"), 5],
    )
    .await;
    call(game, "troop_raise_skill", &[PLAYER, number("Native", "skills.txt", "skl_leadership"), 5])
        .await;
    call(game, "party_add_members", &[PARTY, knight, 12]).await;
    call(game, "set_spawn_radius", &[1]).await;
    let bandits = number("Native", "party_templates.txt", "pt_looters");
    let spawned =
        json!({ "call": "spawn_around_party", "values": [PARTY, bandits], "show": ["reg0"] });
    let party = module(game, spawned).await["shown"]["reg0"].as_i64().unwrap();
    call(game, "party_add_members", &[party, looter, 20]).await;
    let mut told = module(game, json!({ "go": party.to_string() })).await;
    for _ in 0..400 {
        // Scenes are loaded, and left, between two steps.
        game.call("wait", json!({ "steps": 3 })).await;
        if told["talk"].is_object() {
            let answers = told["talk"]["answers"].as_array().unwrap().clone();
            let fights = answers.iter().position(|own| {
                let own = own.as_str().unwrap();
                own.contains("fight") || own.contains("attack") || own.contains("die")
            });
            told = module(game, json!({ "choose": fights.unwrap_or(0) + 1 })).await;
        } else if window(&told) == "party" {
            return looter;
        } else if told["menu"]["choices"].to_string().contains("Charge the enemy") {
            choose(game, "Charge the enemy").await;
            game.call("wait", json!({ "steps": 3 })).await;
            told = module(game, json!({})).await;
        } else if told["menu"].is_object() {
            told = module(game, json!({ "choose": 1 })).await;
        } else {
            game.call("wait", json!({ "seconds": 5 })).await;
            told = module(game, json!({})).await;
        }
    }
    panic!("the fight comes to no end: {told}");
}

/// Takes prisoners and loot behind a battle. The windows lead from one to the other, and then to the map.
async fn take_what_is_left(game: &Game, looter: i64) -> i64 {
    let told = module(game, json!({})).await;
    picture(game, "play-4-prisoners").await;
    let told = module(game, json!({ "press": row(&told, "Looter") })).await;
    assert!(told["screen"]["texts"].to_string().contains("Captured Enemies"), "{told}");
    press(game, "go_over", 1).await;
    press(game, "go_over", 1).await;
    let caught = stored(game, "party_count_prisoners_of_type", &[0, PARTY, looter]).await;
    assert_eq!(caught, 2);
    let told = press(game, "done", 1).await;
    assert_eq!(window(&told), "inventory", "{told}");
    picture(game, "play-5-loot").await;
    // The first place of the baggage that is free.
    let bag = buttons(&told, "bag");
    let free = bag.iter().position(|button| button["text"].is_null()).unwrap() as u64;
    press(game, "theirs", 1).await;
    press(game, "bag", free + 1).await;
    let taken = stored(game, "troop_get_inventory_slot", &[0, PLAYER, BAGGAGE + free as i64]).await;
    assert!(taken >= 0);
    press(game, "done", 1).await;
    to_the_map(game, Takes::Last).await;
    taken
}

/// Lets a companion put on a hat that the player has.
async fn dress_companion(game: &Game) -> [i64; 2] {
    let borcha = number("Native", "troops.txt", "trp_npc1");
    let hat = number("Native", "item_kinds1.txt", "itm_leather_cap");
    call(game, "party_add_members", &[PARTY, borcha, 1]).await;
    call(game, "troop_add_item", &[PLAYER, hat, 0]).await;
    let told = key(game, "p").await;
    module(game, json!({ "press": row(&told, "Borcha") })).await;
    let told = press(game, "talk_to", 1).await;
    assert_eq!(told["talk"]["with"], "trp_npc1", "{told}");
    let told = module(game, json!({})).await;
    if told["talk"]["answers"].as_array().unwrap().is_empty() {
        module(game, json!({ "choose": 1 })).await;
    }
    let told = choose(game, "Let me see your equipment").await;
    assert_eq!(window(&told), "inventory", "{told}");
    picture(game, "play-6-companion").await;
    let bag = buttons(&told, "bag");
    let at = bag.iter().position(|button| button["text"] == "Leather Cap").expect("he has a cap");
    press(game, "bag", at as u64 + 1).await;
    press(game, "their_4", 1).await;
    let told = press(game, "done", 1).await;
    // The talk goes on behind the window.
    assert_eq!(told["talk"]["with"], "trp_npc1", "{told}");
    module(game, json!({ "choose": 1 })).await;
    choose(game, "Never mind").await;
    to_the_map(game, Takes::Last).await;
    assert_eq!(stored(game, "troop_get_inventory_slot", &[0, borcha, 4]).await, hat);
    [borcha, hat]
}

/// Sells one of the prisoners to somebody who buys them, in a talk with him.
async fn sell_prisoner(game: &Game, looter: i64) {
    let broker = number("Native", "troops.txt", "trp_ransom_broker_1");
    let gold = stored(game, "store_troop_gold", &[0, PLAYER]).await;
    call(game, "change_screen_map_conversation", &[broker]).await;
    for _ in 0..10 {
        let told = module(game, json!({})).await;
        if window(&told) == "party" {
            break;
        }
        let answers = told["talk"]["answers"].to_string();
        match answers.contains("I have got prisoners to sell") {
            true => choose(game, "I have got prisoners to sell").await,
            false => module(game, json!({ "choose": 1 })).await,
        };
    }
    let told = module(game, json!({})).await;
    module(game, json!({ "press": row(&told, "Looter") })).await;
    picture(game, "play-7-sell").await;
    press(game, "go_over", 1).await;
    press(game, "done", 1).await;
    to_the_map(game, Takes::Last).await;
    assert!(stored(game, "store_troop_gold", &[0, PLAYER]).await > gold);
    assert_eq!(stored(game, "party_count_prisoners_of_type", &[0, PARTY, looter]).await, 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and openwarband-mcp"]
async fn a_campaign_goes_on_through_the_windows_of_things_and_of_the_party() {
    let setups = std::env::temp_dir().join(format!("openwarband-windows-{}", std::process::id()));
    let options = ["--campaign", "--module", "Native", "--agent", "test", "--texts", "en"];
    let options = [&options[..], &["--setups", setups.to_str().unwrap()]].concat();
    let game = Game::run(&named("OPENWARBAND_GAME"), None, &options, |_| ()).await;
    to_the_map(&game, Takes::First).await;
    // He has saved something.
    call(&game, "troop_add_gold", &[PLAYER, 5000]).await;
    go_to_town(&game).await;
    let gloves = buy_gloves(&game).await;
    hire_volunteers(&game).await;
    to_the_map(&game, Takes::Last).await;
    order_the_party(&game).await;
    let looter = beat_bandits(&game).await;
    let loot = take_what_is_left(&game, looter).await;
    let [borcha, hat] = dress_companion(&game).await;
    sell_prisoner(&game, looter).await;
    let state = async |game: &Game| {
        let mut all = vec![];
        for at in BAGGAGE..BAGGAGE + 30 {
            all.push(stored(game, "troop_get_inventory_slot", &[0, PLAYER, at]).await);
        }
        assert!(all.contains(&loot), "{all:?}");
        all.push(stored(game, "troop_get_inventory_slot", &[0, PLAYER, GLOVES]).await);
        assert_eq!(all.last(), Some(&gloves));
        all.push(stored(game, "troop_get_inventory_slot", &[0, borcha, 4]).await);
        assert_eq!(all.last(), Some(&hat));
        all.push(stored(game, "store_troop_gold", &[0, PLAYER]).await);
        all.push(stored(game, "party_count_prisoners_of_type", &[0, PARTY, looter]).await);
        for at in 0..stored(game, "party_get_num_companion_stacks", &[0, PARTY]).await {
            all.push(stored(game, "party_stack_get_troop_id", &[0, PARTY, at]).await);
            all.push(stored(game, "party_stack_get_size", &[0, PARTY, at]).await);
        }
        all
    };
    let before = state(&game).await;
    module(&game, json!({ "save": "windows" })).await;
    game.end().await;
    let again = [&options[1..], &["--load", "windows"]].concat();
    let game = Game::run(&named("OPENWARBAND_GAME"), None, &again, |_| ()).await;
    assert_eq!(state(&game).await, before);
    game.end().await;
    std::fs::remove_dir_all(setups).unwrap();
}

/// Viking Conquest has pictures of its own behind both windows, a button that shows what a troop can become, and menus
/// of towns that are presentations over a scene.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME with Viking Conquest, a graphics card and openwarband-mcp"]
async fn viking_conquest_trades_and_shows_its_troops_in_these_windows() {
    const MODULE: &str = "Viking Conquest";
    let setups = std::env::temp_dir().join(format!("openwarband-viking-{}", std::process::id()));
    let options = ["--campaign", "--module", MODULE, "--agent", "test", "--texts", "en"];
    let options = [&options[..], &["--setups", setups.to_str().unwrap()]].concat();
    let game = Game::run(&named("OPENWARBAND_GAME"), None, &options, |_| ()).await;
    // The sandbox, which begins on the map. The choice has no words of its own.
    game.call("wait", json!({ "steps": 3 })).await;
    module(&game, json!({ "press": "Wounds:", "value": 2 })).await;
    to_the_map(&game, Takes::First).await;
    assert_eq!(window(&key(&game, "i").await), "inventory");
    picture(&game, "viking-1-inventory").await;
    press(&game, "done", 1).await;

    let soldier = number(MODULE, "troops.txt", "trp_frisian_basic");
    call(&game, "party_add_members", &[PARTY, soldier, 6]).await;
    let told = key(&game, "p").await;
    module(&game, json!({ "press": row(&told, &stored_name(&game, soldier).await) })).await;
    picture(&game, "viking-2-party").await;
    press(&game, "show_upgrades", 1).await;
    game.call("wait", json!({ "steps": 3 })).await;
    let told = module(&game, json!({})).await;
    assert_eq!(told["screen"]["texts"][0], "Troop Tree", "{told}");
    picture(&game, "viking-3-troop-tree").await;
    press(&game, "Done", 1).await;
    game.call("wait", json!({ "steps": 3 })).await;
    let told = module(&game, json!({})).await;
    assert_eq!(window(&told), "party", "{told}");
    press(&game, "done", 1).await;

    call(&game, "troop_add_gold", &[PLAYER, 50_000]).await;
    for _ in 0..20 {
        to_the_map(&game, Takes::Last).await;
        if module(&game, json!({ "go": "p_town_4" })).await["menu"]["id"] == "menu_town" {
            break;
        }
    }
    game.call("wait", json!({ "seconds": 1 })).await;
    press(&game, "Trade with locals.", 1).await;
    game.call("wait", json!({ "steps": 5 })).await;
    let told = choose(&game, "Trade with the weaponsmith").await;
    assert_eq!(window(&told), "inventory", "{told}");
    picture(&game, "viking-4-trade").await;
    let gold = stored(&game, "store_troop_gold", &[0, PLAYER]).await;
    let bag = buttons(&told, "bag");
    let free = bag.iter().position(|button| button["text"].is_null()).unwrap() as u64;
    press(&game, "theirs", 1).await;
    press(&game, "bag", free + 1).await;
    let told = press(&game, "done", 1).await;
    assert_eq!(told["menu"]["id"], "menu_town_trade", "{told}");
    let paid = stored(&game, "store_troop_gold", &[0, PLAYER]).await;
    assert!(paid < gold);
    let bought = [0, PLAYER, BAGGAGE + free as i64];
    let thing = stored(&game, "troop_get_inventory_slot", &bought).await;
    assert!(thing >= 0);
    module(&game, json!({ "save": "windows" })).await;
    game.end().await;
    let again = [&options[1..], &["--load", "windows"]].concat();
    let game = Game::run(&named("OPENWARBAND_GAME"), None, &again, |_| ()).await;
    assert_eq!(stored(&game, "store_troop_gold", &[0, PLAYER]).await, paid);
    assert_eq!(stored(&game, "troop_get_inventory_slot", &bought).await, thing);
    assert_eq!(count(&game, soldier).await, 6);
    game.end().await;
    std::fs::remove_dir_all(setups).unwrap();
}

/// The player walks through a town: both windows open there, nobody moves meanwhile, and a chest shows what is in it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and openwarband-mcp"]
async fn in_a_town_the_keys_and_a_chest_open_them() {
    let options = ["--campaign", "--module", "Native", "--agent", "test", "--texts", "en"];
    let game = Game::run(&named("OPENWARBAND_GAME"), None, &options, |_| ()).await;
    to_the_map(&game, Takes::First).await;
    // A scene that has a chest, and whose chest that is.
    let scene = number("Native", "scenes.txt", "scn_town_13_center");
    let owner = number("Native", "troops.txt", "trp_bonus_chest_1");
    let mission = number("Native", "mission_templates.txt", "mst_town_center");
    call(&game, "set_jump_mission", &[mission]).await;
    call(&game, "jump_to_scene", &[scene, 0]).await;
    call(&game, "change_screen_mission", &[]).await;
    let mut player = -1;
    for _ in 0..30 {
        game.call("wait", json!({ "seconds": 1 })).await;
        player = stored(&game, "get_player_agent_no", &[0]).await;
        if player >= 0 {
            break;
        }
    }
    assert!(player >= 0, "he is not in the town");
    for (name, wanted) in [("i", "inventory"), ("p", "party")] {
        let told = key(&game, name).await;
        assert_eq!(window(&told), wanted, "{told}");
        picture(&game, &format!("scene-{wanted}")).await;
        let time = stored(&game, "store_mission_timer_a_msec", &[0]).await;
        game.call("wait", json!({ "seconds": 1 })).await;
        assert_eq!(stored(&game, "store_mission_timer_a_msec", &[0]).await, time);
        press(&game, "done", 1).await;
        game.call("wait", json!({ "seconds": 1 })).await;
        assert!(stored(&game, "store_mission_timer_a_msec", &[0]).await > time);
    }
    // A chest like those of the scene, two metres before him.
    let item = number("Native", "item_kinds1.txt", "itm_leather_cap");
    call(&game, "troop_add_item", &[owner, item, 0]).await;
    call(&game, "agent_get_position", &[1, player]).await;
    call(&game, "position_move_y", &[1, 200, 0]).await;
    call(&game, "set_spawn_position", &[1]).await;
    let kind = number("Native", "scene_props.txt", "spr_container_chest_b");
    call(&game, "spawn_scene_prop", &[kind]).await;
    // It lies at his feet.
    game.call("turn", json!({ "up": -25 })).await;
    picture(&game, "scene-before-chest").await;
    let told = key(&game, "f").await;
    assert_eq!(window(&told), "inventory", "{told}");
    picture(&game, "scene-chest").await;
    assert!(
        buttons(&told, "theirs").iter().any(|button| button["text"] == "Leather Cap"),
        "{told}"
    );
    press(&game, "done", 1).await;
    game.end().await;
}
