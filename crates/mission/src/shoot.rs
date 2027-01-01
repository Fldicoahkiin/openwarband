//! Bows, crossbows and what is thrown: how somebody shoots, how a missile flies, and whom it hits.
//!
//! A missile has its own speed from `item_kinds1.txt`, falls, and is slowed by the air as `module.ini` says. That
//! the air slows it with the square of its speed, and how far shots go astray, is not known from any source.

use crate::{
    Actions, AgentId, Attack, Blow, CONFIG, Defence, Ground, Handled, Hurts, Item, ItemKind,
    ItemType, Mission, Start, Struck, ThingId, Way,
    fight::{self, soaked},
    itp, shape,
    step::{STEP, Squares},
};
use glam::{Quat, Vec3, Vec3Swizzles};
use openwarband_table::{Origin, Parameter, Parameters, Words, say};

/// Missiles that fly or lie around at once. Beyond that the oldest ones are gone.
const MOST_LYING: usize = 512;
const MOST_FLYING: usize = 1 << 14;
pub(crate) const GRAVITY: f32 = 9.8;
/// Metres above his feet from which somebody shoots, and in front of his middle.
const HIGH: f32 = 1.5;
const AHEAD: f32 = 0.5;
/// Seconds after which a missile that has hit nothing is gone.
const LONGEST: f64 = 20.0;

const INI: &str = "module.ini";
const SKILLS: &str = "skills.txt";

pub static SHOOTING: [Parameter; 10] = [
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
        [0.0, 10.0],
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
    Parameter::number("shot.spread", 0.03, [0.0, 1.0], Origin::Unknown, || {
        say!(
            "Radians by which the shots of somebody without any proficiency go astray, at most.",
            "熟练度是 0 的人，射出去最多偏多少弧度。"
        )
    }),
    Parameter::number("shot.spread_by_proficiency", 0.01, [0.0, 1.0], Origin::Unknown, || {
        say!(
            "How much each point of proficiency divides that by: 0.01 halves it at 100.",
            "熟练度每一点把它除小多少：0.01 是到 100 点时减半。"
        )
    }),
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
    pub spread: f32,
    pub spread_by_proficiency: f32,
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
            spread: number("shot.spread"),
            spread_by_proficiency: number("shot.spread_by_proficiency"),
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
    /// Only for those that have to be loaded after each shot.
    pub reload: Option<u16>,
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
        Shot { ready: find("ready"), release: find("release"), reload: find("reload") }
    })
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
    /// How fast it was at first, and what it does at that speed to somebody without armor.
    pub launched: f32,
    pub damage: f32,
    pub hurts: Hurts,
    pub born: f64,
    pub lies: bool,
    /// Where it was let go, and how fast.
    pub begins: [Vec3; 2],
    /// Through how many people it still goes on, and the last ones that it has gone through.
    pub pierces: u32,
    pub(crate) met: [Option<AgentId>; 4],
    /// When it is taken away, once it lies there.
    pub ends: Option<f64>,
    /// The prop that it has hit.
    pub on: Option<ThingId>,
}

