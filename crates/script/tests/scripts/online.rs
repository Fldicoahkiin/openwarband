//! Games that several people play, without a network: this machine is the server, a guest, or alone.

use crate::{
    agents::{battle, rules, troops},
    campaign::open,
    shown::call,
    support::Module,
};
use glam::Vec3;
use openwarband_mission::{Entry, Frame, Mission};
use openwarband_script::{Handed, Machine, Mail, Newcomer, Role, To};

fn named(name: &str) -> Newcomer {
    let identity = format!("account of {name}");
    Newcomer { name: name.into(), identity, gender: 1, banner: 7, ..Newcomer::default() }
}

/// What a script asks about the game that several people play, and what it hears.
fn asks() -> Module {
    Module::default()
        .script("asks", "assign $server 0\ntry_begin\nmultiplayer_is_server\nassign $server 1\ntry_end\nassign $dedicated 0\ntry_begin\nmultiplayer_is_dedicated_server\nassign $dedicated 1\ntry_end\nmultiplayer_get_my_player $me\nget_max_players $most\nassign $active 0\ntry_for_range :i 0 $most\nplayer_is_active :i\nval_add $active 1\ntry_end\nassign $sum 0\ntry_for_players :p\nval_add $sum 10\nval_add $sum :p\ntry_end\nassign $others 0\ntry_for_players :p 1\nval_add $others 1\ntry_end")
        .script("game_receive_network_message", "store_script_param $from 1\nstore_script_param $kind 2\ntry_begin\neq $kind 12\nstore_script_param $one 3\nstore_script_param $two 4\ntry_end\nval_add $heard 1")
        .script("sends", "multiplayer_send_2_int_to_server 12 34 56\nassign $before $heard\nmultiplayer_send_2_int_to_player 1 5 6 7\nmultiplayer_send_string_to_player 1 9 \"hello\"\nmultiplayer_send_int_to_player 77 5 6")
}

fn answers<const N: usize>(
    machine: &Machine,
    global: impl Fn(&Machine, &str) -> i64,
    names: [&str; N],
) -> [i64; N] {
    names.map(|name| global(machine, name))
}

const WHO: [&str; 7] = ["$server", "$dedicated", "$me", "$most", "$active", "$sum", "$others"];

#[test]
fn whoever_plays_alone_has_no_server_and_no_players() {
    let (mut machine, global) = open("alone", asks());
    call(&mut machine, "asks");
    assert_eq!(answers(&machine, &global, WHO), [0, 0, -1, 250, 0, 0, 0]);
    call(&mut machine, "sends");
    machine.step(16.0);
    assert_eq!(global(&machine, "$heard"), 0);
    assert_eq!((machine.online.take_mail().len(), machine.mistakes().count()), (0, 0));
}

#[test]
fn a_host_hears_himself_in_the_next_step_and_others_get_mail() {
    let (mut machine, global) = open("host", asks());
    machine.host(Some(named("Ada")));
    let bo = machine.join(named("Bo")).unwrap();
    assert_eq!(bo.number, 1);
    call(&mut machine, "asks");
    assert_eq!(answers(&machine, &global, WHO), [1, 0, 0, 250, 2, 21, 1]);
    call(&mut machine, "sends");
    assert_eq!(global(&machine, "$before"), 0);
    machine.step(16.0);
    assert_eq!(
        answers(&machine, &global, ["$heard", "$from", "$kind", "$one", "$two"]),
        [1, 0, 12, 34, 56]
    );
    let mail = machine.online.take_mail();
    // Nobody is number 77.
    assert_eq!(
        mail,
        [
            Mail { to: To::Player(1), kind: 5, values: vec![6, 7], text: None, parts: None },
            Mail {
                to: To::Player(1),
                kind: 9,
                values: vec![],
                text: Some("hello".into()),
                parts: None
            },
        ]
    );
    assert!(machine.online.take_mail().is_empty());

    // What a guest has sent comes with his number, and a text is in the first register.
    let text =
        Mail { to: To::Server, kind: 3, values: vec![], text: Some("Praven".into()), parts: None };
    assert!(machine.online.arrive(bo, text));
    machine.step(16.0);
    assert_eq!(answers(&machine, &global, ["$heard", "$from", "$kind"]), [2, 1, 3]);
    assert_eq!(machine.state.strings[0], "Praven");
    machine.close();
    call(&mut machine, "asks");
    assert_eq!(answers(&machine, &global, WHO), [0, 0, -1, 250, 0, 0, 0]);
}

