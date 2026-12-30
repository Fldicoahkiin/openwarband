//! The mission of the module that is played: the keys of the player, and where everybody is in a picture.

use crate::{Scene, Walker, World};
use glam::{Affine3A, DVec3, Vec2, Vec3};
use openwarband_mission::{
    AgentId, Attack, Control, Frame, Kind, Mission, Paths, Pose, Rulebook, STEP, WEAPON_SLOTS, Way,
};
use openwarband_script::Stage;
use openwarband_words::{Words, say};
use std::{collections::BTreeSet, sync::Arc};

/// The keys of the original, by the numbers of `header_triggers.py`.
mod key {
    pub const AHEAD: i64 = 0x11;
    pub const BACK: i64 = 0x1f;
    pub const LEFT: i64 = 0x1e;
    pub const RIGHT: i64 = 0x20;
    pub const ATTACK: i64 = 0xe0;
    pub const DEFEND: i64 = 0xe1;
}

/// Counts of the mouse within which it does not say from where to strike.
const STILL: f32 = 4.0;

/// Somebody at one moment: his place in the scene, and each of his bones as seen from there.
#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub place: Affine3A,
    pub bones: Vec<Affine3A>,
}

/// What somebody looks like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Soldier {
    pub agent: AgentId,
    /// The number of his skin in `skins.txt`.
    pub skin: usize,
    pub is_horse: bool,
    /// What he wears, his weapons and his shield, by the names in `item_kinds1.txt`, each with its place among
    /// his things.
    pub items: Vec<(usize, String)>,
}

/// Something that flies or lies around in a mission.
#[derive(Clone, Debug, PartialEq)]
pub struct Flying<'a> {
    /// What it is, by the names in `item_kinds1.txt`.
    pub item: &'a str,
    /// It points along Y.
    pub place: Affine3A,
}

#[derive(Debug, Default)]
pub struct Battle {
    /// What missions need to know about the module. Without it, none can begin.
    pub rules: Option<Arc<Rulebook>>,
    /// The corners of the scene.
    pub bounds: [Vec2; 2],
    /// Where soldiers can walk in it.
    pub paths: Arc<Paths>,
    /// Everybody in the step before, and now. Whoever is not there has none.
    stands: Vec<Option<[Stand; 2]>>,
    poses: Vec<Pose>,
    /// How the mouse has moved lately, to the right and down.
    swipe: Vec2,
    way: Option<Way>,
}

/// People of a mission walk in the scene as everybody else does.
pub(crate) struct Walkable<'a>(pub &'a Scene);

impl openwarband_mission::Ground for Walkable<'_> {
    fn walk(&self, foot: Vec3, radius: f32, way: Vec3) -> Vec3 {
        // Nobody jumps yet, so somebody in the air falls.
        const FALLS: f64 = 0.15;
        let walker = Walker { radius: f64::from(radius), ..Walker::default() };
        let way = way.as_dvec3().with_z(-FALLS);
        self.0.walk(foot.as_dvec3(), &walker, way).foot.as_vec3()
    }

    fn meets(&self, from: Vec3, to: Vec3) -> Option<Vec3> {
        let hit = self.0.ray(from.as_dvec3(), (to - from).as_dvec3())?;
        Some(hit.point.as_vec3())
    }
}

impl Battle {
    /// What the player wants to do, from the keys that are down and from where he looks.
    pub(crate) fn steer(
        &mut self,
        mission: &mut Mission,
        down: &BTreeSet<i64>,
        mouse: Vec2,
        look: Vec2,
    ) {
        self.swipe = self.swipe * 0.8 + mouse;
        let Some(player) = mission.player.filter(|id| mission.agents.is_alive(*id)) else { return };
        if !mission.agents.minds[player].steered {
            return;
        }
        let both = |more: i64, less: i64| {
            f32::from(u8::from(down.contains(&more))) - f32::from(u8::from(down.contains(&less)))
        };
        let go = Vec2::new(both(key::RIGHT, key::LEFT), both(key::AHEAD, key::BACK));
        self.way = match down.contains(&key::ATTACK) {
            // The way is chosen when the button goes down, and stays until it is let go.
            true => self.way.or_else(|| Some(self.strikes(mission, player))),
            false => None,
        };
        let parry = down.contains(&key::DEFEND).then(|| threat(mission, player));
        // On a horse the keys pull it to a side, and he looks wherever he wants to.
        let control = Control { go, look, attack: self.way, parry, ..Control::default() };
        mission.agents.controls[player] = control;
    }

