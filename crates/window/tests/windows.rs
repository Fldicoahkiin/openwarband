//! An agent plays a campaign through the windows of things and of the party: it buys something in a town and wears it,
//! hires, sends people up in rank, fights, takes along whom and what is left behind, dresses a companion, sells its
//! prisoners, and finds all of that again in a saved game. It changes its clothes in a scene, and talks to those who are
//! for hire and who want soldiers.
//!
//! Needs `OPENWARBAND_GAME`, a graphics card, and `cargo build -p openwarband-mcp`. `OPENWARBAND_OUT` names a folder
//! for the pictures.

#[allow(dead_code)]
#[path = "support/campaign.rs"]
mod campaign;
#[allow(dead_code)]
mod support;

use campaign::{Takes, call, module, number, says, to_the_map};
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

/// Takes a choice of a menu or an answer of a talk, by its name in the tables of Native.
async fn choose(game: &Game, name: &str) -> Value {
    choose_text(game, &says("Native", name)).await
}

/// Whether the menu has this choice now.
fn can_choose(told: &Value, name: &str) -> bool {
    let text = says("Native", name);
    let all = told["menu"]["choices"].as_array().or(told["talk"]["answers"].as_array());
    all.is_some_and(|all| all.iter().any(|own| own.as_str().unwrap().starts_with(&text)))
}

async fn choose_text(game: &Game, text: &str) -> Value {
    let told = module(game, json!({})).await;
    let all = told["menu"]["choices"].as_array().or(told["talk"]["answers"].as_array());
    let all = all.unwrap_or_else(|| panic!("nothing to choose: {told}"));
    let at = all.iter().position(|own| own.as_str().unwrap().starts_with(text));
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

/// Goes somewhere, whatever stops him on his way, until this menu opens.
async fn go_until(game: &Game, place: &str, menu: &str) {
    for _ in 0..20 {
        to_the_map(game, Takes::Last).await;
        if module(game, json!({ "go": place })).await["menu"]["id"] == menu {
            return;
        }
    }
    panic!("{place} is too far away: {}", module(game, json!({})).await);
}

/// Buys gloves from the merchant for armour, and puts them on at once.
async fn buy_gloves(game: &Game) -> i64 {
    choose(game, "mno_trade_with_merchants").await;
    let merchant = number("Native", "troops.txt", "trp_town_6_armorer");
    let told = choose(game, "mno_trade_with_armor_merchant").await;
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
    assert!(texts.contains(&says("Native", "ui_notification_payment_value")), "{texts}");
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
        if !can_choose(&told, "mno_recruit_volunteers") {
            continue;
        }
        let told = choose(game, "mno_recruit_volunteers").await;
        if can_choose(&told, "mno_recruit_them") {
            let told = choose(game, "mno_recruit_them").await;
            assert_eq!(told["menu"]["id"], "menu_village", "{told}");
            return;
        }
    }
    panic!("nobody volunteers");
}

/// How many members there are of a troop in the party of the player, or in another one.
async fn count(game: &Game, troop: i64) -> i64 {
    count_in(game, PARTY, troop).await
}

