//! What scripts do with agents and teams.

use crate::{
    campaign::open,
    support::{Module, Ready},
};
use glam::{Vec2, Vec3};
use openwarband_mission::{
    Actions, Arrival, Entry, Frame, Gear, Item, ItemKind, Kind, Level, Mission, Origin, Rulebook,
    Side, Status,
};
use openwarband_script::{Machine, Stage, Thing, Troop};
use std::sync::Arc;

/// A sword that can also be held the other way, a shield, a bow with arrows, a helmet, a horse, and a
/// two-handed axe.
const ITEMS: &str = "itemsfile version 3
8
 itm_sword Sword Swords 1 sword 0 541065218 0 100 0 1.5 100 0 0 0 0 0 95 0 100 0 280 28 
 0
0
 itm_sword_alt Sword Swords 1 sword 0 2097156 0 100 0 1.5 100 0 0 0 0 0 95 0 100 0 280 28 
 0
0
 itm_shield Shield Shields 1 shield 0 7 0 100 0 2.0 100 0 0 0 0 200 90 0 50 0 0 0 
 0
0
 itm_bow Bow Bows 1 bow 0 8 0 100 0 1.0 100 0 0 0 0 0 90 50 0 0 270 0 
 0
0
 itm_arrows Arrows Arrows 1 arrows 0 5 0 100 0 3.0 100 0 0 0 0 0 0 0 0 30 257 0 
 0
0
 itm_helmet Helmet Helmets 1 helmet 0 12 0 100 0 1.0 100 30 0 0 0 0 0 0 0 0 0 0 
 0
0
 itm_horse Horse Horses 1 horse 0 1 0 100 0 0.0 100 0 20 0 2 120 40 0 0 0 15 0 
 0
0
 itm_axe Axe Axes 1 axe 0 2097155 0 100 0 5.0 100 0 0 0 0 0 90 0 100 0 0 45 
 0
0
";
pub const SWORD: u32 = 0;
const SHIELD: u32 = 2;
const BOW: u32 = 3;
const ARROWS: u32 = 4;
const HELMET: u32 = 5;
const HORSE: u32 = 6;
const AXE: u32 = 7;

const ACTIONS: &str = "2
 stand 0 16777216  1
  3.000000 anim_human 50 52 1342177280 0 0.000000 0.000000 0.000000  0.250000 
 cheer 0 33554496  1
  2.500000 cheer 0 45 5 0 0.000000 0.000000 0.000000  0.000000 
";

pub fn rules() -> Arc<Rulebook> {
    rules_with(ITEMS)
}

/// The same for a module with other items.
pub fn rules_with(items: &str) -> Arc<Rulebook> {
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let actions = Actions::new(&table("actions.txt", ACTIONS)).unwrap();
    Arc::new(Rulebook::new(actions, ItemKind::all(&table("item_kinds1.txt", items))))
}

pub fn soldier(troop: i64, team: i32, at: Vec3, things: &[u32]) -> Arrival {
    let mut gear = Gear::default();
    let rules = rules();
    for (place, kind) in gear.items.iter_mut().zip(things) {
        *place = Some(Item::new(&rules.items, *kind, 0));
    }
    Arrival {
        kind: Kind::Human,
        origin: Origin { troop, party: 7, entry: team.into(), dna: 1234 },
        able: Default::default(),
        at: Frame::upright(at, 0.0),
        health: 60.0,
        side: Side { team, group: team, class: 0, division: 1, own_division: 1 },
        gear,
        scale: 1.0,
    }
}

/// The player with a sword and a shield on a horse, one of his own men with a bow, and two enemies.
fn ready(script: &str) -> Ready {
    let mut ready = Module::default().script("go", script).machine();
    ready.machine.mission = Some(Box::new(field(rules())));
    ready
}