    /// The way that the mouse has gone, if he can strike that way with what he holds.
    fn strikes(&self, mission: &Mission, player: AgentId) -> Way {
        let Vec2 { x, y } = self.swipe;
        let wanted = match () {
            () if x.abs().max(y.abs()) < STILL => Way::Over,
            () if x.abs() > y.abs() && x > 0.0 => Way::Right,
            () if x.abs() > y.abs() => Way::Left,
            () if y < 0.0 => Way::Over,
            () => Way::Thrust,
        };
        let can = mission.ways(player);
        if can.contains(&wanted) { wanted } else { can.first().copied().unwrap_or(wanted) }
    }

    /// Notes where everybody is after a step.
    pub(crate) fn show(&mut self, mission: &Mission) {
        let agents = &mission.agents;
        self.poses.resize_with(agents.len(), Pose::default);
        self.stands.resize_with(agents.len(), || None);
        for (id, pose) in self.poses.iter_mut().enumerate() {
            let figure = mission.rules.body(agents.kinds[id]).filter(|_| agents.there[id]);
            let Some(figure) = figure else {
                self.stands[id] = None;
                continue;
            };
            let doing = &agents.doing[id];
            let look = Vec2::new(doing.twist, agents.bodies[id].look.y);
            let actions = &mission.rules.actions;
            figure.skeleton.pose(actions, &figure.clips, &doing.channels, look, pose);
            let Frame { at, axes } = agents.frame(id);
            // Horses have sizes, in hundredths.
            let horse = agents.gear[id].items[8].filter(|_| agents.kinds[id] == Kind::Horse);
            let size = horse.and_then(|item| item.of(&mission.rules.items)).map(|kind| kind.length);
            let size = size.filter(|size| *size > 0).map_or(1.0, |size| size as f32 / 100.0);
            let now = Stand {
                place: Affine3A::from_mat3_translation(axes * size, at),
                bones: figure.skeleton.places(pose),
            };
            let before = match self.stands[id].take() {
                // Whoever is put elsewhere does not fly there.
                Some([_, was]) if was.place.translation.distance(now.place.translation) < 1.0 => {
                    was
                }
                _ => now.clone(),
            };
            self.stands[id] = Some([before, now]);
        }
    }

    pub(crate) fn end(&mut self) {
        self.stands.clear();
        self.poses.clear();
        self.way = None;
    }
}

/// The way of the strike that comes at somebody from nearest, or a thrust.
fn threat(mission: &Mission, id: AgentId) -> Way {
    let agents = &mission.agents;
    let at = agents.frame(id).at;
    let strikes = |other: &AgentId| {
        let doing = &agents.doing[*other];
        matches!(doing.attack, Attack::Readying | Attack::Releasing)
            && agents.is_alive(*other)
            && mission.relation(*other, id) < 0
    };
    let far = |other: &AgentId| agents.frame(*other).at.distance_squared(at);
    let nearest = agents.iter().filter(strikes).min_by(|a, b| far(a).total_cmp(&far(b)));
    let way = nearest.and_then(|other| agents.doing[other].strikes);
    way.map_or(Way::Thrust, |(way, _)| way)
}

/// Between two affine transforms that are close to each other.
fn between(from: &Affine3A, to: &Affine3A, part: f32) -> Affine3A {
    let mix = |a: glam::Vec3A, b: glam::Vec3A| a.lerp(b, part);
    let (a, b) = (&from.matrix3, &to.matrix3);
    Affine3A {
        matrix3: glam::Mat3A::from_cols(
            mix(a.x_axis, b.x_axis),
            mix(a.y_axis, b.y_axis),
            mix(a.z_axis, b.z_axis),
        ),
        translation: mix(from.translation, to.translation),
    }
}

impl World {
    pub fn mission(&self) -> Option<&Mission> {
        self.module.as_ref()?.machine.mission.as_deref()
    }

    /// The scene of the mission that scripts want to begin, by its name in `scenes.txt`, or what is wrong with
    /// it.
    pub fn mission_wanted(&self) -> Option<Result<String, Words>> {
        let module = self.module.as_ref().filter(|module| module.wants_mission)?;
        let number = module.machine.state.campaign.next.scene;
        let names = &module.machine.data().names.scenes;
        let name = usize::try_from(number).ok().and_then(|number| names.get(number)).cloned();
        Some(name.ok_or_else(|| {
            say!(
                "a script sends the player into scene {number}, which does not exist",
                "脚本让玩家进入 {number} 号场景，没有这个场景"
            )
        }))
    }

    /// What a mission needs to know about the scene that is there.
    pub(crate) fn stage(&self) -> Stage {
        let entry = |(number, (at, yaw)): (&u32, &(DVec3, f64))| {
            (i64::from(*number), Frame::upright(at.as_vec3(), *yaw as f32))
        };
        Stage {
            entries: self.entries.iter().map(entry).collect(),
            bounds: self.battle.bounds,
            paths: self.battle.paths.clone(),
        }
    }

