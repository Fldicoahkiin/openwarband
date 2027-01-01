//! Parties on the map: how they move, see, meet and fight, and the clocks and keys around them.

use crate::{
    campaign::open,
    shown::{call, menus},
    support::Module,
};
use openwarband_script::{Aim, Machine, Party, Thing};

/// A wide plain. The two peoples are at war.
fn plain(module: Module) -> Module {
    module
        .file("map.txt", |_| {
            "4\n-500 -500 0\n500 -500 0\n500 500 0\n-500 500 0\n2\n3 0 3  0 1 2 \n3 0 3  0 2 3 \n".into()
        })
        .script("war", "set_relation fac_0 fac_1 -40\nparty_set_faction p_2 fac_0\nparty_set_courage p_2 8\nparty_set_aggressiveness p_2 8\nparty_set_courage p_1 8\nparty_set_aggressiveness p_1 8\nparty_set_aggressiveness p_0 8")
        .script("near", "init_position pos1\nposition_set_y pos1 400\nparty_set_position p_2 pos1")
}

/// What the player meets is kept, and a menu opens.
fn met(module: Module) -> Module {
    let module = module
        .script("game_event_party_encounter", "store_script_param $met 1\nstore_script_param $other 2\nassign $attacks 0\ntry_begin\nencountered_party_is_attacker\nassign $attacks 1\ntry_end\njump_to_menu 0")
        .script("leave", "change_screen_return");
    menus(module, &[("met", "met", "", &[("Go.", "", "leave")])])
}

fn ready(name: &str, module: Module) -> (Machine, impl Fn(&Machine, &str) -> i64 + use<>) {
    let (mut machine, global) = open(name, module);
    call(&mut machine, "war");
    (machine, global)
}

fn apart(one: &Party, other: &Party) -> f32 {
    (one.place[0] - other.place[0]).hypot(one.place[1] - other.place[1])
}

fn parties(machine: &Machine) -> &[Party] {
    &machine.state.campaign.parties
}

#[test]
fn a_party_goes_to_a_town_and_is_in_it() {
    let module = plain(Module::default())
        .script("sends", "init_position pos1\nposition_set_x pos1 1000\nparty_set_position p_2 pos1\nparty_set_flags p_1 1024 1\nparty_clear p_2\nparty_add_members p_2 trp_2 10\nparty_set_ai_behavior p_2 1\nparty_set_ai_object p_2 p_1")
        .script("asks", "party_get_cur_town $town p_2\nget_party_ai_current_behavior $does p_2\nget_party_ai_current_object $about p_2");
    let (mut machine, global) = ready("arrives", module);
    machine.rules.map.sight = 1.0;
    call(&mut machine, "sends");
    let begun = apart(&parties(&machine)[2], &parties(&machine)[1]);
    assert_eq!(machine.travel(2.0), 2.0);
    let gone = begun - apart(&parties(&machine)[2], &parties(&machine)[1]);
    assert!((gone - 2.0 * on_foot(10)).abs() < 0.05, "{gone}");
    call(&mut machine, "asks");
    assert_eq!(["$town", "$does", "$about"].map(|name| global(&machine, name)), [-1, 1, 1]);
    machine.travel(8.0);
    call(&mut machine, "asks");
    assert_eq!(["$town", "$does", "$about"].map(|name| global(&machine, name)), [1, 8, 1]);
    assert!(apart(&parties(&machine)[2], &parties(&machine)[1]) < 0.3);
    // Nobody sees it while it is inside.
    assert!(machine.seen().all(|seen| seen.number != 2));
}

#[test]
fn speed_hangs_on_people_horses_night_and_skill() {
    let module =
        plain(Module::default()).script("test", "party_clear p_1\nparty_add_members p_1 trp_2 20");
    let (mut machine, _) = ready("speeds", module);
    call(&mut machine, "test");
    let rules = machine.rules.map;
    let near = |found: f32, wanted: f32| assert!((found - wanted).abs() < 1e-3, "{found} {wanted}");
    let usual = on_foot(20);
    near(machine.speed_of(1), usual);
    machine.state.campaign.troops[2].flags |= 0x400;
    near(machine.speed_of(1), usual * 1.2);
    machine.state.campaign.troops[2].flags = 0;
    // Prisoners walk as well, but two of them are no more in the way than one of the others.
    let crowd = |people: f32| (16.0 + people).ln();
    machine.state.campaign.parties[1].prisoners = machine.state.campaign.parties[1].members.clone();
    near(machine.speed_of(1), usual * crowd(20.0) / crowd(30.0));
    machine.state.campaign.parties[1].prisoners.clear();
    // Two units of cargo are a hundred kilograms, for 23 pairs of hands.
    machine.state.campaign.parties[1].flags |= 2 << 48;
    near(machine.speed_of(1), usual / (1.0 + 0.007 * 100.0 / 23.0));
    machine.state.campaign.parties[1].flags = 0;
    // Night begins 14 hours behind six in the morning.
    machine.state.campaign.hours = 14.0;
    near(machine.speed_of(1), usual * rules.night);
    // By the text of the skill it is 3 in a hundred for each level.
    let slow = machine.speed_of(0);
    machine.state.campaign.troops[0].skills[14] += 5;
    near(machine.speed_of(0), slow * 1.15);
    near(machine.speed_of(1), usual * rules.night);
}