/// Two with a horse and a bow, against two others.
pub fn field(rules: Arc<Rulebook>) -> Mission {
    let mut mission = Mission::new(rules, 3, 12);
    let all = [
        soldier(0, 0, Vec3::new(1.0, 2.0, 0.5), &[SWORD, SHIELD]),
        soldier(5, 0, Vec3::new(1.0, 4.0, 0.0), &[BOW, ARROWS, ARROWS, AXE]),
        soldier(9, 1, Vec3::new(1.0, 20.0, 0.0), &[SWORD]),
        soldier(9, 1, Vec3::new(1.0, 30.0, 0.0), &[SWORD]),
    ];
    for who in all {
        mission.arrive(who).unwrap();
    }
    let mut gear = Gear::default();
    gear.items[8] = Some(Item::new(&mission.rules.items, HORSE, 0));
    let horse = Arrival { kind: Kind::Horse, gear, ..soldier(-1, -1, Vec3::ZERO, &[]) };
    let horse = mission.arrive(horse).unwrap();
    mission.agents.mount(0, Some(horse));
    mission.agents.put(horse, Frame::upright(Vec3::new(1.0, 2.0, 0.5), 0.0));
    mission.player = Some(0);
    mission.set_relation(0, 1, -1);
    mission.defenders[1] = true;
    mission.hold(0, Some(0));
    mission.hold(1, Some(0));
    mission
}

fn registers<const N: usize>(ready: &Ready) -> [i64; N] {
    std::array::from_fn(|n| ready.machine.state.registers[n + 1])
}

/// Runs a script, and gives the first registers behind that with the number 0.
fn told<const N: usize>(script: &str) -> [i64; N] {
    let mut ready = ready(script);
    assert!(ready.run("go"), "it fails");
    let mistakes: Vec<_> =
        ready.machine.mistakes().map(|m| (m.operation, m.why.en.clone())).collect();
    assert!(mistakes.is_empty(), "{mistakes:?}");
    registers(&ready)
}

#[test]
fn a_loop_goes_over_everybody_who_is_there() {
    let found = told::<4>(
        "assign reg1 0
         assign reg2 0
         assign reg3 0
         set_fixed_point_multiplier 100
         init_position pos1
         position_set_x pos1 100
         position_set_y pos1 300
         try_for_agents :one
         val_add reg1 1
         agent_is_human :one
         val_add reg2 1
         agent_get_team :team :one
         eq :team 1
         val_add reg3 1
         try_end
         assign reg4 0
         try_for_agents :one pos1 200
         val_add reg4 1
         try_end",
    );
    // The player, his man and his horse are near.
    assert_eq!(found, [5, 4, 2, 3]);
}

#[test]
fn scripts_ask_who_somebody_is() {
    let found = told::<10>(
        "get_player_agent_no :player
         agent_get_troop_id reg1 1
         agent_get_party_id reg2 :player
         agent_get_entry_no reg3 2
         agent_get_horse reg4 :player
         agent_get_rider reg5 reg4
         agent_get_horse reg6 1
         agent_get_item_id reg7 reg4
         agent_get_troop_id reg8 reg4
         agent_get_division reg9 1
         agent_get_team reg10 3
         agent_is_ally 1
         neg|agent_is_ally 2
         agent_is_non_player 1
         neg|agent_is_non_player :player
         agent_is_defender 2
         neg|agent_is_defender 1
         agent_is_ally reg4
         teams_are_enemies 0 1
         neg|teams_are_enemies 0 0",
    );
    assert_eq!(found, [5, 7, 1, 4, 0, -1, i64::from(HORSE), -1, 1, 1]);
}

#[test]
fn a_rider_is_moved_with_his_horse() {
    let mut ready = ready(
        "set_fixed_point_multiplier 100
         agent_get_position pos1 0
         position_get_x reg1 pos1
         position_get_y reg2 pos1
         position_get_z reg3 pos1
         position_move_y pos1 1000
         position_rotate_z pos1 90
         agent_set_position 4 pos1
         agent_get_position pos2 0
         position_get_y reg4 pos2
         position_get_rotation_around_z reg5 pos2",
    );
    assert!(ready.run("go"));
    assert_eq!(registers(&ready), [100, 200, 50, 1200, 90]);
}

