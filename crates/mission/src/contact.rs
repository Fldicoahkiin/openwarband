//! Whom the weapons meet that are on their way, and what each of them does there.
//!
//! A weapon is a line from the hand that holds it. In each step it is looked for what this line goes through on its way
//! from where it was before: for things of the scene, for whatever somebody holds up, and for his body.

use crate::{
    AgentId, Attack, Blow, Capsule, Defence, Figure, Ground, Hurts, Item, ItemKind, Kind, Mission,
    Struck, Swing, Touch, Way, damage,
    fight::{How, LATE},
    itp,
    melee::{self, Comes, Stops},
    shape,
    step::{Squares, each, wrap},
};
use glam::{Affine3A, Vec3, Vec3Swizzles};
use std::collections::BTreeMap;

/// Metres that the arm of one and the body of the other one add to the length of a weapon, at most.
const ARMS: f32 = 2.5;
/// As long as the hand of somebody who has no weapon.
const HAND: f32 = 0.15;
/// Metres of a weapon that hit in a thrust, from its point back.
const POINT: f32 = 1.0;
/// Metres that the point goes at most from one place at which a guard is looked for to the next one, and the same for a body.
const TO_GUARD: f32 = 0.1;
const TO_BODY: f32 = 0.05;
/// Metres at the point of a weapon that meet no guard, and that meet no things of the scene. A weapon that is not at least so
/// long meets none of those at all.
const BEFORE_GUARD: f32 = 0.15;
const BEFORE_THINGS: f32 = 0.3;
const SHORTEST: f32 = 0.4;
/// Metres above the bare ground that still belong to it.
const GROUND: f32 = 0.05;
/// The share of a strike that passes in a step, at most.
const SOON: f32 = 0.1;
/// Places at which a weapon is looked at in one step. None is so fast that it needs more.
const MOST_PLACES: usize = 64;

/// The bones of the feet and of the head, between which the body stands.
const FEET: [usize; 2] = [3, 6];
const HEAD: usize = 9;

/// Where a weapon is, and where it was in the step before.
#[derive(Clone, Copy)]
struct Sweep {
    was: [Vec3; 2],
    now: [Vec3; 2],
}

impl Sweep {
    /// The places where the weapon has been on its way, with no more than so many metres between two of them at the point.
    fn places(self, apart: f32) -> impl Iterator<Item = [Vec3; 2]> {
        let Self { was, now } = self;
        let steps = ((was[1].distance(now[1]) / apart).ceil() as usize).clamp(1, MOST_PLACES);
        let first = if was == now { steps } else { 1 };
        (first..=steps).map(move |step| {
            let part = step as f32 / steps as f32;
            [was[0].lerp(now[0], part), was[1].lerp(now[1], part)]
        })
    }
}

/// What a strike is to somebody near it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Meets {
    Enemy,
    /// A friend, or somebody who is neither: it bounces off and does nothing to him.
    Nobody,
}

/// What a weapon has met on its way.
#[derive(Clone, Copy)]
enum Met {
    Nobody,
    /// Somebody has held it off, unless it goes through that. Then it meets this bone here.
    Guard {
        to: AgentId,
        stops: Stops,
        bone: usize,
        at: Vec3,
    },
    Body {
        to: AgentId,
        bone: usize,
        at: Vec3,
    },
}

/// A line without some metres at its end, or nothing if it is not that long.
fn shortened([from, to]: [Vec3; 2], by: f32) -> [Vec3; 2] {
    let length = from.distance(to);
    [from, from.lerp(to, ((length - by) / length.max(1e-3)).max(0.0))]
}

/// The last metres of a line.
fn last([from, to]: [Vec3; 2], metres: f32) -> [Vec3; 2] {
    let length = from.distance(to);
    [to.lerp(from, (metres / length.max(1e-3)).min(1.0)), to]
}

