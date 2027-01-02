//! Bows, crossbows and what is thrown: how somebody shoots, how a missile flies, and whom it hits.
//!
//! The rules are those of [`crate::aiming`]. This part knows who shoots with what, and whom a missile meets on its way.

use crate::{
    Actions, AgentId, Attack, Blow, CONFIG, Defence, Ground, Handled, Hurts, Item, ItemKind,
    ItemType, Kind, Mission, PropKind, Start, Stride, Struck, ThingId, Way,
    aiming::{self, Aim, Air, Errs, Moment, Shooter, Spread, Throw},
    contact::first_bone,
    damage::{self, Flying},
    fight::{self, How},
    itp, melee, shape,
    step::{Squares, each_hard},
};
use glam::{Affine3A, BVec4A, Quat, Vec2, Vec3, Vec3Swizzles, Vec4};
use openwarband_table::{Origin, Parameter, Parameters, Words, say};

/// Missiles that fly or lie around at once. Beyond that the oldest ones are gone.
const MOST_LYING: usize = 512;
const MOST_FLYING: usize = 1 << 14;
pub(crate) const GRAVITY: f32 = 9.8;

const INI: &str = "module.ini";
const SKILLS: &str = "skills.txt";

pub static SHOOTING: [Parameter; 11] = [
    Parameter::number(
        "shot.friction",
        0.002,
        [0.0, 1.0],
        Origin::File(INI, "air_friction_arrow"),
        || {
            say!(
                "How much the air slows an arrow, by the square of its speed.",
                "空气让箭慢下来多少，按速度的平方算。"
            )
        },
    ),
    Parameter::number(
        "shot.friction_bullet",
        0.002,
        [0.0, 1.0],
        Origin::File(INI, "air_friction_bullet"),
        || say!("The same for a bullet.", "对子弹是多少。"),
    ),
    Parameter::number(
        "shot.speed_power",
        1.9,
        [1.0, 2.0],
        Origin::File(INI, "missile_damage_speed_power"),
        || {
            say!(
                "The power by which the damage of a missile goes with what is left of its speed.",
                "箭矢的伤害按剩下的速度的几次方变。"
            )
        },
    ),
    Parameter::number(
        "shot.penetrates",
        30.0,
        [0.0, 10000.0],
        Origin::File(INI, "shield_penetration_offset"),
        || {
            say!(
                "Points of damage that a missile needs to go through a shield that resists nothing.",
                "盾没有抗性时，多少点伤害能射穿它。"
            )
        },
    ),
    Parameter::number(
        "shot.penetrates_by_shield",
        3.0,
        [0.0, 10000.0],
        Origin::File(INI, "shield_penetration_factor"),
        || say!("What each point of the shield adds to that.", "盾的抗性每一点再加多少。"),
    ),
    Parameter::number(
        "shot.power_draw",
        0.14,
        [0.0, 10.0],
        Origin::File(SKILLS, "skl_power_draw"),
        || {
            say!(
                "The share by which each level of power draw adds to the damage of a bow.",
                "强弓每一级让弓的伤害多几成。"
            )
        },
    ),
    Parameter::number(
        "shot.power_throw",
        0.1,
        [0.0, 10.0],
        Origin::File(SKILLS, "skl_power_throw"),
        || {
            say!(
                "The share by which each level of power throw adds to the damage of what is thrown.",
                "强掷每一级让投掷的伤害多几成。"
            )
        },
    ),
    Parameter::number(
        "shot.lies",
        180.0,
        [0.0, 86400.0],
        Origin::File(CONFIG, "fMissileItemPruneTime"),
        || {
            say!(
                "Seconds for which something that was shot stays where it has hit.",
                "射出去的东西在打中的地方留多少秒。"
            )
        },
    ),
    Parameter::number(
        "shot.as_firearm",
        0.0,
        [0.0, 1.0],
        Origin::File(INI, "use_crossbow_as_firearm"),
        || {
            say!(
                "With 1, crossbows and firearms go astray by other numbers, and a crossbow is loaded on the way.",
                "写 1 时，弩和枪按另一组数散布，弩可以边走边装。"
            )
        },
    ),
    Parameter::number(
        "shot.loads_in_parts",
        0.0,
        [0.0, 1.0],
        Origin::File(INI, "use_phased_reload"),
        || {
            say!(
                "With 1, whoever plays alone and was kept from loading a firearm goes on where he was.",
                "写 1 时，单人游戏里装枪被打断以后，从断的地方接着装。"
            )
        },
    ),
    Parameter::number(
        "shot.pistol_at_once",
        0.0,
        [0.0, 1.0],
        Origin::File(INI, "shorter_pistol_aiming"),
        || {
            say!(
                "With 1, a pistol shoots as soon after it was raised as a crossbow.",
                "写 1 时，手枪举起来以后和弩一样很快就能开火。"
            )
        },
    ),
];

/// [`SHOOTING`] at present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shooting {
    pub friction: f32,
    pub friction_bullet: f32,
    pub lies: f32,
    pub speed_power: f32,
    pub penetrates: f32,
    pub penetrates_by_shield: f32,
    pub power_draw: f32,
    pub power_throw: f32,
    pub as_firearm: bool,
    pub loads_in_parts: bool,
    pub pistol_at_once: bool,
}

impl Shooting {
    pub fn of(parameters: &Parameters) -> Self {
        let number = |name| parameters.value(name) as f32;
        Self {
            friction: number("shot.friction"),
            friction_bullet: number("shot.friction_bullet"),
            lies: number("shot.lies"),
            speed_power: number("shot.speed_power"),
            penetrates: number("shot.penetrates"),
            penetrates_by_shield: number("shot.penetrates_by_shield"),
            power_draw: number("shot.power_draw"),
            power_throw: number("shot.power_throw"),
            as_firearm: parameters.is_on("shot.as_firearm"),
            loads_in_parts: parameters.is_on("shot.loads_in_parts"),
            pistol_at_once: parameters.is_on("shot.pistol_at_once"),
        }
    }
}

impl Default for Shooting {
    fn default() -> Self {
        Self::of(&Parameters::of(&SHOOTING))
    }
}

/// The movements of a weapon that shoots, or that is thrown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shot {
    pub ready: Option<u16>,
    pub release: Option<u16>,
}

/// By the number of [`shot`].
const NAMES: [&str; 9] = [
    "bow",
    "bow_mounted",
    "crossbow",
    "javelin",
    "throwing_knife",
    "throwing_axe",
    "stone",
    "pistol",
    "musket",
];

pub(crate) fn shots(actions: &Actions) -> [Shot; NAMES.len()] {
    NAMES.map(|name| {
        let find = |start: &str| actions.find(&format!("{start}_{name}"));
        Shot { ready: find("ready"), release: find("release") }
    })
}