#[test]
fn health_is_counted_in_points_and_in_hundredths() {
    let found = told::<5>(
        "agent_set_hit_points 2 50
         store_agent_hit_points reg1 2 1
         agent_set_hit_points 2 45 1
         store_agent_hit_points reg2 2
         agent_set_max_hit_points 2 200
         store_agent_hit_points reg3 2
         agent_set_max_hit_points 2 30 1
         store_agent_hit_points reg4 2 1
         agent_set_hit_points 2 500
         store_agent_hit_points reg5 2 1",
    );
    assert_eq!(found, [30, 75, 38, 30, 30]);
}

#[test]
fn shots_and_weapons_are_given_and_taken() {
    let found = told::<12>(
        "agent_get_wielded_item reg1 0 0
         agent_get_wielded_item reg2 0 1
         agent_get_wielded_item reg3 1 1
         agent_get_ammo reg4 1 1
         agent_set_ammo 1 itm_4 40
         agent_get_ammo_for_slot reg5 1 1
         agent_get_ammo_for_slot reg6 1 2
         agent_refill_ammo 1
         agent_get_ammo reg7 1 0
         agent_set_wielded_item 1 itm_7
         agent_get_ammo reg8 1 1
         agent_set_wielded_item 0 itm_1
         agent_get_wielded_item reg9 0 0
         agent_equip_item 0 itm_5
         agent_get_item_slot reg10 0 4
         agent_unequip_item 0 itm_0
         agent_get_wielded_item reg11 0 0
         agent_equip_item 0 itm_7 3
         agent_get_wielded_item reg12 0 1
         agent_has_item_equipped 0 itm_7
         neg|agent_has_item_equipped 0 itm_0",
    );
    let [sword, shield, helmet] = [SWORD, SHIELD, HELMET].map(i64::from);
    // An axe leaves no hand for the shield.
    assert_eq!(found, [sword, shield, -1, 60, 30, 10, 60, 0, sword + 1, helmet, -1, -1]);
    assert_eq!(i64::from(ARROWS), 4);
}

#[test]
fn a_script_lets_an_arrow_fly() {
    let mut ready = ready(
        "set_fixed_point_multiplier 100
         init_position pos1
         position_set_x pos1 5000
         position_set_z pos1 200
         add_missile 1 pos1 3000 itm_3 0 itm_4 0
         add_missile 1 pos1 3000 itm_99 0 itm_4 0",
    );
    assert!(ready.run("go"));
    let mission = ready.machine.mission.as_ref().unwrap();
    let [arrow] = mission.missiles[..] else { panic!("{} missiles", mission.missiles.len()) };
    assert_eq!((arrow.by, arrow.weapon.kind, arrow.item.kind), (1, BOW, ARROWS));
    assert_eq!((arrow.at, arrow.flies), (Vec3::new(50.0, 0.0, 2.0), Vec3::Y * 30.0));
    let mistakes: Vec<_> = ready.machine.mistakes().map(|own| own.why.en.clone()).collect();
    assert_eq!(mistakes, ["there is no item for the missile"]);
}

#[test]
fn orders_reach_the_divisions_that_they_are_for() {
    let found = told::<8>(
        "team_give_order 0 1 0
         team_give_order 0 1 12
         team_give_order 0 1 4
         team_give_order 0 1 15
         team_get_movement_order reg1 0 1
         team_get_movement_order reg2 0 0
         team_get_hold_fire_order reg3 0 1
         team_get_riding_order reg4 0 1
         team_get_weapon_usage_order reg5 0 1
         agent_set_division 1 4
         team_give_order 0 9 1
         team_get_movement_order reg6 0 8
         agent_get_division reg7 1
         team_set_leader 0 1
         team_get_leader reg8 0
         team_set_order_listener 0 2
         class_is_listening_order 0 2
         neg|class_is_listening_order 0 1
         team_set_order_listener 0 1 1
         class_is_listening_order 0 2
         class_is_listening_order 0 1",
    );
    // With an order for all, he goes back to the division that he came in.
    // Those that have got no order charge.
    assert_eq!(found, [0, 2, 1, 2, 2, 1, 1, 1]);
}

