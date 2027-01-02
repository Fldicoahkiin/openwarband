//! What scripts do with the props of a scene.

use crate::{
    agents::{battle, rules, soldier},
    campaign::open,
    support::Module,
};
use glam::{Mat3, Vec2, Vec3};
use openwarband_mission::{
    Footing, Frame, Ground, Level, PropKind, Rulebook, STEP, Sort, Standing, Touch, Walk,
};
use openwarband_script::{Event, Machine, Source, Stage};
use std::sync::Arc;

/// A door with 50 points that can be thrown about, a wall, its ruin, and something that only the editor shows. The door has these
/// triggers.
fn props(module: &Module, triggers: &[(i64, &str)]) -> String {
    let own: String = (triggers.iter())
        .map(|(kind, script)| format!("{kind}.000000  {}\n", module.operations(script)))
        .collect();
    format!(
        "scene_propsfile version 1\n 4\nspr_door 360448 50 door bo_door {}\n{own}\nspr_wall 0 0 wall bo_wall 0\n\nspr_ruin 0 0 ruin 0 0\n\nspr_barrier 16384 0 barrier bo_barrier 0\n\n",
        triggers.len()
    )
}

fn standing(sort: Sort, name: &str, x: f32) -> Standing {
    let at = Frame::upright(Vec3::new(x, 0.0, 1.0), 0.0);
    Standing { sort, name: name.into(), at, scale: Vec3::new(1.0, 2.0, 3.0), variations: [3, 4] }
}

/// A mission in a scene with an entry point, a door, a plant, a wall, another door, a sword and a barrier, in
/// this order, whose template and whose door have these triggers. `go` is a script to run in it.
pub fn begin(
    name: &str,
    module: Module,
    template: &[(i64, &str)],
    door: &[(i64, &str)],
) -> (Machine, impl Fn(&Machine, &str) -> i64) {
    let table = props(&module, door);
    let module = battle(module, template).file("scene_props.txt", |_| table.clone());
    let (mut machine, global) = open(name, module);
    machine.state.campaign.next.mission = 0;
    let read = openwarband_module::read("scene_props.txt", table.clone().into()).unwrap();
    let rules = Rulebook { props: PropKind::all(&read), ..Rulebook::clone(&rules()) };
    let things = vec![
        standing(Sort::Entry, "", 0.0),
        standing(Sort::Prop, "spr_door", 10.0),
        standing(Sort::Plant, "bush", 20.0),
        standing(Sort::Prop, "spr_wall", 30.0),
        standing(Sort::Prop, "spr_door", 40.0),
        standing(Sort::Item, "itm_sword", 50.0),
        standing(Sort::Prop, "spr_barrier", 60.0),
        standing(Sort::Prop, "spr_unknown", 70.0),
    ];
    let stage = Stage { things, ..Stage::default() };
    assert!(machine.begin_mission(Arc::new(rules), &stage).unwrap().is_empty());
    (machine, global)
}

fn run(machine: &mut Machine, name: &str) {
    let part = machine.program().named(name).unwrap();
    assert!(machine.run(part, &[]), "{name} fails: {:?}", machine.stopped());
}

fn mistakes(machine: &Machine) -> Vec<String> {
    machine.mistakes().map(|own| own.why.en.clone()).collect()
}

