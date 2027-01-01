//! What whoever shows the game asks the module, and what the player buys, sells and hires.

use crate::{campaign::open, shown::call, support::Module};
use openwarband_script::{AT_HAND, About, Aim, Handed, Machine, Newcomer, Thing};

#[test]
fn the_module_writes_money_items_statistics_and_names() {
    let module = Module::default()
        .script("game_get_money_text", "store_script_param :money 1\nassign reg1 :money\nstr_store_string s1 \"{reg1} crowns\"\nset_result_string s1")
        .script("game_get_item_extra_text", "store_script_param :item 1\nstore_script_param :line 2\nstore_script_param :modifier 3\nassign reg1 :modifier\ntry_begin\neq :item 5\neq :line 2\nset_result_string \"For {reg1} days\"\nset_trigger_result 255\nelse_try\neq :item 5\neq :line 4\nset_result_string \"Plain\"\ntry_end")
        .script("game_get_statistics_line", "store_script_param :line 1\nassign reg1 :line\nneg|ge :line 3\nstr_store_string s1 \"line {reg1}\"\nset_result_string s1")
        .script("game_get_scene_name", "store_script_param :scene 1\nassign reg1 :scene\nstr_store_string s0 \"Scene {reg1}\"")
        .script("game_get_cheat_mode", "assign reg0 1");
    let (mut machine, _) = open("texts", module);
    assert_eq!(machine.money_text(12), "12 crowns");
    let texts = machine.item_texts(5, 3);
    assert_eq!(texts, [("For 3 days".to_owned(), 255), ("Plain".to_owned(), 0)]);
    assert_eq!(machine.item_texts(6, 0), []);
    assert_eq!(machine.statistics(), ["line 0", "line 1", "line 2"]);
    assert_eq!(
        (machine.scene_name(4).as_deref(), machine.mission_name(4)),
        (Some("Scene 4"), None)
    );
    assert!(machine.may_cheat());

    // A module that has none of these gets the usual answers.
    let (mut machine, _) = open("no-texts", Module::default());
    assert_eq!((machine.money_text(12).as_str(), machine.statistics().len()), ("12", 0));
    assert!(!machine.may_cheat());
    assert_eq!(machine.buying_price(1, Thing { item: 7, modifier: 0, amount: 0 }), 183);
}

#[test]
fn a_note_is_what_the_module_says_or_what_was_written() {
    let module = Module::default()
        .script("game_get_troop_note", "store_script_param :troop 1\nstore_script_param :note 2\nset_trigger_result 0\neq :troop 2\neq :note 1\nstr_store_string s0 \"Asked\"\nset_trigger_result 1")
        .script("writes", "str_store_string s1 \"Written\"\nadd_troop_note_from_sreg trp_1 1 s1 0\nadd_troop_note_from_sreg trp_2 1 s1 0\nadd_faction_note_from_sreg fac_1 0 s1 0");
    let (mut machine, _) = open("notes", module);
    call(&mut machine, "writes");
    let mut note = |about, which, number| machine.note(about, which, number);
    assert_eq!(note(About::Troop, 1, 1).as_deref(), Some("Written"));
    assert_eq!(note(About::Troop, 2, 1).as_deref(), Some("Asked"));
    assert_eq!(note(About::Faction, 1, 0).as_deref(), Some("Written"));
    assert_eq!(note(About::Troop, 1, 3), None);
}

#[test]
fn a_line_of_the_log_has_its_day_and_leaves_registers_alone() {
    let module = Module::default()
        .script("game_get_date_text", "store_script_param $day 1\nstore_script_param $hour 2\nassign reg1 77\nstr_store_string s1 \"the {reg1}th\"\nset_result_string s1")
        .script("logs", "assign reg1 5\nstr_store_string s1 \"Praven\"\ndisplay_log_message \"{s1} {reg1}\"\ndisplay_message \"not kept\"");
    let (mut machine, global) = open("dates", module);
    machine.state.campaign.hours = 50.0;
    call(&mut machine, "logs");
    let lines: Vec<_> =
        machine.state.campaign.log.iter().map(|line| (&*line.text, &*line.date)).collect();
    assert_eq!(lines, [("Praven 5", "the 77th")]);
    assert_eq!((global(&machine, "$day"), global(&machine, "$hour")), (2, 50));
    assert_eq!((machine.state.registers[1], &*machine.state.strings[1]), (5, "Praven"));
}