impl Mission {
    /// Where the weapon of somebody is, from his hand to its point.
    fn blade(&self, figure: &Figure, by: AgentId) -> Option<[Vec3; 2]> {
        let is_left = self.agents.extras(by).is_some_and(|own| own.left_hits);
        let bones = self.bones(figure, by);
        let hand = bones.get(figure.items[usize::from(!is_left)])?;
        let length = self.blade_length(by);
        Some([Vec3::ZERO, Vec3::Y * length].map(|end| hand.transform_point3(end)))
    }

    /// Metres from the hand of somebody to the point of what he strikes with.
    pub(crate) fn blade_length(&self, by: AgentId) -> f32 {
        let kind = self.held(by).and_then(|item| item.of(&self.rules.items));
        kind.map_or(HAND, |kind| kind.length.clamp(0, 1000) as f32 / 100.0)
    }

    /// Whether the weapon of somebody can hit now, or once it has gone on by this share of the strike.
    fn can_hit(&self, by: AgentId, soon: f32) -> bool {
        let doing = &self.agents.doing[by];
        let Some((way, _)) = doing.strikes else { return false };
        let share = [self.fighting.from, self.fighting.until];
        let (spear, progress) = (self.has_spear(by), doing.channels[1].progress);
        let can = |progress: f32| melee::can_hit(way, spear, progress, share);
        can(progress) || soon > 0.0 && can(progress + soon)
    }

    /// Finds whom the weapons meet that are on their way. The blows have no effect before [`Self::strike`].
    pub fn find_blows(&mut self, ground: &dyn Ground) {
        let rules = self.rules.clone();
        let Some(figure) = &rules.figure else { return };
        // Where a weapon is counts in the step before it can hit, because it is on its way from there.
        let strikes = |by: &AgentId| {
            let doing = &self.agents.doing[*by];
            doing.attack == Attack::Releasing && !doing.has_hit && self.can_hit(*by, SOON)
        };
        let all: Vec<AgentId> = self.agents.iter().filter(strikes).collect();
        let Some(longest) = all.iter().map(|by| self.blade_length(*by)).reduce(f32::max) else {
            return;
        };
        let alive = self.agents.iter().filter(|id| self.agents.is_alive(*id));
        let places = alive.map(|id| (id, self.agents.frame(id).at));
        // Whoever is seen late may have gone some metres since.
        let late = if self.has_late() { LATE } else { 0.0 };
        let squares = Squares::new(places, longest + ARMS + late);
        let sweeps = each(&all, |&by| {
            let now = self.blade(figure, by)?;
            Some(Sweep { was: self.agents.doing[by].blade.unwrap_or(now), now })
        });
        let found: Vec<_> =
            all.into_iter().zip(sweeps).filter_map(|(by, sweep)| Some((by, sweep?))).collect();
        // Whoever meets a thing of the scene meets nobody else in this step.
        let things = self.meet_things(ground, &found);
        let met = each(&found, |&(by, sweep)| {
            let can = self.can_hit(by, 0.0) && !things.contains_key(&by);
            can.then(|| self.meet(&squares, by, sweep)).flatten()
        });
        for ((by, sweep), met) in found.into_iter().zip(met) {
            self.agents.doing[by].blade = Some(sweep.now);
            if let Some(touch) = things.get(&by) {
                self.hit_thing(by, touch);
            } else if let Some(met) = met {
                self.settle(by, met, sweep.now);
            }
        }
    }

    /// The nearest person whom a weapon meets on its way.
    fn meet(&self, squares: &Squares, by: AgentId, sweep: Sweep) -> Option<Met> {
        let doing = &self.agents.doing[by];
        let (way, _) = doing.strikes?;
        let (own, reach) = (self.agents.frame(by).at, self.blade_length(by) + ARMS);
        let (met, horse) = (self.met(by), self.agents.riding[by].horse);
        let good = |to: &AgentId| {
            *to != by
                && Some(*to) != horse
                && self.seen(by, *to).at.distance(own) < reach
                && !met.contains(to)
        };
        let meets = |to: AgentId| Some((to, self.meets(by, to)?));
        let mut near: Vec<(AgentId, Meets)> =
            squares.near(own).filter(good).filter_map(meets).collect();
        near.sort_by(|(a, _), (b, _)| {
            let far = |id: &AgentId| self.seen(by, *id).at.distance_squared(own);
            far(a).total_cmp(&far(b)).then(a.cmp(b))
        });
        let comes = self.comes(by, way);
        near.into_iter().find_map(|(to, meets)| self.meet_one(by, to, meets, &comes, sweep))
    }