#[test]
fn props_are_found_by_their_kind_and_keep_their_numbers() {
    let module = Module::default()
        .script("before", "replace_scene_props 1 2\nscene_prop_get_num_instances $before 0")
        .script(
            "init",
            "store_trigger_param_1 :door
             val_mul $doors 10
             val_add $doors :door
             scene_prop_set_slot :door 5 77
             set_fixed_point_multiplier 100
             get_trigger_object_position pos1
             position_get_x $x pos1",
        )
        .script(
            "go",
            "set_fixed_point_multiplier 100
             scene_prop_get_num_instances reg1 0
             scene_prop_get_instance reg2 0 1
             scene_prop_get_num_instances reg3 1
             scene_prop_get_instance reg4 2 0
             prop_instance_get_scene_prop_kind reg5 reg4
             scene_item_get_num_instances reg6 0
             scene_item_get_instance reg7 0 0
             prop_instance_get_position pos1 reg4
             position_get_x reg8 pos1
             prop_instance_get_scale pos2 reg4
             position_get_scale_y reg9 pos2
             prop_instance_get_variation_id reg10 1
             prop_instance_get_variation_id_2 reg11 1
             scene_prop_get_visibility reg12 1
             scene_prop_get_visibility reg13 6
             scene_prop_get_slot reg14 4 5
             scene_prop_get_hit_points reg15 4
             prop_instance_is_valid 4
             neg|prop_instance_is_valid 400
             assign reg20 0
             try_for_prop_instances :one
             val_add reg20 1
             try_end
             assign reg21 0
             try_for_prop_instances :one 0 1
             val_mul reg21 10
             val_add reg21 :one
             try_end
             assign reg22 0
             try_for_prop_instances :one 2
             val_add reg22 :one
             try_end",
        );
    let (mut machine, global) = begin("props", module, &[(-19, "before")], &[(-40, "init")]);
    // Each door has begun, in the order of the file.
    assert_eq!((global(&machine, "$before"), global(&machine, "$doors")), (2, 14));
    assert_eq!(global(&machine, "$x"), 4000);
    run(&mut machine, "go");
    let told = &machine.state.registers[1..16];
    assert_eq!(told, [2, 4, 0, 3, 2, 1, 5, 3000, 200, 3, 4, 1, 0, 77, 50]);
    // All eight things, the five props of the scene, and the only ruin.
    assert_eq!(machine.state.registers[20..23], [8, 13_467, 3]);
    assert_eq!(mistakes(&machine), [""; 0]);
}

#[test]
fn a_door_opens_in_its_time_and_the_triggers_hear_of_it() {
    let module = Module::default()
        .script(
            "goes",
            "store_trigger_param_2 $left\nval_add $steps 1\nprop_instance_is_animating $going 1",
        )
        .script("arrives", "store_trigger_param_1 $arrived\nprop_instance_is_animating $going 1")
        .script(
            "go",
            "set_fixed_point_multiplier 100
             prop_instance_get_position pos1 1
             position_rotate_z pos1 90
             position_move_z pos1 200
             prop_instance_animate_to_position 1 pos1 50
             prop_instance_get_animation_target_position pos2 1
             position_get_z reg1 pos2
             prop_instance_get_position pos3 1
             position_get_z reg2 pos3",
        )
        .script(
            "where",
            "set_fixed_point_multiplier 100
             prop_instance_get_position pos1 1
             position_get_z reg1 pos1
             position_get_rotation_around_z reg2 pos1
             prop_instance_get_starting_position pos1 1
             position_get_z reg3 pos1",
        )
        .script("stop", "prop_instance_stop_animating 1");
    let (mut machine, global) = begin("door", module, &[], &[(-45, "goes"), (-46, "arrives")]);
    run(&mut machine, "go");
    assert_eq!(machine.state.registers[1..3], [300, 100]);
    for _ in 0..15 {
        assert!(machine.go_on(&Level));
    }
    run(&mut machine, "where");
    assert_eq!(machine.state.registers[1..4], [200, 45, 100]);
    assert_eq!((global(&machine, "$left"), global(&machine, "$going")), (250, 1));
    for _ in 0..20 {
        assert!(machine.go_on(&Level));
    }
    run(&mut machine, "where");
    assert_eq!(machine.state.registers[1..4], [300, 90, 100]);
    assert_eq!((global(&machine, "$arrived"), global(&machine, "$steps")), (1, 29));
    assert_eq!(global(&machine, "$going"), 0);
    // One that is stopped stays where it is, and nobody hears that it has arrived.
    run(&mut machine, "go");
    assert!(machine.go_on(&Level));
    run(&mut machine, "stop");
    let steps = global(&machine, "$steps");
    assert!(machine.go_on(&Level) && machine.go_on(&Level));
    assert_eq!(global(&machine, "$steps"), steps);
    let door = machine.mission.as_ref().unwrap().things.get(1).unwrap().at;
    assert!((3.0..3.1).contains(&door.at.z), "{door:?}");
}