/// The movements with which weapons are loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Loads {
    /// On foot, and on a horse.
    crossbow: [Option<u16>; 2],
    /// By `itcf_reload_mask`, and then from the beginning and with what is left to do.
    pistol: [Option<u16>; 3],
    musket: [Option<u16>; 4],
}

impl Loads {
    pub fn new(actions: &Actions) -> Self {
        let find = |name: &str| actions.find(&format!("reload_{name}"));
        Self {
            crossbow: ["crossbow", "crossbow_horseback"].map(find),
            pistol: ["pistol", "pistol", "pistol_half"].map(find),
            musket: ["musket", "musket_full", "musket_two_third", "musket_one_third"].map(find),
        }
    }

    fn has(&self, action: Option<u16>) -> bool {
        let mut all = self.crossbow.iter().chain(&self.pistol).chain(&self.musket);
        action.is_some() && all.any(|own| *own == action)
    }

    /// How much of a firearm is loaded once this movement has got so far. Whoever goes on later does not have to do that again.
    fn part(&self, action: Option<u16>, progress: f32, before: u8) -> u8 {
        let [_, full, two_third, _] = self.musket;
        let now = match action {
            None => 0,
            own if own == full && progress > 0.8 => 2,
            own if own == full && progress > 0.33 => 1,
            own if own == two_third && progress > 0.7 => 2,
            own if own == self.pistol[1] && progress > 0.5 => 1,
            _ => 0,
        };
        before.max(now)
    }
}

/// Which of the movements belong to a weapon: `itcf_shoot_mask` in `header_items.py`.
pub(crate) fn shot(kind: &ItemKind, rides: bool) -> Option<usize> {
    Some(match kind.capabilities >> 12 & 0xff {
        0x01 if rides => 1,
        0x01 => 0,
        0x04 => 2,
        0x02 | 0x40 => 3,
        0x20 => 4,
        0x30 => 5,
        0x10 => 6,
        0x70 => 7,
        0x80 => 8,
        _ => return None,
    })
}

/// Metres from a metre above the feet of somebody, or of a horse, within which all of him is.
const BODY: f32 = 2.0;
/// Metres that the tip goes into the scene, and into a prop.
const STICKS: [f32; 2] = [0.02, 0.12];
/// Metres a second by `item_kinds1.txt` that anything flies at most.
const MOST_SPEED: i32 = 2000;

/// Metres around something that flies which hit, and the bone that carries a shield.
const THICK: f32 = 0.01;
const ARM: usize = 12;

/// Where a shield is that somebody has on him and not in his hand, by `itcf_carry_`: the bone, the place on it, and how it
/// is turned there.
fn carried_at(place: u64) -> Option<(usize, Vec3, Quat)> {
    let (bone, at, aside, up) = match place {
        0x12 => (8, Vec3::new(-0.19, 0.04, -0.18), 3.299, 1.1),
        0x13 => (8, Vec3::new(-0.22, -0.06, -0.20), 3.138, 1.1),
        0x14 => (0, Vec3::new(0.18, -0.10, -0.10), 2.199, 0.0),
        0x18 => (8, Vec3::new(-0.06, 0.18, -0.20), -3.299, 1.571),
        _ => return None,
    };
    Some((bone, at, Quat::from_rotation_y(aside) * Quat::from_rotation_z(up)))
}

/// Seconds for which something that flies meets others where the one who shot it has seen them.
const FRESH: f64 = 0.4;

/// Something that flies, or that has hit the ground and lies there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Missile {
    /// Counted from the beginning of the mission.
    pub number: u32,
    pub by: AgentId,
    pub weapon: Item,
    /// The arrow, the bolt, or the thrown weapon itself.
    pub item: Item,
    pub at: Vec3,
    /// Metres a second.
    pub flies: Vec3,
    /// How fast it was at first, and the points that it has carried along since.
    pub launched: f32,
    pub damage: f32,
    pub born: f64,
    pub lies: bool,
    /// Where it was let go, and how fast.
    pub begins: [Vec3; 2],
    /// The last point of its way that it has passed, how fast it was there, and which one that is: [`aiming::POINT`].
    course: [Vec3; 2],
    passed: u32,
    /// It has gone under water.
    pub dived: bool,
    /// Through how many people it still goes on, and the last ones that it has gone through.
    pub pierces: u32,
    pub(crate) met: [Option<AgentId>; 4],
    /// When it is taken away, once it lies there.
    pub ends: Option<f64>,
    /// The prop that it has hit.
    pub on: Option<ThingId>,
}

/// Something that was shot, at the moment that it meets somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub by: AgentId,
    pub weapon: Item,
    /// The arrow, the bolt, or the thrown weapon itself.
    pub item: Item,
    /// The points that it has carried along.
    pub points: f32,
    /// How fast both meet, as a share of how fast it was at first.
    pub speed: f32,
    /// What is left of it: 1 at first, and less once it has gone through something.
    pub left: f32,
}

/// Centimetres of what flies if it has no length of its own.
const LONG: i32 = 80;

impl Missile {
    /// How the air slows it, and how strongly it falls.
    fn air(&self, kinds: &[ItemKind], rules: &Shooting) -> Air {
        let kind = self.item.of(kinds);
        let has = |flag: u64| kind.is_some_and(|kind| kind.has(flag));
        let is_bullet = kind.is_some_and(|kind| kind.what == ItemType::Bullets);
        let friction = if is_bullet { rules.friction_bullet } else { rules.friction };
        Air {
            friction: if has(itp::IGNORE_FRICTION) { 0.0 } else { friction },
            gravity: if has(itp::IGNORE_GRAVITY) { 0.0 } else { GRAVITY },
        }
    }

    /// Where it is this long after it was let go. Between two points it goes straight. Nothing behind the last one.
    fn goes_on(&mut self, air: &Air, seconds: f32) -> Option<Vec3> {
        let mut next = aiming::flies_on(self.course, air);
        while seconds >= (self.passed + 1) as f32 * aiming::POINT {
            (self.course, self.passed) = (next, self.passed + 1);
            next = aiming::flies_on(self.course, air);
        }
        self.flies = self.course[1];
        let part = (seconds - self.passed as f32 * aiming::POINT) / aiming::POINT;
        let at = self.course[0].lerp(next[0], part.clamp(0.0, 1.0));
        (self.passed < aiming::POINTS && at.is_finite()).then_some(at)
    }

    /// How far it reaches ahead of where it is, in metres.
    fn long(&self, kinds: &[ItemKind]) -> f32 {
        self.item.of(kinds).map_or(LONG, |kind| kind.length.max(0)) as f32 / 100.0
    }

