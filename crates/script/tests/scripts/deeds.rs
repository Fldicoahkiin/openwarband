//! What scripts make people in a mission do.

use crate::{
    agents::{SWORD, battle, field, rules},
    armies::{stage, war},
    campaign::open,
    shown::call,
    support::{Module, Ready},
};
use glam::Vec3;
use openwarband_mission::{Blow, Carry, Defence, Frame, Hurts, Item, Level, Way};
use openwarband_script::{Machine, Pressed};
use std::f32::consts::FRAC_PI_2;

fn ready(script: &str) -> Ready {
    let mut ready = Module::default().script("go", script).machine();
    ready.machine.mission = Some(Box::new(field(rules())));
    ready
}

fn registers<const N: usize>(machine: &Machine) -> [i64; N] {
    std::array::from_fn(|n| machine.state.registers[n + 1])
}

#[test]
fn damage_of_a_script_goes_through_the_triggers_and_costs_health() {
    let module = Module::default()
        .script(
            "go",
            "agent_set_hit_points 2 50 1
             agent_deliver_damage_to_agent 0 2 10
             store_agent_hit_points reg1 2 1
             agent_deliver_damage_to_agent_advanced reg2 0 3 12 itm_0
             agent_deliver_damage_to_agent_advanced reg3 0 1 12
             agent_deliver_damage_to_agent 0 2 500
             agent_deliver_damage_to_agent 0 2 500
             agent_deliver_damage_to_agent 77 2 500",
        )
        // Whoever is hit hurts the one behind him: that comes in the next step.
        .script(
            "hit",
            "val_add $hits 1\nstore_trigger_param_1 $to\neq $to 3\nagent_deliver_damage_to_agent 0 2 5",
        )
        .script("falls", "store_trigger_param_1 $fallen");
    let (mut machine, global) = open("deeds", battle(module, &[(-28, "hit"), (-26, "falls")]));
    let mut mission = field(rules());
    mission.template = 0;
    machine.mission = Some(Box::new(mission));
    let go = machine.program().named("go").unwrap();
    machine.run(go, &[]);
    // Nobody hurts his own people with the advanced one.
    assert_eq!(registers(&machine), [40, 12, 0]);
    assert_eq!((global(&machine, "$fallen"), global(&machine, "$hits")), (2, 3));
    let mission = machine.mission.as_mut().unwrap();
    assert!(!mission.agents.is_alive(2));
    assert_eq!(mission.take_blows().len(), 1);
}

#[test]
fn somebody_strikes_and_parries_as_a_script_says() {
    let mut ready = ready(
        "agent_set_attack_action 2 2 1
         agent_set_attack_action 3 1 0
         agent_set_defend_action 0 3 500",
    );
    assert!(ready.run("go"));
    let machine = &mut ready.machine;
    let wants = |machine: &Machine| {
        let mission = machine.mission.as_ref().unwrap();
        let controls = &mission.agents.controls;
        (controls[2].attack, controls[3].attack, controls[0].parry)
    };
    (0..6).for_each(|_| assert!(machine.go_on(&Level)));
    assert_eq!(wants(machine), (Some(Way::Left), Some(Way::Right), Some(Way::Over)));
    // Nobody can strike without the movements for it, and he does not try for ever.
    (0..150).for_each(|_| assert!(machine.go_on(&Level)));
    let mission = machine.mission.as_ref().unwrap();
    assert!([0, 2, 3].iter().all(|id| mission.agents.minds[*id].acts.is_none()));
    assert_eq!(wants(machine).2, None);
}

#[test]
fn a_weapon_that_is_held_up_is_told_like_a_shield() {
    let told = |defence: Defence| {
        let mut ready = ready("agent_get_defend_action reg1 0");
        ready.machine.mission.as_mut().unwrap().agents.doing[0].defence = defence;
        assert!(ready.run("go"));
        registers::<1>(&ready.machine)
    };
    let all = [Defence::None, Defence::Parrying, Defence::Blocking];
    assert_eq!(all.map(told), [[0], [2], [2]]);
}

