//! How people walk, turn and make room for each other.

use glam::{Vec2, Vec3, Vec3Swizzles};
use openwarband_mission::{
    Actions, AgentId, Arrival, Footing, Frame, Gear, Ground, Item, ItemKind, Kind, Law, Level,
    Mission, Origin, Rulebook, STEP, Side, Touch, Walk,
    walking::{self, Turn},
};
use std::{
    cell::Cell,
    f32::consts::{FRAC_PI_2, PI},
    sync::Arc,
};

/// The names that a man with a sword needs, and a horse.
const NAMES: [&str; 34] = [
    "stand",
    "stand_unarmed",
    "stand_single",
    "turn_right_single",
    "turn_left_single",
    "run_forward",
    "run_forward_onehanded",
    "run_forward_right_onehanded",
    "run_right_onehanded",
    "run_backward_right_onehanded",
    "run_backward_onehanded",
    "run_backward_left_onehanded",
    "run_left_onehanded",
    "run_forward_left_onehanded",
    "walk_forward_onehanded",
    "walk_forward_right_onehanded",
    "walk_right_onehanded",
    "walk_backward_right_onehanded",
    "walk_backward_onehanded",
    "walk_backward_left_onehanded",
    "walk_left_onehanded",
    "walk_forward_left_onehanded",
    "cheer",
    "horse_stand",
    "horse_pace_1",
    "horse_pace_2",
    "horse_pace_3",
    "horse_pace_4",
    "horse_walk_backward",
    "ride_0",
    "ride_1",
    "ride_2",
    "ride_3",
    "ride_4",
];

const ITEMS: &str = "itemsfile version 3
2
 itm_sword Sword Swords 1 sword 0 2 0 100 0 1.5 100 0 0 0 0 0 95 0 100 0 280 28 
 0
0
 itm_horse Horse Horses 1 horse 0 1 0 100 0 0.0 100 0 20 0 2 120 40 40 0 0 15 0 
 0
0
";

fn rules() -> Rulebook {
    let mut text = format!("{}\n", NAMES.len());
    for name in NAMES {
        // `arf_make_walk_sound`, and the feet as the original has them for running: at 0.4 and 0.9 of a round.
        let (flags, sounds) =
            if name.starts_with("run") { (0x1000_0100, 58726) } else { (0x1000_0000, 0) };
        text += &format!(" {name} 0 0  1\n  1.0 clip 0 30 {flags} {sounds} 0.0 0.0 0.0 0.0 \n");
    }
    let table = |file: &str, text: &str| openwarband_module::read(file, text.into()).unwrap();
    let actions = Actions::new(&table("actions.txt", &text)).unwrap();
    Rulebook::new(actions, ItemKind::all(&table("item_kinds1.txt", ITEMS)))
}

/// Metres a second of somebody without any attributes who carries only that: 1.5 kilograms, and 2.5 x 1.5 x 0.95 more because it
/// is in his hand. That is 2.5 x (0.9 + 25 x 0.7 / (load + 70)).
const WITH_A_SWORD: f32 = 2.832_83;
/// Whoever has run ahead for three seconds is so much faster.
const SPRINTS: f32 = 1.2;

struct Field(Mission);

impl Field {
    fn new() -> Self {
        Self(Mission::new(Arc::new(rules()), 0, 0))
    }

    /// Somebody with a sword, who looks along Y.
    fn man(&mut self, x: f32, y: f32) -> AgentId {
        self.add(Kind::Human, 0, Vec3::new(x, y, 0.0))
    }

    fn add(&mut self, kind: Kind, item: u32, at: Vec3) -> AgentId {
        let mut gear = Gear::default();
        let place = if kind == Kind::Horse { 8 } else { 0 };
        gear.items[place] = Some(Item::new(&self.0.rules.items, item, 0));
        gear.held[0] = (kind == Kind::Human).then_some(0);
        let who = Arrival {
            kind,
            origin: Origin { troop: 1, party: -1, entry: 0, dna: 7 },
            able: Default::default(),
            at: Frame::upright(at, 0.0),
            health: 50.0,
            side: Side::default(),
            gear,
            scale: 1.0,
        };
        let id = self.0.arrive(who).unwrap();
        self.0.agents.minds[id].steered = true;
        id
    }

    fn go(&mut self, id: AgentId, right: f32, ahead: f32) {
        self.0.agents.controls[id].go = Vec2::new(right, ahead);
    }