    /// Whether nothing of it is left where it hits: what comes from a firearm, and stones.
    fn is_gone_at_once(&self, kinds: &[ItemKind]) -> bool {
        let shoots = self.weapon.of(kinds).map(|kind| kind.capabilities >> 12 & 0xff);
        matches!(shoots, Some(0x70 | 0x80 | 0x10))
    }
}

/// The points that a shot carries along: those of a bow and of its arrow together, or those of what was thrown.
fn carries(kinds: &[ItemKind], weapon: Item, item: Item) -> f32 {
    let adds = weapon
        .of(kinds)
        .is_some_and(|kind| matches!(kind.what, ItemType::Bow | ItemType::Crossbow));
    let more = if adds { item.damage(kinds, true).points } else { 0 };
    (weapon.damage(kinds, true).points + more) as f32
}

/// What a shot does without armor: the usual rule for [`crate::Laws`]. It hurts as the weapon says.
pub(crate) fn hardness(mission: &Mission, flight: &Flight) -> (f32, Hurts) {
    let (rules, able) = (&mission.shooting, &mission.agents.able[flight.by]);
    let Some(own) = flight.weapon.of(&mission.rules.items) else { return (0.0, Hurts::Cut) };
    let which = fight::proficiency(own.what, false);
    let flying = Flying {
        what: own.what,
        points: flight.points,
        speed: flight.speed,
        left: flight.left,
        factor: mission.agents.factors[flight.by].ranged_damage,
        strength: able.strength,
        proficiency: which.map_or(0, |which| able.proficiencies[which]).max(0),
        power: if own.what == ItemType::Bow { able.power_draw } else { able.power_throw }.max(0),
        difficulty: flight.weapon.difficulty(&mission.rules.items),
        rides: mission.agents.riding[flight.by].horse.map(|_| able.horse_archery.max(0)),
        rain: mission.rains,
    };
    let powers = [rules.speed_power, rules.power_draw, rules.power_throw];
    (damage::shot(&mission.fighting, &flying, powers), own.thrust.hurts)
}

impl Mission {
    /// The place of what the weapon in his hand shoots: arrows for a bow, or the thrown weapon itself.
    pub fn ammo_for(&self, id: AgentId) -> Option<usize> {
        let kinds = &self.rules.items;
        let gear = &self.agents.gear[id];
        let held = usize::from(gear.held[0]?);
        let wanted = match gear.items.get(held)?.as_ref()?.of(kinds)?.what {
            ItemType::Bow => ItemType::Arrows,
            ItemType::Crossbow => ItemType::Bolts,
            ItemType::Pistol | ItemType::Musket => ItemType::Bullets,
            ItemType::Thrown => return gear.items[held].filter(|item| item.ammo > 0).map(|_| held),
            _ => return None,
        };
        let good = |item: &Item| item.ammo > 0 && item.of(kinds).is_some_and(|k| k.what == wanted);
        gear.items[..crate::WEAPON_SLOTS].iter().position(|item| item.as_ref().is_some_and(good))
    }

    /// Metres a second of what he shoots, if he stands still.
    pub(crate) fn shot_speed(&self, id: AgentId) -> f32 {
        let (kinds, able) = (&self.rules.items, &self.agents.able[id]);
        let Some((item, kind)) = self.held(id).and_then(|item| Some((item, item.of(kinds)?)))
        else {
            return 0.0;
        };
        aiming::launches(&Throw {
            what: kind.what,
            shoots: kind.missile_speed.clamp(1, MOST_SPEED),
            difficulty: item.difficulty(kinds),
            power_draw: able.power_draw.max(0),
            power_throw: able.power_throw.max(0),
            rides: self.agents.riding[id].horse.map(|_| able.horse_archery.max(0)),
            rains: self.rains,
        })
    }

    /// Where a shot of somebody begins: right before his head.
    fn muzzle(&self, id: AgentId) -> Vec3 {
        let bones = self.rules.figure.as_ref().map(|figure| self.bones(figure, id));
        let head = bones.as_ref().and_then(|bones| bones.get(damage::HEAD));
        let (at, front) = match head {
            Some(bone) => {
                // Its Y is up, and its Z ahead.
                let front = Vec3::from(bone.matrix3.z_axis).normalize_or(Vec3::Y);
                (bone.translation.into(), front)
            }
            None => (self.eyes_of(id), self.agents.frame(id).axes.y_axis),
        };
        at + front * aiming::BEFORE_HEAD * self.size(id)
    }

    /// Where somebody aims: his body turns to the side, and only his look goes up and down.
    fn aims_at(&self, id: AgentId) -> Vec3 {
        let yaw = self.agents.frame(id).yaw() + self.agents.doing[id].twist;
        let up = self.agents.bodies[id].look.y;
        Quat::from_rotation_z(yaw) * Quat::from_rotation_x(up) * Vec3::Y
    }

    /// By how much somebody errs in where he aims whom no player steers.
    fn errs(&self, id: AgentId, kind: &ItemKind) -> f32 {
        let target = self.agents.minds[id].behavior_target;
        let Some(other) = target.filter(|other| self.agents.is_alive(*other)) else { return 0.0 };
        let which = fight::proficiency(kind.what, false);
        aiming::errs(&Errs {
            proficiency: which.map_or(0, |which| self.agents.able[id].proficiencies[which]).max(0),
            ease: self.ease,
            to: self.agents.at(other) - self.agents.at(id),
            moves: self.over_ground(other) - self.over_ground(id),
            fog: self.fog,
            hour: self.hour,
        })
    }

    /// How well somebody aims with what he holds, whatever he does just now.
    fn aim_with(&self, id: AgentId, item: Item, kind: &ItemKind) -> Aim {
        let (kinds, able) = (&self.rules.items, &self.agents.able[id]);
        let which = fight::proficiency(kind.what, false);
        let who = match self.player.filter(|_| !self.online) {
            Some(player) if player == id => Shooter::Alone,
            Some(player) if self.relation(id, player) < 0 => {
                Shooter::AgainstHim { ease: self.ease }
            }
            _ => Shooter::Anybody,
        };
        Aim {
            what: kind.what,
            damage: item.damage(kinds, true).points,
            difficulty: item.difficulty(kinds),
            accuracy: kind.accuracy(),
            quick: self.handling(id, item),
            proficiency: which.map_or(0, |which| able.proficiencies[which]).max(0),
            power: if kind.what == ItemType::Bow { able.power_draw } else { able.power_throw }
                .max(0),
            riding: able.riding.max(0),
            horse_archery: able.horse_archery.max(0),
            rides: self.agents.riding[id].horse.is_some(),
            steady: self.agents.factors[id].accuracy.max(0.0),
            as_firearm: self.shooting.as_firearm,
            by_weapon: aiming::by_weapon(kind.what, self.shooting.as_firearm, who),
        }
    }