/// What a shot does at its full speed: the usual rule for [`crate::Laws`]. The damage of a bow and that of its
/// arrow are added, and it hurts as the weapon says.
///
/// What strength and proficiency do is what modders tell each other, and has not been checked.
pub(crate) fn damage(mission: &Mission, by: AgentId, weapon: Item, missile: Item) -> (f32, Hurts) {
    let (rules, able) = (&mission.shooting, &mission.agents.able[by]);
    let kinds = &mission.rules.items;
    let Some(own) = weapon.of(kinds) else { return (0.0, Hurts::Cut) };
    let more = missile.of(kinds).filter(|_| missile.kind != weapon.kind);
    let points = own.thrust.points + more.map_or(0, |kind| kind.thrust.points);
    let (which, power) = match own.what {
        // Up to four levels more than the bow asks for count.
        ItemType::Bow => {
            let level = able.power_draw.min(own.difficulty.saturating_add(4)).max(0);
            (3, level as f32 * rules.power_draw)
        }
        ItemType::Crossbow => (4, 0.0),
        ItemType::Thrown => (5, able.power_throw.max(0) as f32 * rules.power_throw),
        _ => (6, 0.0),
    };
    let fighting = &mission.fighting;
    let practised =
        fighting.unskilled + able.proficiencies[which].max(0) as f32 * fighting.by_proficiency;
    let factor = mission.agents.factors[by].ranged_damage;
    (points as f32 * practised * (1.0 + power) * factor, own.thrust.hurts)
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

    /// Metres a second of what he shoots.
    pub(crate) fn shot_speed(&self, id: AgentId) -> f32 {
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        kind.map_or(0.0, |kind| kind.missile_speed.clamp(1, 2000) as f32)
    }

    /// Where a shot of somebody begins.
    pub(crate) fn muzzle(&self, id: AgentId) -> Vec3 {
        let body = &self.agents.bodies[id];
        let ahead = Quat::from_rotation_z(body.look.x) * Vec3::Y;
        self.agents.frame(id).at + Vec3::Z * HIGH + ahead * AHEAD
    }

    /// Lets go what he has drawn or holds, and takes one from his ammunition.
    pub(crate) fn launch(&mut self, id: AgentId) {
        let (Some(weapon), Some(place)) = (self.held(id), self.ammo_for(id)) else { return };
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
        if missile.of(&self.rules.items).is_some_and(is_gone) {
            self.note(id, Handled::Spent(missile));
        }
        let look = self.agents.bodies[id].look;
        let which = match weapon.of(&self.rules.items).map(|kind| kind.what) {
            Some(ItemType::Bow) => 3,
            Some(ItemType::Crossbow) => 4,
            Some(ItemType::Thrown) => 5,
            _ => 6,
        };
        let practised = self.agents.able[id].proficiencies[which].max(0) as f32;
        let accuracy = self.agents.factors[id].accuracy.max(0.01);
        let spread = self.shooting.spread
            / (1.0 + practised * self.shooting.spread_by_proficiency)
            / accuracy;
        let off = [self.draw(id), self.draw(id)].map(|share| (share * 2.0 - 1.0) * spread);
        let way = Quat::from_rotation_z(look.x + off[0]) * Quat::from_rotation_x(look.y + off[1]);
        let flies = way * Vec3::Y * self.shot_speed(id);
        // It flies only once, however often he goes through it. One without room is not there.
        if self.replays {
            return;
        }
        let _ = self.add_missile(id, self.muzzle(id), flies, weapon, missile);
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
        let rules = self.rules.clone();
        let (damage, hurts) = (rules.laws.shot.run)(self, by, weapon, item);
        let missile = Missile {
            number: self.shot_count,
            by,
            weapon,
            item,
            at,
            flies,
            launched: flies.length(),
            damage,
            hurts,
            born: self.time,
            lies: false,
            begins: [at, flies],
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

    /// What has gone under water since the last call, where it did. It is gone from there on.
    pub fn take_dives(&mut self) -> Vec<Missile> {
        std::mem::take(&mut self.dives)
    }

    /// What has come to lie on something since the last call.
    pub fn take_lands(&mut self) -> Vec<Missile> {
        std::mem::take(&mut self.lands)
    }

    /// Where something that flies is so many steps after it was let go, if nothing is in its way.
    pub fn path_point(&self, missile: &Missile, point: usize) -> Vec3 {
        let bullet =
            missile.item.of(&self.rules.items).is_some_and(|k| k.what == ItemType::Bullets);
        let friction = if bullet { self.shooting.friction_bullet } else { self.shooting.friction };
        let [mut at, mut flies] = missile.begins;
        for _ in 0..point.min(500) {
            flies += (Vec3::NEG_Z * GRAVITY - flies * flies.length() * friction) * STEP;
            at += flies * STEP;
        }
        at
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
        let alive = |id: &AgentId| self.agents.there[*id] && self.agents.is_alive(*id);
        let people = (0..self.agents.len()).filter(alive);
        let places = people.map(|id| (id, self.agents.frame(id).at));
        let late = if self.has_late() { fight::LATE } else { 0.0 };
        let squares = Squares::new(places, (fastest * seconds + 2.0 + late).min(200.0));
        let (mut blows, mut struck, mut dives) = (vec![], vec![], vec![]);
        let mut lands = vec![];
        let (now, water) = (self.time, self.water);
        missiles.retain_mut(|missile| {
            if missile.lies {
                return missile.ends.is_none_or(|ends| now < ends);
            }
            let bullet = missile.item.of(&rules.items).is_some_and(|k| k.what == ItemType::Bullets);
            let friction =
                if bullet { self.shooting.friction_bullet } else { self.shooting.friction };
            let slows = missile.flies * missile.flies.length() * friction;
            missile.flies += (Vec3::NEG_Z * GRAVITY - slows) * seconds;
            let to = missile.at + missile.flies * seconds;
            if !to.is_finite() || now - missile.born > LONGEST {
                return false;
            }
            let wall = ground.touches(missile.at, to);
            let end = wall.map_or(to, |wall| wall.at);
            // Whatever lies above the water is met first.
            let dives_in = missile.at.z > water && end.z <= water;
            let wall = wall.filter(|_| !dives_in);
            let end = match dives_in {
                true => {
                    let part = (missile.at.z - water) / (missile.at.z - end.z);
                    missile.at.lerp(end, part).with_z(water)
                }
                false => end,
            };
            if let Some(blow) = self.touches(missile, end, &squares) {
                blows.push(blow);
                if missile.pierces == 0 || blow.blocked {
                    return false;
                }
                missile.pierces -= 1;
                missile.met.rotate_right(1);
                missile.met[0] = Some(blow.to);
                missile.at = end;
                return true;
            }
            if dives_in {
                dives.push(Missile { at: end, ..*missile });
                return false;
            }
            if let Some(wall) = wall {
                let left = missile.flies.length() / missile.launched.max(1.0);
                let damage = missile.damage * left.min(2.0).powf(self.shooting.speed_power);
                let (by, weapon) = (missile.by, Some(missile.weapon));
                let own = Struck { by, weapon, missile: Some(missile.item), damage, at: end };
                struck.push((wall.thing, own));
            }
            (missile.at, missile.lies) = (end, wall.is_some());
            if let Some(wall) = wall {
                let own = self.agents.extras(missile.by).and_then(|own| own.missiles);
                missile.ends = Some(now + f64::from(own.unwrap_or(self.shooting.lies)));
                missile.on = wall.thing;
                lands.push(*missile);
            }
            true
        });
        let lying = missiles.iter().filter(|missile| missile.lies).count();
        let mut gone = lying.saturating_sub(MOST_LYING);
        missiles.retain(|missile| {
            let goes = missile.lies && gone > 0;
            gone -= usize::from(goes);
            !goes
        });
        self.missiles = missiles;
        self.blows.append(&mut blows);
        self.dives.append(&mut dives);
        self.lands.append(&mut lands);
        for (thing, own) in struck {
            self.meet_prop(thing, own);
        }
    }

    /// The first enemy whom a missile hits on its way to a place.
    fn touches(&self, missile: &Missile, to: Vec3, squares: &Squares) -> Option<Blow> {
        let rules = &self.rules;
        let (from, by) = (missile.at, missile.by);
        let (middle, half) = ((from + to) / 2.0, from.distance(to) / 2.0);
        // What has just been shot meets the others where the one who shot has seen them.
        let is_new = self.time - missile.born <= FRESH;
        let where_is = |id: AgentId| {
            if is_new { self.seen(by, id) } else { self.agents.frame(id) }
        };
        let good = |id: &AgentId| {
            *id != by
                && !missile.met.contains(&Some(*id))
                && self.relation(by, *id) < 0
                && (where_is(*id).at + Vec3::Z).distance(middle) < half + 2.0
        };
        let hits = squares.near(from).filter(good).filter_map(|id| {
            let figure = rules.body(self.agents.kinds[id])?;
            if !self.meets_hull(id, [from, to]) {
                return None;
            }
            let bones = match is_new {
                true => self.bones_seen(figure, by, id),
                false => self.bones(figure, id),
            };
            let thick = self.fighting.thick;
            let (capsule, at) = shape::touches([from, to], thick, &figure.capsules, &bones)?;
            let hit = figure.capsules[capsule];
            // Where it goes in, and not where it is deepest.
            let at = at - missile.flies.normalize_or_zero() * hit.radius.min(from.distance(at));
            Some((from.distance(at), id, hit.bone, at))
        });
        let (_, to, bone, at) = hits.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
        let meets = (missile.flies - self.over_ground(to)).length();
        let left = (meets / missile.launched.max(1.0)).min(2.0).powf(self.shooting.speed_power);
        let raw = missile.damage * left;
        let from = (-missile.flies).with_z(0.0).normalize_or(Vec3::Y);
        let shield = self.shield(to).and_then(|item| item.of(&rules.items));
        let holds_off = self.holds_off(to, Way::Thrust, from, Some(missile.weapon));
        let kind = missile.item.of(&rules.items);
        let can = kind.is_some_and(|kind| kind.has(itp::CAN_PENETRATE_SHIELD));
        let meets = holds_off && shield.is_some();
        let blocked = meets && !(can && self.goes_through_shield(to, raw));
        let beyond = soaked(&self.fighting, raw, missile.hurts, self.armor(to, bone));
        let damage = if blocked { 0.0 } else { beyond };
        Some(Blow {
            by,
            to,
            weapon: Some(missile.weapon),
            missile: Some(missile.item),
            horse: None,
            way: Way::Thrust,
            hurts: missile.hurts,
            raw,
            damage,
            at,
            from,
            bone,
            beyond,
            met: if meets { Defence::Blocking } else { Defence::None },
            blocked,
            pierces: can && meets,
        })
    }

    /// Whether a missile that can go through shields does so with this damage to the one that somebody holds.
    pub fn goes_through_shield(&self, id: AgentId, damage: f32) -> bool {
        let shield = self.shield(id).and_then(|item| item.of(&self.rules.items));
        let armor = shield.map_or(0, |shield| shield.body_armor.max(0)) as f32;
        damage > self.shooting.penetrates + armor * self.shooting.penetrates_by_shield
    }

    /// The angle above the horizon at which a shot has to begin to hit something so far away and so much higher.
    /// Nothing if it does not get there.
    pub(crate) fn aims(&self, id: AgentId, far: f32, higher: f32) -> Option<(f32, f32)> {
        let speed = self.shot_speed(id);
        let friction = self.shooting.friction;
        // Where it is when it has gone so far, shot at this angle, and after how many seconds.
        let flight = |angle: f32| {
            let (mut at, mut flies) = (glam::Vec2::ZERO, glam::Vec2::from_angle(angle) * speed);
            let mut time = 0.0;
            while at.x < far && time < 10.0 && flies.x > 0.1 {
                flies +=
                    (glam::Vec2::NEG_Y * GRAVITY - flies * flies.length() * friction) * STEP * 2.0;
                at += flies * STEP * 2.0;
                time += STEP * 2.0;
            }
            (at.x >= far).then_some((at.y, time))
        };
        let mut angle = higher.atan2(far.max(0.1));
        for _ in 0..6 {
            let (rise, time) = flight(angle)?;
            let off = higher - rise;
            if off.abs() < 0.1 {
                return Some((angle, time));
            }
            angle += off.atan2(far.max(0.1));
            if angle > 0.8 {
                return None;
            }
        }
        None
    }

    /// Whether somebody has something in his hand that shoots, and what he needs for it.
    pub fn can_shoot(&self, id: AgentId) -> bool {
        let kind = self.held(id).and_then(|item| item.of(&self.rules.items));
        kind.is_some_and(|kind| shot(kind, false).is_some()) && self.ammo_for(id).is_some()
    }

    /// What somebody does with a weapon that shoots, instead of striking. It is drawn as long as he wants to, and
    /// flies when he lets go.
    pub(crate) fn draw_and_shoot(&mut self, id: AgentId, which: usize, quick: f32) {
        let rules = self.rules.clone();
        let shot = rules.blows.shots[which];
        let has = self.ammo_for(id).is_some();
        let is_empty = self.held(id).is_some_and(|item| item.is_empty);
        let mut now_empty = None;
        let factors = self.agents.factors[id];
        let wants = self.agents.controls[id].attack.is_some();
        let start = |speed: f32| Start {
            choice: self.agents.origins[id].dna,
            speed,
            blend: self.walking.blend,
            ..Start::default()
        };
        let (draws, loads) = (start(quick * factors.use_speed), start(quick * factors.reload));
        let doing = &mut self.agents.doing[id];
        let upper = &mut doing.channels[1];
        match doing.attack {
            Attack::Readying => {
                if !has {
                    upper.stop();
                    doing.attack = Attack::None;
                } else if !wants && upper.progress >= 1.0 {
                    let released = shot
                        .release
                        .is_some_and(|release| upper.start(&rules.actions, release, &draws));
                    doing.attack = if released { Attack::Releasing } else { Attack::None };
                    self.launch(id);
                    now_empty = Some(shot.reload.is_some());
                }
            }
            Attack::Releasing if upper.action() != shot.release => doing.attack = Attack::None,
            Attack::Reloading if upper.action() != shot.reload => {
                // It is loaded once the movement is over, and not if something else has ended it.
                now_empty = Some(upper.action().is_some());
                doing.attack = Attack::None;
            }
            Attack::Releasing | Attack::Reloading => (),
            _ if !has => doing.attack = Attack::None,
            _ if is_empty => {
                let loads =
                    shot.reload.is_some_and(|reload| upper.start(&rules.actions, reload, &loads));
                if loads {
                    doing.attack = Attack::Reloading;
                }
            }
            _ if wants => {
                let ready =
                    shot.ready.is_some_and(|ready| upper.start(&rules.actions, ready, &draws));
                if ready {
                    (doing.attack, doing.direction) = (Attack::Readying, Way::Thrust as i32);
                    doing.strikes = None;
                    doing.begun = doing.begun.wrapping_add(1);
                }
            }
            _ => doing.attack = Attack::None,
        }
        // Each weapon keeps that for itself, also while another one is in his hands.
        let gear = &mut self.agents.gear[id];
        let held = gear.held[0].and_then(|place| gear.items.get_mut(usize::from(place))?.as_mut());
        if let Some((item, now)) = held.zip(now_empty) {
            item.is_empty = now;
        }
    }
}

/// The horizontal distance between two places.
pub(crate) fn flat(a: Vec3, b: Vec3) -> f32 {
    a.xy().distance(b.xy())
}