/// `pf_limit_members`.
const LIMITED: i64 = 0x10_0000;

/// The module takes a third more, gives half, and hears of everything.
fn market() -> Module {
    Module::default()
        .script("game_get_item_buy_price_factor", "assign reg0 130")
        .script("game_get_item_sell_price_factor", "assign reg0 50")
        .script("game_event_buy_item", "store_script_param $bought 1\nstore_script_param $back 2")
        .script("game_event_sell_item", "store_script_param $sold 1\nstore_script_param $returned 2")
        .script("game_get_join_cost", "assign reg0 20")
        .script("game_get_upgrade_cost", "assign reg0 7")
        .script("game_get_upgrade_xp", "assign reg0 100")
        .script("game_get_prisoner_price", "assign reg0 50")
        .script("game_check_prisoner_can_be_sold", "store_script_param :troop 1\nassign reg0 1\ntry_begin\neq :troop 1\nassign reg0 0\ntry_end")
        .script("begins", "troop_clear_inventory trp_0\ntroop_clear_inventory trp_1\ntroop_add_item trp_1 itm_7 0\ntroop_add_item trp_1 itm_3 0\ntroop_add_gold trp_0 200\ntroop_add_gold trp_1 40\nparty_clear p_1\nparty_add_members p_1 trp_2 30\nparty_add_prisoners p_0 trp_2 3\nparty_add_prisoners p_0 trp_1 1")
}

fn gold(machine: &Machine) -> [i64; 2] {
    [0, 1].map(|troop: usize| machine.state.campaign.troops[troop].gold)
}

#[test]
fn the_player_buys_and_sells_at_the_prices_of_the_module() {
    let (mut machine, global) = open("market", market());
    call(&mut machine, "begins");
    let offers = machine.offers(1);
    let prices: Vec<_> =
        offers.iter().map(|(place, thing, price)| (*place, thing.item, *price)).collect();
    assert_eq!(prices, [(AT_HAND, 7, 117), (AT_HAND + 1, 3, 650)]);
    assert_eq!(machine.buy(1, AT_HAND, false).unwrap(), 117);
    assert_eq!(gold(&machine), [83, 157]);
    assert_eq!((global(&machine, "$bought"), global(&machine, "$back")), (7, 0));
    // Too dear, or not there any more: nothing changes.
    assert_eq!(
        machine.buy(1, AT_HAND + 1, false).unwrap_err().en,
        "it costs 650, and there are only 83"
    );
    assert!(machine.buy(1, AT_HAND, false).is_err());
    assert_eq!(gold(&machine), [83, 157]);
    // Returned at once, it costs what was paid. Later it brings less.
    assert_eq!(machine.sell(1, AT_HAND, true).unwrap(), 117);
    assert_eq!((gold(&machine), global(&machine, "$returned")), ([200, 40], 1));
    machine.buy(1, AT_HAND, false).unwrap();
    assert_eq!(machine.sell(1, AT_HAND, false).unwrap(), 45);
    assert_eq!((gold(&machine), global(&machine, "$sold")), ([128, 112], 7));
}

/// The numbers follow from the formula of the original. The player has the first level of the skill, and the merchant's
/// faction likes him by a quarter.
#[test]
fn without_a_script_prices_hang_on_rates_and_on_what_a_faction_thinks() {
    let rates = "set_price_rate_for_item itm_7 200\nset_price_rate_for_item_type 13 10";
    let begins = |module: Module| module.script("rates", rates);
    let price = |machine: &mut Machine, item| {
        let thing = Thing { item, modifier: 0, amount: 0 };
        [machine.buying_price(1, thing), machine.selling_price(1, thing)]
    };
    let (mut machine, _) = open("rates", begins(Module::default()));
    // A sword of 90, a dress of 500, and grain of 30, which a merchant wants less for.
    let plain = [7, 3, 5].map(|item| price(&mut machine, item));
    assert_eq!(plain, [[183, 30], [1014, 169], [36, 25]]);
    call(&mut machine, "rates");
    assert_eq!([7, 3].map(|item| price(&mut machine, item)), [[365, 61], [101, 17]]);
    // Half of the margin goes away with the best friends, and the worst enemies put three times as much on it.
    let mut likes = |relation: i64| {
        machine.state.campaign.price_rates.clear();
        machine.state.campaign.factions[1].relations[0] = relation;
        price(&mut machine, 7)[0]
    };
    assert_eq!([100, 0, -100].map(&mut likes), [143, 196, 513]);
    // With a script only that counts. However cheap something is, it is not for free.
    let (mut machine, _) = open("rates-of-scripts", begins(market()));
    call(&mut machine, "rates");
    assert_eq!([7, 3, 6, 0].map(|item| price(&mut machine, item)[0]), [117, 650, 3, 1]);
}

