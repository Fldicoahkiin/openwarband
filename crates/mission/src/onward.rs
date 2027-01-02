//! How people and horses get on in a step: how fast they go, what is in their way, and where they are then.
//!
//! Everybody finds that out by himself, from where all are at the beginning of the step. So it plays no part who comes first.
//! The rules are those of [`crate::walking`] and [`crate::horses`].

use crate::{
    AgentId, Attack, Blow, Control, Defence, Hurts, ItemType, Kind, Mission, PropKind, Rule, Start,
    Status, Way,
    fight::{self, How},
    horses::{self, Horse, Lance},
    mission::Lists,
    shoot::GRAVITY,
    step::{Footing, Ground, SOME, Squares, Walk, wrap},
    walking::{self, Effort, Floor, Gait, Hands, Limits, Turn, Turner},
};
use glam::{Vec2, Vec3, Vec3Swizzles};
use rayon::prelude::*;
use smallvec::SmallVec;

/// What somebody keeps of how he has moved, because it decides how he goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stride {
    /// The ground under his feet.
    pub normal: Vec3,
    pub floor: Floor,
    /// How much higher he is drawn than he is, after a step of stairs down. It is below 0 on the way up.
    pub offset: f32,
    /// Seconds for which he has run ahead and done nothing else.
    pub runs_for: f32,
    /// How fast he has come down for a while, in metres a second upwards.
    pub fallen: f32,
    /// How fast he wants to go, in metres a second, and what his legs do.
    pub wants: f32,
    pub gait: Gait,
    /// Radians a second to the left.
    pub turns: f32,
    pub limits: Limits,
    /// Whoever has just got off his horse is narrower until then, and no horse is in his way.
    pub gets_off: f64,
    /// Who has pushed him, as long as he cannot control himself.
    pub pushed_by: Option<AgentId>,
    /// The pace of a horse, see [`horses::pace`], and how much has held it up lately.
    pub pace: i32,
    pub held_up: f32,
    /// Until when it does not listen, because it has run into another one.
    pub shies: f64,
    /// Where it turns meanwhile: 1 to the left, and -1 to the right.
    pub shies_to: f32,
    /// It was stopped, and its rider has not let go yet.
    pub was_stopped: bool,
    /// How far a rider can turn his upper body to the right and to the left, and the lance that he may hold under his arm.
    pub reach: [f32; 2],
    pub lance: Lance,
    /// How far his shots can go astray, and how far he has turned lately in multiplayer.
    pub strays: f32,
    pub turned: f32,
}

impl Default for Stride {
    fn default() -> Self {
        Self {
            normal: Vec3::Z,
            floor: Floor::default(),
            offset: 0.0,
            runs_for: 0.0,
            fallen: 0.0,
            wants: 0.0,
            gait: Gait::default(),
            turns: 0.0,
            limits: Limits::default(),
            gets_off: 0.0,
            pushed_by: None,
            pace: 0,
            held_up: 0.0,
            shies: 0.0,
            shies_to: 0.0,
            was_stopped: false,
            reach: [0.0; 2],
            lance: Lance::default(),
            strays: 0.0,
            turned: 0.0,
        }
    }
}

/// Where somebody wants to get in a step, and how he goes there.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Onward {
    /// He goes by himself. Nobody does who rides, has been put somewhere, or lies there.
    goes: bool,
    floats: bool,
    foot: Vec3,
    way: Vec3,
    /// To his right, ahead and up.
    speed: Vec3,
    yaw: f32,
    look: Vec2,
    /// How fast he could go by the usual rule.
    usual: f32,
    /// The place of his way in the list of those around him. Nothing if he stays where he is.
    to: Option<u32>,
}

/// Who runs into whom in a step.
#[derive(Debug, Default)]
struct Meets {
    /// A horse, and somebody whom it runs down.
    charges: Vec<[AgentId; 2]>,
    /// Somebody with a weapon that shoots, and an enemy in front of him who is in his way.
    bumps: Vec<[AgentId; 2]>,
}

/// What happens to somebody where he has got to.
#[derive(Clone, Copy, Debug)]
enum Comes {
    /// He has left the ground.
    Falls,
    /// He comes down so fast, and so upright on the ground.
    Lands { speed: f32, straight: f32 },
    /// Something has stopped a horse at once.
    Rears,
}

/// Who is around, by squares of the ground: people on foot, and horses.
#[derive(Debug, Default)]
pub(crate) struct Around {
    people: Squares,
    horses: Squares,
}

/// Metres to the side of somebody in which others can be in his way in one step.
const NEAR: f32 = 1.0;
/// The same for a horse, whose breast is that far ahead.
const NEAR_HORSE: f32 = 2.0;

/// The part of a line on the map that is nearest to a place.
fn nearest([from, to]: [Vec2; 2], at: Vec2) -> Vec2 {
    let way = to - from;
    from + way * ((at - from).dot(way) / way.length_squared().max(1e-9)).clamp(0.0, 1.0)
}

/// From one line on the map to another one, where they are nearest.
fn between(one: [Vec2; 2], other: [Vec2; 2]) -> Vec2 {
    let ends = one.map(|end| nearest(other, end) - end);
    let others = other.map(|end| end - nearest(one, end));
    let all = ends.into_iter().chain(others);
    all.min_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or(Vec2::ZERO)
}

/// How near two bodies come on the map that are so thick together, if one of them begins so far above the end of the other one.
fn near_at(thick: f32, gap: f32) -> f32 {
    (thick * thick - gap.max(0.0).powi(2)).max(0.0).sqrt()
}

/// The keys that come nearest to a way. Whoever is steered by nobody presses one from there on.
fn keys(go: Vec2) -> Vec2 {
    const PRESSES: f32 = 0.45;
    let key = |part: f32| if part.abs() > PRESSES { part.signum() } else { 0.0 };
    Vec2::new(key(go.x), key(go.y))
}