#[test]
fn a_script_sends_somebody_somewhere_and_lets_him_do_something() {
    let mut ready = ready(
        "set_fixed_point_multiplier 100
         init_position pos1
         position_set_x pos1 700
         neg|agent_is_in_special_mode 1
         agent_set_scripted_destination 1 pos1 1
         agent_is_in_special_mode 1
         agent_get_scripted_destination pos2 1
         position_get_x reg1 pos2
         agent_set_animation 1 1 1
         agent_set_animation_progress 1 50 1
         agent_get_animation reg2 1 1
         agent_get_animation reg3 1 0
         agent_get_animation_progress reg4 1 1
         agent_set_speed_modifier 1 150
         agent_get_speed_modifier reg5 1
         agent_get_damage_modifier reg6 1
         agent_add_relation_with_agent 1 0 -1
         neg|agent_is_ally 1",
    );
    assert!(ready.run("go"));
    assert_eq!(registers(&ready), [700, 1, -1, 50, 150, 100]);
    let mission = ready.machine.mission.as_ref().unwrap();
    assert!(mission.agents.minds[1].fights && mission.agents.minds[1].rethinks);
}

/// A module with one mission template: a record for the player, and one for visitors of the other team, who leave
/// their horses at home. Each of the scripts is a trigger of it.
pub fn battle(module: Module, triggers: &[(i64, &str)]) -> Module {
    module.file("item_kinds1.txt", |_| ITEMS.to_owned()).file("mission_templates.txt", |module| {
        let line = |(kind, script): &(i64, &str)| {
            let does = module.operations(script);
            format!("{kind}.000000 0.000000 0.000000 0 {does}\n")
        };
        let count = triggers.len();
        let triggers: String = triggers.iter().map(line).collect();
        format!(
            "missionsfile version 1\n 1\nmst_one one 2  -1\nOne \n\n2 0 4112 0 16 1 0  \n5 8208 256 0 9 1 5 \n{count}\n{triggers}\n\n"
        )
    })
}

/// The one who plays, and a troop with a helmet, a sword and a horse for everybody.
pub fn troops() -> Vec<Troop> {
    let thing = |item: u32| Some(Thing { item: item.into(), modifier: 0, amount: 0 });
    let rider = Troop {
        flags: 0x0140_0000,
        attributes: vec![10],
        things: vec![thing(SWORD), thing(HELMET), thing(HORSE)],
        class: 2,
        ..Troop::default()
    };
    vec![Troop { things: vec![thing(SWORD)], flags: 0x10, ..Troop::default() }, rider]
}

#[test]
fn somebody_comes_with_his_horse_and_the_triggers_are_told() {
    let module = Module::default()
        .script("told", "store_trigger_param_1 :who\nval_add $came 1\nassign $last :who")
        .script("go", "set_spawn_position pos1\nspawn_agent trp_1\nassign $agent reg0\nagent_set_slot $agent 3 8\nagent_get_slot $slot $agent 3");
    let (mut machine, global) = open("spawns", battle(module, &[(-25, "told")]));
    machine.state.campaign.troops = troops();
    machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    let go = machine.program().named("go").unwrap();
    assert!(machine.run(go, &[]));
    let mission = machine.mission.as_ref().unwrap();
    let agent = global(&machine, "$agent") as usize;
    let gear = &mission.agents.gear[agent];
    assert_eq!(mission.agents.len(), 2);
    assert_eq!(gear.items[4].unwrap().kind, HELMET);
    assert_eq!(gear.items[0].unwrap().kind, SWORD);
    let horse = mission.agents.riding[agent].horse.unwrap();
    assert_eq!(mission.agents.lives[horse].health, 120.0);
    let side = mission.agents.sides[horse];
    assert_eq!((side.team, side.group, side.division), (-1, -1, -1));
    assert_eq!((mission.agents.sides[agent].class, mission.agents.sides[agent].division), (2, 2));
    assert_eq!(mission.agents.lives[agent].health, 45.0);
    // The horse is told after its rider.
    assert_eq!((global(&machine, "$came"), global(&machine, "$last")), (2, horse as i64));
    assert_eq!(global(&machine, "$slot"), 8);
}