#[test]
fn whoever_is_removed_leaves_his_horse_and_his_place() {
    let mut ready = ready(
        "remove_agent 0
         store_agent_hit_points reg9 4
         assign reg1 0
         try_begin
         agent_is_active 0
         assign reg1 1
         try_end
         get_player_agent_no reg2
         remove_agent 0",
    );
    ready.run("go");
    assert_eq!(registers(&ready.machine), [0, -1]);
    let mission = ready.machine.mission.as_ref().unwrap();
    assert!(mission.agents.riding[4].rider.is_none() && mission.agents.there[4]);
    assert_eq!(mission.agents.iter().count(), 4);
}

#[test]
fn enemies_nearby_are_known_for_two_seconds() {
    let mut ready = ready(
        "agent_ai_get_num_cached_enemies reg1 1
         agent_ai_get_cached_enemy reg2 1 0
         agent_ai_get_cached_enemy reg3 1 1
         agent_ai_get_cached_enemy reg4 1 2
         remove_agent 2
         agent_ai_get_num_cached_enemies reg5 1
         agent_ai_get_cached_enemy reg6 1 0",
    );
    assert!(ready.run("go"));
    assert_eq!(registers(&ready.machine), [2, 2, 3, -1, 2, -1]);
    ready.machine.mission.as_mut().unwrap().time += 2.5;
    assert_eq!(ready.machine.mission.as_mut().unwrap().enemies_near(1), [3]);
}

#[test]
fn an_offer_counts_until_its_time_is_over() {
    let mut ready = ready(
        "agent_add_offer_with_timeout 0 2 1000
         agent_add_offer_with_timeout 1 2 0
         agent_check_offer_from_agent 0 2
         agent_check_offer_from_agent 1 2
         neg|agent_check_offer_from_agent 2 0",
    );
    assert!(ready.run("go"));
    ready.machine.mission.as_mut().unwrap().time += 1.5;
    let late = ready.machine.call("agent_check_offer_from_agent", &[0, 2].map(crate::handed));
    let lasts = ready.machine.call("agent_check_offer_from_agent", &[1, 2].map(crate::handed));
    assert_eq!((late.unwrap().holds, lasts.unwrap().holds), (false, true));
}

#[test]
fn a_script_dresses_those_who_come_by_a_record_until_the_mission_is_chosen_again() {
    let module = Module::default()
        .script(
            "dress",
            "mission_tpl_entry_set_override_flags 0 0 17
             mission_tpl_entry_add_override_item 0 0 itm_5
             mission_tpl_entry_add_override_item 0 0 itm_7
             mission_tpl_entry_add_override_item 0 9 itm_7",
        )
        .script("bare", "mission_tpl_entry_clear_override_items 0 0")
        .script("again", "set_jump_mission 0");
    let (mut machine, _) = war("dress", module, &["0 33558528 0 16 1"]);
    machine.state.campaign.shown.met.party = -1;
    let mut items = |script: &str| -> Vec<u32> {
        let part = machine.program().named(script).unwrap();
        machine.run(part, &[]);
        machine.begin_mission(rules(), &stage()).unwrap();
        let mission = machine.mission.as_ref().unwrap();
        mission.agents.gear[0].items.iter().flatten().map(|item| item.kind).collect()
    };
    assert_eq!(items("dress"), [7, 5]);
    assert!(items("bare").is_empty());
    items("dress");
    assert!(items("again").is_empty());
}