    /// How far the shots of somebody can go astray after this time. Nobody is steady at once who raises his weapon.
    pub(crate) fn strays(&self, id: AgentId, own: &Stride, seconds: f32) -> f32 {
        let doing = &self.agents.doing[id];
        let raises = matches!(doing.attack, Attack::Readying | Attack::Reloading);
        if !raises && own.strays == 0.0 {
            return 0.0;
        }
        let held = self.held(id).filter(|_| raises && doing.strikes.is_none());
        let held = held.and_then(|item| Some((item, item.of(&self.rules.items)?)));
        let now = Spread { strays: own.strays, sways: 0.0 };
        let Some((item, kind)) = held.filter(|(_, kind)| kind.what.is_ranged()) else {
            let left = now.goes_to(Spread::default(), false, seconds).strays;
            return if left < 1e-5 { 0.0 } else { left };
        };
        let carrier = &self.agents.bodies[self.agents.carrier(id)];
        let moment = Moment {
            since: (self.time - doing.chosen_at) as f32,
            speed: carrier.speed.xy().length(),
            floats: carrier.lifts.is_some(),
            turned: own.turned,
            is_empty: item.is_empty,
            noise: [0.0; 2],
        };
        now.goes_to(aiming::spread(&self.aim_with(id, item, kind), &moment), true, seconds).strays
    }

    /// Lets go what he has drawn or holds, and takes one from his ammunition.
    pub(crate) fn launch(&mut self, id: AgentId) {
        let (Some(weapon), Some(place)) = (self.held(id), self.ammo_for(id)) else { return };
        let rules = self.rules.clone();
        let Some(kind) = weapon.of(&rules.items) else { return };
        // Where he aims and from where comes before the weapon leaves his hand.
        let (from, speed) = (self.muzzle(id), self.shot_speed(id));
        let errs = if self.agents.minds[id].steered { 0.0 } else { self.errs(id, kind) };
        let (mut way, strays) = (self.aims_at(id), self.agents.strides[id].strays);
        let mut chance = self.chance(id);
        let draw = &mut || chance.draw();
        if errs > 0.0 {
            way = aiming::wrong(way, errs, draw);
        }
        let way = aiming::strays(way, strays, draw);
        self.keep_chance(id, chance);
        let Some(own) = self.agents.gear[id].items[place].as_mut() else { return };
        let missile = *own;
        own.ammo -= 1;
        if own.ammo <= 0 && missile.kind == weapon.kind {
            let gear = &mut self.agents.gear[id];
            gear.items[place] = None;
            gear.held[0] = None;
        }
        let is_gone =
            |kind: &ItemKind| kind.what == ItemType::Thrown && kind.has(itp::REMOVE_ON_USE);
        if missile.of(&rules.items).is_some_and(is_gone) {
            self.note(id, Handled::Spent(missile));
        }
        // It flies only once, however often he goes through it. One without room is not there.
        if self.replays {
            return;
        }
        let flies = aiming::begins(way, speed, self.over_ground(id));
        let _ = self.add_missile(id, from, flies, weapon, missile);
    }

    /// Lets something fly that somebody has shot. The error says why there is no room for it.
    pub fn add_missile(
        &mut self,
        by: AgentId,
        at: Vec3,
        flies: Vec3,
        weapon: Item,
        item: Item,
    ) -> Result<(), Words> {
        let flying = self.missiles.iter().filter(|missile| !missile.lies).count();
        // Those that a script has taken away again are still told to the others.
        if flying.max(self.shots.len()) >= MOST_FLYING {
            return Err(say!(
                "{MOST_FLYING} missiles are flying, and there is no room for more",
                "已有 {MOST_FLYING} 支箭在飞，放不下更多"
            ));
        }
        let missile = Missile {
            number: self.shot_count,
            by,
            weapon,
            item,
            at,
            flies,
            launched: flies.length(),
            damage: carries(&self.rules.items, weapon, item),
            born: self.time,
            lies: false,
            begins: [at, flies],
            course: [at, flies],
            passed: 0,
            dived: false,
            pierces: self.agents.extras(by).map_or(0, |own| own.pierces),
            met: [None; 4],
            ends: None,
            on: None,
        };
        self.shot_count = self.shot_count.wrapping_add(1);
        self.missiles.push(missile);
        self.shots.push(missile);
        Ok(())
    }

    /// What was shot since the last call, as it left the weapon.
    pub fn take_shots(&mut self) -> Vec<Missile> {
        std::mem::take(&mut self.shots)
    }

    /// What has gone under water since the last call, where it did. It flies on.
    pub fn take_dives(&mut self) -> Vec<Missile> {
        std::mem::take(&mut self.dives)
    }

    /// What has come to lie on something since the last call.
    pub fn take_lands(&mut self) -> Vec<Missile> {
        std::mem::take(&mut self.lands)
    }

    /// The point of this number on the way of something that flies, if nothing is in its way.
    pub fn path_point(&self, missile: &Missile, point: usize) -> Vec3 {
        let air = missile.air(&self.rules.items, &self.shooting);
        let points = 0..point.min(aiming::POINTS as usize);
        points.fold(missile.begins, |own, _| aiming::flies_on(own, &air))[0]
    }

    /// Something that flies, by its number.
    pub fn missile(&self, number: i64) -> Option<&Missile> {
        self.missiles.iter().find(|own| i64::from(own.number) == number && !own.lies)
    }