#[test]
fn a_script_gives_somebody_more_of_a_skill_in_a_battle() {
    // Four levels more of power strike for troop 1.
    let module = Module::default()
        .script("game_get_skill_modifier_for_troop", "store_script_param :troop 1\nstore_script_param :skill 2\ntry_begin\neq :troop trp_1\neq :skill 35\nset_trigger_result 4\ntry_end")
        .script("go", "set_spawn_position pos1\nspawn_agent trp_1\nspawn_agent trp_0");
    let (mut machine, _) = open("skilled", battle(module, &[]));
    machine.state.campaign.troops = troops();
    for troop in &mut machine.state.campaign.troops {
        troop.skills = vec![3; 42];
    }
    machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    let go = machine.program().named("go").unwrap();
    assert!(machine.run(go, &[]));
    let agents = &machine.mission.as_ref().unwrap().agents;
    let of = |troop: i64| {
        let id = agents.origins.iter().position(|own| own.troop == troop).unwrap();
        (agents.able[id].power_strike, agents.able[id].power_draw)
    };
    assert_eq!([of(1), of(0)], [(7, 3), (3, 3)]);
}

#[test]
fn a_script_is_asked_once_about_all_of_a_troop_who_come_in_the_same_step() {
    let module = Module::default()
        .script("game_get_skill_modifier_for_troop", "val_add $asked 1\nset_trigger_result 2")
        .script(
            "go",
            "set_spawn_position pos1\nspawn_agent trp_1\nspawn_agent trp_1\nspawn_agent trp_0",
        );
    let (mut machine, global) = open("asked", battle(module, &[]));
    machine.state.campaign.troops = troops();
    machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    let go = machine.program().named("go").unwrap();
    assert!(machine.run(go, &[]));
    // Four skills of two troops.
    assert_eq!(global(&machine, "$asked"), 8);
    let strikes = &machine.mission.as_ref().unwrap().agents.able;
    assert!(strikes.iter().filter(|able| able.power_strike == 2).count() >= 3);
    // It may say something else later.
    machine.mission.as_mut().unwrap().time += 1.0;
    assert!(machine.run(go, &[]));
    assert_eq!(global(&machine, "$asked"), 16);
}

#[test]
fn a_script_says_how_large_somebody_is() {
    let module = Module::default()
        .script("wse_get_agent_scale", "store_script_param :troop 1\nstore_script_param :horse 2\nset_fixed_point_multiplier 100\ntry_begin\neq :horse itm_6\nset_trigger_result 150\nelse_try\neq :troop trp_1\nset_trigger_result 80\ntry_end")
        .script("go", "set_spawn_position pos1\nspawn_agent trp_1\nagent_get_horse $horse reg0\nagent_get_scale $own reg0\nagent_get_scale $its $horse\nspawn_agent trp_0\nagent_get_scale $usual reg0");
    let (mut machine, global) = open("sizes", battle(module, &[]));
    machine.state.campaign.troops = troops();
    machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    let go = machine.program().named("go").unwrap();
    assert!(machine.run(go, &[]));
    assert_eq!(["$own", "$its", "$usual"].map(|name| global(&machine, name)), [80, 150, 100]);
}

#[test]
fn what_lies_over_a_scene_goes_with_it() {
    let (mut machine, _) = open("scene-over", battle(Module::default(), &[]));
    machine.state.campaign.troops = troops();
    machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    machine.screens.open(crate::screens::opened(0)).unwrap();
    assert!(machine.go_on(&Level) && machine.screens.has_open_presentation());
    machine.call("finish_mission", &[crate::handed(0)]).unwrap();
    assert!(!machine.go_on(&Level));
    assert!(machine.mission.is_none() && !machine.screens.has_presentations());
}

