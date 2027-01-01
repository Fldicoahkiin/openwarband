//! Where somebody comes in, in a game that several people play. Every entry point gets a score, and chance decides which
//! of them are looked at. The numbers are those of the original.

use crate::{machine::Machine, online::EFFECTORS};
use glam::Vec3;
use openwarband_mission::{Kind, Mission};

/// `spf_` in `header_common.py`.
mod spf {
    pub const ALL_TEAMS_ARE_ENEMY: i64 = 0x1;
    pub const IS_HORSEMAN: i64 = 0x2;
    pub const TEAM_0_FAR_FROM_32: i64 = 0x8;
    pub const TEAM_1_FAR_FROM_0: i64 = 0x10;
    pub const TEAM_1_FAR_FROM_66: i64 = 0x20;
    pub const TEAM_0_NEAR_0: i64 = 0x40;
    pub const TEAM_0_NEAR_66: i64 = 0x80;
    pub const TEAM_1_NEAR_32: i64 = 0x100;
    pub const TEAM_0_AT_HIGH_POINTS: i64 = 0x200;
    pub const TEAM_1_AT_HIGH_POINTS: i64 = 0x400;
    pub const CLOSE_TO_AN_ENEMY: i64 = 0x800;
    pub const CARE_LESS_FOR_DISTANCES: i64 = 0x1000;
}

/// Entry points that are looked at: those from 0 up to below this.
const POINTS: i64 = 64;
/// If the best one has less than this, the others get another chance.
const GOOD: f32 = 0.2;

/// Of so many living people and more, each point is looked at once in so many times.
const SELDOM: [(usize, i64); 5] = [(0, 2), (8, 3), (16, 4), (32, 5), (64, 6)];

/// All distances here are squares, in square metres. This one stands for somebody who is not there.
const NOBODY: f32 = 250_000.0;
/// Somebody stands on the point itself, if he is an enemy or a friend.
const ON_IT: [f32; 2] = [4.0, 0.64];
/// How much a point is worth whose nearest enemy is nearer than this.
const NEAR_ENEMIES: [(f32, f32); 4] = [(9.0, 0.2), (16.0, 0.4), (36.0, 0.6), (64.0, 0.8)];
/// Props count up to this distance.
const PROPS_COUNT: f32 = 16_900.0;

/// What is around the points, for somebody of a team.
#[derive(Clone, Debug, Default)]
struct Around {
    team: i64,
    /// `spf_`.
    flags: i64,
    /// Everybody who lives, by his number, and whether he is an enemy.
    people: Vec<(Vec3, bool)>,
    /// The props that draw this team, and the others, if they count at all.
    props: Option<[Vec<Vec3>; 2]>,
    /// The entry points 0, 32 and 66, as far as the scene has them.
    marks: [Option<Vec3>; 3],
}

impl Around {
    fn has(&self, flag: i64) -> bool {
        self.flags & flag != 0
    }

    /// How good a point is. `high` is how far above the bare ground it is.
    fn score(&self, at: Vec3, high: f32) -> f32 {
        let (people, company) = self.of_people(at);
        people * company * self.of_height(high) * self.of_marks(at) * self.of_props(at)
    }