    /// The things of the scene that weapons meet at this part of their way. The bare ground stops none.
    fn meet_things(
        &self,
        ground: &dyn Ground,
        sweeps: &[(AgentId, Sweep)],
    ) -> BTreeMap<AgentId, Touch> {
        let can = |by: AgentId| {
            let doing = &self.agents.doing[by];
            let Some((way, _)) = doing.strikes else { return false };
            let [from, until] = self.fighting.prop;
            let until = if way == Way::Over { self.fighting.prop_until_over } else { until };
            let [from, until] = self.meets_props[way as usize].unwrap_or([from, until]);
            (from..=until).contains(&doing.channels[1].progress)
                && self.can_hit(by, 0.0)
                && self.blade_length(by) >= SHORTEST
        };
        let all: Vec<_> = sweeps.iter().filter(|(by, _)| can(*by)).collect();
        let lines: Vec<_> =
            all.iter().map(|(_, sweep)| shortened(sweep.now, BEFORE_THINGS)).collect();
        let touches = all.into_iter().zip(ground.touch_all(&lines));
        let met = touches.filter_map(|((by, _), touch)| {
            let touch = touch?;
            let high = ground.terrain(touch.at.xy()).filter(|_| touch.thing.is_none());
            let is_ground = high.is_some_and(|high| touch.at.z < high + GROUND);
            (!is_ground).then_some((*by, touch))
        });
        met.collect()
    }

    /// What a strike of one is to another one. Nothing if it goes past him.
    fn meets(&self, by: AgentId, to: AgentId) -> Option<Meets> {
        let doing = &self.agents.doing[by];
        let is_horse = self.agents.kinds[to] == Kind::Horse;
        if is_horse && doing.through_horse {
            return None;
        }
        match self.relation(by, to) {
            ..0 => Some(Meets::Enemy),
            // A horse that nobody rides belongs to nobody.
            0 if is_horse && self.agents.riding[to].rider.is_none() => Some(Meets::Enemy),
            0 => Some(Meets::Nobody),
            _ => {
                let [from, until] = self.fighting.friend;
                let is_there = (from..=until).contains(&doing.channels[1].progress);
                is_there.then_some(Meets::Nobody)
            }
        }
    }

    /// What somebody strikes with, for whoever holds something up against it.
    pub(crate) fn comes(&self, by: AgentId, way: Way) -> Comes {
        let weapon = self.held(by).and_then(|own| own.of(&self.rules.items));
        let upper_stab = weapon.is_some_and(|kind| kind.has(itp::HAS_UPPER_STAB));
        Comes { way, armed: weapon.is_some(), couched: false, upper_stab }
    }

    /// Whether something thick is so near to somebody who stands here that it may touch his body.
    pub(crate) fn is_near_body(&self, id: AgentId, at: Vec3, line: [Vec3; 2], thick: f32) -> bool {
        let legs = self.agents.doing[id].channels[0].action();
        let is_upright = legs.is_none_or(|action| self.rules.moves.is_upright(action));
        // Nothing of him is farther than this from a line that goes up from his feet, unless he lies there.
        let (high, wide) = match (self.agents.kinds[id], self.agents.riding[id].horse) {
            (Kind::Horse, _) => (2.0, 1.8),
            (_, Some(_)) => (3.0, 1.4),
            _ if is_upright => (1.9, 1.2),
            _ => (1.9, 2.0),
        };
        let size = self.size(id);
        shape::apart(line, [at, at + Vec3::Z * high * size]) < wide * size + thick
    }