    /// Lets all missiles fly on, and finds what they hit.
    pub(crate) fn fly(&mut self, ground: &dyn Ground, seconds: f32) {
        if self.missiles.iter().all(|missile| missile.lies && missile.ends.is_none()) {
            return;
        }
        let rules = self.rules.clone();
        let mut missiles = std::mem::take(&mut self.missiles);
        let fastest = missiles.iter().map(|missile| missile.flies.length()).fold(0.0, f32::max);
        let longest = missiles.iter().map(|missile| missile.long(&rules.items)).fold(0.0, f32::max);
        let late = if self.has_late() { fight::LATE } else { 0.0 };
        // From the middle of its way.
        let squares = self.gather(((fastest * seconds + longest) / 2.0 + BODY + late).min(200.0));
        let (mut blows, mut struck, mut dives) = (vec![], vec![], vec![]);
        let (mut lands, mut tos) = (vec![], vec![]);
        let (now, water) = (self.time, self.water);
        missiles.retain_mut(|missile| {
            if missile.lies {
                return missile.ends.is_none_or(|ends| now < ends);
            }
            let air = missile.air(&rules.items, &self.shooting);
            let to = missile.goes_on(&air, (now - missile.born) as f32);
            tos.extend(to);
            to.is_some()
        });
        // It reaches farther ahead than it flies.
        let flying = missiles.iter().filter(|missile| !missile.lies).zip(&tos);
        let flying = flying.map(|(own, to)| {
            let ahead = (*to - own.at).try_normalize().unwrap_or(own.flies.normalize_or_zero());
            (own, *to, *to + ahead * own.long(&rules.items))
        });
        let flying: Vec<(&Missile, Vec3, Vec3)> = flying.collect();
        let lines: Vec<[Vec3; 2]> = flying.iter().map(|(own, _, end)| [own.at, *end]).collect();
        let walls = ground.touch_all(&lines);
        let ways: Vec<_> = flying
            .into_iter()
            .zip(walls)
            .map(|((own, to, end), wall)| (own, (wall.map_or(end, |wall| wall.at), to, wall)))
            .collect();
        let met = each_hard(&ways, |(missile, (end, ..))| self.touches(missile, *end, &squares));
        let ways: Vec<_> = ways.into_iter().map(|(_, way)| way).collect();
        let mut ways = ways.into_iter().zip(met);
        missiles.retain_mut(|missile| {
            if missile.lies {
                return true;
            }
            let Some(((end, to, wall), met)) = ways.next() else { return true };
            if let Some(None) = met {
                // It ends at somebody whom it does nothing to.
                return false;
            }
            if let Some(blow) = met.flatten() {
                blows.push((blow, *missile));
                if missile.pierces == 0 || blow.blocked {
                    return false;
                }
                missile.pierces -= 1;
                missile.met.rotate_right(1);
                missile.met[0] = Some(blow.to);
                missile.at = to;
                return true;
            }
            // It goes on below the water.
            let goes_to = if wall.is_some() { end } else { to };
            if !missile.dived && missile.at.z > water && goes_to.z <= water {
                let part = (missile.at.z - water) / (missile.at.z - goes_to.z);
                missile.dived = true;
                dives
                    .push(Missile { at: missile.at.lerp(goes_to, part).with_z(water), ..*missile });
            }
            let Some(wall) = wall else {
                missile.at = to;
                return true;
            };
            let (damage, _) = self.hits_with(missile, missile.flies, 1.0);
            let (by, weapon) = (missile.by, Some(missile.weapon));
            struck.push((
                wall.thing,
                Struck { by, weapon, missile: Some(missile.item), damage, at: end },
            ));
            // The tip goes in a little.
            let kind = wall.thing.and_then(|thing| self.things.kind(thing, &rules.props));
            let deep = STICKS[usize::from(wall.thing.is_some())];
            let own = self.agents.extras(missile.by).and_then(|own| own.missiles);
            missile.ends = Some(now + f64::from(own.unwrap_or(self.shooting.lies)));
            (missile.at, missile.lies) = (end + missile.flies.normalize_or_zero() * deep, true);
            missile.on = wall.thing;
            lands.push(*missile);
            !missile.is_gone_at_once(&rules.items) && !kind.is_some_and(PropKind::keeps_nothing)
        });
        let lying = missiles.iter().filter(|missile| missile.lies).count();
        let mut gone = lying.saturating_sub(MOST_LYING);
        missiles.retain(|missile| {
            let goes = missile.lies && gone > 0;
            gone -= usize::from(goes);
            !goes
        });
        (self.missiles, self.lists.people) = (missiles, squares);
        for (blow, missile) in &mut blows {
            let mut hit = (blow.raw, blow.hurts);
            if blow.pierces {
                // What is left of it behind the shield.
                let left = 0.4 + 0.2 * self.draw(blow.to);
                hit = self.hits_with(missile, missile.flies - self.over_ground(blow.to), left);
            }
            let more = self.shield_behind(blow, missile.flies);
            blow.beyond = self.hurts_more(blow.to, blow.bone, hit, blow.weapon, more);
            blow.hold(blow.blocked);
        }
        self.blows.extend(blows.into_iter().map(|(blow, _)| blow));
        self.dives.append(&mut dives);
        self.lands.append(&mut lands);
        for (thing, own) in struck {
            self.meet_prop(thing, own);
        }
    }

    /// What something does that flies at somebody with this velocity, seen from him, and how it hurts.
    fn hits_with(&self, missile: &Missile, meets: Vec3, left: f32) -> (f32, Hurts) {
        let &Missile { by, weapon, item, damage: points, launched, .. } = missile;
        let speed = meets.length() / launched.max(1.0);
        (self.rules.laws.shot.run)(self, &Flight { by, weapon, item, points, speed, left })
    }

    /// The first person whom a missile meets on its way to a place, and what it does to him. To a friend of whoever it
    /// comes from it does nothing, unless that is the player.
    fn touches(&self, missile: &Missile, to: Vec3, squares: &Squares) -> Option<Option<Blow>> {
        let rules = &self.rules;
        let (from, by) = (missile.at, missile.by);
        let (middle, half) = ((from + to) / 2.0, from.distance(to) / 2.0);
        // What has just been shot meets the others where the one who shot has seen them.
        let is_new = self.time - missile.born <= FRESH;
        let where_is = |id: AgentId| {
            if is_new { self.seen(by, id) } else { self.agents.frame(id) }
        };
        let horse = self.agents.riding[by].horse;
        let good = |id: AgentId| {
            id != by
                && Some(id) != horse
                && !missile.met.contains(&Some(id))
                && (!self.online || self.relation(by, id) < 0)
                && (!is_new || (where_is(id).at + Vec3::Z).distance(middle) < half + BODY)
        };
        // Where he is now is known at once. Whoever has shot may have seen him a little beside that.
        let far = half + BODY + if is_new && self.has_late() { fight::LATE } else { 0.0 };
        let around = squares.near_with_places(middle);
        let around = around.filter(|(_, at)| (*at + Vec3::Z).distance_squared(middle) < far * far);
        let hits = around.filter(|(id, _)| good(*id)).filter_map(|(id, _)| {
            let figure = rules.body(self.agents.kinds[id])?;
            if !self.is_near_body(id, where_is(id).at, [from, to], THICK)
                || !self.meets_hull(id, [from, to])
            {
                return None;
            }
            let bones = match is_new {
                true => self.bones_seen(figure, by, id),
                false => self.bones(figure, id),
            };
            // A shield is met before the body behind it.
            if self.meets_shield(id, [from, to], &bones) {
                let arm = bones.get(ARM).map_or(middle, |own| own.translation.into());
                let way = (to - from).normalize_or_zero();
                let at = from + way * (arm - from).dot(way).clamp(0.0, from.distance(to));
                return Some((from.distance(at), id, ARM, at, true));
            }
            let size = self.size(id);
            let (bone, at, inside) = first_bone([from, to], THICK, &figure.capsules, &bones, size)?;
            // Where it goes in, and not where it is deepest.
            let at = at - (to - from).normalize_or_zero() * inside.min(from.distance(at));
            Some((from.distance(at), id, bone, at, false))
        });
        let (_, to, bone, at, shield) =
            hits.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
        let relation = self.relation(by, to);
        let is_free =
            self.agents.kinds[to] == Kind::Horse && self.agents.riding[to].rider.is_none();
        if relation >= 0 && !is_free && !(relation > 0 && self.player == Some(by)) {
            return Some(None);
        }
        let (raw, hurts) = self.hits_with(missile, missile.flies - self.over_ground(to), 1.0);
        let can = |item: Item| {
            item.of(&rules.items).is_some_and(|kind| kind.has(itp::CAN_PENETRATE_SHIELD))
        };
        let pierces = shield && (can(missile.item) || can(missile.weapon));
        let blow = Blow {
            by,
            to,
            weapon: Some(missile.weapon),
            missile: Some(missile.item),
            horse: None,
            way: Way::Thrust,
            hurts,
            raw,
            // What it costs him is counted once all of them have flown.
            damage: 0.0,
            at,
            from: (-missile.flies).with_z(0.0).normalize_or(Vec3::Y),
            along: missile.flies.normalize_or(Vec3::Y),
            bone,
            beyond: 0.0,
            met: if shield { Defence::Blocking } else { Defence::None },
            blocked: shield,
            pierces,
            how: How::default(),
        };
        let goes = pierces && self.goes_through_shield(to, self.against_shield(&blow));
        Some(Some(Blow { blocked: shield && !goes, ..blow }))
    }