impl Mission {
    /// Everybody who walks by himself: people on foot, and horses with a rider or without. Whoever has died in the air falls.
    pub(crate) fn goes_by_himself(&self, id: AgentId) -> bool {
        let agents = &self.agents;
        let alive = agents.lives[id].status == Status::Alive;
        agents.there[id]
            && agents.riding[id].horse.is_none()
            && !agents.bodies[id].fixed
            && (alive || agents.bodies[id].lifts.is_some())
    }

    /// Lets these go on, and everybody do what comes of it. `leaps` are those who want to jump or kick.
    pub(crate) fn go(
        &mut self,
        who: &[AgentId],
        leaps: &[AgentId],
        ground: &dyn Ground,
        seconds: f32,
    ) {
        leaps.iter().for_each(|id| self.leap(*id));
        let mut lists = std::mem::take(&mut self.lists);
        // Whoever has stood in the same place before stays there, as long as nothing has changed.
        let changes = ground.changes();
        if changes.is_none() || lists.rested != changes {
            lists.rests.clear();
            lists.rested = changes;
        }
        lists.rests.resize(self.agents.len(), None);
        lists.onward.resize(who.len(), Onward::default());
        self.look_around_for(&mut lists.around, &lists.alive);
        let Lists { onward, rests, around, strides, .. } = &mut lists;
        let around = &*around;
        let is_all = who.len() == self.agents.len();
        strides.resize(self.agents.len(), Stride::default());
        // Each core makes a list of those who walk. Behind one another, they are all of them.
        let plan = |who: &[AgentId], onward: &mut [Onward], strides: &mut [Stride]| {
            let (mut walks, mut meets) = (vec![], Meets::default());
            for (n, (&id, out)) in who.iter().zip(onward).enumerate() {
                let own = &mut strides[if is_all { n } else { id }];
                *own = self.agents.strides[id];
                *out = self.onward(id, own, around, seconds, &mut meets);
                let rests = !out.floats && out.way == Vec3::ZERO && rests[id] == Some(out.foot);
                if out.goes && !rests {
                    out.to = Some(walks.len() as u32);
                    walks.push(self.walk_of(id, out, seconds));
                }
            }
            (walks, meets)
        };
        let some: Vec<(Vec<Walk>, Meets)> = match is_all {
            true => {
                let chunks = who.par_chunks(SOME).zip(onward.par_chunks_mut(SOME));
                let chunks = chunks.zip(strides.par_chunks_mut(SOME));
                chunks.map(|((who, onward), strides)| plan(who, onward, strides)).collect()
            }
            false => {
                let chunks = who.chunks(SOME).zip(onward.chunks_mut(SOME));
                chunks.map(|(who, onward)| plan(who, onward, strides)).collect()
            }
        };
        let begins =
            some.iter().scan(0, |all, (own, _)| Some(std::mem::replace(all, *all + own.len())));
        let begins: Vec<usize> = begins.collect();
        let walks: Vec<Walk> = some.iter().flat_map(|(walks, _)| walks).copied().collect();
        let stands = ground.walk_all(&walks);
        if self.asks.has(Rule::Speed) {
            for (id, out) in who.iter().zip(&*onward).filter(|(_, out)| out.goes) {
                self.asks.ask(Rule::Speed, || vec![*id as f64, out.usual.into()]);
            }
        }
        // What horses do to those whom they have run into goes by how fast both were.
        for (_, Meets { charges, bumps }) in some {
            charges.into_iter().for_each(|[horse, to]| self.runs_into(horse, to));
            bumps.into_iter().for_each(|[id, by]| self.bumps(id, by));
        }
        let bodies = &mut self.agents.bodies;
        let (kinds, things, props) = (&self.agents.kinds, &self.things, &self.rules.props);
        let gets =
            |n: usize, id: AgentId, body: &mut crate::Body, own: &mut Stride, rests: &mut _| {
                let out = &onward[n];
                if !out.goes {
                    body.speed = if out.floats { body.speed } else { Vec3::ZERO };
                    return None;
                }
                let stand = out.to.map(|to| stands[begins[n / SOME] + to as usize]);
                *rests = stand.map_or(*rests, |stand| {
                    let stays = !out.floats && out.way == Vec3::ZERO && stand.at == out.foot;
                    (stays && stand.under.is_some()).then_some(out.foot)
                });
                if let Some(under) = stand.and_then(|stand| stand.under) {
                    let is_ladder =
                        |thing| things.kind(thing, props).is_some_and(PropKind::is_ladder);
                    own.normal = under.normal;
                    own.floor = match under.thing {
                        _ if under.is_terrain => Floor::Terrain,
                        Some(thing) if is_ladder(thing) => Floor::Ladder,
                        _ => Floor::Prop,
                    };
                }
                let is_horse = kinds[id] == Kind::Horse;
                let comes = gets_to(is_horse, body, own, out, stand, seconds);
                if is_horse {
                    own.pace = horses::pace(own.pace, body.speed.y);
                } else {
                    own.gait = walking::gait(own.gait, body.speed.xy().length(), own.wants);
                }
                comes
            };
        let comes: Vec<(AgentId, Comes)> = match is_all {
            true => {
                let chunks = bodies.par_chunks_mut(SOME).zip(strides.par_chunks_mut(SOME));
                let chunks = chunks.zip(rests.par_chunks_mut(SOME)).enumerate();
                let some = chunks.map(|(chunk, ((bodies, strides), rests))| {
                    let all = bodies.iter_mut().zip(strides).zip(rests).enumerate();
                    let comes = all.filter_map(|(n, ((body, own), rests))| {
                        let id = chunk * SOME + n;
                        Some((id, gets(id, id, body, own, rests)?))
                    });
                    comes.collect::<Vec<_>>()
                });
                some.collect::<Vec<_>>().concat()
            }
            false => {
                let all = who.iter().enumerate();
                let comes = all.filter_map(|(n, &id)| {
                    Some((id, gets(n, id, &mut bodies[id], &mut strides[id], &mut rests[id])?))
                });
                comes.collect()
            }
        };
        match is_all {
            true => std::mem::swap(&mut self.agents.strides, &mut lists.strides),
            false => who.iter().for_each(|id| self.agents.strides[*id] = lists.strides[*id]),
        }
        self.lists = lists;
        comes.into_iter().for_each(|(id, comes)| self.comes_down(id, comes));
        // Whoever rides is where his horse is.
        for &id in who {
            let Some(horse) = self.agents.riding[id].horse else { continue };
            let carries = self.agents.bodies[horse];
            let body = &mut self.agents.bodies[id];
            (body.at, body.yaw, body.speed) = (carries.at, carries.yaw, carries.speed);
            body.look = self.agents.controls[id].look;
        }
    }

