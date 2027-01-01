//! What scripts have changed about single people, and what most people do not have.

use crate::{
    Actions, Attack, Channel, Deform, Mission, Way,
    agents::{AgentId, Agents},
    skeleton::Skeleton,
};
use glam::{Affine3A, Quat, Vec3};
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
};

/// Movements and bones of one person that may have been changed, and those of everybody together.
pub const MOST_CHANGED: usize = 256;
pub const MOST_CHANGED_OF_ALL: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct Extras {
    /// Whether he changes his weapon, goes for enemies, and aims above them when he shoots, all by himself.
    pub switches: bool,
    pub fights: bool,
    pub aims: bool,
    /// How many people one of his strikes meets, and through how many a missile of his goes on.
    pub strikes: u32,
    pub pierces: u32,
    /// His strikes go through parries: 1 for those from above, 2 for all.
    pub crushes: u8,
    /// Seconds for which what he drops and what he has shot lie there.
    pub dropped: Option<f32>,
    pub missiles: Option<f32>,
    /// How fast his movements are, and all that he does.
    pub acts: f32,
    pub time: f32,
    /// How fast he turns at most, in radians a second, and how many metres around his middle belong to him.
    pub turns: Option<f32>,
    pub radius: Option<f32>,
    /// He does nothing with his hands before then.
    pub stunned: f64,
    /// `aisb_`, and until when he keeps to it.
    pub behaves: Option<(i32, f64)>,
    pub visible: bool,
    /// When he is seen again, or not any more.
    pub fades: Option<(bool, f64)>,
    /// Movements that he has in the place of others.
    pub personal: BTreeMap<u16, u16>,
    /// How bones are turned besides, seen from himself: from where, to where, since when and in how many seconds.
    pub bones: BTreeMap<usize, Turn>,
    /// His left hand moves the weapon when he strikes, and not his right one.
    pub left_hits: bool,
    /// His own steps do nothing before then.
    pub slides: f64,
    /// Radians that a rider can turn to his right and to his left, for each kind of movement in the order of
    /// `amf_rider_rot_`, the first one for those without any.
    pub twists: Option<Box<[[f32; 2]; TURNS]>>,
    /// A horse that stays upright on a slope and in a turn.
    pub upright: bool,
    /// The sounds of his feet and of his voice in the place of the usual ones, by their kinds. One below 0 is silence.
    pub steps: [Option<i64>; 5],
    pub voices: [Option<i64>; 8],
    /// The room in which he can be hit, as a script has said: two places in the scene, and metres around the line
    /// between them. Nothing that does not touch it touches him.
    pub hull: Option<([Vec3; 2], f32)>,
    /// What happens to him that no trigger hears of.
    pub unheard: BTreeSet<i64>,
    /// The level of detail that he is always drawn at, or 0.
    pub level: u8,
    /// What scripts do with the meshes of his body and of his things, by `bmm_`.
    pub meshes: BTreeMap<u8, Meshed>,
    /// Whom his present strike has met, and which one of his strikes that is.
    pub(crate) met: (u32, Vec<AgentId>),
}

/// Kinds of movements that a rider turns in different ways for.
pub const TURNS: usize = 12;

/// Meshes that somebody can have, by `bmm_`.
pub const MESHES: u8 = 28;

/// A mesh of somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meshed {
    pub hidden: bool,
    /// It changes its shape, or has done so.
    pub deform: Option<Deform>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub from: Quat,
    pub to: Quat,
    pub begins: f64,
    pub lasts: f32,
}

impl Turn {
    pub fn at(&self, time: f64) -> Quat {
        let gone = ((time - self.begins) as f32 / self.lasts.max(1e-3)).clamp(0.0, 1.0);
        self.from.slerp(self.to, gone)
    }
}

impl Default for Extras {
    fn default() -> Self {
        Self {
            switches: true,
            fights: true,
            aims: true,
            strikes: 1,
            pierces: 0,
            crushes: 0,
            dropped: None,
            missiles: None,
            acts: 1.0,
            time: 1.0,
            turns: None,
            radius: None,
            stunned: 0.0,
            behaves: None,
            visible: true,
            fades: None,
            personal: BTreeMap::new(),
            bones: BTreeMap::new(),
            left_hits: false,
            slides: 0.0,
            twists: None,
            upright: false,
            steps: [None; 5],
            voices: [None; 8],
            hull: None,
            unheard: BTreeSet::new(),
            level: 0,
            meshes: BTreeMap::new(),
            met: (0, vec![]),
        }
    }
}

impl Agents {
    /// What scripts have changed about him, if they have changed anything.
    pub fn extras(&self, id: AgentId) -> Option<&Extras> {
        self.extras.get(&id)
    }

    pub fn extras_mut(&mut self, id: AgentId) -> &mut Extras {
        self.extras.entry(id).or_default()
    }

    /// How many movements and bones scripts have changed for everybody together. It costs one look for each person
    /// who has anything changed.
    pub fn changed(&self) -> (usize, usize) {
        let all = self.extras.values().map(|own| own.personal.len() + own.bones.len()).sum();
        (all, self.extras.len())
    }

    /// How much time passes for him, as a share of that for all.
    pub(crate) fn pace(&self, id: AgentId) -> f32 {
        self.extras(id).map_or(1.0, |own| own.time)
    }

    /// Whether he can be seen at this time.
    pub fn is_seen(&self, id: AgentId, time: f64) -> bool {
        self.extras(id).is_none_or(|own| match own.fades {
            Some((comes, until)) => comes == (time >= until),
            None => own.visible,
        })
    }
}