#[test]
fn people_come_and_go_and_the_mission_hears_of_it() {
    let module = asks()
        .script("comes", "store_trigger_param_1 $came\nplayer_set_slot $came 3 55\nplayer_set_team_no $came 0")
        .script("goes", "store_trigger_param_1 $went\nstr_store_player_username s5 $went")
        .script("slot", "player_get_slot $slot 1 3\nplayer_get_team_no $team 1\nplayer_get_gender $gender 1\nplayer_get_banner_id $banner 1")
        .script("bans", "save_ban_info_of_player 1\nban_player 1 1\nban_player_using_saved_ban_info\nkick_player 2");
    let (mut machine, global) = open("comes", battle(module, &[(-15, "comes"), (-29, "goes")]));
    machine.host(None);
    machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    call(&mut machine, "asks");
    assert_eq!(answers(&machine, &global, WHO), [1, 1, -1, 250, 0, 0, 0]);
    // Number 0 is the server, and stays free.
    let numbers = [named("Ada"), named("Bo")].map(|who| machine.join(who).unwrap().number);
    assert_eq!(numbers, [1, 2]);
    assert_eq!(global(&machine, "$came"), 2);
    call(&mut machine, "slot");
    assert_eq!(answers(&machine, &global, ["$slot", "$team", "$gender", "$banner"]), [55, 0, 1, 7]);
    machine.drop_player(1);
    assert_eq!((global(&machine, "$went"), machine.state.strings[5].as_str()), (1, "Ada"));
    // The next one gets the free number, and nothing of whoever had it.
    machine.mission = None;
    assert_eq!(machine.join(named("Cy")).unwrap().number, 1);
    call(&mut machine, "slot");
    assert_eq!(answers(&machine, &global, ["$slot", "$team"]), [0, 3]);
    call(&mut machine, "bans");
    assert!(machine.online.player_from(0).is_none());
    let bans: Vec<_> = machine.online.banned.iter().map(|ban| (&*ban.name, ban.is_short)).collect();
    assert_eq!(bans, [("Cy", true), ("Cy", false)]);
    machine.online.role = Role::Guest;
    assert_eq!(machine.join(named("Di")), None);
}

#[test]
fn a_player_spawns_with_what_he_has_chosen() {
    let module = Module::default()
        .script("told", "store_trigger_param_1 :who\nagent_is_human :who\nagent_get_player_id $told :who")
        .script("chooses", "player_set_troop_id 0 1\nplayer_set_team_no 0 1\nplayer_add_spawn_item 0 0 0\nplayer_add_spawn_item 0 1 2\nplayer_add_spawn_item 0 8 6\nplayer_get_item_id $before 0 1\nplayer_spawn_new_agent 0 5\nplayer_get_agent_id $agent 0\nplayer_get_item_id $shield 0 1\nplayer_get_item_id $helmet 0 4\nagent_get_team $team $agent\nplayer_get_value_of_original_items $worth 0")
        .script("again", "player_spawn_new_agent 1 5\nplayer_get_agent_id $second 1\nplayer_get_item_id $nothing 1 0\nplayer_control_agent 1 $agent\nplayer_get_agent_id $left 0\nagent_get_player_id $leads $agent\nmultiplayer_clear_scene\nplayer_get_agent_id $gone 1");
    let (mut machine, global) = open("spawned", battle(module, &[(-25, "told")]));
    machine.state.campaign.troops = troops();
    machine.host(Some(named("Ada")));
    machine.join(named("Bo"));
    let mut mission = Mission::new(rules(), 0, 0);
    let frame = Frame::upright(Vec3::new(3.0, 4.0, 0.0), 0.0);
    mission.set_entry(5, Entry { frame, generated: false });
    machine.mission = Some(Box::new(mission));
    call(&mut machine, "chooses");
    // He has chosen nothing for the next time.
    assert_eq!(
        answers(&machine, &global, ["$before", "$shield", "$helmet", "$team", "$told"]),
        [2, -1, -1, 1, 0]
    );
    let agent = global(&machine, "$agent") as usize;
    let mission = machine.mission.as_ref().unwrap();
    assert_eq!((mission.player, mission.agents.bodies[agent].at), (Some(agent), frame.at));
    // The sword and the shield, no helmet although the troop has one, and the horse as an agent of its own.
    let has = mission.agents.gear[agent].items.map(|item| item.map(|item| item.kind));
    assert_eq!((&has[..2], has[4]), (&[Some(0), Some(2)][..], None));
    assert!(mission.agents.riding[agent].horse.is_some());
    call(&mut machine, "again");
    assert_eq!(
        answers(&machine, &global, ["$nothing", "$left", "$leads", "$gone"]),
        [-1, -1, 1, -1]
    );
    assert_eq!(machine.mission.as_ref().unwrap().agents.iter().count(), 0);
}