    fn look_around_for(&self, around: &mut Around, alive: &[AgentId]) {
        let (agents, bodies) = (&self.agents, &self.agents.bodies);
        let is = |id: AgentId, kind: Kind| {
            agents.there[id]
                && agents.kinds[id] == kind
                && agents.lives[id].status == Status::Alive
                && agents.riding[id].horse.is_none()
        };
        let Around { people, horses } = around;
        people.fill_some(alive, NEAR, |id| is(id, Kind::Human).then(|| bodies[id].at));
        horses.fill_some(alive, NEAR_HORSE, |id| is(id, Kind::Horse).then(|| bodies[id].at));
    }

    fn walk_of(&self, id: AgentId, out: &Onward, seconds: f32) -> Walk {
        let is_horse = self.agents.kinds[id] == Kind::Horse;
        let by = self.agents.riding[id].rider.unwrap_or(id);
        let speed = out.speed.xy().length();
        let [.., fast] = walking::CLIFF;
        // Nobody but a player jumps off a cliff, unless he is too fast.
        let shuns = !self.agents.minds[by].steered
            && speed < fast
            && self.time >= self.agents.doing[id].balance;
        Walk {
            foot: out.foot,
            way: out.way,
            size: self.size(id),
            points: is_horse.then_some(out.yaw),
            speed,
            seconds,
            floats: out.floats,
            shuns: shuns.then_some(self.water),
        }
    }

    /// How somebody goes on in this time. Whom he runs into is added to the lists.
    fn onward(
        &self,
        id: AgentId,
        own: &mut Stride,
        around: &Around,
        seconds: f32,
        meets: &mut Meets,
    ) -> Onward {
        let body = &self.agents.bodies[id];
        own.strays = self.strays(id, own, seconds * self.agents.pace(id));
        if !self.goes_by_himself(id) {
            let floats = self.agents.there[id] && body.lifts.is_some();
            return Onward { floats, ..Onward::default() };
        }
        let seconds = seconds * self.agents.pace(id);
        let mut out = match self.agents.kinds[id] {
            Kind::Human => self.walks(id, own, around, seconds),
            Kind::Horse => self.gallops(id, own, around, seconds, &mut meets.charges),
        };
        if let Some(by) = self.bumped_by(id, out.way.xy(), around, seconds) {
            meets.bumps.push([id, by]);
        }
        let by = self.agents.riding[id].rider.unwrap_or(id);
        let is_alive = self.agents.lives[id].status == Status::Alive;
        out.look = if is_alive { self.agents.controls[by].look } else { body.look };
        // Nobody can leave the scene.
        let [low, high] = self.bounds;
        if low.cmplt(high).all() {
            let to = (out.foot + out.way).xy().clamp(low, high);
            let is_inside = out.foot.xy().cmpge(low).all() && out.foot.xy().cmple(high).all();
            if is_inside {
                out.way = (to - out.foot.xy()).extend(out.way.z);
            }
        }
        out
    }

    /// The speed of somebody in the air, and his way in this time.
    fn in_the_air(&self, speed: Vec3, yaw: f32, slides: bool, seconds: f32) -> (Vec3, Vec3) {
        let mut now = walking::floats(speed, GRAVITY, seconds);
        if slides {
            now = walking::slides(now.xy(), seconds).extend(now.z);
        }
        let way = walking::on_map(yaw, now.xy()) * seconds;
        (now, way.extend((speed.z + now.z) / 2.0 * seconds))
    }

    /// What somebody does with his hands that makes him slower on his way.
    fn busy_hands(&self, id: AgentId) -> Hands {
        let doing = &self.agents.doing[id];
        if !matches!(doing.attack, Attack::Readying | Attack::Reloading) {
            return Hands::Free;
        }
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        match kind.map(|kind| kind.what) {
            Some(what) if what.is_ranged() && doing.attack == Attack::Reloading => Hands::Loads,
            Some(ItemType::Bow) => Hands::Draws(doing.channels[1].progress),
            Some(ItemType::Thrown) if doing.strikes.is_none() => Hands::Throws,
            Some(what) if what.is_ranged() && what != ItemType::Thrown => Hands::Aims,
            _ => Hands::Free,
        }
    }