    /// Whether the shield in the left hand of somebody is in the way of something that flies there.
    fn meets_shield(&self, id: AgentId, flies: [Vec3; 2], bones: &[Affine3A]) -> bool {
        let Some(kind) = self.shield(id).and_then(|own| own.of(&self.rules.items)) else {
            return false;
        };
        let (Some(body), Some(arm)) = (self.trunk(bones, self.size(id)), bones.get(ARM)) else {
            return false;
        };
        if shape::apart(flies, body.0) >= body.1 + THICK {
            return false;
        }
        let shield = melee::Shield {
            width: kind.length.max(0) as f32 / 100.0,
            height: kind.missile_speed.max(0) as f32 / 100.0,
            skill: self.agents.able[id].shield.max(0),
            raised: self.agents.doing[id].defence == Defence::Blocking,
        };
        let yaw = self.agents.frame(id).yaw() + self.agents.doing[id].twist;
        melee::shield_meets(flies, body, arm, Vec2::new(-yaw.sin(), yaw.cos()), &shield)
    }

    /// The armor that a shield on the back adds against something that flies at its face.
    fn shield_behind(&self, blow: &Blow, flies: Vec3) -> f32 {
        let (gear, kinds) = (&self.agents.gear[blow.to], &self.rules.items);
        let carried = gear.items[..crate::WEAPON_SLOTS].iter().enumerate();
        let mut shields = carried.filter_map(|(place, item)| {
            let (item, kind) = (item.as_ref()?, item.as_ref()?.of(kinds)?);
            let is_held = gear.held[1].map(usize::from) == Some(place);
            (kind.what == ItemType::Shield && !is_held).then_some((item, kind))
        });
        // Of several, only the last one is there to be seen.
        let Some((item, kind)) = shields.next_back() else { return 0.0 };
        let Some((bone, at, turn)) = carried_at(kind.capabilities >> 28 & 0x7f) else { return 0.0 };
        let Some(figure) = &self.rules.figure else { return 0.0 };
        let bones = self.bones(figure, blow.to);
        let Some(bone) = bones.get(bone) else { return 0.0 };
        let (middle, way) = (bone.transform_point3(at), flies.normalize_or_zero());
        let face = bone.transform_vector3(turn * Vec3::Z).normalize_or_zero();
        let past = (middle - blow.at).reject_from(way).length();
        let is_met = way.dot(face) < -0.5 && past < kind.length as f32 / 100.0;
        if is_met { item.armor(kinds, damage::Cover::Body) as f32 + 10.0 } else { 0.0 }
    }

    /// Whether a missile that can go through shields does so with this damage to the one that somebody holds.
    pub fn goes_through_shield(&self, id: AgentId, damage: f32) -> bool {
        let shield = self.shield(id).and_then(|item| item.of(&self.rules.items));
        let armor = shield.map_or(0, |shield| shield.body_armor.max(0)) as f32;
        damage > self.shooting.penetrates + armor * self.shooting.penetrates_by_shield
    }

    /// Whether somebody has something in his hand that shoots, and what he needs for it.
    pub fn can_shoot(&self, id: AgentId) -> bool {
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        kind.is_some_and(|kind| shot(kind, false).is_some()) && self.ammo_for(id).is_some()
    }

    /// How far a weapon has to be raised before it shoots. That of a crossbow or of a musket is at once where it aims.
    pub(crate) fn shoots_from(&self, what: ItemType) -> f32 {
        match what {
            ItemType::Crossbow | ItemType::Musket => 0.2,
            ItemType::Pistol if self.shooting.pistol_at_once => 0.2,
            _ => 0.99,
        }
    }

    /// The movement with which somebody loads what he holds.
    fn loads_with(&self, id: AgentId, item: Item, kind: &ItemKind) -> Option<u16> {
        let loads = &self.rules.blows.loads;
        let part = match self.shooting.loads_in_parts && !self.online {
            true => 1 + usize::from(item.part),
            false => 0,
        };
        match (kind.what, kind.capabilities >> 36 & 0xf) {
            (ItemType::Crossbow, _) => {
                let rides = self.agents.riding[id].horse.is_some();
                loads.crossbow[usize::from(rides)].or(loads.crossbow[0])
            }
            (_, 7) => loads.pistol[part.min(2)].or(loads.pistol[0]),
            (_, 8) => loads.musket[part.min(3)].or(loads.musket[0]),
            (ItemType::Pistol, _) => loads.pistol[0],
            (ItemType::Musket, _) => loads.musket[0],
            _ => None,
        }
    }

    /// Whether whoever goes on foot has to stand still to load this.
    pub(crate) fn loads_standing(&self, kind: &ItemKind) -> bool {
        let is_free = self.shooting.as_firearm || self.walking.loads_on_the_way;
        kind.has(itp::CANT_RELOAD_WHILE_MOVING) || kind.what == ItemType::Crossbow && !is_free
    }