impl Mission {
    pub(crate) fn is_stunned(&self, id: AgentId) -> bool {
        self.agents.extras(id).is_some_and(|own| self.time < own.stunned)
    }

    /// Whoever is stunned lets go of what he was about to do.
    pub(crate) fn stun(&mut self, id: AgentId) {
        let control = &mut self.agents.controls[id];
        (control.attack, control.parry) = (None, None);
        let doing = &mut self.agents.doing[id];
        if matches!(doing.attack, Attack::Readying | Attack::Reloading) {
            doing.channels[1].stop();
            doing.attack = Attack::None;
        }
    }

    /// Whether a strike goes through a parry because a script says so.
    pub(crate) fn crushes(&self, by: AgentId, way: Way) -> bool {
        match self.agents.extras(by).map_or(0, |own| own.crushes) {
            0 => false,
            1 => way == Way::Over,
            _ => true,
        }
    }

    /// Whom somebody has met already with his present strike.
    pub(crate) fn met(&self, by: AgentId) -> &[AgentId] {
        let begun = self.agents.doing[by].begun;
        self.agents.extras(by).filter(|own| own.met.0 == begun).map_or(&[], |own| &own.met.1)
    }

    /// Notes that a strike has met somebody. It goes on if it may meet more of them.
    pub(crate) fn meets_one(&mut self, by: AgentId, to: AgentId) {
        let begun = self.agents.doing[by].begun;
        let mut is_done = true;
        if let Some(own) = self.agents.extras.get_mut(&by).filter(|own| own.strikes > 1) {
            if own.met.0 != begun {
                own.met = (begun, vec![]);
            }
            own.met.1.push(to);
            is_done = own.met.1.len() >= own.strikes as usize;
        }
        self.agents.doing[by].has_hit = is_done;
    }

    /// Turns the bones of somebody that a script has turned, with all that hangs from them.
    pub fn turn_bones(&self, skeleton: &Skeleton, id: AgentId, places: &mut [Affine3A]) {
        let Some(own) = self.agents.extras(id).filter(|own| !own.bones.is_empty()) else { return };
        for (bone, turn) in &own.bones {
            skeleton.turn(places, *bone, turn.at(self.time));
        }
    }
}

/// Lets a channel that has just begun show the movement that somebody has in the place of the usual one.
pub(crate) fn personal(own: &Extras, channel: &mut Channel, actions: &Actions, choice: u32) {
    if let Some(to) = channel.action().and_then(|action| own.personal.get(&action)) {
        channel.show(actions, *to, choice);
    }
}

impl Mission {
    /// Lets somebody leave the ground and go up or down at this speed until he lands.
    pub fn lift(&mut self, id: AgentId, speed: f32) {
        if speed.is_finite() && self.agents.riding[id].horse.is_none() {
            self.agents.bodies[id].lifts = Some(speed);
        }
    }

    /// Lets time run at another speed, and gets there in so many seconds of the player.
    pub fn slow_down(&mut self, to: f32, seconds: f32) {
        self.slows = Some((to, (to - self.time_speed).abs() / seconds.max(1e-3)));
        if seconds <= 0.0 {
            (self.time_speed, self.slows) = (to, None);
        }
    }

    pub(crate) fn change_speed(&mut self) {
        let Some((to, by)) = self.slows else { return };
        let most = by * crate::STEP;
        self.time_speed += (to - self.time_speed).clamp(-most, most);
        if (self.time_speed - to).abs() < 1e-4 {
            (self.time_speed, self.slows) = (to, None);
        }
    }

    /// Whether a line gets into the room in which somebody can be hit. Without a script, that is wherever his body is.
    pub(crate) fn meets_hull(&self, id: AgentId, line: [Vec3; 2]) -> bool {
        let hull = self.agents.extras(id).and_then(|own| own.hull);
        hull.is_none_or(|(ends, radius)| {
            crate::shape::apart(line, ends) <= radius + self.fighting.thick
        })
    }

    /// The first person whom a line meets, where, and with which bone. Those near it cost as much as they have bones, and it stops
    /// when there is nothing left of `most`. The second answer is what it has cost.
    pub fn first_on(
        &self,
        from: Vec3,
        to: Vec3,
        most: u64,
    ) -> (Option<(AgentId, Vec3, usize)>, u64) {
        /// Metres from the middle of somebody to the end of his longest limb.
        const LARGE: f32 = 3.0;
        let agents = &self.agents;
        let near = |id: &AgentId| {
            let at = agents.frame(*id).at + Vec3::Z;
            let way = to - from;
            let part = ((at - from).dot(way) / way.length_squared().max(1e-6)).clamp(0.0, 1.0);
            agents.is_alive(*id) && (from + way * part).distance(at) < LARGE
        };
        let cost = Cell::new(0);
        let affordable = agents.iter().filter(near).take_while(|_| cost.get() < most);
        let hits = affordable.filter_map(|id| {
            let figure = self.rules.body(agents.kinds[id])?;
            if !self.meets_hull(id, [from, to]) {
                return None;
            }
            cost.set(cost.get() + figure.skeleton.bones() as u64);
            let bones = self.bones(figure, id);
            let (which, at) = crate::shape::touches([from, to], 0.0, &figure.capsules, &bones)?;
            // Where it goes in, and not where it is deepest.
            let back = figure.capsules[which].radius.min(from.distance(at));
            let at = at - (to - from).normalize_or_zero() * back;
            Some((from.distance(at), id, at, figure.capsules[which].bone))
        });
        let nearest = hits.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        (nearest.map(|(_, id, at, bone)| (id, at, bone)), cost.get())
    }
}