#[test]
fn a_wheel_rolls_while_it_goes() {
    let module = Module::default().script(
        "go",
        "set_fixed_point_multiplier 100
         prop_instance_initialize_rotation_angles 1
         prop_instance_get_position pos1 1
         prop_instance_rotate_to_position 1 pos1 100 72000",
    );
    let (mut machine, _) = begin("wheel", module, &[], &[]);
    run(&mut machine, "go");
    let turned = |machine: &Machine| {
        let thing = machine.mission.as_ref().unwrap().things.get(1).unwrap().clone();
        (thing.at, thing.frame().axes.y_axis)
    };
    let (at, _) = turned(&machine);
    // An eighth of the time is a quarter of two rounds.
    for _ in 0..(0.125 / STEP).round() as usize {
        machine.go_on(&Level);
    }
    let (now, ahead) = turned(&machine);
    assert_eq!(now, at);
    assert!(ahead.distance(Vec3::Z) < 0.15, "{ahead}");
}

#[test]
fn a_script_puts_up_props_and_takes_them_away() {
    let module = Module::default()
        .script("init", "store_trigger_param_1 $began")
        .script(
            "go",
            "set_fixed_point_multiplier 100
             init_position pos1
             position_set_x pos1 700
             set_spawn_position pos1
             spawn_scene_prop 0
             assign $door reg0
             scene_prop_set_slot $door 9 5
             scene_prop_get_slot $slot $door 9
             scene_prop_get_num_instances $count 0
             spawn_item itm_0 3 2
             assign $sword reg0
             scene_spawned_item_get_instance $found 0 0
             scene_prop_set_team $door 3
             scene_prop_get_team $team $door
             scene_prop_set_hit_points $door 200
             scene_prop_set_cur_hit_points $door 20
             scene_prop_get_hit_points $points $door
             prop_instance_refill_hit_points $door
             scene_prop_get_hit_points $full $door
             prop_instance_set_scale $door 100 -200 0
             scene_prop_fade_out 1 100
             scene_prop_enable_after_time 1 250",
        )
        .script("away", "scene_prop_remove $door\nscene_prop_get_num_instances $count 0");
    let (mut machine, global) = begin("spawned", module, &[], &[(-40, "init")]);
    run(&mut machine, "go");
    let names = ["$door", "$began", "$slot", "$count", "$sword", "$found"];
    assert_eq!(names.map(|name| global(&machine, name)), [8, 8, 5, 3, 9, 9]);
    let names = ["$team", "$points", "$full"];
    assert_eq!(names.map(|name| global(&machine, name)), [3, 20, 200]);
    let things = &machine.mission.as_ref().unwrap().things;
    let door = things.get(8).unwrap();
    assert_eq!((door.at.at, door.sort), (Vec3::X * 7.0, Sort::SpawnedProp));
    // Nothing is without a size.
    assert_eq!(door.scale, Vec3::new(1.0, -2.0, 1e-3));
    assert_eq!((things.get(9).unwrap().modifier, things.get(1).unwrap().usable_at), (3, 2.5));
    run(&mut machine, "away");
    assert_eq!(global(&machine, "$count"), 2);
    let steps = |machine: &mut Machine, count: usize| {
        (0..count).for_each(|_| assert!(machine.go_on(&Level)));
        let things = &machine.mission.as_ref().unwrap().things;
        (things.get(1).unwrap().opacity, things.get(9).unwrap().there)
    };
    let (opacity, there) = steps(&mut machine, 30);
    assert!((opacity - 0.5).abs() < 0.02 && there, "{opacity}");
    // The sword lies there for two seconds.
    assert_eq!(steps(&mut machine, 100), (0.0, false));
    assert_eq!(mistakes(&machine), [""; 0]);
}