    fn step(&mut self, seconds: f32) {
        (0..(seconds / STEP).round() as usize).for_each(|_| self.0.step(&Level));
    }

    fn at(&self, id: AgentId) -> Vec3 {
        self.0.agents.bodies[id].at
    }

    fn legs(&self, id: AgentId) -> &str {
        let running = self.0.agents.doing[id].channels[0].running(&self.0.rules.actions);
        &running.unwrap().0.name
    }
}

#[test]
fn each_way_has_its_own_movement_and_speed() {
    // To a side he is slower than 2.32 metres a second, so that he only walks.
    let ways = [
        ((0.0, 1.0), "run_forward_onehanded", SPRINTS),
        ((1.0, 1.0), "run_forward_right_onehanded", 0.85 * SPRINTS),
        ((1.0, 0.0), "walk_right_onehanded", 0.85),
        ((-1.0, 0.0), "walk_left_onehanded", 0.85),
        ((-1.0, 1.0), "run_forward_left_onehanded", 0.85 * SPRINTS),
        ((0.0, -1.0), "walk_backward_onehanded", 0.75),
        ((1.0, -1.0), "walk_backward_right_onehanded", 0.75),
        ((-1.0, -1.0), "walk_backward_left_onehanded", 0.75),
    ];
    for ((right, ahead), name, share) in ways {
        let mut field = Field::new();
        let id = field.man(0.0, 0.0);
        field.step(0.1);
        assert_eq!(field.legs(id), "stand_single");
        field.go(id, right, ahead);
        field.step(4.0);
        assert_eq!(field.legs(id), name);
        let before = field.at(id);
        field.step(1.0);
        let gone = (field.at(id) - before).xy();
        // Nobody goes as fast to a side as ahead.
        let way = Vec2::new(right, ahead).normalize() * Vec2::new(0.95, 1.0);
        let wanted = way * WITH_A_SWORD * share;
        assert!(gone.distance(wanted) < 0.01, "{name}: {gone} instead of {wanted}");
    }
}

#[test]
fn he_walks_where_he_looks_and_turns_there_as_fast_as_he_can() {
    let mut field = Field::new();
    let id = field.man(0.0, 0.0);
    let yaw = |field: &Field| field.0.agents.bodies[id].yaw;
    field.0.agents.controls[id].look.x = FRAC_PI_2;
    field.step(0.2);
    // The body of a player stays as it is until he does something.
    assert_eq!((yaw(&field), field.legs(id)), (0.0, "stand_single"));
    field.go(id, 0.0, 1.0);
    let who = Turn { is_player: true, is_busy: true, ..Turn::default() };
    let look = Vec2::X * FRAC_PI_2;
    let wanted = (0..12).fold(0.0, |yaw, _| walking::turned(yaw, look, &who, STEP));
    field.step(0.2);
    assert!((yaw(&field) - wanted).abs() < 1e-4, "{} instead of {wanted}", yaw(&field));
    // Six radians a second at least, and the more the closer he is to it.
    assert!((1.1..FRAC_PI_2).contains(&wanted), "{wanted}");
    field.step(3.0);
    // A quarter to the left of Y is against X.
    assert!(field.at(id).x < -7.0 && field.at(id).y < 0.5, "{}", field.at(id));
    // The shorter way round.
    field.0.agents.bodies[id].yaw = PI - 0.1;
    field.0.agents.controls[id].look.x = 0.1 - PI;
    field.step(0.1);
    assert!(yaw(&field).abs() > PI - 0.1, "{}", yaw(&field));
    // Whoever is steered by nobody turns on the spot.
    field.go(id, 0.0, 0.0);
    field.step(1.0);
    field.0.agents.minds[id].steered = false;
    field.0.agents.controls[id].look.x = 1.0;
    field.step(0.1);
    assert_eq!(field.legs(id), "turn_right_single");
}

