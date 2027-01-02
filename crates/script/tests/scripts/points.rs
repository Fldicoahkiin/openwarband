//! Where people come in: at the entry points of a scene, beside and behind each other.

use crate::{
    agents::{rules, troops},
    campaign::open,
    support::Module,
};
use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_mission::{Footing, Frame, Ground, Touch, Walk};
use openwarband_script::{Machine, Stage};
use std::rc::Rc;

/// Ground that is so high at each place, if there is any, and a wall that stands along an X up to a height.
struct Field {
    height: fn(Vec2) -> Option<f32>,
    wall: Option<[f32; 2]>,
}

const LEVEL: Field = Field { height: |_| Some(0.0), wall: None };

impl Ground for Field {
    fn walk(&self, walk: &Walk) -> Footing {
        Footing::level(walk.foot)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        if let Some([x, high]) = self.wall
            && (from.x - x) * (to.x - x) < 0.0
        {
            let at = from.lerp(to, (x - from.x) / (to.x - from.x));
            return (at.z < high).then_some(Touch { at, normal: Vec3::X, thing: None });
        }
        let high = (self.height)(to.xy())?;
        let slope = |way: Vec2| {
            let far = (self.height)(to.xy() + way * 0.01).unwrap_or(high);
            (far - high) / 0.01
        };
        let normal = Vec3::new(-slope(Vec2::X), -slope(Vec2::Y), 1.0).normalize();
        let meets = from.xy().distance(to.xy()) < 1e-3 && from.z >= high && to.z < high;
        meets.then_some(Touch { at: to.with_z(high), normal, thing: None })
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        None
    }
}

/// A mission with these records, in a scene whose entry points 0 and 3 are at the middle and at Y 50.
fn scene(name: &str, ground: impl Ground + 'static, records: &str) -> Machine {
    let records = records.to_owned();
    let module = Module::default().file("mission_templates.txt", move |_| {
        let count = records.lines().count();
        format!("missionsfile version 1\n 1\nmst_one one 0  -1\nOne \n\n{count} {records}\n0\n\n\n")
    });
    let (mut machine, _) = open(name, module);
    machine.state.campaign.troops = troops();
    machine.ground = Some(Rc::new(ground));
    machine.state.campaign.next.mission = 0;
    let entries = [(0, Frame::default()), (3, Frame::upright(Vec3::Y * 50.0, 0.0))];
    let bounds = [Vec2::splat(-200.0), Vec2::splat(200.0)];
    let stage = Stage { entries: entries.into(), bounds, ..Stage::default() };
    machine.begin_mission(rules(), &stage).unwrap();
    machine
}

/// Lets so many come by a record.
fn come(machine: &mut Machine, line: i64, count: i64) {
    let values = [line, 1, count, 0, 0].map(crate::handed);
    machine.call("add_visitors_to_current_scene", &values).unwrap();
    machine.tell_mission();
}

/// Where everybody has come in, without the horses.
fn places(machine: &Machine) -> Vec<Vec3> {
    let agents = &machine.mission.as_ref().unwrap().agents;
    let people = agents.iter().filter(|id| agents.kinds[*id] == openwarband_mission::Kind::Human);
    people.map(|id| agents.bodies[id].at).collect()
}

const ONE: &str = "0 8208 0 16 1 0  ";

#[track_caller]
fn is(place: Vec3, wanted: [f32; 3]) {
    assert!(place.distance(wanted.into()) < 1e-3, "{place} instead of {wanted:?}");
}

#[test]
fn eleven_stand_in_a_row_and_every_other_row_begins_farther_left() {
    let mut machine = scene("points-rows", LEVEL, ONE);
    come(&mut machine, 0, 40);
    let all = places(&machine);
    // Everybody comes in 0.3 metres above the ground.
    for (n, wanted) in [
        (0, [0.0, 0.0, 0.3]),
        (1, [1.2, 0.0, 0.3]),
        (10, [12.0, 0.0, 0.3]),
        (11, [-0.6, -1.8, 0.3]),
        (21, [11.4, -1.8, 0.3]),
        (22, [0.0, -3.6, 0.3]),
        (33, [-0.6, -5.4, 0.3]),
    ] {
        is(all[n], wanted);
    }
}