/// How often each entry point is the answer in so many calls of a script.
fn points(machine: &mut Machine, script: &str, answer: impl Fn(&Machine) -> i64) -> [usize; 64] {
    let mut all = [0; 64];
    for _ in 0..400 {
        call(machine, script);
        if let Ok(number) = usize::try_from(answer(machine)) {
            all[number] += 1;
        }
    }
    all
}

#[test]
fn players_seldom_come_in_where_an_enemy_stands() {
    let module = Module::default()
        .script("asks", "multiplayer_find_spawn_point $own 0 0 0")
        .script("other", "multiplayer_find_spawn_point $own 1 0 0")
        .script("any", "multiplayer_find_spawn_point $own 1 1 0")
        .script("nobody", "assign $own 7\nmultiplayer_find_spawn_point $own 9 0 0");
    let (mut machine, global) = open("points", battle(module, &[]));
    machine.state.campaign.troops = troops();
    let mut mission = Mission::new(rules(), 0, 0);
    for (number, x) in [(3, 0.0), (9, 50.0), (40, 90.0), (64, 30.0)] {
        let frame = Frame::upright(Vec3::X * x, 0.0);
        mission.set_entry(number, Entry { frame, generated: false });
    }
    machine.mission = Some(Box::new(mission));
    machine.mission.as_mut().unwrap().spawns_at = Frame::upright(Vec3::ZERO, 0.0);
    machine.call("spawn_agent", &[Handed::Number(1)]).unwrap();
    machine.mission.as_mut().unwrap().set_team(0, 1);
    let mut found = |script: &str| points(&mut machine, script, |own| global(own, "$own"));
    // Each of them is looked at every second time, and again if none of them is any good.
    let own = found("asks");
    assert!(own[3] < 40 && own[9] > 100 && own[40] > 100, "{own:?}");
    // His own team stays near him, but nobody comes in where he stands. To all against all, he is an enemy.
    let team = found("other");
    assert!(team[3] < 40 && team[9] > 100 && team[40] > 100, "{team:?}");
    let any = found("any");
    assert!(any[3] < 40 && any[9] > 100 && any[40] > 100, "{any:?}");
    assert!(own.iter().sum::<usize>() > 380);
    call(&mut machine, "nobody");
    assert_eq!(global(&machine, "$own"), 7);
    assert_eq!(machine.mistakes().count(), 1);
}