    fn meet_one(
        &self,
        by: AgentId,
        to: AgentId,
        meets: Meets,
        comes: &Comes,
        sweep: Sweep,
    ) -> Option<Met> {
        let size = self.size(to);
        let seen = self.seen(by, to);
        let thick = self.fighting.thick;
        let is_near = |line: [Vec3; 2]| self.is_near_body(to, seen.at, line, thick);
        let ends = [sweep.was[1], sweep.now[1]];
        if ![sweep.now, sweep.was, ends].into_iter().any(is_near) || !self.meets_hull(to, sweep.now)
        {
            return None;
        }
        let figure = self.rules.body(self.agents.kinds[to])?;
        let bones = self.bones_seen(figure, by, to);
        let is_thrust = comes.way == Way::Thrust;
        let hits = |line: [Vec3; 2]| {
            let (bone, at, _) = first_bone(line, thick, &figure.capsules, &bones, size)?;
            Some((bone, at))
        };
        let body = || {
            if is_thrust {
                let [from, _] = last(sweep.was, POINT);
                return hits([from, sweep.now[1]]);
            }
            sweep.places(TO_BODY).find_map(hits)
        };
        if meets == Meets::Nobody {
            return body().map(|_| Met::Nobody);
        }
        let holds = self.holds(by, to, comes);
        if let Some(stops) = holds
            && let Some(trunk) = self.trunk(&bones, size)
        {
            let meets = |line: [Vec3; 2]| {
                let line = if is_thrust { last(line, POINT) } else { line };
                shape::apart(shortened(line, BEFORE_GUARD), trunk.0) <= trunk.1 + thick
            };
            if sweep.places(TO_GUARD).any(meets) {
                let (bone, at) = body()
                    .or_else(|| nearest_bone(sweep.now, &figure.capsules, &bones))
                    .unwrap_or((8, sweep.now[1]));
                return Some(Met::Guard { to, stops, bone, at });
            }
        }
        body().map(|(bone, at)| Met::Body { to, bone, at })
    }

    /// The body of a person as far as guards and missiles have to do with it.
    pub(crate) fn trunk(&self, bones: &[Affine3A], size: f32) -> Option<([Vec3; 2], f32)> {
        let place = |bone: usize| bones.get(bone).map(|own| Vec3::from(own.translation));
        let [left, right] = FEET.map(place);
        Some(melee::trunk([left?, right?], place(HEAD)?, size))
    }

    /// What somebody has up against a strike, or what he readies himself, if that stops it.
    pub(crate) fn holds(&self, by: AgentId, to: AgentId, comes: &Comes) -> Option<Stops> {
        let doing = &self.agents.doing[to];
        let aside = self.aside_of(to, self.agents.frame(by).at);
        if let Some((guard, raises)) = self.guard(to) {
            return melee::guards(guard, comes, aside)
                .then(|| Stops::by(guard, comes.goes(), raises));
        }
        let (own, _) = doing.strikes.filter(|_| doing.attack == Attack::Readying)?;
        let progress = doing.channels[1].progress;
        let has_shield = self.shield(to).is_some();
        melee::meets(own, progress, comes, aside, has_shield).then_some(Stops::Strike)
    }

    /// How far to the left of where the upper body of somebody points a place is, in radians.
    pub(crate) fn aside_of(&self, id: AgentId, at: Vec3) -> f32 {
        let (own, twist) = (self.agents.frame(id), self.agents.doing[id].twist);
        let way = at - own.at;
        wrap((-way.x).atan2(way.y) - own.yaw() - twist)
    }