#[test]
fn they_go_up_and_down_with_the_ground() {
    // A tenth of a metre for each metre to the right, and the same up behind them.
    let slope = Field { height: |at| Some((at.x - at.y) * 0.1), wall: None };
    let mut machine = scene("points-slope", slope, ONE);
    come(&mut machine, 0, 12);
    let all = places(&machine);
    is(all[1], [1.2, 0.0, 0.42]);
    is(all[10], [12.0, 0.0, 1.5]);
    is(all[11], [-0.6, -1.8, 0.42]);
}

#[test]
fn bare_ground_may_be_as_steep_as_it_likes() {
    // It goes down by more than three metres for each metre, within the two that somebody may stand lower.
    let steep = Field { height: |at| Some((at.x - 0.9).max(0.0) * -4.0), wall: None };
    let mut machine = scene("points-bare", Bare(steep), ONE);
    come(&mut machine, 0, 2);
    is(places(&machine)[1], [1.2, 0.0, -0.9]);
}

/// All of it is the bare ground.
struct Bare(Field);

impl Ground for Bare {
    fn walk(&self, walk: &Walk) -> Footing {
        Footing::level(walk.foot)
    }

    fn touches(&self, from: Vec3, to: Vec3) -> Option<Touch> {
        self.0.touches(from, to)
    }

    fn terrain(&self, at: Vec2) -> Option<f32> {
        (self.0.height)(at)
    }
}

#[test]
fn whoever_cannot_stand_beside_the_last_one_stands_close_to_him() {
    let cliff: fn(Vec2) -> Option<f32> = |at| Some(if at.x > 3.0 { 2.5 } else { 0.0 });
    let steep: fn(Vec2) -> Option<f32> = |at| Some((at.x - 3.0).max(0.0) * 3.0);
    let pit: fn(Vec2) -> Option<f32> = |at| (at.x < 3.0).then_some(0.0);
    for (name, height, wall) in [
        ("points-cliff", cliff, None),
        ("points-steep", steep, None),
        ("points-pit", pit, None),
        // A wall stops him that is higher than 0.7 metres.
        ("points-wall", LEVEL.height, Some([3.0, 1.0])),
    ] {
        let mut machine = scene(name, Field { height, wall }, ONE);
        come(&mut machine, 0, 4);
        let all = places(&machine);
        is(all[2], [2.4, 0.0, 0.3]);
        let off = all[3] - all[2];
        assert!(all[3].x < 3.0 && off.x.abs() <= 0.6 && off.y.abs() <= 0.6, "{name}: {off}");
        assert!(off.length() > 1e-3 && off.z.abs() < 1e-3, "{name}: {off}");
    }
    // Nobody stops at a low one.
    let mut machine = scene("points-low", Field { wall: Some([3.0, 0.6]), ..LEVEL }, ONE);
    come(&mut machine, 0, 4);
    is(places(&machine)[3], [3.6, 0.0, 0.3]);
}

#[test]
fn without_any_place_nearby_the_next_row_comes_and_without_that_the_first_place_of_this_one() {
    // There is ground at the first place, and again from five metres behind it on.
    let island =
        Field { height: |at| (at.length() < 1e-4 || at.y < -5.0).then_some(0.0), wall: None };
    let mut machine = scene("points-island", island, ONE);
    come(&mut machine, 0, 3);
    let all = places(&machine);
    is(all[1], [-0.6, -5.4, 0.3]);
    is(all[2], [0.6, -5.4, 0.3]);
    let rock = Field { height: |at| (at.length() < 1e-4).then_some(0.0), wall: None };
    let mut machine = scene("points-rock", rock, ONE);
    come(&mut machine, 0, 3);
    places(&machine).into_iter().for_each(|place| is(place, [0.0, 0.0, 0.3]));
}