#[test]
fn what_a_scene_does_not_have_is_told() {
    let module = Module::default().script(
        "go",
        "assign reg1 5
         prop_instance_get_scene_prop_kind reg1 99
         assign reg2 5
         try_begin
         scene_prop_get_instance reg2 0 2
         assign reg3 1
         try_end
         spawn_scene_prop 44
         prop_instance_set_position -1 pos1
         prop_instance_get_position pos1 -1
         spawn_item itm_99 0
         scene_prop_get_hit_points reg4 99",
    );
    let (mut machine, _) = begin("lacking", module, &[], &[]);
    run(&mut machine, "go");
    assert_eq!(machine.state.registers[1..5], [5, -1, 0, 0]);
    let told = [
        "there is no prop instance 99 in this scene",
        "there is no scene prop 44",
        "there is no prop instance -1 in this scene",
        "there is no prop instance -1 in this scene",
        "there is no item 99",
        "there is no prop instance 99 in this scene",
    ];
    assert_eq!(mistakes(&machine), told);
    assert_eq!(machine.mission.as_ref().unwrap().things.len(), 8);
}

#[test]
fn a_script_cannot_put_up_more_than_there_is_room_for() {
    let module =
        Module::default().script("go", "try_for_range :n 0 1000000\nspawn_scene_prop 1\ntry_end");
    let (mut machine, _) = begin("many", module, &[], &[]);
    let part = machine.program().named("go").unwrap();
    assert!(!machine.run(part, &[]));
    assert!(machine.stopped().unwrap().why.en.contains("room for 65536"));
}

#[test]
fn sounds_come_from_places_people_and_props() {
    let module = Module::default().script(
        "go",
        "set_fixed_point_multiplier 100
         init_position pos1
         position_set_y pos1 300
         play_sound_at_position 7 pos1
         prop_instance_play_sound 1 8 2
         prop_instance_stop_sound 1",
    );
    let (mut machine, _) = begin("sounds", module, &[], &[]);
    run(&mut machine, "go");
    let sound = |sound, from, flags| Event::Sound { sound, from, flags };
    let told = [
        sound(Some(7), Source::At([0.0, 3.0, 0.0]), 0),
        sound(Some(8), Source::Prop(1), 2),
        sound(None, Source::Prop(1), 0),
    ];
    assert_eq!(machine.take_events(), told);
}

#[test]
fn axes_of_a_place_do_not_change_the_size_of_a_prop() {
    let module = Module::default().script(
        "go",
        "set_fixed_point_multiplier 100
         init_position pos1
         position_set_scale_x pos1 500
         prop_instance_set_position 1 pos1",
    );
    let (mut machine, _) = begin("axes", module, &[], &[]);
    run(&mut machine, "go");
    let door = machine.mission.as_ref().unwrap().things.get(1).unwrap().clone();
    assert_eq!((door.at.axes, door.scale), (Mat3::IDENTITY, Vec3::new(1.0, 2.0, 3.0)));
}

/// Ground that rises to the right by half a metre for each metre, and the second door as a roof two metres
/// above it.
pub struct Slope;

impl Ground for Slope {
    fn walk(&self, walk: &Walk) -> Footing {
        Footing::level(walk.foot + walk.way)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        let normal = Vec3::new(-0.5, 0.0, 1.0).normalize();
        let meets = |high: f32, thing: Option<usize>| {
            let [a, b] = [from, to].map(|at| at.z - at.x * 0.5 - high);
            let at = from.lerp(to, a / (a - b));
            (a >= 0.0 && b < 0.0).then_some(Touch { at, normal, thing })
        };
        meets(2.0, Some(4)).or_else(|| meets(0.0, None))
    }

    fn terrain(&self, at: Vec2) -> Option<f32> {
        Some(at.x * 0.5)
    }
}