#[test]
fn players_come_in_near_the_props_of_their_team_and_far_from_others() {
    let module = Module::default()
        .script("asks", "multiplayer_find_spawn_point $own 0 0 0")
        // Doors are the props of kind 0. The second one is named at the last of twenty places, behind empty ones.
        .script("doors", "set_spawn_effector_scene_prop_kind 0 0\nset_spawn_effector_scene_prop_kind 1 -1\nset_spawn_effector_scene_prop_id 19 4")
        .script("walls", "set_spawn_effector_scene_prop_id 19 -1\nset_spawn_effector_scene_prop_id 0 3")
        .script("none", "set_spawn_effector_scene_prop_kind 0 -1");
    let (mut machine, global) = crate::props::begin("effectors", module, &[], &[]);
    // The first ones are there already, as the template names them. They go next to the first door.
    let mission = machine.mission.as_ref().unwrap();
    let first: Vec<_> = (0..64).filter(|number| mission.entry(*number).is_some()).collect();
    let near = first.iter().map(|number| (*number, 11.0));
    for (number, x) in near.chain([(39, 300.0), (40, 41.0)]) {
        let frame = Frame::upright(Vec3::X * x, 0.0);
        machine.mission.as_mut().unwrap().set_entry(number, Entry { frame, generated: false });
    }
    let mut found = |script: &str| {
        call(&mut machine, script);
        let all = points(&mut machine, "asks", |own| global(own, "$own"));
        assert!(all.iter().sum::<usize>() > 390);
        [first.iter().map(|number| all[*number as usize]).sum(), all[39], all[40]]
    };
    // The one that is far from the door is only taken if nobody looks at the others.
    let [near, far, at_door] = found("doors");
    assert!(near > 180 && far < 50 && at_door > 90, "{near} {far} {at_door}");
    // A wall is of no team, and keeps them away.
    let [near, far, at_door] = found("walls");
    assert!(near < 150 && far > 180 && at_door < 90, "{near} {far} {at_door}");
    let [near, far, at_door] = found("none");
    assert!(near > 150 && far > 80 && at_door > 80, "{near} {far} {at_door}");
}

#[test]
fn a_server_keeps_what_it_is_told_within_limits() {
    let module = Module::default().script("sets", "server_set_name \"Calradia\"\nserver_set_password \"secret\"\nserver_set_welcome_message \"Hello\"\nstr_store_server_name s1\nstr_store_server_password s2\nstr_store_welcome_message s3\nserver_set_combat_speed 9\nserver_get_combat_speed $speed\nserver_set_ghost_mode 2\nserver_get_ghost_mode $ghosts\nserver_set_friendly_fire_damage_self_ratio -5\nserver_get_friendly_fire_damage_self_ratio $ratio\nserver_set_max_num_players 1000\nserver_get_max_num_players $capped\nserver_set_max_num_players 64\nserver_get_max_num_players $most\nget_max_players $all\nserver_set_max_num_players 1\nserver_get_max_num_players $least\nteam_set_score 1 12\nteam_get_score $score 1\nteam_set_faction 0 3\nteam_get_faction $faction 0\nteam_set_bot_kill_count 9 1\nteam_get_bot_kill_count $nobody 9\nprofile_set_banner_id 5\nprofile_get_banner_id $banner");
    let (mut machine, global) = open("settings", module);
    machine.host(None);
    call(&mut machine, "sets");
    let names = [
        "$speed", "$ghosts", "$ratio", "$capped", "$most", "$all", "$least", "$score", "$faction",
        "$nobody", "$banner",
    ];
    // What stands for no speed, and too many or too few players, changes nothing.
    assert_eq!(answers(&machine, &global, names), [2, 2, 0, 250, 64, 250, 64, 12, 3, 0, 5]);
    assert_eq!(machine.state.strings[1..4], ["Calradia", "secret", "Hello"]);
}

#[test]
fn a_player_has_gold_and_counts() {
    let module = Module::default().script("test", "player_set_gold 0 900 500\nplayer_get_gold $capped 0\nplayer_set_gold 0 900 0\nplayer_get_gold $gold 0\nplayer_set_score 0 -3\nplayer_get_score $score 0\nplayer_set_kill_count 0 4\nplayer_get_kill_count $kills 0\nplayer_set_death_count 0 6\nplayer_get_death_count $deaths 0\nplayer_set_is_muted 0 1\nplayer_get_is_muted $muted 0\nplayer_get_gold $nobody 8\nplayer_get_agent_id $agent 0\nplayer_get_troop_id $troop 0");
    let (mut machine, global) = open("counts", module);
    machine.host(Some(named("Ada")));
    call(&mut machine, "test");
    let names = [
        "$capped", "$gold", "$score", "$kills", "$deaths", "$muted", "$nobody", "$agent", "$troop",
    ];
    assert_eq!(answers(&machine, &global, names), [500, 900, -3, 4, 6, 1, 0, -1, -1]);
}