#[test]
fn the_triggers_hear_what_people_do_with_their_things() {
    let module = Module::default()
        .script("go", "agent_set_wielded_item 1 itm_7\nagent_set_wielded_item 1 -1")
        .script("takes", "val_add $takes 1\nstore_trigger_param_2 $taken\nstore_trigger_param_3 $place")
        .script("puts", "val_add $puts 1")
        .script("drops", "store_trigger_param_2 $dropped\nstore_trigger_param_3 $lies")
        .script(
            "picks",
            "store_trigger_param_3 $thing\nscene_prop_get_num_instances $count 0\nassign $same 0\ntry_begin\neq $thing $lies\nassign $same 1\ntry_end",
        );
    let triggers = [(-57, "takes"), (-58, "puts"), (-54, "drops"), (-53, "picks")];
    let (mut machine, global) = open("handles", battle(module, &triggers));
    let mut mission = field(rules());
    mission.template = 0;
    // Nobody does anything by himself.
    mission.agents.minds.iter_mut().for_each(|mind| mind.steered = true);
    machine.mission = Some(Box::new(mission));
    let go = machine.program().named("go").unwrap();
    machine.run(go, &[]);
    assert!(machine.go_on(&Level));
    let told = ["$takes", "$puts", "$taken", "$place"].map(|name| global(&machine, name));
    assert_eq!(told, [1, 2, 7, 3]);
    let mut wants = |what: Carry| {
        machine.mission.as_mut().unwrap().agents.controls[1].carries = Some(what);
        (0..3).for_each(|_| assert!(machine.go_on(&Level)));
        ["$dropped", "$same"].map(|name| global(&machine, name))
    };
    wants(Carry::Take(0));
    assert_eq!(wants(Carry::Drop), [3, 0]);
    // He picks up the very thing that he has dropped.
    assert_eq!(wants(Carry::PickUp), [3, 1]);
}

#[test]
fn what_scripts_change_about_one_person_is_told_again() {
    let mut ready = ready(
        "agent_set_can_multihit 1 1 3
         agent_has_multihit 1
         neg|agent_has_multihit 0
         agent_set_can_piercing 1 1
         agent_has_piercing 1
         agent_set_crush_through 1 2
         agent_get_crush_through reg1 1
         agent_set_action_speed_modifier 1 150
         agent_get_action_speed_modifier reg2 1
         agent_get_action_speed_modifier reg3 0
         set_fixed_point_multiplier 100
         agent_set_time_speed_multiplier 1 50
         agent_get_time_speed_multiplier reg4 1
         agent_set_personal_animation 1 0 1
         agent_get_personal_animation reg5 1 0
         agent_get_personal_animation reg6 1 1
         agent_set_personal_animation 1 0 99
         agent_set_default_animations 1
         agent_get_personal_animation reg7 1 0
         agent_set_current_vertical_speed 1 250
         agent_get_current_vertical_speed reg8 1
         agent_get_ground_scene_prop reg9 1
         init_position pos1
         position_set_x pos1 100
         position_set_y pos1 2000
         position_set_z pos1 100
         agent_is_in_line_of_sight 1 pos1
         agent_ai_get_move_target_position pos2 2",
    );
    assert!(ready.run("go"));
    assert_eq!(registers(&ready.machine), [2, 150, 100, 50, 1, 1, 0, 250, -1]);
    let mission = ready.machine.mission.as_ref().unwrap();
    let own = mission.agents.extras(1).unwrap();
    assert_eq!((own.strikes, own.pierces), (3, u32::MAX));
}

#[test]
fn whoever_is_pushed_goes_on_for_a_while_before_his_own_steps_count() {
    let push = |seconds: i64| {
        let script = format!(
            "set_fixed_point_multiplier 100\nposition_set_x pos1 300\nagent_accelerate 1 pos1 {seconds}\nagent_get_current_vertical_speed $ahead 1"
        );
        let mut ready = Module::default().script("go", &script).machine();
        let mut mission = field(rules());
        mission.agents.minds[1].steered = true;
        ready.machine.mission = Some(Box::new(mission));
        assert!(ready.run("go"));
        // Three metres a second to his right, and none ahead.
        assert_eq!(ready.global("$ahead"), 0);
        (0..60).for_each(|_| assert!(ready.machine.go_on(&Level)));
        ready.machine.mission.as_ref().unwrap().agents.bodies[1].at.x - 1.0
    };
    let (short, long) = (push(0), push(100));
    // He loses three quarters of his speed in a second: 3 x (1 - exp(-0.75)) / 0.75.
    assert!((long - 2.11).abs() < 0.05 && short < 1.5, "{short} and {long}");
}