    /// How he tries to get on, and how good the ground is for it.
    fn effort(&self, id: AgentId, own: &Stride) -> (Effort, walking::Going) {
        let (agents, body) = (&self.agents, &self.agents.bodies[id]);
        let control = &agents.controls[id];
        let runs =
            if agents.minds[id].flees && !agents.minds[id].steered { walking::FLEES } else { 1.0 };
        let held = self.held(id).and_then(|item| item.of(&self.rules.items));
        let which = held.and_then(|kind| fight::proficiency(kind.what, false));
        let effort = Effort {
            go: keys(control.go),
            walks: control.walks,
            hands: self.busy_hands(id),
            proficiency: which.map_or(0, |which| agents.able[id].proficiencies[which]),
            loads_on_the_way: self.walking.loads_on_the_way,
            hurry: walking::sprint(own.runs_for) * runs * agents.factors[id].speed,
        };
        let way = walking::on_map(body.yaw, walking::wanted(&effort));
        let rise = walking::rise(way, own.normal);
        let steep = walking::slope(rise, own.normal.z, own.floor) * walking::stairs(own.offset);
        let wet = walking::wet(self.water - body.at.z, self.rains);
        (effort, walking::Going { wet, steep })
    }

    /// Metres a second that somebody can go the way that he wants to go: the usual rule for [`crate::Laws`].
    pub(crate) fn speed_on_foot(&self, id: AgentId) -> f32 {
        let (effort, going) = self.effort(id, &self.agents.strides[id]);
        self.speed_with(id, &effort, going, self.agents.gear[id].weight(&self.rules.items))
    }

    /// The same for somebody who tries to get on like this on such ground, and whose things weigh so much.
    fn speed_with(&self, id: AgentId, effort: &Effort, going: walking::Going, weight: f32) -> f32 {
        let able = &self.agents.able[id];
        let held = self.held(id).and_then(|item| item.of(&self.rules.items));
        let weapon = held.map_or(0.0, |kind| {
            walking::in_hand(kind.weight.max(0.0), kind.length.max(0) as f32 / 100.0)
        });
        let load = weight + weapon;
        let full = walking::full_speed(
            able.agility.max(0),
            able.athletics.max(0),
            load,
            self.walking.runs_by_skills,
        );
        walking::speed(effort, going, full).length()
    }

    fn walks(&self, id: AgentId, own: &mut Stride, around: &Around, seconds: f32) -> Onward {
        let (agents, body, doing) = (&self.agents, &self.agents.bodies[id], &self.agents.doing[id]);
        let control = &agents.controls[id];
        let alive = agents.lives[id].status == Status::Alive;
        let extras = agents.extras(id);
        let pushed = self.time < doing.balance;
        let slides = pushed || extras.is_some_and(|own| self.time < own.slides) || !alive;
        let actions = &self.rules.actions;
        let legs = doing.channels[0].action().and_then(|action| actions.get(action));
        // A kick, a fall or something that has hit him: he stands there and listens to nothing.
        let is_held = legs.is_some_and(|action| action.master.priority() > LISTENS)
            || self.is_mounting(id)
            || self.time < own.gets_off;
        let turned = self.turns_on_foot(id, own, pushed || is_held || !alive, seconds);
        let yaw = wrap(body.yaw + turned);
        own.turns = turned / seconds.max(1e-6);
        let hands_rest = doing.channels[1].action().is_none();
        let go = if is_held || slides { Vec2::ZERO } else { keys(control.go) };
        let mut out = Onward { goes: true, foot: body.at, yaw, ..Onward::default() };
        if let Some(lifts) = body.lifts {
            own.runs_for = 0.0;
            let speed = body.speed.xy().extend(lifts);
            (out.speed, out.way) = self.in_the_air(speed, yaw, slides, seconds);
            out.floats = true;
            own.fallen = walking::fallen(own.fallen, out.speed.z, seconds);
        } else {
            let runs = walking::sprints(go, control.walks, hands_rest, false, false);
            own.runs_for = if runs { own.runs_for + seconds } else { 0.0 };
            // Whoever has him under control again falls by himself.
            own.pushed_by = own.pushed_by.filter(|_| pushed);
            own.fallen = walking::fallen(own.fallen, 0.0, seconds);
            let now = match () {
                () if slides => walking::slides(body.speed.xy(), seconds),
                () if is_held => {
                    own.wants = 0.0;
                    Vec2::ZERO
                }
                () => self.speeds_up(id, own, go, &mut out, seconds),
            };
            out.speed = now.extend(0.0);
            out.way = (walking::on_map(yaw, now) * seconds).extend(0.0);
        }
        let (step, shoved) = self.past_others(id, own, out.way.xy(), around);
        out.way = (step + shoved).extend(out.way.z);
        out
    }

    /// How fast somebody is after this time who listens to what he is told.
    fn speeds_up(
        &self,
        id: AgentId,
        own: &mut Stride,
        go: Vec2,
        out: &mut Onward,
        seconds: f32,
    ) -> Vec2 {
        let now = self.agents.bodies[id].speed.xy();
        let asks = self.asks.has(Rule::Speed);
        if go == Vec2::ZERO && now == Vec2::ZERO && !asks {
            own.wants = 0.0;
            return now;
        }
        let able = &self.agents.able[id];
        let weight = self.agents.gear[id].weight(&self.rules.items);
        let mut wanted = Vec2::ZERO;
        if go != Vec2::ZERO || asks {
            let (effort, going) = self.effort(id, own);
            let law = &self.rules.laws.speed;
            out.usual = match law.is_usual() {
                true => self.speed_with(id, &effort, going, weight),
                false => (law.run)(self, id),
            };
            let told = self.agents.told[id].speed.filter(|_| asks);
            // Kilometres an hour.
            let limit = self.agents.minds[id].speed_limit.map_or(f32::MAX, |limit| limit / 3.6);
            let full = told.unwrap_or(out.usual).min(limit).max(0.0);
            let way = walking::wanted(&effort) * walking::ASIDE;
            wanted = way.normalize_or_zero() * full;
        }
        own.wants = wanted.length();
        let most = walking::gains(able.agility.max(0), able.athletics.max(0), weight) * seconds;
        let goes = |now: f32, wanted: f32| match own.normal.z <= TOO_STEEP {
            true if wanted.abs() < now.abs() => wanted,
            _ => now + (wanted - now).clamp(-most, most),
        };
        Vec2::new(goes(now.x, wanted.x), goes(now.y, wanted.y))
    }