#[test]
fn places_are_put_on_the_ground_and_rays_say_what_they_meet() {
    let module = Module::default().script(
        "go",
        "set_fixed_point_multiplier 100
         init_position pos1
         position_set_x pos1 1000
         position_set_z pos1 600
         position_get_distance_to_ground_level reg1 pos1
         position_get_distance_to_terrain reg2 pos1
         position_set_z_to_ground_level pos1
         position_get_z reg3 pos1
         position_set_z pos1 -300
         position_set_z_to_ground_level pos1
         position_get_z reg4 pos1
         position_set_z pos1 5000
         init_position pos2
         position_set_x pos2 1000
         neg|position_has_line_of_sight_to_position pos1 pos2
         position_set_z pos2 800
         position_has_line_of_sight_to_position pos1 pos2
         position_rotate_x pos1 -90
         assign reg5 9
         cast_ray reg5 pos3 pos1
         position_get_z reg6 pos3
         neg|cast_ray reg7 pos3 pos1 1000",
    );
    let (mut machine, _) = begin("slope", module, &[], &[]);
    machine.ground = Some(std::rc::Rc::new(Slope));
    run(&mut machine, "go");
    assert_eq!(machine.state.registers[1..8], [100, 100, 500, 500, 4, 700, -1]);
    let hit = Frame::from(machine.state.positions[3]);
    assert!(hit.axes.y_axis.distance(Vec3::new(0.5, 0.0, -1.0).normalize()) < 1e-5);
    assert_eq!(mistakes(&machine), [""; 0]);
}

#[test]
fn a_prop_that_is_struck_breaks_and_its_triggers_say_what_that_does() {
    let module = Module::default()
        .script(
            "hit",
            "store_trigger_param_1 $prop
             store_trigger_param_2 $damage
             store_trigger_param_3 $by
             set_fixed_point_multiplier 1
             position_get_x $attacker pos2
             try_begin
             eq $damage 30
             set_trigger_result 10
             try_end",
        )
        .script("destroyed", "store_trigger_param_2 $breaker\nval_add $broken 1");
    let (mut machine, global) = begin("struck", module, &[], &[(-42, "hit"), (-43, "destroyed")]);
    machine.mission.as_mut().unwrap().arrive(soldier(0, 0, Vec3::ZERO, &[])).unwrap();
    machine.mission.as_mut().unwrap().arrive(soldier(0, 0, Vec3::ZERO, &[])).unwrap();
    let strike = |machine: &mut Machine, damage: i64| {
        let values = [1, 1, damage, 1].map(openwarband_script::Handed::Number);
        machine.call("prop_instance_receive_damage", &values).unwrap();
        machine.mission.as_ref().unwrap().things.get(1).unwrap().clone()
    };
    // The trigger makes ten out of thirty.
    let door = strike(&mut machine, 30);
    assert_eq!((door.hit_points, door.solid), (40.0, true));
    let told = ["$prop", "$damage", "$by", "$attacker"].map(|name| global(&machine, name));
    assert_eq!(told, [1, 30, 1, 1]);
    let door = strike(&mut machine, 45);
    assert_eq!((door.hit_points, door.solid), (-5.0, false));
    assert_eq!((global(&machine, "$broken"), global(&machine, "$breaker")), (1, 1));
    // What is broken cannot be broken again.
    strike(&mut machine, 45);
    assert_eq!(global(&machine, "$broken"), 1);
}

#[test]
fn it_is_known_which_props_scripts_put_up() {
    let module = Module::default().script(
        "go",
        "spawn_scene_prop 2\nassign :kind 3\nspawn_scene_prop :kind\nspawn_scene_prop 1\nspawn_item itm_0 1",
    );
    let (machine, _) = begin("named", module, &[], &[]);
    assert_eq!(machine.given("spawn_scene_prop", 0).into_iter().collect::<Vec<_>>(), [1, 2]);
    assert_eq!(machine.given("spawn_item", 0).into_iter().collect::<Vec<_>>(), [0]);
}