#[test]
fn people_are_hired_promoted_and_sold() {
    let module = market()
        .script("learns", "party_add_xp_to_stack p_0 1 250")
        .script("game_get_party_companion_limit", "assign reg0 30")
        .file("troops.txt", |_| {
            let troop = |name: &str, flags: i64, upgrade: i64| {
                format!("trp_{name} {name} {name}s 0 {flags} 0 0 1 {upgrade} 0\n  {}\n  7 6 5 4 3\n 0 0 0 0 0 0 0\n0 0 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n", "-1 0 ".repeat(64))
            };
            let troops = [troop("player", 16, 0), troop("lady", 16, 0), troop("recruit", 0, 3), troop("veteran", 0, 0)];
            format!("troopsfile version 2\n4 \n{}", troops.concat())
        });
    let (mut machine, _) = open("people", module);
    call(&mut machine, "begins");
    assert!(machine.hire(1, 3, 1).is_err());
    assert_eq!(machine.hire(1, 2, 5).unwrap(), 100);
    let count = |machine: &Machine, party: usize, troop: i64| {
        let members = &machine.state.campaign.parties[party].members;
        members.iter().find(|stack| stack.troop == troop).map_or(0, |stack| stack.count)
    };
    assert_eq!([count(&machine, 0, 2), count(&machine, 1, 2), gold(&machine)[0]], [5, 25, 100]);
    // Two of the five have learned enough.
    call(&mut machine, "learns");
    assert_eq!(machine.promote(1, 0, 3).unwrap_err().en, "2 of them are ready for that");
    assert!(machine.promote(1, 1, 1).is_err() && machine.promote(9, 0, 1).is_err());
    assert_eq!(machine.promote(1, 0, 2).unwrap(), 14);
    assert_eq!([count(&machine, 0, 2), count(&machine, 0, 3), gold(&machine)[0]], [3, 2, 86]);
    assert_eq!(machine.state.campaign.parties[0].members[1].experience, 50);
    // Nobody buys the lady, and there are only three of the others.
    assert!(machine.sell_prisoners(1, 1).is_err());
    assert_eq!(machine.sell_prisoners(2, 9).unwrap(), 150);
    assert_eq!((gold(&machine)[0], machine.state.campaign.parties[0].prisoners.len()), (236, 1));
}

#[test]
fn a_ship_that_is_sent_on_land_stops_at_the_shore() {
    let module = Module::default()
        .file("map.txt", |_| {
            "6\n-100 0 5\n100 0 5\n100 100 5\n-100 100 5\n-100 -100 0\n100 -100 0\n4\n3 0 3  0 1 2 \n3 0 3  0 2 3 \n0 0 3  4 5 1 \n0 0 3  4 1 0 \n".into()
        })
        .script("game_on_disembark", "val_add $landed 1\nset_fixed_point_multiplier 100\nposition_get_x $x pos0\nposition_get_y $y pos0")
        .script("sails", "party_set_flags p_0 512 1\ninit_position pos1\nposition_set_y pos1 -2000\nparty_set_position p_0 pos1");
    let (mut machine, global) = open("ship", module);
    call(&mut machine, "sails");
    machine.send(Some(Aim::Place([0.0, 40.0])));
    let hours = machine.travel(48.0);
    assert!(hours < 24.0, "{hours}");
    assert_eq!((global(&machine, "$landed"), global(&machine, "$x")), (1, 0));
    // The first land behind the water, and the ship in front of it.
    assert!((0..=20).contains(&global(&machine, "$y")), "{}", global(&machine, "$y"));
    let ship = machine.state.campaign.parties[0].place;
    assert!((-1.0..=0.0).contains(&ship[1]), "{ship:?}");
    // On the water it goes wherever it is sent, and nobody lands.
    machine.send(Some(Aim::Place([10.0, -30.0])));
    machine.travel(48.0);
    assert_eq!(global(&machine, "$landed"), 1);
}