#[test]
fn a_mission_begins_with_those_whom_its_template_names_and_ends_when_a_script_says_so() {
    let module = Module::default()
        .script("before", "store_mission_timer_a $time\nval_mul $order 10\nval_add $order 1\nteam_set_relation 0 3 1")
        .script("comes", "val_mul $order 10\nval_add $order 2")
        .script("after", "val_mul $order 10\nval_add $order 3")
        .script("ends", "val_add $steps 1\nall_enemies_defeated 2\nneg|main_hero_fallen\nset_mission_result 1\nfinish_mission 1")
        .script("go", "modify_visitors_at_site 4\nset_visitor 0 trp_0\nset_visitors 1 trp_1 2\nset_jump_mission 0\njump_to_scene 4");
    let triggers = [(-20, "after"), (-25, "comes"), (-19, "before"), (0, "ends")];
    let (mut machine, global) = open("begins", battle(module, &triggers));
    machine.state.campaign.troops = troops();
    let go = machine.program().named("go").unwrap();
    assert!(machine.run(go, &[]));
    let entries =
        [(0, Vec3::ZERO), (5, Vec3::Y * 50.0)].map(|(n, at)| (n, Frame::upright(at, 0.0)));
    let stage = Stage {
        entries: entries.into(),
        bounds: [Vec2::splat(-100.0), Vec2::splat(100.0)],
        ..Stage::default()
    };
    assert!(machine.begin_mission(rules(), &stage).unwrap().is_empty());
    // Before, then the three people, and then after.
    assert_eq!(global(&machine, "$order"), 12223);
    let mission = machine.mission.as_mut().unwrap();
    let agents = &mission.agents;
    assert_eq!((mission.player, agents.len(), mission.teams[0].leader), (Some(0), 3, Some(0)));
    assert_eq!(agents.sides.iter().map(|side| side.team).collect::<Vec<_>>(), [0, 1, 1]);
    // The record takes their horses away, and gives them a helmet that they have anyway.
    assert!(agents.riding.iter().all(|riding| riding.horse.is_none()));
    assert_eq!(agents.gear[1].items[4].unwrap().kind, HELMET);
    // Everybody comes in a little above the ground.
    assert_eq!(agents.bodies[1].at, Vec3::new(0.0, 50.0, 0.3));
    assert!((agents.bodies[1].at.distance(agents.bodies[2].at) - 1.2).abs() < 1e-5);
    assert_eq!((mission.relation(0, 1) < 0, mission.team(0).unwrap().relations[3]), (true, 1));

    assert!(machine.go_on(&Level) && machine.go_on(&Level));
    assert_eq!((global(&machine, "$steps"), machine.state.campaign.mission_result), (2, 0));
    let mission = machine.mission.as_mut().unwrap();
    assert!(mission.hurt(1, 1000.0, false) && mission.hurt(2, 1000.0, false));
    // It goes on for a second after the word.
    let more = (0..1000).take_while(|_| machine.go_on(&Level)).count();
    assert!((59..=62).contains(&more), "{more}");
    assert!(machine.mission.is_none() && machine.state.campaign.mission_result == 1);
    assert!(!machine.go_on(&Level));
}

#[test]
fn visitors_of_no_troop_are_passed_over_and_no_more_come_than_there_is_room_for() {
    let module = Module::default()
        .script(
            "nobody",
            "modify_visitors_at_site 0\nset_visitors 0 trp_99 50000\nset_visitors 1 trp_1 2",
        )
        .script("endless", "set_visitors 0 trp_1 1000000000000");
    let (mut machine, _) = open("visitors", battle(module, &[]));
    machine.state.campaign.troops = troops();
    let run = |machine: &mut Machine, name: &str| {
        let part = machine.program().named(name).unwrap();
        machine.run(part, &[])
    };
    assert!(run(&mut machine, "nobody"));
    let lacking = machine.begin_mission(rules(), &Stage::default()).unwrap();
    assert!(lacking.len() == 1 && lacking[0].en.contains("troop 99"), "{lacking:?}");
    assert_eq!(machine.mission.take().unwrap().agents.len(), 2);
    // Among so many horses without a rider there is room for five more, and each of them has a horse as well.
    machine.begin_mission(rules(), &Stage::default()).unwrap();
    let mission = machine.mission.as_mut().unwrap();
    for n in 0..59_995 {
        let at = Vec3::new((n % 250) as f32, (n / 250) as f32, 0.0) * 5.0;
        mission.arrive(Arrival { kind: Kind::Horse, ..soldier(-1, -1, at, &[]) }).unwrap();
    }
    machine.call("add_visitors_to_current_scene", &[1, 1, 50, 0, 0].map(crate::handed)).unwrap();
    assert!(machine.go_on(&Level));
    assert_eq!(machine.mission.as_ref().unwrap().agents.len(), 60_000);
    let why = machine.mistakes().last().unwrap().why.en.clone();
    assert!(why.contains("room for 60000"), "{why}");
    assert!(!run(&mut machine, "endless"));
}