#[test]
fn props_are_replaced_in_one_go_and_every_look_at_them_counts() {
    let module = Module::default()
        .script("many", "try_for_range :n 0 20000\nspawn_scene_prop 1\ntry_end")
        .script("go", "replace_scene_props 1 2\nreplace_scene_props 2 2\nreplace_scene_props 2 1")
        .script("one", "scene_prop_remove 3\nreplace_prop_instance 9 2")
        .script(
            "endless",
            "try_for_range :n 0 1000000\nreplace_scene_props 1 2\nreplace_scene_props 2 1\ntry_end",
        );
    let (mut machine, _) = begin("replaced", module, &[], &[]);
    run(&mut machine, "many");
    run(&mut machine, "go");
    let count = |machine: &Machine, kind: i64| {
        machine.mission.as_ref().unwrap().things.of(Sort::Prop, kind).len()
    };
    // Those that were a ruin before are walls now, too.
    assert_eq!((count(&machine, 1), count(&machine, 2)), (20_001, 0));
    let all = machine.mission.as_ref().unwrap().things.of(Sort::Prop, 1).to_vec();
    assert!(all.is_sorted() && all[0] == 3 && all[1] == 8);
    run(&mut machine, "one");
    assert_eq!((count(&machine, 1), count(&machine, 2)), (19_999, 1));
    // A script that does nothing else than this is stopped after a while.
    let part = machine.program().named("endless").unwrap();
    machine.most = 10_000_000;
    assert!(!machine.run(part, &[]) && machine.stopped().is_some());
}

#[test]
fn a_prop_that_strikes_itself_is_struck_again_in_the_next_step() {
    let module = Module::default()
        .script(
            "hit",
            "val_add $hits 1
             prop_instance_receive_damage 1 0 1 1
             prop_instance_receive_damage 1 0 1 1",
        )
        .script("go", "scene_prop_set_hit_points 1 1000000\nprop_instance_receive_damage 1 0 1 1");
    let (mut machine, global) = begin("again", module, &[], &[(-42, "hit")]);
    machine.mission.as_mut().unwrap().arrive(soldier(0, 0, Vec3::ZERO, &[])).unwrap();
    run(&mut machine, "go");
    assert_eq!(global(&machine, "$hits"), 1);
    // Two come out of each.
    let hits: Vec<i64> = (0..3)
        .map(|_| {
            assert!(machine.go_on(&Level));
            global(&machine, "$hits")
        })
        .collect();
    assert_eq!(hits, [3, 7, 15]);
    // They get more and more, and still no step takes longer than a run may.
    machine.most = 20_000;
    for _ in 0..20 {
        let before = global(&machine, "$hits");
        assert!(machine.go_on(&Level));
        assert!(global(&machine, "$hits") - before < 20_000);
    }
}

/// Ground that takes a thousand looks for every question.
struct Costly(std::cell::Cell<u64>);

impl Ground for Costly {
    fn walk(&self, walk: &Walk) -> Footing {
        Footing::level(walk.foot)
    }

    fn touches(&self, _: Vec3, _: Vec3) -> Option<Touch> {
        self.0.set(self.0.get() + 1000);
        None
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        self.0.set(self.0.get() + 1000);
        None
    }

    fn looked(&self) -> u64 {
        self.0.get()
    }
}

#[test]
fn a_question_to_the_ground_costs_what_it_looks_at() {
    let module = Module::default().script(
        "go",
        "try_for_range :n 0 100\nposition_get_distance_to_ground_level reg1 pos1\ntry_end",
    );
    let (mut machine, _) = begin("costly", module, &[], &[]);
    machine.ground = Some(std::rc::Rc::new(Costly(Default::default())));
    let before = machine.count();
    run(&mut machine, "go");
    // There is nothing below, so that the bare ground is asked for, too.
    assert!((200_000..210_000).contains(&(machine.count() - before)));
}

#[test]
fn what_props_begin_with_has_an_end_and_they_stay_in_the_world() {
    let module = Module::default()
        .script("init", "val_add $began 1\ntry_for_range :n 0 100000\nval_add :x 1\ntry_end")
        .script("go", "set_fixed_point_multiplier 1\ninit_position pos1\nposition_set_x pos1 2000000000\nprop_instance_set_position 1 pos1");
    let (mut machine, global) = begin("endless_init", module, &[], &[(-40, "init")]);
    assert_eq!(global(&machine, "$began"), 2);
    run(&mut machine, "go");
    let x = machine.mission.as_ref().unwrap().things.get(1).unwrap().at.at.x;
    assert_eq!(x, 100_000.0);
    // The same scene again, with less time than one of them takes.
    machine.most = 50_000;
    let things = [10.0, 20.0, 30.0].map(|x| standing(Sort::Prop, "spr_door", x)).to_vec();
    let rules = machine.mission.as_ref().unwrap().rules.clone();
    machine.begin_mission(rules, &Stage { things, ..Stage::default() }).unwrap();
    assert_eq!(global(&machine, "$began"), 3);
    let last = mistakes(&machine).pop().unwrap();
    assert!(last.contains("take too long"), "{last}");
}