    fn of_people(&self, at: Vec3) -> (f32, f32) {
        // The nearest enemy and the nearest friend, and who was the nearest one before each of them was found.
        let (mut enemies, mut friends) = ([NOBODY; 2], [NOBODY; 2]);
        let mut stands_there = None;
        for (place, is_enemy) in &self.people {
            let far = place.distance_squared(at);
            if far < ON_IT[usize::from(!is_enemy)] {
                stands_there = Some(*is_enemy);
                continue;
            }
            let found = if *is_enemy { &mut enemies } else { &mut friends };
            if far < found[0] {
                *found = [far, found[0]];
            }
        }
        let step = NEAR_ENEMIES.iter().find(|(near, _)| enemies[0] < *near);
        let step = step.map_or(1.0, |(_, worth)| *worth);
        let people = match stands_there {
            Some(true) => 0.0,
            Some(false) => 0.12 * step,
            None => {
                let close = |far: f32| 1.0 - far.min(900.0) / 900.0;
                let away = |far: f32| ((far - 900.0) / 1600.0).clamp(0.0, 1.0);
                let both = |of: &dyn Fn(f32) -> f32, [first, second]: [f32; 2]| {
                    of(first) + 0.6 * of(second)
                };
                let weight = if self.has(spf::CARE_LESS_FOR_DISTANCES) { 0.1 } else { 0.2 };
                step * (1.0 - weight * (both(&close, enemies) + both(&away, friends)))
            }
        };
        let company = match self.has(spf::CLOSE_TO_AN_ENEMY) {
            true => {
                let [first, second] = enemies.map(|far| (far - 900.0).clamp(0.0, 22_500.0));
                1.0 - (0.42 * first + 0.28 * second) / 22_500.0
            }
            false => 1.0,
        };
        (people, company)
    }

    /// Whether the height of the points counts.
    fn asks_for_height(&self) -> bool {
        self.has(spf::IS_HORSEMAN) || self.wants_high_points()
    }

    fn wants_high_points(&self) -> bool {
        match self.team {
            0 => self.has(spf::TEAM_0_AT_HIGH_POINTS),
            1 => self.has(spf::TEAM_1_AT_HIGH_POINTS),
            _ => false,
        }
    }

    fn of_height(&self, high: f32) -> f32 {
        if self.has(spf::IS_HORSEMAN) {
            1.0 - ((high - 0.1) / 2.0).clamp(0.0, 0.999)
        } else if self.wants_high_points() && high < 3.0 {
            1.0 - (3.0 - high) / 6.0
        } else {
            1.0
        }
    }

    /// What the distances from the points of both teams and from the one between them are worth.
    fn of_marks(&self, at: Vec3) -> f32 {
        let [first, second, middle] = self.marks;
        let far = match self.team {
            0 if self.has(spf::TEAM_0_FAR_FROM_32) => second,
            1 if self.has(spf::TEAM_1_FAR_FROM_66) => middle,
            1 if self.has(spf::TEAM_1_FAR_FROM_0) => first,
            _ => None,
        };
        let far = far.map_or(1.0, |mark| {
            1.0 - (7225.0 - mark.distance_squared(at).clamp(4252.0, 7225.0)) / 3000.0
        });
        let near = match self.team {
            0 if self.has(spf::TEAM_0_NEAR_0) => first.map(|mark| (mark, 0.8, 6400.0)),
            0 if self.has(spf::TEAM_0_NEAR_66) => middle.map(|mark| (mark, 0.95, 5625.0)),
            1 if self.has(spf::TEAM_1_NEAR_32) => second.map(|mark| (mark, 0.8, 6400.0)),
            _ => None,
        };
        let near = near.map_or(1.0, |(mark, most, end)| {
            let away = mark.distance_squared(at).clamp(2500.0, end) - 2500.0;
            1.0 - most * away / (end - 2500.0)
        });
        far * near
    }

    fn of_props(&self, at: Vec3) -> f32 {
        let Some(props) = &self.props else { return 1.0 };
        let [own, other] = props.each_ref().map(|places| {
            places.iter().map(|place| place.distance_squared(at)).min_by(f32::total_cmp)
        });
        let own = own.unwrap_or(1.0).sqrt().clamp(40.0, 170.0);
        let other = other.unwrap_or(PROPS_COUNT).min(PROPS_COUNT);
        1.0 - 0.2 * (own - 40.0) / 130.0 - 0.6 * (1.0 - other / PROPS_COUNT)
    }
}