/// Units an hour of so many recruits without any skill, by day and with the usual morale of 70.
fn on_foot(people: i64) -> f32 {
    2.6 * 6.9 * 1.01 / (16.0 + people as f32).ln()
}

#[test]
fn the_player_goes_where_he_wants_and_meets_whom_he_reaches() {
    let (mut machine, global) = ready("meets", met(plain(Module::default())));
    // Time stands still in the game until he wants something.
    machine.step(5000.0);
    assert_eq!(machine.state.campaign.hours, 0.0);
    machine.send(Some(Aim::Place([3.0, 4.0])));
    machine.step(1000.0);
    assert_eq!(machine.state.campaign.hours, f64::from(machine.rules.map.hours_by_second));
    (0..20).for_each(|_| machine.step(1000.0));
    let place = parties(&machine)[0].place;
    assert!((place[0] - 3.0).hypot(place[1] - 4.0) < 0.02, "{place:?}");
    let arrived = machine.state.campaign.hours;
    machine.send(Some(Aim::Place([3.0, 9.0])));
    // It takes one hour or so, and he does not wait there for the others to pass.
    assert!(machine.travel(50.0) < 2.5);
    let arrived = arrived.max(machine.state.campaign.hours);
    machine.step(1000.0);
    assert_eq!(machine.state.campaign.hours, arrived);

    machine.send(Some(Aim::Party(1)));
    let hours = machine.travel(100.0);
    assert!((5.0..20.0).contains(&hours), "{hours}");
    assert_eq!(["$met", "$other", "$attacks"].map(|name| global(&machine, name)), [1, -1, 0]);
    assert!(machine.waits_for_player());
    assert_eq!(machine.travel(5.0), 0.0);
    // Whoever has left does not come back by himself.
    assert!(machine.choose(0));
    assert_eq!(machine.travel(5.0), 5.0);
}

#[test]
fn there_is_no_way_off_the_map() {
    let (mut machine, _) = ready("off", plain(Module::default()));
    machine.send(Some(Aim::Place([900.0, 0.0])));
    machine.travel(1.0);
    assert_eq!(machine.state.campaign.aim, None);
    assert_eq!(parties(&machine)[0].place, [0.0; 3]);
}

#[test]
fn a_strong_enemy_comes_after_the_player_unless_he_is_told_not_to() {
    let module = || {
        met(plain(Module::default()))
            .script(
                "band",
                "call_script script_near\nparty_clear p_2\nparty_add_members p_2 trp_2 30",
            )
            .script("lets", "party_ignore_player p_2 5")
            .script("safe", "rest_for_hours 3 5 0")
            .script("open", "rest_for_hours 3 5 1")
    };
    let (mut machine, global) = ready("chases", module());
    machine.rules.map.sight = 10.0;
    call(&mut machine, "band");
    let passed = machine.travel(3.0);
    assert!(passed < 3.0, "{passed}");
    assert_eq!(["$met", "$attacks"].map(|name| global(&machine, name)), [2, 1]);

    let (mut machine, _) = ready("spares", module());
    machine.rules.map.sight = 10.0;
    call(&mut machine, "band");
    call(&mut machine, "lets");
    assert_eq!(machine.travel(4.5), 4.5);
    assert!(machine.travel(3.0) < 3.0);

    let (mut machine, _) = ready("rests", module());
    machine.rules.map.sight = 10.0;
    call(&mut machine, "band");
    call(&mut machine, "safe");
    assert_eq!(machine.travel(2.5), 2.5);
    call(&mut machine, "open");
    assert!(machine.travel(2.5) < 2.5);
    assert_eq!(machine.state.campaign.rest, None);
}