    /// Whether somebody can begin to load what he holds.
    fn can_load(&self, id: AgentId, kind: &ItemKind) -> bool {
        let control = &self.agents.controls[id];
        let steered = self.agents.minds[id].steered;
        // Whoever plays says so, and all others do it by themselves.
        if steered && control.attack.is_none() || control.parry.is_some() {
            return false;
        }
        match self.agents.riding[id].horse {
            Some(horse) => {
                let goes = self.agents.bodies[horse].speed.y > 0.1;
                !kind.has(itp::CANT_RELOAD_ON_HORSEBACK)
                    && !(goes && kind.has(itp::CANT_RELOAD_WHILE_MOVING_MOUNTED))
            }
            None => control.go == Vec2::ZERO || !self.loads_standing(kind),
        }
    }

    /// Whether anything keeps somebody from loading on who is at it.
    fn stops_loading(&self, id: AgentId, kind: &ItemKind) -> bool {
        /// From there on it does not matter any more that he goes.
        const NEARLY: f32 = 0.8;
        let (control, doing) = (&self.agents.controls[id], &self.agents.doing[id]);
        let goes = self.agents.minds[id].steered
            && self.agents.riding[id].horse.is_none()
            && control.go != Vec2::ZERO
            && doing.channels[1].progress < NEARLY;
        control.parry.is_some()
            || self.agents.bodies[id].lifts.is_some()
            || goes && self.loads_standing(kind)
    }

    /// Whether anything keeps somebody from aiming.
    fn stops_aiming(&self, id: AgentId) -> bool {
        self.agents.controls[id].parry.is_some()
            || self.fighting.not_in_the_air && self.agents.bodies[id].lifts.is_some()
    }

    /// Whether anything changes now with the shot of somebody, as [`Self::draw_and_shoot`] lets him go on.
    pub(crate) fn changes_shot(&self, id: AgentId, which: usize, wants: bool) -> bool {
        let Some((item, kind)) =
            self.held(id).and_then(|own| Some((own, own.of(&self.rules.items)?)))
        else {
            return true;
        };
        let shot = &self.rules.blows.shots[which];
        let doing = &self.agents.doing[id];
        let (upper, has) = (&doing.channels[1], self.ammo_for(id).is_some());
        let begins = |action: Option<u16>| upper.would_start(&self.rules.actions, action);
        match doing.attack {
            Attack::Readying => {
                let is_ready = upper.progress >= self.shoots_from(kind.what);
                !has || self.stops_aiming(id) || !wants && is_ready
            }
            Attack::Releasing => {
                upper.action() != shot.release || !doing.has_hit && upper.progress >= LEAVES
            }
            Attack::Reloading => true,
            Attack::None if !has => false,
            Attack::None if item.is_empty => {
                self.can_load(id, kind) && begins(self.loads_with(id, item, kind))
            }
            Attack::None => wants && !self.stops_aiming(id) && begins(shot.ready),
            _ => true,
        }
    }

    /// What somebody does with a weapon that shoots, instead of striking. It is drawn as long as he wants to, and
    /// flies when he lets go.
    pub(crate) fn draw_and_shoot(&mut self, id: AgentId, which: usize) {
        let rules = self.rules.clone();
        let Some((item, kind)) = self.held(id).and_then(|own| Some((own, own.of(&rules.items)?)))
        else {
            self.agents.doing[id].attack = Attack::None;
            return;
        };
        let shot = rules.blows.shots[which];
        let has = self.ammo_for(id).is_some();
        let factors = self.agents.factors[id];
        let wants = self.agents.controls[id].attack.is_some();
        let doing = &self.agents.doing[id];
        let (attack, action, progress) =
            (doing.attack, doing.channels[1].action(), doing.channels[1].progress);
        match attack {
            Attack::Readying if !has || self.stops_aiming(id) => {
                let doing = &mut self.agents.doing[id];
                doing.channels[1].stop();
                doing.attack = Attack::None;
            }
            Attack::Readying if !wants && progress >= self.shoots_from(kind.what) => {
                let released = self.starts_shot(id, shot.release, factors.use_speed);
                let doing = &mut self.agents.doing[id];
                doing.attack = if released { Attack::Releasing } else { Attack::None };
                // What is thrown leaves the hand a little later.
                doing.has_hit = !(released && kind.what == ItemType::Thrown);
                if doing.has_hit {
                    self.launch(id);
                    self.keep_loaded(id, |own| {
                        own.is_empty = kind.what.is_loaded();
                        own.part = 0;
                    });
                }
            }
            Attack::Readying => (),
            Attack::Releasing => {
                let goes_on = action == shot.release;
                if goes_on && !doing.has_hit && progress >= LEAVES {
                    self.agents.doing[id].has_hit = true;
                    self.launch(id);
                }
                if !goes_on {
                    self.agents.doing[id].attack = Attack::None;
                }
            }
            Attack::Reloading => {
                let goes_on = rules.blows.loads.has(action);
                // Nothing else has ended the movement if there is no other one.
                let is_over = action.is_none();
                if !goes_on && !is_over || self.stops_loading(id, kind) {
                    let doing = &mut self.agents.doing[id];
                    if goes_on {
                        doing.channels[1].stop();
                    }
                    doing.attack = Attack::None;
                    return;
                }
                let part = rules.blows.loads.part(action, progress, item.part);
                let is_loaded = is_over || progress >= melee::READY;
                if is_loaded {
                    self.agents.doing[id].attack = Attack::None;
                }
                self.keep_loaded(id, |own| {
                    (own.is_empty, own.part) = (!is_loaded, if is_loaded { 0 } else { part });
                });
            }
            _ if !has => self.agents.doing[id].attack = Attack::None,
            _ if item.is_empty => {
                let loads = self.can_load(id, kind)
                    && self.starts_shot(id, self.loads_with(id, item, kind), factors.reload);
                self.agents.doing[id].attack = if loads { Attack::Reloading } else { Attack::None };
            }
            _ if wants && !self.stops_aiming(id) => {
                if self.starts_shot(id, shot.ready, factors.use_speed) {
                    let now = self.time;
                    let doing = &mut self.agents.doing[id];
                    (doing.attack, doing.direction) = (Attack::Readying, Way::Thrust as i32);
                    (doing.strikes, doing.chosen_at) = (None, now);
                    doing.begun = doing.begun.wrapping_add(1);
                }
            }
            _ => self.agents.doing[id].attack = Attack::None,
        }
    }

    /// Lets his upper body begin one of these movements, this many times as fast as usual.
    fn starts_shot(&mut self, id: AgentId, action: Option<u16>, factor: f32) -> bool {
        let Some(action) = action else { return false };
        let own = self.start(id, action);
        let start = Start { speed: own.speed * factor, ..own };
        self.agents.doing[id].channels[1].start(&self.rules.actions, action, &start)
    }