/// Each message is answered with two, so there would soon be more than any memory holds.
#[test]
fn messages_that_multiply_come_to_an_end() {
    let twice = "str_store_string s1 \"0123456789abcdef\"\nmultiplayer_send_string_to_server 1 s1\nmultiplayer_send_string_to_server 1 s1";
    let module =
        Module::default().script("game_receive_network_message", twice).script("begins", twice);
    let (mut machine, _) = open("multiply", module);
    machine.host(Some(named("Ada")));
    call(&mut machine, "begins");
    (0..20).for_each(|_| machine.step(16.0));
    let mistakes: Vec<_> = machine.mistakes().map(|mistake| mistake.why.en.as_str()).collect();
    assert_eq!(mistakes.len(), 1, "{mistakes:?}");
    assert!(mistakes[0].starts_with("16384 messages wait"), "{mistakes:?}");
}

#[test]
fn the_server_goes_on_to_another_mission() {
    let module = Module::default()
        .script("over", "val_add $over 1")
        .script("next", "start_multiplayer_mission 0 6 1");
    let (mut machine, global) = open("next", battle(module, &[(-16, "over")]));
    machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    call(&mut machine, "next");
    // Only a server says where everybody goes.
    assert!(!machine.take_mission());
    machine.host(None);
    call(&mut machine, "next");
    assert!(machine.take_mission());
    let next = &machine.state.campaign.next;
    assert_eq!((next.mission, next.scene, global(&machine, "$over")), (0, 6, 1));
    assert!(machine.mission.as_ref().unwrap().ends.is_some());
}

#[test]
fn whoever_gets_the_number_of_another_one_gets_nothing_of_his() {
    let module = asks().script(
        "writes",
        "multiplayer_send_int_to_player 1 5 6\nmultiplayer_send_int_to_player 2 5 7",
    );
    let (mut machine, global) = open("seats", module);
    machine.host(None);
    let [ada, _] = [named("Ada"), named("Bo")].map(|who| machine.join(who).unwrap());
    let mail = || Mail { to: To::Server, kind: 3, values: vec![], text: None, parts: None };
    assert!(machine.online.arrive(ada, mail()));
    call(&mut machine, "writes");
    machine.drop_player(1);
    // Nobody is there, so nobody sends anything.
    assert!(!machine.online.arrive(ada, mail()));
    let cy = machine.join(named("Cy")).unwrap();
    assert_eq!(cy.number, ada.number);
    // Something of the first one may still be on its way.
    assert!(!machine.online.arrive(ada, mail()));
    machine.step(16.0);
    assert_eq!(global(&machine, "$heard"), 0);
    let to: Vec<_> = machine.online.take_mail().into_iter().map(|mail| mail.to).collect();
    assert_eq!(to, [To::Player(2)]);
    assert!(machine.online.arrive(cy, mail()));
    machine.step(16.0);
    assert_eq!(global(&machine, "$heard"), 1);
}

#[test]
fn bans_go_by_identity_and_some_last_longer_than_the_game() {
    let module = Module::default().script("bans", "ban_player 1 0\nban_player 2 1");
    let (mut machine, _) = open("bans", module);
    machine.host(None);
    machine.join(named("Ada")).unwrap();
    machine.join(named("Bo")).unwrap();
    call(&mut machine, "bans");
    let renamed = |identity: &str| Newcomer { name: "Somebody".into(), ..named(identity) };
    assert_eq!(["Ada", "Bo"].map(|who| machine.join(renamed(who))), [None, None]);
    // Whoever only has the same name may come.
    let same_name = Newcomer { identity: "another account".into(), ..named("Ada") };
    assert!(machine.join(same_name).is_some());
    machine.close();
    machine.host(None);
    assert!(machine.join(renamed("Ada")).is_none() && machine.join(renamed("Bo")).is_some());
}

#[test]
fn what_others_send_is_cut_to_size() {
    let module = Module::default().script("game_receive_network_message", "assign $heard 1");
    let (mut machine, global) = open("sizes", module);
    machine.host(None);
    let who = Newcomer { name: "n".repeat(100_000), ..named("Ada") };
    let ada = machine.join(who).unwrap();
    assert_eq!(machine.online.player(1).unwrap().about.name.len(), 256);
    let mail = Mail {
        to: To::Server,
        kind: 1,
        values: vec![7; 100_000],
        text: Some("王".repeat(1 << 20)),
        parts: None,
    };
    assert!(machine.online.arrive(ada, mail));
    machine.step(16.0);
    assert_eq!(global(&machine, "$heard"), 1);
    assert!(
        machine.state.strings[0].len() <= 1 << 20 && machine.state.strings[0].len() > (1 << 20) - 3
    );
    // A guest only hears the server.
    machine.online.role = Role::Guest;
    let mail = || Mail { to: To::Player(1), kind: 1, values: vec![], text: None, parts: None };
    assert!(!machine.online.arrive(ada, mail()) && machine.online.arrive_from_server(mail()));
}