    /// How far to the left somebody on foot turns in this time.
    fn turns_on_foot(&self, id: AgentId, own: &mut Stride, is_held: bool, seconds: f32) -> f32 {
        let (agents, body, doing) = (&self.agents, &self.agents.bodies[id], &self.agents.doing[id]);
        let (control, is_player) = (&agents.controls[id], agents.minds[id].steered);
        let most =
            agents.extras(id).and_then(|own| own.turns).map_or(f32::MAX, |most| most * seconds);
        if is_held && !self.online {
            return 0.0;
        }
        if self.online {
            let strikes = match (doing.attack, doing.strikes) {
                (Attack::Readying, Some((way, _))) => Some((way, true)),
                (Attack::Releasing, Some((way, _))) => Some((way, false)),
                _ => None,
            };
            let who = Turner {
                is_other: self.follows && self.player != Some(id),
                is_computer: !is_player,
                floats: body.lifts.is_some(),
                kicks: self.is_kicking(id),
                strikes: strikes
                    .map(|(way, readies)| (matches!(way, Way::Left | Way::Right), readies)),
                is_tight: self.walking.turns_less_online,
                speed: body.speed.xy().length(),
            };
            let (turned, limits) = who.turns(control.look.x - body.yaw, own.limits, seconds);
            own.limits = limits;
            let turned = if is_held && !who.kicks { 0.0 } else { turned.clamp(-most, most) };
            own.turned = own.turned * (1.0 - 4.0 * seconds) + turned;
            return turned;
        }
        let who = Turn {
            is_player,
            sees_as_he: self.sees_as_player && self.player == Some(id),
            is_busy: control.go != Vec2::ZERO
                || doing.attack != Attack::None
                || doing.defence != Defence::None
                || control.attack.is_some()
                || control.parry.is_some()
                || doing.crouches,
            is_held,
        };
        wrap(walking::turned(body.yaw, control.look, &who, seconds) - body.yaw).clamp(-most, most)
    }

    /// Half the width of somebody for others.
    fn wide(&self, id: AgentId, own: &Stride) -> f32 {
        let usual = if self.time < own.gets_off { walking::WIDE[1] } else { self.walking.radius };
        self.agents.extras(id).and_then(|own| own.radius).unwrap_or(usual)
    }

    /// The line in the body of a horse on the map, and its lower and upper end.
    fn trunk_of(&self, horse: AgentId, at: Vec3, yaw: f32) -> ([Vec2; 2], [f32; 2]) {
        let (size, ahead) = (self.size(horse), walking::on_map(yaw, Vec2::Y));
        let ends = horses::LONG.map(|far| at.xy() + ahead * far * size);
        (ends, horses::HIGH.map(|high| at.z + high * size))
    }

    /// The same for somebody on foot, who stands upright.
    fn upright(&self, id: AgentId, at: Vec3) -> [f32; 2] {
        let size = self.size(id);
        walking::HIGH.map(|high| at.z + high * size)
    }

    /// What is left of a step of somebody on foot, and where horses shove him that are where he is.
    fn past_others(&self, id: AgentId, own: &Stride, step: Vec2, around: &Around) -> (Vec2, Vec2) {
        let at = self.agents.bodies[id].at;
        if self.agents.lives[id].status != Status::Alive {
            return (step, Vec2::ZERO);
        }
        let (wide, [low, high]) = (self.wide(id, own), self.upright(id, at));
        let usual = self.walking.radius;
        let plain = self.agents.extras.is_empty();
        let people = around.people.near_with_places(at).filter(|(other, _)| *other != id);
        let people = people.filter_map(|(other, theirs)| {
            let to = (theirs - at).xy();
            let radius = if plain { usual } else { self.wide(other, &Stride::default()) };
            let thick = wide + radius;
            if to.length_squared() > (thick + step.length()).powi(2) {
                return None;
            }
            let [from, until] = self.upright(other, theirs);
            Some((to, near_at(thick, (from - high).max(low - until))))
        });
        let is_free = self.time < own.gets_off;
        let horses = around.horses.near_with_places(at).filter(|_| !is_free);
        let mut shoved = Vec2::ZERO;
        let mut beside: SmallVec<[(Vec2, f32); 8]> = SmallVec::new();
        for (horse, theirs) in horses {
            let body = &self.agents.bodies[horse];
            let (line, [from, until]) = self.trunk_of(horse, theirs, body.yaw);
            let to = nearest(line, at.xy()) - at.xy();
            let thick = wide + horses::THICK[1];
            let near = near_at(thick, (from - high).max(low - until));
            let far = to.length();
            if far < near {
                // One that runs shoves him out of its way, and one that does not half as far.
                let share = if body.speed.y > self.horses.runs_down { 1.0 } else { 0.5 };
                shoved -= to.try_normalize().unwrap_or(Vec2::X) * (near - far) * share;
            }
            beside.push((to, near));
        }
        if step == Vec2::ZERO {
            return (step, shoved);
        }
        beside.extend(people);
        (walking::makes_way(step, beside.iter().copied()), shoved)
    }

    /// Whether somebody does something with a weapon that shoots that an enemy in front of him can keep him from: aiming, and
    /// coming to himself after a blow.
    fn can_be_bumped(&self, id: AgentId) -> [bool; 2] {
        let doing = &self.agents.doing[id];
        let aims = doing.attack == Attack::Readying && doing.strikes.is_none();
        let waits = self.time < doing.recovers;
        if !aims && !waits || self.agents.kinds[id] == Kind::Horse {
            return [false; 2];
        }
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        let shoots = kind.is_some_and(|kind| kind.what.is_ranged());
        [aims && shoots, waits && shoots]
    }

