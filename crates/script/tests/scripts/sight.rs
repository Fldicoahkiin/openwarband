//! What scripts do to the picture of a mission.

use crate::{
    agents::{field, rules},
    campaign::open,
    shown::call,
    support::{Module, Ready},
};
use glam::Vec3;
use openwarband_mission::{Frame, Mission};
use openwarband_script::{Eye, Flow, Holder, Hung, Machine, Place, Position, Sight};

/// A mission without anybody in it, seen from 10 m before the middle of the world.
fn ready(module: Module) -> Ready {
    let mut ready = module.machine();
    ready.machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    ready.machine.sight.seen.at.place = [0.0, -10.0, 0.0];
    ready
}

fn script(text: &str) -> Ready {
    ready(Module::default().script("go", text))
}

fn close(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
}

/// Where the picture is taken from if the engine would do it from here.
fn eye(sight: &Sight) -> Eye {
    sight.eye(sight.seen)
}

const TO: &str = "set_fixed_point_multiplier 100
    mission_cam_set_mode 1 0 0
    init_position pos1
    position_set_x pos1 400
    position_rotate_z pos1 90
    mission_cam_animate_to_position_and_aperture pos1 35 2000 0";

#[test]
fn a_script_leads_the_camera_and_gives_it_back() {
    let mut ready =
        ready(Module::default().script("go", TO).script("back", "mission_cam_set_mode 0 1000 0"));
    assert!(!ready.machine.sight.leads() && ready.run("go"));
    let machine = &mut ready.machine;
    // It begins where the player has looked from.
    assert_eq!(eye(&machine.sight).at.place, [0.0, -10.0, 0.0]);
    machine.step(1000.0);
    let half = eye(&machine.sight);
    assert!(
        close(half.at.place, [2.0, -5.0, 0.0]) && (half.aperture - 55.0).abs() < 1e-3,
        "{half:?}"
    );
    let slant = 0.5f32.sqrt();
    assert!(close(half.at.axes[1], [-slant, slant, 0.0]), "{half:?}");
    machine.step(5000.0);
    let end = eye(&machine.sight);
    assert!(close(end.at.place, [4.0, 0.0, 0.0]) && close(end.at.axes[1], [-1.0, 0.0, 0.0]));
    assert!((end.aperture - 35.0).abs() < 1e-3);

    assert!(ready.run("back"));
    let machine = &mut ready.machine;
    machine.step(500.0);
    assert!(close(eye(&machine.sight).at.place, [2.0, -5.0, 0.0]) && machine.sight.leads());
    machine.step(500.0);
    assert!(!machine.sight.leads());
    assert_eq!(eye(&machine.sight), machine.sight.seen);
}

#[test]
fn the_camera_of_a_script_goes_with_somebody() {
    let go = "set_fixed_point_multiplier 100
        mission_cam_set_mode 1 0 0
        init_position pos1
        position_set_y pos1 300
        mission_cam_set_position pos1
        mission_cam_set_target_agent 1 0";
    let turns = "mission_cam_set_target_agent 1 1";
    let module = Module::default().script("go", go).script("turns", turns);
    let mut ready = module.script("alone", "mission_cam_clear_target_agent").machine();
    ready.machine.mission = Some(Box::new(crate::agents::field(rules())));
    let put = |ready: &mut Ready, at: Vec3| {
        let mission = ready.machine.mission.as_mut().unwrap();
        mission.agents.put(1, Frame::upright(at, std::f32::consts::FRAC_PI_2));
        ready.machine.step(16.0);
        eye(&ready.machine.sight).at
    };
    assert!(ready.run("go"));
    let seen = put(&mut ready, Vec3::new(10.0, 20.0, 1.0));
    assert!(close(seen.place, [10.0, 23.0, 1.0]) && close(seen.axes[1], [0.0, 1.0, 0.0]));
    assert!(ready.run("turns"));
    let seen = put(&mut ready, Vec3::new(10.0, 20.0, 1.0));
    assert!(close(seen.place, [7.0, 20.0, 1.0]) && close(seen.axes[1], [-1.0, 0.0, 0.0]));
    assert!(ready.run("alone"));
    assert!(close(put(&mut ready, Vec3::ZERO).place, [0.0, 3.0, 0.0]));
}