#[test]
fn a_prop_goes_with_whoever_carries_it() {
    let module = Module::default().script(
        "go",
        "agent_set_attached_scene_prop 0 1 3\nagent_set_attached_scene_prop_y 0 200 3\nagent_set_attached_scene_prop_z 0 50 3\nagent_get_attached_scene_prop $other 0\nagent_get_attached_scene_prop $own 0 3",
    );
    let (mut machine, global) = crate::props::begin("carried", module, &[], &[]);
    let soldier = crate::agents::soldier(0, 0, Vec3::new(5.0, 5.0, 0.0), &[]);
    machine.mission.as_mut().unwrap().arrive(soldier).unwrap();
    let go = machine.program().named("go").unwrap();
    assert!(machine.run(go, &[]));
    assert_eq!((global(&machine, "$other"), global(&machine, "$own")), (-1, 1));
    let place = |machine: &mut Machine, yaw: f32| {
        let mission = machine.mission.as_mut().unwrap();
        mission.agents.put(0, Frame::upright(Vec3::new(5.0, 5.0, 0.0), yaw));
        mission.agents.controls[0].look.x = yaw;
        assert!(machine.go_on(&Level));
        machine.mission.as_ref().unwrap().things.get(1).unwrap().at
    };
    let at = place(&mut machine, 0.0).at;
    assert!(at.distance(Vec3::new(5.0, 7.0, 0.5)) < 1e-3, "{at}");
    let turned = place(&mut machine, FRAC_PI_2);
    assert!(turned.at.distance(Vec3::new(3.0, 5.0, 0.5)) < 1e-3, "{turned:?}");
    assert!((turned.yaw() - FRAC_PI_2).abs() < 1e-3);
}

#[test]
fn a_trigger_takes_away_what_has_hit_the_scene() {
    let lies = |script: &str| {
        let module = Module::default()
            .script("go", "set_fixed_point_multiplier 100\ninit_position pos5\nposition_set_z pos5 100\nadd_missile 1 pos5 3000 itm_3 0 itm_4 0")
            .script("begins", "val_add $begins 1")
            .script("dives", "val_add $dives 1")
            .script("hits", &format!("val_add $hits 1\n{script}"));
        let (mut machine, global) = open("landing", crate::shots::arrows(module, "-52.0", "hits"));
        machine.mission = Some(Box::new(field(rules())));
        let go = machine.program().named("go").unwrap();
        machine.run(go, &[]);
        (0..60).for_each(|_| assert!(machine.go_on(&Level)));
        (global(&machine, "$hits"), machine.mission.as_ref().unwrap().missiles.len())
    };
    assert_eq!((lies("val_add $x 1"), lies("missile_remove_on_hit")), ((1, 1), (1, 0)));
}