    /// The enemy who runs into somebody like that face to face, or into whom he runs.
    fn bumped_by(
        &self,
        id: AgentId,
        moves: Vec2,
        around: &Around,
        seconds: f32,
    ) -> Option<AgentId> {
        if self.can_be_bumped(id) == [false; 2] {
            return None;
        }
        let agents = &self.agents;
        let (at, ahead) = (agents.bodies[id].at, walking::on_map(agents.bodies[id].yaw, Vec2::Y));
        let near = 2.0 * self.walking.radius;
        let meets = |other: AgentId, theirs: Vec3| {
            let (to, body) = ((theirs - at).xy(), &agents.bodies[other]);
            let way = to.normalize_or_zero();
            let comes = moves - walking::on_map(body.yaw, body.speed.xy()) * seconds;
            comes.dot(way) > (to.length() - near).max(0.0) + 1e-4
                && ahead.dot(way) > 0.0
                && walking::on_map(body.yaw, Vec2::Y).dot(way) < 0.0
                && self.relation(id, other) < 0
        };
        let mut people = around.people.near_with_places(at).filter(|(other, _)| *other != id);
        people.find(|(other, theirs)| meets(*other, *theirs)).map(|(other, _)| other)
    }

    /// Lets somebody lower his weapon whom an enemy has run into. If he has not come to himself yet, one who readies a strike
    /// hurts him a little, and he needs longer.
    fn bumps(&mut self, id: AgentId, by: AgentId) {
        /// Seconds that he needs then.
        const AGAIN: f64 = 0.6;
        let [aims, waits] = self.can_be_bumped(id);
        if aims {
            self.end_hands(id);
            self.begin(id, 1, self.rules.blows.bumped);
        }
        let other = &self.agents.doing[by];
        if !waits || other.attack != Attack::Readying || other.strikes.is_none() {
            return;
        }
        let doing = &mut self.agents.doing[id];
        doing.recovers = self.time + AGAIN;
        let (own, theirs) = (self.agents.bodies[by].at, self.agents.bodies[id].at);
        let from = (own - theirs).with_z(0.0).normalize_or(Vec3::Y);
        self.blows.push(Blow {
            by,
            to: id,
            weapon: self.held(by),
            missile: None,
            horse: None,
            way: Way::Thrust,
            hurts: Hurts::Blunt,
            raw: 1.0,
            damage: 1.0,
            at: theirs + Vec3::Z,
            from,
            along: -from,
            bone: CHEST,
            blocked: false,
            beyond: 1.0,
            met: Defence::None,
            pierces: false,
            how: How::default(),
        });
    }

    /// What a horse is good for, and its rider.
    pub(crate) fn as_horse(&self, id: AgentId) -> Horse {
        let item = self.agents.gear[id].items[8];
        let rider = self.agents.riding[id].rider;
        let riding = rider.map(|rider| self.agents.able[rider].riding.max(0));
        let Some(item) = item else { return Horse { riding, ..Horse::default() } };
        let kinds = &self.rules.items;
        let [speed, maneuver, charge] = item.as_horse(kinds);
        Horse { speed, maneuver, charge, riding }
    }

    /// Metres a second of a horse at full gallop on the ground where it is.
    pub(crate) fn speed_of_horse(&self, id: AgentId) -> f32 {
        let (body, own) = (&self.agents.bodies[id], &self.agents.strides[id]);
        let rider = self.agents.riding[id].rider;
        let factor = self.agents.factors[rider.unwrap_or(id)].horse_speed
            * if rider.is_some() { self.agents.factors[id].horse_speed } else { 1.0 };
        let way = walking::on_map(body.yaw, Vec2::Y);
        let rise = walking::rise(way, own.normal);
        self.as_horse(id).full_speed(factor)
            * horses::weather(self.water - body.at.z, self.rains, self.hour)
            * horses::slope(rise, own.normal.z, own.floor)
    }