#[test]
fn the_view_of_the_player_turns_by_itself_if_a_script_says_so() {
    let mut ready = Module::default()
        .script("go", "set_fixed_point_multiplier 10\nagent_add_view_rotation 0 100 200 1000")
        .script("other", "agent_add_view_rotation 1 100 100")
        .script("at once", "set_fixed_point_multiplier 1\nagent_add_view_rotation 0 -10 0")
        .machine();
    ready.machine.mission = Some(Box::new(crate::agents::field(rules())));
    let degrees = |ready: &mut Ready, steps: usize| {
        let mut sum = [0.0; 2];
        for _ in 0..steps {
            ready.machine.step(50.0);
            let turned = ready.machine.sight.turned;
            sum = [0, 1].map(|n: usize| sum[n] + turned[n].to_degrees());
        }
        sum.map(|angle: f32| angle.round())
    };
    // Nobody plays the other one.
    assert!(ready.run("other"));
    assert_eq!(degrees(&mut ready, 5), [0.0, 0.0]);
    assert!(ready.run("go"));
    assert_eq!(degrees(&mut ready, 10), [10.0, 5.0]);
    // What is left of both comes in the time that is left.
    assert!(ready.run("at once"));
    assert_eq!(degrees(&mut ready, 10), [10.0, -5.0]);
    assert_eq!(degrees(&mut ready, 5), [0.0, 0.0]);
}

#[test]
fn a_script_moves_the_camera_from_where_it_is() {
    let go = "set_fixed_point_multiplier 100
        mission_cam_set_position pos1
        mission_cam_set_mode 1 0 0
        mission_cam_get_position pos2
        position_move_y pos2 150
        mission_cam_set_position pos2
        mission_cam_get_position pos3
        mission_cam_get_aperture reg1";
    let mut ready = script(go);
    assert!(ready.run("go"));
    // The first one came while the engine led the camera.
    assert_eq!(ready.machine.state.positions[3].place, [0.0, -8.5, 0.0]);
    assert_eq!(ready.machine.state.registers[1], 75);
}