#[test]
fn a_server_asks_what_can_be_played_and_set() {
    let module = Module::default()
        .script("game_get_multiplayer_game_type_enum", "assign reg0 4\nassign reg1 3")
        .script("game_multiplayer_get_game_type_mission_template", "store_script_param :type 1\nstore_add reg0 :type 10")
        .script("game_get_multiplayer_server_option_for_mission_template", "store_script_param :mission 1\nstore_script_param :option 2\nset_trigger_result 0\nthis_or_next|eq :option 1\neq :option 3\nstore_mul reg0 :option 100\nset_trigger_result 1")
        .script("game_multiplayer_server_option_for_mission_template_to_string", "store_script_param :option 2\nstore_script_param :value 3\nassign reg1 :option\nassign reg2 :value\nstr_store_string s0 \"{reg1} is {reg2}\"")
        .script("game_get_console_command", "store_script_param :command 1\nstore_script_param :value 2\nassign reg1 :command\nassign reg2 :value\nstr_store_string s0 \"{reg1}: {reg2}\"")
        .script("game_reset_player_party_name", "str_store_troop_name s1 trp_0\nparty_set_name p_0 \"{s1}'s party\"");
    let (mut machine, _) = open("options", module);
    machine.host(Some(Newcomer::default()));
    assert_eq!((machine.game_types(), machine.mission_of_type(5)), (4..7, Some(15)));
    let options: Vec<_> = machine
        .mission_options(2)
        .into_iter()
        .map(|own| (own.number, own.value, own.text))
        .collect();
    assert_eq!(options, [(1, 100, "1 is 100".to_owned()), (3, 300, "3 is 300".to_owned())]);
    assert_eq!(machine.command(6, [8, 9]).as_deref(), Some("6: 8"));
    machine.name_player("Mira");
    assert_eq!(machine.state.campaign.parties[0].name, "Mira's party");
}

#[test]
fn a_camp_is_a_meeting_with_its_party_unless_the_module_makes_it() {
    let meets =
        |module: Module| module.script("game_event_party_encounter", "store_script_param $met 1");
    let (mut machine, global) =
        open("camp", meets(Module::default().script("start", "assign $met -1")));
    machine.camp();
    assert_eq!(global(&machine, "$met"), 2);
    let own = "store_script_param $camps 1\nassign $met -1\nset_trigger_result 1";
    let (mut machine, global) =
        open("own-camp", meets(Module::default().script("wse_camp_button_clicked", own)));
    machine.camp();
    assert_eq!((global(&machine, "$camps"), global(&machine, "$met")), (0, -1));
}

#[test]
fn the_answer_to_a_request_goes_into_registers() {
    let module = Module::default()
        .script(
            "game_receive_url_response",
            "store_script_param $numbers 1\nstore_script_param $texts 2",
        )
        .script("asks", "send_message_to_url \"http://example.com/{reg1}\"");
    let (mut machine, global) = open("url", module);
    // Nothing behind the last bar is a 0.
    machine.url_response("12|Player|-7|another one|");
    assert_eq!((global(&machine, "$numbers"), global(&machine, "$texts")), (3, 2));
    assert_eq!(
        (machine.state.registers[..2].to_vec(), &*machine.state.strings[1]),
        (vec![12, -7], "another one")
    );
    // However many parts there are, only so many registers take them.
    machine.url_response(&"1|a|".repeat(5000));
    assert_eq!((global(&machine, "$numbers"), global(&machine, "$texts")), (128, 128));
    assert!(machine.call("call_script", &[Handed::Text("asks".into())]).is_ok());
}