#[test]
fn a_weak_enemy_flees_and_forgets_it_again() {
    let module = plain(Module::default()).script("army", "call_script script_near\nparty_clear p_2\nparty_add_members p_2 trp_2 2\nparty_add_members p_0 trp_2 60\nparty_set_ai_behavior p_2 0")
        .script("asks", "get_party_ai_current_behavior $does p_2\nget_party_ai_current_object $about p_2\nparty_get_ai_initiative $i p_2");
    let (mut machine, global) = ready("flees", module);
    call(&mut machine, "army");
    machine.travel(0.5);
    call(&mut machine, "asks");
    assert_eq!(["$does", "$about"].map(|name| global(&machine, name)), [5, 0]);
    machine.travel(6.0);
    call(&mut machine, "asks");
    // It holds its place once nobody is near any more.
    assert_eq!(global(&machine, "$does"), 0);
    let far = apart(&parties(&machine)[0], &parties(&machine)[2]);
    assert!((machine.rules.map.sight..machine.rules.map.sight * 4.0).contains(&far), "{far}");
}

#[test]
fn others_fight_in_rounds_until_a_script_ends_it() {
    let module = plain(Module::default())
        .script("begin", "call_script script_near\ninit_position pos1\nposition_set_y pos1 600\nposition_set_x pos1 3000\nparty_set_position p_1 pos1\nposition_move_x pos1 200\nparty_set_position p_2 pos1\nparty_clear p_1\nparty_clear p_2\nparty_clear p_3\nparty_add_members p_1 trp_2 40\nparty_add_members p_2 trp_2 10\nparty_set_ai_behavior p_2 0\nparty_set_ai_behavior p_1 4\nparty_set_ai_object p_1 p_2\nparty_set_ai_initiative p_1 0\nparty_set_ai_initiative p_2 0")
        .script("game_event_simulate_battle", "val_add $rounds 1\nstore_script_param $defender 1\nstore_script_param $attacker 2\nparty_get_battle_opponent $a p_1\nparty_get_battle_opponent $b p_2\nassign :over 0\ntry_begin\nge $rounds 3\ninflict_casualties_to_party_group $defender 1000 p_3\nparty_clear $defender\nassign :over 1\ntry_end\nset_trigger_result :over")
        .script("game_event_battle_end", "val_add $ended 1")
        .script("asks", "store_num_parties_destroyed $destroyed 0\nstore_num_parties_destroyed_by_player $by_player 0\nparty_get_battle_opponent $after p_1\nassign $there 0\ntry_begin\nparty_is_active p_2\nassign $there 1\ntry_end");
    let (mut machine, global) = ready("fights", module);
    call(&mut machine, "begin");
    let of = |machine: &Machine, name: &str| global(machine, name);
    // The first round comes soon, and the next one behind twenty minutes to three quarters of an hour.
    let mut until = |rounds: i64| {
        while of(&machine, "$rounds") < rounds && machine.state.campaign.hours < 10.0 {
            machine.travel(1.0 / 16.0);
        }
        (machine.state.campaign.hours, parties(&machine)[1].place)
    };
    let ((first, place), (second, later)) = (until(1), until(2));
    assert!((0.3..0.9).contains(&(second - first)), "{first} {second}");
    // Whoever fights stays where it is.
    assert_eq!(place, later);
    assert_eq!(["$defender", "$attacker", "$a", "$b"].map(|n| of(&machine, n)), [2, 1, 2, 1]);
    assert_eq!((of(&machine, "$rounds"), of(&machine, "$ended")), (2, 0));
    machine.travel(2.0);
    call(&mut machine, "asks");
    let names = ["$rounds", "$ended", "$destroyed", "$by_player", "$after", "$there"];
    assert_eq!(names.map(|name| of(&machine, name)), [3, 1, 1, 0, -1, 0]);
    // Everybody is somewhere: killed, or gone with the party that was beaten.
    assert!(parties(&machine)[3].members.iter().map(|stack| stack.count).sum::<i64>() <= 10);
}