    /// Lets a strike do what it does where it has met something.
    fn settle(&mut self, by: AgentId, met: Met, blade: [Vec3; 2]) {
        let Some((way, _)) = self.agents.doing[by].strikes else { return };
        let (to, bone, at, stops) = match met {
            Met::Nobody => return self.stop(by, Stops::Held, 1.0),
            Met::Guard { to, stops, bone, at } => (to, bone, at, Some(stops)),
            Met::Body { to, bone, at } => (to, bone, at, None),
        };
        let weapon = self.held(by);
        let pointed = (blade[1] - blade[0]).normalize_or(self.agents.frame(by).axes.y_axis);
        let (pace, power) = self.pace(by, to, way, pointed);
        let doing = &self.agents.doing[by];
        let mut swing = Swing { by, to, way, pace, left: doing.left, held: doing.held };
        let law = self.rules.laws.damage.run.clone();
        let (mut raw, hurts) = law(self, &swing);
        let crushed = stops.is_some() && self.crushes(by, to, way, (raw, hurts));
        let heavy = stops.is_some() && self.is_heavy(by, to, way, hurts);
        let mut beyond = raw;
        if stops.is_some() {
            // What is left of it behind that.
            swing.left *= 0.4 + 0.2 * self.draw(by);
            (beyond, _) = law(self, &swing);
        }
        if crushed {
            (raw, self.agents.doing[by].left) = (beyond, swing.left);
        }
        let beyond = self.hurts(to, bone, (beyond, hurts), weapon);
        let blocked = stops.is_some() && !crushed;
        let guard = self.agents.doing[to].defence;
        let blow = Blow {
            by,
            to,
            weapon,
            missile: None,
            horse: None,
            way,
            hurts,
            raw,
            damage: if blocked { 0.0 } else { beyond },
            at,
            from: self.from(by, to),
            bone,
            beyond,
            met: match guard {
                _ if stops.is_none() => Defence::None,
                // His own strike holds it off.
                Defence::None => Defence::Parrying,
                guard => guard,
            },
            blocked,
            pierces: false,
            how: How {
                crushed: stops.is_some(),
                stops: stops.unwrap_or_default(),
                off_balance: melee::off_balance(power),
                heavy,
                ..How::default()
            },
        };
        self.blows.push(blow);
        if blocked {
            self.agents.doing[by].has_hit = true;
            return;
        }
        if self.agents.kinds[to] == Kind::Horse {
            let goes_on = raw >= self.armor(to, bone) + 10.0;
            let left = 0.4 + 0.2 * self.draw(by);
            let doing = &mut self.agents.doing[by];
            (doing.through_horse, doing.has_hit) = (true, !goes_on);
            doing.left *= left;
            return;
        }
        self.meets_one(by, to);
        if beyond < self.interrupts() && weapon.is_some() {
            self.stop(by, Stops::Held, 1.0);
        }
    }

    /// The direction along the ground from one to the other who strikes him.
    pub(crate) fn from(&self, by: AgentId, to: AgentId) -> Vec3 {
        (self.agents.frame(by).at - self.seen(by, to).at).with_z(0.0).normalize_or(Vec3::Y)
    }

    /// A prop that notices it takes the blow, and the strike goes on without meeting anything else. All others stop it.
    fn hit_thing(&mut self, by: AgentId, touch: &Touch) {
        let doing = &self.agents.doing[by];
        let Some((way, _)) = doing.strikes else { return };
        let swing = Swing { left: doing.left, held: doing.held, ..Swing::plain(by, by, way) };
        let law = self.rules.laws.damage.run.clone();
        let (damage, _) = law(self, &swing);
        let struck = Struck { by, weapon: self.held(by), missile: None, damage, at: touch.at };
        if self.meet_prop(touch.thing, struck) {
            self.agents.doing[by].has_hit = true;
        } else {
            self.stop(by, Stops::Held, 1.0);
        }
    }

    /// Whether a strike goes through what somebody holds up: if the weapon can do that, or a script says so, and it is
    /// heavy enough.
    fn crushes(&self, by: AgentId, to: AgentId, way: Way, (hit, hurts): (f32, Hurts)) -> bool {
        let kinds = &self.rules.items;
        let Some(own) = self.held(by).and_then(|item| item.of(kinds)) else { return false };
        let by_script = self.agents.extras(by).map_or(0, |own| own.crushes);
        let any = by_script > 1 || own.has(itp::CRUSH_THROUGH_ANY_DIRECTION);
        let down = by_script > 0 || own.has(itp::CRUSH_THROUGH);
        if !any && !(down && (way == Way::Over || self.agents.riding[by].horse.is_some())) {
            return false;
        }
        let weight = |item: Item| item.of(kinds).map(|kind: &ItemKind| (kind.what, kind.weight));
        let with = self.shield(to).or(self.held(to)).and_then(weight);
        let limit = self.fighting.crush_through;
        melee::crushes(hit, hurts, way, (own.what, own.weight), with, limit)
    }