#[test]
fn the_legs_of_somebody_who_walks_go_round_by_the_way_that_he_goes() {
    let mut field = Field::new();
    let id = field.man(0.0, 0.0);
    field.0.agents.controls[id].walks = true;
    let rounds = |field: &mut Field, seconds: f32| {
        let (from, mut last, mut all) = (field.at(id), field.0.agents.doing[id].paces.walk, 0.0);
        for _ in 0..(seconds / STEP) as usize {
            field.0.step(&Level);
            let now = field.0.agents.doing[id].paces.walk;
            all += (now - last + 1.5).rem_euclid(1.0) - 0.5;
            last = now;
        }
        (all, field.at(id).distance(from))
    };
    field.go(id, 0.0, 1.0);
    let (ahead, far) = rounds(&mut field, 5.0);
    assert!((far / ahead - 1.5).abs() < 0.02, "{far} m in {ahead} rounds");
    field.go(id, 0.0, 0.0);
    field.step(1.0);
    // Backwards they go round the other way, and not as often.
    field.go(id, 0.0, -1.0);
    let (back, far) = rounds(&mut field, 5.0);
    assert!((far / back + 1.5 / 0.7).abs() < 0.03, "{far} m in {back} rounds");
}

#[test]
fn both_feet_are_heard_once_in_each_round() {
    let mut field = Field::new();
    let man = field.man(0.0, 0.0);
    field.go(man, 0.0, 1.0);
    let running = field.0.rules.actions.find("run_forward_onehanded");
    let mut feet = vec![];
    for step in 0..180 {
        field.step(STEP);
        let [legs, arms] = field.0.agents.doing[man].happens;
        assert_eq!((legs.steps, legs.sounds, arms.moments), (legs.moments != 0, false, 0));
        if legs.steps {
            assert_eq!(legs.action, running);
            feet.push((legs.moments, step));
        }
    }
    let wanted = [1, 2, 1, 2, 1, 2];
    assert_eq!(feet.iter().map(|foot| foot.0).collect::<Vec<_>>(), wanted, "{feet:?}");
    // Half a second lies between them.
    assert!(feet.windows(2).all(|two| (28..=32).contains(&(two[1].1 - two[0].1))), "{feet:?}");
    field.go(man, 0.0, 0.0);
    field.step(1.0);
    assert_eq!(field.0.agents.doing[man].happens[0].moments, 0);
}

#[test]
fn nobody_is_in_the_place_of_somebody_else() {
    let mut field = Field::new();
    let stands = field.man(0.0, 0.0);
    let men: Vec<AgentId> = (0..15)
        .map(|n| field.man((n % 5) as f32 * 1.5 - 3.0, -14.0 - (n / 5) as f32 * 1.5))
        .collect();
    for _ in 0..900 {
        for &id in &men {
            let way = field.at(stands) - field.at(id);
            field.0.agents.controls[id].look.x = (-way.x).atan2(way.y);
            field.go(id, 0.0, if way.length() > 1.0 { 1.0 } else { 0.0 });
        }
        field.0.step(&Level);
    }
    let all: Vec<Vec3> = men.iter().chain([&stands]).map(|id| field.at(*id)).collect();
    let nearest = |n: usize| {
        let others = all.iter().enumerate().filter(|(m, _)| *m != n);
        others.map(|(_, at)| at.distance(all[n])).fold(f32::MAX, f32::min)
    };
    let closest = (0..all.len()).map(nearest).fold(f32::MAX, f32::min);
    // Nobody pushes anybody aside. Two who go at the same time may come closer by what both do in a step.
    let both = 2.0 * WITH_A_SWORD * SPRINTS * STEP;
    assert!((0.74 - both..0.75).contains(&closest), "{closest} m apart");
    let farthest = all.iter().map(|at| at.distance(field.at(stands))).fold(0.0, f32::max);
    assert!(farthest < 4.0, "{farthest} m away");
    // Two who are put into the same place stay there until one of them goes away.
    let (one, other) = (field.man(50.0, 0.0), field.man(50.0, 0.2));
    field.step(0.5);
    assert_eq!(field.at(one).distance(field.at(other)), 0.2);
    field.go(other, 0.0, 1.0);
    field.step(0.5);
    assert!(field.at(one).distance(field.at(other)) > 0.9);
}

#[test]
fn whoever_does_a_step_once_more_stops_before_others_as_in_any_other_step() {
    let mut field = Field::new();
    let (stays, moves) = (field.man(0.0, 0.0), field.man(0.0, -0.74));
    // In a mission that has not had a step yet, and in one where somebody has come since the last one.
    field.go(moves, 0.0, 1.0);
    (0..30).for_each(|_| field.0.replay(moves, &Level));
    assert!((field.at(stays).distance(field.at(moves)) - 0.74).abs() < 1e-3);
    field.go(moves, 0.0, 0.0);
    field.step(1.0);
    let (new, other) = (field.man(5.0, 0.0), field.man(5.0, -1.0));
    field.go(other, 0.0, 1.0);
    (0..60).for_each(|_| field.0.replay(other, &Level));
    assert!((field.at(new).distance(field.at(other)) - 0.74).abs() < 1e-3);
}