    fn gallops(
        &self,
        id: AgentId,
        own: &mut Stride,
        around: &Around,
        seconds: f32,
        charges: &mut Vec<[AgentId; 2]>,
    ) -> Onward {
        let (agents, body) = (&self.agents, &self.agents.bodies[id]);
        let rider = agents.riding[id].rider;
        let horse = self.as_horse(id);
        let control = rider.map_or_else(Control::default, |rider| agents.controls[rider]);
        let is_held = self.is_rearing(id)
            || rider.is_some_and(|rider| self.is_mounting(rider))
            || agents.lives[id].status != Status::Alive;
        let listens = !is_held && self.time >= own.shies;
        let mut out = Onward { goes: true, foot: body.at, ..Onward::default() };
        let mut speed = body.speed.y;
        // It turns to where a program wants it, or as its rider pulls.
        let pulls = match control.heading.filter(|_| listens) {
            Some(yaw) => {
                let (off, goes_on) = (wrap(yaw - body.yaw), own.turns / 5.0);
                let quick = horse.turns(0.0, 1.0, speed, seconds) / 5.0;
                ((off - goes_on) / quick.max(1e-9)).clamp(-1.0, 1.0)
            }
            None if listens => -control.go.x.clamp(-1.0, 1.0),
            None => own.shies_to,
        };
        let couches = rider.is_some_and(|rider| self.is_couching(rider));
        let pulls = pulls * if couches { horses::PULLS_WITH_LANCE } else { 1.0 };
        own.turns = if is_held { 0.0 } else { horse.turns(own.turns, pulls, speed, seconds) };
        out.yaw = wrap(body.yaw + own.turns * seconds);
        if let Some(lifts) = body.lifts {
            let flies = Vec3::new(0.0, speed, lifts);
            (out.speed, out.way) = self.in_the_air(flies, out.yaw, false, seconds);
            out.floats = true;
            own.fallen = walking::fallen(own.fallen, out.speed.z, seconds);
            return out;
        }
        own.fallen = walking::fallen(own.fallen, 0.0, seconds);
        out.usual = (self.rules.laws.speed.run)(self, id);
        let told = agents.told[id].speed.filter(|_| self.asks.has(Rule::Speed));
        let limit =
            agents.minds[rider.unwrap_or(id)].speed_limit.map_or(f32::MAX, |limit| limit / 3.6);
        let top = told.unwrap_or(out.usual).min(limit).max(0.0);
        speed = match (control.heading, rider) {
            _ if is_held => 0.0,
            _ if !listens => horse.goes(speed, 0.0, false, seconds),
            // A player says it with his keys.
            (None, Some(_)) => {
                let go = keys(control.go).y;
                let before = speed;
                let speed = horse.goes(speed, go, own.was_stopped, seconds);
                own.was_stopped = go < 0.0 && (own.was_stopped || before > 0.0);
                speed
            }
            // All others have a speed in mind, and rein it in to get there.
            (heading, _) => {
                let off = heading.map_or(0.0, |yaw| wrap(yaw - body.yaw).abs());
                let wanted = match control.go.y {
                    go if go <= 0.0 => 0.0,
                    go if off > CORNER[0] => {
                        (top * go * (CORNER[1] - CORNER[2] * off).max(0.0)).max(CORNER[3])
                    }
                    go => top * go,
                };
                match speed < wanted {
                    true => horse.goes(speed, 1.0, false, seconds).min(wanted.max(0.0)),
                    false => horse.goes(speed.max(0.0), -1.0, true, seconds).max(wanted),
                }
            }
        };
        speed = horses::holds(speed, top);
        let ahead = walking::on_map(out.yaw, Vec2::Y);
        let mut step = ahead * speed * seconds;
        (speed, step) =
            self.runs_on(id, own, (speed, step, seconds), (ahead, &horse), around, charges);
        own.wants = speed;
        out.speed = Vec3::Y * speed;
        out.way = step.extend(0.0);
        out
    }

    /// What is left of the speed of a horse and of its step, with those into whom it runs.
    fn runs_on(
        &self,
        id: AgentId,
        own: &mut Stride,
        (mut speed, mut step, seconds): (f32, Vec2, f32),
        (ahead, horse): (Vec2, &Horse),
        around: &Around,
        charges: &mut Vec<[AgentId; 2]>,
    ) -> (f32, Vec2) {
        let at = self.agents.bodies[id].at;
        let rider = self.agents.riding[id].rider;
        let (line, [low, high]) = self.trunk_of(id, at, self.agents.bodies[id].yaw);
        let moves = step;
        let into = |to: Vec2, near: f32| {
            let way = to.try_normalize()?;
            let into = moves.dot(way) - (to.length() - near).max(0.0);
            (into > 0.0 && moves.dot(way) > 0.0).then_some((way, into))
        };
        let wide = horses::THICK[1] + self.walking.radius;
        if moves != Vec2::ZERO {
            for (other, theirs) in around.people.within(at, NEAR_HORSE) {
                let to = theirs.xy() - nearest(line, theirs.xy());
                if to.length_squared() > (wide + moves.length()).powi(2) {
                    continue;
                }
                let [from, until] = self.upright(other, theirs);
                let Some((way, into)) = into(to, near_at(wide, (from - high).max(low - until)))
                else {
                    continue;
                };
                // Slowly it only pushes him aside, and both make room.
                if speed <= self.horses.runs_down {
                    step -= way * into * 0.5;
                    continue;
                }
                let doing = &self.agents.doing[other];
                if self.time < doing.balance {
                    continue;
                }
                let is_enemy = rider.is_none_or(|rider| self.relation(rider, other) < 0);
                if is_enemy {
                    charges.push([id, other]);
                }
                let along = ahead.dot(way);
                speed *= 1.0 - horse.loses(is_enemy) * along * along;
            }
        }
        let others = around.horses.near_with_places(at).filter(|(other, _)| *other != id);
        let mut beside: SmallVec<[(Vec2, f32); 8]> = SmallVec::new();
        let (mut shoved, mut presses) = (Vec2::ZERO, Vec2::ZERO);
        for (other, theirs) in others {
            let body = &self.agents.bodies[other];
            let (own, [from, until]) = self.trunk_of(other, theirs, body.yaw);
            let near = near_at(2.0 * horses::THICK[1], (from - high).max(low - until));
            let to = between(line, own);
            // Two that are in the same place go apart along their sides.
            let side = Vec2::new(ahead.y, -ahead.x) * if id < other { 1.0 } else { -1.0 };
            let (far, way) = (to.length(), to.try_normalize().unwrap_or(side));
            let comes = moves - walking::on_map(body.yaw, body.speed.xy()) * seconds;
            if comes.dot(way) > (far - near).max(0.0) + 1e-4 {
                presses += way;
            }
            if far < near {
                shoved -= way * (near - far) * 0.5;
            }
            beside.push((to, near));
        }
        // Two that press on each other both turn away.
        if presses != Vec2::ZERO && self.time >= own.shies {
            own.shies = self.time + f64::from(horses::SHIES);
            own.shies_to = if ahead.perp_dot(presses) > 0.0 { -1.0 } else { 1.0 };
        }
        step = walking::makes_way(step, beside.iter().copied()) + shoved;
        (speed, step)
    }