#[test]
fn a_mission_that_nobody_has_named_is_told() {
    let (mut machine, _) = open("unnamed", battle(Module::default(), &[]));
    machine.state.campaign.next.mission = 7;
    let why = machine.begin_mission(rules(), &Stage::default()).unwrap_err();
    assert_eq!(why.en, "there is no mission template 7");
    assert!(machine.mission.is_none());
}

#[test]
fn clocks_and_places_of_the_mission() {
    let mut ready = ready(
        "store_mission_timer_a reg1
         reset_mission_timer_b
         store_mission_timer_b reg2
         store_mission_timer_a_msec reg3
         set_fixed_point_multiplier 1000
         entry_point_get_position pos1 5
         position_get_x reg4 pos1
         neg|entry_point_is_auto_generated 5
         entry_point_is_auto_generated 6
         mission_set_time_speed 500
         mission_get_time_speed reg5
         set_battle_advantage -3
         get_battle_advantage reg6
         finish_mission 4
         store_remaining_team_no reg7
         store_enemy_count reg8",
    );
    let mission = ready.machine.mission.as_mut().unwrap();
    mission.time = 12.5;
    let frame = Frame::upright(Vec3::X * 8.0, 0.0);
    assert!(mission.set_entry(5, Entry { frame, generated: false }));
    assert!(ready.run("go"));
    assert_eq!(registers(&ready), [12, 0, 12500, 8000, 500, -3, -1, 2]);
    assert_eq!(ready.machine.mission.as_ref().unwrap().ends, Some(16.5));
}

#[test]
fn what_is_not_there_is_told_and_changes_nothing() {
    let script = "agent_get_troop_id reg1 77
         store_agent_hit_points reg2 77
         agent_set_team 77 1
         get_player_agent_no reg3";
    let mut ready = ready(script);
    let before = ready.machine.mission.clone();
    assert!(ready.run("go"));
    assert_eq!(registers(&ready), [0, 0, 0]);
    assert_eq!(ready.machine.mission, before);
    let mistakes: Vec<_> =
        ready.machine.mistakes().map(|m| (m.operation, m.why.en.clone())).collect();
    assert_eq!(mistakes.len(), 3);
    assert_eq!(mistakes[0], ("agent_get_troop_id", "there is no agent 77".into()));

    // On the map there is no mission at all.
    ready.machine.mission = None;
    assert!(ready.run("go"));
    assert_eq!(registers(&ready), [0, 0, -1]);
}

#[test]
fn whoever_cannot_die_gets_up_again_and_others_fall_from_their_horse() {
    let mut ready = ready("agent_is_alive 0");
    let mission = ready.machine.mission.as_mut().unwrap();
    mission.agents.lives[1].cannot_die = true;
    assert!(!mission.hurt(1, 100.0, false) && mission.agents.is_alive(1));
    assert!(!mission.hurt(0, 20.0, false) && mission.hurt(0, 50.0, true));
    assert_eq!(mission.agents.lives[0].status, Status::Wounded);
    assert_eq!((mission.agents.riding[0].horse, mission.agents.riding[4].rider), (None, None));
    assert!(!ready.run("go"));
}

/// Runs this very often, and says whether the machine has put an end to it.
fn ends(ready: &mut Ready) -> bool {
    ready.machine.most = 1_000_000;
    let went = ready.run("go");
    !went && ready.machine.stopped().is_some()
}

#[test]
fn looking_at_everybody_counts_as_work() {
    let empty =
        "init_position pos1\nposition_set_x pos1 9000000\ntry_for_agents :one pos1 1\ntry_end";
    let looks = [
        empty,
        "store_enemy_count reg1",
        "store_remaining_team_no reg1",
        "agent_get_number_of_enemies_following reg1 0",
        "team_give_order 0 9 1",
    ];
    for look in looks {
        // 2000 times past 1000 people is more work than there may be, though it is little to read.
        let mut ready = ready(&format!("try_for_range :n 0 2000\n{look}\ntry_end"));
        let mission = ready.machine.mission.as_mut().unwrap();
        for n in 0..1000 {
            mission.arrive(soldier(9, 1, Vec3::X * n as f32, &[])).unwrap();
        }
        assert!(ends(&mut ready), "{look}");
    }
}