#[test]
fn blows_fall_on_a_whole_group_and_never_kill_heroes() {
    let module = plain(Module::default()).script("test", "party_clear p_1\nparty_clear p_2\nparty_clear p_3\nparty_add_members p_1 trp_2 20\nparty_add_members p_1 trp_1 1\nparty_add_members p_2 trp_3 30\nparty_attach_to_party p_2 p_1\nparty_get_num_attached_parties $attached p_1\nparty_get_attached_party_with_rank $first p_1 0\ninflict_casualties_to_party_group p_1 10000 p_3\nassign $wounded 0\ntry_begin\ntroop_is_wounded trp_1\nassign $wounded 1\ntry_end\nparty_collect_attachments_to_party p_1 p_4\nparty_count_members_of_type $hero p_4 trp_1\nparty_count_companions_of_type $killed_two p_3 trp_2\nparty_count_companions_of_type $killed_three p_3 trp_3\nparty_count_companions_of_type $two p_4 trp_2\nparty_count_companions_of_type $three p_4 trp_3\nheal_party p_1\nassign $healed 0\ntry_begin\nneg|troop_is_wounded trp_1\nassign $healed 1\ntry_end");
    let (mut machine, global) = ready("blows", module);
    call(&mut machine, "test");
    let all = |name: &str| global(&machine, name);
    assert_eq!(
        [all("$attached"), all("$first"), all("$wounded"), all("$hero"), all("$healed")],
        [1, 2, 1, 1, 1]
    );
    // Everybody falls in the end and is counted. Some live on with wounds, and more are dead.
    assert_eq!([all("$killed_two"), all("$killed_three")], [20, 30]);
    let live = all("$two") + all("$three");
    assert!((5..30).contains(&live), "{live}");
    let fallen = &parties(&machine)[3].members;
    let wounded: i64 = fallen.iter().filter(|s| s.troop != 1).map(|stack| stack.wounded).sum();
    assert_eq!(wounded, live);
    let gathered = &parties(&machine)[4].members;
    assert!(
        gathered.iter().all(|stack| stack.troop == 1 || stack.wounded == stack.count),
        "{gathered:?}"
    );
    assert!(parties(&machine)[1].members.iter().all(|stack| stack.wounded == 0));
}

#[test]
fn a_day_has_24_hours_and_a_night() {
    let module = plain(Module::default()).script("asks", "store_time_of_day $hour\nassign $night 0\ntry_begin\nis_currently_night\nassign $night 1\ntry_end\nget_campaign_time $time");
    let (mut machine, global) = ready("days", module);
    for (hours, hour, night) in
        [(0.0, 6, 0), (13.5, 19, 0), (14.0, 20, 1), (21.5, 3, 1), (22.0, 4, 0), (24.0, 6, 0)]
    {
        machine.state.campaign.hours = hours;
        call(&mut machine, "asks");
        assert_eq!(
            (global(&machine, "$hour"), global(&machine, "$night")),
            (hour, night),
            "{hours}"
        );
        assert_eq!(global(&machine, "$time"), (hours * 100_000.0) as i64);
    }
}

#[test]
fn rest_makes_time_go_by_faster_and_ends_by_itself() {
    let module = plain(Module::default()).script(
        "rests",
        "rest_for_hours 3 4 0\nassign $free 0\ntry_begin\nmap_free\nassign $free 1\ntry_end",
    );
    let (mut machine, global) = ready("faster", module);
    call(&mut machine, "rests");
    assert_eq!(global(&machine, "$free"), 1);
    machine.rules.map.hours_by_second = 0.25;
    machine.step(1000.0);
    assert_eq!(machine.state.campaign.hours, 1.0);
    (0..9).for_each(|_| machine.step(1000.0));
    assert_eq!((machine.state.campaign.hours, machine.state.campaign.rest), (3.0, None));
}

#[test]
fn a_hurry_makes_time_go_by_faster_but_never_more_than_a_step_may_have() {
    let module = || plain(Module::default()).script("rests", "rest_for_hours 1000000 100 0");
    let (mut machine, _) = ready("hurries", module());
    machine.rules.map.hours_by_second = 0.25;
    machine.hurry = 4.0;
    // Nobody waits, so time stands still.
    machine.step(1000.0);
    assert_eq!(machine.state.campaign.hours, 0.0);
    machine.waits = true;
    machine.step(1000.0);
    assert_eq!(machine.state.campaign.hours, 1.0);
    // With the fastest of everything, a step still has a day at most.
    machine.rules.map.hours_by_second = 100.0;
    machine.hurry = 100.0;
    machine.step(1000.0);
    assert_eq!(machine.state.campaign.hours, 25.0);
    call(&mut machine, "rests");
    machine.step(1000.0);
    assert_eq!(machine.state.campaign.hours, 49.0);
}

#[test]
fn whoever_waits_stands_still_unless_he_is_in_a_hurry() {
    let (mut machine, _) = ready("waits", plain(Module::default()));
    machine.send(Some(Aim::Place([0.0, 40.0])));
    machine.step(1000.0);
    let place = parties(&machine)[0].place;
    assert!(place[1] > 1.0);
    (machine.waits, machine.hurry) = (true, 10.0);
    machine.step(500.0);
    assert!(parties(&machine)[0].place[1] > place[1] * 3.0);
    machine.hurry = 1.0;
    let (place, hours) = (parties(&machine)[0].place, machine.state.campaign.hours);
    machine.step(1000.0);
    assert_eq!((parties(&machine)[0].place, machine.state.campaign.aim), (place, None));
    assert!(machine.state.campaign.hours > hours);
}