    /// Lets a horse do to somebody what it does to him whom it runs into.
    fn runs_into(&mut self, horse: AgentId, to: AgentId) {
        let rules = self.rules.clone();
        let raw = (rules.laws.charge.run)(self, horse, to);
        let damage = self.hurts(to, CHEST, (raw, Hurts::Blunt), None);
        let (own, theirs) = (self.agents.bodies[horse].at, self.agents.bodies[to].at);
        let from = (own - theirs).with_z(0.0).normalize_or(Vec3::Y);
        self.blows.push(Blow {
            by: self.agents.riding[horse].rider.unwrap_or(horse),
            to,
            weapon: None,
            missile: None,
            horse: Some(horse),
            way: Way::Thrust,
            hurts: Hurts::Blunt,
            raw,
            damage,
            at: theirs + Vec3::Z,
            from,
            along: -from,
            bone: CHEST,
            blocked: false,
            beyond: damage,
            met: Defence::None,
            pierces: false,
            how: How { charges: true, ..How::default() },
        });
    }

    /// Lets somebody do what belongs to leaving the ground, and to coming down.
    fn comes_down(&mut self, id: AgentId, comes: Comes) {
        let alive = self.agents.lives[id].status == Status::Alive;
        let is_horse = self.agents.kinds[id] == Kind::Horse;
        let leaps = self.rules.leaps;
        let start = self.leap_start(id);
        let action = match comes {
            Comes::Rears => {
                let Some(rears) = self.rules.moves.rears() else { return };
                let start = Start { forced: true, ..start };
                self.agents.doing[id].channels[0].start(&self.rules.actions, rears, &start);
                return;
            }
            Comes::Falls => leaps.floats.filter(|_| !is_horse),
            Comes::Lands { .. } if is_horse => leaps.horse_lands,
            Comes::Lands { speed, .. } => leaps.lands[usize::from(speed > walking::LANDS_HARD)],
        };
        if let Some(action) = action.filter(|_| alive) {
            let legs = &mut self.agents.doing[id].channels[0];
            if matches!(comes, Comes::Lands { .. })
                || legs.action().is_none_or(|own| !leaps.has(Some(own)))
            {
                legs.start(&self.rules.actions, action, &start);
            }
        }
        let Comes::Lands { speed, straight } = comes else { return };
        let own = &mut self.agents.strides[id];
        let by = own.pushed_by.take().unwrap_or(id);
        let raw = walking::lands(speed, own.fallen, straight, is_horse, self.walking.falls);
        own.fallen = 0.0;
        if raw <= 0.0 || !alive {
            return;
        }
        // No armor helps against it.
        let damage = self.hurts_behind(id, LEGS, (raw, Hurts::Blunt), None, 0.0);
        self.blows.push(Blow {
            by,
            to: id,
            weapon: None,
            missile: None,
            horse: None,
            way: Way::Over,
            hurts: Hurts::Blunt,
            raw,
            damage,
            at: self.agents.bodies[id].at,
            from: Vec3::Y,
            along: Vec3::NEG_Z,
            bone: LEGS,
            blocked: false,
            beyond: damage,
            met: Defence::None,
            pierces: false,
            how: How { falls: true, ..How::default() },
        });
    }
}

/// The bones that a horse meets, and somebody who falls.
const CHEST: usize = 8;
const LEGS: usize = 1;
/// A movement of the legs that is more important than this lets nobody go anywhere.
const LISTENS: u32 = 32;
/// On ground whose normal goes up no more than this, slowing down takes no time.
const TOO_STEEP: f32 = 0.4;
/// Whoever rides and is steered by nobody goes slower around a corner: from so many radians on by this much, less so much for
/// each of them, and no slower than that.
const CORNER: [f32; 4] = [0.2, 0.9, 0.6, 1.2];

/// Puts somebody where he has got to, and says what comes of it.
fn gets_to(
    is_horse: bool,
    body: &mut crate::Body,
    own: &mut Stride,
    out: &Onward,
    stand: Option<Footing>,
    seconds: f32,
) -> Option<Comes> {
    (body.yaw, body.look, body.speed) = (out.yaw, out.look, out.speed);
    let Some(stand) = stand else {
        own.offset = walking::settles(own.offset, seconds);
        return None;
    };
    let went = stand.at.distance(out.foot.with_z(stand.at.z));
    let rose = stand.at.z - out.foot.z;
    body.at = stand.at;
    own.offset = walking::settles(own.offset, seconds);
    if out.floats {
        let Some(under) = stand.under else {
            body.lifts = Some(out.speed.z);
            return None;
        };
        (body.lifts, body.speed.z) = (None, 0.0);
        let speed = out.speed.length().min(50.0);
        let straight = -(out.speed.normalize_or(Vec3::NEG_Z).z * under.normal.z);
        return Some(Comes::Lands { speed, straight });
    }
    let fast = out.speed.xy();
    let mut comes = None;
    if is_horse {
        // What has held it up is what it has lost.
        let real = went / seconds.max(1e-6) * fast.y.signum();
        let after = if real.abs() < fast.y.abs() - 1e-2 { real } else { fast.y };
        let (sum, rears) = horses::held_up(own.held_up, fast.y, after, seconds);
        own.held_up = if rears { 0.0 } else { sum };
        body.speed.y = if rears { 0.0 } else { after };
        comes = rears.then_some(Comes::Rears);
    } else if out.way != Vec3::ZERO || fast != Vec2::ZERO {
        body.speed = walking::held_up(fast, went, seconds).extend(0.0);
    }
    if stand.under.is_none() {
        // The ground is gone under him. Nothing is to be seen of it where it is not far below.
        (body.lifts, own.normal) = (Some(0.0), Vec3::Z);
        return stand.is_deep.then_some(Comes::Falls);
    }
    if rose.abs() > walking::STAIR {
        own.offset = (own.offset - rose).clamp(-0.3, 0.3);
    }
    body.speed.z = rose / seconds.max(1e-6);
    comes
}