/// What is around the points of a mission. `effectors` are the props that scripts have chosen for that.
fn around(
    mission: &Mission,
    effectors: &[Option<i64>; EFFECTORS],
    team: i64,
    flags: i64,
) -> Around {
    let agents = &mission.agents;
    let lives = |id: &usize| agents.kinds[*id] == Kind::Human && agents.is_alive(*id);
    let all_are_enemies = flags & spf::ALL_TEAMS_ARE_ENEMY != 0;
    let people = agents.iter().filter(lives).map(|id| {
        (agents.frame(id).at, all_are_enemies || i64::from(agents.sides[id].team) != team)
    });
    // The props of the kind of a team draw its players to them, and the others keep them away. Without a kind for either
    // of the first two teams, none of them counts.
    let kind = |team: i64| *mission.draws.get(usize::try_from(team).ok()?)?;
    let props = (kind(0).is_some() || kind(1).is_some()).then(|| {
        let mut props = [vec![], vec![]];
        for prop in effectors.iter().flatten() {
            if let Some(thing) = mission.things.find(*prop).and_then(|id| mission.things.get(id)) {
                props[usize::from(Some(thing.kind) != kind(team))].push(thing.frame().at);
            }
        }
        props
    });
    let marks = [0, 32, 66].map(|number| Some(mission.entry(number)?.frame.at));
    Around { team, flags, people: people.collect(), props, marks }
}