#[test]
fn a_rider_who_does_a_step_once_more_gets_where_he_has_got_before() {
    let mut field = Field::new();
    let (horse, rider) = (field.add(Kind::Horse, 1, Vec3::ZERO), field.man(0.0, 0.0));
    field.0.agents.mount(rider, Some(horse));
    field.go(rider, 0.0, 1.0);
    field.step(0.5);
    let mut again = Field(field.0.clone());
    field.step(STEP);
    again.0.replay(rider, &Level);
    assert!(field.at(horse).y > 0.1);
    assert_eq!([field.at(horse), field.at(rider)], [again.at(horse), again.at(rider)]);
}

#[test]
fn whoever_must_not_move_stays_and_the_others_go_around_him() {
    let mut field = Field::new();
    let (fixed, walks) = (field.man(0.0, 0.0), field.man(0.2, -3.0));
    field.0.agents.bodies[fixed].fixed = true;
    field.go(walks, 0.0, 1.0);
    field.step(4.0);
    assert_eq!(field.at(fixed), Vec3::ZERO);
    assert!(field.at(walks).y > 2.0, "{}", field.at(walks));
}

/// A floor at this height, which says how often anybody has walked on it.
struct Floor {
    high: f32,
    changes: u64,
    walks: Cell<usize>,
}

impl Ground for Floor {
    fn walk(&self, walk: &Walk) -> Footing {
        self.walks.set(self.walks.get() + 1);
        Footing::level((walk.foot + walk.way).with_z(self.high))
    }

    fn changes(&self) -> Option<u64> {
        Some(self.changes)
    }

    fn touches(&self, _: Vec3, _: Vec3) -> Option<Touch> {
        None
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        None
    }
}

/// Stairs along Y, which go up to the middle and down behind it.
struct Stairs;

const MIDDLE: f32 = 6.0;

impl Ground for Stairs {
    fn walk(&self, walk: &Walk) -> Footing {
        let to = walk.foot + walk.way;
        let steps = ((MIDDLE - (to.y - MIDDLE).abs()) / 0.8).floor().max(0.0);
        Footing::level(to.with_z(steps * 0.15))
    }

    fn touches(&self, _: Vec3, _: Vec3) -> Option<Touch> {
        None
    }

    fn terrain(&self, _: Vec2) -> Option<f32> {
        None
    }
}

#[test]
fn on_stairs_he_is_drawn_without_the_jumps() {
    let mut field = Field::new();
    let id = field.man(0.0, 0.0);
    field.go(id, 0.0, 1.0);
    let highs = |field: &Field| [field.at(id).z, field.0.agents.drawn(id).at.z];
    let (mut before, mut jumps) = (highs(&field), [0.0f32; 2]);
    while field.at(id).y < 2.0 * MIDDLE {
        field.0.step(&Stairs);
        let now = highs(&field);
        jumps = [0, 1].map(|n| jumps[n].max((now[n] - before[n]).abs()));
        before = now;
    }
    assert!(jumps[0] > 0.149 && jumps[1] < 0.03, "{jumps:?}");
    // A second later he is drawn where he is.
    field.go(id, 0.0, 0.0);
    (0..60).for_each(|_| field.0.step(&Stairs));
    let [is, drawn] = highs(&field);
    assert!((is - drawn).abs() < 0.01, "{is} and {drawn}");
}

#[test]
fn whoever_stands_still_asks_for_the_ground_again_when_it_has_changed() {
    let mut field = Field::new();
    let stands = field.man(0.0, 0.0);
    let mut floor = Floor { high: 0.0, changes: 1, walks: Cell::new(0) };
    let steps = |field: &mut Field, floor: &Floor| {
        (0..10).for_each(|_| field.0.step(floor));
        floor.walks.take()
    };
    assert_eq!(steps(&mut field, &floor), 1);
    assert_eq!(steps(&mut field, &floor), 0);
    // The floor goes up.
    (floor.high, floor.changes) = (0.5, 2);
    assert_eq!(steps(&mut field, &floor), 2);
    assert_eq!(field.at(stands).z, 0.5);
    // He goes, and stands still somewhere else.
    field.go(stands, 0.0, 1.0);
    assert_eq!(steps(&mut field, &floor), 10);
}