async fn count_in(game: &Game, party: i64, troop: i64) -> i64 {
    stored(game, "party_count_members_of_type", &[0, party, troop]).await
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

async fn name_by(game: &Game, operation: &str, number: i64) -> String {
    let told = json!({ "call": operation, "values": [40, number], "show": ["s40"] });
    module(game, told).await["shown"]["s40"].as_str().unwrap().trim().to_owned()
}

async fn stored_name(game: &Game, troop: i64) -> String {
    name_by(game, "str_store_troop_name", troop).await
}

async fn item_name(game: &Game, item: i64) -> String {
    name_by(game, "str_store_item_name", item).await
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
        } else if told["menu"].is_object() && can_choose(&told, "mno_encounter_attack") {
            choose(game, "mno_encounter_attack").await;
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
    let told = module(game, json!({ "press": row(&told, &stored_name(game, looter).await) })).await;
    assert!(
        told["screen"]["texts"].to_string().contains(&says("Native", "ui_captured_enemies")),
        "{told}"
    );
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
    module(game, json!({ "press": row(&told, &stored_name(game, borcha).await) })).await;
    let told = press(game, "talk_to", 1).await;
    assert_eq!(told["talk"]["with"], "trp_npc1", "{told}");
    let told = module(game, json!({})).await;
    if told["talk"]["answers"].as_array().unwrap().is_empty() {
        module(game, json!({ "choose": 1 })).await;
    }
    let told = choose(game, "dlga_member_talk:member_trade").await;
    assert_eq!(window(&told), "inventory", "{told}");
    picture(game, "play-6-companion").await;
    let bag = buttons(&told, "bag");
    let name = item_name(game, hat).await;
    let at = bag.iter().position(|button| button["text"] == name.as_str()).expect("he has a cap");
    press(game, "bag", at as u64 + 1).await;
    press(game, "their_4", 1).await;
    let told = press(game, "done", 1).await;
    // The talk goes on behind the window.
    assert_eq!(told["talk"]["with"], "trp_npc1", "{told}");
    module(game, json!({ "choose": 1 })).await;
    choose(game, "dlga_member_talk:close_window").await;
    to_the_map(game, Takes::Last).await;
    assert_eq!(stored(game, "troop_get_inventory_slot", &[0, borcha, 4]).await, hat);
    [borcha, hat]
}

/// Sells one of the prisoners to somebody who buys them, in a talk with him.
async fn sell_prisoner(game: &Game, looter: i64) {
    const SELLS: &str = "dlga_ransom_broker_talk:ransom_broker_sell_prisoners";
    let broker = number("Native", "troops.txt", "trp_ransom_broker_1");
    let gold = stored(game, "store_troop_gold", &[0, PLAYER]).await;
    call(game, "change_screen_map_conversation", &[broker]).await;
    for _ in 0..10 {
        let told = module(game, json!({})).await;
        if window(&told) == "party" {
            break;
        }
        match can_choose(&told, SELLS) {
            true => choose(game, SELLS).await,
            false => module(game, json!({ "choose": 1 })).await,
        };
    }
    let told = module(game, json!({})).await;
    module(game, json!({ "press": row(&told, &stored_name(game, looter).await) })).await;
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
    call(&game, "troop_add_gold", &[PLAYER, 100_000]).await;
    go_until(&game, TOWN, "menu_town").await;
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
    let told = module(&game, json!({})).await;
    let all = told["screen"]["buttons"].as_array().unwrap();
    let kinds = |own: &&Value| own["items"].as_array().is_some_and(|items| items.len() == 4);
    let campaigns = all.iter().find(kinds).expect("there are four kinds of campaigns");
    module(&game, json!({ "press": campaigns["beside"], "value": 2 })).await;
    to_the_map(&game, Takes::First).await;
    // He has put on what he got while his character was made.
    assert!(stored(&game, "troop_get_inventory_slot", &[0, PLAYER, BODY]).await >= 0);
    for item in ["itm_gaelshoes_1", "itm_barbed_arrows"] {
        let item = number(MODULE, "item_kinds1.txt", item);
        call(&game, "troop_add_item", &[PLAYER, item, 0]).await;
    }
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
    assert!(window(&told).parse::<i64>().is_ok(), "no presentation is there: {told}");
    picture(&game, "viking-3-troop-tree").await;
    let last = told["screen"]["buttons"].as_array().unwrap().last().unwrap()["text"].clone();
    module(&game, json!({ "press": last })).await;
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
    // The menu of the town is a presentation. What else can be done there is not the same each time.
    let told = module(&game, json!({})).await;
    module(&game, json!({ "press": row(&told, "Trade with locals") })).await;
    game.call("wait", json!({ "steps": 5 })).await;
    let told = choose_text(&game, &says(MODULE, "mno_trade_with_arms_merchant")).await;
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

/// Waits until the player stands in a scene, and gives his number there.
async fn arrives(game: &Game) -> i64 {
    for _ in 0..30 {
        game.call("wait", json!({ "seconds": 1 })).await;
        let player = stored(game, "get_player_agent_no", &[0]).await;
        if player >= 0 {
            return player;
        }
    }
    panic!("no scene begins: {}", module(game, json!({})).await);
}

/// `ek_head` and `ek_body` in `header_items.py`.
const HEAD: i64 = 4;
const BODY: i64 = 5;

/// What the player has on him in a scene, in one of his places.
async fn on_him(game: &Game, player: i64, place: i64) -> i64 {
    stored(game, "agent_get_item_slot", &[0, player, place]).await
}

/// Puts something on that lies in the baggage, in the window that is open.
async fn puts_on(game: &Game, item: i64, place: i64) {
    let told = module(game, json!({})).await;
    let name = item_name(game, item).await;
    let bag = buttons(&told, "bag");
    let at = bag.iter().position(|button| button["text"] == name.as_str());
    press(game, "bag", at.unwrap_or_else(|| panic!("no {name} in {told}")) as u64 + 1).await;
    press(game, &format!("own_{place}"), 1).await;
    // What he had on comes to the pointer, and goes into the baggage.
    let told = module(game, json!({})).await;
    let free = buttons(&told, "bag").iter().position(|button| button["text"].is_null());
    press(game, "bag", free.unwrap() as u64 + 1).await;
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
    let player = arrives(&game).await;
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
    let name = item_name(&game, item).await;
    assert!(
        buttons(&told, "theirs").iter().any(|button| button["text"] == name.as_str()),
        "{told}"
    );
    press(&game, "done", 1).await;
    game.end().await;
}

/// Goes on in a talk, with the first answer unless this one can be given, up to the moment at which a window opens or
/// the talk is over.
async fn talk_until(game: &Game, wanted: &str) -> Value {
    for _ in 0..12 {
        let told = module(game, json!({})).await;
        if !told["talk"].is_object() || !window(&told).is_empty() && window(&told) != "talk" {
            return told;
        }
        match can_choose(&told, wanted) {
            true => choose(game, wanted).await,
            false => module(game, json!({ "choose": 1 })).await,
        };
        game.call("wait", json!({ "steps": 3 })).await;
    }
    panic!("the talk comes to no end: {}", module(game, json!({})).await);
}

/// Hires those who wait for somebody in the tavern of a town, by walking up to them and talking.
async fn hire_in_tavern(game: &Game) {
    // `slot_center_mercenary_troop_type` and `slot_center_mercenary_troop_amount` of Native.
    const WHO: i64 = 90;
    const HOW_MANY: i64 = 91;
    let town = number("Native", "parties.txt", TOWN);
    if stored(game, "party_get_slot", &[0, town, HOW_MANY]).await <= 0 {
        let guard = number("Native", "troops.txt", "trp_caravan_guard");
        call(game, "party_set_slot", &[town, WHO, guard]).await;
        call(game, "party_set_slot", &[town, HOW_MANY, 4]).await;
    }
    let who = stored(game, "party_get_slot", &[0, town, WHO]).await;
    let how_many = stored(game, "party_get_slot", &[0, town, HOW_MANY]).await;
    choose(game, "mno_town_tavern").await;
    let player = arrives(game).await;
    let mut waits = None;
    for agent in 0..60 {
        if stored(game, "agent_get_troop_id", &[0, agent]).await == who {
            waits = Some(agent);
            break;
        }
    }
    let agent = waits.expect("they wait in the tavern");
    call(game, "agent_get_position", &[1, agent]).await;
    call(game, "set_fixed_point_multiplier", &[100]).await;
    let mut place = [0.0; 3];
    for (own, axis) in place.iter_mut().zip(["x", "y", "z"]) {
        *own = stored(game, &format!("position_get_{axis}"), &[0, 1]).await as f64 / 100.0;
    }
    // A step before him, whatever tables stand on the way.
    call(game, "position_move_y", &[1, 150, 0]).await;
    call(game, "agent_set_position", &[player, 1]).await;
    game.call("wait", json!({ "seconds": 1 })).await;
    let [x, y, z] = place;
    game.call("turn", json!({ "at": [x, y, z + 1.3] })).await;
    let told = key(game, "f").await;
    let with = told["talk"]["with"].as_str().unwrap_or_else(|| panic!("nobody talks: {told}"));
    assert_eq!(number("Native", "troops.txt", with), who);
    picture(game, "real-1-tavern").await;
    let gold = stored(game, "store_troop_gold", &[0, PLAYER]).await;
    talk_until(game, "dlga_mercenary_tavern_talk:mercenary_tavern_talk_hire").await;
    assert_eq!(count(game, who).await, how_many);
    assert!(stored(game, "store_troop_gold", &[0, PLAYER]).await < gold);
    call(game, "finish_mission", &[0]).await;
}

/// Puts soldiers into a castle of his own, and takes others along, in the window that the menu of the castle opens.
async fn change_garrison(game: &Game) {
    let near = module(game, json!({ "near": 200 })).await;
    let parties = near["map"]["parties"].as_array().unwrap();
    let mut names = parties.iter().filter_map(|party| party["party"].as_str());
    let castle = names.find(|name| name.starts_with("p_castle_")).expect("a castle is near");
    let place = number("Native", "parties.txt", castle);
    call(game, "script_give_center_to_lord", &[place, PLAYER, 0]).await;
    let [spearman, archer] = ["trp_rhodok_spearman", "trp_vaegir_archer"]
        .map(|name| number("Native", "troops.txt", name));
    call(game, "party_add_members", &[PARTY, spearman, 3]).await;
    call(game, "party_add_members", &[place, archer, 3]).await;
    let counts = async || {
        let mut all = vec![];
        for (party, troop) in
            [(PARTY, spearman), (place, spearman), (PARTY, archer), (place, archer)]
        {
            all.push(stored(game, "party_count_members_of_type", &[0, party, troop]).await);
        }
        all
    };
    let before = counts().await;
    go_until(game, castle, "menu_enter_your_own_castle").await;
    module(game, json!({ "choose": 1 })).await;
    let told = choose(game, "mno_castle_station_troops").await;
    assert_eq!(window(&told), "party", "{told}");
    picture(game, "real-2-garrison").await;
    for troop in [spearman, archer] {
        let told = module(game, json!({})).await;
        module(game, json!({ "press": row(&told, &stored_name(game, troop).await) })).await;
        press(game, "go_over", 1).await;
    }
    let told = press(game, "done", 1).await;
    assert_eq!(told["menu"]["id"], "menu_town", "{told}");
    let changed = [-1, 1, 1, -1].iter().zip(before).map(|(by, count)| count + by);
    assert_eq!(counts().await, changed.collect::<Vec<_>>());
}

/// Gives a soldier to a lord who follows the player, in the window that a talk with him opens.
async fn give_to_lord(game: &Game) {
    // `slot_troop_leading_party` of Native.
    const LEADS: i64 = 10;
    let lord = number("Native", "troops.txt", "trp_knight_1_1");
    let party = stored(game, "troop_get_slot", &[0, lord, LEADS]).await;
    assert_eq!(stored(game, "party_stack_get_troop_id", &[0, party, 0]).await, lord);
    // He has chosen the player's side, and has left the town where he was.
    let side = number("Native", "factions.txt", "fac_player_supporters_faction");
    call(game, "troop_set_faction", &[lord, side]).await;
    call(game, "party_set_faction", &[party, side]).await;
    call(game, "party_detach", &[party]).await;
    call(game, "party_relocate_near_party", &[party, PARTY, 2]).await;
    // No enemy stops the player before he is there.
    let near = module(game, json!({ "near": 50 })).await;
    let others = near["map"]["parties"].as_array().unwrap().iter();
    let enemies = others.filter(|other| other["relation"].as_i64().is_some_and(|own| own < 0));
    for enemy in enemies.filter_map(|enemy| enemy["party"].as_i64()) {
        call(game, "disable_party", &[enemy]).await;
    }
    let spearman = number("Native", "troops.txt", "trp_rhodok_spearman");
    let before = [count(game, spearman).await, count_in(game, party, spearman).await];
    let mut told = module(game, json!({ "go": party.to_string() })).await;
    for _ in 0..10 {
        if told["talk"].is_object() {
            break;
        }
        game.call("wait", json!({ "steps": 3 })).await;
        told = module(game, json!({})).await;
    }
    assert_eq!(told["talk"]["with"], "trp_knight_1_1", "{told}");
    let told = talk_until(game, "dlga_lord_talk:lord_give_troops").await;
    assert_eq!(window(&told), "party", "{told}");
    picture(game, "real-3-lord").await;
    module(game, json!({ "press": row(&told, &stored_name(game, spearman).await) })).await;
    press(game, "go_over", 1).await;
    let told = press(game, "done", 1).await;
    assert_eq!(told["talk"]["with"], "trp_knight_1_1", "{told}");
    let now = [count(game, spearman).await, count_in(game, party, spearman).await];
    assert_eq!(now, [before[0] - 1, before[1] + 1]);
}

/// In Native, those who are for hire in a tavern come along in a talk without any window, a menu of the player's castle
/// opens the one for its garrison, and a talk with a lord the one to give him soldiers.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and openwarband-mcp"]
async fn soldiers_come_from_a_tavern_and_go_to_a_garrison_and_to_a_lord() {
    let options = ["--campaign", "--module", "Native", "--agent", "test", "--texts", "en"];
    let game = Game::run(&named("OPENWARBAND_GAME"), None, &options, |_| ()).await;
    to_the_map(&game, Takes::First).await;
    call(&game, "troop_add_gold", &[PLAYER, 5000]).await;
    let leads = number("Native", "skills.txt", "skl_leadership");
    call(&game, "troop_raise_skill", &[PLAYER, leads, 5]).await;
    go_until(&game, TOWN, "menu_town").await;
    hire_in_tavern(&game).await;
    to_the_map(&game, Takes::Last).await;
    change_garrison(&game).await;
    to_the_map(&game, Takes::Last).await;
    give_to_lord(&game).await;
    game.end().await;
}

/// In the streets of a town, the player puts on a helmet and armour that he has with him, and has them on him as soon as
/// the window closes.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs OPENWARBAND_GAME, a graphics card and openwarband-mcp"]
async fn what_the_player_puts_on_in_the_streets_is_on_him_at_once() {
    let options = ["--campaign", "--module", "Native", "--agent", "test", "--texts", "en"];
    let game = Game::run(&named("OPENWARBAND_GAME"), None, &options, |_| ()).await;
    to_the_map(&game, Takes::First).await;
    let [helmet, armor] = ["itm_great_helmet", "itm_plate_armor"]
        .map(|name| number("Native", "item_kinds1.txt", name));
    call(&game, "troop_raise_attribute", &[PLAYER, 0, 20]).await;
    for item in [helmet, armor] {
        call(&game, "troop_add_item", &[PLAYER, item, 0]).await;
    }
    go_until(&game, TOWN, "menu_town").await;
    choose(&game, "mno_town_center").await;
    let player = arrives(&game).await;
    picture(&game, "street-1-before").await;
    let told = key(&game, "i").await;
    assert_eq!(window(&told), "inventory", "{told}");
    puts_on(&game, helmet, HEAD).await;
    puts_on(&game, armor, BODY).await;
    assert_ne!(on_him(&game, player, HEAD).await, helmet);
    picture(&game, "street-2-window").await;
    press(&game, "done", 1).await;
    let worn = [on_him(&game, player, HEAD).await, on_him(&game, player, BODY).await];
    assert_eq!(worn, [helmet, armor]);
    picture(&game, "street-3-after").await;
    game.end().await;
}