#[test]
fn a_message_can_be_put_together_from_parts() {
    let module = Module::default()
        .script("writes", "init_position pos1\nposition_set_x pos1 250\nstr_store_string s3 \"Praven\"\nmultiplayer_message_init 2\nmultiplayer_message_put_int 2 -5\nmultiplayer_message_put_int 2 1027 10\nmultiplayer_message_put_string 2 s3\nmultiplayer_message_put_position 2 pos1\nmultiplayer_message_put_coordinate 2 pos1\nmultiplayer_send_composite_message_to_server 8 2\nmultiplayer_message_init 2\nmultiplayer_message_put_string 2 s3\nmultiplayer_send_composite_message_to_server 9 2")
        .script("wse_multiplayer_message_received", "store_script_param $kind 2\ntry_begin\neq $kind 8\nmultiplayer_cur_message_get_int $a\nmultiplayer_cur_message_get_int $b 10\nmultiplayer_cur_message_get_string s7\nmultiplayer_cur_message_get_position pos5\nmultiplayer_cur_message_get_coordinate pos6\nposition_get_x $c pos5\nposition_get_x $d pos6\nelse_try\nassign $e 9\nmultiplayer_cur_message_get_int $e\ntry_end");
    let (mut machine, global) = open("parts", module);
    machine.host(Some(named("Ada")));
    // What goes to this machine is read at once.
    call(&mut machine, "writes");
    // Ten bits of 1027 are 3.
    assert_eq!(answers(&machine, &global, ["$a", "$b", "$c", "$d", "$e"]), [-5, 3, 250, 250, 0]);
    assert_eq!(machine.state.strings[7], "Praven");
    // A text was read as a number, which is told.
    assert_eq!(machine.mistakes().count(), 1);
}

#[test]
fn a_message_has_room_for_so_many_bits_until_it_is_begun_anew() {
    // 24 bits are its head, so there is room for 4,071: 127 numbers of 32 bits and one of 7.
    let module = Module::default()
        .script("fill", "multiplayer_message_init 2\ntry_for_range :i 0 127\nmultiplayer_message_put_int 2 :i\ntry_end\nmultiplayer_message_put_int 2 5 7")
        .script("more", "multiplayer_message_put_int 2 1 1")
        .script("sends", "assign $sum 0\nassign $last 0\nmultiplayer_send_composite_message_to_server 1 2")
        .script("wse_multiplayer_message_received", "try_for_range :i 0 127\nmultiplayer_cur_message_get_int :n\nval_add $sum :n\ntry_end\nmultiplayer_cur_message_get_int $last 7");
    let (mut machine, global) = open("full", module);
    machine.host(Some(named("Ada")));
    call(&mut machine, "fill");
    assert_eq!(machine.mistakes().count(), 0);
    call(&mut machine, "more");
    assert_eq!(machine.mistakes().count(), 1);
    call(&mut machine, "sends");
    assert_eq!(answers(&machine, &global, ["$sum", "$last"]), [126 * 127 / 2, 5]);
    // Begun anew, all of it fits once more.
    call(&mut machine, "fill");
    call(&mut machine, "sends");
    assert_eq!(answers(&machine, &global, ["$sum", "$last"]), [126 * 127 / 2, 5]);
    assert_eq!(machine.mistakes().count(), 1);
}

