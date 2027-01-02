//! Getting on and off horses, and what a lance does under the arm of a rider. The movements and how long they
//! take come from `actions.txt`.

use crate::{
    Actions, Attack, Blow, Defence, Handled, Hurts, Mission, Start, Way,
    agents::{AgentId, Kind},
    contact::first_bone,
    damage,
    fight::How,
    hands::MOST_SEEN,
    itp,
    melee::Comes,
    ride,
    step::{Ground, Squares, those},
    things::EYES,
};
use glam::{Quat, Vec3, Vec3Swizzles};

/// Metres a second below which somebody can get off his horse.
const SLOW: f32 = 2.5;
/// Seconds until a lance hits somebody again.
const AGAIN: f64 = 2.0;
/// Metres to the side at which somebody stands who has got off, if his movement does not say it.
const BESIDE: f32 = 0.5;
/// Metres from the feet of a horse to its back.
const BACK: f32 = 1.2;

/// The movements for that.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mounts {
    gets_on: Option<u16>,
    gets_off: Option<u16>,
    /// The rider with his lance under his arm, with a shield and without one, and when it was held off.
    lances: [Option<u16>; 2],
    held_off: Option<u16>,
}

impl Mounts {
    pub fn new(actions: &Actions) -> Self {
        Self {
            gets_on: actions.find("mount_horse"),
            gets_off: actions.find("dismount_horse"),
            lances: ["lancer_ride_4", "lancer_ride_4_no_shield"].map(|name| actions.find(name)),
            held_off: actions.find("lancer_charge_parried"),
        }
    }
}

impl Mission {
    /// The horse that somebody would get on: the nearest one before him that nobody rides, that he can ride, and
    /// that nothing keeps from him.
    pub fn horse_ahead(&self, ground: &dyn Ground, id: AgentId) -> Option<AgentId> {
        let agents = &self.agents;
        let (at, yaw) = (agents.frame(id).at, agents.bodies[id].look.x);
        let ahead = Quat::from_rotation_z(yaw) * Vec3::Y;
        let way = |horse: AgentId| agents.bodies[horse].at - at;
        let good = |horse: &AgentId| {
            let way = way(*horse);
            self.can_ride(id, *horse)
                && way.length() < self.walking.uses
                && way.normalize_or(ahead).dot(ahead) > 0.0
        };
        let far = |horse: AgentId| way(horse).length();
        let mut near: Vec<AgentId> = agents.iter().filter(good).collect();
        near.sort_by(|a, b| far(*a).total_cmp(&far(*b)).then(a.cmp(b)));
        let back = |horse: AgentId| agents.bodies[horse].at + Vec3::Z * BACK;
        let is_free = |horse: &AgentId| ground.touches(at + Vec3::Z * EYES, back(*horse)).is_none();
        near.into_iter().take(MOST_SEEN).find(is_free)
    }

    /// Whether a horse has no rider, and somebody rides well enough for it.
    fn can_ride(&self, id: AgentId, horse: AgentId) -> bool {
        let agents = &self.agents;
        let kind = agents.gear[horse].items[8].and_then(|item| item.of(&self.rules.items));
        agents.kinds[horse] == Kind::Horse
            && agents.is_alive(horse)
            && agents.riding[horse].rider.is_none()
            && kind.is_none_or(|kind| kind.difficulty <= agents.able[id].riding)
    }

    /// Whether somebody is getting on a horse.
    pub fn mounts(&self, id: AgentId) -> bool {
        let gets_on = self.rules.mounts.gets_on;
        gets_on.is_some() && self.agents.doing[id].channels[0].action() == gets_on
    }

    /// Whether somebody is getting on or off, so that neither he nor his horse does anything else.
    pub(crate) fn is_mounting(&self, id: AgentId) -> bool {
        let Mounts { gets_on, gets_off, .. } = self.rules.mounts;
        let legs = self.agents.doing[id].channels[0].action();
        legs.is_some() && [gets_on, gets_off].contains(&legs)
    }