#[test]
fn a_horse_goes_where_its_rider_wants() {
    let mut field = Field::new();
    let (man, horse) = (field.man(0.0, 0.0), field.add(Kind::Horse, 1, Vec3::ZERO));
    field.0.agents.mount(man, Some(horse));
    field.go(man, 0.0, 1.0);
    // It starts at 0.04 x 39 x 25 / 27 metres a second, and gets to 0.19 x 41.
    field.step(STEP);
    assert!((field.0.agents.bodies[horse].speed.y - 1.444).abs() < 1e-3);
    field.step(12.0);
    assert!((field.0.agents.bodies[horse].speed.y - 7.79).abs() < 1e-3);
    assert_eq!(field.at(man), field.at(horse));
    assert!(field.at(horse).y > 10.0, "{}", field.at(horse));
    assert_eq!((field.legs(man), field.legs(horse)), ("ride_4", "horse_pace_4"));
    // Without a rider it comes to a stop.
    field.0.agents.mount(man, None);
    field.step(4.0);
    assert_eq!(field.legs(horse), "horse_stand");
}

#[test]
fn a_script_gives_him_other_movements_and_a_game_another_speed() {
    let mut field = Field::new();
    let id = field.man(0.0, 0.0);
    field.0.agents.doing[id].stands = field.0.rules.actions.find("cheer");
    field.step(0.1);
    assert_eq!(field.legs(id), "cheer");
    let mut rules = rules();
    rules.laws.speed = Law::new("slow", Arc::new(|_, _| 1.0));
    field.0.rules = Arc::new(rules);
    field.go(id, 0.0, 1.0);
    field.step(1.0);
    let before = field.at(id);
    field.step(2.0);
    assert!((field.at(id).distance(before) - 2.0).abs() < 0.01);
}

#[test]
fn the_same_beginning_has_the_same_end() {
    let run = || {
        let mut field = Field::new();
        for n in 0..200 {
            let id = field.man((n % 20) as f32 * 0.5, (n / 20) as f32 * 0.5);
            field.0.agents.controls[id].look.x = n as f32;
            field.go(id, 0.0, 1.0);
        }
        field.step(2.0);
        field.0
    };
    assert!(run() == run());
}

#[test]
fn what_he_can_and_carries_makes_him_faster_or_slower_as_in_the_original() {
    // Agility, athletics, the weight of his armor, and the metres a second that people had there.
    const SEEN: [(i32, i32, f32, f32); 11] = [
        (15, 5, 0.0, 4.183),
        (24, 5, 0.0, 4.360),
        (10, 6, 0.0, 4.167),
        (10, 9, 0.0, 4.407),
        (10, 0, 11.0, 3.518),
        (10, 0, 15.0, 3.480),
        (10, 0, 24.0, 3.403),
        (10, 5, 11.0, 3.899),
        (10, 5, 15.0, 3.848),
        (10, 5, 21.0, 3.772),
        (10, 5, 24.0, 3.739),
    ];
    for (agility, athletics, weight, seen) in SEEN {
        let mut rules = rules();
        rules.items[0].weight = 0.0;
        rules.items.push(ItemKind { weight, ..rules.items[0].clone() });
        let mut field = Field(Mission::new(Arc::new(rules), 0, 0));
        let id = field.man(0.0, 0.0);
        field.0.agents.gear[id].items[4] = Some(Item::new(&field.0.rules.items, 2, 0));
        let able = &mut field.0.agents.able[id];
        (able.agility, able.athletics) = (agility, athletics);
        field.go(id, 0.0, 1.0);
        field.step(4.0);
        let before = field.at(id);
        field.step(1.0);
        let own = field.at(id).distance(before);
        let skilled = 0.7 * agility as f32 + 3.0 * athletics as f32 + 25.0;
        let wanted = 2.5 * (0.9 + skilled * 0.7 / (weight + 70.0)) * SPRINTS;
        assert!((own - wanted).abs() < 0.005, "{agility} {athletics} {weight}: {own}");
        assert!((wanted / seen - 1.0).abs() < 0.015, "{wanted}, and {seen} was seen");
    }
}