#[test]
fn what_breaks_because_something_else_has_waits_for_the_next_step() {
    let module = Module::default()
        .script(
            "broken",
            "store_trigger_param_1 :door
             val_mul $order 10
             val_add $order :door
             eq :door 1
             prop_instance_receive_damage 4 -1 100
             scene_prop_get_hit_points $left 4",
        )
        .script("go", "prop_instance_receive_damage 1 -1 100");
    let (mut machine, global) = begin("chain", module, &[], &[(-43, "broken")]);
    run(&mut machine, "go");
    // The other door is broken at once, and its triggers run later.
    assert_eq!((global(&machine, "$order"), global(&machine, "$left")), (1, -50));
    assert!(machine.go_on(&Level));
    assert_eq!(global(&machine, "$order"), 14);
}

#[test]
fn what_runs_within_a_trigger_has_no_time_of_its_own() {
    let module = Module::default()
        .script(
            "init",
            "eq $on 1\nval_add $began 1\ntry_for_range :n 0 100\nspawn_scene_prop 0\ntry_end",
        )
        .script("go", "assign $on 1\nspawn_scene_prop 0");
    let (mut machine, global) = begin("nested", module, &[], &[(-40, "init")]);
    // Each of them puts up a hundred others within itself, and so on. That ends with the time of the first.
    let before = machine.count();
    machine.most = 100_000;
    let part = machine.program().named("go").unwrap();
    machine.run(part, &[]);
    assert!(machine.count() - before < 200_000, "{}", machine.count() - before);
    assert!(global(&machine, "$began") > 1);
}

#[test]
fn the_mesh_of_a_prop_goes_through_its_frames_and_gets_other_materials() {
    let look = |name: &str| {
        format!(
            "prop_instance_get_current_deform_frame ${name} 1\nprop_instance_get_current_deform_progress ${name}_done 1"
        )
    };
    let module = Module::default()
        .script("go", "prop_instance_deform_in_range 1 10 30 1000")
        .script("half", &look("half"))
        .script("ends", &look("ends"))
        .script("cycles", "prop_instance_deform_in_cycle_loop 1 0 40 1000")
        .script("later", &look("later"))
        .script(
            "still",
            &format!(
                "prop_instance_deform_to_time 1 7\nprop_instance_set_material 1 0 \"@wood\"\nprop_instance_set_material 1 0 \"@stone\"\n{}",
                look("still")
            ),
        )
        .script("all", "prop_instance_set_material 1 -1 \"@gold\"");
    let (mut machine, global) = begin("frames", module, &[], &[]);
    let seconds = |machine: &mut Machine, seconds: f32| {
        (0..(seconds / STEP).round() as usize).for_each(|_| assert!(machine.go_on(&Level)));
    };
    run(&mut machine, "go");
    seconds(&mut machine, 0.5);
    run(&mut machine, "half");
    seconds(&mut machine, 1.0);
    run(&mut machine, "ends");
    run(&mut machine, "cycles");
    seconds(&mut machine, 2.25);
    run(&mut machine, "later");
    run(&mut machine, "still");
    let told = |name: &str| [global(&machine, name), global(&machine, &format!("{name}_done"))];
    assert_eq!((told("$half"), told("$ends")), ([20, 50], [30, 100]));
    assert_eq!((told("$later"), told("$still")), ([10, 25], [7, 100]));
    let paints = |machine: &Machine| {
        let things = &machine.mission.as_ref().unwrap().things;
        things.get(1).unwrap().paints.iter().map(|(part, _)| *part).collect::<Vec<_>>()
    };
    assert_eq!(paints(&machine), [0]);
    run(&mut machine, "all");
    assert_eq!(paints(&machine), [-1]);
}