    /// Gets on the horse that is before him, or off his own.
    pub(crate) fn get_on_or_off(&mut self, id: AgentId, ground: &dyn Ground) {
        if self.is_mounting(id) || self.agents.bodies[id].lifts.is_some() {
            return;
        }
        let Mounts { gets_on, gets_off, .. } = self.rules.mounts;
        let start = Start {
            choice: self.agents.origins[id].dna,
            blend: self.walking.blend,
            forced: true,
            ..Start::default()
        };
        if let Some(horse) = self.agents.riding[id].horse {
            if self.agents.bodies[horse].speed.xy().length() > SLOW {
                return;
            }
            match gets_off {
                Some(off) => {
                    self.agents.doing[id].channels[0].start(&self.rules.actions, off, &start);
                }
                None => self.get_down(id, ground),
            }
            return;
        }
        let Some(horse) = self.horse_ahead(ground, id) else { return };
        self.agents.mount(id, Some(horse));
        self.note(id, Handled::Mounted(horse));
        // Whatever cannot be used from there is put away.
        let held = self.held(id).and_then(|item| item.of(&self.rules.items));
        if held.is_some_and(|kind| kind.has(itp::CANT_USE_ON_HORSEBACK)) {
            self.wield(id, None);
        }
        if let Some(on) = gets_on {
            self.agents.doing[id].channels[0].start(&self.rules.actions, on, &start);
        }
    }

    /// He stands beside his horse from now on: on the side that his movement takes him to, on the other one if
    /// something stands there, or else where the horse is.
    fn get_down(&mut self, id: AgentId, ground: &dyn Ground) {
        let Some(horse) = self.agents.riding[id].horse else { return };
        let off = self.rules.mounts.gets_off.and_then(|action| self.rules.actions.get(action));
        let aside = off.and_then(|action| Some(action.parts.first()?.displace.x));
        let aside = aside.filter(|aside| *aside != 0.0).unwrap_or(-BESIDE);
        let frame = self.agents.frame(horse);
        let sides = [aside, -aside].map(|aside| frame.axes.x_axis * aside);
        let places = sides.map(|way| ground.walk(frame.at, self.walking.radius, way));
        let has_room = |at: &Vec3| at.xy().distance(frame.at.xy()) > aside.abs() * 0.9;
        self.agents.mount(id, None);
        self.agents.bodies[id].at = places.into_iter().find(has_room).unwrap_or(frame.at);
        self.agents.bodies[id].speed = Vec3::ZERO;
        self.note(id, Handled::Dismounted(horse));
    }

    /// Whether somebody is getting off his horse.
    pub(crate) fn gets_off(&self, id: AgentId) -> bool {
        let off = self.rules.mounts.gets_off;
        off.is_some() && self.agents.doing[id].channels[0].action() == off
    }

    /// Lets those stand on the ground who were getting off and have done so by now.
    pub(crate) fn dismount(&mut self, who: &[AgentId], ground: &dyn Ground) {
        let off = self.rules.mounts.gets_off;
        for &id in who {
            let is_done = self.agents.doing[id].channels[0].action() != off;
            if is_done && self.agents.is_alive(id) {
                self.get_down(id, ground);
            }
        }
    }

    /// Whether a rider holds his lance under his arm: at full gallop, as long as he does nothing else with it.
    pub fn is_couching(&self, id: AgentId) -> bool {
        let Some(horse) = self.agents.riding[id].horse else { return false };
        let doing = &self.agents.doing[id];
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        ride::pace(&self.agents.bodies[horse].speed) == 4
            && doing.attack == Attack::None
            && doing.defence == Defence::None
            && doing.channels[1].action().is_none()
            && kind.is_some_and(|kind| kind.has(itp::COUCHABLE))
    }

    /// What the rider does with his body then.
    pub(crate) fn couches(&self, id: AgentId) -> Option<u16> {
        let which = usize::from(self.shield(id).is_none());
        self.rules.mounts.lances[which].filter(|_| self.is_couching(id))
    }

    /// Where the lance of a rider is, from his hand to its end.
    fn lance(&self, id: AgentId) -> Option<[Vec3; 2]> {
        let figure = self.rules.figure.as_ref()?;
        let kind = self.held(id)?;
        let length = kind.of(&self.rules.items)?.length.clamp(0, 1000) as f32 / 100.0;
        let bones = self.bones(figure, id);
        let hand = bones.get(figure.items[1])?;
        Some([Vec3::ZERO, Vec3::Y * length].map(|end| hand.transform_point3(end)))
    }