/// The scripts that say what something costs may do anything meanwhile.
#[test]
fn nobody_pays_for_what_a_price_script_has_taken_away() {
    let swaps = "troop_clear_inventory trp_1\ntroop_add_item trp_1 itm_6 0\nassign reg0 100";
    let begins = "troop_clear_inventory trp_1\ntroop_add_item trp_1 itm_7 0\ntroop_add_gold trp_0 500\nparty_clear p_1\nparty_add_members p_1 trp_2 9";
    let module = Module::default()
        .script("begins", begins)
        .script("game_get_item_buy_price_factor", swaps)
        .script("game_event_buy_item", "assign $told 1")
        .script("game_get_join_cost", "party_remove_members p_1 trp_2 7\nassign reg0 10")
        .script(
            "game_get_party_companion_limit",
            "party_remove_members p_1 trp_2 1\nassign reg0 30",
        );
    let (mut machine, global) = open("swaps", module);
    call(&mut machine, "begins");
    assert!(machine.buy(1, AT_HAND, false).is_err());
    assert_eq!((gold(&machine)[0], global(&machine, "$told")), (500, 0));
    machine.state.campaign.parties[0].flags |= LIMITED;
    // One of nine is left once both scripts are through, and nobody pays for the other four.
    assert_eq!(machine.hire(1, 2, 5), Ok(10));
    let parties = &machine.state.campaign.parties;
    let people =
        |party: usize| -> i64 { parties[party].members.iter().map(|stack| stack.count).sum() };
    assert_eq!((people(0), people(1), gold(&machine)[0]), (2, 0, 490));
}

#[test]
fn a_module_takes_part_in_chat_and_in_the_commands_of_a_server() {
    let chat = "store_script_param $from 1\nstore_script_param $team 2\nstr_store_string s5 s0\ntry_begin\nstr_equals s0 \"rude\"\nset_trigger_result 1\nelse_try\nstr_equals s0 \"hello\"\nset_result_string \"Hello!\"\ntry_end";
    let console = "store_script_param $typed 1\ntry_begin\nstr_equals s0 \"rain 5\"\nset_trigger_result 1\nset_result_string \"it rains\"\nelse_try\nstr_equals s0 \"snow\"\nset_trigger_result 1\ntry_end";
    let module = Module::default()
        .script("wse_chat_message_received", chat)
        .script("wse_console_command_received", console);
    let (mut machine, global) = open("chat", module);
    let said = ["hello", "rude", "good day"].map(|text| machine.hear_chat(3, text, true));
    assert_eq!(said.each_ref().map(Option::as_deref), [Some("Hello!"), None, Some("good day")]);
    assert_eq!(["$from", "$team"].map(|name| global(&machine, name)), [3, 1]);
    let answers = ["rain 5", "snow", "dance"].map(|line| machine.hear_command(line));
    let wanted = [Some("it rains"), Some("Module command executed"), None];
    assert_eq!(answers.each_ref().map(Option::as_deref), wanted);
    // A module that knows nothing of it leaves everything as it is.
    let (mut other, _) = open("no-chat", Module::default());
    assert_eq!(other.hear_chat(3, "rude", false).as_deref(), Some("rude"));
    assert_eq!(other.hear_command("rain 5"), None);
}

#[test]
fn a_module_hears_of_saved_games_and_may_open_something_else() {
    let window = "store_script_param $window 1\nstore_script_param $kind 2\nstore_script_param $who 3\ntry_begin\neq $instead 1\nset_trigger_result 0\nelse_try\neq $instead 2\nset_trigger_result 99\ntry_end";
    let module = Module::default()
        .script("wse_game_saved", "store_script_param $saved 1")
        .script("wse_savegame_loaded", "store_script_param $loaded 1")
        .script("wse_window_opened", window)
        .script("instead", "val_add $instead 1")
        .file("presentations.txt", |_| {
            "presentationsfile version 1\n1\nprsnt_one 0 0 0\n\n".into()
        });
    let (mut machine, global) = open("windows", module);
    machine.tell_saved(4);
    machine.tell_loaded(5);
    assert!(machine.may_open(11, 1, 2));
    let told = ["$saved", "$loaded", "$window", "$kind", "$who"];
    assert_eq!(told.map(|name| global(&machine, name)), [4, 5, 11, 1, 2]);
    call(&mut machine, "instead");
    assert!(!machine.may_open(11, 0, 0));
    assert_eq!(machine.screens.take_asked(), [0]);
    // There is no presentation 99.
    call(&mut machine, "instead");
    assert!(machine.may_open(11, 0, 0) && machine.screens.take_asked().is_empty());
}