    /// How fast a strike meets somebody at this moment, as a share of its own full speed, and how much of that it has by
    /// itself. `blade` is where the weapon points.
    fn pace(&self, by: AgentId, to: AgentId, way: Way, blade: Vec3) -> (f32, f32) {
        let (spear, kinds) = (self.has_spear(by), &self.rules.items);
        let speed = self.held(by).map_or(100, |own| own.speed(kinds)) as f32;
        let rides = [by, to].iter().any(|id| {
            self.agents.riding[*id].horse.is_some() || self.agents.kinds[*id] == Kind::Horse
        });
        let progress = self.agents.doing[by].channels[1].progress;
        let power = damage::swing_power(way, spear, self.facing(by, to), progress);
        let meets = self.over_ground(by) - self.over_ground(to);
        let meets = damage::heading(way, spear, blade).dot(meets);
        (damage::pace(way, power, meets, speed, rides), power)
    }

    /// The cosine of the angle between where somebody on foot points and where the person is whom he strikes at.
    fn facing(&self, by: AgentId, to: AgentId) -> Option<f32> {
        let is_plain =
            self.agents.riding[by].horse.is_none() && self.agents.kinds[to] == Kind::Human;
        is_plain.then(|| -self.from(by, to).dot(self.agents.frame(by).axes.y_axis))
    }

    /// Whether what somebody holds strikes with its point from above.
    pub(crate) fn has_spear(&self, id: AgentId) -> bool {
        self.held(id).and_then(|own| own.of(&self.rules.items)).is_some_and(ItemKind::stabs_down)
    }

    /// Metres a second in the scene.
    pub fn over_ground(&self, id: AgentId) -> Vec3 {
        let carrier = self.agents.carrier(id);
        self.agents.frame(carrier).axes * self.agents.bodies[carrier].speed
    }
}

/// The bone that a line meets that is nearest to where it begins, where the line is deepest in it, and for how many metres
/// it has been in it by then.
pub(crate) fn first_bone(
    line: [Vec3; 2],
    thick: f32,
    capsules: &[Capsule],
    bones: &[Affine3A],
    size: f32,
) -> Option<(usize, Vec3, f32)> {
    let hit = |capsule: &Capsule| {
        let bone = bones.get(capsule.bone)?;
        let ends = capsule.ends.map(|end| bone.transform_point3(end));
        let (along, other) = shape::nearest(line, ends);
        let at = line[0].lerp(line[1], along);
        let (far, wide) =
            (at.distance(ends[0].lerp(ends[1], other)), capsule.radius * size + thick);
        let inside = (wide * wide - far * far).max(0.0).sqrt();
        (far <= wide).then_some((along, capsule.bone, at, inside))
    };
    let first =
        capsules.iter().filter_map(hit).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    first.map(|(_, bone, at, inside)| (bone, at, inside))
}

/// The bone that a line comes closest to, and where.
fn nearest_bone(
    line: [Vec3; 2],
    capsules: &[Capsule],
    bones: &[Affine3A],
) -> Option<(usize, Vec3)> {
    let far = |capsule: &Capsule| {
        let bone = bones.get(capsule.bone)?;
        let ends = capsule.ends.map(|end| bone.transform_point3(end));
        let (along, other) = shape::nearest(line, ends);
        let at = line[0].lerp(line[1], along);
        Some((at.distance(ends[0].lerp(ends[1], other)) - capsule.radius, capsule.bone, at))
    };
    let all = capsules.iter().filter_map(far);
    all.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_, bone, at)| (bone, at))
}