#[test]
fn keys_and_what_is_held_off_are_told_and_a_trigger_decides_what_goes_through() {
    let module = Module::default()
        .script("item", "val_add $keys 1")
        .script("escape", "val_add $keys 10")
        .script("orders", "val_add $keys 100")
        .script(
            "blocked",
            "store_trigger_param_1 $to\nstore_trigger_param_2 $by\nval_add $blocked 1",
        )
        .script(
            "crushed",
            "store_trigger_param_3 $damage\ntry_begin\neq $holds 1\nset_trigger_result 0\nelse_try\neq $holds 2\nset_trigger_result 1\ntry_end",
        )
        .script("hold", "assign $holds 1")
        .script("break", "assign $holds 2")
        .script("routed", "store_trigger_param_1 $routed\nset_trigger_result 2");
    let triggers = [
        (-22, "item"),
        (-23, "escape"),
        (-24, "orders"),
        (-103, "blocked"),
        (-111, "crushed"),
        (-112, "routed"),
    ];
    let (mut machine, global) = open("through", battle(module, &triggers));
    let mut mission = field(rules());
    mission.template = 0;
    mission.agents.minds.iter_mut().for_each(|mind| mind.steered = true);
    machine.mission = Some(Box::new(mission));
    for key in [Pressed::Inventory, Pressed::Escape, Pressed::Battle] {
        machine.tell_key(key);
    }
    assert_eq!(global(&machine, "$keys"), 111);
    let hit = |machine: &mut Machine, blocked: bool| {
        let blow = Blow {
            by: 2,
            to: 1,
            weapon: Some(Item::new(&rules().items, SWORD, 0)),
            missile: None,
            horse: None,
            way: Way::Over,
            hurts: Hurts::Cut,
            raw: 20.0,
            damage: if blocked { 0.0 } else { 15.0 },
            at: Vec3::Z,
            from: Vec3::Y,
            along: Vec3::NEG_Y,
            bone: 8,
            beyond: 15.0,
            met: Defence::Parrying,
            blocked,
            pierces: false,
            how: Default::default(),
        };
        assert!(machine.mission.as_mut().unwrap().add_blow(blow));
        assert!(machine.go_on(&Level));
        machine.mission.as_ref().unwrap().agents.lives[1].health
    };
    // What has gone through a parry was held against something all the same.
    assert_eq!(hit(&mut machine, false), 45.0);
    assert_eq!(["$damage", "$blocked"].map(|name| global(&machine, name)), [20, 1]);
    // The trigger lets the parry hold, and then break although it would have held.
    call(&mut machine, "hold");
    assert_eq!(hit(&mut machine, false), 45.0);
    assert_eq!(["$blocked", "$to", "$by"].map(|name| global(&machine, name)), [2, 1, 2]);
    call(&mut machine, "break");
    assert_eq!(hit(&mut machine, true), 30.0);
}

#[test]
fn a_trigger_says_how_much_room_everybody_takes() {
    let module = Module::default().script(
        "fills",
        "store_trigger_param_1 :who\nstore_trigger_param_2 $usual\nposition_get_z $high pos1\ntry_begin\neq :who 1\nset_trigger_result 60\ntry_end",
    );
    let (mut machine, global) = open("fills", battle(module, &[(-110, "fills")]));
    let mut mission = field(rules());
    mission.template = 0;
    machine.mission = Some(Box::new(mission));
    assert!(machine.go_on(&Level));
    let radius = |id: usize| machine.mission.as_ref().unwrap().agents.extras(id).unwrap().radius;
    assert_eq!((radius(1), radius(2)), (Some(0.6), None));
    // In hundredths: 0.37 m around him, up to 1.45 m above his feet.
    assert_eq!((global(&machine, "$usual"), global(&machine, "$high")), (37, 145));
}

#[test]
fn whatever_unit_a_script_has_set_the_room_of_somebody_makes_sense() {
    for unit in [0, -100, 1, i64::MAX, i64::MIN] {
        let module = Module::default()
            .script("fills", "set_trigger_result 60")
            .script("turns", "set_trigger_result 60");
        let triggers = [(-110, "fills"), (-102, "turns")];
        let (mut machine, _) = open("units", battle(module, &triggers));
        let mut mission = field(rules());
        mission.template = 0;
        machine.mission = Some(Box::new(mission));
        machine.state.multiplier = unit;
        (0..3).for_each(|_| assert!(machine.go_on(&Level)));
        let agents = &machine.mission.as_ref().unwrap().agents;
        for id in agents.iter() {
            let radius = agents.extras(id).and_then(|own| own.radius).unwrap_or(0.355);
            assert!((0.01..=10.0).contains(&radius), "{unit}: {radius}");
            assert!(agents.frame(id).at.is_finite());
        }
    }
}