#[test]
fn entry_points_have_numbers_that_can_be() {
    let mut ready = ready(
        "entry_point_set_position 9 pos1
         entry_point_set_position -1 pos1
         try_for_range :n 1000 3000
         entry_point_set_position :n pos1
         try_end",
    );
    assert!(ready.run("go"));
    let mission = ready.machine.mission.as_ref().unwrap();
    assert!(mission.entry(9).is_some() && mission.entry(1023).is_some());
    assert!(mission.entry(1024).is_none() && mission.entry(-1).is_none());
    assert_eq!(ready.machine.mistakes().map(|m| m.times).sum::<u64>(), 1 + 1976);
}

#[test]
fn whoever_comes_is_alive_whatever_his_troop_says() {
    let mut ready = ready(
        "agent_set_hit_points 5 100
         store_agent_hit_points reg1 5 1
         agent_set_hit_points 6 50 1
         store_agent_hit_points reg2 6",
    );
    let mission = ready.machine.mission.as_mut().unwrap();
    for health in [-20.0, f32::NAN] {
        mission.arrive(Arrival { health, ..soldier(9, 1, Vec3::ZERO, &[]) }).unwrap();
    }
    assert!(ready.run("go"));
    assert_eq!(registers(&ready), [1, 100]);

    // The same through a troop, whose attributes come from the module.
    let mut ready = Module::default().script("go", "spawn_agent trp_0").machine();
    let troop = Troop { attributes: vec![-5000], hurt: i64::MIN, ..Troop::default() };
    ready.machine.state.campaign.troops = vec![troop];
    ready.machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    assert!(ready.run("go"));
    assert_eq!(ready.machine.mission.unwrap().agents.lives[0].most, 1.0);
}

#[test]
fn there_is_an_end_to_relations_between_single_people() {
    let mut ready = ready(
        "try_for_agents :one
         try_for_agents :other
         agent_add_relation_with_agent :one :other 1
         try_end
         try_end",
    );
    let mission = ready.machine.mission.as_mut().unwrap();
    for _ in 0..400 {
        mission.arrive(soldier(9, 1, Vec3::ZERO, &[])).unwrap();
    }
    assert!(!ready.run("go"));
    let why = &ready.machine.stopped().unwrap().why.en;
    assert!(why.contains("no room for more"), "{why}");
    let mission = ready.machine.mission.as_mut().unwrap();
    assert_eq!((mission.unrelate(0), mission.unrelate(0)), (405, 0));
}

#[test]
fn a_quiver_may_say_that_it_holds_less_than_nothing() {
    let mut rules = Arc::unwrap_or_clone(rules());
    rules.items[ARROWS as usize].ammo = -7;
    rules.items[SHIELD as usize].hit_points = i32::MAX;
    let large = Item::new(&rules.items, ARROWS, 42);
    assert_eq!((large.ammo, large.most_ammo(&rules.items)), (0, 0));
    assert_eq!(Item::new(&rules.items, SHIELD, 29).hit_points, i32::MAX);
    let mut ready = ready(
        "agent_set_ammo 1 itm_4 5
         agent_set_item_slot_ammo 1 1 5
         agent_refill_ammo 1
         agent_get_ammo reg1 1 0",
    );
    ready.machine.mission.as_mut().unwrap().rules = Arc::new(rules);
    assert!(ready.run("go"));
    assert_eq!(registers(&ready), [0]);
}

#[test]
fn each_point_of_strength_adds_one_of_health() {
    let health = |strength: i64, ironflesh: i64| {
        let mut troop =
            Troop { attributes: vec![strength], skills: vec![0; 42], ..Troop::default() };
        troop.skills[36] = ironflesh;
        troop.most_health(&Default::default())
    };
    assert_eq!([health(0, 0), health(7, 5), health(30, 10), health(63, 10)], [35, 52, 85, 118]);
}