#[test]
fn a_colour_covers_the_picture_more_and_more() {
    let mut ready = script(
        "mission_cam_set_screen_color 16711680\nmission_cam_animate_to_screen_color 4278190080 3000",
    );
    assert!(ready.run("go"));
    let tint = |machine: &Machine| machine.sight.tint();
    assert_eq!(tint(&ready.machine), [1.0, 0.0, 0.0, 0.0]);
    ready.machine.step(1500.0);
    assert_eq!(tint(&ready.machine), [0.5, 0.0, 0.0, 0.5]);
    ready.machine.step(1500.0);
    assert_eq!(tint(&ready.machine), [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn points_of_the_world_are_on_the_screen_where_the_player_sees_them() {
    let go = "set_fixed_point_multiplier 1000
        init_position pos1
        position_get_screen_projection pos2 pos1
        position_set_z pos1 2000
        position_set_x pos1 -3000
        position_get_screen_projection pos3 pos1
        position_set_y pos1 -20000
        position_get_screen_projection pos4 pos1
        mouse_get_world_projection pos5 pos6";
    let mut ready = script(go);
    let sight = &mut ready.machine.sight;
    sight.aspect = 16.0 / 9.0;
    let high = 10.0 * (sight.seen.height() / 2.0).tan();
    ready.machine.screens.pointer = [500.0, 375.0];
    assert!(ready.run("go"));
    let positions = &ready.machine.state.positions;
    assert!(close(positions[2].place, [0.5, 0.375, 0.0]));
    let [x, y] = [0.5 - 1.5 / (high * 16.0 / 9.0), 0.375 + 0.75 / high];
    assert!(close(positions[3].place, [x, y, 0.0]), "{:?}", positions[3]);
    // What is behind the player is nowhere on it.
    assert!(positions[4].place[0] < -1.0);
    assert_eq!(positions[5].place, [0.0, -10.0, 0.0]);
    let far = positions[6].place;
    assert!(far[0].abs() < 0.01 && far[1] > 1000.0 && far[2].abs() < 0.01, "{far:?}");
}

#[test]
fn an_aperture_is_the_height_of_a_picture_in_degrees() {
    let eye = Eye::default();
    assert!((eye.height().to_degrees() - 75.0).abs() < 1e-3);
}

const FIRE: &str = "set_position_delta 0 60 -10
    particle_system_add_new 7
    particle_system_add_new 9
    particle_system_emit 9 40 200
    set_current_color 150 130 70
    add_point_light 10 30";

/// An item and a prop whose triggers light a fire.
fn burning() -> Machine {
    let module = Module::default()
        .script("fire", FIRE)
        .file("item_kinds1.txt", |module| {
            let fire = module.operations("fire");
            format!("itemsfile version 3\n1\n itm_torch Torch Torches 1 torch 0 2 0 1 0 1.0 100 0 0 0 0 0 0 0 0 0 0 0\n 0\n1\n-50.000000 {fire}\n")
        });
    crate::campaign::open("burning", module).0
}

#[test]
fn lamps_and_particles_hang_from_whatever_a_trigger_belongs_to() {
    let mut machine = burning();
    machine.mission = Some(Box::new(Mission::new(rules(), 0, 0)));
    for _ in 0..2 {
        machine.event(Place::Item(0), -50, &[3, 1]);
    }
    let hanging = machine.sight.hanging();
    let holder = Holder::Item { agent: 3, kind: 0 };
    assert!(hanging.iter().all(|own| own.holder == holder && own.offset == [0.0, 0.6, -0.1]));
    // A second time changes nothing. The colour counts from where it is named.
    let what: Vec<_> = hanging.iter().map(|own| (own.what, own.color)).collect();
    let flow = Flow::Some { count: 40, seconds: 2.0 };
    assert_eq!(
        what,
        [
            (Hung::Particles { system: 7, flow: Flow::Usual }, [2.55; 3]),
            (Hung::Particles { system: 9, flow }, [2.55; 3]),
            (Hung::Lamp { flicker: 0.1, seconds: 0.3, range: None }, [1.5, 1.3, 0.7]),
        ]
    );
    machine.event(Place::Item(0), -50, &[4, 1]);
    assert_eq!(machine.sight.hanging().len(), 6);
    machine.sight.let_go(|holder| matches!(holder, Holder::Item { agent: 3, .. }));
    assert_eq!(machine.sight.hanging().len(), 3);
}

#[test]
fn what_a_scene_shows_by_itself_is_told_from_what_scripts_add() {
    let module = Module::default()
        .script("smokes", "set_position_delta 0 0 50\nparticle_system_add_new 3")
        .script("burns", "particle_system_add_new 4")
        .script("go", "init_position pos1\nset_spawn_position pos1\nspawn_scene_prop 0");
    let door = [(-40, "smokes"), (-42, "burns")];
    let (mut machine, _) = crate::props::begin("smoking", module, &[], &door);
    let go = machine.program().named("go").unwrap();
    assert!(machine.run(go, &[]));
    let hanging = machine.sight.hanging().iter();
    let found: Vec<_> = hanging.map(|own| (own.holder, own.of_scene)).collect();
    // Two doors of the scene, and one that the script has put up behind everything else.
    assert_eq!(found, [(1, true), (4, true), (8, false)].map(|(n, own)| (Holder::Prop(n), own)));
}

#[test]
fn there_is_only_room_for_so_many_particles() {
    let go = "set_fixed_point_multiplier 100
        init_position pos1
        try_for_range :n 0 5000
        position_set_x pos1 :n
        particle_system_add_new 3 pos1
        particle_system_burst 4 pos1 :n
        try_end";
    let mut ready = script(go);
    assert!(ready.run("go"));
    let sight = &ready.machine.sight;
    assert_eq!(sight.hanging().len(), 4096);
    let bursts: Vec<_> = sight.bursts().collect();
    assert_eq!((bursts.len(), bursts[511].system, bursts[511].strength), (512, 4, 49.99));
    assert!(bursts.windows(2).all(|two| two[0].number < two[1].number));
    let said: Vec<_> = ready.machine.mistakes().map(|mistake| mistake.times).collect();
    assert_eq!(said, [904]);
}

#[test]
fn what_hangs_from_nothing_is_a_mistake() {
    let mut ready = script("add_point_light 0 0");
    assert!(ready.run("go"));
    let mistakes: Vec<_> = ready.machine.mistakes().map(|mistake| mistake.why.en.clone()).collect();
    assert!(mistakes[0].contains("ti_on_init_item"), "{mistakes:?}");
}

#[test]
fn scripts_choose_the_weather() {
    let go = "set_fixed_point_multiplier 100
        scene_set_day_time 25
        set_rain 2 150
        set_fog_distance 400 1118481
        set_fog_distance 200
        set_skybox 8 9
        set_startup_sun_light 370 270 85
        get_startup_sun_light pos1";
    let mut ready = script(go);
    ready.machine.sight.skies = Some(Box::new(|weather| [[weather.hour as f32; 3]; 3]));
    assert!(ready.run("go"));
    let weather = ready.machine.sight.weather;
    assert_eq!((weather.hour, weather.falls, weather.sky), (1, [0, 150], Some(9)));
    assert_eq!(weather.fog, Some((200.0, Some(0x111111))));
    assert_eq!(weather.light[0], Some([3.7, 2.7, 0.85]));
    // As in the original, no scene has any light before it is there.
    assert_eq!(ready.machine.state.positions[1], Position::default());
}

#[test]
fn the_player_changes_between_his_own_eyes_and_those_behind_him() {
    let mut ready = script("is_camera_in_first_person");
    assert!(!ready.run("go"));
    let press = |ready: &mut Ready| {
        ready.machine.keys.clicked.insert(0x13);
        ready.machine.step(16.0);
    };
    press(&mut ready);
    assert!(ready.run("go"));
    press(&mut ready);
    assert!(!ready.run("go"));
}

#[test]
fn scripts_set_the_air_of_the_present_scene_within_limits() {
    let sets = "scene_set_height_fog 300 2 9900\nscene_set_water_waves 50000 20 -5\nscene_set_flora_wind 25 99999 800\nscene_set_weather_direction 450";
    let module = Module::default()
        .script("go", &format!("set_fixed_point_multiplier 100\n{sets}"))
        .script("ends", "scene_set_height_fog 300 200 0\nscene_set_water_waves 0 20 100\nscene_set_flora_wind 0 1 1\nscene_set_weather_direction -1");
    let (mut machine, _) = open("air", module);
    let air = |machine: &Machine| {
        let weather = &machine.sight.weather;
        (weather.low_fog, weather.waves, weather.wind, weather.toward)
    };
    // Outside of a mission there is no scene whose air could be meant.
    call(&mut machine, "go");
    assert_eq!(air(&machine), (None, None, None, Some(90)));
    machine.mission = Some(Box::new(field(rules())));
    call(&mut machine, "go");
    let wanted =
        (Some([3.0, 0.1, 20.0]), Some([5.0, 1.0, 0.0]), Some([0.25, 200.0, 8.0]), Some(90));
    assert_eq!(air(&machine), wanted);
    call(&mut machine, "ends");
    assert_eq!(air(&machine), (None, None, None, None));
}