    /// How many bones [`Self::stand`] gives for somebody.
    pub fn bones_of(&self, soldier: &Soldier) -> usize {
        let kind = if soldier.is_horse { Kind::Horse } else { Kind::Human };
        let figure = self.mission().and_then(|mission| mission.rules.body(kind));
        figure.map_or(0, |figure| figure.skeleton.bones())
    }

    /// What everybody in the mission looks like.
    pub fn soldiers(&self) -> Vec<Soldier> {
        let Some(module) = &self.module else { return vec![] };
        let Some(mission) = &module.machine.mission else { return vec![] };
        let (agents, kinds) = (&mission.agents, &mission.rules.items);
        let troops = &module.machine.state.campaign.troops;
        let soldier = |agent: AgentId| {
            let gear = &agents.gear[agent];
            let is_horse = agents.kinds[agent] == Kind::Horse;
            let places = if is_horse { 8..9 } else { 0..WEAPON_SLOTS + 4 };
            let things = gear.items.iter().enumerate().filter(|(place, _)| places.contains(place));
            let items = things.filter_map(|(place, item)| Some((place, item.as_ref()?.of(kinds)?)));
            // Arrows are in no hand, and their quivers are not shown yet.
            let seen = items.filter(|(_, kind)| !kind.what.is_ammo() || kind.what.is_ranged());
            let troop = usize::try_from(agents.origins[agent].troop).ok();
            // The first bits of its flags are the number of its skin.
            let skin =
                troop.and_then(|troop| troops.get(troop)).map_or(0, |troop| troop.flags & 15);
            let items = seen.map(|(place, kind)| (place, kind.id.clone())).collect();
            Soldier { agent, skin: skin as usize, is_horse, items }
        };
        agents.iter().map(soldier).collect()
    }

    /// Where somebody of the mission is, `part` of the way from the step before to this one.
    pub fn stand(&self, agent: AgentId, part: f64) -> Option<Stand> {
        let [before, now] = self.battle.stands.get(agent)?.as_ref()?;
        let part = part as f32;
        let bones = before.bones.iter().zip(&now.bones);
        Some(Stand {
            place: between(&before.place, &now.place, part),
            bones: bones.map(|(a, b)| between(a, b, part)).collect(),
        })
    }

    /// Whether somebody of the mission wears or holds what is at this place among his things.
    pub fn shows(&self, agent: AgentId, place: usize) -> bool {
        let gear = self.mission().and_then(|mission| mission.agents.gear.get(agent));
        gear.is_some_and(|gear| {
            let held = gear.held.iter().flatten().any(|held| usize::from(*held) == place);
            gear.items.get(place).is_some_and(Option::is_some) && (place >= WEAPON_SLOTS || held)
        })
    }

    /// What can fly in the mission: all that anybody has to shoot or to throw, each of them once.
    pub fn missile_items(&self) -> Vec<String> {
        let Some(mission) = self.mission() else { return vec![] };
        let kinds = &mission.rules.items;
        let items = mission.agents.gear.iter().flat_map(|gear| gear.items.iter().flatten());
        let ammo = items.filter_map(|item| item.of(kinds)).filter(|kind| kind.what.is_ammo());
        let names: BTreeSet<String> = ammo.map(|kind| kind.id.clone()).collect();
        names.into_iter().collect()
    }

    /// What flies and lies around in the mission, `part` of the way from the step before to this one.
    pub fn missiles(&self, part: f64) -> impl Iterator<Item = Flying<'_>> {
        let mission = self.mission();
        let missiles = mission.into_iter().flat_map(|m| m.missiles.iter().map(move |own| (m, own)));
        missiles.filter_map(move |(mission, missile)| {
            let item = &missile.item.of(&mission.rules.items)?.id;
            let ahead = missile.flies.try_normalize()?;
            let right = ahead.cross(Vec3::Z).try_normalize().unwrap_or(Vec3::X);
            let axes = glam::Mat3::from_cols(right, ahead, right.cross(ahead));
            let back = if missile.lies { 0.0 } else { (1.0 - part as f32) * STEP };
            let place = Affine3A::from_mat3_translation(axes, missile.at - missile.flies * back);
            Some(Flying { item, place })
        })
    }

    /// The head of the player of the mission.
    pub(crate) fn player(&self) -> Option<DVec3> {
        let mission = self.mission()?;
        let body = &mission.agents.bodies[mission.player?];
        let rides = mission.agents.riding[mission.player?].horse.is_some();
        Some(body.at.as_dvec3() + DVec3::Z * if rides { 2.0 } else { 1.2 })
    }
}

/// Why no mission can begin.
pub(crate) fn no_rules() -> Words {
    say!(
        "the mission cannot begin, because the files of the game are not open",
        "任务开不了：没有打开游戏的文件"
    )
}