#[test]
fn wounds_heal_with_the_hours() {
    let module = plain(Module::default())
        .script("hurt", "party_clear p_3\nparty_add_members p_3 trp_2 200\nparty_wound_members p_3 trp_2 100\nparty_set_ai_behavior p_3 0\ntroop_set_health trp_1 50");
    let (mut machine, _) = ready("heals", module);
    call(&mut machine, "hurt");
    let wounded = |machine: &Machine| parties(machine)[3].members[0].wounded;
    assert_eq!(wounded(&machine), 100);
    machine.travel(24.0);
    // Between one and two in a hundred of them each hour.
    let left = wounded(&machine);
    assert!((55..95).contains(&left), "{left}");
}

#[test]
fn the_player_heals_faster_if_the_fight_is_easy_for_him() {
    let healed = |damage: i64| -> i64 {
        let module = plain(Module::default()).script("hurt", "troop_set_health trp_0 1");
        let (mut machine, _) = ready(&format!("eased{damage}"), module);
        machine.options.damage_to_player = damage;
        let day = |_| {
            call(&mut machine, "hurt");
            let before = machine.state.campaign.troops[0].hurt;
            machine.travel(24.0);
            before - machine.state.campaign.troops[0].hurt
        };
        (0..20).map(day).sum()
    };
    let (hard, easy) = (healed(100) as f64, healed(25) as f64);
    assert!(hard > 0.0 && (2.7..3.3).contains(&(easy / hard)), "{hard} {easy}");
}

#[test]
fn a_party_without_food_gets_hungry_slow_and_sad_unless_scripts_feed_it() {
    let after = |own: bool| {
        let module = plain(Module::default())
            .file("module.ini", move |_| format!("disable_food_slot = {}\n", i64::from(!own)));
        let (mut machine, _) = ready(&format!("hungry{own}"), module);
        let speed = machine.speed_of(0);
        machine.state.campaign.hours = 0.0;
        machine.travel(24.0);
        machine.state.campaign.hours = 0.0;
        let morale = parties(&machine)[0].morale;
        // Morale alone makes it a little slower as well.
        let sad = (1.0 + 0.05 * (morale / 100.0 - 0.5)) / (1.0 + 0.05 * (70.0 / 100.0 - 0.5));
        (machine.state.campaign.hunger, morale, f64::from(machine.speed_of(0) / speed) / sad)
    };
    assert_eq!(after(false), (0.0, 70.0, 1.0));
    let (hunger, morale, speed) = after(true);
    // It counts from the fourth hour on.
    assert!((hunger - 0.72).abs() < 1e-9 && (morale - (70.0 - 21.0 * 0.2)).abs() < 1e-9);
    assert!((speed - (1.0 - 0.1 * hunger)).abs() < 1e-5, "{speed}");
}

#[test]
fn a_party_on_the_map_has_a_menu_of_its_own() {
    let module = plain(Module::default())
        .script("game_context_menu_get_buttons", "store_script_param :party 1\ntry_begin\nneq :party 0\ncontext_menu_add_item \"Move here\" 7\ntry_end")
        .script("game_event_context_menu_button_clicked", "store_script_param $party 1\nstore_script_param $value 2");
    let (mut machine, global) = ready("context", module);
    assert_eq!(machine.context_menu(0), []);
    assert_eq!(machine.context_menu(3), [("Move here".to_owned(), 7)]);
    machine.context_choice(3, 7);
    assert_eq!((global(&machine, "$party"), global(&machine, "$value")), (3, 7));
}

#[test]
fn the_player_sees_who_is_near_and_what_stays_in_its_place() {
    let module = plain(Module::default())
        .script("game_event_detect_party", "store_script_param $seen 1\nval_add $times 1")
        .script("game_event_undetect_party", "store_script_param $lost 1")
        .script("town", "party_set_flags p_1 17408 1\nparty_set_icon p_1 5\nparty_add_particle_system p_1 3\nparty_add_members p_3 trp_2 30\nparty_set_ai_behavior p_3 0\nparty_set_ai_behavior p_2 0\nparty_set_ai_initiative p_2 0");
    let (mut machine, global) = ready("sees", module);
    call(&mut machine, "town");
    machine.rules.map.sight = 7.5;
    // The towns are always there, and nobody else before time passes.
    let numbers: Vec<_> = machine.seen().map(|seen| (seen.number, seen.opacity)).collect();
    assert_eq!(numbers, [(0, 1.0), (1, 1.0)]);
    machine.travel(1.0);
    // One of the two parties is within seven and a half units.
    let seen: Vec<_> =
        machine.seen().map(|seen| (seen.number, seen.icon, seen.particles.len())).collect();
    assert_eq!(seen, [(0, 0, 0), (1, 5, 1), (3, 0, 0)]);
    assert_eq!((global(&machine, "$seen"), global(&machine, "$times")), (3, 1));
    machine.send(Some(Aim::Place([0.0, -40.0])));
    machine.travel(4.0);
    assert_eq!(global(&machine, "$lost"), 3);
}