impl Machine {
    /// The entry point where somebody of a team comes in, or -1 if none was looked at.
    pub(crate) fn spawn_point(&mut self, team: i64, flags: i64) -> i64 {
        let Some(mission) = &self.mission else { return -1 };
        let around = around(mission, &self.online.effectors, team, flags);
        let points =
            (0..POINTS).filter_map(|number| Some((number, mission.entry(number)?.frame.at)));
        let points: Vec<_> = points.collect();
        let seldom = SELDOM.iter().rev().find(|(count, _)| around.people.len() >= *count);
        let seldom = seldom.map_or(1, |(_, times)| *times);
        let mut best = (-1, f32::NEG_INFINITY);
        for _ in 0..2 {
            let before = best.0;
            for (number, at) in &points {
                if *number == before || self.state.random_between(0, seldom) != 0 {
                    continue;
                }
                let high = match around.asks_for_height() {
                    true => self.terrain(*at).map_or(0.0, |ground| at.z - ground),
                    false => 0.0,
                };
                self.look(around.people.len() + EFFECTORS);
                let score = (1.0 - 0.1 * self.state.dice() as f32) * around.score(*at, high);
                if score > best.1 {
                    best = (*number, score);
                }
            }
            if best.1 >= GOOD {
                break;
            }
        }
        best.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINT: Vec3 = Vec3::new(7.0, -3.0, 2.0);

    /// The places of people so many metres from the point, each of them an enemy or not.
    fn with(people: &[(f32, bool)]) -> Around {
        let people = people.iter().map(|(far, is_enemy)| (POINT + Vec3::X * *far, *is_enemy));
        Around { people: people.collect(), ..Around::default() }
    }

    #[track_caller]
    fn is(around: &Around, high: f32, wanted: f32) {
        let score = around.score(POINT, high);
        assert!((score - wanted).abs() < 1e-3, "{score} instead of {wanted}");
    }

    #[test]
    fn friends_nearby_are_good_and_enemies_are_bad() {
        let (friend, enemy) = (false, true);
        is(&with(&[]), 0.0, 0.68);
        is(&with(&[(30.0, friend)]), 0.0, 0.88);
        is(&with(&[(5.0, enemy)]), 0.0, 0.2913);
        // The one before the nearest is who was the nearest before that, and not who is the next one.
        is(&with(&[(20.0, enemy), (10.0, enemy)]), 0.0, 0.4356);
        is(&with(&[(10.0, enemy), (20.0, enemy)]), 0.0, 0.5022);
        // Nobody appears in an enemy, and a friend is only better than that. The last one of them counts.
        is(&with(&[(0.5, friend), (1.5, enemy)]), 0.0, 0.0);
        is(&with(&[(1.5, enemy), (0.5, friend)]), 0.0, 0.12);
        let careless = Around { flags: spf::CARE_LESS_FOR_DISTANCES, ..with(&[]) };
        is(&careless, 0.0, 0.84);
    }

    #[test]
    fn somebody_who_wants_an_enemy_comes_in_near_one() {
        let flags = spf::CLOSE_TO_AN_ENEMY;
        is(&Around { flags, ..with(&[]) }, 0.0, 0.68 * 0.3);
        is(&Around { flags, ..with(&[(30.0, true)]) }, 0.0, 0.68 * 0.72);
    }

    #[test]
    fn horses_come_in_on_the_ground_and_archers_above_it() {
        let team = |team: i64, flags: i64| Around { team, flags, ..with(&[]) };
        let rides = team(0, spf::IS_HORSEMAN | spf::TEAM_0_AT_HIGH_POINTS);
        for (high, wanted) in [(0.0, 1.0), (1.1, 0.5), (9.0, 0.001)] {
            is(&rides, high, 0.68 * wanted);
        }
        let shoots = team(1, spf::TEAM_1_AT_HIGH_POINTS);
        for (high, wanted) in [(0.0, 0.5), (1.5, 0.75), (3.0, 1.0), (9.0, 1.0)] {
            is(&shoots, high, 0.68 * wanted);
        }
        is(&team(0, spf::TEAM_1_AT_HIGH_POINTS), 0.0, 0.68);
    }

    #[test]
    fn a_team_comes_in_on_its_own_side() {
        // The points 0, 32 and 66 are so many metres away.
        let marks = |team: i64, flags: i64, far: [f32; 3]| {
            let marks = far.map(|far| Some(POINT + Vec3::Y * far));
            Around { team, flags, marks, ..with(&[]) }
        };
        let away = [1000.0; 3];
        is(&marks(0, spf::TEAM_0_FAR_FROM_32, [0.0, 85.0, 0.0]), 0.0, 0.68);
        is(&marks(0, spf::TEAM_0_FAR_FROM_32, [1000.0, 20.0, 1000.0]), 0.0, 0.68 * 0.009);
        is(&marks(1, spf::TEAM_1_FAR_FROM_0, [20.0, 1000.0, 1000.0]), 0.0, 0.68 * 0.009);
        // The one in the middle goes before the first one.
        let both = spf::TEAM_1_FAR_FROM_0 | spf::TEAM_1_FAR_FROM_66;
        is(&marks(1, both, [20.0, 20.0, 1000.0]), 0.0, 0.68);
        is(&marks(0, spf::TEAM_0_NEAR_0, [50.0, 1000.0, 1000.0]), 0.0, 0.68);
        is(&marks(0, spf::TEAM_0_NEAR_0 | spf::TEAM_0_NEAR_66, away), 0.0, 0.68 * 0.2);
        is(&marks(0, spf::TEAM_0_NEAR_66, away), 0.0, 0.68 * 0.05);
        is(&marks(1, spf::TEAM_1_NEAR_32, away), 0.0, 0.68 * 0.2);
        // Without such a point nothing is near or far.
        let none = Around { flags: spf::TEAM_0_NEAR_66, ..with(&[]) };
        is(&none, 0.0, 0.68);
    }

    #[test]
    fn props_of_his_team_draw_somebody_and_others_keep_him_away() {
        let props = |own: &[f32], other: &[f32]| {
            let places = |far: &[f32]| far.iter().map(|far| POINT + Vec3::Y * *far).collect();
            Around { props: Some([places(own), places(other)]), ..with(&[]) }
        };
        is(&props(&[], &[]), 0.0, 0.68);
        is(&props(&[400.0, 40.0], &[130.0]), 0.0, 0.68);
        is(&props(&[170.0], &[]), 0.0, 0.68 * 0.8);
        is(&props(&[], &[500.0, 65.0]), 0.0, 0.68 * 0.55);
    }
}