#[test]
fn the_server_has_a_list_of_scenes_and_names_that_hide_others() {
    let module = crate::sites::scenes(Module::default())
        .script("rotates", "server_map_rotation_add_map 0\nserver_map_rotation_add_map 1\nserver_map_rotation_add_map 2 0\nserver_map_rotation_set_index 2\nserver_map_rotation_get_map $first 0\nserver_map_rotation_remove_map\nserver_map_rotation_get_count $count\nserver_map_rotation_get_index $at\nserver_map_rotation_remove_map 0\nserver_map_rotation_remove_map 0\nserver_map_rotation_get_count $left\nassign $none 7\nserver_map_rotation_get_map $none 9")
        .script("hides", "player_get_unique_id $id 1\nadd_anonymous_player $id \"Nobody\"\nstr_store_player_username s1 1\nstr_store_player_username s2 1 1\nplayer_temp_ban 1 60\nmultiplayer_send_chat_message_to_player 2 0 \"hello\" 1");
    let (mut machine, global) = open("rotation", module);
    machine.host(None);
    call(&mut machine, "rotates");
    assert_eq!(
        answers(&machine, &global, ["$first", "$count", "$at", "$left", "$none"]),
        [2, 2, 1, 1, 7]
    );
    machine.join(named("Ada")).unwrap();
    machine.join(named("Bo")).unwrap();
    call(&mut machine, "hides");
    assert_eq!(machine.state.strings[1..3], ["Nobody", "Ada"]);
    let chat = machine.online.chat.pop_front().unwrap();
    assert_eq!((chat.to, chat.from, &*chat.text, chat.is_for_team), (2, 0, "hello", true));
    // A minute later she may come back.
    assert!(machine.join(named("Ada")).is_none());
    machine.step(61_000.0);
    assert!(machine.join(named("Ada")).is_some());
}

/// Operations that need a picture, a sound or somebody at the machine: what stays as it was, and what holds.
const NEEDS_A_PLAYER: [(&str, [i64; 2]); 12] = [
    ("assign $a 7\ncreate_text_overlay $a \"text\" 0", [7, 1]),
    ("assign $a 7\ncreate_mesh_overlay $a 0", [7, 1]),
    (
        "assign $a 7\nassign reg3 5\nset_fixed_point_multiplier 100\nget_startup_sun_light pos1\nassign $a reg3",
        [5, 1],
    ),
    ("conversation_screen_is_active\nassign $a 1", [1, 1]),
    ("is_presentation_active 5\nassign $a 1", [1, 1]),
    ("start_presentation 99\nassign $a 1", [1, 1]),
    ("jump_to_menu 99\nassign $a 1", [1, 1]),
    ("question_box \"Yes?\"\nassign $a 1", [1, 1]),
    ("tutorial_message \"Look\"\nplay_sound 99\nassign $a 1", [1, 1]),
    ("particle_system_burst_no_sync 99 pos1 5\nadd_point_light 5 5\nassign $a 1", [1, 1]),
    ("prop_instance_get_current_deform_frame $a 99\nassign $a 1", [1, 1]),
    ("change_screen_return\nchange_screen_quit\nassign $a 1", [1, 1]),
];

#[test]
fn a_server_without_a_player_passes_over_what_needs_one() {
    for (script, wanted) in NEEDS_A_PLAYER {
        let (mut machine, global) = open("idle", Module::default().script("go", script));
        machine.host(None);
        let go = machine.program().named("go").unwrap();
        let holds = machine.run(go, &[]);
        assert_eq!([global(&machine, "$a"), holds.into()], wanted, "{script}");
        assert_eq!((machine.mistakes().count(), machine.missing().count()), (0, 0), "{script}");
        // Nobody is told of anything, and nothing waits for an answer.
        assert!(machine.take_events().is_empty() && machine.question().is_none(), "{script}");
    }
}

#[test]
fn only_a_server_without_a_player_has_a_log_of_its_own() {
    let module = Module::default()
        .script("writes", "server_add_message_to_log \"a round begins\"")
        .script("asks", "try_begin\nconversation_screen_is_active\nassign $talks 1\ntry_end");
    let (mut machine, global) = open("log", module);
    let says = |machine: &mut Machine| {
        call(machine, "writes");
        let events = machine.take_events();
        events.len()
    };
    assert_eq!(says(&mut machine), 0);
    machine.host(None);
    assert_eq!(says(&mut machine), 1);
    // Once it has ended, everything does again what it did before.
    machine.close();
    assert_eq!(says(&mut machine), 0);
    call(&mut machine, "asks");
    assert_eq!(global(&machine, "$talks"), 0);
}