#[test]
fn keys_do_what_the_player_has_set_unless_a_script_takes_them() {
    let module = Module::default().script("asks", "assign $a 0\ntry_begin\ngame_key_is_down 0\nval_add $a 1\ntry_end\ntry_begin\ngame_key_clicked 0\nval_add $a 10\ntry_end\ntry_begin\ngame_key_is_down 1\nval_add $a 100\ntry_end\ntry_begin\ngame_key_released 1\nval_add $a 1000\ntry_end\ngame_key_get_key $key 5\ngame_key_get_mapped_key_name s1 5\ngame_key_get_mapped_key_name s2 6")
        .script("takes", "game_key_set_disabled 0 1\nomit_key_once 41")
        .script("gives", "game_key_set_disabled 0 0\nclear_omitted_keys");
    let (mut machine, global) = open("keys", module);
    machine.keys.down.insert(0x11);
    machine.keys.clicked.insert(0x11);
    machine.keys.released.insert(0x1f);
    call(&mut machine, "asks");
    assert_eq!((global(&machine, "$a"), global(&machine, "$key")), (1011, 0x39));
    assert_eq!(machine.state.strings[1..3], ["Space", "Left Mouse Button"]);
    assert!(machine.keys.acts(0) && !machine.keys.acts(1));
    call(&mut machine, "takes");
    // The script itself still knows of the key.
    call(&mut machine, "asks");
    assert_eq!(global(&machine, "$a"), 1011);
    assert!(!machine.keys.acts(0));
    call(&mut machine, "gives");
    assert!(machine.keys.acts(0));
}

#[test]
fn a_script_can_have_the_game_stand_still_for_a_while() {
    let module = Module::default()
        .script("sleeps", "sleep_ms 100\nsleep_ms 50")
        .script("asks", "store_application_time $now");
    let (mut machine, global) = open("sleeps", module);
    call(&mut machine, "sleeps");
    (0..5).for_each(|_| machine.step(50.0));
    call(&mut machine, "asks");
    assert_eq!(global(&machine, "$now"), 100);
    // However long a script wants it, it ends.
    (0..9).for_each(|_| call(&mut machine, "sleeps"));
    machine.call("sleep_ms", &[crate::handed(i64::MAX)]).unwrap();
    (0..201).for_each(|_| machine.step(50.0));
    call(&mut machine, "asks");
    assert_eq!(global(&machine, "$now"), 150);
}

#[test]
fn clocks_go_on_with_the_steps_of_the_game() {
    let module = Module::default()
        .script("sets", "timer_reset 3 1\ntimer_reset 5\nmtsrand 5489\nstore_mul :most 65536 65536\nval_sub :most 1\nmtrand $first 0 :most")
        .script("asks", "timer_get_elapsed_time $passed 3\ntimer_get_elapsed_time $other 5\nstore_application_time $all\nget_time $now\nget_time $local 1");
    let (mut machine, global) = open("clocks", module);
    machine.now = [1000, 4600];
    machine.step(100.0);
    call(&mut machine, "sets");
    (0..5).for_each(|_| machine.step(500.0));
    call(&mut machine, "asks");
    let names = ["$passed", "$other", "$all", "$now", "$local"];
    assert_eq!(names.map(|name| global(&machine, name)), [2, 0, 2600, 1000, 4600]);
    // The first number of the standard generator with this seed.
    assert_eq!(global(&machine, "$first"), 3_499_211_612);
}

#[test]
fn parties_are_drawn_by_chance_from_those_that_are_there() {
    let module = plain(Module::default()).script("test", "set_spawn_radius 5\nspawn_around_party p_1 pt_1\nassign :new reg0\nassign $right 0\ntry_for_range :i 0 50\nstore_random_party_of_template :p 1\neq :p :new\nval_add $right 1\ntry_end\nremove_party :new\nassign $none 1\ntry_begin\nstore_random_party_of_template :p 1\nassign $none 0\ntry_end\nstore_num_parties_created $made 1\nassign $within 0\ntry_for_range :i 0 50\nstore_random_party_in_range :p 1 4\nis_between :p 1 4\nstore01_random_parties_in_range 1 4\nneq reg0 reg1\nval_add $within 1\ntry_end");
    let (mut machine, global) = ready("drawn", module);
    call(&mut machine, "test");
    assert_eq!(
        ["$right", "$none", "$made", "$within"].map(|n| global(&machine, n)),
        [50, 1, 1, 50]
    );
}