#[test]
fn the_first_place_is_taken_again_after_sixteen_steps_unless_the_record_of_the_same_number_says_no()
{
    // The last record has `mtef_no_auto_reset` and the number 3. That keeps point 3 as it is, where the second record
    // brings people, and not point 0, where the last one does. Point 9 has no record of its number.
    let records = "9 8208 0 16 1 0  \n3 8208 0 16 1 0  \n1 8208 0 16 1 0  \n0 532496 0 16 1 0  ";
    let mut machine = scene("points-again", LEVEL, records);
    let begins = |machine: &mut Machine, line: i64| {
        let before = places(machine).len();
        come(machine, line, 1);
        places(machine)[before]
    };
    is(begins(&mut machine, 3), [0.0, 0.0, 0.3]);
    is(begins(&mut machine, 3), [1.2, 0.0, 0.3]);
    is(begins(&mut machine, 1), [0.0, 50.0, 0.3]);
    is(begins(&mut machine, 0), [2.0, 2.0, 0.3]);
    for _ in 0..16 {
        machine.tell_mission();
    }
    is(begins(&mut machine, 3), [0.0, 0.0, 0.3]);
    is(begins(&mut machine, 1), [1.2, 50.0, 0.3]);
    is(begins(&mut machine, 0), [3.2, 2.0, 0.3]);
}

#[test]
fn a_script_sees_where_the_next_one_comes_and_cannot_move_him() {
    let mut machine = scene("points-seen", LEVEL, ONE);
    come(&mut machine, 0, 2);
    let call = |machine: &mut Machine, name: &str, values: &[i64]| {
        let values: Vec<_> = values.iter().map(|value| crate::handed(*value)).collect();
        machine.call(name, &values).unwrap();
        machine.state.positions[1].place
    };
    assert_eq!(call(&mut machine, "entry_point_get_position", &[1, 0, 0])[0], 0.0);
    assert!((call(&mut machine, "entry_point_get_position", &[1, 0, 1])[0] - 2.4).abs() < 1e-6);
    machine.state.positions[1].place = [9.0, 9.0, 0.0];
    call(&mut machine, "entry_point_set_position", &[0, 1]);
    assert_eq!(call(&mut machine, "entry_point_get_position", &[1, 0, 0])[0], 9.0);
    come(&mut machine, 0, 1);
    is(places(&machine)[2], [2.4, 0.0, 0.3]);
}

#[test]
fn a_point_without_ground_gets_to_some_around_the_middle() {
    // A room between X 20 and X 40. The places of most points are outside of it.
    let room = Field { height: |at| (20.0..40.0).contains(&at.x).then_some(-0.5), wall: None };
    let machine = scene("points-room", room, ONE);
    let mission = machine.mission.as_ref().unwrap();
    for number in 0..128 {
        let at = mission.entry(number).unwrap().frame.at;
        assert!(
            (20.0..40.0).contains(&at.x) && at.y.abs() <= 50.0 && at.z == -0.5,
            "{number}: {at}"
        );
    }
}

/// Ground that takes a thousand looks for every question, and has nothing to stand on.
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
        None
    }

    fn looked(&self) -> u64 {
        self.0.get()
    }
}

#[test]
fn a_script_that_moves_points_on_and_on_is_stopped() {
    let module = Module::default()
        .script("once", "shift_entry_point 0")
        .script("go", "try_for_range :n 0 1000000\nshift_entry_point 0\nval_add $moved 1\ntry_end")
        .file("mission_templates.txt", |_| {
            format!("missionsfile version 1\n 1\nmst_one one 0  -1\nOne \n\n1 {ONE}\n0\n\n\n")
        });
    let (mut machine, global) = open("points-costly", module);
    machine.state.campaign.troops = troops();
    machine.state.campaign.next.mission = 0;
    machine.begin_mission(rules(), &Stage::default()).unwrap();
    machine.ground = Some(Rc::new(Costly(Default::default())));
    let run = |machine: &mut Machine, name: &str| {
        let (part, before) = (machine.program().named(name).unwrap(), machine.count());
        machine.run(part, &[]);
        machine.count() - before
    };
    // The place beside him, a hundred others, and nine rows.
    assert!((110_000..112_000).contains(&run(&mut machine, "once")));
    machine.most = 300_000;
    let spent = run(&mut machine, "go");
    assert!(machine.stopped().is_some() && (300_000..303_000).contains(&spent), "{spent}");
    // The third one has stopped looking, and the script with it.
    assert_eq!(global(&machine, "$moved"), 3);
}