    /// Each weapon keeps for itself how far it is loaded, also while another one is in his hands.
    fn keep_loaded(&mut self, id: AgentId, change: impl FnOnce(&mut Item)) {
        let gear = &mut self.agents.gear[id];
        let held = gear.held[0].and_then(|place| gear.items.get_mut(usize::from(place))?.as_mut());
        if let Some(item) = held {
            change(item);
        }
    }
}

/// How far the movement is with which something is thrown when it leaves the hand.
const LEAVES: f32 = 0.25;

/// Shots that are worked out side by side, as many as a processor takes at once.
pub(crate) const LANES: usize = 8;

impl Shooting {
    /// The angles above the horizon at which shots have to begin that are so fast, to hit something so far away and so much
    /// higher, and how many seconds they fly. Nothing for one that does not get there.
    pub(crate) fn aims(&self, shots: &[Option<[f32; 3]>; LANES]) -> [Option<(f32, f32)>; LANES] {
        let of = |which: usize| shots.map(|shot| shot.map_or(0.0, |shot| shot[which]));
        let [speed, far, higher] = [0, 1, 2].map(of);
        // It falls by about as much as this on its way, so that the first try is mostly good enough.
        let falls = |n: usize| {
            let slows = 1.0 + self.friction * far[n] * 2.0 / 3.0;
            GRAVITY * far[n] * slows / (2.0 * speed[n] * speed[n]).max(0.1)
        };
        let mut angle: [f32; LANES] =
            std::array::from_fn(|n| f32::atan2(higher[n], far[n].max(0.1)) + falls(n));
        let mut goes_on = shots.map(|shot| shot.is_some());
        let mut out = [None; LANES];
        for _ in 0..6 {
            if !goes_on.contains(&true) {
                break;
            }
            let (x, rise, time) = self.flights(&angle, &speed, &far, &goes_on);
            for n in 0..LANES {
                if !goes_on[n] {
                    continue;
                }
                let off = higher[n] - rise[n];
                let gets_there = x[n] >= far[n];
                if gets_there && off.abs() < 0.1 {
                    out[n] = Some((angle[n], time[n]));
                }
                angle[n] += off.atan2(far[n].max(0.1));
                goes_on[n] = gets_there && out[n].is_none() && angle[n] <= 0.8;
            }
        }
        out
    }

    /// How far away and how high shots are at these angles when they have gone so far, and after how many seconds.
    fn flights(
        &self,
        angle: &[f32; LANES],
        speed: &[f32; LANES],
        far: &[f32; LANES],
        goes_on: &[bool; LANES],
    ) -> ([f32; LANES], [f32; LANES], [f32; LANES]) {
        // Each by itself: a compiler that finds both together asks another function, whose last digit is another one.
        #[inline(never)]
        fn sine(angle: f32) -> f32 {
            angle.sin()
        }
        let begins: [[f32; 2]; LANES] =
            std::array::from_fn(|n| [angle[n].cos() * speed[n], sine(angle[n]) * speed[n]]);
        let four = |all: &dyn Fn(usize) -> f32, half: usize| {
            Vec4::from_array(std::array::from_fn(|n| all(half * 4 + n)))
        };
        let mut both: [Four; LANES / 4] = std::array::from_fn(|half| Four {
            flies: [four(&|n| begins[n][0], half), four(&|n| begins[n][1], half)],
            at: [Vec4::ZERO; 2],
            time: Vec4::ZERO,
            far: four(&|n| far[n], half),
            goes_on: four(&|n| f32::from(u8::from(goes_on[n])), half).cmpgt(Vec4::ZERO),
        });
        let mut goes_on = true;
        while goes_on {
            goes_on = false;
            both.iter_mut().for_each(|four| goes_on |= four.go_on(self.friction));
        }
        let all =
            |which: &dyn Fn(&Four) -> Vec4| std::array::from_fn(|n| which(&both[n / 4])[n % 4]);
        (all(&|own| own.at[0]), all(&|own| own.high_at()), all(&|own| own.time))
    }
}

/// Four shots side by side: how fast they fly ahead and up, where they are, for how many seconds they have flown, how far
/// they have to get, and which of them go on.
struct Four {
    flies: [Vec4; 2],
    at: [Vec4; 2],
    time: Vec4,
    far: Vec4,
    goes_on: BVec4A,
}

impl Four {
    /// Lets them fly on for two points. The air slows both by the same share. The answer is whether any of them has not got there
    /// yet.
    fn go_on(&mut self, friction: f32) -> bool {
        const POINT: f32 = aiming::POINT;
        let Self { flies: [ahead, up], at: [far, high], time, .. } = self;
        let longest = time.cmplt(Vec4::splat(10.0)) & ahead.cmpgt(Vec4::splat(0.1));
        self.goes_on &= far.cmplt(self.far) & longest;
        let falls = Vec4::splat(GRAVITY * POINT);
        let first = *up - falls;
        let left = Vec4::ONE - (*ahead * *ahead + first * first).sqrt() * (friction * POINT);
        let second = first * left - falls;
        let keep = |new: Vec4, old: &mut Vec4| *old = Vec4::select(self.goes_on, new, *old);
        keep(*far + (*ahead + *ahead * left) * POINT, far);
        keep(*high + (first + second) * POINT, high);
        keep(*ahead * left * left, ahead);
        keep(second * left, up);
        keep(*time + 2.0 * POINT, time);
        self.goes_on.any()
    }

    /// How high they were when they had got just so far.
    fn high_at(&self) -> Vec4 {
        let beyond = (self.at[0] - self.far).max(Vec4::ZERO);
        self.at[1] - beyond * self.flies[1] / self.flies[0].max(Vec4::splat(0.1))
    }
}

/// The horizontal distance between two places.
pub(crate) fn flat(a: Vec3, b: Vec3) -> f32 {
    a.xy().distance(b.xy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shots_side_by_side_are_aimed_like_each_of_them_alone() {
        let shooting = Shooting::default();
        let shot = |n: usize| [40.0 + n as f32 * 5.0, 10.0 + n as f32 * 15.0, n as f32 - 3.0];
        let all: [_; LANES] = std::array::from_fn(|n| (n != 2).then(|| shot(n)));
        let together = shooting.aims(&all);
        let alone: [_; LANES] = std::array::from_fn(|n| {
            shooting.aims(&std::array::from_fn(|own| all[own].filter(|_| own == n)))[n]
        });
        assert_eq!(together, alone);
        assert!(together[2].is_none() && together[7].is_some());
        // It gets there: 115 metres away and four metres higher.
        let (angle, time) = together[7].unwrap();
        assert!((0.0..0.8).contains(&angle) && (1.0..4.0).contains(&time), "{angle} {time}");
        // Nothing flies so far.
        let far = std::array::from_fn(|_| Some([20.0, 500.0, 0.0]));
        assert_eq!(shooting.aims(&far), [None; LANES]);
    }
}