#[test]
fn a_campaign_that_is_saved_on_the_way_goes_on_the_same() {
    let module = || {
        plain(Module::default()).script("test", "party_add_members p_1 trp_2 9\nparty_add_members p_2 trp_2 9\nparty_set_ai_behavior p_2 2\nparty_set_ai_patrol_radius p_2 30\nparty_set_ai_target_position p_2 pos0\nparty_set_ai_behavior p_3 4\nparty_set_ai_object p_3 p_2\nmtsrand 7\ntimer_reset 0")
    };
    let (mut machine, _) = ready("way", module());
    call(&mut machine, "test");
    machine.send(Some(Aim::Place([200.0, 100.0])));
    machine.travel(5.0);
    let file = machine.save();
    let (mut other, _) = open("way_loaded", module());
    other.load(&file).unwrap();
    for machine in [&mut machine, &mut other] {
        machine.travel(9.0);
    }
    assert_eq!(other.state, machine.state);
}

/// The script that says what an upgrade costs may do anything, and here it takes the soldiers away.
#[test]
fn a_script_may_empty_the_party_whose_soldiers_are_counted() {
    let takes = |what: &str| {
        plain(Module::default())
            .script("game_get_upgrade_xp", &format!("{what}\nset_trigger_result 10"))
            .script("test", "party_clear p_1\nparty_add_members p_1 trp_1 1\nparty_add_members p_1 trp_2 9\nparty_add_xp_to_stack p_1 1 1000\nparty_stack_set_num_upgradeable p_1 1 5\nparty_upgrade_with_xp p_1 100 1\nparty_get_num_companions $left p_1")
            .file("troops.txt", |_| {
                let troop = |name: &str, flags: i64, upgrade: i64| {
                    format!("trp_{name} {name} {name}s 0 {flags} 0 0 1 {upgrade} 0\n  {}\n  7 6 5 4 3\n 0 0 0 0 0 0 0\n0 0 0 0 0 0 \n  0 0 0 0 0 0 0 0 \n\n", "-1 0 ".repeat(64))
                };
                let troops = [troop("player", 16, 0), troop("lady", 16, 0), troop("recruit", 0, 3), troop("veteran", 0, 0)];
                format!("troopsfile version 2\n4 \n{}", troops.concat())
            })
    };
    let (mut machine, global) = ready("empties", takes("party_clear p_1"));
    call(&mut machine, "test");
    assert_eq!(global(&machine, "$left"), 0);
    // Others stand in their place now, and there are fewer of them.
    let (mut machine, _) =
        ready("changes", takes("party_remove_members p_1 trp_2 9\nparty_add_members p_1 trp_3 2"));
    call(&mut machine, "test");
    assert!(parties(&machine)[1].members.iter().all(|stack| stack.count > 0));
    let (mut machine, _) = ready("fewer", takes("party_remove_members p_1 trp_2 3"));
    call(&mut machine, "test");
    assert!(parties(&machine)[1].members.iter().all(|stack| (1..=9).contains(&stack.count)));
}

#[test]
fn looking_at_all_parties_costs_steps() {
    let module = plain(Module::default())
        .script("many", "try_for_range :i 0 2000\nspawn_around_party p_1 pt_0\nparty_attach_to_party reg0 p_1\ntry_end")
        .script("attached", "party_get_num_attached_parties $count p_1")
        .script("gathers", "party_collect_attachments_to_party p_1 p_4")
        .script("nobody", "remove_party 9999")
        .script("somebody", "remove_party p_3");
    let (mut machine, global) = ready("costs", module);
    call(&mut machine, "many");
    let mut costs = |script: &str| {
        let before = machine.count();
        call(&mut machine, script);
        machine.count() - before
    };
    assert!(costs("attached") >= 2000);
    assert!(costs("gathers") >= 2000);
    assert!(costs("somebody") >= 2000);
    // Whoever is not there is not looked for.
    assert!(costs("nobody") < 10);
    assert_eq!(global(&machine, "$count"), 2000);
}