    /// How far to his right the end of the lance of a rider is who holds it under his arm.
    pub(crate) fn lance_side(&self, id: AgentId) -> Option<f32> {
        let [_, end] = self.is_couching(id).then(|| self.lance(id)).flatten()?;
        let frame = self.agents.frame(id);
        Some((frame.axes.transpose() * (end - frame.at)).x)
    }

    /// Finds whom lances meet under the arms of riders. What they do goes with how fast both come together.
    pub(crate) fn find_lances(&mut self) {
        let rules = self.rules.clone();
        let is_ready = |id: AgentId| {
            self.is_couching(id) && self.time - self.agents.doing[id].charged_at >= AGAIN
        };
        let lances = those(&self.lists.riders, |id| self.agents.there[id] && is_ready(id));
        if lances.is_empty() {
            return;
        }
        /// Metres from a rider to the end of the longest lance, and to those whom he may have passed.
        const FAR: f32 = 8.0;
        let mut squares = Squares::default();
        squares.fill(&self.lists.alive, FAR, |id| self.agents.at(id));
        for by in lances {
            let Some(weapon) = self.held(by) else { continue };
            let frame = self.agents.frame(by);
            let Some(blade) = self.lance(by) else { continue };
            let own_horse = self.agents.riding[by].horse;
            let good = |to: &AgentId| {
                *to != by
                    && Some(*to) != own_horse
                    && self.relation(by, *to) < 0
                    && self.seen(by, *to).at.distance(frame.at) < FAR
            };
            let touched = squares.near(frame.at).filter(good).find_map(|to| {
                let own = rules.body(self.agents.kinds[to])?;
                let (bones, size) = (self.bones_seen(own, by, to), self.size(to));
                let thick = self.fighting.thick;
                let (bone, at, _) = first_bone(blade, thick, &own.capsules, &bones, size)?;
                Some((to, bone, at))
            });
            let Some((to, bone, at)) = touched else { continue };
            self.agents.doing[by].charged_at = self.time;
            let points = (blade[1] - blade[0]).normalize_or(frame.axes.y_axis);
            let meets = self.over_ground(by) - self.over_ground(to);
            let edge = weapon.damage(&rules.items, true);
            let own = (edge.points as f32, &self.skill(by));
            let factors = (self.horses.couched, self.agents.factors[by].damage);
            let raw = damage::couched(&self.fighting, own, points, meets, factors);
            let hurts = if edge.hurts == Hurts::Cut { Hurts::Pierce } else { edge.hurts };
            // Only a shield helps against it.
            let comes = Comes { couched: true, ..self.comes(by, Way::Thrust) };
            let blocked = self.holds(by, to, &comes).is_some();
            let beyond = self.hurts(to, bone, (raw, hurts), Some(weapon));
            let damage = if blocked { 0.0 } else { beyond };
            // Once it has hit somebody, he takes it out from under his arm.
            self.begin(by, 1, rules.mounts.held_off);
            self.blows.push(Blow {
                by,
                to,
                weapon: Some(weapon),
                missile: None,
                horse: None,
                way: Way::Thrust,
                hurts,
                raw,
                damage,
                at,
                from: self.from(by, to),
                along: points,
                bone,
                blocked,
                beyond,
                met: if blocked { Defence::Blocking } else { Defence::None },
                pierces: false,
                how: How { charges: true, off_balance: 1.0, ..How::default() },
            });
        }
    }

    /// The nearest horse that somebody could get, to go there.
    pub(crate) fn horse_near(&self, id: AgentId, far: f32) -> Option<AgentId> {
        let at = self.agents.at(id);
        let way = |horse: AgentId| self.agents.bodies[horse].at.distance(at);
        let near = |horse: &AgentId| self.can_ride(id, *horse) && way(*horse) < far;
        let all = self.agents.iter().filter(near);
        all.min_by(|a, b| way(*a).total_cmp(&way(*b)).then(a.cmp(b)))
    }
}