#[test]
fn a_prop_that_is_thrown_falls_slides_and_comes_to_rest() {
    let module = Module::default().script(
        "go",
        "set_fixed_point_multiplier 100
         init_position pos1
         position_set_x pos1 200
         position_set_y pos1 50
         prop_instance_dynamics_set_properties 1 pos1
         init_position pos1
         position_set_y pos1 800
         prop_instance_dynamics_apply_impulse 1 pos1
         prop_instance_dynamics_set_velocity 3 pos1",
    );
    let (mut machine, _) = begin("thrown", module, &[], &[]);
    run(&mut machine, "go");
    let place = |machine: &Machine| machine.mission.as_ref().unwrap().things.get(1).unwrap().at.at;
    // Four metres a second, since it weighs two kilograms. It falls from one metre in 0.45 s.
    (0..20).for_each(|_| assert!(machine.go_on(&Level)));
    let flies = place(&machine);
    assert!((flies.y - 4.0 / 3.0).abs() < 0.01 && (0.4..0.5).contains(&flies.z), "{flies}");
    (0..300).for_each(|_| assert!(machine.go_on(&Level)));
    let rests = place(&machine);
    // v² / 2 µ g further than where it came down.
    assert!((rests.y - 1.8 - 1.63).abs() < 0.15 && rests.z.abs() < 0.02, "{rests}");
    (0..60).for_each(|_| assert!(machine.go_on(&Level)));
    assert_eq!(place(&machine), rests);
    let why = "only props with `sokf_dynamic_physics` can be thrown about";
    assert_eq!(mistakes(&machine), [why]);
}

#[test]
fn a_prop_hears_how_its_mesh_changes_and_who_stands_on_it() {
    let module = Module::default()
        .script("go", "prop_instance_deform_in_range 1 10 30 1000")
        .script("deforms", "store_trigger_param_2 $left\nval_add $times 1")
        .script("done", "store_trigger_param_1 $done\nval_add $ends 1")
        .script("steps", "store_trigger_param_1 $who\nstore_trigger_param_2 $on\nstore_trigger_param_3 $stands\nval_add $steps 1")
        .script("again", "assign $ends 0\nprop_instance_deform_in_cycle_loop 1 10 30 500");
    let triggers = [(-108, "deforms"), (-76, "done"), (-100, "steps")];
    let (mut machine, global) = begin("deforming", module, &[], &triggers);
    run(&mut machine, "go");
    /// Whoever stands anywhere stands on the second door.
    struct Door;
    impl Ground for Door {
        fn walk(&self, walk: &Walk) -> Footing {
            Footing::level(walk.foot + walk.way)
        }
        fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
            let at = (from + to) / 2.0;
            Some(Touch { at, normal: Vec3::Z, thing: Some(4) })
        }
        fn terrain(&self, _: Vec2) -> Option<f32> {
            Some(0.0)
        }
    }
    machine.ground = Some(std::rc::Rc::new(Door));
    let who = soldier(9, 0, Vec3::ZERO, &[]);
    let who = machine.mission.as_mut().unwrap().arrive(who).unwrap() as i64;
    (0..90).for_each(|_| assert!(machine.go_on(&Door)));
    // Whoever stays on it has stepped on it once.
    let told =
        ["$done", "$ends", "$who", "$on", "$stands", "$steps"].map(|name| global(&machine, name));
    assert_eq!(told, [1, 1, who, 4, 1, 1]);
    let (left, times) = (global(&machine, "$left"), global(&machine, "$times"));
    // The last time that it is told of, nothing is left.
    assert!((-20..=0).contains(&left) && (55..62).contains(&times), "{left} {times}");
    // One that begins anew each time ends after each round.
    run(&mut machine, "again");
    (0..100).for_each(|_| assert!(machine.go_on(&Door)));
    let left = global(&machine, "$left");
    assert!(global(&machine, "$ends") == 3 && (1..500).contains(&left), "{left}");
}