#[test]
fn a_changed_file_cannot_make_time_race() {
    let module = || plain(Module::default()).script("rests", "rest_for_hours 1000000 4 0");
    let (mut machine, _) = ready("races", module());
    call(&mut machine, "rests");
    let file = String::from_utf8(machine.save()).unwrap();
    let changed = file.replace("\"speed\":4", "\"speed\":4000000000000000000");
    assert_ne!(changed, file);
    machine.load(changed.as_bytes()).unwrap();
    let speed = |machine: &Machine| machine.state.campaign.rest.unwrap().speed;
    assert_eq!(speed(&machine), 100);
    machine.step(16.0);
    assert!(machine.state.campaign.hours < 1.0);
    // However long a step is, a day is the most that passes.
    machine.step(1e12);
    assert!(machine.state.campaign.hours < 25.0, "{}", machine.state.campaign.hours);
}

#[test]
fn whoever_has_lost_his_aim_stays_around_there() {
    let module = plain(Module::default()).script(
        "loses",
        "party_set_flags p_1 1024 0\nparty_set_ai_behavior p_2 4\nparty_set_ai_object p_2 p_1\ndisable_party p_1\ndisable_party p_0",
    );
    let (mut machine, _) = ready("lost", module);
    call(&mut machine, "loses");
    let begun = parties(&machine)[2].place;
    machine.travel(48.0);
    let party = &parties(&machine)[2];
    assert_eq!(party.target, [begun[0], begun[1]]);
    assert_ne!(party.place, begun);
}

#[test]
fn ships_pass_bridges_only_if_the_module_lets_them() {
    let reaches = |strict: i64| {
        let map = |_: &Module| {
            let corners =
                "8\n-30 0 0\n-30 10 0\n-10 0 0\n-10 10 0\n10 0 0\n10 10 0\n30 0 0\n30 10 0\n";
            let faces = "6\n0 0 3  0 2 1 \n0 0 3  1 2 3 \n7 0 3  2 4 3 \n7 0 3  3 4 5 \n0 0 3  4 6 5 \n0 0 3  5 6 7 \n";
            format!("{corners}{faces}")
        };
        let module = Module::default()
            .file("map.txt", map)
            .file("module.ini", move |_| {
                format!("use_strict_pathfinding_for_ships = {strict} # for ships\n")
            })
            .script("sails", "init_position pos1\nposition_set_x pos1 -2000\nposition_set_y pos1 500\nparty_set_position p_2 pos1\nparty_set_flags p_2 512 1");
        let (mut machine, _) = open(&format!("bridge{strict}"), module);
        call(&mut machine, "sails");
        machine.can_reach(2, [20.0, 5.0])
    };
    assert_eq!([0, 1].map(reaches), [false, true]);
}

#[test]
fn others_may_be_afraid_of_the_player_whatever_the_file_says() {
    let module = Module::default()
        .script("wild", "party_set_aggressiveness p_0 100\nparty_set_courage p_0 -5")
        .script("tame", "party_set_aggressiveness p_0 0");
    let (mut machine, _) = open("afraid", module);
    let main =
        |machine: &Machine| (parties(machine)[0].courage, parties(machine)[0].aggressiveness);
    assert_eq!(main(&machine), (0, 8));
    call(&mut machine, "wild");
    assert_eq!(main(&machine), (0, 15));
    call(&mut machine, "tame");
    assert_eq!(main(&machine), (0, 0));
}

#[test]
fn parties_that_are_attached_to_each_other_count_once() {
    let module = plain(Module::default())
        .script("ring", "party_clear p_1\nparty_add_members p_1 trp_2 20\nparty_clear p_2\nparty_attach_to_party p_1 p_2\nparty_attach_to_party p_2 p_1");
    let (mut machine, _) = ready("ring", module);
    call(&mut machine, "ring");
    for number in [1, 2] {
        let speed = machine.speed_of(number);
        assert!((speed - on_foot(20)).abs() < 1e-3, "{speed}");
    }
}

#[test]
fn an_hour_ends_however_many_eat_from_however_much() {
    let module = plain(Module::default())
        .file("module.ini", |_| "disable_food_slot = 0\n".into())
        .script("feeds", "troop_add_item trp_0 itm_1 0");
    let (mut machine, _) = ready("feast", module);
    call(&mut machine, "feeds");
    let player = &mut machine.state.campaign.troops[0];
    let food = Thing { item: 1, modifier: 0, amount: i64::MAX };
    player.things.resize(10, None);
    player.things[9] = Some(food);
    machine.state.campaign.parties[0].members[0].count = i64::MAX / 4;
    machine.travel(1.0);
    let left = machine.state.campaign.troops[0].things[9].unwrap().amount;
    // A fiftieth of a quarter.
    let eaten = (i64::MAX - left) as f64 / i64::MAX as f64;
    assert!((eaten - 0.02 / 4.0).abs() < 1e-6, "{eaten}");
}
